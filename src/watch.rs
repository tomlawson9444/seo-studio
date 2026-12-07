//! Automatic checks and alerts: the site audit, backlink check, brand search and Google data
//! re-run on their own (while the app is open), and each run is compared with the last one so
//! the person sees what changed without digging.

use crate::audit::{AuditReport, IssueKind, Severity};
use crate::mentions::{Mention, Tone};
use crate::search::SearchData;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoChecks {
    pub on: bool,
    /// How often each runs, in days (0 = never).
    pub audit_days: u32,
    pub links_days: u32,
    pub mentions_days: u32,
    pub google_days: u32,
    /// When each last ran on its own (YYYY-MM-DD).
    pub last_audit: String,
    pub last_links: String,
    pub last_mentions: String,
    pub last_google: String,
}

impl Default for AutoChecks {
    fn default() -> Self {
        AutoChecks {
            on: false,
            audit_days: 7,
            links_days: 7,
            mentions_days: 7,
            google_days: 1,
            last_audit: String::new(),
            last_links: String::new(),
            last_mentions: String::new(),
            last_google: String::new(),
        }
    }
}

/// The choices offered for "how often".
pub const EVERY: [(u32, &str); 5] = [(0, "Never"), (1, "Every day"), (3, "Every 3 days"), (7, "Every week"), (30, "Every month")];

pub fn every_label(days: u32) -> &'static str {
    EVERY.iter().find(|(d, _)| *d == days).map(|(_, l)| *l).unwrap_or("Every week")
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, Debug)]
pub enum AlertLevel {
    Good,
    #[default]
    Info,
    Warning,
    Problem,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Alert {
    pub date: String,
    pub level: AlertLevel,
    pub text: String,
    /// The page that explains it (as the app's --page names it).
    pub page: String,
    pub seen: bool,
}

fn alert(date: &str, level: AlertLevel, page: &str, text: String) -> Alert {
    Alert { date: date.into(), level, text, page: page.into(), seen: false }
}

/// Day number of a YYYY-MM-DD date (days since 1970-01-01).
pub fn day_number(date: &str) -> Option<i64> {
    let mut it = date.get(..10)?.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Whether a check that runs every `days` days, last run on `last`, should run `today`.
pub fn due(last: &str, days: u32, today: &str) -> bool {
    if days == 0 {
        return false;
    }
    match (day_number(last), day_number(today)) {
        (Some(l), Some(t)) => t - l >= days as i64,
        _ => true,
    }
}

/// Adds alerts, newest first, skipping ones already raised today and keeping the last 200.
pub fn push(list: &mut Vec<Alert>, new: Vec<Alert>) -> usize {
    let mut n = 0;
    for a in new.into_iter().rev() {
        if list.iter().any(|o| o.date == a.date && o.text == a.text) {
            continue;
        }
        list.insert(0, a);
        n += 1;
    }
    list.truncate(200);
    n
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What changed between two audits of the same site.
pub fn audit_changes(old: &AuditReport, new: &AuditReport, today: &str) -> Vec<Alert> {
    let mut out = Vec::new();
    if new.pages.is_empty() || new.site_problem().is_some() {
        if let Some(why) = new.site_problem() {
            out.push(alert(today, AlertLevel::Problem, "audit", format!("The site audit couldn't read the site: it {why}.")));
        }
        return out;
    }
    let (o, n) = (old.health as i64, new.health as i64);
    if n - o <= -3 {
        out.push(alert(today, if n - o <= -10 { AlertLevel::Problem } else { AlertLevel::Warning }, "audit", format!("Site health fell from {o}% to {n}%.")));
    } else if n - o >= 3 {
        out.push(alert(today, AlertLevel::Good, "audit", format!("Site health rose from {o}% to {n}%.")));
    }
    let count = |r: &AuditReport| -> HashMap<IssueKind, usize> { r.grouped().into_iter().map(|(k, v)| (k, v.len())).collect() };
    let (before, after) = (count(old), count(new));
    let mut new_kinds: Vec<(IssueKind, usize)> = after.iter().filter(|(k, _)| !before.contains_key(k)).map(|(k, n)| (*k, *n)).collect();
    new_kinds.sort_by_key(|(k, n)| (k.severity() != Severity::Error, std::cmp::Reverse(*n)));
    for (k, cnt) in new_kinds.iter().filter(|(k, _)| k.severity() != Severity::Notice).take(4) {
        let level = if k.severity() == Severity::Error { AlertLevel::Problem } else { AlertLevel::Warning };
        out.push(alert(today, level, "audit", format!("New problem: {} ({}).", k.title(), plural(*cnt, "page", "pages"))));
    }
    let fixed: Vec<IssueKind> = before.keys().filter(|k| !after.contains_key(k) && k.severity() == Severity::Error).copied().collect();
    if !fixed.is_empty() {
        let names: Vec<&str> = fixed.iter().take(3).map(|k| k.title()).collect();
        out.push(alert(today, AlertLevel::Good, "audit", format!("Fixed since the last audit: {}.", names.join(", "))));
    }
    let broken = |r: &AuditReport| r.pages.iter().filter(|p| p.status >= 400).map(|p| p.url.clone()).collect::<Vec<_>>();
    let was = broken(old);
    let now_broken: Vec<String> = broken(new).into_iter().filter(|u| !was.contains(u)).collect();
    if !now_broken.is_empty() {
        out.push(alert(
            today,
            AlertLevel::Problem,
            "audit",
            format!("{} stopped working, e.g. {}.", plural(now_broken.len(), "page", "pages"), now_broken[0]),
        ));
    }
    out
}

/// Links that disappeared or came back in a backlink check.
pub fn link_changes(lost: &[String], back: &[String], today: &str) -> Vec<Alert> {
    let mut out = Vec::new();
    if !lost.is_empty() {
        out.push(alert(today, AlertLevel::Warning, "backlinks", format!("{} to your site disappeared, e.g. on {}.", plural(lost.len(), "link", "links"), host(&lost[0]))));
    }
    if !back.is_empty() {
        out.push(alert(today, AlertLevel::Good, "backlinks", format!("{} came back, e.g. on {}.", plural(back.len(), "lost link", "lost links"), host(&back[0]))));
    }
    out
}

fn host(u: &str) -> String {
    u.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(u).trim_start_matches("www.").to_string()
}

/// New mentions found by a brand search.
pub fn mention_changes(new: &[Mention], today: &str) -> Vec<Alert> {
    let mut out = Vec::new();
    if new.is_empty() {
        return out;
    }
    let unlinked = new.iter().filter(|m| matches!(m.linked, crate::mentions::Linked::No)).count();
    let mut text = format!("{} of your brand, e.g. \"{}\" ({}).", plural(new.len(), "new mention", "new mentions"), shorten(&new[0].title, 70), new[0].source);
    if unlinked > 0 {
        text.push_str(&format!(" {} without a link: worth asking for one.", plural(unlinked, "is", "are")).replace("1 is", "One is"));
    }
    out.push(alert(today, AlertLevel::Info, "brand", text));
    let neg: Vec<&Mention> = new.iter().filter(|m| m.tone == Tone::Negative).collect();
    if !neg.is_empty() {
        out.push(alert(today, AlertLevel::Warning, "brand", format!("{} may be negative, e.g. \"{}\".", plural(neg.len(), "new mention", "new mentions"), shorten(&neg[0].title, 70))));
    }
    out
}

fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n - 1).collect::<String>()) }
}

/// Google Search changes: the last 7 days against the 7 before, and searches whose position moved
/// since the previous fetch.
pub fn search_changes(old: Option<&SearchData>, new: &SearchData, today: &str) -> Vec<Alert> {
    let mut out = Vec::new();
    let mut days: Vec<&crate::search::Row> = new.dates.iter().collect();
    days.sort_by(|a, b| a.key.cmp(&b.key));
    if days.len() >= 14 {
        let n = days.len();
        let last: u64 = days[n - 7..].iter().map(|r| r.clicks as u64).sum();
        let prev: u64 = days[n - 14..n - 7].iter().map(|r| r.clicks as u64).sum();
        if prev >= 20 {
            let change = (last as f64 - prev as f64) / prev as f64 * 100.0;
            if change <= -20.0 {
                out.push(alert(today, if change <= -40.0 { AlertLevel::Problem } else { AlertLevel::Warning }, "search", format!("Clicks from Google fell {:.0}% this week ({prev} → {last}).", -change)));
            } else if change >= 20.0 {
                out.push(alert(today, AlertLevel::Good, "search", format!("Clicks from Google rose {change:.0}% this week ({prev} → {last}).")));
            }
        }
    }
    if let Some(old) = old {
        let before: HashMap<&str, f32> = old.queries.iter().filter(|r| r.impressions >= 30).map(|r| (r.key.as_str(), r.position)).collect();
        let mut moves: Vec<(String, f32, f32)> = new
            .queries
            .iter()
            .filter(|r| r.impressions >= 30)
            .filter_map(|r| before.get(r.key.as_str()).map(|&b| (r.key.clone(), b, r.position)))
            .filter(|(_, b, a)| (a - b).abs() >= 3.0)
            .collect();
        moves.sort_by(|x, y| ((y.2 - y.1).abs()).total_cmp(&(x.2 - x.1).abs()));
        let down: Vec<_> = moves.iter().filter(|(_, b, a)| a > b).take(3).collect();
        let up: Vec<_> = moves.iter().filter(|(_, b, a)| a < b).take(3).collect();
        if !down.is_empty() {
            let list: Vec<String> = down.iter().map(|(k, b, a)| format!("\"{k}\" {b:.0} → {a:.0}")).collect();
            out.push(alert(today, AlertLevel::Warning, "search", format!("Dropped in Google: {}.", list.join(", "))));
        }
        if !up.is_empty() {
            let list: Vec<String> = up.iter().map(|(k, b, a)| format!("\"{k}\" {b:.0} → {a:.0}")).collect();
            out.push(alert(today, AlertLevel::Good, "search", format!("Climbed in Google: {}.", list.join(", "))));
        }
    }
    out
}

/// Made-up alerts for the demo project.
pub fn sample() -> Vec<Alert> {
    let a = |date: &str, level, page: &str, text: &str, seen| Alert { date: date.into(), level, text: text.into(), page: page.into(), seen };
    vec![
        a("2026-12-06", AlertLevel::Warning, "backlinks", "1 link to your site disappeared, e.g. on news.test.", false),
        a("2026-12-05", AlertLevel::Info, "brand", "3 new mentions of your brand, e.g. \"Ten bakeries worth the queue\" (city-guide.test). One is without a link: worth asking for one.", false),
        a("2026-12-04", AlertLevel::Good, "search", "Climbed in Google: \"sourdough bread recipe\" 14 → 9, \"how to make croissants\" 7 → 5.", false),
        a("2026-12-01", AlertLevel::Good, "audit", "Site health rose from 83% to 86%.", true),
        a("2026-12-01", AlertLevel::Warning, "audit", "New problem: Title too long (3 pages).", true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_and_compares() {
        assert_eq!(day_number("1970-01-02"), Some(1));
        assert_eq!(day_number("2026-12-07").unwrap() - day_number("2026-11-30").unwrap(), 7);
        assert!(due("", 7, "2026-12-07"));
        assert!(!due("2026-12-05", 7, "2026-12-07"));
        assert!(due("2026-11-30", 7, "2026-12-07"));
        assert!(!due("", 0, "2026-12-07"));

        let mut list = Vec::new();
        let a = link_changes(&["https://www.news.test/a".into()], &[], "2026-12-07");
        assert!(a[0].text.contains("news.test"));
        assert_eq!(push(&mut list, a.clone()), 1);
        assert_eq!(push(&mut list, a), 0);

        let mut old = AuditReport::sample();
        old.health = 90;
        let mut new = old.clone();
        new.health = 80;
        let al = audit_changes(&old, &new, "2026-12-07");
        assert!(al.iter().any(|a| a.text.contains("fell from 90% to 80%") && a.level == AlertLevel::Problem));

        let mut s = crate::search::sample();
        let alerts = search_changes(Some(&s.clone()), &s, "2026-12-07");
        assert!(!alerts.iter().any(|a| a.text.contains("Dropped")));
        let old_s = { let mut o = s.clone(); o.queries.iter_mut().for_each(|q| q.position = 1.0); o };
        if let Some(r) = s.queries.iter_mut().find(|r| r.impressions >= 30) {
            r.position = 9.0;
            let al = search_changes(Some(&old_s), &s, "2026-12-07");
            assert!(al.iter().any(|a| a.text.starts_with("Dropped")), "{al:?}");
        }
    }
}

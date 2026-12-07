//! Google Analytics and Google Ads figures, from a download (CSV) or fetched from the account,
//! and recognising which kind of download a dropped file is.

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::search::{self, SearchData};

// ---------------------------------------------------------------------------------------------
// Google Analytics

/// One row: a day, a channel (Organic Search, Paid Search...) or a landing page.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct GaRow {
    pub key: String,
    pub sessions: u64,
    pub users: u64,
    /// Share of sessions that were engaged, 0..1.
    pub engagement: f32,
    /// Key events (what Analytics used to call conversions).
    pub conversions: f64,
    pub revenue: f64,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AnalyticsData {
    /// A file name, or the property it was fetched from.
    pub source: String,
    pub imported: String,
    /// One row per day; key is YYYY-MM-DD.
    pub days: Vec<GaRow>,
    pub channels: Vec<GaRow>,
    pub pages: Vec<GaRow>,
    /// Audience breakdowns from Google Analytics 4 (live or CSV download).
    pub ages: Vec<GaRow>,
    pub genders: Vec<GaRow>,
    pub countries: Vec<GaRow>,
    pub cities: Vec<GaRow>,
    pub devices: Vec<GaRow>,
    pub new_vs_returning: Vec<GaRow>,
    pub interests: Vec<GaRow>,
}

pub struct GaTotals {
    pub sessions: u64,
    pub users: u64,
    pub engagement: f32,
    pub conversions: f64,
    pub revenue: f64,
}

impl AnalyticsData {
    pub fn is_empty(&self) -> bool {
        self.days.is_empty()
            && self.channels.is_empty()
            && self.pages.is_empty()
            && self.ages.is_empty()
            && self.genders.is_empty()
            && self.countries.is_empty()
            && self.cities.is_empty()
            && self.devices.is_empty()
            && self.new_vs_returning.is_empty()
            && self.interests.is_empty()
    }

    pub fn totals(&self) -> GaTotals {
        let rows = if !self.channels.is_empty() { &self.channels } else if !self.days.is_empty() { &self.days } else { &self.pages };
        let sessions: u64 = rows.iter().map(|r| r.sessions).sum();
        // Users can't be added up across channels (one person uses several); days are closer.
        let users = if !self.days.is_empty() { self.days.iter().map(|r| r.users).sum() } else { rows.iter().map(|r| r.users).sum() };
        let engaged: f64 = rows.iter().map(|r| r.engagement as f64 * r.sessions as f64).sum();
        GaTotals {
            sessions,
            users,
            engagement: if sessions > 0 { (engaged / sessions as f64) as f32 } else { 0.0 },
            conversions: rows.iter().map(|r| r.conversions).sum(),
            revenue: rows.iter().map(|r| r.revenue).sum(),
        }
    }

    /// Sessions from Google's unpaid results, if channels are known.
    pub fn organic_sessions(&self) -> Option<u64> {
        self.channels.iter().find(|r| r.key.eq_ignore_ascii_case("Organic Search")).map(|r| r.sessions)
    }

    pub fn period_label(&self) -> String {
        period_label(self.days.iter().map(|r| r.key.as_str()))
    }

    pub fn sessions_by_day(&self) -> Vec<(String, u32)> {
        self.days.iter().map(|r| (search::short_date(&r.key), r.sessions.min(u32::MAX as u64) as u32)).collect()
    }

    pub fn merge(&mut self, other: AnalyticsData) {
        for (mine, theirs) in [
            (&mut self.days, other.days),
            (&mut self.channels, other.channels),
            (&mut self.pages, other.pages),
            (&mut self.ages, other.ages),
            (&mut self.genders, other.genders),
            (&mut self.countries, other.countries),
            (&mut self.cities, other.cities),
            (&mut self.devices, other.devices),
            (&mut self.new_vs_returning, other.new_vs_returning),
            (&mut self.interests, other.interests),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        self.source = other.source;
        self.imported = other.imported;
    }
}

// ---------------------------------------------------------------------------------------------
// Google Ads

/// One row: a day, a campaign or a keyword.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct AdsRow {
    pub key: String,
    pub impressions: u64,
    pub clicks: u64,
    /// In the account's currency.
    pub cost: f64,
    pub conversions: f64,
    pub value: f64,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct AdsData {
    pub source: String,
    pub imported: String,
    /// Currency code, like GBP.
    pub currency: String,
    pub days: Vec<AdsRow>,
    pub campaigns: Vec<AdsRow>,
    pub keywords: Vec<AdsRow>,
}

pub struct AdsTotals {
    pub impressions: u64,
    pub clicks: u64,
    pub cost: f64,
    pub conversions: f64,
    pub value: f64,
}

impl AdsTotals {
    pub fn cpc(&self) -> f64 {
        if self.clicks > 0 { self.cost / self.clicks as f64 } else { 0.0 }
    }
    pub fn cost_per_conversion(&self) -> Option<f64> {
        (self.conversions > 0.0).then(|| self.cost / self.conversions)
    }
}

impl AdsData {
    pub fn is_empty(&self) -> bool {
        self.days.is_empty() && self.campaigns.is_empty() && self.keywords.is_empty()
    }

    pub fn totals(&self) -> AdsTotals {
        let rows = if !self.campaigns.is_empty() { &self.campaigns } else if !self.days.is_empty() { &self.days } else { &self.keywords };
        AdsTotals {
            impressions: rows.iter().map(|r| r.impressions).sum(),
            clicks: rows.iter().map(|r| r.clicks).sum(),
            cost: rows.iter().map(|r| r.cost).sum(),
            conversions: rows.iter().map(|r| r.conversions).sum(),
            value: rows.iter().map(|r| r.value).sum(),
        }
    }

    pub fn period_label(&self) -> String {
        period_label(self.days.iter().map(|r| r.key.as_str()))
    }

    pub fn clicks_by_day(&self) -> Vec<(String, u32)> {
        self.days.iter().map(|r| (search::short_date(&r.key), r.clicks.min(u32::MAX as u64) as u32)).collect()
    }

    /// "£1,234.50" in the account's currency.
    pub fn money(&self, v: f64) -> String {
        let sym = match self.currency.as_str() {
            "GBP" => "£",
            "USD" | "AUD" | "CAD" | "NZD" => "$",
            "EUR" => "€",
            "" => "",
            _ => return format!("{} {}", money_number(v), self.currency),
        };
        format!("{sym}{}", money_number(v))
    }

    pub fn merge(&mut self, other: AdsData) {
        for (mine, theirs) in [(&mut self.days, other.days), (&mut self.campaigns, other.campaigns), (&mut self.keywords, other.keywords)] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        if !other.currency.is_empty() {
            self.currency = other.currency;
        }
        self.source = other.source;
        self.imported = other.imported;
    }
}

pub fn money_number(v: f64) -> String {
    let whole = crate::report::thousands(v.trunc() as f32);
    format!("{whole}.{:02}", ((v.fract().abs() * 100.0).round() as u32).min(99))
}

fn period_label<'a>(days: impl Iterator<Item = &'a str>) -> String {
    let days: Vec<&str> = days.collect();
    match (days.iter().min(), days.iter().max()) {
        (Some(a), Some(b)) => format!("{} – {} ({} days)", search::nice_date(a), search::nice_date(b), days.len()),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Reading downloads

pub enum Imported {
    Search(SearchData),
    Analytics(AnalyticsData),
    Ads(AdsData),
}

/// Reads a Search Console, Google Analytics or Google Ads download, working out which it is.
pub fn import_any(path: &Path) -> Result<Imported, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Couldn't open the file: {e}"))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if bytes.starts_with(b"PK") {
        // Search Console gives a zip of CSV files; an .xlsx is a zip too and gets its own message.
        return search::import(path).map(Imported::Search);
    }
    let text = decode(&bytes);
    if text.trim_start().starts_with('<') || text.contains('\0') {
        return Err("This doesn't look like a Search Console, Analytics or Google Ads download. Download the report as CSV.".into());
    }
    let sep = if text.lines().take(20).any(|l| l.matches('\t').count() >= 2) { '\t' } else { ',' };
    let rows = search::parse_delimited(&text, sep);
    let has = |row: &[String], names: &[&str]| row.iter().any(|c| names.iter().any(|n| c.trim().eq_ignore_ascii_case(n)));
    if rows.iter().take(30).any(|r| has(r, &["Impr.", "Impressions"]) && has(r, &["Cost", "Cost (converted currency)", "Avg. CPC", "Currency code", "Currency"])) {
        let mut d = AdsData { source: name, imported: crate::model::today(), ..Default::default() };
        add_ads_tables(&mut d, &rows);
        return if d.is_empty() { Err("No campaigns, keywords or days were found in this Google Ads download.".into()) } else { Ok(Imported::Ads(d)) };
    }
    if rows.iter().take(30).any(|r| has(r, &["CTR"]) && has(r, &["Position"])) {
        return search::import(path).map(Imported::Search);
    }
    if rows.iter().take(60).any(|r| has(r, &["Sessions", "Users", "Total users", "Active users", "New users"])) {
        let mut d = AnalyticsData { source: name, imported: crate::model::today(), ..Default::default() };
        add_ga_tables(&mut d, &text, sep);
        return if d.is_empty() { Err("No days, channels or pages were found in this Analytics download.".into()) } else { Ok(Imported::Analytics(d)) };
    }
    Err("This file wasn't recognised. Download the report as CSV from Search Console (Performance), Google Analytics (a report's Share → Download file → CSV) or Google Ads (Download → .csv).".into())
}

/// Text from UTF-8 or UTF-16 (Google Ads' "Excel .csv" download is UTF-16 with tabs).
fn decode(bytes: &[u8]) -> String {
    let utf16 = |le: bool, b: &[u8]| -> String {
        let units: Vec<u16> = b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => utf16(true, rest),
        [0xFE, 0xFF, rest @ ..] => utf16(false, rest),
        _ => String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_string(),
    }
}

/// A number from a report cell: "1,234", "£12.50", "45.2%", "--", "< 10".
pub fn num(s: &str) -> f64 {
    let t: String = s.trim().chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | ',')).collect();
    let t = t.trim_matches('-');
    // "1.234,56" (comma decimals) versus "1,234.56".
    let t = if t.contains(',') && !t.contains('.') && t.rsplit(',').next().is_some_and(|d| d.len() != 3) { t.replace(',', ".") } else { t.replace(',', "") };
    let v: f64 = t.parse().unwrap_or(0.0);
    if s.trim().starts_with('-') && s.trim() != "--" { -v } else { v }
}

/// A rate as 0..1 from "45.2%" or "0.452".
fn rate(s: &str) -> f32 {
    let v = num(s) as f32;
    if s.contains('%') || v > 1.0 { v / 100.0 } else { v }
}

/// "20261103" or "2026-11-03" or "Nov 3, 2026" → "2026-11-03".
pub fn normal_date(s: &str) -> Option<String> {
    let s = s.trim();
    if s.len() == 8 && s.chars().all(|c| c.is_ascii_digit()) {
        return Some(format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..]));
    }
    if s.len() == 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        return Some(s.to_string());
    }
    const M: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let words: Vec<String> = s.replace(',', " ").split_whitespace().map(|w| w.to_lowercase()).collect();
    let month = words.iter().find_map(|w| M.iter().position(|m| w.starts_with(m)))?;
    let year = words.iter().find(|w| w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()))?;
    let day = words.iter().find(|w| (1..=2).contains(&w.len()) && w.chars().all(|c| c.is_ascii_digit()))?;
    Some(format!("{year}-{:02}-{:02}", month + 1, day.parse::<u32>().ok()?))
}

fn get(r: &[String], c: Option<usize>) -> &str {
    c.and_then(|i| r.get(i)).map(|s| s.as_str()).unwrap_or("")
}

fn col(header: &[String], names: &[&str]) -> Option<usize> {
    names.iter().find_map(|n| header.iter().position(|h| h.trim().eq_ignore_ascii_case(n)))
}

fn add_ads_tables(d: &mut AdsData, rows: &[Vec<String>]) {
    let Some(hi) = rows.iter().position(|r| r.iter().any(|c| matches!(c.trim(), "Impr." | "Impressions"))) else { return };
    let header = &rows[hi];
    let c_impr = col(header, &["Impr.", "Impressions"]);
    let c_clicks = col(header, &["Clicks", "Interactions"]);
    let c_cost = col(header, &["Cost", "Cost (converted currency)", "Spend"]);
    let c_conv = col(header, &["Conversions", "Conv.", "All conv."]);
    let c_value = col(header, &["Conv. value", "Conversion value", "All conv. value"]);
    let c_cur = col(header, &["Currency code", "Currency"]);
    let (kind, c_key) = if let Some(c) = col(header, &["Day", "Date"]) {
        (0, c)
    } else if let Some(c) = col(header, &["Search keyword", "Keyword", "Search term"]) {
        (2, c)
    } else if let Some(c) = col(header, &["Campaign", "Campaign name"]) {
        (1, c)
    } else if let Some(c) = col(header, &["Ad group", "Ad group name"]) {
        (1, c)
    } else {
        (1, 0)
    };
    let mut out: Vec<AdsRow> = Vec::new();
    for r in &rows[hi + 1..] {
        let key = get(r, Some(c_key)).trim().to_string();
        if key.is_empty() || key.starts_with("Total") || key == "--" {
            continue;
        }
        if d.currency.is_empty() {
            d.currency = get(r, c_cur).trim().to_string();
        }
        let key = if kind == 0 { normal_date(&key).unwrap_or(key) } else { key };
        let row = AdsRow {
            key,
            impressions: num(get(r, c_impr)) as u64,
            clicks: num(get(r, c_clicks)) as u64,
            cost: num(get(r, c_cost)),
            conversions: num(get(r, c_conv)),
            value: num(get(r, c_value)),
        };
        // The same campaign or keyword can appear once per ad group: add them up.
        match out.iter_mut().find(|o| o.key == row.key) {
            Some(o) => {
                o.impressions += row.impressions;
                o.clicks += row.clicks;
                o.cost += row.cost;
                o.conversions += row.conversions;
                o.value += row.value;
            }
            None => out.push(row),
        }
    }
    match kind {
        0 => {
            out.sort_by(|a, b| a.key.cmp(&b.key));
            d.days = out;
        }
        2 => {
            out.sort_by(|a, b| b.clicks.cmp(&a.clicks));
            d.keywords = out;
        }
        _ => {
            out.sort_by(|a, b| b.cost.total_cmp(&a.cost));
            d.campaigns = out;
        }
    }
}

/// Google Analytics downloads hold one or more tables, each after a few "# ..." lines.
fn add_ga_tables(d: &mut AnalyticsData, text: &str, sep: char) {
    let mut start_date: Option<String> = None;
    let mut blocks: Vec<String> = vec![String::new()];
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            if let Some(v) = t.trim_start_matches('#').trim().strip_prefix("Start date:") {
                start_date = normal_date(v);
            }
            if !blocks.last().unwrap().is_empty() {
                blocks.push(String::new());
            }
        } else if t.is_empty() {
            if !blocks.last().unwrap().is_empty() {
                blocks.push(String::new());
            }
        } else {
            let b = blocks.last_mut().unwrap();
            b.push_str(line);
            b.push('\n');
        }
    }
    for b in blocks {
        let rows = search::parse_delimited(&b, sep);
        let Some((header, body)) = rows.split_first() else { continue };
        let Some(c_sessions) = col(header, &["Sessions"]).or_else(|| col(header, &["Total users", "Active users", "Users"])) else { continue };
        let c_users = col(header, &["Total users", "Active users", "Users"]);
        let c_eng = col(header, &["Engagement rate"]);
        let c_conv = col(header, &["Key events", "Conversions"]);
        let c_rev = col(header, &["Total revenue", "Revenue", "Purchase revenue"]);
            let first = header[0].to_lowercase();
        let key_col = 0;
        let parsed: Vec<GaRow> = body
            .iter()
            .filter(|r| !r.is_empty() && !r[0].trim().is_empty() && !r[0].trim().eq_ignore_ascii_case("total") && !r[0].starts_with("Grand total"))
            .map(|r| GaRow {
                key: r[key_col].trim().to_string(),
                sessions: num(get(r, Some(c_sessions))) as u64,
                users: num(get(r, c_users)) as u64,
                engagement: rate(get(r, c_eng)),
                conversions: num(get(r, c_conv)),
                revenue: num(get(r, c_rev)),
            })
            .collect();
        if parsed.is_empty() {
            continue;
        }
        if first == "date" || first.contains("day") {
            // Days come as 20261103, or as "Nth day" counted from the start date.
            let mut days: Vec<GaRow> = parsed
                .into_iter()
                .filter_map(|mut r| {
                    let date = normal_date(&r.key).or_else(|| {
                        let n: i64 = r.key.parse().ok()?;
                        let start = start_date.as_ref()?;
                        Some(add_days(start, n))
                    })?;
                    r.key = date;
                    Some(r)
                })
                .collect();
            days.sort_by(|a, b| a.key.cmp(&b.key));
            if !days.is_empty() {
                d.days = days;
            }
        } else if first.contains("age") {
            d.ages = parsed;
        } else if first.contains("gender") {
            d.genders = sorted(parsed);
        } else if first.contains("country") {
            d.countries = sorted(parsed);
        } else if first.contains("city") || first.contains("town") {
            d.cities = sorted(parsed);
        } else if first.contains("device") {
            d.devices = sorted(parsed);
        } else if first.contains("new") && first.contains("return") {
            d.new_vs_returning = sorted(parsed);
        } else if first.contains("interest") || first.contains("affinity") {
            d.interests = sorted(parsed);
        } else if first.contains("channel") || first.contains("source") || first.contains("medium") {
            d.channels = sorted(parsed);
        } else if first.contains("page") || first.contains("screen") || first.contains("path") {
            d.pages = sorted(parsed);
        } else if d.channels.is_empty() {
            d.channels = sorted(parsed);
        }
    }
}

fn sorted(mut v: Vec<GaRow>) -> Vec<GaRow> {
    v.sort_by(|a, b| b.sessions.cmp(&a.sessions));
    v
}

/// "2026-11-01" plus n days.
pub fn add_days(date: &str, n: i64) -> String {
    let p: Vec<i64> = date.split('-').filter_map(|x| x.parse().ok()).collect();
    if p.len() != 3 {
        return date.to_string();
    }
    let (y, m, d) = (p[0], p[1], p[2]);
    // Days since 1970 (Howard Hinnant's algorithm), then back to a date.
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let (y, m, d) = crate::model::civil_from_days(days + n);
    format!("{y:04}-{m:02}-{d:02}")
}

// ---------------------------------------------------------------------------------------------
// Demo data

pub fn sample_analytics() -> AnalyticsData {
    let today = crate::model::today();
    let days = (0..42i64)
        .map(|i| {
            let wave = ((i as f32 * 0.8).sin() * 18.0) as i64;
            let sessions = (210 + i * 3 + wave + if i % 7 >= 5 { 40 } else { 0 }) as u64;
            GaRow { key: add_days(&today, i - 42), sessions, users: sessions * 4 / 5, engagement: 0.58, conversions: (sessions / 40) as f64, revenue: (sessions / 40) as f64 * 31.5 }
        })
        .collect();
    let ch = |k: &str, s: u64, e: f32, c: f64| GaRow { key: k.into(), sessions: s, users: s * 4 / 5, engagement: e, conversions: c, revenue: c * 31.5 };
    AnalyticsData {
        source: "demo data".into(),
        imported: today,
        days,
        channels: vec![ch("Organic Search", 5120, 0.63, 141.0), ch("Direct", 2380, 0.55, 58.0), ch("Organic Social", 1240, 0.41, 12.0), ch("Paid Search", 980, 0.6, 39.0), ch("Referral", 410, 0.52, 7.0)],
        pages: vec![ch("/", 3900, 0.6, 80.0), ch("/bread/sourdough", 2210, 0.66, 61.0), ch("/order", 1530, 0.71, 96.0), ch("/blog/sourdough-starter", 1180, 0.48, 4.0), ch("/cakes", 960, 0.57, 15.0)],
        ages: vec![
            ch("18-24", 740, 0.47, 11.0),
            ch("25-34", 2680, 0.61, 74.0),
            ch("35-44", 3120, 0.65, 92.0),
            ch("45-54", 1980, 0.59, 49.0),
            ch("55-64", 1090, 0.56, 23.0),
            ch("65+", 520, 0.51, 8.0),
        ],
        genders: vec![ch("Female", 6280, 0.62, 169.0), ch("Male", 3850, 0.54, 88.0)],
        countries: vec![
            ch("United Kingdom", 8210, 0.62, 238.0),
            ch("United States", 1040, 0.44, 9.0),
            ch("Ireland", 420, 0.55, 7.0),
            ch("Canada", 260, 0.42, 2.0),
            ch("Australia", 200, 0.41, 1.0),
        ],
        cities: vec![
            ch("Springfield", 4680, 0.69, 172.0),
            ch("Shelbyville", 1320, 0.61, 38.0),
            ch("London", 980, 0.52, 15.0),
            ch("Bristol", 610, 0.54, 11.0),
            ch("Oxford", 440, 0.57, 9.0),
        ],
        devices: vec![ch("Mobile", 6380, 0.55, 134.0), ch("Desktop", 3290, 0.66, 111.0), ch("Tablet", 460, 0.59, 12.0)],
        new_vs_returning: vec![ch("New", 6490, 0.53, 112.0), ch("Returning", 3640, 0.71, 145.0)],
        interests: vec![
            ch("Food & Dining / Cooking Enthusiasts", 4120, 0.64, 118.0),
            ch("Shoppers / Local Value Shoppers", 2640, 0.60, 79.0),
            ch("Lifestyles & Hobbies / Family-Focused", 2180, 0.62, 64.0),
            ch("Food & Dining / Coffee Shop Regulars", 1690, 0.58, 41.0),
            ch("Home & Garden / Home Entertaining", 1240, 0.59, 35.0),
        ],
    }
}

pub fn sample_ads() -> AdsData {
    let today = crate::model::today();
    let days = (0..42i64)
        .map(|i| {
            let clicks = (30 + (i * 7) % 11 + i / 3) as u64;
            AdsRow { key: add_days(&today, i - 42), impressions: clicks * 21, clicks, cost: clicks as f64 * 0.62, conversions: (clicks / 12) as f64, value: (clicks / 12) as f64 * 34.0 }
        })
        .collect();
    let c = |k: &str, i: u64, cl: u64, cost: f64, conv: f64| AdsRow { key: k.into(), impressions: i, clicks: cl, cost, conversions: conv, value: conv * 34.0 };
    AdsData {
        source: "demo data".into(),
        imported: today,
        currency: "GBP".into(),
        days,
        campaigns: vec![c("Bakery – brand", 9800, 820, 310.40, 61.0), c("Celebration cakes", 14200, 540, 402.15, 33.0), c("Bread delivery", 11900, 410, 288.90, 18.0)],
        keywords: vec![c("example bakery", 4100, 520, 140.20, 44.0), c("birthday cake delivery", 5200, 230, 190.55, 17.0), c("sourdough delivery", 3900, 160, 98.10, 6.0), c("custom cakes near me", 2800, 120, 104.70, 9.0)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("seo-studio-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }

    #[test]
    fn reads_analytics_download() {
        let csv = "# ----------------------------------------\n# Traffic acquisition: Session primary channel group (Default channel group)\n# Account: Demo\n# Start date: 20261101\n# End date: 20261130\n# ----------------------------------------\n\nSession primary channel group (Default channel group),Sessions,Engaged sessions,Engagement rate,Key events,Total revenue\nOrganic Search,1200,800,0.6666,12,340.5\nDirect,\"1,050\",500,47.6%,3,0\n\n# ----------------------------------------\nNth day,Sessions\n0000,80\n0001,95\n";
        let Ok(Imported::Analytics(a)) = import_any(&write("Traffic_acquisition.csv", csv.as_bytes())) else { panic!("not analytics") };
        assert_eq!(a.channels.len(), 2);
        assert_eq!(a.channels[0].sessions, 1200);
        assert_eq!(a.channels[1].sessions, 1050);
        assert!((a.channels[1].engagement - 0.476).abs() < 0.001);
        assert_eq!(a.organic_sessions(), Some(1200));
        assert_eq!(a.days.len(), 2);
        assert_eq!(a.days[1].key, "2026-11-02");
        assert_eq!(a.totals().sessions, 2250);
    }

    #[test]
    fn reads_ads_download() {
        let csv = "Campaign report\n\"1 November 2026 - 30 November 2026\"\nCampaign status,Campaign,Currency code,Clicks,Impr.,CTR,Avg. CPC,Cost,Conversions\nEnabled,Brand,GBP,\"1,200\",\"20,000\",6.00%,0.50,600.00,40.00\nEnabled,Cakes,GBP,300,9000,3.33%,1.10,330.50,--\nTotal: Account,,GBP,1500,29000,,,930.50,40\n";
        let Ok(Imported::Ads(a)) = import_any(&write("Campaign report.csv", csv.as_bytes())) else { panic!("not ads") };
        assert_eq!(a.campaigns.len(), 2);
        assert_eq!(a.currency, "GBP");
        let t = a.totals();
        assert_eq!((t.clicks, t.impressions), (1500, 29000));
        assert!((t.cost - 930.5).abs() < 0.001);
        assert_eq!(a.money(1234.5), "£1,234.50");
        // The UTF-16, tab-separated "Excel" download.
        let tsv = "Day\tClicks\tImpr.\tCost\tCurrency code\n2026-11-02\t5\t100\t2.50\tUSD\n2026-11-01\t4\t90\t2.00\tUSD\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(tsv.encode_utf16().flat_map(|u| u.to_le_bytes()));
        let Ok(Imported::Ads(b)) = import_any(&write("Day report.csv", &bytes)) else { panic!("not ads") };
        assert_eq!(b.days.len(), 2);
        assert_eq!(b.days[0].key, "2026-11-01");
    }

    #[test]
    fn dates_and_numbers() {
        assert_eq!(normal_date("Nov 3, 2026").as_deref(), Some("2026-11-03"));
        assert_eq!(normal_date("3 November 2026").as_deref(), Some("2026-11-03"));
        assert_eq!(add_days("2026-12-30", 3), "2027-01-02");
        assert_eq!(num("£1,234.56"), 1234.56);
        assert_eq!(num("--"), 0.0);
        assert_eq!(num("12,5"), 12.5);
    }
}

// ---------------------------------------------------------------------------------------------
// Dashboard tables (for Google Sheets and Looker Studio)

/// The project's figures as tables (header row first), one per spreadsheet tab, ready for
/// Looker Studio. Only tables with data are included.
pub fn dashboard_tabs(p: &crate::model::Project) -> Vec<(String, Vec<Vec<serde_json::Value>>)> {
    use serde_json::{Value, json};
    let head = |cols: &[&str]| cols.iter().map(|c| json!(c)).collect::<Vec<Value>>();
    let round = |v: f64, d: i32| (v * 10f64.powi(d)).round() / 10f64.powi(d);
    let mut tabs: Vec<(String, Vec<Vec<Value>>)> = Vec::new();
    let mut add = |name: &str, header: Vec<Value>, rows: Vec<Vec<Value>>| {
        if !rows.is_empty() {
            let mut all = vec![header];
            all.extend(rows);
            tabs.push((name.to_string(), all));
        }
    };
    if let Some(g) = p.search.as_ref() {
        let sc = |r: &search::Row| vec![json!(r.key), json!(r.clicks), json!(r.impressions), json!(round(r.ctr as f64, 4)), json!(round(r.position as f64, 1))];
        add("Search by day", head(&["Date", "Clicks", "Impressions", "CTR", "Position"]), g.dates.iter().map(sc).collect());
        add("Search queries", head(&["Query", "Clicks", "Impressions", "CTR", "Position"]), g.queries.iter().take(2000).map(sc).collect());
        add("Search pages", head(&["Page", "Clicks", "Impressions", "CTR", "Position"]), g.pages.iter().take(2000).map(sc).collect());
    }
    if let Some(a) = p.analytics.as_ref() {
        let ga = |r: &GaRow| vec![json!(r.key), json!(r.sessions), json!(r.users), json!(round(r.engagement as f64, 4)), json!(round(r.conversions, 2)), json!(round(r.revenue, 2))];
        let h = |first: &str| head(&[first, "Sessions", "Users", "Engagement rate", "Key events", "Revenue"]);
        add("Analytics by day", h("Date"), a.days.iter().map(ga).collect());
        add("Analytics channels", h("Channel"), a.channels.iter().map(ga).collect());
        add("Analytics landing pages", h("Landing page"), a.pages.iter().take(1000).map(ga).collect());
    }
    if let Some(a) = p.ads.as_ref() {
        let ad = |r: &AdsRow| vec![json!(r.key), json!(r.impressions), json!(r.clicks), json!(round(r.cost, 2)), json!(round(r.conversions, 2)), json!(round(r.value, 2))];
        let h = |first: &str| head(&[first, "Impressions", "Clicks", "Cost", "Conversions", "Conversion value"]);
        add("Ads by day", h("Date"), a.days.iter().map(ad).collect());
        add("Ads campaigns", h("Campaign"), a.campaigns.iter().map(ad).collect());
        add("Ads keywords", h("Keyword"), a.keywords.iter().take(1000).map(ad).collect());
    }
    add(
        "Rankings",
        head(&["Keyword", "Position", "Previous position", "Monthly searches", "Page"]),
        p.keywords
            .iter()
            .map(|k| vec![json!(k.keyword), k.current().map(|v| json!(v)).unwrap_or(json!("")), k.previous().map(|v| json!(v)).unwrap_or(json!("")), k.volume.map(|v| json!(v)).unwrap_or(json!("")), json!(k.target_url)])
            .collect(),
    );
    add("Site health", head(&["Date", "Health score"]), p.audit_history.iter().map(|(d, h)| vec![json!(d), json!(h)]).collect());
    tabs
}

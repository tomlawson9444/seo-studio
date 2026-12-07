//! Reads a web server's access log and shows how search engine crawlers visit the site: how
//! often Google comes, which pages it reads, and the errors and redirects it runs into.
//! Handles the usual Apache/Nginx formats and IIS (W3C) logs, plain or .gz.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, Read};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LogPage {
    pub path: String,
    /// Google's visits.
    pub hits: u32,
    pub last: String,
    /// The answer Google got on its latest visit.
    pub status: u16,
    /// Visits that got an error (4xx or 5xx).
    pub errors: u32,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LogReport {
    pub files: Vec<String>,
    pub imported: String,
    pub lines: u64,
    pub unreadable: u64,
    /// (crawler, visits) for every crawler seen, busiest first.
    pub bots: Vec<(String, u64)>,
    /// (date, Google visits, other crawler visits) by day.
    pub days: Vec<(String, u32, u32)>,
    /// (status code, Google visits).
    pub statuses: Vec<(u16, u32)>,
    /// Pages Google read, busiest first (at most 2000).
    pub pages: Vec<LogPage>,
    pub google_hits: u64,
    pub google_mobile: u64,
    /// Google visits to scripts, styles, pictures and fonts rather than pages.
    pub google_resources: u64,
    pub human_hits: u64,
}

impl LogReport {
    pub fn is_empty(&self) -> bool {
        self.lines == 0
    }
    pub fn period_label(&self) -> String {
        match (self.days.first(), self.days.last()) {
            (Some(a), Some(b)) => format!("{} – {} ({} days)", crate::search::nice_date(&a.0), crate::search::nice_date(&b.0), self.days.len()),
            _ => "no dates".into(),
        }
    }
    /// Google visits that hit an error, a redirect, or worked.
    pub fn status_split(&self) -> (u32, u32, u32) {
        let mut s = (0, 0, 0);
        for (code, n) in &self.statuses {
            match code {
                200..=299 | 304 => s.0 += n,
                300..=399 => s.1 += n,
                _ => s.2 += n,
            }
        }
        s
    }
    /// Adds another log (a different day's file) to this one.
    pub fn merge(&mut self, o: LogReport) {
        let mut acc = Acc::from_report(std::mem::take(self));
        acc.add_report(o);
        *self = acc.finish();
    }
}

/// What a crawler's user agent says it is (None for people).
pub fn crawler(ua: &str) -> Option<&'static str> {
    let u = ua.to_ascii_lowercase();
    let has = |s: &str| u.contains(s);
    Some(if has("googlebot") || has("google-inspectiontool") || has("storebot-google") {
        "Google"
    } else if has("adsbot-google") || has("mediapartners-google") || has("googleother") || has("google-extended") {
        "Google (other)"
    } else if has("bingbot") || has("msnbot") || has("bingpreview") {
        "Bing"
    } else if has("gptbot") || has("chatgpt") || has("claudebot") || has("claude-") || has("perplexity") || has("ccbot") || has("bytespider") || has("amazonbot") || has("meta-externalagent") {
        "AI crawlers"
    } else if has("applebot") {
        "Apple"
    } else if has("duckduckbot") || has("duckassist") {
        "DuckDuckGo"
    } else if has("yandex") {
        "Yandex"
    } else if has("baiduspider") {
        "Baidu"
    } else if has("bot") || has("crawl") || has("spider") || has("slurp") || has("curl/") || has("wget") || has("python-") || has("go-http") {
        "Other bots"
    } else {
        return None;
    })
}

fn is_resource(path: &str) -> bool {
    let p = path.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    [".js", ".css", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".ico", ".woff", ".woff2", ".ttf", ".avif", ".mp4", ".json", ".xml.gz", ".map"]
        .iter()
        .any(|e| p.ends_with(e))
}

/// One request read from a line.
struct Hit {
    date: String,
    path: String,
    status: u16,
    ua: String,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Apache/Nginx "combined" (or common) format:
/// `1.2.3.4 - - [10/Oct/2026:13:55:36 +0000] "GET /path HTTP/1.1" 200 2326 "ref" "agent"`
fn parse_combined(line: &str) -> Option<Hit> {
    let open = line.find('[')?;
    let close = open + line[open..].find(']')?;
    let stamp = &line[open + 1..close];
    let day: u32 = stamp.get(0..2)?.parse().ok()?;
    let mon = MONTHS.iter().position(|m| stamp.get(3..6).is_some_and(|s| s.eq_ignore_ascii_case(m)))? + 1;
    let year: u32 = stamp.get(7..11)?.parse().ok()?;
    let rest = &line[close + 1..];
    let q1 = rest.find('"')?;
    let q2 = q1 + 1 + rest[q1 + 1..].find('"')?;
    let request = &rest[q1 + 1..q2];
    let mut parts = request.split_whitespace();
    let _method = parts.next()?;
    let path = parts.next().unwrap_or("/").to_string();
    let after = rest[q2 + 1..].trim_start();
    let status: u16 = after.split_whitespace().next()?.parse().ok()?;
    // The user agent is the last quoted field (when there is one).
    let ua = {
        let t = after.trim_end();
        if t.ends_with('"') {
            let body = &t[..t.len() - 1];
            body.rfind('"').map(|i| body[i + 1..].to_string()).unwrap_or_default()
        } else {
            String::new()
        }
    };
    Some(Hit { date: format!("{year:04}-{mon:02}-{day:02}"), path, status, ua })
}

/// IIS / W3C extended format, using the `#Fields:` line.
fn parse_w3c(line: &str, fields: &[String]) -> Option<Hit> {
    let vals: Vec<&str> = line.split_whitespace().collect();
    let get = |name: &str| fields.iter().position(|f| f == name).and_then(|i| vals.get(i).copied());
    let date = get("date")?.to_string();
    if date.len() != 10 {
        return None;
    }
    let mut path = get("cs-uri-stem")?.to_string();
    if let Some(q) = get("cs-uri-query").filter(|q| *q != "-") {
        path = format!("{path}?{q}");
    }
    let status = get("sc-status")?.parse().ok()?;
    let ua = get("cs(user-agent)").unwrap_or("").replace('+', " ");
    Some(Hit { date, path, status, ua })
}

fn open_text(path: &Path) -> Result<Box<dyn std::io::BufRead>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("Couldn't open {}: {e}", path.display()))?;
    let gz = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    Ok(if gz {
        Box::new(std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f)))
    } else {
        Box::new(std::io::BufReader::new(f))
    })
}

/// Whether a file reads like a server access log (checks its first lines).
pub fn looks_like_log(path: &Path) -> bool {
    let Ok(r) = open_text(path) else { return false };
    let mut text = String::new();
    if r.take(64 * 1024).read_to_string(&mut text).is_err() && text.is_empty() {
        return false;
    }
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(30).collect();
    if lines.iter().any(|l| l.starts_with("#Fields:")) {
        return true;
    }
    let ok = lines.iter().filter(|l| parse_combined(l).is_some()).count();
    ok > 0 && ok * 2 >= lines.len().min(20)
}

#[derive(Default)]
struct Acc {
    files: Vec<String>,
    lines: u64,
    unreadable: u64,
    bots: HashMap<String, u64>,
    days: HashMap<String, (u32, u32)>,
    statuses: HashMap<u16, u32>,
    pages: HashMap<String, LogPage>,
    google_hits: u64,
    google_mobile: u64,
    google_resources: u64,
    human_hits: u64,
}

impl Acc {
    fn from_report(r: LogReport) -> Acc {
        let mut a = Acc::default();
        a.add_report(r);
        a
    }
    fn add_report(&mut self, r: LogReport) {
        self.files.extend(r.files);
        self.lines += r.lines;
        self.unreadable += r.unreadable;
        for (b, n) in r.bots {
            *self.bots.entry(b).or_default() += n;
        }
        for (d, g, o) in r.days {
            let e = self.days.entry(d).or_default();
            e.0 += g;
            e.1 += o;
        }
        for (s, n) in r.statuses {
            *self.statuses.entry(s).or_default() += n;
        }
        for p in r.pages {
            let e = self.pages.entry(p.path.clone()).or_insert_with(|| LogPage { path: p.path.clone(), ..Default::default() });
            e.hits += p.hits;
            e.errors += p.errors;
            if p.last >= e.last {
                e.last = p.last;
                e.status = p.status;
            }
        }
        self.google_hits += r.google_hits;
        self.google_mobile += r.google_mobile;
        self.google_resources += r.google_resources;
        self.human_hits += r.human_hits;
    }
    fn add(&mut self, h: Hit) {
        match crawler(&h.ua) {
            Some(bot) => {
                *self.bots.entry(bot.to_string()).or_default() += 1;
                let day = self.days.entry(h.date.clone()).or_default();
                if bot == "Google" {
                    day.0 += 1;
                    self.google_hits += 1;
                    let ua = h.ua.to_ascii_lowercase();
                    if ua.contains("mobile") || ua.contains("android") {
                        self.google_mobile += 1;
                    }
                    *self.statuses.entry(h.status).or_default() += 1;
                    if is_resource(&h.path) {
                        self.google_resources += 1;
                    } else {
                        let e = self.pages.entry(h.path.clone()).or_insert_with(|| LogPage { path: h.path.clone(), ..Default::default() });
                        e.hits += 1;
                        if h.status >= 400 {
                            e.errors += 1;
                        }
                        if h.date >= e.last {
                            e.last = h.date;
                            e.status = h.status;
                        }
                    }
                } else {
                    day.1 += 1;
                }
            }
            None => {
                self.human_hits += 1;
                self.days.entry(h.date).or_default();
            }
        }
    }
    fn finish(self) -> LogReport {
        let mut bots: Vec<(String, u64)> = self.bots.into_iter().collect();
        bots.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut days: Vec<(String, u32, u32)> = self.days.into_iter().map(|(d, (g, o))| (d, g, o)).collect();
        days.sort();
        let mut statuses: Vec<(u16, u32)> = self.statuses.into_iter().collect();
        statuses.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut pages: Vec<LogPage> = self.pages.into_values().collect();
        pages.sort_by(|a, b| b.hits.cmp(&a.hits).then(a.path.cmp(&b.path)));
        // Keep the busiest pages, plus every page that had errors.
        let mut kept: Vec<LogPage> = Vec::new();
        for (i, p) in pages.into_iter().enumerate() {
            if i < 2000 || (p.errors > 0 && kept.len() < 4000) {
                kept.push(p);
            }
        }
        let mut files = self.files;
        files.dedup();
        LogReport {
            files,
            imported: crate::model::today(),
            lines: self.lines,
            unreadable: self.unreadable,
            bots,
            days,
            statuses,
            pages: kept,
            google_hits: self.google_hits,
            google_mobile: self.google_mobile,
            google_resources: self.google_resources,
            human_hits: self.human_hits,
        }
    }
}

/// Reads one access log file.
pub fn read(path: &Path) -> Result<LogReport, String> {
    let r = open_text(path)?;
    let mut acc = Acc { files: vec![path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()], ..Default::default() };
    let mut fields: Vec<String> = Vec::new();
    let mut buf = Vec::new();
    let mut r = r;
    loop {
        buf.clear();
        match r.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => {
                if acc.lines == 0 {
                    return Err(format!("Couldn't read {}: {e}", path.display()));
                }
                break;
            }
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        if let Some(f) = line.strip_prefix("#Fields:") {
            fields = f.split_whitespace().map(|s| s.to_ascii_lowercase()).collect();
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        acc.lines += 1;
        let hit = if fields.is_empty() { parse_combined(line) } else { parse_w3c(line, &fields) };
        match hit {
            Some(h) => acc.add(h),
            None => acc.unreadable += 1,
        }
    }
    if acc.lines == 0 || acc.unreadable * 2 > acc.lines {
        return Err("That file doesn't look like a web server access log. Ask your web host for the raw access log (often access.log or access_log.gz).".into());
    }
    Ok(acc.finish())
}

/// A made-up month of visits for the demo project.
pub fn sample() -> LogReport {
    let today_days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(20_790);
    let pages: [(&str, u32, u16); 12] = [
        ("/", 9, 200),
        ("/bread/sourdough", 6, 200),
        ("/cakes", 4, 200),
        ("/order", 3, 200),
        ("/blog/sourdough-starter", 3, 200),
        ("/blog/gluten-free", 2, 200),
        ("/recipes/sourdough", 2, 301),
        ("/old-menu.pdf", 1, 404),
        ("/cakes?sort=price&page=2", 2, 200),
        ("/cakes?sort=name&page=3", 2, 200),
        ("/blog/rye", 1, 200),
        ("/shop/cart", 1, 500),
    ];
    let mut acc = Acc { files: vec!["access.log (demo)".into()], ..Default::default() };
    for i in 0..30i64 {
        let (y, m, d) = crate::model::civil_from_days(today_days - 30 + i);
        let date = format!("{y:04}-{m:02}-{d:02}");
        for (j, (path, per, status)) in pages.iter().enumerate() {
            let n = per + ((i as u32 * 7 + j as u32 * 3) % 3);
            for k in 0..n {
                if (j == 7 || j == 11) && (i + k as i64) % 3 != 0 {
                    continue;
                }
                let ua = if k % 4 == 0 { "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)" } else { "Mozilla/5.0 (Linux; Android 6.0.1; Nexus 5X) Chrome/120 Mobile Safari/537.36 (compatible; Googlebot/2.1)" };
                acc.lines += 1;
                acc.add(Hit { date: date.clone(), path: path.to_string(), status: *status, ua: ua.into() });
            }
        }
        for (k, (bot, n)) in [("bingbot/2.0", 11), ("GPTBot/1.1", 6), ("AhrefsBot/7.0", 4), ("Applebot/0.1", 2)].iter().enumerate() {
            for _ in 0..(n + (i as u32 + k as u32) % 4) {
                acc.lines += 1;
                acc.add(Hit { date: date.clone(), path: "/".into(), status: 200, ua: format!("Mozilla/5.0 (compatible; {bot})") });
            }
        }
        for r in ["/app.js", "/style.css", "/images/loaf.webp"] {
            acc.lines += 1;
            acc.add(Hit { date: date.clone(), path: r.into(), status: 200, ua: "Googlebot-Image/1.0 Googlebot".into() });
        }
        for _ in 0..(140 + (i as u32 * 13) % 60) {
            acc.lines += 1;
            acc.add(Hit { date: date.clone(), path: "/".into(), status: 200, ua: "Mozilla/5.0 (Windows NT 10.0) Firefox/133.0".into() });
        }
    }
    acc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_combined_and_w3c() {
        let h = parse_combined(r#"66.249.66.1 - - [05/Dec/2026:10:01:02 +0000] "GET /cakes?page=2 HTTP/1.1" 404 512 "-" "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)""#).unwrap();
        assert_eq!((h.date.as_str(), h.path.as_str(), h.status), ("2026-12-05", "/cakes?page=2", 404));
        assert_eq!(crawler(&h.ua), Some("Google"));
        let f: Vec<String> = "date time s-ip cs-method cs-uri-stem cs-uri-query s-port cs-username c-ip cs(user-agent) sc-status".split(' ').map(String::from).collect();
        let w = parse_w3c("2026-12-05 10:01:02 10.0.0.1 GET /order - 443 - 1.2.3.4 Mozilla/5.0+(compatible;+bingbot/2.0) 200", &f).unwrap();
        assert_eq!((w.path.as_str(), w.status), ("/order", 200));
        assert_eq!(crawler(&w.ua), Some("Bing"));
        assert_eq!(crawler("Mozilla/5.0 (Windows NT 10.0) Firefox/133.0"), None);

        let dir = std::env::temp_dir().join(format!("seo-logs-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("access.log");
        std::fs::write(&p, "1.1.1.1 - - [05/Dec/2026:10:00:00 +0000] \"GET / HTTP/1.1\" 200 10 \"-\" \"Googlebot/2.1\"\n1.1.1.2 - - [06/Dec/2026:10:00:00 +0000] \"GET /a HTTP/1.1\" 301 10 \"-\" \"Firefox\"\n").unwrap();
        assert!(looks_like_log(&p));
        let r = read(&p).unwrap();
        assert_eq!((r.google_hits, r.human_hits, r.days.len()), (1, 1, 2));
        let mut r2 = r.clone();
        r2.merge(r);
        assert_eq!(r2.google_hits, 2);
        assert_eq!(r2.pages[0].hits, 2);
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
        assert!(sample().google_hits > 100);
    }
}

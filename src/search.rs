//! Real Google Search data, brought in from a Search Console "Performance" export.
//!
//! In Search Console, Export → Download CSV gives a zip holding Queries.csv, Pages.csv,
//! Dates.csv, Devices.csv and Countries.csv (one file each when exported separately). Each
//! table has a name column followed by clicks, impressions, CTR and position. Tables are
//! recognised by what's in them, not their names, so exports in other languages work too.

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};

/// One row of a table: a search, page, day, device or country.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Row {
    pub key: String,
    pub clicks: u32,
    pub impressions: u32,
    /// Click rate, 0..1.
    pub ctr: f32,
    pub position: f32,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct SearchData {
    /// Name of the file it came from.
    pub file: String,
    /// When it was brought in.
    pub imported: String,
    pub queries: Vec<Row>,
    pub pages: Vec<Row>,
    /// One row per day; key is YYYY-MM-DD.
    pub dates: Vec<Row>,
    pub devices: Vec<Row>,
    pub countries: Vec<Row>,
}

/// Totals over the whole period.
pub struct Totals {
    pub clicks: u64,
    pub impressions: u64,
    pub ctr: f32,
    pub position: f32,
}

/// A search close to the top of Google, with the clicks it could bring.
pub struct Opportunity<'a> {
    pub row: &'a Row,
    pub extra_clicks: u32,
}

/// Roughly the share of people who click a result at this position (an industry average).
pub fn expected_ctr(position: f32) -> f32 {
    const CURVE: [f32; 10] = [0.28, 0.155, 0.10, 0.07, 0.053, 0.042, 0.034, 0.028, 0.024, 0.021];
    match position {
        p if p < 1.0 => CURVE[0],
        p if p <= 10.0 => {
            let i = (p.floor() as usize - 1).min(9);
            let next = CURVE[(i + 1).min(9)];
            CURVE[i] + (next - CURVE[i]) * (p - p.floor())
        }
        p if p <= 20.0 => 0.012,
        _ => 0.004,
    }
}

impl SearchData {
    pub fn is_empty(&self) -> bool {
        self.queries.is_empty() && self.pages.is_empty() && self.dates.is_empty()
    }

    /// First and last day in the export.
    pub fn period(&self) -> Option<(String, String)> {
        let first = self.dates.iter().map(|d| &d.key).min()?;
        let last = self.dates.iter().map(|d| &d.key).max()?;
        Some((first.clone(), last.clone()))
    }

    /// "3 Sep – 2 Dec 2026 (91 days)", or an empty string without dates.
    pub fn period_label(&self) -> String {
        match self.period() {
            Some((a, b)) => format!("{} – {} ({} days)", nice_date(&a), nice_date(&b), self.dates.len()),
            None => String::new(),
        }
    }

    pub fn totals(&self) -> Totals {
        // Days add up to the true totals; the query table leaves out rare (private) searches.
        let rows = if !self.dates.is_empty() { &self.dates } else if !self.pages.is_empty() { &self.pages } else { &self.queries };
        let clicks: u64 = rows.iter().map(|r| r.clicks as u64).sum();
        let impressions: u64 = rows.iter().map(|r| r.impressions as u64).sum();
        let weighted: f64 = rows.iter().map(|r| r.position as f64 * r.impressions as f64).sum();
        Totals {
            clicks,
            impressions,
            ctr: if impressions > 0 { clicks as f32 / impressions as f32 } else { 0.0 },
            position: if impressions > 0 { (weighted / impressions as f64) as f32 } else { 0.0 },
        }
    }

    /// Searches where you're on page one or two but not in the top three, best chances first.
    pub fn quick_wins(&self) -> Vec<Opportunity<'_>> {
        let min_impr = self.min_impressions();
        let target = expected_ctr(3.0);
        let mut v: Vec<Opportunity> = self
            .queries
            .iter()
            .filter(|r| r.position > 3.5 && r.position <= 20.0 && r.impressions >= min_impr)
            .map(|r| Opportunity { row: r, extra_clicks: ((target - r.ctr).max(0.0) * r.impressions as f32).round() as u32 })
            .filter(|o| o.extra_clicks > 0)
            .collect();
        v.sort_by(|a, b| b.extra_clicks.cmp(&a.extra_clicks).then(a.row.key.cmp(&b.row.key)));
        v
    }

    /// Pages seen a lot in Google but clicked much less than usual for where they rank.
    pub fn low_ctr_pages(&self) -> Vec<Opportunity<'_>> {
        let min_impr = self.min_impressions().max(50);
        let mut v: Vec<Opportunity> = self
            .pages
            .iter()
            .filter(|r| r.impressions >= min_impr && r.position <= 10.0 && r.ctr < expected_ctr(r.position) * 0.5)
            .map(|r| Opportunity { row: r, extra_clicks: ((expected_ctr(r.position) - r.ctr).max(0.0) * r.impressions as f32).round() as u32 })
            .collect();
        v.sort_by(|a, b| b.extra_clicks.cmp(&a.extra_clicks).then(a.row.key.cmp(&b.row.key)));
        v
    }

    /// Clicks per day, labelled "3 Dec", for charts.
    pub fn clicks_by_day(&self) -> Vec<(String, u32)> {
        self.dates.iter().map(|r| (short_date(&r.key), r.clicks)).collect()
    }

    /// Ignore searches seen so rarely that they're noise.
    fn min_impressions(&self) -> u32 {
        let total = self.totals().impressions;
        ((total / 2000) as u32).clamp(10, 200)
    }

    /// The Google position for a search, if it's in the export.
    pub fn position_of(&self, query: &str) -> Option<f32> {
        self.queries.iter().find(|r| r.key.eq_ignore_ascii_case(query.trim())).map(|r| r.position)
    }

    /// Adds the tables another (single-table) export has, replacing the ones it replaces.
    pub fn merge(&mut self, other: SearchData) {
        for (mine, theirs) in [
            (&mut self.queries, other.queries),
            (&mut self.pages, other.pages),
            (&mut self.dates, other.dates),
            (&mut self.devices, other.devices),
            (&mut self.countries, other.countries),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        self.file = other.file;
        self.imported = other.imported;
    }
}

/// "2026-12-03" → "3 Dec".
pub fn short_date(d: &str) -> String {
    let n = nice_date(d);
    n.rsplit_once(' ').map(|(a, _)| a.to_string()).filter(|_| n != d).unwrap_or(n)
}

/// "2026-12-03" → "3 Dec 2026".
pub fn nice_date(d: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<&str> = d.split('-').collect();
    match parts.as_slice() {
        [y, m, day] => match (m.parse::<usize>(), day.parse::<u32>()) {
            (Ok(m), Ok(day)) if (1..=12).contains(&m) => format!("{day} {} {y}", M[m - 1]),
            _ => d.to_string(),
        },
        _ => d.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// Reading exports

/// Reads a Search Console export: its zip, or one of the CSV files from it.
pub fn import(path: &Path) -> Result<SearchData, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Couldn't open the file: {e}"))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut data = SearchData { file: name.clone(), imported: crate::model::today(), ..Default::default() };
    if bytes.starts_with(b"PK") {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("This zip file couldn't be read: {e}"))?;
        let names: Vec<String> = zip.file_names().map(String::from).collect();
        if names.iter().any(|n| n.starts_with("xl/")) {
            return Err("This is an Excel file. In Search Console choose Export → Download CSV instead.".into());
        }
        for n in names {
            if !n.to_lowercase().ends_with(".csv") {
                continue;
            }
            let mut f = zip.by_name(&n).map_err(|e| e.to_string())?;
            let mut raw = Vec::new();
            f.read_to_end(&mut raw).map_err(|e| e.to_string())?;
            add_table(&mut data, &n, &String::from_utf8_lossy(&raw));
        }
    } else {
        let text = String::from_utf8_lossy(&bytes);
        if text.trim_start().starts_with('<') || text.contains('\0') {
            return Err("This isn't a Search Console export. Choose Export → Download CSV in Search Console.".into());
        }
        add_table(&mut data, &name, &text);
    }
    if data.is_empty() {
        return Err("No searches, pages or dates were found in this file. Export the Performance report from Search Console as CSV.".into());
    }
    Ok(data)
}

/// Search Console, Analytics and Ads downloads in the Downloads folder, newest first.
pub fn find_exports() -> Vec<PathBuf> {
    let Some(dir) = dirs::download_dir() else { return vec![] };
    let Ok(read) = std::fs::read_dir(dir) else { return vec![] };
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = read
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let n = p.file_name()?.to_string_lossy().to_lowercase();
            let ext_ok = n.ends_with(".zip") || n.ends_with(".csv");
            let looks = ["performance", "search", "queries", "pages", "analytics", "acquisition", "traffic", "landing", "report", "campaign", "keyword", "ads"]
                .iter()
                .any(|w| n.contains(w));
            (ext_ok && looks && !n.starts_with("seo-")).then(|| (e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(8).map(|(_, p)| p).collect()
}

#[derive(PartialEq)]
enum Kind {
    Queries,
    Pages,
    Dates,
    Devices,
    Countries,
    Skip,
}

fn add_table(data: &mut SearchData, file_name: &str, text: &str) {
    let rows = parse_csv(text.trim_start_matches('\u{feff}'));
    let Some((header, body)) = rows.split_first() else { return };
    if header.len() < 5 || body.is_empty() {
        return;
    }
    let (kind, rows) = (classify(file_name, header, body), body);
    let col = |names: &[&str], fallback: usize| -> usize {
        header.iter().position(|h| names.iter().any(|n| h.trim().eq_ignore_ascii_case(n))).unwrap_or(fallback)
    };
    let (c_clicks, c_impr, c_ctr, c_pos) = (col(&["Clicks"], 1), col(&["Impressions"], 2), col(&["CTR"], 3), col(&["Position"], 4));
    let parsed: Vec<Row> = rows
        .iter()
        .filter(|r| r.len() > c_pos.max(c_ctr).max(c_impr).max(c_clicks) && !r[0].trim().is_empty())
        .map(|r| Row {
            key: r[0].trim().to_string(),
            clicks: int(&r[c_clicks]),
            impressions: int(&r[c_impr]),
            ctr: float(&r[c_ctr]) / if r[c_ctr].contains('%') { 100.0 } else { 1.0 },
            position: float(&r[c_pos]),
        })
        .collect();
    let target = match kind {
        Kind::Queries => &mut data.queries,
        Kind::Pages => &mut data.pages,
        Kind::Dates => &mut data.dates,
        Kind::Devices => &mut data.devices,
        Kind::Countries => &mut data.countries,
        Kind::Skip => return,
    };
    *target = parsed;
    if kind == Kind::Dates {
        data.dates.sort_by(|a, b| a.key.cmp(&b.key));
    } else {
        target_sort(match kind {
            Kind::Queries => &mut data.queries,
            Kind::Pages => &mut data.pages,
            Kind::Devices => &mut data.devices,
            _ => &mut data.countries,
        });
    }
}

fn target_sort(rows: &mut [Row]) {
    rows.sort_by(|a, b| b.clicks.cmp(&a.clicks).then(b.impressions.cmp(&a.impressions)));
}

fn classify(file_name: &str, header: &[String], body: &[Vec<String>]) -> Kind {
    let n = file_name.to_lowercase();
    let h = header[0].to_lowercase();
    let first = body[0][0].trim();
    let is_date = first.len() == 10 && first.as_bytes()[4] == b'-' && first.as_bytes()[7] == b'-' && first[..4].parse::<u32>().is_ok();
    if n.contains("appearance") || n.contains("filter") || h.contains("appearance") || h == "filter" {
        Kind::Skip
    } else if is_date {
        Kind::Dates
    } else if first.starts_with("http://") || first.starts_with("https://") || first.starts_with("sc-domain:") {
        Kind::Pages
    } else if body.iter().all(|r| matches!(r[0].trim().to_uppercase().as_str(), "DESKTOP" | "MOBILE" | "TABLET")) || h.contains("device") {
        Kind::Devices
    } else if n.contains("countr") || h.contains("countr") {
        Kind::Countries
    } else {
        Kind::Queries
    }
}

fn int(s: &str) -> u32 {
    s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)
}

fn float(s: &str) -> f32 {
    s.trim().trim_end_matches('%').trim().replace(',', ".").replace(['\u{a0}', ' '], "").parse().unwrap_or(0.0)
}

/// Comma-separated values with "quoted, fields" and "" for a quote mark.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    parse_delimited(text, ',')
}

/// Like `parse_csv` with another separator (Google Ads' spreadsheet downloads use tabs).
pub fn parse_delimited(text: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                if row.iter().any(|f| !f.is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

// ---------------------------------------------------------------------------------------------
// Demo data

pub fn sample() -> SearchData {
    let q = |k: &str, c: u32, i: u32, p: f32| Row { key: k.into(), clicks: c, impressions: i, ctr: c as f32 / i as f32, position: p };
    let queries = vec![
        q("example bakery", 412, 1310, 1.2),
        q("sourdough bread near me", 138, 2950, 4.8),
        q("best sourdough bread", 64, 3820, 8.3),
        q("how to make sourdough starter", 51, 4410, 11.6),
        q("croissants delivery", 47, 1205, 5.9),
        q("birthday cakes to order", 39, 1980, 7.4),
        q("gluten free bread", 22, 2670, 14.2),
        q("bakery open sunday", 31, 640, 3.1),
        q("rye bread recipe", 9, 1520, 17.8),
        q("vegan cakes", 12, 880, 9.6),
        q("cinnamon buns", 18, 530, 6.2),
        q("bread making class", 6, 410, 12.9),
    ];
    let page = |u: &str, c: u32, i: u32, p: f32| q(&format!("https://example-bakery.test{u}"), c, i, p);
    let pages = vec![
        page("/", 520, 3400, 2.1),
        page("/bread/sourdough", 196, 9100, 6.4),
        page("/cakes", 61, 3020, 7.1),
        page("/blog/sourdough-starter", 54, 4600, 11.2),
        page("/order", 48, 1150, 5.0),
        page("/blog/gluten-free", 21, 2700, 14.0),
    ];
    // Six weeks ending yesterday.
    let today_days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(20_790);
    let dates = (0..42i64)
        .map(|i| {
            let (y, m, d) = crate::model::civil_from_days(today_days - 42 + i);
            let wave = ((i as f32 * 0.9).sin() * 4.0) as i32;
            let clicks = (18 + i / 2) as i32 + wave + if i % 7 >= 5 { 6 } else { 0 };
            let impr = (640 + i * 9) as i32 + wave * 25;
            Row { key: format!("{y:04}-{m:02}-{d:02}"), clicks: clicks as u32, impressions: impr as u32, ctr: clicks as f32 / impr as f32, position: 8.4 - i as f32 * 0.04 }
        })
        .collect::<Vec<_>>();
    SearchData {
        file: "demo data".into(),
        imported: crate::model::today(),
        queries,
        pages,
        dates,
        devices: vec![q("MOBILE", 690, 17_400, 7.1), q("DESKTOP", 280, 6_900, 6.2), q("TABLET", 20, 640, 7.9)],
        countries: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tables() {
        let mut d = SearchData::default();
        add_table(&mut d, "Queries.csv", "\u{feff}Top queries,Clicks,Impressions,CTR,Position\n\"bread, fresh\",10,200,5%,4.5\nrolls,3,90,3.33%,12\n");
        add_table(&mut d, "Dates.csv", "Date,Clicks,Impressions,CTR,Position\r\n2026-12-02,4,100,4%,9\r\n2026-12-01,9,190,4.74%,8\r\n");
        add_table(&mut d, "Pages.csv", "Top pages,Clicks,Impressions,CTR,Position\nhttps://a.test/,13,290,4.48%,7\n");
        add_table(&mut d, "Search appearance.csv", "Search Appearance,Clicks,Impressions,CTR,Position\nVideos,1,2,50%,1\n");
        assert_eq!(d.queries.len(), 2);
        assert_eq!(d.queries[0].key, "bread, fresh");
        assert!((d.queries[0].ctr - 0.05).abs() < 1e-4);
        assert_eq!(d.dates[0].key, "2026-12-01");
        assert_eq!(d.pages.len(), 1);
        let t = d.totals();
        assert_eq!((t.clicks, t.impressions), (13, 290));
        assert_eq!(d.period_label(), "1 Dec 2026 – 2 Dec 2026 (2 days)");
    }

    #[test]
    fn finds_quick_wins() {
        let d = sample();
        let w = d.quick_wins();
        assert!(!w.is_empty());
        assert!(w.iter().all(|o| o.row.position > 3.5 && o.row.position <= 20.0));
        assert!(expected_ctr(1.0) > expected_ctr(5.5) && expected_ctr(5.5) > expected_ctr(15.0));
    }
}

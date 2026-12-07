//! DataForSEO v3 client: domain traffic & audience overview, ranked audience keywords with
//! search intent and monthly volumes, and real search-audience competitor overlap.
//! Uses the person's own DataForSEO login and API password (kept in a private file on this computer).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

pub const LOCATIONS: [(u32, &str, &str); 8] = [
    (2826, "United Kingdom", "en"),
    (2840, "United States", "en"),
    (2036, "Australia", "en"),
    (2124, "Canada", "en"),
    (2372, "Ireland", "en"),
    (2276, "Germany", "de"),
    (2250, "France", "fr"),
    (2724, "Spain", "es"),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DataForSeoSettings {
    pub login: String,
    pub password: String,
    pub location_code: u32,
    pub language_code: String,
}

impl Default for DataForSeoSettings {
    fn default() -> Self {
        DataForSeoSettings {
            login: String::new(),
            password: String::new(),
            location_code: 2826,
            language_code: "en".into(),
        }
    }
}

fn path() -> PathBuf {
    dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("seo-studio")
        .join("dataforseo.json")
}

impl DataForSeoSettings {
    pub fn load() -> Self {
        std::fs::read_to_string(path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let p = path();
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, serde_json::to_string_pretty(self).unwrap_or_default()).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn ready(&self) -> bool {
        !self.login.trim().is_empty() && !self.password.trim().is_empty()
    }

    pub fn masked_login(&self) -> String {
        let s = self.login.trim();
        if let Some((user, host)) = s.split_once('@') {
            let head: String = user.chars().take(3).collect();
            format!("{head}…@{host}")
        } else if s.len() > 6 {
            format!("{}…", &s[..4])
        } else {
            s.to_string()
        }
    }

    pub fn location_name(&self) -> &'static str {
        LOCATIONS
            .iter()
            .find(|(code, _, _)| *code == self.location_code)
            .map(|(_, name, _)| *name)
            .unwrap_or("United Kingdom")
    }
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct DfsKeyword {
    pub keyword: String,
    pub volume: u64,
    pub position: u32,
    pub etv: f64,
    pub cpc: f64,
    pub intent: String,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct DfsCompetitor {
    pub domain: String,
    pub shared_keywords: u64,
    pub total_keywords: u64,
    pub etv: f64,
    pub overlap_pct: f32,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct DfsAudienceReport {
    pub target: String,
    pub fetched: String,
    pub location: String,
    pub organic_etv: f64,
    pub paid_etv: f64,
    pub organic_keywords: u64,
    pub paid_keywords: u64,
    pub top3_keywords: u64,
    pub top10_keywords: u64,
    pub estimated_traffic_cost: f64,
    pub intent_counts: Vec<(String, u64)>,
    pub top_keywords: Vec<DfsKeyword>,
    pub competitors: Vec<DfsCompetitor>,
    pub notes: Vec<String>,
}

pub fn normalize_domain(raw: &str) -> String {
    raw.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_lowercase()
}

fn client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(45))
        .user_agent("SEO Studio")
        .build()
        .map_err(|e| format!("Network error: {e}"))
}

fn api_error(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v["tasks"][0]["status_message"]
                .as_str()
                .or_else(|| v["status_message"].as_str())
                .map(String::from)
        })
        .unwrap_or_default();
    match status {
        401 => "DataForSEO didn't accept that login or API password. Check them under Connections → DataForSEO.".into(),
        402 => "Your DataForSEO account doesn't have enough credit for this lookup. Top it up in the DataForSEO dashboard.".into(),
        403 => format!("Your DataForSEO account doesn't have access to this endpoint. {msg}"),
        429 => "Too many DataForSEO requests at once. Try again in a minute.".into(),
        _ => format!("DataForSEO answered with an error ({status}). {msg}"),
    }
}

fn check_task_status(v: &Value) -> Result<(), String> {
    let top_code = v["status_code"].as_u64().unwrap_or(20000);
    if top_code >= 40000 {
        let msg = v["status_message"].as_str().unwrap_or("Unknown error");
        return Err(format!("DataForSEO error ({top_code}): {msg}"));
    }
    if let Some(task) = v["tasks"].as_array().and_then(|a| a.first()) {
        let code = task["status_code"].as_u64().unwrap_or(20000);
        if code >= 40000 {
            let msg = task["status_message"].as_str().unwrap_or("Task failed");
            return Err(format!("DataForSEO error ({code}): {msg}"));
        }
    }
    Ok(())
}

fn post_live(s: &DataForSeoSettings, endpoint: &str, payload: Value) -> Result<Value, String> {
    let resp = client()?
        .post(format!("https://api.dataforseo.com/v3/{endpoint}"))
        .basic_auth(s.login.trim(), Some(s.password.trim()))
        .header("Content-Type", "application/json")
        .body(payload.to_string())
        .send()
        .map_err(|e| format!("Couldn't reach DataForSEO: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.text().unwrap_or_default();
    if status >= 400 {
        return Err(api_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| "Couldn't read DataForSEO's answer.".to_string())?;
    check_task_status(&v)?;
    Ok(v)
}

/// Checks the DataForSEO login and returns a plain-English status with current balance.
pub fn test_connection(s: &DataForSeoSettings) -> Result<String, String> {
    if !s.ready() {
        return Err("Enter your DataForSEO login and API password first.".into());
    }
    let resp = client()?
        .get("https://api.dataforseo.com/v3/appendix/user_data")
        .basic_auth(s.login.trim(), Some(s.password.trim()))
        .send()
        .map_err(|e| format!("Couldn't reach DataForSEO: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.text().unwrap_or_default();
    if status >= 400 {
        return Err(api_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|_| "Couldn't read DataForSEO's answer.".to_string())?;
    check_task_status(&v)?;
    let balance = v["tasks"][0]["result"][0]["money"]["balance"].as_f64();
    Ok(match balance {
        Some(b) => format!("Connected to DataForSEO · balance ${b:.2}"),
        None => "Connected to DataForSEO.".into(),
    })
}

/// Fetches domain traffic, audience keywords/intent and competitor overlap from DataForSEO Labs.
pub fn fetch_audience(s: &DataForSeoSettings, raw_domain: &str) -> Result<DfsAudienceReport, String> {
    if !s.ready() {
        return Err("Add your DataForSEO login and API password under Connections first.".into());
    }
    let target = normalize_domain(raw_domain);
    if target.is_empty() || !target.contains('.') {
        return Err("Enter a website address like example.com first.".into());
    }
    let mut rep = DfsAudienceReport {
        target: target.clone(),
        fetched: crate::model::today(),
        location: s.location_name().into(),
        ..Default::default()
    };

    // 1. Domain Rank Overview (organic & paid traffic + keyword distribution).
    let ov_payload = json!([{
        "target": target,
        "location_code": s.location_code,
        "language_code": s.language_code,
    }]);
    let ov = post_live(s, "dataforseo_labs/google/domain_rank_overview/live", ov_payload)?;
    parse_rank_overview(&ov, &mut rep);

    // 2. Top ranked audience keywords (volumes, CPC, intent, estimated traffic).
    let kw_payload = json!([{
        "target": target,
        "location_code": s.location_code,
        "language_code": s.language_code,
        "limit": 30,
        "order_by": ["ranked_serp_element.serp_item.etv,desc"],
    }]);
    match post_live(s, "dataforseo_labs/google/ranked_keywords/live", kw_payload) {
        Ok(v) => parse_ranked_keywords(&v, &mut rep),
        Err(e) => rep.notes.push(format!("Keywords lookup skipped: {e}")),
    }

    // 3. Competing domains (real search-audience overlap).
    let cmp_payload = json!([{
        "target": target,
        "location_code": s.location_code,
        "language_code": s.language_code,
        "exclude_top_domains": true,
        "limit": 12,
    }]);
    match post_live(s, "dataforseo_labs/google/competitors_domain/live", cmp_payload) {
        Ok(v) => parse_competitors(&v, &mut rep),
        Err(e) => rep.notes.push(format!("Competitor overlap skipped: {e}")),
    }

    Ok(rep)
}

pub fn parse_rank_overview(v: &Value, rep: &mut DfsAudienceReport) {
    let item = &v["tasks"][0]["result"][0]["items"][0];
    let org = &item["metrics"]["organic"];
    let paid = &item["metrics"]["paid"];
    rep.organic_etv = org["etv"].as_f64().unwrap_or(0.0);
    rep.organic_keywords = org["count"].as_u64().unwrap_or(0);
    let pos1 = org["pos_1"].as_u64().unwrap_or(0);
    let pos2_3 = org["pos_2_3"].as_u64().unwrap_or(0);
    let pos4_10 = org["pos_4_10"].as_u64().unwrap_or(0);
    rep.top3_keywords = pos1 + pos2_3;
    rep.top10_keywords = pos1 + pos2_3 + pos4_10;
    rep.estimated_traffic_cost = org["estimated_paid_traffic_cost"].as_f64().unwrap_or(0.0);
    rep.paid_etv = paid["etv"].as_f64().unwrap_or(0.0);
    rep.paid_keywords = paid["count"].as_u64().unwrap_or(0);
}

pub fn parse_ranked_keywords(v: &Value, rep: &mut DfsAudienceReport) {
    let Some(items) = v["tasks"][0]["result"][0]["items"].as_array() else { return };
    let mut intents: HashMap<String, u64> = HashMap::new();
    for it in items {
        let kd = &it["keyword_data"];
        let kw = kd["keyword"].as_str().unwrap_or("").trim().to_string();
        if kw.is_empty() {
            continue;
        }
        let info = &kd["keyword_info"];
        let volume = info["search_volume"].as_u64().unwrap_or(0);
        let cpc = info["cpc"].as_f64().unwrap_or(0.0);
        let serp = &it["ranked_serp_element"]["serp_item"];
        let position = serp["rank_group"].as_u64().unwrap_or(0) as u32;
        let etv = serp["etv"].as_f64().unwrap_or(0.0);
        let raw_intent = kd["search_intent_info"]["main_intent"].as_str().unwrap_or("");
        let intent = nice_intent(raw_intent, &kw);
        *intents.entry(intent.clone()).or_insert(0) += 1;
        rep.top_keywords.push(DfsKeyword { keyword: kw, volume, position, etv, cpc, intent });
    }
    let mut ic: Vec<(String, u64)> = intents.into_iter().collect();
    ic.sort_by(|a, b| b.1.cmp(&a.1));
    rep.intent_counts = ic;
}

fn nice_intent(raw: &str, kw: &str) -> String {
    match raw.to_lowercase().as_str() {
        "transactional" => "Transactional".into(),
        "commercial" => "Commercial".into(),
        "informational" => "Informational".into(),
        "navigational" => "Navigational".into(),
        _ => crate::keywords::intent_of(kw).label().into(),
    }
}

pub fn parse_competitors(v: &Value, rep: &mut DfsAudienceReport) {
    let Some(items) = v["tasks"][0]["result"][0]["items"].as_array() else { return };
    let base_kws = rep.organic_keywords.max(1);
    for it in items {
        let domain = it["domain"].as_str().unwrap_or("").trim().to_lowercase();
        if domain.is_empty() || domain == rep.target {
            continue;
        }
        let shared = it["intersections"].as_u64().unwrap_or(0);
        let total = it["full_domain_metrics"]["organic"]["count"].as_u64().unwrap_or(shared);
        let etv = it["full_domain_metrics"]["organic"]["etv"].as_f64().unwrap_or(0.0);
        let union = (base_kws + total).saturating_sub(shared).max(1);
        let overlap_pct = (shared as f32 / union as f32).clamp(0.0, 1.0);
        rep.competitors.push(DfsCompetitor { domain, shared_keywords: shared, total_keywords: total, etv, overlap_pct });
    }
    rep.competitors.sort_by(|a, b| b.shared_keywords.cmp(&a.shared_keywords));
}

/// Sample DataForSEO audience report for the demo project.
pub fn sample() -> DfsAudienceReport {
    let kw = |k: &str, vol: u64, pos: u32, etv: f64, cpc: f64, intent: &str| DfsKeyword {
        keyword: k.into(),
        volume: vol,
        position: pos,
        etv,
        cpc,
        intent: intent.into(),
    };
    DfsAudienceReport {
        target: "example-bakery.test".into(),
        fetched: crate::model::today(),
        location: "United Kingdom".into(),
        organic_etv: 4820.0,
        paid_etv: 610.0,
        organic_keywords: 342,
        paid_keywords: 24,
        top3_keywords: 28,
        top10_keywords: 94,
        estimated_traffic_cost: 2940.0,
        intent_counts: vec![
            ("Informational".into(), 18),
            ("Transactional".into(), 7),
            ("Commercial".into(), 4),
            ("Navigational".into(), 1),
        ],
        top_keywords: vec![
            kw("sourdough bread recipe", 18100, 4, 1420.0, 0.35, "Informational"),
            kw("birthday cake delivery", 4400, 3, 790.0, 1.45, "Transactional"),
            kw("how to make croissants", 6600, 5, 580.0, 0.28, "Informational"),
            kw("gluten free cake", 12100, 8, 410.0, 1.12, "Commercial"),
            kw("bakery near me", 90500, 12, 340.0, 0.95, "Transactional"),
            kw("best pastry flour", 2400, 6, 210.0, 0.62, "Commercial"),
            kw("rye bread benefits", 1900, 9, 130.0, 0.22, "Informational"),
        ],
        competitors: vec![
            DfsCompetitor { domain: "rival-bakehouse.test".into(), shared_keywords: 118, total_keywords: 520, etv: 7400.0, overlap_pct: 0.16 },
            DfsCompetitor { domain: "bread-co.test".into(), shared_keywords: 84, total_keywords: 410, etv: 5100.0, overlap_pct: 0.13 },
            DfsCompetitor { domain: "springfield-cakes.test".into(), shared_keywords: 61, total_keywords: 230, etv: 2900.0, overlap_pct: 0.12 },
        ],
        notes: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dataforseo_v3_responses() {
        assert_eq!(normalize_domain("https://www.Example.com/cakes?a=1"), "example.com");
        let mut rep = DfsAudienceReport { target: "example.com".into(), ..Default::default() };
        let ov = json!({"status_code": 20000, "tasks": [{"status_code": 20000, "result": [{"items": [{"metrics": {"organic": {"etv": 1520.5, "count": 210, "pos_1": 10, "pos_2_3": 15, "pos_4_10": 40, "estimated_paid_traffic_cost": 980.0}, "paid": {"etv": 120.0, "count": 8}}}]}]}]});
        parse_rank_overview(&ov, &mut rep);
        assert_eq!(rep.organic_keywords, 210);
        assert_eq!(rep.top3_keywords, 25);
        assert_eq!(rep.top10_keywords, 65);
        assert!((rep.organic_etv - 1520.5).abs() < 0.1);

        let kws = json!({"status_code": 20000, "tasks": [{"status_code": 20000, "result": [{"items": [
            {"keyword_data": {"keyword": "birthday cake delivery", "keyword_info": {"search_volume": 4400, "cpc": 1.4}, "search_intent_info": {"main_intent": "transactional"}}, "ranked_serp_element": {"serp_item": {"rank_group": 3, "etv": 610.0}}}
        ]}]}]});
        parse_ranked_keywords(&kws, &mut rep);
        assert_eq!(rep.top_keywords.len(), 1);
        assert_eq!(rep.top_keywords[0].intent, "Transactional");
        assert_eq!(rep.top_keywords[0].volume, 4400);

        let cmp = json!({"status_code": 20000, "tasks": [{"status_code": 20000, "result": [{"items": [
            {"domain": "rival.com", "intersections": 45, "full_domain_metrics": {"organic": {"count": 300, "etv": 4200.0}}}
        ]}]}]});
        parse_competitors(&cmp, &mut rep);
        assert_eq!(rep.competitors.len(), 1);
        assert_eq!(rep.competitors[0].shared_keywords, 45);
        assert!(rep.competitors[0].overlap_pct > 0.05);
    }
}

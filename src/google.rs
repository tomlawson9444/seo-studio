//! Connecting a Google account: sign-in in the browser (OAuth for installed apps, with PKCE and
//! a one-time local address to receive the answer), then reading Search Console, Google Analytics
//! and Google Ads, sending tables to Google Sheets, and making Looker Studio report links.
//!
//! Google only lets apps it knows ask for this access, so the person creates their own free
//! "OAuth client" (Desktop app) in Google Cloud and pastes its ID and secret here. Google Ads
//! also needs a developer token from the Ads API Center of a manager account.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::search::{Row, SearchData};
use crate::sources::{AdsData, AdsRow, AnalyticsData, GaRow, add_days};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

/// The account connection, kept in its own file beside the app's data (never in reports).
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Account {
    pub client_id: String,
    pub client_secret: String,
    /// Google Ads API developer token (from a manager account's API Center).
    pub ads_developer_token: String,
    pub refresh_token: String,
    pub email: String,
    /// The access that was granted, space-separated.
    pub scopes: String,
    pub connected_on: String,
}

/// What to ask access for.
#[derive(Clone, Copy)]
pub struct Services {
    pub search: bool,
    pub analytics: bool,
    pub ads: bool,
    pub sheets: bool,
}

pub const SCOPE_SEARCH: &str = "https://www.googleapis.com/auth/webmasters.readonly";
pub const SCOPE_ANALYTICS: &str = "https://www.googleapis.com/auth/analytics.readonly";
pub const SCOPE_ADS: &str = "https://www.googleapis.com/auth/adwords";
pub const SCOPE_SHEETS: &str = "https://www.googleapis.com/auth/drive.file";

impl Account {
    fn path() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("seo-studio").join("google.json"))
    }

    pub fn load() -> Account {
        Self::path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Saves it readable by this user only.
    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let tmp = p.with_extension("json.tmp");
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        if let Ok(mut f) = opts.open(&tmp) {
            if f.write_all(text.as_bytes()).is_ok() {
                drop(f);
                let _ = std::fs::rename(&tmp, &p);
            }
        }
    }

    pub fn connected(&self) -> bool {
        !self.refresh_token.is_empty()
    }

    pub fn has_setup(&self) -> bool {
        !self.client_id.trim().is_empty() && !self.client_secret.trim().is_empty()
    }

    pub fn can(&self, scope: &str) -> bool {
        self.scopes.split_whitespace().any(|s| s == scope)
    }

    /// Forget the sign-in (the setup stays). Also tells Google to cancel it.
    pub fn disconnect(&mut self) {
        if !self.refresh_token.is_empty() {
            let token = self.refresh_token.clone();
            std::thread::spawn(move || {
                let _ = client().post("https://oauth2.googleapis.com/revoke").header("Content-Type", "application/x-www-form-urlencoded").body(form(&[("token", &token)])).send();
            });
        }
        self.refresh_token.clear();
        self.email.clear();
        self.scopes.clear();
        self.connected_on.clear();
    }
}

fn client() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().timeout(Duration::from_secs(90)).user_agent("SEO Studio").build().expect("an HTTP client")
}

fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs).finish()
}

fn b64url(bytes: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..(c.len() + 1) {
            out.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
        }
    }
    out
}

fn random_text(bytes: usize) -> String {
    let mut b = vec![0u8; bytes];
    if getrandom::fill(&mut b).is_err() {
        // Extremely unlikely; fall back to the clock mixed through SHA-256.
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        b = Sha256::digest(format!("{t}{:p}", &b).as_bytes()).to_vec();
    }
    b64url(&b)
}

/// Opens a web address in the person's browser.
pub fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    let _ = r;
}

/// Google's message from an error answer, in plain words where we know it.
fn google_error(status: u16, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let msg = v["error"]["message"].as_str().or(v["error_description"].as_str()).or(v["error"].as_str()).unwrap_or("").to_string();
    let detail = v["error"]["details"]
        .as_array()
        .and_then(|d| d.iter().find_map(|e| e["errors"].as_array()?.first()?["message"].as_str().map(String::from)))
        .unwrap_or_default();
    let msg = if !detail.is_empty() { detail } else { msg };
    let code = v["error"].as_str().unwrap_or("");
    let msg = msg.trim_end_matches('.').to_string();
    match status {
        _ if code == "invalid_client" => "Google doesn't recognise the Client ID or Client secret. Copy them again from Google Auth Platform → Clients.".into(),
        _ if code == "invalid_grant" => "Google has signed SEO Studio out (this happens after 7 days while your Google Cloud app is in Testing). Connect again.".into(),
        400 if msg.contains("invalid_grant") || msg.to_lowercase().contains("expired or revoked") => {
            "Google has signed SEO Studio out (this happens after 7 days while your Google Cloud app is in Testing). Connect again.".into()
        }
        401 => format!("Google didn't accept the sign-in: {msg}. Try connecting again."),
        403 if msg.contains("has not been used") || msg.contains("is disabled") => {
            format!("This API isn't switched on in your Google Cloud project yet. Open APIs & Services → Library there and enable it. ({msg})")
        }
        403 => format!("Google refused: {msg}"),
        404 => format!("Not found: {msg}"),
        429 => "Google says too many requests — wait a minute and try again.".into(),
        _ if msg.is_empty() => format!("Google answered with error {status}."),
        _ => format!("{msg}."),
    }
}

fn send(req: reqwest::blocking::RequestBuilder) -> Result<Value, String> {
    let resp = req.send().map_err(|e| format!("Couldn't reach Google: {e}"))?;
    let status = resp.status().as_u16();
    let body = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(google_error(status, &body));
    }
    if body.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&body).map_err(|e| format!("Google's answer couldn't be read: {e}"))
}

fn get(token: &str, url: &str) -> Result<Value, String> {
    send(client().get(url).bearer_auth(token))
}

fn post(token: &str, url: &str, body: &Value) -> Result<Value, String> {
    send(client().post(url).bearer_auth(token).header("Content-Type", "application/json").body(body.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Signing in

/// Opens Google's sign-in page and waits (up to five minutes) for the answer on a local address.
/// Blocking: run it on a worker thread.
pub fn sign_in(mut acc: Account, services: Services, cancel: &AtomicBool) -> Result<Account, String> {
    let (id, secret) = (acc.client_id.trim().to_string(), acc.client_secret.trim().to_string());
    if id.is_empty() || secret.is_empty() {
        return Err("Paste your Client ID and Client secret first (see the steps).".into());
    }
    let mut scopes = vec!["openid", "email"];
    for (on, s) in [(services.search, SCOPE_SEARCH), (services.analytics, SCOPE_ANALYTICS), (services.ads, SCOPE_ADS), (services.sheets, SCOPE_SHEETS)] {
        if on {
            scopes.push(s);
        }
    }
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Couldn't open a local address for the sign-in: {e}"))?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
    let verifier = random_text(48);
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    let state = random_text(16);
    let url = url::Url::parse_with_params(
        AUTH_URL,
        &[
            ("client_id", id.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("response_type", "code"),
            ("scope", &scopes.join(" ")),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
            ("access_type", "offline"),
            ("prompt", "consent select_account"),
        ],
    )
    .map_err(|e| e.to_string())?;
    open_url(url.as_str());

    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(300);
    let code = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Connecting was cancelled.".into());
        }
        if Instant::now() > deadline {
            return Err("No answer from Google within five minutes. Try again.".into());
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(150));
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]).to_string();
        let target = req.split_whitespace().nth(1).unwrap_or("/").to_string();
        let params: Vec<(String, String)> = url::Url::parse(&format!("http://localhost{target}")).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default();
        let param = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let (ok, message) = match (param("code"), param("error"), param("state")) {
            (Some(c), _, Some(s)) if s == state => (Some(c), "You're connected. You can close this tab and go back to SEO Studio."),
            (_, Some(_), _) => (None, "Access wasn't given. You can close this tab."),
            _ => {
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                continue;
            }
        };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>SEO Studio</title><body style=\"font:18px system-ui;display:grid;place-items:center;height:90vh;color:#1e2134\"><p>{message}</p>"
        );
        let _ = stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len()).as_bytes());
        match ok {
            Some(c) => break c,
            None => return Err("Google access wasn't given.".into()),
        }
    };

    let v = send(client().post(TOKEN_URL).header("Content-Type", "application/x-www-form-urlencoded").body(form(&[
        ("code", &code),
        ("client_id", &id),
        ("client_secret", &secret),
        ("redirect_uri", &redirect),
        ("grant_type", "authorization_code"),
        ("code_verifier", &verifier),
    ])))?;
    let refresh = v["refresh_token"].as_str().unwrap_or("").to_string();
    let access = v["access_token"].as_str().unwrap_or("").to_string();
    if refresh.is_empty() {
        return Err("Google didn't give a lasting sign-in. Remove SEO Studio's access at myaccount.google.com/permissions and connect again.".into());
    }
    let email = get(&access, "https://openidconnect.googleapis.com/v1/userinfo").ok().and_then(|u| u["email"].as_str().map(String::from)).unwrap_or_default();
    acc.refresh_token = refresh;
    acc.scopes = v["scope"].as_str().unwrap_or("").to_string();
    acc.email = email;
    acc.connected_on = crate::model::today();
    Ok(acc)
}

/// A fresh access key for the next few calls.
pub fn access_token(acc: &Account) -> Result<String, String> {
    if !acc.connected() {
        return Err("Connect your Google account first.".into());
    }
    let v = send(client().post(TOKEN_URL).header("Content-Type", "application/x-www-form-urlencoded").body(form(&[
        ("client_id", acc.client_id.trim()),
        ("client_secret", acc.client_secret.trim()),
        ("refresh_token", &acc.refresh_token),
        ("grant_type", "refresh_token"),
    ])))?;
    v["access_token"].as_str().map(String::from).ok_or_else(|| "Google didn't give an access key.".into())
}

/// (first, last) day for the last `days` days with data (Search Console lags ~2 days).
fn range(days: u32, lag: i64) -> (String, String) {
    let today = crate::model::today();
    let end = add_days(&today, -lag);
    (add_days(&end, -(days as i64 - 1)), end)
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn f(v: &Value) -> f64 {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0)
}

// ---------------------------------------------------------------------------------------------
// Search Console

/// The sites (properties) this account can see.
pub fn search_sites(token: &str) -> Result<Vec<String>, String> {
    let v = get(token, "https://www.googleapis.com/webmasters/v3/sites")?;
    let mut sites: Vec<String> = v["siteEntry"]
        .as_array()
        .map(|a| a.iter().filter(|e| e["permissionLevel"].as_str() != Some("siteUnverifiedUser")).filter_map(|e| e["siteUrl"].as_str().map(String::from)).collect())
        .unwrap_or_default();
    sites.sort();
    Ok(sites)
}

pub fn fetch_search(token: &str, site: &str, days: u32) -> Result<SearchData, String> {
    let (start, end) = range(days, 2);
    let enc: String = url::form_urlencoded::byte_serialize(site.as_bytes()).collect();
    let url = format!("https://www.googleapis.com/webmasters/v3/sites/{enc}/searchAnalytics/query");
    let table = |dim: &str, limit: u32| -> Result<Vec<Row>, String> {
        let v = post(token, &url, &json!({"startDate": start, "endDate": end, "dimensions": [dim], "rowLimit": limit, "dataState": "final"}))?;
        Ok(v["rows"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|r| Row {
                        key: s(&r["keys"][0]),
                        clicks: f(&r["clicks"]) as u32,
                        impressions: f(&r["impressions"]) as u32,
                        ctr: f(&r["ctr"]) as f32,
                        position: f(&r["position"]) as f32,
                    })
                    .collect()
            })
            .unwrap_or_default())
    };
    let mut dates = table("date", 500)?;
    dates.sort_by(|a, b| a.key.cmp(&b.key));
    let mut countries = table("country", 50)?;
    for c in &mut countries {
        c.key = country_name(&c.key);
    }
    Ok(SearchData {
        file: format!("Search Console: {site}"),
        imported: crate::model::today(),
        queries: table("query", 5000)?,
        pages: table("page", 5000)?,
        dates,
        devices: table("device", 10)?,
        countries,
    })
}

fn country_name(code: &str) -> String {
    let names = [
        ("gbr", "United Kingdom"), ("usa", "United States"), ("irl", "Ireland"), ("can", "Canada"), ("aus", "Australia"), ("nzl", "New Zealand"),
        ("ind", "India"), ("deu", "Germany"), ("fra", "France"), ("esp", "Spain"), ("ita", "Italy"), ("nld", "Netherlands"), ("bel", "Belgium"),
        ("swe", "Sweden"), ("nor", "Norway"), ("dnk", "Denmark"), ("pol", "Poland"), ("prt", "Portugal"), ("che", "Switzerland"), ("aut", "Austria"),
        ("zaf", "South Africa"), ("phl", "Philippines"), ("pak", "Pakistan"), ("nga", "Nigeria"), ("are", "United Arab Emirates"), ("sgp", "Singapore"),
        ("bra", "Brazil"), ("mex", "Mexico"), ("jpn", "Japan"),
    ];
    names.iter().find(|(c, _)| *c == code).map(|(_, n)| n.to_string()).unwrap_or_else(|| code.to_uppercase())
}

// ---------------------------------------------------------------------------------------------
// Google Analytics (GA4)

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GaProperty {
    pub account_id: String,
    pub property_id: String,
    pub name: String,
}

pub fn analytics_properties(token: &str) -> Result<Vec<GaProperty>, String> {
    let mut out = Vec::new();
    let mut page = String::new();
    loop {
        let url = format!("https://analyticsadmin.googleapis.com/v1beta/accountSummaries?pageSize=200{}", if page.is_empty() { String::new() } else { format!("&pageToken={page}") });
        let v = get(token, &url)?;
        for a in v["accountSummaries"].as_array().into_iter().flatten() {
            let account_id = s(&a["account"]).trim_start_matches("accounts/").to_string();
            let account_name = s(&a["displayName"]);
            for p in a["propertySummaries"].as_array().into_iter().flatten() {
                out.push(GaProperty {
                    account_id: account_id.clone(),
                    property_id: s(&p["property"]).trim_start_matches("properties/").to_string(),
                    name: format!("{} — {}", account_name, s(&p["displayName"])),
                });
            }
        }
        page = s(&v["nextPageToken"]);
        if page.is_empty() {
            break;
        }
    }
    Ok(out)
}

pub fn fetch_analytics(token: &str, prop: &GaProperty, days: u32) -> Result<AnalyticsData, String> {
    let (start, end) = range(days, 1);
    let url = format!("https://analyticsdata.googleapis.com/v1beta/properties/{}:runReport", prop.property_id);
    let report = |dim: &str, limit: u32| -> Result<Vec<GaRow>, String> {
        let body = json!({
            "dateRanges": [{"startDate": start, "endDate": end}],
            "dimensions": [{"name": dim}],
            "metrics": [{"name": "sessions"}, {"name": "totalUsers"}, {"name": "engagementRate"}, {"name": "keyEvents"}, {"name": "totalRevenue"}],
            "orderBys": [{"metric": {"metricName": "sessions"}, "desc": true}],
            "limit": limit,
        });
        let v = post(token, &url, &body)?;
        Ok(v["rows"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .map(|r| {
                        let m = |i: usize| f(&r["metricValues"][i]["value"]);
                        GaRow { key: s(&r["dimensionValues"][0]["value"]), sessions: m(0) as u64, users: m(1) as u64, engagement: m(2) as f32, conversions: m(3), revenue: m(4) }
                    })
                    .collect()
            })
            .unwrap_or_default())
    };
    let mut days_rows = report("date", 1000)?;
    for r in &mut days_rows {
        r.key = crate::sources::normal_date(&r.key).unwrap_or(r.key.clone());
    }
    days_rows.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(AnalyticsData {
        source: format!("Google Analytics: {}", prop.name),
        imported: crate::model::today(),
        days: days_rows,
        channels: report("sessionDefaultChannelGroup", 50)?,
        pages: report("landingPage", 500)?,
        // Audience breakdowns: optional so properties without Google Signals still succeed.
        ages: report("userAgeBracket", 20).unwrap_or_default(),
        genders: report("userGender", 10).unwrap_or_default(),
        countries: report("country", 50).unwrap_or_default(),
        cities: report("city", 50).unwrap_or_default(),
        devices: report("deviceCategory", 10).unwrap_or_default(),
        new_vs_returning: report("newVsReturning", 10).unwrap_or_default(),
        interests: report("brandingInterest", 30).unwrap_or_default(),
    })
}

// ---------------------------------------------------------------------------------------------
// Google Ads

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AdsAccount {
    /// Customer ID, digits only.
    pub id: String,
    pub name: String,
    /// The manager account it's reached through (sent as login-customer-id), or empty.
    pub login_id: String,
}

impl AdsAccount {
    /// "123-456-7890".
    pub fn pretty_id(&self) -> String {
        let d = &self.id;
        if d.len() == 10 { format!("{}-{}-{}", &d[..3], &d[3..6], &d[6..]) } else { d.clone() }
    }
}

static ADS_VERSION: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The newest Google Ads API version that answers (Google retires old ones every few months).
fn ads_version(token: &str, dev: &str) -> Result<String, String> {
    if let Ok(v) = ADS_VERSION.lock() {
        if !v.is_empty() {
            return Ok(v.clone());
        }
    }
    let mut last = String::new();
    for n in (19..=30).rev() {
        let ver = format!("v{n}");
        let resp = client().get(format!("https://googleads.googleapis.com/{ver}/customers:listAccessibleCustomers")).bearer_auth(token).header("developer-token", dev).send();
        match resp {
            Ok(r) if r.status().as_u16() == 404 => continue,
            Ok(r) if r.status().is_success() => {
                *ADS_VERSION.lock().unwrap() = ver.clone();
                return Ok(ver);
            }
            Ok(r) => {
                let st = r.status().as_u16();
                last = google_error(st, &r.text().unwrap_or_default());
                // Anything but "this version doesn't exist" means we found a live version.
                if st != 404 && !last.to_lowercase().contains("version") {
                    return Err(last);
                }
            }
            Err(e) => return Err(format!("Couldn't reach Google Ads: {e}")),
        }
    }
    Err(if last.is_empty() { "No Google Ads API version answered.".into() } else { last })
}

fn ads_search(token: &str, dev: &str, ver: &str, customer: &str, login: &str, query: &str) -> Result<Vec<Value>, String> {
    let url = format!("https://googleads.googleapis.com/{ver}/customers/{customer}/googleAds:search");
    let mut out = Vec::new();
    let mut page = String::new();
    loop {
        let mut body = json!({ "query": query });
        if !page.is_empty() {
            body["pageToken"] = json!(page);
        }
        let mut req = client().post(&url).bearer_auth(token).header("developer-token", dev).header("Content-Type", "application/json");
        if !login.is_empty() {
            req = req.header("login-customer-id", login);
        }
        let v = send(req.body(body.to_string()))?;
        out.extend(v["results"].as_array().cloned().unwrap_or_default());
        page = s(&v["nextPageToken"]);
        if page.is_empty() || out.len() > 20_000 {
            break;
        }
    }
    Ok(out)
}

/// Every Ads account this sign-in can reach, including the clients of manager accounts.
pub fn ads_accounts(token: &str, dev: &str) -> Result<Vec<AdsAccount>, String> {
    if dev.trim().is_empty() {
        return Err("Google Ads needs a developer token — paste it in the setup first.".into());
    }
    let dev = dev.trim();
    let ver = ads_version(token, dev)?;
    let v = send(client().get(format!("https://googleads.googleapis.com/{ver}/customers:listAccessibleCustomers")).bearer_auth(token).header("developer-token", dev))?;
    let ids: Vec<String> = v["resourceNames"].as_array().into_iter().flatten().filter_map(|r| r.as_str().map(|s| s.trim_start_matches("customers/").to_string())).collect();
    let mut out: Vec<AdsAccount> = Vec::new();
    for id in ids.iter().take(25) {
        let q = "SELECT customer_client.id, customer_client.descriptive_name, customer_client.manager, customer_client.level FROM customer_client WHERE customer_client.level <= 1";
        let Ok(rows) = ads_search(token, dev, &ver, id, id, q) else { continue };
        for r in rows {
            let c = &r["customerClient"];
            if c["manager"].as_bool() == Some(true) {
                continue;
            }
            let cid = s(&c["id"]);
            if cid.is_empty() || out.iter().any(|a| a.id == cid) {
                continue;
            }
            let name = s(&c["descriptiveName"]);
            out.push(AdsAccount { name: if name.is_empty() { format!("Account {cid}") } else { name }, login_id: if &cid == id { String::new() } else { id.clone() }, id: cid });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(out)
}

pub fn fetch_ads(token: &str, dev: &str, acc: &AdsAccount, days: u32) -> Result<AdsData, String> {
    let dev = dev.trim();
    let ver = ads_version(token, dev)?;
    let (start, end) = range(days, 1);
    let when = format!("segments.date BETWEEN '{start}' AND '{end}'");
    let metrics = "metrics.impressions, metrics.clicks, metrics.cost_micros, metrics.conversions, metrics.conversions_value";
    let run = |q: String| ads_search(token, dev, &ver, &acc.id, &acc.login_id, &q);
    let row = |key: String, r: &Value| {
        let m = &r["metrics"];
        AdsRow { key, impressions: f(&m["impressions"]) as u64, clicks: f(&m["clicks"]) as u64, cost: f(&m["costMicros"]) / 1_000_000.0, conversions: f(&m["conversions"]), value: f(&m["conversionsValue"]) }
    };
    let currency = run("SELECT customer.currency_code FROM customer".into())?.first().map(|r| s(&r["customer"]["currencyCode"])).unwrap_or_default();
    let mut days_rows: Vec<AdsRow> = run(format!("SELECT segments.date, {metrics} FROM customer WHERE {when}"))?.iter().map(|r| row(s(&r["segments"]["date"]), r)).collect();
    days_rows.sort_by(|a, b| a.key.cmp(&b.key));
    let mut campaigns: Vec<AdsRow> =
        run(format!("SELECT campaign.name, {metrics} FROM campaign WHERE {when} AND metrics.impressions > 0"))?.iter().map(|r| row(s(&r["campaign"]["name"]), r)).collect();
    campaigns.sort_by(|a, b| b.cost.total_cmp(&a.cost));
    let mut keywords: Vec<AdsRow> = Vec::new();
    for r in run(format!("SELECT ad_group_criterion.keyword.text, {metrics} FROM keyword_view WHERE {when} AND metrics.impressions > 0 ORDER BY metrics.clicks DESC LIMIT 500"))
        .unwrap_or_default()
    {
        let k = row(s(&r["adGroupCriterion"]["keyword"]["text"]), &r);
        match keywords.iter_mut().find(|o| o.key == k.key) {
            Some(o) => {
                o.impressions += k.impressions;
                o.clicks += k.clicks;
                o.cost += k.cost;
                o.conversions += k.conversions;
                o.value += k.value;
            }
            None => keywords.push(k),
        }
    }
    keywords.sort_by(|a, b| b.clicks.cmp(&a.clicks));
    Ok(AdsData { source: format!("Google Ads: {} ({})", acc.name, acc.pretty_id()), imported: crate::model::today(), currency, days: days_rows, campaigns, keywords })
}

// ---------------------------------------------------------------------------------------------
// Google Sheets (the live source for Looker Studio dashboards)

/// A spreadsheet SEO Studio keeps up to date for a project.
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Sheet {
    pub id: String,
    pub url: String,
    /// (tab name, worksheet id)
    pub tabs: Vec<(String, i64)>,
    pub updated: String,
}

/// Writes `tabs` (name, rows with a header first) into the project's spreadsheet, making it
/// (and any missing tabs) the first time. Each tab is cleared first, so it always matches.
pub fn push_sheet(token: &str, existing: Option<&Sheet>, title: &str, tabs: &[(String, Vec<Vec<Value>>)]) -> Result<Sheet, String> {
    let base = "https://sheets.googleapis.com/v4/spreadsheets";
    let read_tabs = |v: &Value| -> Vec<(String, i64)> {
        v["sheets"].as_array().into_iter().flatten().map(|s2| (s(&s2["properties"]["title"]), s2["properties"]["sheetId"].as_i64().unwrap_or(0))).collect()
    };
    let (id, url, mut have) = match existing.filter(|e| !e.id.is_empty()) {
        Some(e) => {
            let v = get(token, &format!("{base}/{}?fields=spreadsheetUrl,sheets.properties", e.id))
                .map_err(|err| if err.starts_with("Not found") { "The project's spreadsheet was deleted or isn't shared with this account. Make a new one.".into() } else { err })?;
            (e.id.clone(), s(&v["spreadsheetUrl"]), read_tabs(&v))
        }
        None => {
            let sheets: Vec<Value> = tabs.iter().map(|(n, _)| json!({"properties": {"title": n}})).collect();
            let v = post(token, base, &json!({"properties": {"title": title}, "sheets": sheets}))?;
            (s(&v["spreadsheetId"]), s(&v["spreadsheetUrl"]), read_tabs(&v))
        }
    };
    let missing: Vec<Value> = tabs.iter().filter(|(n, _)| !have.iter().any(|(h, _)| h == n)).map(|(n, _)| json!({"addSheet": {"properties": {"title": n}}})).collect();
    if !missing.is_empty() {
        let v = post(token, &format!("{base}/{id}:batchUpdate"), &json!({"requests": missing}))?;
        for r in v["replies"].as_array().into_iter().flatten() {
            let p = &r["addSheet"]["properties"];
            have.push((s(&p["title"]), p["sheetId"].as_i64().unwrap_or(0)));
        }
    }
    let quoted = |n: &str| format!("'{}'", n.replace('\'', "''"));
    post(token, &format!("{base}/{id}/values:batchClear"), &json!({"ranges": tabs.iter().map(|(n, _)| quoted(n)).collect::<Vec<_>>()}))?;
    let data: Vec<Value> = tabs.iter().map(|(n, rows)| json!({"range": format!("{}!A1", quoted(n)), "values": rows})).collect();
    post(token, &format!("{base}/{id}/values:batchUpdate"), &json!({"valueInputOption": "USER_ENTERED", "data": data}))?;
    let tabs_out = tabs.iter().filter_map(|(n, _)| have.iter().find(|(h, _)| h == n).cloned()).collect();
    Ok(Sheet { id, url, tabs: tabs_out, updated: crate::model::today() })
}

// ---------------------------------------------------------------------------------------------
// Looker Studio (Linking API: a link that opens a new report already wired to the data)

const LOOKER: &str = "https://lookerstudio.google.com/reporting/create";

fn looker(pairs: Vec<(String, String)>) -> String {
    url::Url::parse_with_params(LOOKER, pairs).map(|u| u.to_string()).unwrap_or_else(|_| LOOKER.into())
}

/// A report on the project's spreadsheet: with a template, every tab becomes data source
/// ds0, ds1... in order; without one, a blank report on the chosen tab.
pub fn looker_sheet(report_name: &str, template: &str, sheet: &Sheet, tab: usize) -> String {
    let mut p = vec![("r.reportName".to_string(), report_name.to_string())];
    let template = template_id(template);
    let chosen: Vec<&(String, i64)> = if template.is_empty() { sheet.tabs.get(tab).into_iter().collect() } else { sheet.tabs.iter().collect() };
    if !template.is_empty() {
        p.push(("c.reportId".into(), template));
    }
    for (i, (name, gid)) in chosen.iter().enumerate() {
        p.push((format!("ds.ds{i}.connector"), "googleSheets".into()));
        p.push((format!("ds.ds{i}.spreadsheetId"), sheet.id.clone()));
        p.push((format!("ds.ds{i}.worksheetId"), gid.to_string()));
        p.push((format!("ds.ds{i}.datasourceName"), name.clone()));
    }
    looker(p)
}

/// A report reading Search Console directly (always live, using Looker's own connector).
pub fn looker_search(report_name: &str, site: &str) -> String {
    looker(vec![
        ("r.reportName".into(), report_name.into()),
        ("ds.ds0.connector".into(), "searchConsole".into()),
        ("ds.ds0.siteUrl".into(), site.into()),
        ("ds.ds0.tableType".into(), "SITE_IMPRESSION".into()),
        ("ds.ds0.searchType".into(), "WEB".into()),
    ])
}

/// A report reading a Google Analytics property directly.
pub fn looker_analytics(report_name: &str, prop: &GaProperty) -> String {
    looker(vec![
        ("r.reportName".into(), report_name.into()),
        ("ds.ds0.connector".into(), "googleAnalytics".into()),
        ("ds.ds0.accountId".into(), prop.account_id.clone()),
        ("ds.ds0.propertyId".into(), prop.property_id.clone()),
    ])
}

/// The report ID from a pasted Looker Studio address (…/reporting/<id>/page/…) or the ID itself.
pub fn template_id(s: &str) -> String {
    let s = s.trim();
    match s.split("/reporting/").nth(1) {
        Some(rest) => rest.split(['/', '?', '#']).next().unwrap_or("").to_string(),
        None => s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64url_and_pkce() {
        assert_eq!(b64url(b"hello"), "aGVsbG8");
        // RFC 7636 appendix B example.
        let v = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        assert_eq!(b64url(&Sha256::digest(v.as_bytes())), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_ne!(random_text(32), random_text(32));
    }

    #[test]
    fn plain_errors() {
        assert!(google_error(401, r#"{"error":"invalid_client","error_description":"The OAuth client was not found."}"#).contains("Client ID"));
        assert!(google_error(400, r#"{"error":"invalid_grant","error_description":"Token has been expired or revoked."}"#).contains("Connect again"));
        let e = google_error(403, r#"{"error":{"code":403,"message":"Google Analytics Data API has not been used in project 1 before or it is disabled.","status":"PERMISSION_DENIED"}}"#);
        assert!(e.contains("enable it"));
    }

    #[test]
    fn looker_links() {
        let sheet = Sheet { id: "abc".into(), url: String::new(), tabs: vec![("Search by day".into(), 0), ("Analytics by day".into(), 77)], updated: String::new() };
        let blank = looker_sheet("Client dashboard", "", &sheet, 1);
        assert!(blank.contains("ds.ds0.worksheetId=77") && !blank.contains("ds1") && !blank.contains("c.reportId"));
        let t = looker_sheet("X", "https://lookerstudio.google.com/reporting/1a2b-3c/page/p_x", &sheet, 0);
        assert!(t.contains("c.reportId=1a2b-3c") && t.contains("ds.ds1.worksheetId=77"));
        assert!(looker_search("X", "sc-domain:example.com").contains("siteUrl=sc-domain%3Aexample.com"));
        assert_eq!(AdsAccount { id: "1234567890".into(), ..Default::default() }.pretty_id(), "123-456-7890");
    }
}

// ---------------------------------------------------------------------------------------------
// Keyword Planner: real monthly searches, competition and bid prices

#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct KeywordMetrics {
    /// Average monthly searches over the last 12 months.
    pub searches: u32,
    /// LOW, MEDIUM or HIGH: how many advertisers bid on it.
    pub competition: String,
    /// 0–100.
    pub competition_index: u32,
    /// Top-of-page bid range, in the account's currency.
    pub low_bid: f64,
    pub high_bid: f64,
    pub currency: String,
    /// Monthly searches, oldest first (up to 12).
    pub trend: Vec<u32>,
    /// Where the figures are for, like "United Kingdom".
    pub place: String,
    pub fetched: String,
}

impl KeywordMetrics {
    /// An amount in this currency: pence shown below 100, whole units above.
    pub fn money(currency: &str, v: f64) -> String {
        let sym = match currency {
            "GBP" => "£",
            "USD" | "AUD" | "CAD" | "NZD" => "$",
            "EUR" => "€",
            "JPY" => "¥",
            "INR" => "₹",
            _ => "",
        };
        let n = if v >= 100.0 {
            let whole = v.round() as u64;
            let s = whole.to_string();
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i > 0 && (s.len() - i) % 3 == 0 {
                    out.push(',');
                }
                out.push(c);
            }
            out
        } else {
            format!("{v:.2}")
        };
        if sym.is_empty() && !currency.is_empty() { format!("{n} {currency}") } else { format!("{sym}{n}") }
    }

    pub fn bid_label(&self) -> String {
        if self.high_bid <= 0.0 {
            return String::new();
        }
        let sym = match self.currency.as_str() {
            "GBP" => "£",
            "USD" | "AUD" | "CAD" | "NZD" => "$",
            "EUR" => "€",
            "JPY" => "¥",
            "INR" => "₹",
            _ => "",
        };
        let c = if sym.is_empty() { format!(" {}", self.currency) } else { String::new() };
        format!("{sym}{:.2}–{sym}{:.2}{c}", self.low_bid, self.high_bid)
    }
}

/// Countries for search figures: (name, Google's location id).
pub const PLACES: &[(&str, &str)] = &[
    ("United Kingdom", "2826"),
    ("United States", "2840"),
    ("Ireland", "2372"),
    ("Canada", "2124"),
    ("Australia", "2036"),
    ("New Zealand", "2554"),
    ("South Africa", "2710"),
    ("India", "2356"),
    ("Germany", "2276"),
    ("France", "2250"),
    ("Spain", "2724"),
    ("Italy", "2380"),
    ("Netherlands", "2528"),
    ("Sweden", "2752"),
    ("All countries", ""),
];

/// Google's language id for a two-letter language code.
pub fn language_id(lang: &str) -> &'static str {
    match lang.trim().to_lowercase().get(0..2).unwrap_or("en") {
        "de" => "1001",
        "fr" => "1002",
        "es" => "1003",
        "it" => "1004",
        "ja" => "1005",
        "da" => "1009",
        "nl" => "1010",
        "no" | "nb" => "1013",
        "pt" => "1014",
        "sv" => "1015",
        "pl" => "1030",
        _ => "1000",
    }
}

fn metrics_of(m: &Value, currency: &str, place: &str) -> KeywordMetrics {
    let micros = |v: &Value| f(v) / 1_000_000.0;
    KeywordMetrics {
        searches: f(&m["avgMonthlySearches"]) as u32,
        competition: s(&m["competition"]),
        competition_index: f(&m["competitionIndex"]) as u32,
        low_bid: micros(&m["lowTopOfPageBidMicros"]),
        high_bid: micros(&m["highTopOfPageBidMicros"]),
        currency: currency.to_string(),
        trend: m["monthlySearchVolumes"].as_array().into_iter().flatten().map(|x| f(&x["monthlySearches"]) as u32).collect::<Vec<_>>().into_iter().rev().take(12).rev().collect(),
        place: place.to_string(),
        fetched: crate::model::today(),
    }
}

/// Figures for `keywords` (up to 5000), and up to `max_ideas` new ideas from `seeds`.
/// Needs a developer token with Basic access: test tokens can't use the Keyword Planner.
pub fn keyword_planner(token: &str, dev: &str, acc: &AdsAccount, keywords: &[String], seeds: &[String], lang: &str, place: &(&str, &str), max_ideas: usize) -> Result<(Vec<(String, KeywordMetrics)>, Vec<(String, KeywordMetrics)>), String> {
    let dev = dev.trim();
    if dev.is_empty() {
        return Err("Search volumes come from Google's Keyword Planner, which needs a Google Ads developer token. Add it under Connections.".into());
    }
    let ver = ads_version(token, dev)?;
    let currency = ads_search(token, dev, &ver, &acc.id, &acc.login_id, "SELECT customer.currency_code FROM customer")
        .ok()
        .and_then(|r| r.first().map(|x| s(&x["customer"]["currencyCode"])))
        .unwrap_or_default();
    let post = |method: &str, body: Value| {
        let mut req = client()
            .post(format!("https://googleads.googleapis.com/{ver}/customers/{}:{method}", acc.id))
            .bearer_auth(token)
            .header("developer-token", dev)
            .header("Content-Type", "application/json");
        if !acc.login_id.is_empty() {
            req = req.header("login-customer-id", &acc.login_id);
        }
        send(req.body(body.to_string())).map_err(|e| {
            if e.to_lowercase().contains("developer token") || e.contains("DEVELOPER_TOKEN") {
                format!("{e} The Keyword Planner needs a developer token with Basic access (apply in your Google Ads manager account under API Center).")
            } else {
                e
            }
        })
    };
    let mut base = json!({ "language": format!("languageConstants/{}", language_id(lang)), "keywordPlanNetwork": "GOOGLE_SEARCH" });
    if !place.1.is_empty() {
        base["geoTargetConstants"] = json!([format!("geoTargetConstants/{}", place.1)]);
    }
    let mut known = Vec::new();
    let mut list: Vec<String> = keywords.iter().map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty() && k.len() <= 80 && k.split_whitespace().count() <= 10).collect();
    list.sort();
    list.dedup();
    for chunk in list.chunks(1000).take(5) {
        let mut body = base.clone();
        body["keywords"] = json!(chunk);
        let v = post("generateKeywordHistoricalMetrics", body)?;
        for r in v["results"].as_array().into_iter().flatten() {
            let m = metrics_of(&r["keywordMetrics"], &currency, place.0);
            let text = s(&r["text"]).to_lowercase();
            // Google answers once for close variants ("cake" / "cakes"); give each the figures.
            for variant in std::iter::once(text).chain(r["closeVariants"].as_array().into_iter().flatten().map(|x| s(x).to_lowercase())) {
                if chunk.contains(&variant) && !known.iter().any(|(k, _): &(String, KeywordMetrics)| *k == variant) {
                    known.push((variant, m.clone()));
                }
            }
        }
    }
    let mut ideas = Vec::new();
    let seeds: Vec<String> = seeds.iter().map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).take(20).collect();
    if !seeds.is_empty() && max_ideas > 0 {
        let mut body = base.clone();
        body["keywordSeed"] = json!({ "keywords": seeds });
        body["includeAdultKeywords"] = json!(false);
        body["pageSize"] = json!(max_ideas.min(1000));
        let v = post("generateKeywordIdeas", body)?;
        for r in v["results"].as_array().into_iter().flatten().take(max_ideas) {
            ideas.push((s(&r["text"]).to_lowercase(), metrics_of(&r["keywordIdeaMetrics"], &currency, place.0)));
        }
    }
    Ok((known, ideas))
}

#[cfg(test)]
mod planner_tests {
    use super::*;

    #[test]
    fn reads_keyword_metrics() {
        let v: Value = serde_json::from_str(r#"{"avgMonthlySearches":"2900","competition":"HIGH","competitionIndex":"78","lowTopOfPageBidMicros":"450000","highTopOfPageBidMicros":"1820000","monthlySearchVolumes":[{"month":"JANUARY","year":"2026","monthlySearches":"2400"},{"month":"FEBRUARY","year":"2026","monthlySearches":"3600"}]}"#).unwrap();
        let m = metrics_of(&v, "GBP", "United Kingdom");
        assert_eq!((m.searches, m.competition.as_str(), m.competition_index, m.trend.clone()), (2900, "HIGH", 78, vec![2400, 3600]));
        assert_eq!(m.bid_label(), "£0.45–£1.82");
        assert_eq!(language_id("fr"), "1002");
    }
}

/// Made-up figures for the demo project (shorter searches get more).
pub fn sample_volumes(keys: &[String]) -> std::collections::BTreeMap<String, KeywordMetrics> {
    let mut out = std::collections::BTreeMap::new();
    for k in keys {
        let k = k.trim().to_lowercase();
        if k.is_empty() {
            continue;
        }
        let h = k.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        let words = k.split_whitespace().count() as u32;
        let base = [22_000, 8_100, 2_400, 880, 320, 140][(words as usize).min(6).saturating_sub(1)];
        let searches = (base as f32 * (0.5 + (h % 100) as f32 / 100.0)) as u32 / 10 * 10;
        let ci = (h / 7) % 100;
        let low = 0.2 + (h % 60) as f64 / 100.0;
        let trend = (0..12).map(|i| (searches as f32 * (0.8 + 0.4 * ((i as f32 + (h % 12) as f32) * 0.52).sin().abs())) as u32).collect();
        out.insert(
            k,
            KeywordMetrics {
                searches,
                competition: if ci > 66 { "HIGH" } else if ci > 33 { "MEDIUM" } else { "LOW" }.into(),
                competition_index: ci,
                low_bid: low,
                high_bid: low * (2.0 + (h % 5) as f64 / 2.0),
                currency: "GBP".into(),
                trend,
                place: "United Kingdom".into(),
                fetched: crate::model::today(),
            },
        );
    }
    out
}

//! The AI writer: drafts, rewrites and ad text from Claude, using the person's own API key
//! (kept in a private file on this computer). Everything it writes is a draft to check.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub api_key: String,
    pub model: String,
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings { api_key: String::new(), model: DEFAULT_MODEL.into() }
    }
}

pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";

fn path() -> PathBuf {
    dirs::data_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from(".")).join("seo-studio").join("ai.json")
}

impl AiSettings {
    pub fn load() -> AiSettings {
        std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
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
        !self.api_key.trim().is_empty()
    }
    /// The key with all but its ends hidden.
    pub fn masked(&self) -> String {
        let k = self.api_key.trim();
        if k.len() < 12 {
            return "••••".into();
        }
        format!("{}…{}", &k[..7], &k[k.len() - 4..])
    }
}

/// Plain words for the service's errors.
fn ai_error(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from)).unwrap_or_default();
    match status {
        401 => "The AI key wasn't accepted. Check it under Connections → AI writing.".into(),
        403 => format!("The AI key isn't allowed to do this. {msg}"),
        404 => format!("That AI model isn't available to this key. {msg}"),
        429 => "Too many AI requests just now, or the account's limit is reached. Try again in a minute.".into(),
        529 | 503 => "The AI service is busy. Try again in a minute.".into(),
        400 if msg.to_lowercase().contains("credit") => "The AI account has run out of credit. Top it up in the AI console.".into(),
        _ => format!("The AI service answered with an error ({status}). {msg}"),
    }
}

/// Sends one request and returns the text written.
pub fn generate(s: &AiSettings, system: &str, prompt: &str, max_tokens: u32) -> Result<String, String> {
    if !s.ready() {
        return Err("Add an AI key under Connections → AI writing first.".into());
    }
    let body = serde_json::json!({
        "model": if s.model.trim().is_empty() { DEFAULT_MODEL } else { s.model.trim() },
        "max_tokens": max_tokens,
        "system": system,
        "messages": [{ "role": "user", "content": prompt }],
    });
    let client = reqwest::blocking::Client::builder().timeout(Duration::from_secs(180)).build().map_err(|e| e.to_string())?;
    let resp = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", s.api_key.trim())
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .body(body.to_string())
        .send()
        .map_err(|e| format!("Couldn't reach the AI service: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.text().unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(ai_error(status, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("The AI's answer couldn't be read: {e}"))?;
    let out: String = v["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("");
    if out.trim().is_empty() {
        return Err("The AI didn't write anything. Try again.".into());
    }
    Ok(out)
}

pub const SYSTEM_WRITER: &str = "You are an experienced SEO copywriter for small businesses. Write in clear, natural British English unless told otherwise. \
Never invent facts about the business (prices, awards, years, addresses, guarantees); where a specific detail would help, write a bracketed placeholder like [opening hours]. \
No keyword stuffing. Follow the output format exactly.";

pub struct Brief<'a> {
    pub keyword: &'a str,
    pub business: &'a str,
    pub site: &'a str,
    pub words: u32,
    pub related: &'a [String],
    pub tone: &'a str,
    pub notes: &'a str,
}

const FORMAT: &str = "Answer in exactly this format and nothing else:\nTITLE: <30–60 characters, contains the keyword>\nMETA: <120–160 characters, contains the keyword>\nARTICLE:\n<the article; start each subheading line with \"# \"; no other markup>";

pub fn draft_prompt(b: &Brief) -> String {
    let mut p = format!(
        "Write a web article for {} ({}) aimed at people searching for \"{}\".\nLength: about {} words. Tone: {}.\nUse the keyword in the first paragraph and in at least one subheading, naturally.\n",
        b.business, b.site, b.keyword, b.words, b.tone
    );
    if !b.related.is_empty() {
        p.push_str(&format!("Cover these related topics where they fit: {}.\n", b.related.iter().take(25).cloned().collect::<Vec<_>>().join(", ")));
    }
    if !b.notes.trim().is_empty() {
        p.push_str(&format!("Facts from the business you may use (use only these as facts):\n{}\n", b.notes.trim()));
    }
    p.push_str("Include a short FAQ section near the end with 3 questions people really ask.\n");
    p.push_str(FORMAT);
    p
}

pub fn improve_prompt(b: &Brief, title: &str, meta: &str, body: &str, problems: &[String]) -> String {
    format!(
        "Improve this article for the search \"{}\" on {} ({}). Keep its facts, meaning and voice; tone: {}. Aim for about {} words.\nFix these problems:\n- {}\n{}\nCURRENT TITLE: {title}\nCURRENT META: {meta}\nCURRENT ARTICLE:\n{body}\n\n{FORMAT}",
        b.keyword,
        b.business,
        b.site,
        b.tone,
        b.words,
        if problems.is_empty() { "Make it clearer and more helpful".to_string() } else { problems.join("\n- ") },
        if b.related.is_empty() { String::new() } else { format!("Work in these related topics where natural: {}.", b.related.iter().take(25).cloned().collect::<Vec<_>>().join(", ")) },
    )
}

pub fn title_prompt(b: &Brief, body: &str) -> String {
    let excerpt: String = body.chars().take(3000).collect();
    format!(
        "Write a search-result title (30–60 characters, includes \"{}\") and meta description (120–160 characters, includes the keyword, ends with a reason to click) for this page on {} ({}). Tone: {}.\nPAGE TEXT:\n{excerpt}\n\nAnswer in exactly this format:\nTITLE: <title>\nMETA: <description>",
        b.keyword, b.business, b.site, b.tone
    )
}

pub fn ads_prompt(business: &str, site: &str, keywords: &[String], city: &str, notes: &str) -> String {
    format!(
        "Write Google search ad text for {business} ({site}){} targeting these searches: {}.\nRules: 15 headlines of at most 30 characters each, and 4 descriptions of at most 90 characters each. \
No exclamation marks in headlines, no ALL CAPS, no claims like \"best\" or prices unless given below, vary the angles (product, place, benefit, call to action). Include the main keyword in at least 3 headlines.\n{}\
Answer with one per line, headlines as \"H: text\" and descriptions as \"D: text\", nothing else.",
        if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) },
        keywords.iter().take(15).cloned().collect::<Vec<_>>().join(", "),
        if notes.trim().is_empty() { String::new() } else { format!("Facts you may use: {}\n", notes.trim()) }
    )
}

pub fn display_prompt(business: &str, site: &str, topics: &[String], city: &str, notes: &str) -> String {
    format!(
        "Write Google responsive display ad text for {business} ({site}){}. It's shown as banners on other websites to people who aren't searching, so lead with what makes people want it. Main topics: {}.\n\
Rules: 1 long headline of at most 90 characters, 5 short headlines of at most 30 characters each, 5 descriptions of at most 90 characters each. Each must make sense alone. No exclamation marks in headlines, no ALL CAPS, no prices or claims like \"best\" unless given below.\n{}\
Answer with one per line: the long headline as \"L: text\", headlines as \"H: text\", descriptions as \"D: text\", nothing else.",
        if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) },
        topics.iter().take(10).cloned().collect::<Vec<_>>().join(", "),
        if notes.trim().is_empty() { String::new() } else { format!("Facts you may use: {}\n", notes.trim()) }
    )
}

/// The "L:" line of display ad text, if it fits.
pub fn parse_long(text: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim().strip_prefix("L:").map(|v| v.trim().trim_matches('"').trim().to_string()))
        .find(|v| !v.is_empty() && v.chars().count() <= crate::display::LONG_MAX)
}

pub fn social_prompt(platform: &str, limit: usize, max_tags: usize, business: &str, site: &str, topic: &str, city: &str, notes: &str) -> String {
    let tags_rule = if max_tags == 0 {
        "Do not include hashtags.".to_string()
    } else {
        format!("Include up to {max_tags} short, relevant hashtags on the HASHTAGS line.")
    };
    format!(
        "Write one {platform} post for {business} ({site}){} about \"{topic}\".\n\
Keep the whole post comfortably under {limit} characters. Sound natural and helpful, not spammy; do not invent prices or claims not listed below. {tags_rule}\n{}\
Answer in exactly this format:\nPOST:\n<post text>\nHASHTAGS: <space-separated hashtags, or empty>",
        if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) },
        if notes.trim().is_empty() { String::new() } else { format!("Facts you may use: {}\n", notes.trim()) }
    )
}

/// Reads "POST: / HASHTAGS:" output.
pub fn parse_social(text: &str) -> (String, String) {
    let mut post_lines: Vec<String> = Vec::new();
    let mut hashtags = String::new();
    let mut in_post = false;
    for line in text.lines() {
        let t = line.trim();
        if let Some(v) = t.strip_prefix("HASHTAGS:") {
            hashtags = v.trim().trim_matches('"').to_string();
            in_post = false;
            continue;
        }
        if let Some(v) = t.strip_prefix("POST:") {
            in_post = true;
            if !v.trim().is_empty() {
                post_lines.push(v.trim().to_string());
            }
            continue;
        }
        if in_post {
            post_lines.push(line.trim_end().to_string());
        }
    }
    let body = if post_lines.is_empty() { text.trim().to_string() } else { post_lines.join("\n").trim().to_string() };
    (body, hashtags)
}

pub fn persona_prompt(business: &str, site: &str, city: &str, summary: &str, searches: &[String], notes: &str) -> String {
    format!(
        "Create one practical buyer persona for {business} ({site}){}.\n\
Audience data observed so far: {summary}\n\
Top searches people use: {}\n{}\
Answer in plain English with exactly these labelled lines (one line each, except SEARCHES which is comma-separated):\n\
NAME: <short persona name>\n\
AGE: <age range, e.g. 25-44>\n\
LOCATION: <city or region>\n\
DEVICES: <mobile/desktop note>\n\
GOALS: <one sentence on what they want>\n\
PAINS: <one sentence on what frustrates or slows them down>\n\
SEARCHES: <3-5 Google searches, comma-separated>\n\
CHANNELS: <top 3 channels, comma-separated>\n\
INTERESTS: <3-5 interests, comma-separated>\n\
MESSAGE: <one sentence on the offer or angle that wins them over>",
        if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) },
        searches.iter().take(10).cloned().collect::<Vec<_>>().join(", "),
        if notes.trim().is_empty() { String::new() } else { format!("Business facts: {}\n", notes.trim()) }
    )
}

pub fn parse_persona(text: &str) -> Option<crate::audience::Persona> {
    let mut p = crate::audience::Persona::default();
    for line in text.lines() {
        let t = line.trim().trim_start_matches(['-', '*', '•']).trim();
        let val = |prefix: &str| t.strip_prefix(prefix).map(|v| v.trim().trim_matches('"').to_string());
        if let Some(v) = val("NAME:") {
            p.name = v;
        } else if let Some(v) = val("AGE:") {
            p.age_range = v;
        } else if let Some(v) = val("LOCATION:") {
            p.location = v;
        } else if let Some(v) = val("DEVICES:") {
            p.devices = v;
        } else if let Some(v) = val("GOALS:") {
            p.goals = v;
        } else if let Some(v) = val("PAINS:") {
            p.pain_points = v;
        } else if let Some(v) = val("SEARCHES:") {
            p.searches = v.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
        } else if let Some(v) = val("CHANNELS:") {
            p.channels = v;
        } else if let Some(v) = val("INTERESTS:") {
            p.interests = v;
        } else if let Some(v) = val("MESSAGE:") {
            p.message = v;
        }
    }
    (!p.name.is_empty() || !p.goals.is_empty()).then_some(p)
}

/// Reads "TITLE: / META: / ARTICLE:" output (missing parts stay empty).
pub fn parse_draft(text: &str) -> (String, String, String) {
    let mut title = String::new();
    let mut meta = String::new();
    let mut body = Vec::new();
    let mut in_body = false;
    for line in text.lines() {
        let t = line.trim();
        if !in_body {
            if let Some(v) = t.strip_prefix("TITLE:") {
                title = v.trim().trim_matches('"').to_string();
                continue;
            }
            if let Some(v) = t.strip_prefix("META:") {
                meta = v.trim().trim_matches('"').to_string();
                continue;
            }
            if let Some(v) = t.strip_prefix("ARTICLE:") {
                in_body = true;
                if !v.trim().is_empty() {
                    body.push(v.trim().to_string());
                }
                continue;
            }
        } else {
            // Markdown-style subheadings (##, ###) become the helper's "# ".
            let l = if t.starts_with('#') { format!("# {}", t.trim_start_matches('#').trim()) } else { line.trim_end().replace("**", "") };
            body.push(l);
        }
    }
    if !in_body && title.is_empty() && meta.is_empty() {
        return (String::new(), String::new(), text.trim().to_string());
    }
    (title, meta, body.join("\n").trim().to_string())
}

/// Reads "H: / D:" ad text, keeping only lines within Google's limits.
pub fn parse_ads(text: &str) -> (Vec<String>, Vec<String>) {
    let mut h = Vec::new();
    let mut d = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches(['-', '*', '•']).trim();
        let clean = |s: &str| s.trim().trim_matches('"').trim().to_string();
        if let Some(v) = t.strip_prefix("H:") {
            let v = clean(v).replace('!', "");
            if !v.is_empty() && v.chars().count() <= crate::adplan::HEADLINE_MAX && !h.contains(&v) {
                h.push(v);
            }
        } else if let Some(v) = t.strip_prefix("D:") {
            let v = clean(v);
            if !v.is_empty() && v.chars().count() <= crate::adplan::DESCRIPTION_MAX && !d.contains(&v) {
                d.push(v);
            }
        }
    }
    (h, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_answers() {
        let (t, m, b) = parse_draft("TITLE: Sourdough Bread Guide\nMETA: All about sourdough.\nARTICLE:\nIntro text.\n## Why it rises\nBecause **yeast**.");
        assert_eq!((t.as_str(), m.as_str()), ("Sourdough Bread Guide", "All about sourdough."));
        assert_eq!(b, "Intro text.\n# Why it rises\nBecause yeast.");
        assert_eq!(parse_draft("Just text").2, "Just text");
        let (h, d) = parse_ads("H: Fresh Sourdough Bread\nH: This headline is much too long to be accepted by Google\n- D: Baked every morning in Springfield. Order online for collection.\nH: Order Today!");
        assert_eq!(h, vec!["Fresh Sourdough Bread", "Order Today"]);
        assert_eq!(d.len(), 1);
        assert_eq!(parse_long("L: Fresh bread every morning\nH: x").as_deref(), Some("Fresh bread every morning"));
        let (sp, st) = parse_social("POST:\nFresh loaves out at 8am.\n\nPop in soon!\nHASHTAGS: #sourdough #bakery");
        assert_eq!(sp, "Fresh loaves out at 8am.\n\nPop in soon!");
        assert_eq!(st, "#sourdough #bakery");
        let per = parse_persona("NAME: Local Parent\nAGE: 35-44\nGOALS: Order a birthday cake fast\nSEARCHES: birthday cake, bakery near me").unwrap();
        assert_eq!(per.name, "Local Parent");
        assert_eq!(per.searches, "birthday cake\nbakery near me");
        assert!(ai_error(401, "{}").contains("wasn't accepted"));
        let b = Brief { keyword: "rye bread", business: "Example Bakery", site: "example-bakery.test", words: 800, related: &["flour".into()], tone: "friendly", notes: "" };
        assert!(draft_prompt(&b).contains("rye bread") && draft_prompt(&b).contains("flour"));
        assert!(!AiSettings::default().ready());
    }
}

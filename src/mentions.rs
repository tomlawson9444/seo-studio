//! Brand monitoring: finds mentions of a business's name in news and online discussions
//! (public news feeds and Hacker News), judges their tone, and checks whether each one links
//! back to the site — the ones that don't are easy link requests.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq, Debug)]
pub enum Tone {
    Positive,
    #[default]
    Neutral,
    Negative,
}

impl Tone {
    pub fn label(self) -> &'static str {
        match self {
            Tone::Positive => "Positive",
            Tone::Neutral => "Neutral",
            Tone::Negative => "Negative",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq, Debug)]
pub enum Linked {
    #[default]
    Unknown,
    Yes,
    No,
    /// The page couldn't be read (or the feed only gave a redirect address).
    CantTell,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Mention {
    pub url: String,
    pub title: String,
    pub snippet: String,
    /// The publishing site, like "BBC" or "news.ycombinator.com".
    pub source: String,
    pub source_url: String,
    /// YYYY-MM-DD
    pub date: String,
    pub found_on: String,
    pub first_seen: String,
    pub term: String,
    pub tone: Tone,
    pub linked: Linked,
    /// The person has dealt with it (asked for a link, replied...).
    pub done: bool,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct BrandWatch {
    /// Names to look for, one per line (the business name, products, people).
    pub terms: String,
    /// Words that mean a result is about something else (one per line).
    pub exclude: String,
    pub mentions: Vec<Mention>,
    pub last_run: String,
}

impl BrandWatch {
    pub fn term_list(&self) -> Vec<String> {
        self.terms.lines().map(str::trim).filter(|t| t.len() >= 2).map(String::from).collect()
    }
    /// Mentions per week (Monday dates), oldest first.
    pub fn by_week(&self) -> Vec<(String, f32)> {
        let mut m: std::collections::BTreeMap<i64, f32> = std::collections::BTreeMap::new();
        for x in &self.mentions {
            if let Some(d) = days_of(&x.date) {
                *m.entry(d - (d + 3).rem_euclid(7)).or_default() += 1.0;
            }
        }
        let (Some(first), Some(last)) = (m.keys().next().copied(), m.keys().last().copied()) else { return Vec::new() };
        // Every week from the first mention to the last, empty weeks included.
        (0..=((last - first) / 7).min(520))
            .map(|i| {
                let w = first + i * 7;
                let (y, mo, da) = crate::model::civil_from_days(w);
                (format!("{y:04}-{mo:02}-{da:02}"), m.get(&w).copied().unwrap_or(0.0))
            })
            .collect()
    }
}

fn days_of(date: &str) -> Option<i64> {
    let y: i64 = date.get(0..4)?.parse().ok()?;
    let m: i64 = date.get(5..7)?.parse().ok()?;
    let d: i64 = date.get(8..10)?.parse().ok()?;
    // Days from civil (inverse of model::civil_from_days).
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

const GOOD: &[&str] = &[
    "best", "award", "wins", "winner", "praised", "love", "loved", "great", "excellent", "favourite", "favorite", "delicious",
    "recommend", "top", "celebrat", "success", "growth", "opens", "launch", "amazing", "brilliant", "popular", "thriving",
];
const BAD: &[&str] = &[
    "worst", "complain", "scam", "fraud", "lawsuit", "sued", "fine", "fined", "closure", "closes", "closing", "recall", "illness",
    "poisoning", "angry", "fury", "slammed", "criticised", "criticized", "disappoint", "rude", "dirty", "ban", "warning", "investigation", "bankrupt", "layoffs",
];

/// A rough tone from word lists — a hint, not a reading of the article.
pub fn tone_of(text: &str) -> Tone {
    let t = format!(" {} ", text.to_lowercase());
    let count = |list: &[&str]| list.iter().filter(|w| t.contains(&format!(" {w}"))).count() as i32;
    match count(GOOD) - count(BAD) {
        n if n > 0 => Tone::Positive,
        n if n < 0 => Tone::Negative,
        _ => Tone::Neutral,
    }
}

// ---------------------------------------------------------------------------------------------
// Reading feeds

fn decode(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix("<![CDATA[").and_then(|x| x.strip_suffix("]]>")).unwrap_or(s);
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Text with any HTML tags taken out (some feeds put markup in descriptions).
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The text of `<tag ...>text</tag>` in an XML fragment, and the opening tag itself.
fn tag<'a>(xml: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(i) = xml[from..].find(&open) {
        let start = from + i;
        let after = &xml[start + open.len()..];
        // Make sure it's this tag, not a longer name.
        if after.starts_with(['>', ' ', '/', '\t', '\n']) {
            let gt = start + open.len() + after.find('>')?;
            let head = &xml[start..=gt];
            if head.ends_with("/>") {
                return Some((head, ""));
            }
            let close = format!("</{name}>");
            let end = gt + 1 + xml[gt + 1..].find(&close)?;
            return Some((head, &xml[gt + 1..end]));
        }
        from = start + open.len();
    }
    None
}

fn attr(head: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let i = head.find(&key)? + key.len();
    let j = head[i..].find('"')?;
    Some(decode(&head[i..i + j]))
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// "Thu, 19 Nov 2026 08:00:00 GMT" → "2026-11-19".
pub fn rfc822_date(s: &str) -> String {
    let parts: Vec<&str> = s.split(|c: char| c == ' ' || c == ',').filter(|p| !p.is_empty()).collect();
    for w in parts.windows(3) {
        if let (Ok(d), Some(m), Ok(y)) = (w[0].parse::<u32>(), MONTHS.iter().position(|m| w[1].to_lowercase().starts_with(m)), w[2].parse::<u32>()) {
            if (1..=31).contains(&d) && y > 1990 {
                return format!("{y:04}-{:02}-{d:02}", m + 1);
            }
        }
    }
    String::new()
}

/// The real article address from a news-search redirect link (its `url=` value), if any.
fn unwrap_redirect(link: &str) -> Option<String> {
    let u = url::Url::parse(link).ok()?;
    let real = u.query_pairs().find(|(k, _)| k == "url").map(|(_, v)| v.to_string())?;
    real.starts_with("http").then_some(real)
}

/// Items of an RSS feed.
pub fn parse_rss(xml: &str, found_on: &str, term: &str) -> Vec<Mention> {
    let mut out = Vec::new();
    for chunk in xml.split("<item>").skip(1) {
        let item = chunk.split("</item>").next().unwrap_or(chunk);
        let get = |n: &str| tag(item, n).map(|(_, t)| decode(t)).unwrap_or_default();
        let link = get("link");
        let mut title = plain(&get("title"));
        let (mut source, mut source_url) = (String::new(), String::new());
        if let Some((head, text)) = tag(item, "source") {
            source = decode(text);
            source_url = attr(head, "url").unwrap_or_default();
        }
        if source.is_empty() {
            source = get("News:Source");
        }
        // Google News puts " - Source" after titles.
        if !source.is_empty() {
            if let Some(t) = title.strip_suffix(&format!(" - {source}")) {
                title = t.to_string();
            }
        }
        let (url, linked) = match unwrap_redirect(&link) {
            Some(real) => (real, Linked::Unknown),
            None if link.contains("news.google.") => (link.clone(), Linked::CantTell),
            None => (link.clone(), Linked::Unknown),
        };
        if url.is_empty() || title.is_empty() {
            continue;
        }
        if source.is_empty() {
            source = crate::audit::host_of(&url).unwrap_or_default();
        }
        let snippet = plain(&get("description")).chars().take(300).collect::<String>();
        let tone = tone_of(&format!("{title} {snippet}"));
        out.push(Mention {
            url,
            title,
            snippet,
            source,
            source_url,
            date: rfc822_date(&get("pubDate")),
            found_on: found_on.into(),
            term: term.into(),
            tone,
            linked,
            ..Default::default()
        });
    }
    out
}

/// Stories and comments on Hacker News (its public search).
fn parse_hn(json: &str, term: &str) -> Vec<Mention> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for h in v["hits"].as_array().into_iter().flatten() {
        let id = h["objectID"].as_str().unwrap_or("");
        let discussion = format!("https://news.ycombinator.com/item?id={id}");
        let title = h["title"].as_str().or(h["story_title"].as_str()).unwrap_or("").to_string();
        let text = plain(&decode(h["comment_text"].as_str().or(h["story_text"].as_str()).unwrap_or("")));
        let url = h["url"].as_str().filter(|u| !u.is_empty()).map(String::from).unwrap_or(discussion.clone());
        if title.is_empty() && text.is_empty() {
            continue;
        }
        let date = h["created_at"].as_str().unwrap_or("").chars().take(10).collect();
        out.push(Mention {
            tone: tone_of(&format!("{title} {text}")),
            url,
            title: if title.is_empty() { text.chars().take(90).collect() } else { title },
            snippet: text.chars().take(300).collect(),
            source: "Hacker News".into(),
            source_url: discussion,
            date,
            found_on: "Hacker News".into(),
            term: term.into(),
            ..Default::default()
        });
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Running a search

#[derive(Default)]
pub struct RunState {
    pub done: usize,
    pub total: usize,
    pub step: String,
    pub result: Option<Result<(Vec<Mention>, Vec<String>), String>>,
}

pub struct Run {
    pub state: Arc<Mutex<RunState>>,
    pub cancel: Arc<AtomicBool>,
}

/// Looks for each term in the feeds, then checks (up to 30) new pages for a link to `domain`.
/// `known` are mentions already saved, so they aren't checked again.
pub fn start(terms: Vec<String>, exclude: Vec<String>, domain: String, known: Vec<String>, lang: String, ua: String, ctx: eframe::egui::Context) -> Run {
    let state = Arc::new(Mutex::new(RunState { total: terms.len() * 3, step: "Looking for mentions".into(), ..Default::default() }));
    let cancel = Arc::new(AtomicBool::new(false));
    let (st, stop) = (state.clone(), cancel.clone());
    std::thread::spawn(move || {
        let agent = crate::audit::agent(&ua);
        let mut found: Vec<Mention> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let lang = if lang.trim().is_empty() { "en".to_string() } else { lang.trim().to_lowercase() };
        let step = |msg: &str| {
            let mut s = st.lock().unwrap();
            s.done += 1;
            s.step = msg.to_string();
            drop(s);
            ctx.request_repaint();
        };
        for t in &terms {
            let q: String = url::form_urlencoded::byte_serialize(format!("\"{t}\"").as_bytes()).collect();
            let feeds = [
                ("News (Bing)", format!("https://www.bing.com/news/search?q={q}&format=rss&setlang={lang}")),
                ("News (Google)", format!("https://news.google.com/rss/search?q={q}&hl={lang}")),
                ("Hacker News", format!("https://hn.algolia.com/api/v1/search_by_date?query={q}&tags=(story,comment)&hitsPerPage=40")),
            ];
            for (name, u) in feeds {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let f = crate::audit::fetch(&agent, &u);
                if f.status != 200 {
                    notes.push(format!("{name} didn't answer ({})", f.error.clone().unwrap_or(format!("code {}", f.status))));
                } else if name == "Hacker News" {
                    found.extend(parse_hn(&f.body, t));
                } else {
                    found.extend(parse_rss(&f.body, name, t));
                }
                step(&format!("Searched {name} for \u{201c}{t}\u{201d}"));
            }
        }
        // Keep real mentions: the term must appear, the excluded words mustn't, and not our own site.
        let own = domain.trim_start_matches("www.").to_lowercase();
        found.retain(|m| {
            let text = format!("{} {} {}", m.title, m.snippet, m.url).to_lowercase();
            let host = crate::audit::host_of(&m.url).unwrap_or_default();
            text.contains(&m.term.to_lowercase())
                && !exclude.iter().any(|x| !x.is_empty() && text.contains(&x.to_lowercase()))
                && !(host == own || host.ends_with(&format!(".{own}")))
        });
        // The same story from two feeds counts once.
        // (Bing's copy comes first and has the real address, so it's the one kept.)
        let mut seen = std::collections::HashSet::new();
        let mut titles = std::collections::HashSet::new();
        found.retain(|m| {
            let t: String = m.title.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
            seen.insert(m.url.clone()) && (m.found_on == "Hacker News" || titles.insert(t)) && !known.contains(&m.url)
        });
        found.sort_by(|a, b| b.date.cmp(&a.date));
        let today = crate::model::today();
        for m in &mut found {
            m.first_seen = today.clone();
        }
        // Does the page link to us?
        let to_check: Vec<usize> = found.iter().enumerate().filter(|(_, m)| m.linked == Linked::Unknown).map(|(i, _)| i).take(30).collect();
        {
            let mut s = st.lock().unwrap();
            s.total = s.done + to_check.len();
        }
        for i in to_check {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let (status, _) = crate::audit::check_backlink(&agent, &found[i].url, &domain);
            use crate::model::LinkStatus;
            found[i].linked = match status {
                LinkStatus::Live | LinkStatus::NoFollow => Linked::Yes,
                LinkStatus::Lost => Linked::No,
                _ => Linked::CantTell,
            };
            step(&format!("Checking whether {} links to you", found[i].source));
        }
        st.lock().unwrap().result = Some(Ok((found, notes)));
        ctx.request_repaint();
    });
    Run { state, cancel }
}

/// Made-up mentions for the demo project.
pub fn sample() -> BrandWatch {
    let today_days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(20_790);
    let day = |ago: i64| {
        let (y, m, d) = crate::model::civil_from_days(today_days - ago);
        format!("{y:04}-{m:02}-{d:02}")
    };
    let m = |ago: i64, title: &str, source: &str, url: &str, linked: Linked, found_on: &str| Mention {
        url: url.into(),
        title: title.into(),
        snippet: String::new(),
        source: source.into(),
        source_url: String::new(),
        date: day(ago),
        found_on: found_on.into(),
        first_seen: day(ago.min(3)),
        term: "Example Bakery".into(),
        tone: tone_of(title),
        linked,
        done: false,
    };
    BrandWatch {
        terms: "Example Bakery".into(),
        exclude: String::new(),
        last_run: day(1),
        mentions: vec![
            m(2, "Example Bakery wins best sourdough award at county show", "Local Gazette", "https://local-gazette.test/news/bakery-award", Linked::No, "News (Bing)"),
            m(5, "Ten bakeries worth queuing for this winter", "City Guide", "https://city-guide.test/eat/bakeries-winter", Linked::Yes, "News (Bing)"),
            m(9, "Example Bakery opens second shop on the high street", "Business Weekly", "https://business-weekly.test/retail/example-bakery-expands", Linked::No, "News (Bing)"),
            m(16, "Customers complain about long queues at Example Bakery", "Town Forum", "https://town-forum.test/t/queues", Linked::No, "News (Google)"),
            m(23, "Ask: who makes the best croissants in town? (Example Bakery)", "Hacker News", "https://news.ycombinator.com/item?id=1", Linked::CantTell, "Hacker News"),
            m(31, "Example Bakery shares its starter recipe", "Food Blog", "https://food-blog.test/starter-recipe", Linked::Yes, "News (Google)"),
            m(40, "Small business spotlight: Example Bakery", "Radio Local", "https://radio-local.test/spotlight/bakery", Linked::No, "News (Bing)"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_feeds() {
        let rss = r#"<rss><channel><item><title>Example Bakery wins &amp; celebrates</title><link>http://www.bing.com/news/apiclick.aspx?ref=FexRss&amp;url=https%3a%2f%2fwww.paper.test%2fstory&amp;c=1</link><description>The &lt;b&gt;best&lt;/b&gt; bread</description><pubDate>Thu, 19 Nov 2026 08:00:00 GMT</pubDate><News:Source>The Paper</News:Source></item>
        <item><title>Bad news for Example Bakery - Daily</title><link>https://news.google.com/rss/articles/abc?oc=5</link><pubDate>Fri, 20 Nov 2026 08:00:00 GMT</pubDate><source url="https://daily.test">Daily</source></item></channel></rss>"#;
        let v = parse_rss(rss, "News", "Example Bakery");
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].url, "https://www.paper.test/story");
        assert_eq!(v[0].title, "Example Bakery wins & celebrates");
        assert_eq!(v[0].snippet, "The best bread");
        assert_eq!((v[0].date.as_str(), v[0].source.as_str(), v[0].tone), ("2026-11-19", "The Paper", Tone::Positive));
        assert_eq!((v[1].title.as_str(), v[1].source.as_str(), v[1].linked), ("Bad news for Example Bakery", "Daily", Linked::CantTell));
        assert_eq!(tone_of("Customers complain about the bakery"), Tone::Negative);
        assert_eq!(days_of("1970-01-01"), Some(0));
        assert_eq!(days_of("2026-12-07").map(crate::model::civil_from_days), Some((2026, 12, 7)));
        let hn = r#"{"hits":[{"objectID":"9","story_title":"Bakeries","comment_text":"I love Example Bakery","created_at":"2026-12-01T10:00:00Z"}]}"#;
        let h = parse_hn(hn, "Example Bakery");
        assert_eq!((h[0].date.as_str(), h[0].tone), ("2026-12-01", Tone::Positive));
        assert!(sample().by_week().len() >= 4);
    }
}

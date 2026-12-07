//! Keyword ideas from public search suggestions, with intent and estimated difficulty.

use eframe::egui;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Intent {
    Informational,
    Navigational,
    Commercial,
    Transactional,
}

impl Intent {
    pub fn short(self) -> &'static str {
        match self {
            Intent::Informational => "I",
            Intent::Navigational => "N",
            Intent::Commercial => "C",
            Intent::Transactional => "T",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Intent::Informational => "Informational",
            Intent::Navigational => "Navigational",
            Intent::Commercial => "Commercial",
            Intent::Transactional => "Transactional",
        }
    }
    pub const ALL: [Intent; 4] = [Intent::Informational, Intent::Navigational, Intent::Commercial, Intent::Transactional];
}

pub fn intent_of(k: &str) -> Intent {
    let k = format!(" {} ", k.to_lowercase());
    let any = |words: &[&str]| words.iter().any(|w| k.contains(&format!(" {w} ")) || (w.contains(' ') && k.contains(w)));
    if any(&["buy", "price", "prices", "cost", "cheap", "order", "deal", "deals", "coupon", "discount", "for sale", "delivery", "near me", "shop", "hire", "booking", "book", "subscription", "rent", "quote"]) {
        Intent::Transactional
    } else if any(&["best", "top", "review", "reviews", "vs", "versus", "compare", "comparison", "alternative", "alternatives", "brands", "rated", "affordable"]) {
        Intent::Commercial
    } else if any(&["login", "log in", "sign in", "website", "official", "app", "contact", "address", "phone number", "account"]) || k.contains(".com") {
        Intent::Navigational
    } else {
        Intent::Informational
    }
}

pub fn is_question(k: &str) -> bool {
    let first = k.split_whitespace().next().unwrap_or("").to_lowercase();
    matches!(first.as_str(), "how" | "what" | "why" | "when" | "where" | "who" | "which" | "can" | "is" | "are" | "does" | "do" | "should" | "will")
}

/// A rough difficulty estimate: short, commercial terms are harder. Marked as an estimate in the UI.
pub fn est_difficulty(k: &str) -> u32 {
    let words = k.split_whitespace().count();
    let base: i32 = match words {
        0 | 1 => 82,
        2 => 64,
        3 => 47,
        4 => 34,
        _ => 22,
    };
    let bonus = match intent_of(k) {
        Intent::Transactional => 8,
        Intent::Commercial => 10,
        Intent::Navigational => 4,
        Intent::Informational => 0,
    };
    let q = if is_question(k) { -6 } else { 0 };
    // Small stable jitter so equal-length terms don't all look identical.
    let jitter = (k.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 9) as i32 - 4;
    (base + bonus + q + jitter).clamp(5, 98) as u32
}

pub fn difficulty_label(d: u32) -> &'static str {
    match d {
        0..=29 => "Easy",
        30..=49 => "Possible",
        50..=69 => "Difficult",
        70..=84 => "Hard",
        _ => "Very hard",
    }
}

#[derive(Clone)]
pub struct Idea {
    pub keyword: String,
    pub intent: Intent,
    pub difficulty: u32,
    /// Relative popularity from how early and how often the term was suggested (1–100).
    pub popularity: u32,
    pub words: usize,
    pub group: String,
    pub question: bool,
}

#[derive(Default)]
pub struct SearchState {
    pub done: usize,
    pub total: usize,
    pub source: String,
    pub ideas: Option<Vec<Idea>>,
    pub note: Option<String>,
}

pub struct Search {
    pub state: Arc<Mutex<SearchState>>,
    pub cancel: Arc<AtomicBool>,
}

fn suggest(agent: &crate::audit::Agent, q: &str, lang: &str) -> Result<Vec<String>, String> {
    let enc: String = url::form_urlencoded::byte_serialize(q.as_bytes()).collect();
    let urls = [
        format!("https://suggestqueries.google.com/complete/search?client=firefox&hl={lang}&q={enc}"),
        format!("https://duckduckgo.com/ac/?q={enc}&type=list"),
    ];
    let mut last = String::new();
    for u in urls {
        let f = crate::audit::fetch(agent, &u);
        if f.status != 200 {
            last = f.error.unwrap_or(format!("status {}", f.status));
            continue;
        }
        if let Ok(serde_json::Value::Array(arr)) = serde_json::from_str::<serde_json::Value>(&f.body) {
            if let Some(serde_json::Value::Array(list)) = arr.get(1) {
                return Ok(list.iter().filter_map(|v| v.as_str().map(|s| s.to_lowercase())).collect());
            }
        }
        last = "unexpected answer".into();
    }
    Err(last)
}

const MODIFIERS: &[&str] = &[
    "how to", "what is", "why", "best", "near me", "cheap", "for beginners", "ideas", "vs", "price",
    "review", "guide", "tips", "examples", "online", "free", "at home", "easy", "recipe", "course",
];

pub fn start_search(seed: &str, lang: &str, ua: &str, ctx: egui::Context) -> Search {
    let state = Arc::new(Mutex::new(SearchState::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let seed = seed.trim().to_lowercase();
    let lang = if lang.trim().is_empty() { "en".to_string() } else { lang.trim().to_string() };
    let (st, cn, ua) = (state.clone(), cancel.clone(), ua.to_string());
    std::thread::spawn(move || {
        let agent = crate::audit::agent(&ua);
        let mut queries: Vec<String> = vec![seed.clone()];
        for p in ["how", "what", "why", "can", "best", "is", "where", "which"] {
            queries.push(format!("{p} {seed}"));
        }
        for c in 'a'..='z' {
            queries.push(format!("{seed} {c}"));
        }
        for p in ["for", "vs", "near", "without", "with", "to"] {
            queries.push(format!("{seed} {p} "));
        }
        st.lock().unwrap().total = queries.len();
        // keyword -> (best position score, times seen)
        let mut found: HashMap<String, (f32, u32)> = HashMap::new();
        let mut failures = 0;
        for (i, q) in queries.iter().enumerate() {
            if cn.load(Ordering::Relaxed) {
                break;
            }
            match suggest(&agent, q, &lang) {
                Ok(list) => {
                    let n = list.len().max(1) as f32;
                    for (pos, s) in list.into_iter().enumerate() {
                        let s = s.trim().to_string();
                        if s.is_empty() || s.len() > 80 {
                            continue;
                        }
                        let score = 1.0 - pos as f32 / (n + 1.0) + if i == 0 { 1.0 } else { 0.0 };
                        let e = found.entry(s).or_insert((0.0, 0));
                        e.0 = e.0.max(score);
                        e.1 += 1;
                    }
                }
                Err(_) => failures += 1,
            }
            {
                let mut s = st.lock().unwrap();
                s.done = i + 1;
            }
            ctx.request_repaint();
            if failures >= 4 && found.is_empty() {
                break;
            }
        }
        let mut s = st.lock().unwrap();
        if found.is_empty() {
            // Offline fallback: build combinations so there's still a list to work with.
            s.source = "Built from common modifiers (no connection to a suggestion service)".into();
            s.note = Some("Could not reach the suggestion services, so these ideas were built from common patterns. Check your internet connection and search again for real suggestions.".into());
            found.insert(seed.clone(), (2.0, 1));
            for (i, m) in MODIFIERS.iter().enumerate() {
                let k = if ["how to", "what is", "why", "best", "cheap"].contains(m) { format!("{m} {seed}") } else { format!("{seed} {m}") };
                found.insert(k, (1.0 - i as f32 / 40.0, 1));
            }
        } else {
            s.source = "Live search suggestions".into();
        }
        s.ideas = Some(build_ideas(&seed, found));
        drop(s);
        ctx.request_repaint();
    });
    Search { state, cancel }
}

fn build_ideas(seed: &str, found: HashMap<String, (f32, u32)>) -> Vec<Idea> {
    let max_raw = found.values().map(|(s, n)| s + (*n as f32 - 1.0) * 0.35).fold(0.01, f32::max);
    let seed_words: Vec<&str> = seed.split_whitespace().collect();
    let mut ideas: Vec<Idea> = found
        .into_iter()
        .map(|(k, (s, n))| {
            let raw = s + (n as f32 - 1.0) * 0.35;
            let popularity = ((raw / max_raw) * 100.0).round().clamp(1.0, 100.0) as u32;
            let group = k
                .split_whitespace()
                .find(|w| !seed_words.contains(w) && !crate::audit::STOPWORDS.contains(w) && w.len() > 2)
                .unwrap_or("(seed)")
                .to_string();
            Idea {
                intent: intent_of(&k),
                difficulty: est_difficulty(&k),
                words: k.split_whitespace().count(),
                question: is_question(&k),
                popularity,
                group,
                keyword: k,
            }
        })
        .collect();
    ideas.sort_by(|a, b| b.popularity.cmp(&a.popularity).then(a.keyword.cmp(&b.keyword)));
    ideas
}

/// Groups by their key word, biggest first.
pub fn groups(ideas: &[Idea]) -> Vec<(String, usize)> {
    let mut m: HashMap<&str, usize> = HashMap::new();
    for i in ideas {
        *m.entry(i.group.as_str()).or_default() += 1;
    }
    let mut v: Vec<(String, usize)> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// Share of clicks a result gets at each position (an industry average curve).
pub fn ctr(pos: u32) -> f32 {
    match pos {
        1 => 0.317,
        2 => 0.247,
        3 => 0.187,
        4 => 0.136,
        5 => 0.095,
        6 => 0.062,
        7 => 0.042,
        8 => 0.031,
        9 => 0.030,
        10 => 0.025,
        11..=20 => 0.01,
        21..=100 => 0.001,
        _ => 0.0,
    }
}

pub fn sample_ideas() -> Vec<Idea> {
    let seed = "sourdough bread";
    let list = [
        "sourdough bread", "sourdough bread recipe", "how to make sourdough bread", "sourdough bread near me",
        "is sourdough bread healthy", "sourdough bread machine", "best sourdough bread brands", "sourdough bread calories",
        "sourdough bread recipe easy", "what is sourdough bread", "sourdough bread vs white bread", "sourdough bread starter",
        "why is sourdough bread healthy", "sourdough bread price", "sourdough bread for beginners", "sourdough bread in dutch oven",
        "can dogs eat sourdough bread", "sourdough bread whole wheat", "buy sourdough bread online", "sourdough bread gluten",
        "sourdough bread toppings", "sourdough bread recipe no starter", "sourdough bread flour", "sourdough bread rising time",
    ];
    let found = list.iter().enumerate().map(|(i, k)| (k.to_string(), (1.6 - i as f32 / 18.0, 1 + (i % 3) as u32))).collect();
    build_ideas(seed, found)
}

/// An idea from another source (like Google's Keyword Planner), grouped against `seed`.
pub fn idea_from(keyword: &str, popularity: u32, seed: &str) -> Idea {
    let seed_words: Vec<&str> = seed.split_whitespace().collect();
    let k = keyword.trim().to_lowercase();
    let group = k
        .split_whitespace()
        .find(|w| !seed_words.contains(w) && !crate::audit::STOPWORDS.contains(w) && w.len() > 2)
        .unwrap_or("(seed)")
        .to_string();
    Idea { intent: intent_of(&k), difficulty: est_difficulty(&k), words: k.split_whitespace().count(), question: is_question(&k), popularity: popularity.clamp(1, 100), group, keyword: k }
}

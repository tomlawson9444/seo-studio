//! Keyword strategy: a saved keyword list per project, grouped into topics. Each topic gets a
//! main ("pillar") page to aim for and the supporting articles around it, and is matched with
//! the pages the site already has and where it already ranks.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::keywords::{self, Intent};

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ListKeyword {
    pub keyword: String,
    /// 1–100: suggestion popularity, or scaled from Google impressions.
    pub popularity: u32,
    pub difficulty: u32,
    /// Where it came from: "Keyword Research", "Google Search Console", "Tracked", "Typed in".
    pub source: String,
    /// From Search Console when known: times shown and average position.
    pub impressions: u32,
    pub position: f32,
}

impl ListKeyword {
    pub fn typed(k: &str, source: &str) -> ListKeyword {
        let k = k.trim().to_lowercase();
        ListKeyword { difficulty: keywords::est_difficulty(&k), popularity: 0, keyword: k, source: source.into(), ..Default::default() }
    }
    pub fn from_search(k: &str, impressions: u32, position: f32) -> ListKeyword {
        let mut l = ListKeyword::typed(k, "Google Search Console");
        l.impressions = impressions;
        l.position = position;
        l.popularity = ((impressions as f32).sqrt() as u32).clamp(1, 100);
        l
    }
}

/// Adds keywords to a list, skipping ones already there (but filling in Google numbers).
pub fn add(list: &mut Vec<ListKeyword>, new: Vec<ListKeyword>) -> usize {
    let mut added = 0;
    for n in new {
        if n.keyword.is_empty() {
            continue;
        }
        if let Some(old) = list.iter_mut().find(|o| o.keyword == n.keyword) {
            if n.impressions > 0 {
                old.impressions = n.impressions;
                old.position = n.position;
            }
            old.popularity = old.popularity.max(n.popularity);
            continue;
        }
        list.push(n);
        added += 1;
    }
    added
}

#[derive(Clone)]
pub struct Topic {
    pub name: String,
    /// The broad search the main page should aim for.
    pub pillar: String,
    /// Everything in the topic, the pillar first.
    pub keywords: Vec<ListKeyword>,
    pub intent: Intent,
    pub difficulty: u32,
    /// Sum of popularity, for sorting and a rough sense of size.
    pub demand: u32,
    pub questions: usize,
    /// A page on the site that already covers it, if one was found.
    pub page: Option<String>,
    /// Best average Google position among its keywords, if known.
    pub best_position: Option<f32>,
}

impl Topic {
    pub fn status(&self) -> (&'static str, &'static str) {
        match (self.best_position, &self.page) {
            (Some(p), _) if p <= 10.0 => ("Ranking", "You're on page one for part of this topic. Strengthen the page and add the missing supporting articles."),
            (Some(_), _) => ("Close", "Google shows you for this topic, but below page one. Improve the main page and link the supporting articles to it."),
            (None, Some(_)) => ("Page exists", "You have a page on this, but no Google figures for it yet. Check it covers the searches below."),
            (None, None) => ("Gap", "No page on your site covers this yet. Start with the main page, then the supporting articles."),
        }
    }
}

const STOP: &[&str] = &[
    "a", "an", "the", "to", "for", "of", "in", "on", "and", "or", "how", "what", "why", "is", "are", "can", "do", "does", "best",
    "near", "me", "my", "with", "vs", "your", "you", "i", "it", "at", "from", "by", "should", "when", "where", "which", "who",
    "make", "get", "free", "cheap", "top", "easy", "online", "ideas", "tips", "guide", "good", "much", "many", "without",
    "that", "this", "be", "we", "our", "us", "if", "than", "into", "about", "after", "before", "will", "there", "way", "ways",
    "2024", "2025", "2026", "2027", "uk", "usa", "new", "buy", "price", "prices", "cost", "review", "reviews", "list",
];

/// The meaningful words of a keyword, with simple plurals folded ("cakes" → "cake").
pub fn words(k: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in k.to_lowercase().split(|c: char| !c.is_alphanumeric() && c != '\'') {
        let w = w.trim_matches('\'');
        if w.len() < 2 || STOP.contains(&w) || w.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let w = singular(w);
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out
}

fn singular(w: &str) -> String {
    if w.len() > 4 && w.ends_with("ies") {
        return format!("{}y", &w[..w.len() - 3]);
    }
    if w.len() > 4 && (w.ends_with("ches") || w.ends_with("shes") || w.ends_with("xes")) {
        return w[..w.len() - 2].to_string();
    }
    if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") && !w.ends_with("is") {
        return w[..w.len() - 1].to_string();
    }
    w.to_string()
}

/// Groups a list into topics, biggest first. `pages` are the site's known page addresses and
/// titles, used to find a page that already covers each topic.
pub fn topics(list: &[ListKeyword], pages: &[(String, String)]) -> Vec<Topic> {
    if list.is_empty() {
        return Vec::new();
    }
    let toks: Vec<Vec<String>> = list.iter().map(|k| words(&k.keyword)).collect();
    let mut df: HashMap<&str, usize> = HashMap::new();
    for t in &toks {
        for w in t {
            *df.entry(w.as_str()).or_default() += 1;
        }
    }
    // Words in most of the list (the seed, like "sourdough") don't separate topics.
    let n = list.len();
    let common: HashSet<&str> = if n >= 5 { df.iter().filter(|(_, c)| **c * 10 > n * 6).map(|(w, _)| *w).collect() } else { HashSet::new() };
    let core_name = {
        let mut c: Vec<&str> = common.iter().copied().collect();
        c.sort_by_key(|w| std::cmp::Reverse(df[w]));
        c.first().map(|w| w.to_string())
    };

    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, t) in toks.iter().enumerate() {
        let best = t
            .iter()
            .filter(|w| !common.contains(w.as_str()) && df[w.as_str()] >= 2)
            .max_by(|a, b| df[a.as_str()].cmp(&df[b.as_str()]).then(a.len().cmp(&b.len())).then(b.cmp(a)));
        let key = match best {
            Some(w) => w.clone(),
            None if t.iter().any(|w| common.contains(w.as_str())) => core_name.clone().unwrap_or_default(),
            None => String::new(),
        };
        groups.entry(key).or_default().push(i);
    }
    // One-keyword groups go to "Other ideas" (unless they're the whole list).
    let mut other: Vec<usize> = groups.remove("").unwrap_or_default();
    if groups.len() > 1 {
        let singles: Vec<String> = groups.iter().filter(|(_, v)| v.len() < 2).map(|(k, _)| k.clone()).collect();
        for k in singles {
            other.extend(groups.remove(&k).unwrap_or_default());
        }
    }

    let mut out: Vec<Topic> = groups.into_iter().map(|(name, idx)| make_topic(&name, &idx, list, core_name.as_deref(), pages)).collect();
    out.sort_by(|a, b| b.demand.cmp(&a.demand).then(b.keywords.len().cmp(&a.keywords.len())).then(a.name.cmp(&b.name)));
    if !other.is_empty() {
        let mut t = make_topic("other ideas", &other, list, None, &[]);
        t.name = "Other ideas".into();
        t.page = None;
        out.push(t);
    }
    out
}

fn make_topic(name: &str, idx: &[usize], list: &[ListKeyword], core: Option<&str>, pages: &[(String, String)]) -> Topic {
    let mut kws: Vec<ListKeyword> = idx.iter().map(|i| list[*i].clone()).collect();
    // The pillar: the broadest (fewest words) and most popular search in the topic.
    kws.sort_by(|a, b| {
        let wa = a.keyword.split_whitespace().count();
        let wb = b.keyword.split_whitespace().count();
        let qa = keywords::is_question(&a.keyword);
        let qb = keywords::is_question(&b.keyword);
        qa.cmp(&qb).then(wa.cmp(&wb)).then(b.popularity.cmp(&a.popularity)).then(a.keyword.cmp(&b.keyword))
    });
    let pillar = kws.first().map(|k| k.keyword.clone()).unwrap_or_default();
    let rest_sorted = {
        let (first, rest) = kws.split_at(1.min(kws.len()));
        let mut rest = rest.to_vec();
        rest.sort_by(|a, b| b.popularity.cmp(&a.popularity).then(a.keyword.cmp(&b.keyword)));
        let mut v = first.to_vec();
        v.extend(rest);
        v
    };
    let mut intents: HashMap<Intent, u32> = HashMap::new();
    for k in &rest_sorted {
        *intents.entry(keywords::intent_of(&k.keyword)).or_default() += 1 + k.popularity;
    }
    let intent = intents.into_iter().max_by_key(|(i, n)| (*n, *i as u8)).map(|(i, _)| i).unwrap_or(Intent::Informational);
    let difficulty = rest_sorted.iter().map(|k| k.difficulty).sum::<u32>() / rest_sorted.len().max(1) as u32;
    let demand = rest_sorted.iter().map(|k| k.popularity.max(1)).sum();
    let questions = rest_sorted.iter().filter(|k| keywords::is_question(&k.keyword)).count();
    let best_position = rest_sorted.iter().filter(|k| k.position > 0.0).map(|k| k.position).fold(None, |m: Option<f32>, p| Some(m.map_or(p, |m| m.min(p))));
    let title = match core {
        Some(c) if c != name => format!("{c} {name}"),
        _ => name.to_string(),
    };
    Topic {
        name: capitalise(&title),
        page: find_page(name, pages),
        pillar,
        keywords: rest_sorted,
        intent,
        difficulty,
        demand,
        questions,
        best_position,
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// The page whose address or title mentions the topic word, shortest address first.
fn find_page(word: &str, pages: &[(String, String)]) -> Option<String> {
    if word.is_empty() {
        return None;
    }
    // Pages with the word in their address come before ones with it only in the title.
    let mut hits: Vec<(bool, &String)> = pages
        .iter()
        .filter_map(|(url, title)| {
            let path = crate::widgets::path_of(url).to_lowercase();
            let in_path = path.split(|c: char| !c.is_alphanumeric()).any(|w| singular(w) == word);
            (in_path || words(title).iter().any(|w| w == word)).then_some((!in_path, url))
        })
        .collect();
    hits.sort_by_key(|(t, u)| (*t, u.len(), (*u).clone()));
    hits.first().map(|(_, u)| (*u).clone())
}

/// A small made-up list for the demo project.
pub fn sample() -> Vec<ListKeyword> {
    let k = |s: &str, pop: u32, src: &str| {
        let mut l = ListKeyword::typed(s, src);
        l.popularity = pop;
        l
    };
    let mut v = vec![
        k("sourdough bread", 92, "Keyword Research"),
        k("sourdough bread recipe", 80, "Keyword Research"),
        k("sourdough starter", 88, "Keyword Research"),
        k("how to make sourdough starter", 74, "Keyword Research"),
        k("sourdough starter not rising", 41, "Keyword Research"),
        k("feeding sourdough starter", 47, "Keyword Research"),
        k("sourdough discard recipes", 63, "Keyword Research"),
        k("sourdough discard pancakes", 38, "Keyword Research"),
        k("what to do with sourdough discard", 35, "Keyword Research"),
        k("gluten free sourdough", 44, "Keyword Research"),
        k("gluten free sourdough bread recipe", 30, "Keyword Research"),
        k("sourdough bread near me", 66, "Keyword Research"),
        k("sourdough flour", 39, "Keyword Research"),
        k("best flour for sourdough", 45, "Keyword Research"),
        k("rye sourdough", 28, "Keyword Research"),
        k("sourdough scoring patterns", 22, "Keyword Research"),
    ];
    for (q, i, p) in [("best sourdough bread", 3820, 8.3), ("how to make sourdough starter", 4410, 11.6), ("sourdough bread near me", 2950, 4.8)] {
        add(&mut v, vec![ListKeyword::from_search(q, i, p)]);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_into_topics() {
        let list = sample();
        let pages = vec![
            ("https://example-bakery.test/blog/sourdough-starter".to_string(), "How to make a starter".to_string()),
            ("https://example-bakery.test/bread/sourdough".to_string(), "Sourdough bread".to_string()),
        ];
        let t = topics(&list, &pages);
        let names: Vec<&str> = t.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"Sourdough starter"), "{names:?}");
        assert!(names.contains(&"Sourdough discard"), "{names:?}");
        let starter = t.iter().find(|t| t.name == "Sourdough starter").unwrap();
        assert_eq!(starter.pillar, "sourdough starter");
        assert_eq!(starter.page.as_deref(), Some("https://example-bakery.test/blog/sourdough-starter"));
        assert!(starter.best_position.is_some());
        // Every keyword lands in exactly one topic.
        assert_eq!(t.iter().map(|t| t.keywords.len()).sum::<usize>(), list.len());
        assert_eq!(words("Birthday Cakes for kids"), vec!["birthday", "cake", "kid"]);
    }
}

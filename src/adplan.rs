//! Ad Builder: search-ad campaigns planned from the keyword topics — ad groups, keywords,
//! responsive search ads within Google's length limits, negative keywords — exported as a file
//! Google Ads Editor (or Google Ads bulk upload) can import.

use serde::{Deserialize, Serialize};

pub const HEADLINE_MAX: usize = 30;
pub const DESCRIPTION_MAX: usize = 90;
pub const PATH_MAX: usize = 15;
pub const HEADLINES: usize = 15;
pub const DESCRIPTIONS: usize = 4;

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq, Debug)]
pub enum MatchType {
    Broad,
    #[default]
    Phrase,
    Exact,
}

impl MatchType {
    pub const ALL: [MatchType; 3] = [MatchType::Broad, MatchType::Phrase, MatchType::Exact];
    pub fn label(self) -> &'static str {
        match self {
            MatchType::Broad => "Broad",
            MatchType::Phrase => "Phrase",
            MatchType::Exact => "Exact",
        }
    }
    pub fn help(self) -> &'static str {
        match self {
            MatchType::Broad => "Shows for anything related. Reaches most people, wastes most money.",
            MatchType::Phrase => "Shows when the search includes the meaning of your keyword. A good start.",
            MatchType::Exact => "Shows only for that search or very close versions. Cheapest, smallest reach.",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AdGroup {
    pub name: String,
    /// One keyword per line.
    pub keywords: String,
    pub match_type: MatchType,
    pub headlines: Vec<String>,
    pub descriptions: Vec<String>,
    pub path1: String,
    pub path2: String,
    /// The page this group's ads open (empty: the campaign's).
    pub final_url: String,
}

impl AdGroup {
    pub fn keyword_list(&self) -> Vec<String> {
        self.keywords.lines().map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect()
    }
    pub fn filled_headlines(&self) -> Vec<&str> {
        self.headlines.iter().map(|h| h.trim()).filter(|h| !h.is_empty()).collect()
    }
    pub fn filled_descriptions(&self) -> Vec<&str> {
        self.descriptions.iter().map(|h| h.trim()).filter(|h| !h.is_empty()).collect()
    }
    /// Makes sure there are 15 headline and 4 description boxes to fill.
    pub fn pad(&mut self) {
        self.headlines.resize(HEADLINES.max(self.headlines.len()), String::new());
        self.descriptions.resize(DESCRIPTIONS.max(self.descriptions.len()), String::new());
    }
    /// What would stop the ad being accepted, or make it weak.
    pub fn problems(&self) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        let hs = self.filled_headlines();
        let ds = self.filled_descriptions();
        if self.keyword_list().is_empty() {
            out.push((true, "No keywords yet.".into()));
        }
        if hs.len() < 3 {
            out.push((true, format!("Needs at least 3 headlines (has {}).", hs.len())));
        } else if hs.len() < 8 {
            out.push((false, format!("{} headlines — 8 to 15 let Google find the best mix.", hs.len())));
        }
        if ds.len() < 2 {
            out.push((true, format!("Needs at least 2 descriptions (has {}).", ds.len())));
        }
        for h in &hs {
            if h.chars().count() > HEADLINE_MAX {
                out.push((true, format!("\u{201c}{h}\u{201d} is over {HEADLINE_MAX} characters.")));
            }
        }
        for d in &ds {
            if d.chars().count() > DESCRIPTION_MAX {
                out.push((true, format!("A description is over {DESCRIPTION_MAX} characters.")));
            }
        }
        let mut seen: Vec<String> = Vec::new();
        for h in &hs {
            let k = h.to_lowercase();
            if seen.contains(&k) {
                out.push((true, format!("\u{201c}{h}\u{201d} is used twice.")));
            }
            seen.push(k);
        }
        for p in [&self.path1, &self.path2] {
            if p.chars().count() > PATH_MAX {
                out.push((true, format!("The address part \u{201c}{p}\u{201d} is over {PATH_MAX} characters.")));
            }
        }
        let kws = self.keyword_list();
        if !kws.is_empty() && !hs.iter().any(|h| kws.iter().any(|k| h.to_lowercase().contains(k.as_str()))) {
            out.push((false, "No headline contains one of the keywords; ads that echo the search get more clicks.".into()));
        }
        let shouting = hs.iter().any(|h| h.len() > 4 && h.chars().filter(|c| c.is_alphabetic()).all(|c| c.is_uppercase()));
        if shouting || hs.iter().chain(ds.iter()).any(|t| t.contains("!!")) {
            out.push((true, "Google refuses ads in capitals or with repeated !.".into()));
        }
        if hs.iter().any(|h| h.contains('!')) {
            out.push((true, "Headlines can't contain \u{201c}!\u{201d}.".into()));
        }
        out
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AdPlan {
    pub campaign: String,
    pub final_url: String,
    pub daily_budget: String,
    /// Words that should never show your ads, one per line.
    pub negatives: String,
    pub groups: Vec<AdGroup>,
}

impl AdPlan {
    pub fn negative_list(&self) -> Vec<String> {
        self.negatives.lines().map(|k| k.trim().to_lowercase()).filter(|k| !k.is_empty()).collect()
    }
}

pub fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|w| {
            let small = ["and", "or", "for", "of", "in", "on", "to", "a", "the", "with", "at"];
            if small.contains(&w) {
                w.to_string()
            } else {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

fn first_upper(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Headline ideas for a keyword, all within the limit. Plain claims only: Google needs
/// "best", prices and offers to be backed up on the page, so they're left to the person.
pub fn suggest_headlines(keyword: &str, business: &str, city: &str) -> Vec<String> {
    let k = title_case(keyword);
    let b = business.trim();
    let c = title_case(city);
    let mut v = vec![
        k.clone(),
        format!("{k} in {c}"),
        format!("{k} Near You"),
        b.to_string(),
        format!("{b} {c}"),
        format!("Shop {k}"),
        format!("{k} Online"),
        "Order Online Today".into(),
        format!("Visit Us in {c}"),
        "See Our Full Range".into(),
        "Friendly Local Service".into(),
        "Get in Touch Today".into(),
        "Quick and Easy Ordering".into(),
        "See Prices and Options".into(),
        "Call or Order Online".into(),
    ];
    if c.is_empty() {
        v.retain(|h| !h.ends_with(" in ") && !h.ends_with(' ') && !h.starts_with("Visit Us"));
    }
    clean(v, HEADLINE_MAX)
}

pub fn suggest_descriptions(keyword: &str, business: &str, city: &str) -> Vec<String> {
    let k = keyword.trim().to_lowercase();
    let b = business.trim();
    let c = title_case(city);
    let place = if c.is_empty() { String::new() } else { format!(" in {c}") };
    let v = vec![
        format!("Looking for {k}? {b}{place} has what you need. Order online or visit us today."),
        format!("{} from {b}, made with care. See the range and order in minutes.", first_upper(&k)),
        format!("Friendly local service from {b}{place}. Get in touch today to find out more."),
        format!("Browse our {k} and find the right one for you. Order online today."),
        format!("{b}{place}: {k} and more. See what's available and order today."),
    ];
    clean(v, DESCRIPTION_MAX)
}

fn clean(v: Vec<String>, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in v {
        let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if s.len() < 3 || s.chars().count() > max || out.iter().any(|o| o.eq_ignore_ascii_case(&s)) {
            continue;
        }
        out.push(s);
    }
    out
}

/// An ad group for a topic: its keywords plus suggested headlines and descriptions.
pub fn group_for(name: &str, main: &str, keywords: &[String], business: &str, city: &str) -> AdGroup {
    let mut headlines = suggest_headlines(main, business, city);
    // Echo a couple more of the group's searches where they fit.
    for k in keywords.iter().filter(|k| *k != main && !crate::keywords::is_question(k)).take(4) {
        let h = title_case(k);
        if h.chars().count() <= HEADLINE_MAX && !headlines.iter().any(|x| x.eq_ignore_ascii_case(&h)) {
            headlines.insert(2.min(headlines.len()), h);
        }
    }
    headlines.truncate(HEADLINES);
    let mut descriptions = suggest_descriptions(main, business, city);
    descriptions.truncate(DESCRIPTIONS);
    let path1: String = main.split_whitespace().last().unwrap_or("").chars().filter(|c| c.is_alphanumeric()).take(PATH_MAX).collect();
    let mut g = AdGroup {
        name: name.to_string(),
        keywords: keywords.iter().filter(|k| !crate::keywords::is_question(k)).cloned().collect::<Vec<_>>().join("\n"),
        match_type: MatchType::Phrase,
        headlines,
        descriptions,
        path1: first_upper(&path1),
        path2: String::new(),
        final_url: String::new(),
    };
    g.pad();
    g
}

/// Words that usually mean someone isn't looking to buy.
pub const COMMON_NEGATIVES: &[&str] = &[
    "free", "jobs", "job", "career", "careers", "salary", "vacancies", "course", "courses", "training", "diy", "how to", "what is", "wiki",
    "wikipedia", "pdf", "template", "youtube", "reddit", "meaning", "definition", "used", "second hand", "recipe", "recipes", "history",
];

/// Negative keyword suggestions that aren't already in the plan, with the reason for each.
pub fn suggest_negatives(plan: &AdPlan, searches: &[String]) -> Vec<(String, String)> {
    let have = plan.negative_list();
    let targets: Vec<String> = plan.groups.iter().flat_map(|g| g.keyword_list()).collect();
    let mut out: Vec<(String, String)> = Vec::new();
    for w in COMMON_NEGATIVES {
        let w = w.to_string();
        // Don't suggest a word the advertiser is deliberately targeting.
        if have.contains(&w) || targets.iter().any(|t| format!(" {t} ").contains(&format!(" {w} "))) {
            continue;
        }
        let seen = searches.iter().filter(|s| format!(" {s} ").contains(&format!(" {w} "))).count();
        let why = if seen > 0 { format!("in {seen} of your searches") } else { "usually means people aren't buying".into() };
        out.push((w, why));
    }
    out.sort_by_key(|(_, why)| !why.starts_with("in "));
    out
}

/// Rows for a CSV that Google Ads Editor imports (Account → Import → From file).
pub fn editor_rows(plan: &AdPlan) -> Vec<Vec<String>> {
    let mut header: Vec<String> = ["Campaign", "Campaign Daily Budget", "Ad Group", "Keyword", "Criterion Type", "Final URL", "Path 1", "Path 2"].iter().map(|s| s.to_string()).collect();
    header.extend((1..=HEADLINES).map(|i| format!("Headline {i}")));
    header.extend((1..=DESCRIPTIONS).map(|i| format!("Description {i}")));
    header.push("Ad type".into());
    let width = header.len();
    let row = |cells: Vec<(usize, String)>| {
        let mut r = vec![String::new(); width];
        for (i, v) in cells {
            r[i] = v;
        }
        r
    };
    let campaign = if plan.campaign.trim().is_empty() { "Search campaign".to_string() } else { plan.campaign.trim().to_string() };
    let mut rows = vec![header];
    rows.push(row(vec![(0, campaign.clone()), (1, plan.daily_budget.trim().to_string())]));
    for n in plan.negative_list() {
        rows.push(row(vec![(0, campaign.clone()), (3, n), (4, "Campaign Negative Phrase".into())]));
    }
    for g in &plan.groups {
        let name = if g.name.trim().is_empty() { "Ad group".to_string() } else { g.name.trim().to_string() };
        for k in g.keyword_list() {
            rows.push(row(vec![(0, campaign.clone()), (2, name.clone()), (3, k), (4, g.match_type.label().into())]));
        }
        let url = if g.final_url.trim().is_empty() { plan.final_url.trim() } else { g.final_url.trim() };
        let mut cells = vec![(0, campaign.clone()), (2, name.clone()), (5, url.to_string()), (6, g.path1.trim().to_string()), (7, g.path2.trim().to_string())];
        for (i, h) in g.filled_headlines().iter().take(HEADLINES).enumerate() {
            cells.push((8 + i, h.to_string()));
        }
        for (i, d) in g.filled_descriptions().iter().take(DESCRIPTIONS).enumerate() {
            cells.push((8 + HEADLINES + i, d.to_string()));
        }
        cells.push((width - 1, "Responsive search ad".into()));
        rows.push(row(cells));
    }
    rows
}

/// A plan for the demo project.
pub fn sample() -> AdPlan {
    let g1 = group_for("Sourdough bread", "sourdough bread", &["sourdough bread".into(), "sourdough bread near me".into(), "buy sourdough bread".into()], "Example Bakery", "Springfield");
    let g2 = group_for("Birthday cakes", "birthday cakes", &["birthday cakes".into(), "birthday cake delivery".into(), "custom birthday cakes".into()], "Example Bakery", "Springfield");
    AdPlan {
        campaign: "Example Bakery – Search".into(),
        final_url: "https://example-bakery.test/".into(),
        daily_budget: "15".into(),
        negatives: "jobs\nrecipe\nfree".into(),
        groups: vec![g1, g2],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_ads() {
        let p = sample();
        for g in &p.groups {
            assert!(g.filled_headlines().len() >= 8, "{:?}", g.headlines);
            assert!(g.filled_headlines().iter().all(|h| h.chars().count() <= HEADLINE_MAX));
            assert!(g.filled_descriptions().len() >= 2 && g.filled_descriptions().iter().all(|d| d.chars().count() <= DESCRIPTION_MAX));
            assert!(g.problems().iter().all(|(hard, _)| !hard), "{:?}", g.problems());
        }
        let rows = editor_rows(&p);
        assert_eq!(rows[0].len(), 8 + 15 + 4 + 1);
        assert!(rows.iter().any(|r| r[4] == "Campaign Negative Phrase" && r[3] == "jobs"));
        assert!(rows.iter().any(|r| r[3] == "birthday cake delivery" && r[4] == "Phrase"));
        assert_eq!(rows.iter().filter(|r| r.last().map(|s| s.as_str()) == Some("Responsive search ad")).count(), 2);
        let mut bad = p.groups[0].clone();
        bad.headlines[0] = "FRESH BREAD NOW".into();
        bad.headlines[1] = "This headline is far too long for Google".into();
        assert!(bad.problems().iter().filter(|(h, _)| *h).count() >= 2);
        let negs = suggest_negatives(&p, &["sourdough bread recipe".into(), "bakery jobs".into()]);
        assert!(!negs.iter().any(|(w, _)| w == "jobs"), "already in the plan");
        assert_eq!(title_case("cakes for kids"), "Cakes for Kids");
    }
}

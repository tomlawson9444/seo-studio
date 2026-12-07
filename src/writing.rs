//! The writing helper: scores a draft (title, description, body) for a target keyword and
//! lists what to improve. Pure text analysis; nothing leaves the computer.

use serde::{Deserialize, Serialize};

/// A draft kept with its project, so writing survives closing the app.
#[derive(Clone, Serialize, Deserialize)]
pub struct Draft {
    pub keyword: String,
    pub title: String,
    pub meta: String,
    /// The article. Lines starting with `#` are subheadings.
    pub body: String,
    pub target_words: u32,
    #[serde(default)]
    pub related: Vec<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Draft { keyword: String::new(), title: String::new(), meta: String::new(), body: String::new(), target_words: 800, related: Vec::new() }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Good,
    Improve,
    Problem,
}

pub struct Check {
    pub level: Level,
    pub text: String,
    /// How much it counts towards the score.
    pub weight: f32,
    /// Share of the weight earned (0–1).
    pub earned: f32,
}

pub struct Analysis {
    pub score: u32,
    pub checks: Vec<Check>,
    pub words: usize,
    pub sentences: usize,
    pub avg_sentence: f32,
    pub long_sentences: usize,
    pub readability: f32,
    pub reading_minutes: f32,
    pub keyword_uses: usize,
    pub density: f32,
    pub headings: usize,
    /// Related words and whether the draft uses them.
    pub related: Vec<(String, bool)>,
}

fn words_of(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| !w.is_empty())
        .map(|w| w.to_lowercase().replace('’', "'"))
        .collect()
}

/// Counts whole-phrase occurrences of `phrase` (already split into words) in `words`.
fn count_phrase(words: &[String], phrase: &[String]) -> usize {
    if phrase.is_empty() || words.len() < phrase.len() {
        return 0;
    }
    words.windows(phrase.len()).filter(|w| w == &phrase).count()
}

fn contains_phrase(text: &str, phrase: &[String]) -> bool {
    count_phrase(&words_of(text), phrase) > 0
}

/// Rough English syllable count: groups of vowels, less a silent final "e".
fn syllables(word: &str) -> usize {
    let w: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if w.is_empty() {
        return 0;
    }
    let vowel = |c: char| "aeiouy".contains(c);
    let mut n: usize = 0;
    let mut prev = false;
    for &c in &w {
        let v = vowel(c);
        if v && !prev {
            n += 1;
        }
        prev = v;
    }
    if w.len() > 2 && w[w.len() - 1] == 'e' && !vowel(w[w.len() - 2]) && w[w.len() - 2] != 'l' {
        n = n.saturating_sub(1);
    }
    n.max(1)
}

pub fn readability_label(score: f32) -> &'static str {
    match score as i32 {
        i32::MIN..=29 => "very hard to read",
        30..=49 => "hard to read",
        50..=59 => "fairly hard",
        60..=69 => "plain English",
        70..=79 => "fairly easy",
        _ => "easy to read",
    }
}

pub fn analyze(d: &Draft) -> Analysis {
    let kw = words_of(&d.keyword);
    let has_kw = !kw.is_empty();
    let lines: Vec<&str> = d.body.lines().collect();
    let headings: Vec<&str> = lines.iter().filter(|l| l.trim_start().starts_with('#')).map(|l| l.trim_start().trim_start_matches('#').trim()).collect();
    let prose: String = lines.iter().filter(|l| !l.trim_start().starts_with('#')).cloned().collect::<Vec<_>>().join("\n");
    let all_words = words_of(&d.body.replace('#', " "));
    let words = all_words.len();

    // Sentences: split prose on . ! ? and blank lines.
    let mut sentence_lengths = Vec::new();
    let mut syl = 0usize;
    for para in prose.split("\n\n") {
        for s in para.split(['.', '!', '?']) {
            let w = words_of(s);
            if !w.is_empty() {
                syl += w.iter().map(|x| syllables(x)).sum::<usize>();
                sentence_lengths.push(w.len());
            }
        }
    }
    let sentences = sentence_lengths.len();
    let prose_words: usize = sentence_lengths.iter().sum();
    let avg_sentence = if sentences > 0 { prose_words as f32 / sentences as f32 } else { 0.0 };
    let long_sentences = sentence_lengths.iter().filter(|n| **n > 25).count();
    let readability = if prose_words > 0 {
        (206.835 - 1.015 * avg_sentence - 84.6 * (syl as f32 / prose_words as f32)).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let keyword_uses = count_phrase(&all_words, &kw);
    let density = if words > 0 && has_kw { keyword_uses as f32 * kw.len() as f32 / words as f32 * 100.0 } else { 0.0 };

    let times = if keyword_uses == 1 { "once".to_string() } else { format!("{keyword_uses} times") };
    let mut checks: Vec<Check> = Vec::new();
    let mut add = |weight: f32, earned: f32, text: String| {
        let level = if earned >= 0.99 { Level::Good } else if earned >= 0.4 { Level::Improve } else { Level::Problem };
        checks.push(Check { level, text, weight, earned });
    };

    if !has_kw {
        add(15.0, 0.0, "Type the keyword you want this article to be found for.".into());
    }

    // Title.
    let tlen = d.title.trim().chars().count();
    if tlen == 0 {
        add(10.0, 0.0, "Add a title (the headline shown in search results).".into());
    } else if (30..=60).contains(&tlen) {
        add(10.0, 1.0, format!("Title length is good ({tlen} characters)."));
    } else if tlen < 30 {
        add(10.0, 0.5, format!("Title is short ({tlen} characters); aim for 30–60."));
    } else {
        add(10.0, 0.5, format!("Title is long ({tlen} characters); search results cut it off after about 60."));
    }
    if has_kw && tlen > 0 {
        if contains_phrase(&d.title, &kw) {
            add(15.0, 1.0, "The keyword is in the title.".into());
        } else {
            add(15.0, 0.0, format!("Put \"{}\" in the title.", d.keyword.trim()));
        }
    }

    // Description.
    let mlen = d.meta.trim().chars().count();
    if mlen == 0 {
        add(8.0, 0.0, "Add a meta description: the short summary under the title in search results.".into());
    } else if (120..=160).contains(&mlen) {
        add(8.0, 1.0, format!("Description length is good ({mlen} characters)."));
    } else {
        add(8.0, 0.5, format!("Description is {mlen} characters; aim for 120–160."));
    }
    if has_kw && mlen > 0 {
        if contains_phrase(&d.meta, &kw) {
            add(5.0, 1.0, "The keyword is in the description.".into());
        } else {
            add(5.0, 0.0, "Use the keyword in the description too.".into());
        }
    }

    // Length.
    let target = d.target_words.max(100) as usize;
    let frac = (words as f32 / target as f32).min(1.0);
    if words >= target {
        add(25.0, 1.0, format!("Length is on target ({words} words)."));
    } else {
        add(25.0, frac, format!("Write more: {words} of about {target} words."));
    }

    if has_kw && words > 0 {
        let first: Vec<String> = all_words.iter().take(100).cloned().collect();
        if count_phrase(&first, &kw) > 0 {
            add(10.0, 1.0, "The keyword appears early (in the first 100 words).".into());
        } else {
            add(10.0, 0.0, "Mention the keyword in the first paragraph.".into());
        }
        if headings.iter().any(|h| contains_phrase(h, &kw)) {
            add(7.0, 1.0, "A subheading uses the keyword.".into());
        } else {
            add(7.0, 0.0, "Use the keyword in at least one subheading (start a line with #).".into());
        }
        if (0.5..=2.5).contains(&density) {
            add(8.0, 1.0, format!("Keyword used {times} ({density:.1}% of words) — natural."));
        } else if density < 0.5 {
            add(8.0, (density / 0.5).max(0.2), format!("Keyword used only {times} ({density:.1}%); use it a little more."));
        } else {
            add(8.0, 0.3, format!("Keyword used {times} ({density:.1}%): that reads as stuffing; use other wording."));
        }
    }

    if words > 0 {
        let need = (words / 300).clamp(2, 8);
        if headings.len() >= need {
            add(5.0, 1.0, format!("{} subheadings break the text up well.", headings.len()));
        } else {
            add(5.0, headings.len() as f32 / need as f32, format!("Add subheadings: about one every 300 words (start a line with #). Now {}.", headings.len()));
        }
        if prose_words < 30 {
            add(8.0, 0.0, "Write some paragraphs: there's no running text to read yet.".into());
        } else if readability >= 60.0 {
            add(8.0, 1.0, format!("Readability {readability:.0}: {}.", readability_label(readability)));
        } else {
            add(8.0, (readability / 60.0).max(0.2), format!("Readability {readability:.0}: {}. Use shorter sentences and simpler words.", readability_label(readability)));
        }
        let share = long_sentences as f32 / sentences.max(1) as f32;
        if share <= 0.2 {
            add(4.0, 1.0, "Sentence lengths are comfortable.".into());
        } else {
            add(4.0, 0.3, format!("{long_sentences} sentences are over 25 words; split some of them."));
        }
    }

    // Related words.
    let text_words = all_words.join(" ") + " " + &words_of(&d.title).join(" ");
    let related: Vec<(String, bool)> = d
        .related
        .iter()
        .map(|r| {
            let rw = words_of(r);
            let used = !rw.is_empty() && (count_phrase(&words_of(&text_words), &rw) > 0);
            (r.clone(), used)
        })
        .collect();
    if !related.is_empty() && words > 0 {
        let used = related.iter().filter(|r| r.1).count();
        let want = (related.len() as f32 * 0.5).ceil().max(1.0);
        let f = (used as f32 / want).min(1.0);
        if f >= 1.0 {
            add(8.0, 1.0, format!("Covers {used} of {} related words.", related.len()));
        } else {
            add(8.0, f, format!("Covers {used} of {} related words; work in a few more.", related.len()));
        }
    }

    let possible: f32 = checks.iter().map(|c| c.weight).sum();
    let earned: f32 = checks.iter().map(|c| c.weight * c.earned).sum();
    let score = if possible > 0.0 { (earned / possible * 100.0).round() as u32 } else { 0 };
    // Problems first, then things to improve, then what's already good.
    checks.sort_by_key(|c| match c.level {
        Level::Problem => 0,
        Level::Improve => 1,
        Level::Good => 2,
    });

    Analysis {
        score,
        checks,
        words,
        sentences,
        avg_sentence,
        long_sentences,
        readability,
        reading_minutes: words as f32 / 230.0,
        keyword_uses,
        density,
        headings: headings.len(),
        related,
    }
}

/// Picks related words from keyword ideas: the extra words searchers add to the keyword.
pub fn related_from_ideas(keyword: &str, ideas: &[String]) -> Vec<String> {
    let kw = words_of(keyword);
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for idea in ideas {
        let w = words_of(idea);
        let extra: Vec<&String> = w.iter().filter(|x| !kw.contains(x) && x.len() > 2 && !crate::audit::STOPWORDS.contains(&x.as_str())).collect();
        for x in &extra {
            *counts.entry((*x).clone()).or_default() += 1;
        }
        for pair in w.windows(2) {
            if pair.iter().all(|x| !kw.contains(x) && x.len() > 2 && !crate::audit::STOPWORDS.contains(&x.as_str())) {
                *counts.entry(format!("{} {}", pair[0], pair[1])).or_default() += 2;
            }
        }
    }
    let mut v: Vec<(String, usize)> = counts.into_iter().filter(|(_, n)| *n >= 2).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out: Vec<String> = Vec::new();
    for (t, _) in v {
        // Skip a single word already covered by a chosen two-word phrase.
        if out.iter().any(|o| o.split(' ').any(|p| p == t) || t.split(' ').all(|p| out.contains(&p.to_string()))) {
            continue;
        }
        out.push(t);
        if out.len() >= 16 {
            break;
        }
    }
    out
}

/// Reads an article from a web page: its title, meta description, and the headings and
/// paragraphs of the main content in order (headings become `#` lines).
pub fn draft_from_html(html: &str) -> (String, String, String) {
    use scraper::{Html, Selector};
    let doc = Html::parse_document(html);
    let text_of = |e: scraper::ElementRef| e.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    let title = Selector::parse("title").ok().and_then(|s| doc.select(&s).next().map(text_of)).unwrap_or_default();
    let meta = Selector::parse("meta[name=description]")
        .ok()
        .and_then(|s| doc.select(&s).next().and_then(|e| e.value().attr("content").map(|c| c.trim().to_string())))
        .unwrap_or_default();
    // The main content if the page marks it, else the whole body.
    let root = ["article", "main", "[role=main]", "body"]
        .iter()
        .filter_map(|q| Selector::parse(q).ok())
        .find_map(|s| doc.select(&s).find(|e| text_of(*e).split_whitespace().count() > 80));
    let mut body = String::new();
    if let (Some(root), Ok(blocks)) = (root, Selector::parse("h1, h2, h3, h4, p, li")) {
        let mut last = String::new();
        for e in root.select(&blocks) {
            let t = text_of(e);
            if t.is_empty() || t == last {
                continue;
            }
            match e.value().name() {
                "h1" | "h2" | "h3" | "h4" => body.push_str(&format!("\n# {t}\n")),
                "li" => body.push_str(&format!("- {t}\n")),
                _ => {
                    if t.split_whitespace().count() < 4 {
                        continue; // bylines, buttons and captions
                    }
                    body.push_str(&format!("{t}\n\n"));
                }
            }
            last = t;
        }
    }
    (title, meta, body.trim().to_string())
}

/// A sample draft for the demo project, so the screen shows what it does.
pub fn sample() -> Draft {
    Draft {
        keyword: "sourdough starter".into(),
        title: "How to Make a Sourdough Starter at Home".into(),
        meta: "A simple day-by-day guide to making a sourdough starter with just flour and water, plus how to feed it and fix common problems.".into(),
        body: "Making a sourdough starter takes about a week and needs only flour, water and a jar. This guide walks you through each day.\n\n# What you need\nUse a clean glass jar, wholemeal or rye flour, and lukewarm water. A kitchen scale helps you measure.\n\n# Day one to day three\nMix equal weights of flour and water. Cover the jar loosely and leave it somewhere warm. Small bubbles mean the wild yeast is waking up.\n\n# Feeding your starter\nEach day, discard half and add fresh flour and water. The smell will change from sharp to sweet and yeasty.\n\n# Common problems\nIf a grey liquid forms on top, the starter is hungry. Stir it in or pour it off, then feed it.".into(),
        target_words: 800,
        related: vec!["recipe".into(), "flour".into(), "discard".into(), "feeding".into(), "rye".into(), "jar".into(), "bread".into(), "yeast".into()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_sample_sensibly() {
        let a = analyze(&sample());
        assert!(a.words > 100 && a.words < 200, "{}", a.words);
        assert!(a.keyword_uses >= 1);
        assert!(a.score > 40 && a.score < 95, "{}", a.score);
        assert_eq!(a.headings, 4);
    }

    #[test]
    fn empty_draft_is_zero() {
        assert_eq!(analyze(&Draft::default()).score, 0);
    }

    #[test]
    fn syllable_counts() {
        assert_eq!(syllables("bread"), 1);
        assert_eq!(syllables("make"), 1);
        assert_eq!(syllables("sourdough"), 2);
        assert_eq!(syllables("table"), 2);
    }
}

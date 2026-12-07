//! Fetching pages, reading their SEO facts, crawling a site and listing its issues.

use eframe::egui;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use url::Url;

/// Identifies as an ordinary desktop browser: many sites (and their firewalls) turn away
/// anything that calls itself a "bot", which left audits and comparisons with nothing to read.
pub const DEFAULT_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";

// ---------------------------------------------------------------------------------------------
// Fetching

/// The web client every check uses.
pub type Agent = reqwest::blocking::Client;

pub fn agent(user_agent: &str) -> Agent {
    let ua = if user_agent.trim().is_empty() { DEFAULT_UA } else { user_agent.trim() };
    reqwest::blocking::Client::builder()
        .user_agent(ua)
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::limited(10))
        // Header names written the way browsers write them ("User-Agent", not "user-agent"):
        // some site firewalls refuse all-lowercase headers as a sign of an automated visitor.
        .http1_title_case_headers()
        .build()
        .unwrap_or_else(|_| reqwest::blocking::Client::new())
}

pub struct Fetched {
    pub status: u16,
    pub final_url: String,
    pub body: String,
    pub content_type: String,
    pub bytes: usize,
    pub ms: u64,
    pub error: Option<String>,
}

pub fn fetch(agent: &Agent, url: &str) -> Fetched {
    use std::io::Read;
    let start = Instant::now();
    let req = agent
        .get(url)
        .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8")
        .header("Accept-Language", "en-GB,en;q=0.9");
    match req.send() {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let final_url = resp.url().to_string();
            let content_type = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            let mut bytes = Vec::new();
            let _ = resp.take(8 * 1024 * 1024).read_to_end(&mut bytes);
            let ms = start.elapsed().as_millis() as u64;
            Fetched {
                status,
                final_url,
                bytes: bytes.len(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
                content_type,
                ms,
                error: None,
            }
        }
        Err(e) => {
            let mut msg = e.to_string();
            let mut src = std::error::Error::source(&e);
            while let Some(inner) = src {
                msg = format!("{msg}: {inner}");
                src = inner.source();
            }
            Fetched {
                status: 0,
                final_url: url.to_string(),
                body: String::new(),
                content_type: String::new(),
                bytes: 0,
                ms: start.elapsed().as_millis() as u64,
                error: Some(msg),
            }
        }
    }
}

/// Turns "example.com" or "http://example.com/x" into a full address.
pub fn normalize_start(input: &str) -> Option<Url> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    let with_scheme = if t.starts_with("http://") || t.starts_with("https://") {
        t.to_string()
    } else {
        format!("https://{t}")
    };
    Url::parse(&with_scheme).ok().filter(|u| u.host_str().is_some())
}

pub fn host_of(url: &str) -> Option<String> {
    let u = normalize_start(url)?;
    Some(bare_host(u.host_str()?))
}

pub fn bare_host(h: &str) -> String {
    h.trim_start_matches("www.").to_ascii_lowercase()
}

// ---------------------------------------------------------------------------------------------
// Reading a page

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct PageData {
    pub url: String,
    pub final_url: String,
    pub status: u16,
    pub load_ms: u64,
    pub bytes: usize,
    pub is_html: bool,
    pub title: String,
    pub title_count: usize,
    pub meta_desc: String,
    pub h1: Vec<String>,
    pub h2: Vec<String>,
    pub canonical: String,
    pub noindex: bool,
    pub lang: String,
    pub viewport: bool,
    pub structured_data: bool,
    pub open_graph: bool,
    pub word_count: usize,
    pub images: usize,
    pub images_no_alt: usize,
    pub internal_link_count: usize,
    pub external_link_count: usize,
    pub nofollow_links: usize,
    pub depth: u32,
    pub inlinks: u32,
    pub error: Option<String>,
    pub issues: Vec<IssueKind>,
    #[serde(skip)]
    pub internal_links: Vec<String>,
    #[serde(skip)]
    pub text: String,
}

fn sel(s: &str) -> Selector {
    Selector::parse(s).expect("valid selector")
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn same_site(a: &str, b: &str) -> bool {
    bare_host(a) == bare_host(b)
}

/// Resolve a link, drop fragments; keep http(s) only.
pub fn resolve(base: &Url, href: &str) -> Option<Url> {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.starts_with("mailto:")
        || href.starts_with("tel:")
        || href.starts_with("javascript:")
    {
        return None;
    }
    let mut u = base.join(href).ok()?;
    if u.scheme() != "http" && u.scheme() != "https" {
        return None;
    }
    u.set_fragment(None);
    Some(u)
}

const SKIP_EXT: &[&str] = &[
    ".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".pdf", ".zip", ".mp4", ".mp3", ".css",
    ".js", ".ico", ".xml", ".json", ".woff", ".woff2", ".ttf", ".avi", ".mov", ".doc", ".docx",
    ".xls", ".xlsx", ".ppt", ".gz", ".rar", ".exe", ".dmg",
];

fn looks_like_page(u: &Url) -> bool {
    let p = u.path().to_ascii_lowercase();
    !SKIP_EXT.iter().any(|e| p.ends_with(e))
}

pub fn analyze(url: &str, f: &Fetched, depth: u32) -> PageData {
    let mut p = PageData {
        url: url.to_string(),
        final_url: f.final_url.clone(),
        status: f.status,
        load_ms: f.ms,
        bytes: f.bytes,
        depth,
        error: f.error.clone(),
        ..Default::default()
    };
    p.is_html = f.content_type.contains("html") || (f.content_type.is_empty() && f.body.trim_start().starts_with('<'));
    if !p.is_html || f.status >= 400 || f.status == 0 {
        return p;
    }
    let base = Url::parse(&f.final_url).or_else(|_| Url::parse(url));
    let Ok(base) = base else { return p };
    let base_host = base.host_str().unwrap_or("").to_string();
    let doc = Html::parse_document(&f.body);

    let titles: Vec<String> = doc.select(&sel("title")).map(|t| clean(&t.text().collect::<String>())).collect();
    p.title_count = titles.len();
    p.title = titles.first().cloned().unwrap_or_default();

    for m in doc.select(&sel("meta")) {
        let name = m.value().attr("name").or(m.value().attr("property")).unwrap_or("").to_ascii_lowercase();
        let content = m.value().attr("content").unwrap_or("");
        match name.as_str() {
            "description" => p.meta_desc = clean(content),
            "robots" => {
                if content.to_ascii_lowercase().contains("noindex") {
                    p.noindex = true
                }
            }
            "viewport" => p.viewport = true,
            n if n.starts_with("og:") => p.open_graph = true,
            _ => {}
        }
    }
    p.h1 = doc.select(&sel("h1")).map(|h| clean(&h.text().collect::<String>())).collect();
    p.h2 = doc.select(&sel("h2")).map(|h| clean(&h.text().collect::<String>())).take(30).collect();
    if let Some(c) = doc.select(&sel("link[rel=canonical]")).next() {
        p.canonical = c.value().attr("href").unwrap_or("").to_string();
    }
    if let Some(h) = doc.select(&sel("html")).next() {
        p.lang = h.value().attr("lang").unwrap_or("").to_string();
    }
    p.structured_data = doc.select(&sel("script[type=\"application/ld+json\"], [itemscope]")).next().is_some();

    for img in doc.select(&sel("img")) {
        p.images += 1;
        if img.value().attr("alt").map(|a| a.trim().is_empty()).unwrap_or(true) {
            p.images_no_alt += 1;
        }
    }

    let mut seen = HashSet::new();
    for a in doc.select(&sel("a[href]")) {
        let href = a.value().attr("href").unwrap_or("");
        let rel = a.value().attr("rel").unwrap_or("").to_ascii_lowercase();
        if rel.contains("nofollow") {
            p.nofollow_links += 1;
        }
        let Some(u) = resolve(&base, href) else { continue };
        let h = u.host_str().unwrap_or("");
        if same_site(h, &base_host) {
            p.internal_link_count += 1;
            if looks_like_page(&u) && seen.insert(u.to_string()) {
                p.internal_links.push(u.to_string());
            }
        } else {
            p.external_link_count += 1;
        }
    }

    // Visible text.
    let mut text = String::new();
    if let Some(body) = doc.select(&sel("body")).next() {
        for node in body.descendants() {
            if let Some(t) = node.value().as_text() {
                let hidden = node.ancestors().any(|a| {
                    a.value()
                        .as_element()
                        .map(|e| matches!(e.name(), "script" | "style" | "noscript" | "template" | "svg"))
                        .unwrap_or(false)
                });
                if !hidden {
                    text.push_str(t);
                    text.push(' ');
                }
            }
        }
    }
    let text = clean(&text);
    p.word_count = text.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count();
    p.text = text;
    p
}

// ---------------------------------------------------------------------------------------------
// Issues

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Notice,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Notice => "Notice",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum IssueKind {
    BrokenPage,
    Unreachable,
    MissingTitle,
    DuplicateTitle,
    BrokenInternalLinks,
    MultipleTitleTags,
    MissingMetaDescription,
    DuplicateMetaDescription,
    MissingH1,
    TitleTooLong,
    TitleTooShort,
    LowWordCount,
    ImagesMissingAlt,
    SlowPage,
    LargePage,
    NotHttps,
    MissingViewport,
    MultipleH1,
    MetaDescriptionTooLong,
    NoCanonical,
    Noindex,
    MissingLang,
    NoStructuredData,
    NoOpenGraph,
    SingleInlink,
    DeepPage,
    LongUrl,
    Redirected,
}

impl IssueKind {
    pub fn severity(self) -> Severity {
        use IssueKind::*;
        match self {
            BrokenPage | Unreachable | MissingTitle | DuplicateTitle | BrokenInternalLinks
            | MultipleTitleTags => Severity::Error,
            MissingMetaDescription | DuplicateMetaDescription | MissingH1 | TitleTooLong
            | TitleTooShort | LowWordCount | ImagesMissingAlt | SlowPage | LargePage | NotHttps
            | MissingViewport => Severity::Warning,
            _ => Severity::Notice,
        }
    }

    pub fn title(self) -> &'static str {
        use IssueKind::*;
        match self {
            BrokenPage => "Pages returning an error code (4xx/5xx)",
            Unreachable => "Pages that could not be reached",
            MissingTitle => "Pages without a title tag",
            DuplicateTitle => "Pages with duplicate title tags",
            BrokenInternalLinks => "Pages linking to broken internal pages",
            MultipleTitleTags => "Pages with more than one title tag",
            MissingMetaDescription => "Pages without a meta description",
            DuplicateMetaDescription => "Pages with duplicate meta descriptions",
            MissingH1 => "Pages without an H1 heading",
            TitleTooLong => "Title tag too long (over 60 characters)",
            TitleTooShort => "Title tag too short (under 30 characters)",
            LowWordCount => "Low word count (under 200 words)",
            ImagesMissingAlt => "Images without alt text",
            SlowPage => "Slow page load (over 1.5 seconds)",
            LargePage => "Large HTML size (over 2 MB)",
            NotHttps => "Pages not served over HTTPS",
            MissingViewport => "No mobile viewport tag",
            MultipleH1 => "More than one H1 heading",
            MetaDescriptionTooLong => "Meta description too long (over 160 characters)",
            NoCanonical => "No canonical link",
            Noindex => "Pages blocked from indexing (noindex)",
            MissingLang => "No language declared on the page",
            NoStructuredData => "No structured data (schema markup)",
            NoOpenGraph => "No Open Graph tags for social sharing",
            SingleInlink => "Pages with only one incoming internal link",
            DeepPage => "Pages more than 3 clicks from the start page",
            LongUrl => "URLs longer than 100 characters",
            Redirected => "Linked pages that redirect",
        }
    }

    pub fn advice(self) -> &'static str {
        use IssueKind::*;
        match self {
            BrokenPage => "Fix or remove these pages, and update the links pointing at them. Broken pages waste crawl budget and frustrate visitors.",
            Unreachable => "The server did not answer. Check that the address works and that the server isn't blocking crawlers.",
            MissingTitle => "Every page needs a unique, descriptive <title>. It is the headline shown in search results.",
            DuplicateTitle => "Give each page its own title so search engines can tell them apart.",
            BrokenInternalLinks => "These pages link to addresses that return errors. Update or remove those links.",
            MultipleTitleTags => "Keep exactly one <title> tag per page.",
            MissingMetaDescription => "Write a 120–160 character summary. Search engines often show it under your title.",
            DuplicateMetaDescription => "Write a different description for each page.",
            MissingH1 => "Add one H1 heading that says what the page is about.",
            TitleTooLong => "Search results cut long titles off. Keep the important words in the first 60 characters.",
            TitleTooShort => "Short titles waste space in search results. Add a few descriptive words.",
            LowWordCount => "Thin pages rarely rank. Add useful content or merge them with related pages.",
            ImagesMissingAlt => "Describe each image in its alt attribute; it helps accessibility and image search.",
            SlowPage => "Speed up the server, compress files and reduce what loads first.",
            LargePage => "Very large pages load slowly. Remove inline data and unused code.",
            NotHttps => "Serve every page over HTTPS. Browsers mark plain HTTP as not secure.",
            MissingViewport => "Add <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"> for phones.",
            MultipleH1 => "Usually one H1 per page is clearest; use H2s for sections.",
            MetaDescriptionTooLong => "Descriptions over about 160 characters get cut off.",
            NoCanonical => "A canonical link tells search engines which address is the main one.",
            Noindex => "Check that these pages really should stay out of search results.",
            MissingLang => "Add lang=\"…\" to the <html> tag so search engines know the language.",
            NoStructuredData => "Schema markup can earn rich results (stars, prices, FAQs) in search.",
            NoOpenGraph => "Open Graph tags control how links look when shared on social media.",
            SingleInlink => "Link to these pages from more places so visitors and crawlers find them.",
            DeepPage => "Important pages should be reachable within three clicks from the home page.",
            LongUrl => "Short, readable addresses are easier to share and understand.",
            Redirected => "Link straight to the final address instead of through a redirect.",
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Report

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct AuditReport {
    pub start_url: String,
    pub date: String,
    pub pages: Vec<PageData>,
    pub health: u32,
    pub robots_txt: bool,
    pub sitemap_xml: bool,
    pub stopped_early: bool,
}

impl AuditReport {
    /// Why a crawl found nothing usable (the site refused, or couldn't be reached), if so.
    pub fn site_problem(&self) -> Option<String> {
        if self.pages.iter().any(|p| p.is_html && (200..400).contains(&p.status)) {
            return None;
        }
        let first = self.pages.first();
        Some(match first {
            None => "no pages could be read".to_string(),
            Some(p) if p.status == 0 => format!("couldn't be reached ({})", p.error.clone().unwrap_or_else(|| "no answer".into())),
            Some(p) if matches!(p.status, 401 | 403 | 429 | 503) => format!(
                "refused the visit (code {}). The site blocks automated visitors; try again later, or set a different browser identity under Projects & Settings",
                p.status
            ),
            Some(p) if p.status >= 400 => format!("answered with an error (code {})", p.status),
            Some(_) => "had no readable web pages".to_string(),
        })
    }

    pub fn count(&self, sev: Severity) -> usize {
        self.pages
            .iter()
            .flat_map(|p| p.issues.iter())
            .filter(|i| i.severity() == sev)
            .count()
    }

    /// Issue kind → affected page indexes, most severe and most common first.
    pub fn grouped(&self) -> Vec<(IssueKind, Vec<usize>)> {
        let mut map: HashMap<IssueKind, Vec<usize>> = HashMap::new();
        for (i, p) in self.pages.iter().enumerate() {
            for k in &p.issues {
                map.entry(*k).or_default().push(i);
            }
        }
        let mut v: Vec<_> = map.into_iter().collect();
        v.sort_by(|a, b| a.0.severity().cmp(&b.0.severity()).then(b.1.len().cmp(&a.1.len())).then(a.0.cmp(&b.0)));
        v
    }

    pub fn avg_load_ms(&self) -> u64 {
        let ok: Vec<_> = self.pages.iter().filter(|p| p.status > 0).collect();
        if ok.is_empty() {
            0
        } else {
            ok.iter().map(|p| p.load_ms).sum::<u64>() / ok.len() as u64
        }
    }

    pub fn status_breakdown(&self) -> [usize; 4] {
        // 2xx, 3xx (redirected), 4xx/5xx, failed
        let mut out = [0; 4];
        for p in &self.pages {
            let redirected = !p.final_url.is_empty() && p.final_url.trim_end_matches('/') != p.url.trim_end_matches('/');
            match p.status {
                0 => out[3] += 1,
                s if s >= 400 => out[2] += 1,
                _ if redirected => out[1] += 1,
                _ => out[0] += 1,
            }
        }
        out
    }

    pub fn sample() -> AuditReport {
        let mk = |url: &str, title: &str, words: usize, ms: u64, issues: Vec<IssueKind>, status: u16| PageData {
            url: format!("https://example-bakery.test{url}"),
            final_url: format!("https://example-bakery.test{url}"),
            status,
            load_ms: ms,
            bytes: 48_000,
            is_html: true,
            title: title.into(),
            title_count: 1,
            meta_desc: "Sample description".into(),
            h1: vec![title.into()],
            word_count: words,
            images: 6,
            images_no_alt: if issues.contains(&IssueKind::ImagesMissingAlt) { 3 } else { 0 },
            issues,
            inlinks: 4,
            ..Default::default()
        };
        use IssueKind::*;
        let pages = vec![
            mk("/", "Example Bakery – Fresh bread daily", 640, 420, vec![NoStructuredData], 200),
            mk("/recipes/sourdough", "Sourdough bread recipe", 1820, 610, vec![TitleTooShort], 200),
            mk("/guides/croissants", "How to make croissants at home", 2240, 730, vec![ImagesMissingAlt], 200),
            mk("/cakes/gluten-free", "Gluten free cakes", 310, 1900, vec![SlowPage, TitleTooShort, MissingMetaDescription], 200),
            mk("/order", "Order celebration cakes online for delivery", 180, 380, vec![LowWordCount], 200),
            mk("/blog/rye", "Rye bread benefits: why bakers love it", 950, 520, vec![NoOpenGraph], 200),
            mk("/blog/starter", "What is a starter culture and how to keep one", 1100, 480, vec![SingleInlink], 200),
            mk("/blog/flour", "The best pastry flour for flaky layers", 870, 450, vec![], 200),
            mk("/old-menu", "", 0, 210, vec![BrokenPage], 404),
            mk("/about", "About our bakery and our bakers", 520, 390, vec![], 200),
            mk("/contact", "Contact and opening hours – Example Bakery", 160, 360, vec![LowWordCount], 200),
        ];
        AuditReport {
            start_url: "https://example-bakery.test/".into(),
            date: "2026-12-01".into(),
            health: health_score(&pages),
            pages,
            robots_txt: true,
            sitemap_xml: true,
            stopped_early: false,
        }
    }
}

pub fn health_score(pages: &[PageData]) -> u32 {
    if pages.is_empty() {
        return 0;
    }
    let mut penalty = 0.0;
    for p in pages {
        let worst = p.issues.iter().map(|i| i.severity()).min();
        penalty += match worst {
            Some(Severity::Error) => 1.0,
            Some(Severity::Warning) => 0.2,
            Some(Severity::Notice) => 0.05,
            None => 0.0,
        };
    }
    ((1.0 - penalty / pages.len() as f64) * 100.0).round().clamp(0.0, 100.0) as u32
}

fn page_issues(p: &PageData) -> Vec<IssueKind> {
    use IssueKind::*;
    let mut v = Vec::new();
    if p.status == 0 {
        v.push(Unreachable);
        return v;
    }
    if p.status >= 400 {
        v.push(BrokenPage);
        return v;
    }
    if !p.is_html {
        return v;
    }
    if p.title.is_empty() {
        v.push(MissingTitle);
    } else if p.title.chars().count() > 60 {
        v.push(TitleTooLong);
    } else if p.title.chars().count() < 30 {
        v.push(TitleTooShort);
    }
    if p.title_count > 1 {
        v.push(MultipleTitleTags);
    }
    if p.meta_desc.is_empty() {
        v.push(MissingMetaDescription);
    } else if p.meta_desc.chars().count() > 160 {
        v.push(MetaDescriptionTooLong);
    }
    if p.h1.is_empty() {
        v.push(MissingH1);
    } else if p.h1.len() > 1 {
        v.push(MultipleH1);
    }
    if p.word_count < 200 {
        v.push(LowWordCount);
    }
    if p.images_no_alt > 0 {
        v.push(ImagesMissingAlt);
    }
    if p.load_ms > 1500 {
        v.push(SlowPage);
    }
    if p.bytes > 2 * 1024 * 1024 {
        v.push(LargePage);
    }
    if p.final_url.starts_with("http://") {
        v.push(NotHttps);
    }
    if !p.viewport {
        v.push(MissingViewport);
    }
    if p.canonical.is_empty() {
        v.push(NoCanonical);
    }
    if p.noindex {
        v.push(Noindex);
    }
    if p.lang.is_empty() {
        v.push(MissingLang);
    }
    if !p.structured_data {
        v.push(NoStructuredData);
    }
    if !p.open_graph {
        v.push(NoOpenGraph);
    }
    if p.depth > 3 {
        v.push(DeepPage);
    }
    if p.url.len() > 100 {
        v.push(LongUrl);
    }
    v
}

fn finish_issues(pages: &mut [PageData]) {
    // Inlinks and broken targets.
    let mut inlinks: HashMap<String, u32> = HashMap::new();
    for p in pages.iter() {
        for l in &p.internal_links {
            *inlinks.entry(l.trim_end_matches('/').to_string()).or_default() += 1;
        }
    }
    let broken: HashSet<String> = pages
        .iter()
        .filter(|p| p.status >= 400 || p.status == 0)
        .map(|p| p.url.trim_end_matches('/').to_string())
        .collect();
    let redirected: HashSet<String> = pages
        .iter()
        .filter(|p| !p.final_url.is_empty() && p.final_url.trim_end_matches('/') != p.url.trim_end_matches('/'))
        .map(|p| p.url.trim_end_matches('/').to_string())
        .collect();
    let mut titles: HashMap<String, usize> = HashMap::new();
    let mut descs: HashMap<String, usize> = HashMap::new();
    for p in pages.iter().filter(|p| p.status > 0 && p.status < 400 && p.is_html) {
        if !p.title.is_empty() {
            *titles.entry(p.title.to_lowercase()).or_default() += 1;
        }
        if !p.meta_desc.is_empty() {
            *descs.entry(p.meta_desc.to_lowercase()).or_default() += 1;
        }
    }
    for (i, p) in pages.iter_mut().enumerate() {
        p.inlinks = *inlinks.get(p.url.trim_end_matches('/')).unwrap_or(&0);
        let mut issues = page_issues(p);
        if p.status > 0 && p.status < 400 && p.is_html {
            if titles.get(&p.title.to_lowercase()).copied().unwrap_or(0) > 1 && !p.title.is_empty() {
                issues.push(IssueKind::DuplicateTitle);
            }
            if descs.get(&p.meta_desc.to_lowercase()).copied().unwrap_or(0) > 1 && !p.meta_desc.is_empty() {
                issues.push(IssueKind::DuplicateMetaDescription);
            }
            if p.internal_links.iter().any(|l| broken.contains(l.trim_end_matches('/'))) {
                issues.push(IssueKind::BrokenInternalLinks);
            }
            if p.internal_links.iter().any(|l| redirected.contains(l.trim_end_matches('/'))) {
                issues.push(IssueKind::Redirected);
            }
            if i > 0 && p.inlinks == 1 {
                issues.push(IssueKind::SingleInlink);
            }
        }
        issues.sort();
        issues.dedup();
        p.issues = issues;
    }
}

// ---------------------------------------------------------------------------------------------
// Crawler

#[derive(Default)]
pub struct CrawlProgress {
    pub done: usize,
    pub queued: usize,
    pub current: String,
    pub log: Vec<String>,
    pub report: Option<AuditReport>,
    pub error: Option<String>,
}

pub struct Crawl {
    pub progress: Arc<Mutex<CrawlProgress>>,
    pub cancel: Arc<AtomicBool>,
    pub max_pages: usize,
}

impl Crawl {
    pub fn finished(&self) -> bool {
        let p = self.progress.lock().unwrap();
        p.report.is_some() || p.error.is_some()
    }
}

fn robots_rules(agent: &Agent, root: &Url) -> (bool, Vec<String>) {
    let Ok(u) = root.join("/robots.txt") else { return (false, vec![]) };
    let f = fetch(agent, u.as_str());
    if f.status != 200 || f.content_type.contains("html") {
        return (false, vec![]);
    }
    let mut applies = false;
    let mut rules = Vec::new();
    for line in f.body.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
        match k.as_str() {
            "user-agent" => applies = v == "*",
            "disallow" if applies && !v.is_empty() => rules.push(v.to_string()),
            _ => {}
        }
    }
    (true, rules)
}

pub fn start_crawl(start: &str, max_pages: usize, user_agent: &str, ctx: egui::Context) -> Result<Crawl, String> {
    let root = normalize_start(start).ok_or_else(|| "Please enter a website address, like example.com".to_string())?;
    let progress = Arc::new(Mutex::new(CrawlProgress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let crawl = Crawl { progress: progress.clone(), cancel: cancel.clone(), max_pages };
    let ua = user_agent.to_string();
    std::thread::spawn(move || {
        let report = run_crawl(root, max_pages, &ua, &progress, &cancel, &ctx, 4);
        progress.lock().unwrap().report = Some(report);
        ctx.request_repaint();
    });
    Ok(crawl)
}

/// Crawl a site with a few workers and return its report.
pub fn run_crawl(
    root: Url,
    max_pages: usize,
    ua: &str,
    progress: &Arc<Mutex<CrawlProgress>>,
    cancel: &Arc<AtomicBool>,
    ctx: &egui::Context,
    workers: usize,
) -> AuditReport {
    let agent = agent(ua);
    let host = root.host_str().unwrap_or("").to_string();
    progress.lock().unwrap().log.push(format!("Reading robots.txt for {host}"));
    let (robots_txt, disallow) = robots_rules(&agent, &root);
    let sitemap_xml = root
        .join("/sitemap.xml")
        .map(|u| {
            let f = fetch(&agent, u.as_str());
            f.status == 200 && !f.content_type.contains("html")
        })
        .unwrap_or(false);

    struct Shared {
        queue: VecDeque<(String, u32)>,
        seen: HashSet<String>,
        in_flight: usize,
        pages: Vec<PageData>,
        finals: HashSet<String>,
    }
    let key = |s: &str| s.trim_end_matches('/').to_string();
    let shared = Arc::new(Mutex::new(Shared {
        queue: VecDeque::from([(root.to_string(), 0)]),
        seen: HashSet::from([key(root.as_str())]),
        in_flight: 0,
        pages: Vec::new(),
        finals: HashSet::new(),
    }));
    let disallow = Arc::new(disallow);
    // Politeness: when a site that already let us in starts refusing (its firewall reacting to
    // several quick requests), space requests out and retry instead of recording refusals.
    let pace_ms = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let next_slot = Arc::new(Mutex::new(Instant::now()));
    let any_ok = Arc::new(AtomicBool::new(false));

    std::thread::scope(|s| {
        for _ in 0..workers.max(1) {
            let (pace_ms, next_slot, any_ok) = (pace_ms.clone(), next_slot.clone(), any_ok.clone());
            let shared = shared.clone();
            let agent = agent.clone();
            let disallow = disallow.clone();
            let host = host.clone();
            s.spawn(move || loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let job = {
                    let mut sh = shared.lock().unwrap();
                    if sh.pages.len() + sh.in_flight >= max_pages {
                        if sh.in_flight == 0 {
                            break;
                        }
                        None
                    } else if let Some(j) = sh.queue.pop_front() {
                        sh.in_flight += 1;
                        Some(j)
                    } else if sh.in_flight == 0 {
                        break;
                    } else {
                        None
                    }
                };
                let Some((url, depth)) = job else {
                    std::thread::sleep(Duration::from_millis(40));
                    continue;
                };
                {
                    let mut pr = progress.lock().unwrap();
                    pr.current = url.clone();
                }
                ctx.request_repaint();
                let wait_turn = || {
                    let pace = pace_ms.load(Ordering::Relaxed);
                    if pace == 0 {
                        return;
                    }
                    let when = {
                        let mut next = next_slot.lock().unwrap();
                        let when = (*next).max(Instant::now());
                        *next = when + Duration::from_millis(pace);
                        when
                    };
                    let now = Instant::now();
                    if when > now {
                        std::thread::sleep(when - now);
                    }
                };
                wait_turn();
                let mut f = fetch(&agent, &url);
                let mut tries = 0;
                while matches!(f.status, 403 | 429 | 503) && any_ok.load(Ordering::Relaxed) && tries < 3 && !cancel.load(Ordering::Relaxed) {
                    tries += 1;
                    let pace = (pace_ms.load(Ordering::Relaxed) * 2).clamp(1500, 6000);
                    pace_ms.store(pace, Ordering::Relaxed);
                    {
                        let mut pr = progress.lock().unwrap();
                        pr.log.push(format!("{} asked us to slow down; waiting {:.1} s", host, pace as f32 / 1000.0));
                    }
                    std::thread::sleep(Duration::from_millis(pace));
                    wait_turn();
                    f = fetch(&agent, &url);
                }
                if (200..400).contains(&f.status) {
                    any_ok.store(true, Ordering::Relaxed);
                }
                let page = analyze(&url, &f, depth);
                let mut sh = shared.lock().unwrap();
                sh.in_flight -= 1;
                // A redirect to a page we already have is the same page: keep one copy.
                let final_key = key(if page.final_url.is_empty() { &url } else { &page.final_url });
                sh.seen.insert(final_key.clone());
                if !sh.finals.insert(final_key) {
                    continue;
                }
                for l in &page.internal_links {
                    let Ok(u) = Url::parse(l) else { continue };
                    if !same_site(u.host_str().unwrap_or(""), &host) {
                        continue;
                    }
                    if disallow.iter().any(|d| u.path().starts_with(d.as_str())) {
                        continue;
                    }
                    if sh.seen.insert(key(l)) {
                        sh.queue.push_back((l.clone(), depth + 1));
                    }
                }
                let line = format!("{} {} ({} ms)", if page.status == 0 { "ERR".to_string() } else { page.status.to_string() }, url, page.load_ms);
                sh.pages.push(page);
                let (done, queued) = (sh.pages.len(), sh.queue.len());
                drop(sh);
                let mut pr = progress.lock().unwrap();
                pr.done = done;
                pr.queued = queued;
                pr.log.push(line);
                if pr.log.len() > 300 {
                    pr.log.remove(0);
                }
                drop(pr);
                ctx.request_repaint();
            });
        }
    });

    let mut sh = shared.lock().unwrap();
    let stopped_early = cancel.load(Ordering::Relaxed) || !sh.queue.is_empty();
    let mut pages = std::mem::take(&mut sh.pages);
    pages.sort_by_key(|p| (p.depth, p.url.clone()));
    finish_issues(&mut pages);
    AuditReport {
        start_url: root.to_string(),
        date: crate::model::today(),
        health: health_score(&pages),
        pages,
        robots_txt,
        sitemap_xml,
        stopped_early,
    }
}

// ---------------------------------------------------------------------------------------------
// On-page checker

pub struct Check {
    pub ok: bool,
    pub weight: u32,
    pub title: String,
    pub detail: String,
}

pub struct OnPageResult {
    pub page: PageData,
    pub keyword: String,
    pub checks: Vec<Check>,
    pub score: u32,
    pub density: f32,
    pub occurrences: usize,
}

pub fn onpage(url: &str, keyword: &str, ua: &str) -> Result<OnPageResult, String> {
    let u = normalize_start(url).ok_or("Please enter a page address")?;
    let agent = agent(ua);
    let f = fetch(&agent, u.as_str());
    if let Some(e) = &f.error {
        return Err(format!("Could not load the page: {e}"));
    }
    let page = analyze(u.as_str(), &f, 0);
    let kw = keyword.trim().to_lowercase();
    let has = |s: &str| !kw.is_empty() && s.to_lowercase().contains(&kw);
    let text_l = page.text.to_lowercase();
    let occurrences = if kw.is_empty() { 0 } else { text_l.matches(&kw).count() };
    let kw_words = kw.split_whitespace().count().max(1);
    let density = if page.word_count == 0 { 0.0 } else { (occurrences * kw_words) as f32 / page.word_count as f32 * 100.0 };
    let first100: String = page.text.split_whitespace().take(100).collect::<Vec<_>>().join(" ");
    let url_slug = u.path().replace(['-', '_', '/'], " ");
    let tl = page.title.chars().count();
    let ml = page.meta_desc.chars().count();
    let mut checks = vec![
        Check { ok: page.status > 0 && page.status < 400, weight: 15, title: "Page loads".into(), detail: format!("Status {} in {} ms", page.status, page.load_ms) },
        Check { ok: has(&page.title), weight: 15, title: "Keyword in the title".into(), detail: if page.title.is_empty() { "No title found".into() } else { format!("\u{201c}{}\u{201d}", page.title) } },
        Check { ok: (30..=60).contains(&tl), weight: 5, title: "Title length 30–60 characters".into(), detail: format!("{tl} characters") },
        Check { ok: has(&page.meta_desc), weight: 8, title: "Keyword in the meta description".into(), detail: if page.meta_desc.is_empty() { "No meta description".into() } else { page.meta_desc.clone() } },
        Check { ok: (120..=160).contains(&ml), weight: 4, title: "Meta description 120–160 characters".into(), detail: format!("{ml} characters") },
        Check { ok: page.h1.iter().any(|h| has(h)), weight: 10, title: "Keyword in the H1 heading".into(), detail: if page.h1.is_empty() { "No H1 found".into() } else { page.h1.join(" | ") } },
        Check { ok: page.h1.len() == 1, weight: 4, title: "Exactly one H1".into(), detail: format!("{} found", page.h1.len()) },
        Check { ok: page.h2.iter().any(|h| has(h)), weight: 5, title: "Keyword in a subheading (H2)".into(), detail: format!("{} H2 headings", page.h2.len()) },
        Check { ok: has(&first100), weight: 7, title: "Keyword in the first 100 words".into(), detail: String::new() },
        Check { ok: kw.split_whitespace().all(|w| url_slug.to_lowercase().contains(w)), weight: 5, title: "Keyword in the address".into(), detail: u.path().to_string() },
        Check { ok: page.word_count >= 600, weight: 8, title: "Enough content (600+ words)".into(), detail: format!("{} words", page.word_count) },
        Check { ok: (0.5..=3.0).contains(&density), weight: 5, title: "Keyword density 0.5–3%".into(), detail: format!("{density:.2}% ({occurrences} uses)") },
        Check { ok: page.images_no_alt == 0, weight: 3, title: "All images have alt text".into(), detail: format!("{} of {} missing", page.images_no_alt, page.images) },
        Check { ok: page.internal_link_count >= 3, weight: 3, title: "Links to other pages on the site".into(), detail: format!("{} internal, {} external", page.internal_link_count, page.external_link_count) },
        Check { ok: page.viewport, weight: 3, title: "Mobile viewport tag".into(), detail: String::new() },
        Check { ok: !page.noindex, weight: 5, title: "Page can be indexed".into(), detail: if page.noindex { "noindex found".into() } else { String::new() } },
        Check { ok: page.load_ms <= 1500, weight: 3, title: "Loads in under 1.5 seconds".into(), detail: format!("{} ms", page.load_ms) },
        Check { ok: page.structured_data, weight: 2, title: "Structured data present".into(), detail: String::new() },
    ];
    if kw.is_empty() {
        checks.retain(|c| !c.title.contains("Keyword"));
    }
    let total: u32 = checks.iter().map(|c| c.weight).sum();
    let got: u32 = checks.iter().filter(|c| c.ok).map(|c| c.weight).sum();
    Ok(OnPageResult { page, keyword: keyword.trim().to_string(), checks, score: got * 100 / total.max(1), density, occurrences })
}

// ---------------------------------------------------------------------------------------------
// Backlink check

pub fn check_backlink(agent: &Agent, source: &str, domain: &str) -> (crate::model::LinkStatus, String) {
    use crate::model::LinkStatus;
    let Some(u) = normalize_start(source) else { return (LinkStatus::PageError, String::new()) };
    let f = fetch(agent, u.as_str());
    if f.status == 0 || f.status >= 400 {
        return (LinkStatus::PageError, String::new());
    }
    let base = Url::parse(&f.final_url).unwrap_or(u);
    let doc = Html::parse_document(&f.body);
    let target = bare_host(domain.trim().trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or(""));
    let mut found: Option<(bool, String)> = None;
    for a in doc.select(&sel("a[href]")) {
        let Some(l) = resolve(&base, a.value().attr("href").unwrap_or("")) else { continue };
        let h = bare_host(l.host_str().unwrap_or(""));
        if h == target || h.ends_with(&format!(".{target}")) {
            let nofollow = a.value().attr("rel").unwrap_or("").to_ascii_lowercase().contains("nofollow")
                || a.value().attr("rel").unwrap_or("").to_ascii_lowercase().contains("sponsored")
                || a.value().attr("rel").unwrap_or("").to_ascii_lowercase().contains("ugc");
            let anchor = clean(&a.text().collect::<String>());
            let anchor = if anchor.is_empty() { a.select(&sel("img")).next().and_then(|i| i.value().attr("alt")).unwrap_or("[image]").to_string() } else { anchor };
            if found.as_ref().map(|f| f.0).unwrap_or(true) {
                found = Some((nofollow, anchor));
            }
            if !nofollow {
                break;
            }
        }
    }
    match found {
        Some((true, a)) => (LinkStatus::NoFollow, a),
        Some((false, a)) => (LinkStatus::Live, a),
        None => (LinkStatus::Lost, String::new()),
    }
}

// ---------------------------------------------------------------------------------------------
// Topics (for competitor gap)

pub const STOPWORDS: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "of", "to", "in", "on", "for", "with", "at", "by", "from",
    "is", "are", "was", "be", "it", "its", "this", "that", "your", "you", "our", "we", "us", "my",
    "as", "how", "what", "why", "when", "who", "which", "can", "do", "does", "will", "all", "more",
    "new", "best", "about", "into", "up", "out", "no", "not", "get", "here", "home", "page", "|",
    "-", "–", "—", "&", "vs", "i", "if", "so", "than", "then", "there", "their", "they", "these",
    "those", "has", "have", "had", "were", "been", "also", "just", "over", "under", "per",
];

pub fn topic_terms(pages: &[PageData]) -> HashMap<String, usize> {
    let mut out: HashMap<String, usize> = HashMap::new();
    for p in pages {
        let mut local = HashSet::new();
        let sources = std::iter::once(&p.title).chain(p.h1.iter()).chain(p.h2.iter());
        for s in sources {
            let words: Vec<String> = s
                .to_lowercase()
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .filter(|w| w.len() > 2 && !STOPWORDS.contains(w) && !w.chars().all(|c| c.is_ascii_digit()))
                .map(|w| w.to_string())
                .collect();
            for w in &words {
                local.insert(w.clone());
            }
            for pair in words.windows(2) {
                local.insert(format!("{} {}", pair[0], pair[1]));
            }
        }
        for t in local {
            *out.entry(t).or_default() += 1;
        }
    }
    out
}

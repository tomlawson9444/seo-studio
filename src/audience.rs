//! Audience Analysis: demographics, devices, locations, interests, buying intent,
//! editable buyer personas and competitor topic-audience overlap — combining real
//! Google Analytics, Search Console, Keyword Strategy and Competitor Comparison data.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::dataforseo::{self, DfsAudienceReport};
use crate::keywords::{self, Intent};
use crate::model::Project;
use crate::sources::GaRow;

/// Audience signals extracted directly from scraping a website's pages.
#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct ScrapedAudience {
    pub domain: String,
    pub scraped_at: String,
    pub pages_read: usize,
    /// e.g. "Local consumers & online shoppers", "B2B & business buyers"
    pub audience_type: String,
    /// Plain-English reading level & writing tone.
    pub tone_level: String,
    pub language: String,
    pub currencies: Vec<String>,
    pub places: Vec<String>,
    /// (Platform name, URL) found linked on the site.
    pub social_channels: Vec<(String, String)>,
    pub calls_to_action: Vec<String>,
    pub topics: Vec<String>,
    pub suggested_interests: Vec<String>,
    /// Observed evidence from the crawled pages.
    pub clues: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Persona {
    pub name: String,
    pub age_range: String,
    pub location: String,
    pub devices: String,
    /// What this group is trying to achieve.
    pub goals: String,
    /// What slows them down or puts them off.
    pub pain_points: String,
    /// Typical Google searches (one per line).
    pub searches: String,
    /// Best channels to reach them (e.g. Organic Search, Instagram, Google Business).
    pub channels: String,
    /// Affinity interests (comma-separated).
    pub interests: String,
    /// The angle or offer that wins them over.
    pub message: String,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct AudienceProfile {
    /// Website domain being analysed (empty = current project's domain).
    pub target_domain: String,
    pub personas: Vec<Persona>,
    pub notes: String,
    /// Signals scraped straight from the website's own pages.
    pub scraped: Option<ScrapedAudience>,
    /// Live market, keyword & audience overlap from DataForSEO.
    pub dataforseo: Option<DfsAudienceReport>,
}

/// Share of a breakdown row (e.g. an age bracket, device, country, or interest).
#[derive(Clone, Debug)]
pub struct Slice {
    pub label: String,
    pub value: u64,
    pub share: f32,
    pub engagement: f32,
    pub conversions: f64,
}

/// Share of audience keywords/queries at each stage of the buying journey.
#[derive(Clone, Debug)]
pub struct IntentSlice {
    pub intent: Intent,
    pub count: usize,
    pub share: f32,
    pub examples: Vec<String>,
}

/// Topic/search-audience overlap between your site and one crawled competitor.
#[derive(Clone, Debug)]
pub struct RivalOverlap {
    pub domain: String,
    pub overlap_pct: f32,
    pub shared: Vec<String>,
    pub rival_only: Vec<String>,
    pub yours_only: Vec<String>,
}

/// Cross-source audience snapshot computed from the project's live/imported data.
#[derive(Clone, Debug, Default)]
pub struct AudienceSummary {
    pub has_ga: bool,
    pub has_demographics: bool,
    pub has_search: bool,
    pub has_scraped: bool,
    pub has_dataforseo: bool,
    pub total_sessions: u64,
    pub returning_share: Option<f32>,
    pub mobile_share: Option<f32>,
    pub top_location: Option<String>,
    pub top_age: Option<String>,
    pub top_channel: Option<String>,
    pub ages: Vec<Slice>,
    pub genders: Vec<Slice>,
    pub devices: Vec<Slice>,
    pub countries: Vec<Slice>,
    pub cities: Vec<Slice>,
    pub new_vs_returning: Vec<Slice>,
    pub interests: Vec<Slice>,
    pub channels: Vec<Slice>,
    pub intents: Vec<IntentSlice>,
    pub overlaps: Vec<RivalOverlap>,
}

fn clean_label(s: &str) -> String {
    let t = s.trim();
    if t.eq_ignore_ascii_case("mobile") {
        "Mobile".into()
    } else if t.eq_ignore_ascii_case("desktop") {
        "Desktop".into()
    } else if t.eq_ignore_ascii_case("tablet") {
        "Tablet".into()
    } else if t.eq_ignore_ascii_case("female") {
        "Female".into()
    } else if t.eq_ignore_ascii_case("male") {
        "Male".into()
    } else if t.eq_ignore_ascii_case("new") {
        "New".into()
    } else if t.eq_ignore_ascii_case("returning") {
        "Returning".into()
    } else {
        t.to_string()
    }
}

fn slices_from_ga(rows: &[GaRow], keep_order: bool) -> Vec<Slice> {
    let filtered: Vec<&GaRow> = rows
        .iter()
        .filter(|r| {
            let k = r.key.trim().to_lowercase();
            !k.is_empty() && k != "(not set)" && k != "unknown" && k != "(other)" && r.sessions > 0
        })
        .collect();
    let total: u64 = filtered.iter().map(|r| r.sessions).sum();
    if total == 0 {
        return Vec::new();
    }
    let mut out: Vec<Slice> = filtered
        .into_iter()
        .map(|r| Slice {
            label: clean_label(&r.key),
            value: r.sessions,
            share: r.sessions as f32 / total as f32,
            engagement: r.engagement,
            conversions: r.conversions,
        })
        .collect();
    if !keep_order {
        out.sort_by(|a, b| b.value.cmp(&a.value));
    }
    out
}

/// Computes the full audience picture from Scraped Site, DataForSEO, Analytics, Search Console, Keywords and Competitors.
pub fn analyze(p: &Project) -> AudienceSummary {
    let mut s = AudienceSummary::default();
    s.has_scraped = p.audience.scraped.is_some();
    s.has_dataforseo = p.audience.dataforseo.is_some();
    if let Some(a) = &p.analytics {
        s.has_ga = !a.is_empty();
        s.total_sessions = a.totals().sessions;
        s.ages = slices_from_ga(&a.ages, true);
        s.genders = slices_from_ga(&a.genders, false);
        s.devices = slices_from_ga(&a.devices, false);
        s.countries = slices_from_ga(&a.countries, false);
        s.cities = slices_from_ga(&a.cities, false);
        s.new_vs_returning = slices_from_ga(&a.new_vs_returning, false);
        s.interests = slices_from_ga(&a.interests, false);
        s.channels = slices_from_ga(&a.channels, false);
        s.has_demographics = !s.ages.is_empty() || !s.genders.is_empty();
    }
    // Fall back to Search Console devices & countries if Analytics doesn't have them.
    if let Some(sc) = &p.search {
        s.has_search = !sc.queries.is_empty() || !sc.devices.is_empty() || !sc.countries.is_empty();
        if s.devices.is_empty() && !sc.devices.is_empty() {
            let total: u64 = sc.devices.iter().map(|r| (r.clicks as u64).max(1)).sum();
            if total > 0 {
                s.devices = sc
                    .devices
                    .iter()
                    .map(|r| Slice {
                        label: clean_label(&r.key),
                        value: r.clicks as u64,
                        share: r.clicks as f32 / total as f32,
                        engagement: r.ctr,
                        conversions: 0.0,
                    })
                    .collect();
                s.devices.sort_by(|a, b| b.value.cmp(&a.value));
            }
        }
        if s.countries.is_empty() && !sc.countries.is_empty() {
            let total: u64 = sc.countries.iter().map(|r| (r.clicks as u64).max(1)).sum();
            if total > 0 {
                s.countries = sc
                    .countries
                    .iter()
                    .take(10)
                    .map(|r| Slice {
                        label: r.key.clone(),
                        value: r.clicks as u64,
                        share: r.clicks as f32 / total as f32,
                        engagement: r.ctr,
                        conversions: 0.0,
                    })
                    .collect();
                s.countries.sort_by(|a, b| b.value.cmp(&a.value));
            }
        }
    }

    s.returning_share = s.new_vs_returning.iter().find(|r| r.label.eq_ignore_ascii_case("Returning")).map(|r| r.share);
    s.mobile_share = s.devices.iter().find(|r| r.label.eq_ignore_ascii_case("Mobile")).map(|r| r.share);
    s.top_location = s
        .cities
        .first()
        .or_else(|| s.countries.first())
        .map(|r| r.label.clone())
        .or_else(|| p.audience.scraped.as_ref().and_then(|sc| sc.places.first().cloned()))
        .or_else(|| p.audience.dataforseo.as_ref().map(|d| d.location.clone()));
    s.top_age = s.ages.iter().max_by_key(|r| r.value).map(|r| r.label.clone());
    s.top_channel = s.channels.first().map(|r| r.label.clone());

    // Buying journey / Search Intent breakdown: include DataForSEO ranked keywords, Search Console, and Keyword Strategy.
    let mut all_kws: Vec<(String, Intent)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push_kw = |k: &str, explicit: Option<Intent>| {
        let low = k.trim().to_lowercase();
        if !low.is_empty() && seen.insert(low.clone()) {
            let intent = explicit.unwrap_or_else(|| keywords::intent_of(&low));
            all_kws.push((low, intent));
        }
    };
    if let Some(dfs) = &p.audience.dataforseo {
        for kw in &dfs.top_keywords {
            let ex = match kw.intent.to_lowercase().as_str() {
                "transactional" => Some(Intent::Transactional),
                "commercial" => Some(Intent::Commercial),
                "informational" => Some(Intent::Informational),
                "navigational" => Some(Intent::Navigational),
                _ => None,
            };
            push_kw(&kw.keyword, ex);
        }
    }
    if let Some(sc) = &p.search {
        for q in sc.queries.iter().take(200) {
            push_kw(&q.key, None);
        }
    }
    for k in &p.keyword_list {
        push_kw(&k.keyword, None);
    }
    for k in &p.keywords {
        push_kw(&k.keyword, None);
    }
    if !all_kws.is_empty() {
        let mut by_intent: HashMap<Intent, Vec<String>> = HashMap::new();
        for (k, intent) in &all_kws {
            by_intent.entry(*intent).or_default().push(k.clone());
        }
        let total = all_kws.len() as f32;
        for intent in [Intent::Transactional, Intent::Commercial, Intent::Informational, Intent::Navigational] {
            let list = by_intent.remove(&intent).unwrap_or_default();
            if !list.is_empty() {
                s.intents.push(IntentSlice {
                    intent,
                    count: list.len(),
                    share: list.len() as f32 / total,
                    examples: list.into_iter().take(4).collect(),
                });
            }
        }
    }

    // Competitor topic-audience overlap from crawled sites (or keywords vs competitor domains).
    s.overlaps = compute_overlap(p);
    s
}

fn topic_words(report: &crate::audit::AuditReport) -> HashSet<String> {
    const STOP: [&str; 28] = [
        "the", "and", "for", "with", "from", "that", "this", "your", "our", "you", "are", "how",
        "what", "best", "home", "page", "about", "contact", "more", "all", "new", "near", "online",
        "shop", "store", "site", "test", "example",
    ];
    let mut out = HashSet::new();
    for page in &report.pages {
        let text = format!("{} {}", page.title, page.h1.join(" ")).to_lowercase();
        for w in text.split(|c: char| !c.is_alphanumeric()) {
            if w.len() >= 4 && !STOP.contains(&w) && !w.chars().all(|c| c.is_ascii_digit()) {
                out.insert(w.to_string());
            }
        }
    }
    out
}

fn compute_overlap(p: &Project) -> Vec<RivalOverlap> {
    if p.comparison.len() < 2 {
        return Vec::new();
    }
    let my_words = topic_words(&p.comparison[0].1);
    let mut out = Vec::new();
    for (domain, report) in p.comparison.iter().skip(1) {
        let their_words = topic_words(report);
        let mut shared: Vec<String> = my_words.intersection(&their_words).cloned().collect();
        let mut rival_only: Vec<String> = their_words.difference(&my_words).cloned().collect();
        let mut yours_only: Vec<String> = my_words.difference(&their_words).cloned().collect();
        shared.sort();
        rival_only.sort();
        yours_only.sort();
        let union = my_words.union(&their_words).count().max(1) as f32;
        out.push(RivalOverlap {
            domain: domain.clone(),
            overlap_pct: shared.len() as f32 / union,
            shared: shared.into_iter().take(12).collect(),
            rival_only: rival_only.into_iter().take(12).collect(),
            yours_only: yours_only.into_iter().take(12).collect(),
        });
    }
    out.sort_by(|a, b| b.overlap_pct.total_cmp(&a.overlap_pct));
    out
}

/// Scrapes up to 10 key pages of any website to infer its real audience profile,
/// tone, locations, active social channels, calls to action and topics (no GA4 needed).
pub fn scrape_website(raw_domain: &str, ua: &str) -> Result<ScrapedAudience, String> {
    let domain = dataforseo::normalize_domain(raw_domain);
    if domain.is_empty() || !domain.contains('.') {
        return Err("Enter a website address like example.com first.".into());
    }
    let home_url = format!("https://{domain}/");
    let agent = crate::audit::agent(ua);
    let home = crate::audit::fetch(&agent, &home_url);
    if home.status == 0 || home.status >= 400 || home.body.trim().is_empty() {
        return Err(format!("Couldn't open {home_url} (code {}). Check the address and try again.", home.status));
    }
    let base = url::Url::parse(&home.final_url).ok();
    let mut pages: Vec<(String, String)> = vec![(home.final_url.clone(), home.body.clone())];

    // Pick up to 9 high-signal internal pages (about, products, services, pricing, blog, contact).
    let mut candidates: Vec<(i32, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::from([home.final_url.trim_end_matches('/').to_lowercase()]);
    let doc = scraper::Html::parse_document(&home.body);
    if let Ok(sel) = scraper::Selector::parse("a[href]") {
        for a in doc.select(&sel) {
            let href = a.value().attr("href").unwrap_or("").trim();
            if href.is_empty() || href.starts_with('#') || href.starts_with("mailto:") || href.starts_with("tel:") || href.starts_with("javascript:") {
                continue;
            }
            let Some(u) = base.as_ref().and_then(|b| b.join(href).ok()) else { continue };
            if !matches!(u.scheme(), "http" | "https") {
                continue;
            }
            let host = u.host_str().unwrap_or("").trim_start_matches("www.").to_lowercase();
            if host != domain {
                continue;
            }
            let clean = format!("{}://{}{}", u.scheme(), u.host_str().unwrap_or(&domain), u.path());
            let low = clean.trim_end_matches('/').to_lowercase();
            if low.ends_with(".pdf") || low.ends_with(".jpg") || low.ends_with(".png") || low.ends_with(".zip") || !seen.insert(low.clone()) {
                continue;
            }
            let path = u.path().to_lowercase();
            let priority = if ["about", "who-we-are", "story"].iter().any(|w| path.contains(w)) {
                10
            } else if ["pricing", "prices", "plans", "order", "shop", "store", "products", "services", "menu"].iter().any(|w| path.contains(w)) {
                9
            } else if ["business", "enterprise", "wholesale", "trade", "b2b", "clients", "case-stud"].iter().any(|w| path.contains(w)) {
                8
            } else if ["blog", "guide", "recipe", "resources", "faq", "contact", "locations"].iter().any(|w| path.contains(w)) {
                7
            } else {
                3
            };
            candidates.push((priority, clean));
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.len().cmp(&b.1.len())));
    for (_, u) in candidates.into_iter().take(9) {
        let f = crate::audit::fetch(&agent, &u);
        if f.status >= 200 && f.status < 400 && !f.body.is_empty() {
            pages.push((f.final_url, f.body));
        }
    }
    Ok(analyze_html_pages(&domain, &pages))
}

/// Pure HTML analyser that turns scraped pages into a `ScrapedAudience` profile.
pub fn analyze_html_pages(domain: &str, pages: &[(String, String)]) -> ScrapedAudience {
    let mut lang = String::new();
    let mut currencies: Vec<String> = Vec::new();
    let mut places: Vec<String> = Vec::new();
    let mut socials: Vec<(String, String)> = Vec::new();
    let mut ctas: Vec<String> = Vec::new();
    let mut heading_words: HashMap<String, usize> = HashMap::new();
    let mut schema_types: Vec<String> = Vec::new();
    let mut total_words = 0usize;
    let mut total_sentences = 0usize;

    let mut b2b_hits = 0usize;
    let mut ecom_hits = 0usize;
    let mut local_hits = 0usize;
    let mut content_hits = 0usize;

    let push_uniq = |v: &mut Vec<String>, item: &str| {
        let item = item.trim();
        if !item.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(item)) {
            v.push(item.to_string());
        }
    };

    const STOP: [&str; 42] = [
        "the", "and", "for", "with", "from", "that", "this", "your", "our", "you", "are", "how",
        "what", "best", "home", "page", "about", "contact", "more", "all", "new", "near", "online",
        "shop", "store", "site", "test", "example", "welcome", "read", "view", "click", "here",
        "menu", "order", "today", "every", "into", "their", "have", "will", "make",
    ];

    for (_url, html) in pages {
        let doc = scraper::Html::parse_document(html);
        if lang.is_empty() {
            if let Ok(sel) = scraper::Selector::parse("html[lang]") {
                if let Some(el) = doc.select(&sel).next() {
                    if let Some(l) = el.value().attr("lang") {
                        lang = l.trim().to_string();
                    }
                }
            }
            if lang.is_empty() {
                if let Ok(sel) = scraper::Selector::parse("meta[property='og:locale']") {
                    if let Some(el) = doc.select(&sel).next() {
                        if let Some(l) = el.value().attr("content") {
                            lang = l.trim().to_string();
                        }
                    }
                }
            }
        }
        // JSON-LD schema signals (location, business type, sameAs social links).
        if let Ok(sel) = scraper::Selector::parse("script[type='application/ld+json']") {
            for sc in doc.select(&sel) {
                let raw: String = sc.text().collect();
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    collect_jsonld(&val, &mut schema_types, &mut places, &mut socials);
                }
            }
        }
        // Headings & titles for audience topics.
        if let Ok(sel) = scraper::Selector::parse("title, h1, h2") {
            for el in doc.select(&sel) {
                let txt: String = el.text().collect::<Vec<_>>().join(" ");
                for w in txt.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
                    if w.len() >= 4 && !STOP.contains(&w) && !w.chars().all(|c| c.is_ascii_digit()) {
                        *heading_words.entry(w.to_string()).or_insert(0) += 1;
                    }
                }
            }
        }
        // Outbound social links & CTAs.
        if let Ok(sel) = scraper::Selector::parse("a[href], button") {
            for el in doc.select(&sel) {
                if let Some(href) = el.value().attr("href") {
                    detect_social(href, &mut socials);
                }
                let label = el.text().collect::<Vec<_>>().join(" ").to_lowercase();
                if label.contains("add to cart") || label.contains("add to basket") || label.contains("checkout") || label.contains("shop now") {
                    push_uniq(&mut ctas, "Online checkout / shop");
                    ecom_hits += 2;
                }
                if label.contains("order online") || label.contains("order now") || label.contains("delivery") {
                    push_uniq(&mut ctas, "Order online / delivery");
                    ecom_hits += 1;
                }
                if label.contains("book now") || label.contains("book a") || label.contains("reserve") || label.contains("appointment") {
                    push_uniq(&mut ctas, "Booking / appointments");
                    local_hits += 2;
                }
                if label.contains("free trial") || label.contains("book a demo") || label.contains("request a quote") || label.contains("get a quote") {
                    push_uniq(&mut ctas, "Demo / quote request");
                    b2b_hits += 2;
                }
                if label.contains("wholesale") || label.contains("trade") || label.contains("enterprise") || label.contains("for teams") || label.contains("case studies") {
                    push_uniq(&mut ctas, "B2B / wholesale / trade");
                    b2b_hits += 2;
                }
                if label.contains("subscribe") || label.contains("newsletter") {
                    push_uniq(&mut ctas, "Email newsletter");
                    content_hits += 1;
                }
                if label.contains("directions") || label.contains("visit us") || label.contains("find us") || label.contains("opening hours") {
                    push_uniq(&mut ctas, "In-person visits / directions");
                    local_hits += 2;
                }
            }
        }
        // Body copy signals (currency, tone, B2B/B2C/local/content hints).
        let body_text: String = if let Ok(sel) = scraper::Selector::parse("p, li") {
            doc.select(&sel).map(|e| e.text().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" ")
        } else {
            String::new()
        };
        if body_text.contains('£') || html.contains("GBP") {
            push_uniq(&mut currencies, "GBP (£)");
        }
        if body_text.contains('$') || html.contains("USD") {
            push_uniq(&mut currencies, "USD ($)");
        }
        if body_text.contains('€') || html.contains("EUR") {
            push_uniq(&mut currencies, "EUR (€)");
        }
        let low_body = body_text.to_lowercase();
        for kw in ["enterprise", "saas", "workflow", "roi", "b2b", "wholesale", "compliance", "teams", "api", "clients"] {
            if low_body.contains(kw) {
                b2b_hits += 1;
            }
        }
        for kw in ["opening hours", "pop in", "collection", "local delivery", "high street", "postcode", "near you", "walk-in"] {
            if low_body.contains(kw) {
                local_hits += 1;
            }
        }
        for kw in ["free shipping", "checkout", "basket", "cart", "in stock", "returns"] {
            if low_body.contains(kw) {
                ecom_hits += 1;
            }
        }
        for kw in ["recipe", "how to", "step-by-step", "tutorial", "guide", "podcast", "article"] {
            if low_body.contains(kw) {
                content_hits += 1;
            }
        }
        total_words += body_text.split_whitespace().count();
        total_sentences += body_text.matches(['.', '!', '?']).count();
    }

    // Also add local hint if Schema.org has LocalBusiness / Restaurant / Bakery / Store.
    if schema_types.iter().any(|t| {
        let l = t.to_lowercase();
        l.contains("localbusiness") || l.contains("bakery") || l.contains("restaurant") || l.contains("store") || l.contains("cafe")
    }) {
        local_hits += 3;
    }

    let audience_type = if b2b_hits >= local_hits + 2 && b2b_hits >= ecom_hits + 2 {
        "B2B & business decision-makers".into()
    } else if local_hits >= 2 && ecom_hits >= 2 {
        "Local consumers & online shoppers".into()
    } else if local_hits >= 2 {
        "Local customers & nearby visitors".into()
    } else if ecom_hits >= 2 {
        "Online shoppers (E-commerce)".into()
    } else if content_hits >= 2 {
        "Readers, learners & enthusiasts".into()
    } else {
        "General web visitors".into()
    };

    let avg_sent = if total_sentences > 0 { total_words as f32 / total_sentences as f32 } else { 14.0 };
    let tone_level = if avg_sent <= 13.0 {
        format!("Punchy & approachable (~{:.0} words/sentence)", avg_sent.max(5.0))
    } else if avg_sent <= 19.0 {
        format!("Clear everyday reading (~{:.0} words/sentence)", avg_sent)
    } else {
        format!("Detailed & formal (~{:.0} words/sentence)", avg_sent)
    };

    let mut topic_list: Vec<(String, usize)> = heading_words.into_iter().collect();
    topic_list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let topics: Vec<String> = topic_list.into_iter().take(12).map(|(w, _)| w).collect();
    let suggested_interests: Vec<String> = crate::display::interest_ideas(&schema_types.join(" "), &topics)
        .into_iter()
        .map(String::from)
        .collect();

    let mut clues: Vec<String> = Vec::new();
    clues.push(format!("Read {} page{} on {domain}.", pages.len(), if pages.len() == 1 { "" } else { "s" }));
    if !schema_types.is_empty() {
        clues.push(format!("Site schema describes itself as: {}.", schema_types.join(", ")));
    }
    if !places.is_empty() {
        clues.push(format!("Locations mentioned on the site: {}.", places.join(", ")));
    }
    if !currencies.is_empty() {
        clues.push(format!("Currencies shown: {}.", currencies.join(", ")));
    }
    if !ctas.is_empty() {
        clues.push(format!("Main actions asked of visitors: {}.", ctas.join(", ")));
    }
    if !socials.is_empty() {
        let names: Vec<&str> = socials.iter().map(|(n, _)| n.as_str()).collect();
        clues.push(format!("Active social profiles linked from the site: {}.", names.join(", ")));
    }

    ScrapedAudience {
        domain: domain.to_string(),
        scraped_at: crate::model::today(),
        pages_read: pages.len(),
        audience_type,
        tone_level,
        language: if lang.is_empty() { "Not declared".into() } else { lang },
        currencies,
        places,
        social_channels: socials,
        calls_to_action: ctas,
        topics,
        suggested_interests,
        clues,
    }
}

fn detect_social(href: &str, out: &mut Vec<(String, String)>) {
    let low = href.trim().to_lowercase();
    if !low.starts_with("http") {
        return;
    }
    let plat = if low.contains("instagram.com/") {
        Some("Instagram")
    } else if low.contains("facebook.com/") {
        Some("Facebook")
    } else if low.contains("linkedin.com/") {
        Some("LinkedIn")
    } else if low.contains("tiktok.com/") {
        Some("TikTok")
    } else if low.contains("youtube.com/") || low.contains("youtu.be/") {
        Some("YouTube")
    } else if low.contains("twitter.com/") || low.contains("x.com/") {
        Some("X")
    } else if low.contains("pinterest.") {
        Some("Pinterest")
    } else {
        None
    };
    if let Some(name) = plat {
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.into(), href.trim().to_string()));
        }
    }
}

fn collect_jsonld(val: &serde_json::Value, types: &mut Vec<String>, places: &mut Vec<String>, socials: &mut Vec<(String, String)>) {
    match val {
        serde_json::Value::Array(arr) => {
            for item in arr {
                collect_jsonld(item, types, places, socials);
            }
        }
        serde_json::Value::Object(map) => {
            if let Some(t) = map.get("@type").and_then(|v| v.as_str()) {
                if !types.iter().any(|x| x.eq_ignore_ascii_case(t)) && types.len() < 6 {
                    types.push(t.to_string());
                }
            }
            for key in ["addressLocality", "addressRegion", "addressCountry"] {
                if let Some(s) = map.get(key).and_then(|v| v.as_str()) {
                    let s = s.trim();
                    if !s.is_empty() && !places.iter().any(|x| x.eq_ignore_ascii_case(s)) && places.len() < 6 {
                        places.push(s.to_string());
                    }
                }
            }
            if let Some(same) = map.get("sameAs") {
                match same {
                    serde_json::Value::String(u) => detect_social(u, socials),
                    serde_json::Value::Array(arr) => {
                        for u in arr.iter().filter_map(|v| v.as_str()) {
                            detect_social(u, socials);
                        }
                    }
                    _ => {}
                }
            }
            for v in map.values() {
                if v.is_object() || v.is_array() {
                    collect_jsonld(v, types, places, socials);
                }
            }
        }
        _ => {}
    }
}

/// Generates 2–3 starter buyer personas from Scraped Site, DataForSEO, Analytics and Keywords without needing an AI key.
pub fn build_personas(p: &Project, s: &AudienceSummary) -> Vec<Persona> {
    let business = if !p.business.name.trim().is_empty() { p.business.name.trim() } else { p.name.trim() };
    let scraped = p.audience.scraped.as_ref();
    let dfs = p.audience.dataforseo.as_ref();
    let city = if !p.business.city.trim().is_empty() {
        p.business.city.trim().to_string()
    } else {
        s.top_location
            .clone()
            .or_else(|| scraped.and_then(|sc| sc.places.first().cloned()))
            .unwrap_or_else(|| "Local area".into())
    };
    let top_age = s.top_age.clone().unwrap_or_else(|| "25-44".into());
    let dev_note = match s.mobile_share {
        Some(m) if m >= 0.55 => format!("Mostly mobile ({:.0}%)", m * 100.0),
        Some(m) => format!("Mix of desktop & mobile ({:.0}% mobile)", m * 100.0),
        None => "Mobile and desktop".into(),
    };
    let top_channels = if !s.channels.is_empty() {
        s.channels.iter().take(3).map(|c| c.label.clone()).collect::<Vec<_>>().join(", ")
    } else if let Some(sc) = scraped.filter(|sc| !sc.social_channels.is_empty()) {
        let mut ch = vec!["Organic Search".to_string()];
        ch.extend(sc.social_channels.iter().take(2).map(|(n, _)| n.clone()));
        ch.join(", ")
    } else {
        "Organic Search, Google Business, Social Media".into()
    };
    let top_interests = if !s.interests.is_empty() {
        s.interests
            .iter()
            .take(3)
            .map(|i| i.label.split('/').next_back().unwrap_or(&i.label).trim().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    } else if let Some(sc) = scraped.filter(|sc| !sc.suggested_interests.is_empty()) {
        sc.suggested_interests.iter().take(3).cloned().collect::<Vec<_>>().join(", ")
    } else {
        let kws: Vec<String> = p.keywords.iter().map(|k| k.keyword.clone()).collect();
        crate::display::interest_ideas(&p.business.category, &kws)
            .into_iter()
            .take(3)
            .collect::<Vec<_>>()
            .join(", ")
    };

    let mut buy_searches: Vec<String> = s
        .intents
        .iter()
        .filter(|i| matches!(i.intent, Intent::Transactional | Intent::Commercial))
        .flat_map(|i| i.examples.iter().cloned())
        .take(4)
        .collect();
    if buy_searches.is_empty() {
        if let Some(d) = dfs {
            buy_searches.extend(d.top_keywords.iter().take(4).map(|k| k.keyword.clone()));
        } else if let Some(sc) = scraped {
            buy_searches.extend(sc.topics.iter().take(4).cloned());
        }
    }
    let learn_searches: Vec<String> = s
        .intents
        .iter()
        .filter(|i| i.intent == Intent::Informational)
        .flat_map(|i| i.examples.iter().cloned())
        .take(4)
        .collect();

    let primary_name = scraped
        .map(|sc| format!("Core Buyer ({})", sc.audience_type))
        .unwrap_or_else(|| "Ready-to-Buy Customer".into());
    let mut out = vec![Persona {
        name: primary_name,
        age_range: top_age.clone(),
        location: city.clone(),
        devices: dev_note.clone(),
        goals: format!("Find a trusted option from {business} quickly and act with confidence."),
        pain_points: "Unclear prices, slow websites on mobile, or missing details before deciding.".into(),
        searches: if buy_searches.is_empty() {
            format!("{} near me", p.business.category.to_lowercase())
        } else {
            buy_searches.join("\n")
        },
        channels: top_channels,
        interests: top_interests.clone(),
        message: format!("Clear value, social proof, and a simple next step in {city}."),
    }];

    if !learn_searches.is_empty() {
        out.push(Persona {
            name: "Researcher & Enthusiast".into(),
            age_range: s.ages.get(1).map(|a| a.label.clone()).unwrap_or_else(|| "25-54".into()),
            location: s.countries.first().map(|c| c.label.clone()).unwrap_or_else(|| city.clone()),
            devices: dev_note,
            goals: "Learn tips, compare choices, and discover trustworthy guides before buying.".into(),
            pain_points: "Generic articles that skip practical detail or feel overly salesy.".into(),
            searches: learn_searches.join("\n"),
            channels: "Organic Search, Social Media, Email / Guides".into(),
            interests: top_interests,
            message: "Helpful step-by-step guides that naturally introduce your products and expertise.".into(),
        });
    }
    out
}

/// CSV export of audience demographics, intent and buyer personas.
pub fn csv_rows(p: &Project, s: &AudienceSummary) -> Vec<Vec<String>> {
    let mut rows = vec![vec!["Section".into(), "Item".into(), "Value".into(), "Share / Detail".into()]];
    for (section, list) in [
        ("Age", &s.ages),
        ("Gender", &s.genders),
        ("Device", &s.devices),
        ("City", &s.cities),
        ("Country", &s.countries),
        ("Interest", &s.interests),
        ("Channel", &s.channels),
    ] {
        for r in list.iter().take(10) {
            rows.push(vec![
                section.into(),
                r.label.clone(),
                r.value.to_string(),
                format!("{:.1}% · engagement {:.0}% · {:.0} key events", r.share * 100.0, r.engagement * 100.0, r.conversions),
            ]);
        }
    }
    for i in &s.intents {
        rows.push(vec![
            "Search intent".into(),
            i.intent.label().into(),
            i.count.to_string(),
            format!("{:.1}% · {}", i.share * 100.0, i.examples.join(", ")),
        ]);
    }
    for per in &p.audience.personas {
        rows.push(vec![
            "Buyer persona".into(),
            per.name.clone(),
            format!("{} · {}", per.age_range, per.location),
            format!("Goals: {} | Message: {}", per.goals, per.message),
        ]);
    }
    if let Some(sc) = &p.audience.scraped {
        rows.push(vec!["Scraped website".into(), sc.domain.clone(), sc.audience_type.clone(), format!("{} · {} pages", sc.tone_level, sc.pages_read)]);
        if !sc.topics.is_empty() {
            rows.push(vec!["Scraped website".into(), "Top topics".into(), sc.topics.join(", "), sc.clues.join(" | ")]);
        }
    }
    if let Some(dfs) = &p.audience.dataforseo {
        rows.push(vec![
            "DataForSEO".into(),
            dfs.target.clone(),
            format!("{:.0} est. organic visits/mo", dfs.organic_etv),
            format!("{} organic keywords ({} top 10) · {}", dfs.organic_keywords, dfs.top10_keywords, dfs.location),
        ]);
        for kw in dfs.top_keywords.iter().take(15) {
            rows.push(vec!["DataForSEO keyword".into(), kw.keyword.clone(), kw.volume.to_string(), format!("Pos {} · est. {:.0} visits · {}", kw.position, kw.etv, kw.intent)]);
        }
        for c in dfs.competitors.iter().take(10) {
            rows.push(vec!["DataForSEO overlap".into(), c.domain.clone(), format!("{} shared keywords", c.shared_keywords), format!("{:.0}% overlap · est. {:.0} visits/mo", c.overlap_pct * 100.0, c.etv)]);
        }
    }
    rows
}

pub fn sample_scraped() -> ScrapedAudience {
    ScrapedAudience {
        domain: "example-bakery.test".into(),
        scraped_at: crate::model::today(),
        pages_read: 9,
        audience_type: "Local consumers & online shoppers".into(),
        tone_level: "Clear everyday reading (~14 words/sentence)".into(),
        language: "en-GB".into(),
        currencies: vec!["GBP (£)".into()],
        places: vec!["Springfield".into(), "United Kingdom".into()],
        social_channels: vec![
            ("Instagram".into(), "https://instagram.com/examplebakery".into()),
            ("Facebook".into(), "https://facebook.com/examplebakery".into()),
        ],
        calls_to_action: vec!["Order online / delivery".into(), "In-person visits / directions".into()],
        topics: vec!["sourdough".into(), "cakes".into(), "croissants".into(), "bread".into(), "delivery".into(), "gluten".into(), "flour".into(), "starter".into()],
        suggested_interests: vec!["Foodies".into(), "Cooking enthusiasts".into(), "Coffee lovers".into(), "Local food & dining".into()],
        clues: vec![
            "Read 9 pages on example-bakery.test.".into(),
            "Site schema describes itself as: Bakery, LocalBusiness.".into(),
            "Locations mentioned on the site: Springfield, United Kingdom.".into(),
            "Currencies shown: GBP (£).".into(),
            "Main actions asked of visitors: Order online / delivery, In-person visits / directions.".into(),
            "Active social profiles linked from the site: Instagram, Facebook.".into(),
        ],
    }
}

/// Sample buyer personas, scraped signals and DataForSEO audience snapshot for the demo bakery project.
pub fn sample() -> AudienceProfile {
    AudienceProfile {
        target_domain: "example-bakery.test".into(),
        personas: vec![
            Persona {
                name: "Local Celebration Planner".into(),
                age_range: "35-44".into(),
                location: "Springfield & Shelbyville".into(),
                devices: "Mostly mobile (63%)".into(),
                goals: "Order a memorable birthday or family celebration cake with reliable local pickup or delivery.".into(),
                pain_points: "Worrying about dietary options (gluten-free), cut-off times, and whether the cake looks as good as the photos.".into(),
                searches: "birthday cake delivery\ngluten free cake\nbakery near me".into(),
                channels: "Organic Search, Google Business, Paid Search".into(),
                interests: "Food & Dining, Family-Focused, Local Value Shoppers".into(),
                message: "Made to order in Springfield with clear lead times, gluten-free choices, and real customer photos.".into(),
            },
            Persona {
                name: "Weekend Home Baker".into(),
                age_range: "25-34".into(),
                location: "United Kingdom".into(),
                devices: "Mix of mobile & desktop".into(),
                goals: "Learn real sourdough and croissant techniques, pick up specialist flour, and treat themselves to artisan loaves.".into(),
                pain_points: "Confusing baking guides and supermarket loaves that go stale in a day.".into(),
                searches: "sourdough bread recipe\nhow to make croissants\nwhat is a starter culture\nbest pastry flour".into(),
                channels: "Organic Search, Instagram, Facebook".into(),
                interests: "Cooking Enthusiasts, Coffee Shop Regulars, Home Entertaining".into(),
                message: "Honest 24-hour craft baking tips — plus fresh loaves every morning when you don't want to bake yourself.".into(),
            },
        ],
        notes: "Returning visitors convert at nearly 2× the rate of first-time visitors — worth reminding them with Display remarketing and weekly Instagram posts.".into(),
        scraped: Some(sample_scraped()),
        dataforseo: Some(dataforseo::sample()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Store;

    #[test]
    fn analyzes_sample_audience_and_exports_csv() {
        let store = Store::sample();
        let p = &store.projects[0];
        let s = analyze(p);
        assert!(s.has_ga && s.has_demographics && s.has_search);
        assert_eq!(s.top_age.as_deref(), Some("35-44"));
        assert_eq!(s.top_location.as_deref(), Some("Springfield"));
        assert!(s.mobile_share.unwrap() > 0.5);
        assert!(s.returning_share.unwrap() > 0.3);
        assert!(!s.intents.is_empty());
        let built = build_personas(p, &s);
        assert!(!built.is_empty());
        let rows = csv_rows(p, &s);
        assert!(rows.len() > 15);

        let html = r#"<html lang="en-GB"><head><title>Artisan Sourdough Bakery in Springfield</title>
            <script type="application/ld+json">{"@type":"Bakery","address":{"addressLocality":"Springfield"}}</script></head>
            <body><h1>Fresh Sourdough &amp; Celebration Cakes</h1>
            <p>Order online for local delivery across Springfield. Prices from £4.50. Pop in during opening hours.</p>
            <a href="https://instagram.com/testbakery">Instagram</a>
            <button>Order online</button></body></html>"#;
        let sc = analyze_html_pages("testbakery.test", &[("https://testbakery.test/".into(), html.into())]);
        assert_eq!(sc.language, "en-GB");
        assert!(sc.places.contains(&"Springfield".to_string()));
        assert!(sc.currencies.contains(&"GBP (£)".to_string()));
        assert!(sc.social_channels.iter().any(|(n, _)| n == "Instagram"));
        assert!(sc.audience_type.contains("Local"));
    }
}

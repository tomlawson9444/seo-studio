//! Display campaigns: a responsive display ad (pictures, logo, headlines, descriptions), checked
//! against Google's rules, cropped to the right shapes, with audience ideas, exported as a kit
//! to upload in Google Ads.

use image::{DynamicImage, GenericImageView, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const SHORT_MAX: usize = 30;
pub const LONG_MAX: usize = 90;
pub const DESC_MAX: usize = 90;
pub const NAME_MAX: usize = 25;
pub const HEADLINES: usize = 5;
pub const DESCRIPTIONS: usize = 5;
/// Google's upload limit per picture.
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;

/// The picture shapes a responsive display ad uses.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default, Hash)]
pub enum Shape {
    #[default]
    Landscape,
    Square,
    Logo,
    LogoWide,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Landscape, Shape::Square, Shape::Logo, Shape::LogoWide];
    pub fn label(self) -> &'static str {
        match self {
            Shape::Landscape => "Wide picture",
            Shape::Square => "Square picture",
            Shape::Logo => "Square logo",
            Shape::LogoWide => "Wide logo",
        }
    }
    /// Width ÷ height.
    pub fn ratio(self) -> f32 {
        match self {
            Shape::Landscape => 1.91,
            Shape::Square | Shape::Logo => 1.0,
            Shape::LogoWide => 4.0,
        }
    }
    pub fn min(self) -> (u32, u32) {
        match self {
            Shape::Landscape => (600, 314),
            Shape::Square => (300, 300),
            Shape::Logo => (128, 128),
            Shape::LogoWide => (512, 128),
        }
    }
    pub fn best(self) -> (u32, u32) {
        match self {
            Shape::Landscape => (1200, 628),
            Shape::Square => (1200, 1200),
            Shape::Logo => (1200, 1200),
            Shape::LogoWide => (1200, 300),
        }
    }
    pub fn file_stem(self) -> &'static str {
        match self {
            Shape::Landscape => "wide",
            Shape::Square => "square",
            Shape::Logo => "logo",
            Shape::LogoWide => "logo-wide",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Picture {
    /// A file on this computer, or `sample:<name>` for the demo's drawn pictures.
    pub path: String,
    /// Where it came from (a file name or a web address).
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    pub shape: Shape,
    /// Where to centre the crop, 0..1 across and down.
    pub focus: (f32, f32),
}

impl Picture {
    /// The part of the picture kept for `shape`, as fractions (x0, y0, x1, y1).
    pub fn crop(&self, shape: Shape) -> (f32, f32, f32, f32) {
        crop_box(self.width, self.height, shape.ratio(), self.focus)
    }
    /// Size after cropping to its shape.
    pub fn cropped_size(&self) -> (u32, u32) {
        let (x0, y0, x1, y1) = self.crop(self.shape);
        (((x1 - x0) * self.width as f32).round() as u32, ((y1 - y0) * self.height as f32).round() as u32)
    }
    /// Another picture shape this file is big enough to also be cropped into.
    pub fn also_fits(&self) -> Option<Shape> {
        let other = match self.shape {
            Shape::Landscape => Shape::Square,
            Shape::Square => Shape::Landscape,
            _ => return None,
        };
        let (x0, y0, x1, y1) = self.crop(other);
        let cw = ((x1 - x0) * self.width as f32).round() as u32;
        let ch = ((y1 - y0) * self.height as f32).round() as u32;
        let (mw, mh) = other.min();
        (cw >= mw && ch >= mh).then_some(other)
    }

    /// Problems with this picture for its shape: (blocks the ad, text).
    pub fn problems(&self) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        let (w, h) = self.cropped_size();
        let (mw, mh) = self.shape.min();
        if w < mw || h < mh {
            out.push((true, format!("Too small: {w}×{h} after cropping, Google needs at least {mw}×{mh}.")));
        } else {
            let enough = match self.shape {
                Shape::Logo => 256,
                Shape::LogoWide => 512,
                _ => self.shape.best().0 / 2,
            };
            if w < enough {
                out.push((false, format!("Small ({w}×{h}); it may look blurry on big screens.")));
            }
        }
        let have = self.width as f32 / self.height.max(1) as f32;
        let cut = 1.0 - (have.min(self.shape.ratio()) / have.max(self.shape.ratio()));
        if cut > 0.35 {
            out.push((false, format!("Cropping cuts away {:.0}% of it; check the important part is still in.", cut * 100.0)));
        }
        out
    }
}

/// The box of a `w`×`h` picture with `ratio`, centred on `focus` as far as it can be.
pub fn crop_box(w: u32, h: u32, ratio: f32, focus: (f32, f32)) -> (f32, f32, f32, f32) {
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    // Close enough (like 1200×628 for 1.91:1): keep it all.
    if ((w / h) - ratio).abs() / ratio < 0.01 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let (cw, ch) = if w / h > ratio { (h * ratio, h) } else { (w, w / ratio) };
    let fx = (focus.0 * w - cw / 2.0).clamp(0.0, w - cw);
    let fy = (focus.1 * h - ch / 2.0).clamp(0.0, h - ch);
    (fx / w, fy / h, (fx + cw) / w, (fy + ch) / h)
}

/// The shape a picture fits best (pictures with "logo" in the name count as logos).
pub fn best_shape(w: u32, h: u32, name: &str) -> Shape {
    let r = w as f32 / h.max(1) as f32;
    let logo = name.to_lowercase().contains("logo");
    match (logo, r) {
        (true, r) if r > 2.5 => Shape::LogoWide,
        (true, _) => Shape::Logo,
        (false, r) if r > 1.4 => Shape::Landscape,
        _ => Shape::Square,
    }
}

pub const CALLS: [&str; 10] = ["Automated", "Shop now", "Order now", "Book now", "Learn more", "Contact us", "Get quote", "Sign up", "Visit site", "Apply now"];

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Audience {
    /// Things the people you want have searched for on Google (a custom segment).
    pub searches: String,
    /// Websites like the ones your customers visit (often competitors).
    pub sites: String,
    /// Interest groups picked from the ideas.
    pub interests: Vec<String>,
    /// Websites to show the ads on (leave empty to let Google choose).
    pub placements: String,
    /// Websites and apps never to show on.
    pub exclude: String,
    pub locations: String,
    /// Most times one person sees the ads per day (0 = Google decides).
    pub per_day: u32,
}

impl Default for Audience {
    fn default() -> Self {
        Audience { searches: String::new(), sites: String::new(), interests: Vec::new(), placements: String::new(), exclude: String::new(), locations: String::new(), per_day: 3 }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct DisplayPlan {
    pub campaign: String,
    pub final_url: String,
    pub daily_budget: String,
    pub business_name: String,
    pub long_headline: String,
    pub headlines: Vec<String>,
    pub descriptions: Vec<String>,
    pub call: String,
    pub main_color: String,
    pub accent_color: String,
    pub pictures: Vec<Picture>,
    pub audience: Audience,
}

impl Default for DisplayPlan {
    fn default() -> Self {
        DisplayPlan {
            campaign: String::new(),
            final_url: String::new(),
            daily_budget: String::new(),
            business_name: String::new(),
            long_headline: String::new(),
            headlines: vec![String::new(); HEADLINES],
            descriptions: vec![String::new(); DESCRIPTIONS],
            call: CALLS[0].into(),
            main_color: "#1F6F5C".into(),
            accent_color: "#F29A2E".into(),
            pictures: Vec::new(),
            audience: Audience::default(),
        }
    }
}

fn count(s: &str) -> usize {
    s.trim().chars().count()
}

impl DisplayPlan {
    pub fn pad(&mut self) {
        self.headlines.resize(HEADLINES, String::new());
        self.descriptions.resize(DESCRIPTIONS, String::new());
    }
    pub fn filled_headlines(&self) -> Vec<&str> {
        self.headlines.iter().map(|h| h.trim()).filter(|h| !h.is_empty()).collect()
    }
    pub fn filled_descriptions(&self) -> Vec<&str> {
        self.descriptions.iter().map(|h| h.trim()).filter(|h| !h.is_empty()).collect()
    }
    pub fn of(&self, shape: Shape) -> Vec<&Picture> {
        self.pictures.iter().filter(|p| p.shape == shape).collect()
    }

    /// What stops the ad (true) or would make it better (false).
    pub fn problems(&self) -> Vec<(bool, String)> {
        let mut out = Vec::new();
        let hs = self.filled_headlines();
        let ds = self.filled_descriptions();
        if hs.is_empty() {
            out.push((true, "Add at least one short headline.".into()));
        } else if hs.len() < HEADLINES {
            out.push((false, format!("Add more short headlines ({} of {HEADLINES}): Google tries them all and shows the best.", hs.len())));
        }
        if let Some(h) = hs.iter().find(|h| count(h) > SHORT_MAX) {
            out.push((true, format!("\"{h}\" is longer than {SHORT_MAX} characters.")));
        }
        if self.long_headline.trim().is_empty() {
            out.push((true, "Add a long headline (shown when there's room, e.g. under a picture).".into()));
        } else if count(&self.long_headline) > LONG_MAX {
            out.push((true, format!("The long headline is longer than {LONG_MAX} characters.")));
        }
        if ds.is_empty() {
            out.push((true, "Add at least one description.".into()));
        } else if ds.len() < 3 {
            out.push((false, "Add a few more descriptions so Google can mix them.".into()));
        }
        if let Some(d) = ds.iter().find(|d| count(d) > DESC_MAX) {
            out.push((true, format!("A description is longer than {DESC_MAX} characters: \"{}…\"", d.chars().take(30).collect::<String>())));
        }
        if self.business_name.trim().is_empty() {
            out.push((true, "Add the business name.".into()));
        } else if count(&self.business_name) > NAME_MAX {
            out.push((true, format!("The business name is longer than {NAME_MAX} characters.")));
        }
        let mut seen: Vec<String> = Vec::new();
        for h in &hs {
            let k = h.to_lowercase();
            if seen.contains(&k) {
                out.push((false, format!("\"{h}\" appears twice.")));
            }
            seen.push(k);
        }
        if hs.iter().any(|h| h.contains('!')) || self.long_headline.contains('!') {
            out.push((false, "Google refuses exclamation marks in headlines.".into()));
        }
        if self.of(Shape::Landscape).is_empty() {
            out.push((true, "Add a wide picture (1.91:1, like 1200×628).".into()));
        }
        if self.of(Shape::Square).is_empty() {
            out.push((true, "Add a square picture (like 1200×1200).".into()));
        }
        if self.of(Shape::Logo).is_empty() {
            out.push((false, "Add a square logo: ads with a logo look more trustworthy.".into()));
        }
        let shown: usize = self.pictures.iter().filter(|p| matches!(p.shape, Shape::Landscape | Shape::Square)).count();
        if shown > 15 {
            out.push((true, format!("Google takes up to 15 pictures; you have {shown}.")));
        }
        if self.pictures.iter().filter(|p| matches!(p.shape, Shape::Logo | Shape::LogoWide)).count() > 5 {
            out.push((true, "Google takes up to 5 logos.".into()));
        }
        for p in &self.pictures {
            for (hard, t) in p.problems() {
                if hard {
                    out.push((true, format!("{}: {t}", short_name(&p.source))));
                }
            }
        }
        if self.final_url.trim().is_empty() {
            out.push((true, "Add the page the ads open.".into()));
        } else {
            let u = self.final_url.trim();
            if !(u.starts_with("http://") || u.starts_with("https://")) || !u.contains('.') {
                out.push((false, "The page address should start with https:// (for example https://example.com/offer).".into()));
            }
        }
        if !self.main_color.trim().is_empty() && hex_color(&self.main_color).is_none() {
            out.push((false, "Main colour isn't a valid colour code (use the colour square or #RRGGBB).".into()));
        }
        if !self.accent_color.trim().is_empty() && hex_color(&self.accent_color).is_none() {
            out.push((false, "Accent colour isn't a valid colour code (use the colour square or #RRGGBB).".into()));
        }
        out
    }

    /// Rough ad-strength summary matching how Google judges responsive display ads.
    pub fn strength(&self) -> &'static str {
        let probs = self.problems();
        if probs.iter().any(|(hard, _)| *hard) {
            return "Incomplete";
        }
        let hs = self.filled_headlines().len();
        let ds = self.filled_descriptions().len();
        let has_logo = !self.of(Shape::Logo).is_empty() || !self.of(Shape::LogoWide).is_empty();
        let has_audience = !self.audience.searches.trim().is_empty()
            || !self.audience.sites.trim().is_empty()
            || !self.audience.interests.is_empty()
            || !self.audience.placements.trim().is_empty();
        if hs >= HEADLINES && ds >= 3 && has_logo && has_audience && probs.is_empty() {
            "Excellent"
        } else if hs >= 3 && ds >= 2 && has_logo {
            "Good"
        } else {
            "Average"
        }
    }
}

/// Rough monthly spend, click and view range for a daily display budget.
#[derive(Clone, Debug, PartialEq)]
pub struct BudgetEstimate {
    pub currency: String,
    pub monthly_spend: f64,
    pub clicks_low: u64,
    pub clicks_high: u64,
    pub views_low: u64,
    pub views_high: u64,
    pub from_account: bool,
}

/// Turns a daily budget string (like "10" or "£15") into a rough monthly display forecast.
/// Uses the project's Google Ads click cost if present, otherwise typical Display averages.
pub fn budget_estimate(daily_raw: &str, ads: Option<&crate::sources::AdsData>) -> Option<BudgetEstimate> {
    let trimmed = daily_raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let currency = if trimmed.contains('$') {
        "$".to_string()
    } else if trimmed.contains('€') {
        "€".to_string()
    } else if trimmed.contains('£') {
        "£".to_string()
    } else if let Some(a) = ads.filter(|a| !a.currency.is_empty()) {
        match a.currency.as_str() {
            "USD" => "$".into(),
            "EUR" => "€".into(),
            "GBP" => "£".into(),
            other => format!("{other} "),
        }
    } else {
        "£".to_string()
    };
    let clean: String = trimmed.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let daily: f64 = clean.parse().ok()?;
    if !daily.is_finite() || daily <= 0.0 {
        return None;
    }
    let monthly_spend = daily * 30.4;
    let account_cpc = ads.and_then(|a| {
        let t = a.totals();
        (t.clicks >= 20 && t.cost > 0.0).then_some(t.cost / t.clicks as f64)
    });
    let (cpc_low, cpc_high, from_account) = if let Some(cpc) = account_cpc {
        // Display clicks typically run roughly 35%–75% of a search-heavy account's average CPC.
        ((cpc * 0.35).max(0.10), (cpc * 0.75).max(0.25), true)
    } else {
        (0.20, 0.60, false)
    };
    let clicks_low = (monthly_spend / cpc_high).round().max(1.0) as u64;
    let clicks_high = (monthly_spend / cpc_low).round().max(clicks_low as f64) as u64;
    // Typical responsive display CTR is roughly 0.35% to 0.6%.
    let views_low = ((clicks_low as f64 / 0.006).round() as u64).max(100);
    let views_high = ((clicks_high as f64 / 0.0035).round() as u64).max(views_low);
    Some(BudgetEstimate { currency, monthly_spend, clicks_low, clicks_high, views_low, views_high, from_account })
}

pub fn short_name(s: &str) -> String {
    let n = s.rsplit(['/', '\\']).next().unwrap_or(s);
    let n = n.split('?').next().unwrap_or(n);
    if n.chars().count() > 28 { format!("{}…", n.chars().take(27).collect::<String>()) } else { n.to_string() }
}

/// Ready-made text for a display ad.
pub fn suggest(business: &str, topic: &str, city: &str) -> (String, Vec<String>, Vec<String>) {
    let topic = crate::adplan::title_case(topic.trim());
    let b = business.trim();
    let fit = |s: String, max: usize| if s.chars().count() <= max { Some(s) } else { None };
    let mut h: Vec<String> = Vec::new();
    for s in [
        fit(topic.clone(), SHORT_MAX),
        fit(b.to_string(), SHORT_MAX),
        (!city.trim().is_empty()).then(|| format!("{topic} in {}", city.trim())).and_then(|s| fit(s, SHORT_MAX)),
        Some("Made With Care".to_string()),
        Some("Order Online Today".to_string()),
        Some("See What's New".to_string()),
    ]
    .into_iter()
    .flatten()
    {
        if !s.is_empty() && !h.iter().any(|x| x.eq_ignore_ascii_case(&s)) && h.len() < HEADLINES {
            h.push(s);
        }
    }
    let place = if city.trim().is_empty() { String::new() } else { format!(" in {}", city.trim()) };
    let long = fit(format!("{topic} from {b}{place}, made with care and ready when you are"), LONG_MAX)
        .or_else(|| fit(format!("{topic} from {b}{place}"), LONG_MAX))
        .unwrap_or_else(|| topic.chars().take(LONG_MAX).collect());
    let mut d: Vec<String> = Vec::new();
    for s in [
        format!("{topic} from {b}{place}. See the range and order in minutes."),
        format!("Discover {}{place}. Friendly service and quick ordering.", topic.to_lowercase()),
        format!("{b}: quality you can taste. Visit us or order online today."),
    ] {
        if let Some(s) = fit(s, DESC_MAX) {
            d.push(s);
        }
    }
    (long, h, d)
}

/// Interest groups worth trying for a kind of business (Google's audience lists have these and more).
pub fn interest_ideas(category: &str, keywords: &[String]) -> Vec<&'static str> {
    let text = format!("{} {}", category, keywords.join(" ")).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let mut out: Vec<&'static str> = Vec::new();
    if has(&["bak", "bread", "cake", "food", "cafe", "café", "restaurant", "coffee", "pastr", "recipe"]) {
        out.extend(["Foodies", "Cooking enthusiasts", "Coffee lovers", "Local food & dining", "Baked goods buyers", "Party & event planning"]);
    }
    if has(&["shop", "store", "fashion", "cloth", "shoe", "gift", "jewel"]) {
        out.extend(["Shoppers", "Fashionistas", "Bargain hunters", "Gift buyers"]);
    }
    if has(&["plumb", "build", "roof", "electric", "garden", "clean", "home", "kitchen", "furniture"]) {
        out.extend(["Home & garden enthusiasts", "Do-it-yourselfers", "Homeowners", "Home improvement in-market"]);
    }
    if has(&["gym", "fitness", "yoga", "sport", "health", "physio", "beauty", "salon", "spa", "hair"]) {
        out.extend(["Health & fitness buffs", "Beauty mavens", "Wellness seekers"]);
    }
    if has(&["hotel", "travel", "holiday", "tour", "flight", "stay"]) {
        out.extend(["Travel buffs", "Hotels & accommodation in-market", "Family vacationers"]);
    }
    if has(&["software", "app", "saas", "tech", "computer", "it support"]) {
        out.extend(["Technophiles", "Business software in-market", "Small business owners"]);
    }
    if out.is_empty() {
        out.extend(["Local shoppers", "Small business owners", "Value shoppers"]);
    }
    out.push("People who visited your website (remarketing)");
    out.dedup();
    out
}

pub const SUGGESTED_EXCLUSIONS: [(&str, &str); 4] = [
    ("Mobile games and apps", "Children and accidental taps in games bring clicks that rarely buy"),
    ("Parked domains", "Empty pages that only show ads"),
    ("Sensitive content", "Tragedy, conflict and similar pages you'd rather not appear beside"),
    ("Below-the-fold placements", "Spots most visitors never scroll to"),
];

// ---------------------------------------------------------------------------------------------
// Pictures

pub fn pictures_dir() -> PathBuf {
    dirs::data_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from(".")).join("seo-studio").join("pictures")
}

pub fn is_picture(path: &Path) -> bool {
    matches!(path.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp"))
}

/// Reads a picture (or draws one of the demo's).
pub fn load(path: &str) -> Result<DynamicImage, String> {
    if let Some(name) = path.strip_prefix("sample:") {
        return Ok(DynamicImage::ImageRgba8(sample_image(name)));
    }
    image::ImageReader::open(path)
        .map_err(|e| format!("Couldn't open {}: {e}", short_name(path)))?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| format!("Couldn't read {} as a picture: {e}", short_name(path)))
}

/// Adds a picture file from this computer.
pub fn picture_from_file(path: &Path) -> Result<Picture, String> {
    let p = path.to_string_lossy().to_string();
    let bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let (w, h) = image::ImageReader::open(path)
        .and_then(|r| r.with_guessed_format())
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|e| format!("{} isn't a picture this can read ({e})", short_name(&p)))?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Ok(Picture { path: p, source: name.clone(), width: w, height: h, bytes, shape: best_shape(w, h, &name), focus: (0.5, 0.5) })
}

/// Every picture in a folder (not inside subfolders), or the one file.
pub fn pictures_at(path: &Path) -> (Vec<Picture>, Vec<String>) {
    let mut found = Vec::new();
    let mut notes = Vec::new();
    let files: Vec<PathBuf> = if path.is_dir() {
        let mut v: Vec<PathBuf> = std::fs::read_dir(path).map(|d| d.flatten().map(|e| e.path()).filter(|p| is_picture(p)).collect()).unwrap_or_default();
        v.sort();
        v
    } else {
        vec![path.to_path_buf()]
    };
    if files.is_empty() {
        notes.push("No pictures (PNG, JPG, GIF or WebP) found there.".into());
    }
    for f in files.into_iter().take(40) {
        match picture_from_file(&f) {
            Ok(p) => found.push(p),
            Err(e) => notes.push(e),
        }
    }
    (found, notes)
}

/// Expands a leading `~/` to the user's home folder.
pub fn expand_path(raw: &str) -> PathBuf {
    let s = raw.trim().trim_matches(['"', '\'']);
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(s)
}

/// Pictures used on a website's page: the share picture first, then large images on the page.
/// Downloaded into this computer's picture folder. Returns pictures and notes.
pub fn pictures_from_site(page_url: &str, ua: &str, known: &[String]) -> (Vec<Picture>, Vec<String>) {
    let trimmed = page_url.trim();
    let normalized = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let agent = crate::audit::agent(ua);
    let f = crate::audit::fetch(&agent, &normalized);
    let mut notes = Vec::new();
    if f.status == 0 || f.status >= 400 {
        notes.push(format!("Couldn't open {page_url} (code {}).", f.status));
        return (Vec::new(), notes);
    }
    let base = url::Url::parse(&f.final_url).ok();
    let doc = scraper::Html::parse_document(&f.body);
    let mut urls: Vec<String> = Vec::new();
    let mut add = |raw: &str| {
        let raw = raw.trim();
        if raw.is_empty() || raw.starts_with("data:") {
            return;
        }
        let abs = base.as_ref().and_then(|b| b.join(raw).ok()).map(|u| u.to_string()).unwrap_or_else(|| raw.to_string());
        if abs.starts_with("http") && !urls.contains(&abs) && !abs.to_lowercase().ends_with(".svg") {
            urls.push(abs);
        }
    };
    if let Ok(sel) = scraper::Selector::parse("meta[property='og:image'], meta[name='twitter:image']") {
        for m in doc.select(&sel) {
            add(m.value().attr("content").unwrap_or(""));
        }
    }
    if let Ok(sel) = scraper::Selector::parse("link[rel~='icon'], link[rel='apple-touch-icon']") {
        for m in doc.select(&sel) {
            add(m.value().attr("href").unwrap_or(""));
        }
    }
    if let Ok(sel) = scraper::Selector::parse("img") {
        for m in doc.select(&sel) {
            let v = m.value();
            // The largest candidate in srcset, if any.
            if let Some(ss) = v.attr("srcset").or(v.attr("data-srcset")) {
                if let Some(last) = ss.split(',').filter_map(|c| c.split_whitespace().next()).last() {
                    add(last);
                    continue;
                }
            }
            add(v.attr("src").or(v.attr("data-src")).unwrap_or(""));
        }
    }
    let dir = pictures_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut out = Vec::new();
    let mut small = 0;
    for u in urls.iter().filter(|u| !known.contains(u)).take(30) {
        let Ok(resp) = agent.get(u).send() else { continue };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(bytes) = resp.bytes() else { continue };
        let Ok(img) = image::load_from_memory(&bytes) else { continue };
        let (w, h) = img.dimensions();
        let name = short_name(u);
        let logo_like = u.to_lowercase().contains("logo") || u.contains("icon");
        if (w < 300 || h < 157) && !(logo_like && w >= 128 && h >= 128) {
            small += 1;
            continue;
        }
        let ext = image::guess_format(&bytes).ok().and_then(|f| f.extensions_str().first().copied()).unwrap_or("img");
        use sha2::Digest;
        let hash: String = sha2::Sha256::digest(u.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
        let file = dir.join(format!("{hash}.{ext}"));
        if std::fs::write(&file, &bytes).is_err() {
            continue;
        }
        let shape = if logo_like { if w as f32 / h as f32 > 2.5 { Shape::LogoWide } else { Shape::Logo } } else { best_shape(w, h, &name) };
        out.push(Picture { path: file.to_string_lossy().to_string(), source: u.clone(), width: w, height: h, bytes: bytes.len() as u64, shape, focus: (0.5, 0.4) });
        if out.len() >= 15 {
            break;
        }
    }
    if out.is_empty() {
        notes.push(if urls.is_empty() { "No pictures found on that page.".into() } else { "The pictures on that page were too small to use in ads.".to_string() });
    } else if small > 0 {
        notes.push(format!("Left out {small} small pictures (icons and thumbnails)."));
    }
    (out, notes)
}

/// The picture cut to its shape and sized as Google recommends (never enlarged).
pub fn prepared(p: &Picture) -> Result<DynamicImage, String> {
    let img = load(&p.path)?;
    let (w, h) = img.dimensions();
    let (x0, y0, x1, y1) = crop_box(w, h, p.shape.ratio(), p.focus);
    let (cx, cy) = ((x0 * w as f32) as u32, (y0 * h as f32) as u32);
    let (cw, ch) = (((x1 - x0) * w as f32).round() as u32, ((y1 - y0) * h as f32).round() as u32);
    let cut = img.crop_imm(cx, cy, cw.max(1), ch.max(1));
    let (bw, bh) = p.shape.best();
    Ok(if cw > bw { cut.resize_exact(bw, bh, image::imageops::FilterType::Lanczos3) } else { cut })
}

/// Flattens transparent pixels onto white so PNGs don't get black backgrounds when saved as JPEG.
fn flatten_to_rgb(img: &DynamicImage) -> image::RgbImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, px) in rgba.enumerate_pixels() {
        let a = px[3] as u16;
        let inv = 255 - a;
        let blend = |c: u8| ((c as u16 * a + 255 * inv) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([blend(px[0]), blend(px[1]), blend(px[2])]));
    }
    rgb
}

/// Writes the upload kit into a new folder in Downloads.
pub fn export_kit(plan: &DisplayPlan, domain: &str) -> Result<(PathBuf, Vec<String>), String> {
    let base = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    let mut dir = base.join(format!("display-ads-{}-{}", domain.replace(['/', ':', '.'], "-"), crate::model::today()));
    let mut n = 2;
    while dir.exists() {
        dir = base.join(format!("display-ads-{}-{}-{n}", domain.replace(['/', ':', '.'], "-"), crate::model::today()));
        n += 1;
    }
    let notes = export_kit_to(plan, &dir)?;
    Ok((dir, notes))
}

/// Writes the upload kit into `dir`: prepared pictures, the ad text, targeting notes and setup steps.
pub fn export_kit_to(plan: &DisplayPlan, dir: &Path) -> Result<Vec<String>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut notes = Vec::new();
    let mut counts: std::collections::HashMap<Shape, usize> = std::collections::HashMap::new();
    for p in &plan.pictures {
        let i = counts.entry(p.shape).or_insert(0);
        *i += 1;
        let img = match prepared(p) {
            Ok(i) => i,
            Err(e) => {
                notes.push(e);
                continue;
            }
        };
        let logo = matches!(p.shape, Shape::Logo | Shape::LogoWide);
        let path = dir.join(format!("{}-{}.{}", p.shape.file_stem(), i, if logo { "png" } else { "jpg" }));
        let r = if logo {
            img.save(&path).map_err(|e| e.to_string())
        } else {
            std::fs::File::create(&path).map_err(|e| e.to_string()).and_then(|f| {
                let mut w = std::io::BufWriter::new(f);
                let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, 88);
                DynamicImage::ImageRgb8(flatten_to_rgb(&img)).write_with_encoder(enc).map_err(|e| e.to_string())
            })
        };
        match r {
            Ok(()) => {
                if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
                    notes.push(format!("{} is over Google's 5 MB limit.", path.file_name().unwrap_or_default().to_string_lossy()));
                }
            }
            Err(e) => notes.push(format!("Couldn't save {}: {e}", short_name(&p.source))),
        }
    }
    // The ad text.
    let csv = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut text = String::from("Part,Text,Characters,Limit\n");
    let mut line = |part: &str, t: &str, max: usize| text.push_str(&format!("{},{},{},{max}\n", csv(part), csv(t.trim()), count(t)));
    line("Business name", &plan.business_name, NAME_MAX);
    line("Long headline", &plan.long_headline, LONG_MAX);
    for (i, h) in plan.filled_headlines().iter().enumerate() {
        line(&format!("Headline {}", i + 1), h, SHORT_MAX);
    }
    for (i, d) in plan.filled_descriptions().iter().enumerate() {
        line(&format!("Description {}", i + 1), d, DESC_MAX);
    }
    line("Call to action", &plan.call, 0);
    line("Final URL", &plan.final_url, 0);
    std::fs::write(dir.join("ad-text.csv"), text).map_err(|e| e.to_string())?;
    // Targeting and steps.
    let a = &plan.audience;
    let list = |s: &str| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| format!("  - {l}")).collect::<Vec<_>>().join("\n");
    let mut t = format!(
        "DISPLAY CAMPAIGN: {}\nAds open: {}\nDaily budget: {}\nMain colour {} · accent colour {} · button: {}\n\n",
        if plan.campaign.trim().is_empty() { "(name it in Google Ads)" } else { plan.campaign.trim() },
        plan.final_url.trim(),
        if plan.daily_budget.trim().is_empty() { "(choose one)" } else { plan.daily_budget.trim() },
        plan.main_color,
        plan.accent_color,
        plan.call
    );
    if !a.locations.trim().is_empty() {
        t.push_str(&format!("WHERE\n{}\n\n", list(&a.locations)));
    }
    if !a.searches.trim().is_empty() {
        t.push_str(&format!("CUSTOM SEGMENT: people who searched for\n{}\n\n", list(&a.searches)));
    }
    if !a.sites.trim().is_empty() {
        t.push_str(&format!("CUSTOM SEGMENT: people who browse websites like\n{}\n\n", list(&a.sites)));
    }
    if !a.interests.is_empty() {
        t.push_str(&format!("INTERESTS TO ADD\n{}\n\n", a.interests.iter().map(|i| format!("  - {i}")).collect::<Vec<_>>().join("\n")));
    }
    if !a.placements.trim().is_empty() {
        t.push_str(&format!("SHOW ON THESE SITES (placements)\n{}\n\n", list(&a.placements)));
    }
    if !a.exclude.trim().is_empty() {
        t.push_str(&format!("NEVER SHOW ON\n{}\n\n", list(&a.exclude)));
    }
    if a.per_day > 0 {
        t.push_str(&format!("FREQUENCY: at most {} times a day per person\n\n", a.per_day));
    }
    t.push_str(
        "HOW TO SET IT UP IN GOOGLE ADS\n\
1. New campaign → choose your goal (e.g. Sales or Website traffic) → Display.\n\
2. Enter the business website, campaign name, locations, language and budget from above.\n\
3. Under Audience segments, choose Browse → Interests, and New segment for the two custom segments above.\n\
4. Under Ads → Responsive display ad: Images and logos → Upload, and add every picture in this folder.\n\
   Files named wide-* are 1.91:1, square-* are 1:1, logo-* are logos.\n\
5. Copy the headlines, long headline, descriptions and business name from ad-text.csv.\n\
6. Under More options: set the colours and call to action above, and the frequency cap under Campaign settings.\n\
7. Under Content exclusions add the ones listed above, then Publish. Check results after a week.\n",
    );
    std::fs::write(dir.join("README - targeting and steps.txt"), t).map_err(|e| e.to_string())?;
    Ok(notes)
}

/// Parses "#RRGGBB" (or "RRGGBB").
pub fn hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// The demo's pictures, drawn (made up, like the rest of the demo).
pub fn sample_image(name: &str) -> RgbaImage {
    let (w, h) = match name {
        "wide" => (1200, 628),
        "logo" => (400, 400),
        _ => (1200, 1200),
    };
    let mut img = RgbaImage::new(w, h);
    if name == "logo" {
        for (x, y, px) in img.enumerate_pixels_mut() {
            let (dx, dy) = (x as f32 - 200.0, y as f32 - 200.0);
            let d = (dx * dx + dy * dy).sqrt();
            *px = if d < 190.0 { Rgba([31, 111, 92, 255]) } else { Rgba([255, 255, 255, 255]) };
            // A wheat ear: a column of grains.
            let gx = dx.abs() - 22.0 * (1.0 - (dy + 120.0) / 240.0).clamp(0.0, 1.0);
            let grain = ((dy + 120.0) % 40.0 - 20.0).abs() < 13.0 && gx.abs() < 14.0 && dy > -120.0 && dy < 90.0;
            if grain || (dx.abs() < 4.0 && dy > 60.0 && dy < 140.0) {
                *px = Rgba([242, 192, 110, 255]);
            }
        }
        return img;
    }
    let (fw, fh) = (w as f32, h as f32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let (u, v) = (x as f32 / fw, y as f32 / fh);
        // Warm wooden table under a soft light.
        let base = [196.0 - 60.0 * v, 140.0 - 50.0 * v, 92.0 - 40.0 * v];
        let grain = ((y as f32 * 0.09 + (x as f32 * 0.004).sin() * 6.0).sin() * 6.0) as f32;
        let mut c = [base[0] + grain, base[1] + grain * 0.7, base[2] + grain * 0.4];
        // Two loaves.
        for (cx, cy, rx, ry) in [(0.38, 0.58, 0.26, 0.2), (0.7, 0.62, 0.2, 0.16)] {
            let (rx, ry) = if name == "wide" { (rx * 0.75, ry * 1.25) } else { (rx, ry) };
            let (dx, dy) = ((u - cx) / rx, (v - cy) / ry);
            let d = dx * dx + dy * dy;
            if d < 1.0 {
                let shade = 1.0 - 0.45 * d + 0.25 * (-dy).max(0.0);
                let score = ((dx * 3.0 + dy * 1.5).sin().abs() < 0.12) as i32 as f32;
                c = [(150.0 + 70.0 * shade) - 60.0 * score, (92.0 + 60.0 * shade) - 40.0 * score, (40.0 + 30.0 * shade) - 15.0 * score];
            }
        }
        let vign = 1.0 - 0.35 * ((u - 0.5).powi(2) + (v - 0.5).powi(2));
        *px = Rgba([(c[0] * vign).clamp(0.0, 255.0) as u8, (c[1] * vign).clamp(0.0, 255.0) as u8, (c[2] * vign).clamp(0.0, 255.0) as u8, 255]);
    }
    img
}

/// The demo project's display ad.
pub fn sample() -> DisplayPlan {
    let pic = |name: &str, w, h, shape| Picture { path: format!("sample:{name}"), source: format!("{name}-photo.jpg"), width: w, height: h, bytes: 380_000, shape, focus: (0.5, 0.5) };
    let mut p = DisplayPlan {
        campaign: "Example Bakery – Display".into(),
        final_url: "https://example-bakery.test/order".into(),
        daily_budget: "10".into(),
        business_name: "Example Bakery".into(),
        long_headline: "Fresh sourdough and celebration cakes, baked every morning in Springfield".into(),
        headlines: vec!["Fresh Sourdough Daily".into(), "Cakes for Every Occasion".into(), "Order Online Today".into(), String::new(), String::new()],
        descriptions: vec!["Real bread, slow-proved for 24 hours. Order for collection or local delivery.".into(), "Birthday and celebration cakes made to order in Springfield.".into(), String::new(), String::new(), String::new()],
        call: "Order now".into(),
        pictures: vec![pic("wide", 1200, 628, Shape::Landscape), pic("square", 1200, 1200, Shape::Square), Picture { source: "logo.png".into(), ..pic("logo", 400, 400, Shape::Logo) }],
        ..Default::default()
    };
    p.audience = Audience {
        searches: "sourdough bread\nbirthday cake delivery\nbakery near me".into(),
        sites: "rival-bakehouse.test\nbread-co.test".into(),
        interests: vec!["Foodies".into(), "Local food & dining".into()],
        locations: "Springfield and 15 miles around".into(),
        exclude: "Mobile games and apps".into(),
        ..Default::default()
    };
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_crops_and_checks() {
        assert_eq!(best_shape(1200, 628, "hero.jpg"), Shape::Landscape);
        assert_eq!(best_shape(800, 800, "shop.jpg"), Shape::Square);
        assert_eq!(best_shape(400, 100, "Logo-wide.png"), Shape::LogoWide);
        // A square picture cropped wide keeps the full width.
        let (x0, y0, x1, y1) = crop_box(1000, 1000, 1.91, (0.5, 0.5));
        assert!((x0, x1) == (0.0, 1.0) && (y1 - y0 - 1.0 / 1.91).abs() < 0.001);
        // The crop never leaves the picture.
        let (_, y0, _, y1) = crop_box(1000, 1000, 1.91, (0.5, 0.0));
        assert!(y0 == 0.0 && y1 < 0.6);
        let small = Picture { width: 500, height: 500, shape: Shape::Landscape, focus: (0.5, 0.5), ..Default::default() };
        assert!(small.problems().iter().any(|(hard, t)| *hard && t.contains("Too small")));
        let mut p = sample();
        assert!(!p.problems().iter().any(|(hard, _)| *hard), "{:?}", p.problems());
        p.headlines[0] = "This headline is far too long for a display ad".into();
        assert!(p.problems().iter().any(|(hard, t)| *hard && t.contains("longer than 30")));
        let (long, h, d) = suggest("Example Bakery", "sourdough bread", "Springfield");
        assert!(long.chars().count() <= LONG_MAX && !h.is_empty() && h.iter().all(|x| x.chars().count() <= SHORT_MAX) && d.iter().all(|x| x.chars().count() <= DESC_MAX));
        assert!(interest_ideas("Bakery", &[]).contains(&"Foodies"));
        assert_eq!(hex_color("#1F6F5C"), Some([31, 111, 92]));
        let img = prepared(&sample().pictures[1]).unwrap();
        assert_eq!(img.dimensions(), (1200, 1200));
        assert_eq!(sample().strength(), "Good");
        assert_eq!(sample().pictures[1].also_fits(), Some(Shape::Landscape));
        assert_eq!(sample().pictures[0].also_fits(), Some(Shape::Square));
        let est = budget_estimate("10", None).unwrap();
        assert!((est.monthly_spend - 304.0).abs() < 0.1);
        assert!(est.clicks_low > 0 && est.clicks_high >= est.clicks_low && est.views_high >= est.views_low);
    }

    #[test]
    fn exports_upload_kit() {
        let dir = std::env::temp_dir().join(format!("seo-studio-display-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let notes = export_kit_to(&sample(), &dir).unwrap();
        assert!(notes.is_empty(), "{notes:?}");
        assert!(dir.join("wide-1.jpg").exists());
        assert!(dir.join("square-1.jpg").exists());
        assert!(dir.join("logo-1.png").exists());
        let csv = std::fs::read_to_string(dir.join("ad-text.csv")).unwrap();
        assert!(csv.contains("Fresh Sourdough Daily"));
        let readme = std::fs::read_to_string(dir.join("README - targeting and steps.txt")).unwrap();
        assert!(readme.contains("HOW TO SET IT UP IN GOOGLE ADS"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

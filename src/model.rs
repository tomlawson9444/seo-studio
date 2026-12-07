//! Saved data: projects, tracked keywords, backlinks and audit results.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::audit::AuditReport;

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Store {
    pub projects: Vec<Project>,
    #[serde(default)]
    pub selected: usize,
    #[serde(default)]
    pub user_agent: String,
    /// The report options last used, for every project.
    #[serde(default)]
    pub report: ReportSettings,
}

/// What goes into a report and how it's labelled.
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportSettings {
    pub title: String,
    pub prepared_by: String,
    pub summary: bool,
    pub search: bool,
    pub analytics: bool,
    pub ads: bool,
    pub audit: bool,
    pub audit_pages: bool,
    pub rankings: bool,
    pub backlinks: bool,
    pub competitors: bool,
    pub writing: bool,
    pub open_after: bool,
}

impl Default for ReportSettings {
    fn default() -> Self {
        ReportSettings {
            title: "SEO report".into(),
            prepared_by: String::new(),
            summary: true,
            search: true,
            analytics: true,
            ads: true,
            audit: true,
            audit_pages: false,
            rankings: true,
            backlinks: true,
            competitors: true,
            writing: false,
            open_after: true,
        }
    }
}

/// A report file saved for a project.
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct SavedReport {
    pub path: String,
    pub date: String,
    pub format: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Project {
    pub name: String,
    pub domain: String,
    #[serde(default)]
    pub keywords: Vec<TrackedKeyword>,
    #[serde(default)]
    pub backlinks: Vec<Backlink>,
    #[serde(default)]
    pub competitors: Vec<String>,
    #[serde(default)]
    pub last_audit: Option<AuditReport>,
    #[serde(default)]
    pub audit_history: Vec<(String, u32)>,
    #[serde(default)]
    pub sample: bool,
    /// The latest competitor comparison: each site (yours first) with its crawl.
    #[serde(default)]
    pub comparison: Vec<(String, AuditReport)>,
    #[serde(default)]
    pub comparison_date: String,
    /// The writing helper's draft for this project.
    #[serde(default)]
    pub draft: crate::writing::Draft,
    #[serde(default)]
    pub reports: Vec<SavedReport>,
    /// Real Google Search data imported from a Search Console export.
    #[serde(default)]
    pub search: Option<crate::search::SearchData>,
    #[serde(default)]
    pub analytics: Option<crate::sources::AnalyticsData>,
    #[serde(default)]
    pub ads: Option<crate::sources::AdsData>,
    /// Which Google accounts this project is linked to, and its live dashboard.
    #[serde(default)]
    pub links: Links,
    /// The keyword list behind the keyword strategy.
    #[serde(default)]
    pub keyword_list: Vec<crate::strategy::ListKeyword>,
    /// What the server's access logs say about crawler visits.
    #[serde(default)]
    pub logs: Option<crate::logs::LogReport>,
    /// Brand monitoring: names to watch and the mentions found.
    #[serde(default)]
    pub brand: crate::mentions::BrandWatch,
    /// The business's details for local search, and the last check of them.
    #[serde(default)]
    pub business: crate::local::Business,
    /// Real search figures from Google's Keyword Planner, by keyword.
    #[serde(default)]
    pub volumes: std::collections::BTreeMap<String, crate::google::KeywordMetrics>,
    /// The country those figures are for.
    #[serde(default)]
    pub volume_place: String,
    /// The search ads being written in Ad Builder.
    #[serde(default)]
    pub ad_plan: crate::adplan::AdPlan,
    /// Facts about the business the AI writer may use (it's told to invent nothing else).
    #[serde(default)]
    pub ai_notes: String,
    /// Automatic checks: what runs on its own, and the alerts it raised.
    #[serde(default)]
    pub auto: crate::watch::AutoChecks,
    #[serde(default)]
    pub alerts: Vec<crate::watch::Alert>,
    /// The display ad and its audience.
    #[serde(default)]
    pub display: crate::display::DisplayPlan,
    /// Social media posts and content calendar.
    #[serde(default)]
    pub social: crate::social::SocialPlan,
    /// Audience analysis: buyer personas and notes.
    #[serde(default)]
    pub audience: crate::audience::AudienceProfile,
}

/// A project's links to Google accounts and Looker Studio.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Links {
    /// Search Console property, like https://www.example.com/ or sc-domain:example.com.
    pub search_site: String,
    pub analytics: Option<crate::google::GaProperty>,
    pub ads: Option<crate::google::AdsAccount>,
    /// The spreadsheet kept up to date for Looker Studio.
    pub sheet: Option<crate::google::Sheet>,
    /// A Looker Studio report to copy for each client (its address or ID).
    pub looker_template: String,
    /// The client's Looker Studio report, once made.
    pub looker_report: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct TrackedKeyword {
    pub keyword: String,
    #[serde(default)]
    pub volume: Option<u32>,
    #[serde(default)]
    pub target_url: String,
    /// (date, position) — position 0 means "not in the top 100".
    #[serde(default)]
    pub history: Vec<(String, u32)>,
    #[serde(default)]
    pub tags: String,
}

impl TrackedKeyword {
    pub fn current(&self) -> Option<u32> {
        self.history.last().map(|h| h.1).filter(|p| *p > 0)
    }
    pub fn previous(&self) -> Option<u32> {
        if self.history.len() < 2 {
            return None;
        }
        Some(self.history[self.history.len() - 2].1).filter(|p| *p > 0)
    }
}

#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
pub enum LinkStatus {
    #[default]
    Unchecked,
    Live,
    NoFollow,
    Lost,
    PageError,
}

impl LinkStatus {
    pub fn label(&self) -> &'static str {
        match self {
            LinkStatus::Unchecked => "Not checked",
            LinkStatus::Live => "Live",
            LinkStatus::NoFollow => "Live (nofollow)",
            LinkStatus::Lost => "Lost",
            LinkStatus::PageError => "Page error",
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Backlink {
    pub source_url: String,
    #[serde(default)]
    pub anchor: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub status: LinkStatus,
    #[serde(default)]
    pub first_seen: String,
    #[serde(default)]
    pub last_checked: String,
    #[serde(default)]
    pub note: String,
}

impl Backlink {
    pub fn referring_domain(&self) -> String {
        crate::audit::host_of(&self.source_url).unwrap_or_default()
    }

    /// A rough spam-risk score (0–100) with the reasons, judged from the linking address and
    /// the anchor text. `all` is the project's whole link list, `domain` the project's site.
    pub fn risk(&self, all: &[Backlink], domain: &str) -> (u32, Vec<&'static str>) {
        let host = self.referring_domain();
        let url = self.source_url.to_lowercase();
        let mut score = 0;
        let mut why = Vec::new();
        let tld = host.rsplit('.').next().unwrap_or("");
        if ["xyz", "top", "loan", "click", "work", "gq", "ml", "cf", "tk", "ga", "buzz", "rest", "cam", "icu", "bid", "win", "monster", "cyou", "sbs", "quest"].contains(&tld) {
            score += 30;
            why.push("Cheap web address ending often used by spam sites");
        }
        if ["casino", "poker", "betting", "viagra", "cialis", "pills", "payday", "porn", "xxx", "escort", "replica", "forex", "essay-writ", "loans"].iter().any(|w| url.contains(w)) {
            score += 45;
            why.push("Site is about gambling, pills, loans or adult topics");
        }
        let name = host.split('.').next().unwrap_or("");
        if name.matches('-').count() >= 3 || name.chars().filter(|c| c.is_ascii_digit()).count() >= 3 {
            score += 15;
            why.push("Odd-looking site name (many hyphens or numbers)");
        }
        let path = crate::widgets::path_of(&url);
        if ["directory", "links", "/seo", "submit", "backlink", "linkfarm", "webdir", "partners", "link-exchange", "blogroll"].iter().any(|w| path.contains(w)) {
            score += 20;
            why.push("Looks like a link directory or link exchange page");
        }
        let anchor = self.anchor.trim().to_lowercase();
        let brand = domain.trim_start_matches("www.").split('.').next().unwrap_or("").replace('-', " ");
        if anchor.split_whitespace().count() >= 2 && !brand.is_empty() && !anchor.contains(&brand) && !anchor.contains(domain) {
            let same = all.iter().filter(|b| b.anchor.trim().eq_ignore_ascii_case(&anchor)).count();
            if same >= 2 && same * 4 >= all.len() {
                score += 20;
                why.push("Same keyword-rich link words used on several sites");
            }
        }
        (score.min(100), why)
    }
}

pub fn risk_label(score: u32) -> &'static str {
    match score {
        0..=29 => "Low",
        30..=59 => "Check",
        _ => "High",
    }
}

/// Where the data file lives.
pub fn data_path() -> PathBuf {
    let base = dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("seo-studio").join("data.json")
}

impl Store {
    pub fn load() -> Store {
        let path = data_path();
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(mut store) = serde_json::from_str::<Store>(&text) {
                // Demo projects saved by an older version get the newer demo data too.
                let fresh = Store::sample();
                for p in store.projects.iter_mut().filter(|p| p.sample) {
                    let s = &fresh.projects[0];
                    if p.keyword_list.is_empty() {
                        p.keyword_list = s.keyword_list.clone();
                    }
                    if p.logs.is_none() {
                        p.logs = s.logs.clone();
                    }
                    if p.brand.terms.is_empty() && p.brand.mentions.is_empty() {
                        p.brand = s.brand.clone();
                    }
                    if p.business.is_empty() {
                        p.business = s.business.clone();
                    }
                    if p.ad_plan.groups.is_empty() {
                        p.ad_plan = s.ad_plan.clone();
                    }
                    if p.display.pictures.is_empty() && p.display.business_name.is_empty() {
                        p.display = s.display.clone();
                    }
                    if p.social.posts.is_empty() && p.social.handle.is_empty() {
                        p.social = s.social.clone();
                    }
                    if p.audience.personas.is_empty() && p.audience.notes.is_empty() {
                        p.audience = s.audience.clone();
                    } else {
                        if p.audience.scraped.is_none() {
                            p.audience.scraped = s.audience.scraped.clone();
                        }
                        if p.audience.dataforseo.is_none() {
                            p.audience.dataforseo = s.audience.dataforseo.clone();
                        }
                    }
                    if let (Some(a), Some(sa)) = (&mut p.analytics, &s.analytics) {
                        if a.ages.is_empty() && a.devices.is_empty() && a.cities.is_empty() {
                            a.ages = sa.ages.clone();
                            a.genders = sa.genders.clone();
                            a.countries = sa.countries.clone();
                            a.cities = sa.cities.clone();
                            a.devices = sa.devices.clone();
                            a.new_vs_returning = sa.new_vs_returning.clone();
                            a.interests = sa.interests.clone();
                        }
                    }
                    if p.alerts.is_empty() {
                        p.alerts = s.alerts.clone();
                    }
                    if p.volumes.is_empty() {
                        p.volumes = s.volumes.clone();
                        p.volume_place = s.volume_place.clone();
                    }
                    for b in &s.backlinks {
                        if b.source_url.contains(".xyz") || b.source_url.contains(".top") {
                            if !p.backlinks.iter().any(|o| o.source_url == b.source_url) {
                                p.backlinks.push(b.clone());
                            }
                        }
                    }
                }
                if !store.projects.is_empty() {
                    return store;
                }
            }
        }
        Store::sample()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = data_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }

    pub fn project(&self) -> Option<&Project> {
        self.projects.get(self.selected)
    }

    /// A sample project so the first start isn't empty. All numbers are made up.
    pub fn sample() -> Store {
        let dates = [
            "2026-10-01", "2026-10-15", "2026-11-01", "2026-11-15", "2026-12-01",
        ];
        let kw = |k: &str, vol: u32, ranks: [u32; 5], url: &str, tags: &str| TrackedKeyword {
            keyword: k.into(),
            volume: Some(vol),
            target_url: url.into(),
            history: dates.iter().zip(ranks).map(|(d, r)| (d.to_string(), r)).collect(),
            tags: tags.into(),
        };
        let keywords = vec![
            kw("sourdough bread recipe", 18100, [34, 28, 21, 14, 9], "/recipes/sourdough", "recipes"),
            kw("bakery near me", 90500, [0, 0, 87, 61, 48], "/", "local"),
            kw("how to make croissants", 6600, [12, 11, 9, 7, 5], "/guides/croissants", "guides"),
            kw("gluten free cake", 12100, [22, 25, 24, 19, 17], "/cakes/gluten-free", "products"),
            kw("birthday cake delivery", 4400, [8, 6, 4, 3, 3], "/order", "products"),
            kw("rye bread benefits", 1900, [45, 39, 41, 36, 30], "/blog/rye", "blog"),
            kw("what is a starter culture", 880, [0, 66, 52, 44, 41], "/blog/starter", "blog"),
            kw("best pastry flour", 2400, [17, 19, 15, 16, 12], "/blog/flour", "blog"),
        ];
        let bl = |src: &str, anchor: &str, st: LinkStatus, first: &str| Backlink {
            source_url: src.into(),
            anchor: anchor.into(),
            target: "https://example-bakery.test/".into(),
            status: st,
            first_seen: first.into(),
            last_checked: "2026-12-01".into(),
            note: String::new(),
        };
        let backlinks = vec![
            bl("https://food-blog.test/best-bakeries", "great local bakery", LinkStatus::Live, "2026-09-12"),
            bl("https://city-guide.test/eat/bread", "example bakery", LinkStatus::Live, "2026-10-02"),
            bl("https://recipes-hub.test/sourdough", "sourdough guide", LinkStatus::NoFollow, "2026-10-20"),
            bl("https://news.test/2026/small-business", "bakery", LinkStatus::Lost, "2026-08-01"),
            bl("https://forum.test/t/croissants", "this croissant guide", LinkStatus::Live, "2026-11-03"),
            bl("https://best-links-4-u.xyz/seo/directory/food", "bakery near me", LinkStatus::Live, "2026-11-20"),
            bl("https://cheap-pills-and-casino-deals.top/partners", "bakery near me", LinkStatus::Live, "2026-11-22"),
        ];
        let project = Project {
            name: "Sample bakery (demo data)".into(),
            domain: "example-bakery.test".into(),
            keywords,
            backlinks,
            competitors: vec!["rival-bakehouse.test".into(), "bread-co.test".into()],
            last_audit: Some(AuditReport::sample()),
            audit_history: vec![
                ("2026-10-01".into(), 71),
                ("2026-10-15".into(), 74),
                ("2026-11-01".into(), 79),
                ("2026-11-15".into(), 83),
                ("2026-12-01".into(), 86),
            ],
            sample: true,
            draft: crate::writing::sample(),
            search: Some(crate::search::sample()),
            analytics: Some(crate::sources::sample_analytics()),
            ads: Some(crate::sources::sample_ads()),
            keyword_list: crate::strategy::sample(),
            logs: Some(crate::logs::sample()),
            brand: crate::mentions::sample(),
            business: crate::local::sample(),
            ad_plan: crate::adplan::sample(),
            alerts: crate::watch::sample(),
            display: crate::display::sample(),
            social: crate::social::sample(),
            audience: crate::audience::sample(),
            ai_notes: "Family bakery since [year]. Everything baked on site each morning. Open [opening hours]. Collection or local delivery.".into(),
            ..Default::default()
        };
        let mut project = project;
        let mut keys: Vec<String> = project.keywords.iter().map(|k| k.keyword.clone()).collect();
        keys.extend(project.keyword_list.iter().map(|k| k.keyword.clone()));
        keys.extend(project.ad_plan.groups.iter().flat_map(|g| g.keyword_list()));
        keys.extend(crate::keywords::sample_ideas().into_iter().map(|i| i.keyword));
        project.volumes = crate::google::sample_volumes(&keys);
        project.volume_place = "United Kingdom".into();
        for t in &mut project.keywords {
            if let Some(m) = project.volumes.get(&t.keyword) {
                t.volume = Some(m.searches);
            }
        }
        Store {
            projects: vec![project],
            selected: 0,
            user_agent: String::new(),
            report: ReportSettings::default(),
        }
    }
}

pub fn today() -> String {
    // Civil date from the system clock (UTC), without extra dependencies.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

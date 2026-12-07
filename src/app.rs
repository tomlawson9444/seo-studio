//! The window: sidebar, top bar and every tool page.

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Sense, Stroke, Vec2};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::audit::{self, AuditReport, Crawl, IssueKind, OnPageResult, Severity};
use crate::keywords::{self, Idea, Intent, Search};
use crate::model::{self, Backlink, LinkStatus, Project, Store, TrackedKeyword};
use crate::google::{self, Account};
use crate::search;
use crate::sources;
use crate::logs;
use crate::local;
use crate::mentions;
use crate::adplan;
use crate::display::{self, Shape};
use crate::social::{self, Platform, PostStatus};
use crate::audience;
use crate::dataforseo::{self, DataForSeoSettings};
use crate::skills;
use crate::ai;
use crate::watch;
use crate::strategy::{self, ListKeyword};
use crate::widgets::*;
use crate::writing::{self, Level};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Dashboard,
    Audience,
    SiteAudit,
    OnPage,
    KeywordResearch,
    Tracking,
    Backlinks,
    Competitors,
    Writing,
    Strategy,
    Logs,
    Brand,
    Local,
    Social,
    AdBuilder,
    Display,
    Search,
    Reports,
    Connect,
    Projects,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Page::Dashboard => "Dashboard",
            Page::Audience => "Audience Analysis",
            Page::SiteAudit => "Site Audit",
            Page::OnPage => "On-Page Checker",
            Page::KeywordResearch => "Keyword Research",
            Page::Tracking => "Position Tracking",
            Page::Backlinks => "Backlink Monitor",
            Page::Competitors => "Competitor Comparison",
            Page::Writing => "Writing Helper",
            Page::Strategy => "Keyword Strategy",
            Page::Logs => "Log File Analyzer",
            Page::Brand => "Brand Monitoring",
            Page::Local => "Local SEO",
            Page::Social => "Social Media",
            Page::AdBuilder => "Ad Builder",
            Page::Display => "Display Ads",
            Page::Reports => "Reports",
            Page::Search => "Google Data",
            Page::Connect => "Connections",
            Page::Projects => "Projects & Settings",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Page::Dashboard => "🏠",
            Page::Audience => "👥",
            Page::SiteAudit => "🔧",
            Page::OnPage => "📄",
            Page::KeywordResearch => "🔍",
            Page::Tracking => "📈",
            Page::Backlinks => "🔗",
            Page::Competitors => "⚖",
            Page::Writing => "✏",
            Page::Strategy => "🧭",
            Page::Logs => "🗒",
            Page::Brand => "📣",
            Page::Local => "📍",
            Page::Social => "💬",
            Page::AdBuilder => "🎯",
            Page::Display => "🖼",
            Page::Reports => "📊",
            Page::Search => "📶",
            Page::Connect => "🔌",
            Page::Projects => "⚙",
        }
    }
    fn from_arg(s: &str) -> Option<Page> {
        Some(match s.to_lowercase().as_str() {
            "dashboard" => Page::Dashboard,
            "audience" | "audience-analysis" | "audience-interests" | "audience-personas" | "audience-overlap" | "personas" => Page::Audience,
            "audit" | "site-audit" => Page::SiteAudit,
            "onpage" | "on-page" => Page::OnPage,
            "keywords" | "keyword-research" => Page::KeywordResearch,
            "tracking" | "positions" => Page::Tracking,
            "backlinks" => Page::Backlinks,
            "competitors" => Page::Competitors,
            "writing" | "write" => Page::Writing,
            "strategy" | "topics" | "clusters" => Page::Strategy,
            "logs" | "log" | "log-files" => Page::Logs,
            "brand" | "mentions" => Page::Brand,
            "local" | "listings" => Page::Local,
            "social" | "social-media" | "posts" => Page::Social,
            "ad-builder" | "adbuilder" | "ppc" => Page::AdBuilder,
            "display" | "display-ads" | "banners" => Page::Display,
            "reports" | "report" => Page::Reports,
            "search" | "google" | "gsc" | "analytics" | "ads" => Page::Search,
            "connect" | "connections" => Page::Connect,
            "projects" | "settings" => Page::Projects,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuditTab {
    Overview,
    Issues,
    Pages,
}

#[derive(Default)]
struct BacklinkJob {
    done: usize,
    total: usize,
    results: Vec<(usize, LinkStatus, String)>,
    finished: bool,
}

/// Work with the Google account, done on a worker thread.
struct GJob {
    label: String,
    result: Arc<Mutex<Option<GResult>>>,
    cancel: Arc<AtomicBool>,
}

enum GResult {
    SignedIn(Result<Account, String>),
    Lists {
        sites: Result<Vec<String>, String>,
        props: Result<Vec<google::GaProperty>, String>,
        ads: Result<Vec<google::AdsAccount>, String>,
    },
    Fetched {
        project: usize,
        search: Option<Result<search::SearchData, String>>,
        analytics: Option<Result<sources::AnalyticsData, String>>,
        ads: Option<Result<sources::AdsData, String>>,
        sheet: Option<Result<google::Sheet, String>>,
    },
    Sheet(usize, Result<google::Sheet, String>),
    Volumes {
        project: usize,
        result: Result<(Vec<(String, google::KeywordMetrics)>, Vec<(String, google::KeywordMetrics)>), String>,
    },
}

#[derive(Default)]
struct CompareJob {
    project: usize,
    current: String,
    done: usize,
    total: usize,
    max_pages: usize,
    /// Pages read so far on the site being crawled now.
    site_progress: Arc<Mutex<audit::CrawlProgress>>,
    results: Vec<(String, AuditReport)>,
    finished: bool,
}

type Slot<T> = Arc<Mutex<Option<T>>>;

/// What the AI writer is working on.
#[derive(Clone, Copy, PartialEq)]
enum AiKind {
    Draft,
    Improve,
    Titles,
    /// Ad text for this ad group.
    Ads(usize),
    /// Display ad text.
    Display,
    /// Social media post for this post index.
    Social(usize),
    /// Buyer persona for this persona index.
    Audience(usize),
    /// A tiny request to see the key works.
    Test,
}

struct AiJob {
    project: usize,
    kind: AiKind,
    slot: Slot<Result<String, String>>,
}

const TONES: [&str; 5] = ["Friendly and helpful", "Professional", "Expert and detailed", "Warm and local", "Short and punchy"];

pub struct SeoApp {
    store: Store,
    page: Page,
    persist: bool,
    dirty: bool,
    status: String,

    // Screenshot mode.
    screenshot: Option<PathBuf>,
    frame: u64,
    shot_requested: bool,
    compact_nav: bool,
    last_report: Option<PathBuf>,
    /// Writing helper: related-word lookup (project, search), and loading an article from a page.
    wr_search: Option<(usize, Search)>,
    wr_url: String,
    wr_job: Option<(usize, Slot<Result<(String, String, String), String>>)>,
    shot: Slot<Arc<egui::ColorImage>>,

    // Site audit.
    crawl: Option<(usize, Crawl)>,
    audit_url: String,
    audit_max: usize,
    audit_tab: AuditTab,
    issue_sev: Option<Severity>,
    open_issue: Option<IssueKind>,
    page_filter: String,
    show_log: bool,

    // On-page.
    op_url: String,
    op_kw: String,
    op_job: Option<Slot<Result<OnPageResult, String>>>,
    op_result: Option<Result<OnPageResult, String>>,

    // Keywords.
    kw_seed: String,
    kw_lang: String,
    kw_search: Option<Search>,
    kw_ideas: Vec<Idea>,
    kw_source: String,
    kw_note: Option<String>,
    kw_group: Option<String>,
    kw_intent: Option<Intent>,
    kw_questions: bool,
    kw_filter: String,
    kw_max_diff: u32,
    kw_selected: HashSet<String>,

    // Tracking.
    tr_kw: String,
    tr_url: String,
    tr_vol: String,
    tr_editing: bool,
    tr_inputs: Vec<String>,
    tr_date: String,

    // Backlinks.
    bl_new: String,
    bl_job: Option<(usize, Arc<Mutex<BacklinkJob>>)>,

    // Competitors.
    cmp_new: String,
    cmp_pages: usize,
    cmp_job: Option<(Arc<Mutex<CompareJob>>, Arc<AtomicBool>)>,

    // Google Search data.
    sc_path: String,
    st_paste: String,
    st_show_all: HashSet<String>,
    st_clear: bool,
    lg_path: String,
    lg_filter: u8,
    kw_by_searches: bool,
    ab_group: usize,
    ab_mix: usize,
    br_run: Option<(usize, mentions::Run)>,
    br_filter: u8,
    br_notes: Vec<String>,
    lc_job: Option<(usize, local::Slot)>,
    // AI writer.
    ai: ai::AiSettings,
    ai_key_input: String,
    ai_tone: usize,
    ai_job: Option<AiJob>,
    wr_undo: Option<(usize, writing::Draft)>,
    ab_undo: Option<(usize, usize, Vec<String>, Vec<String>)>,
    // Automatic checks.
    watch_tick: f64,
    al_show_all: bool,
    // Display ads.
    dp_path: String,
    dp_job: Option<(usize, Slot<(Vec<display::Picture>, Vec<String>)>)>,
    dp_notes: Vec<String>,
    dp_tex: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    dp_undo: Option<(usize, String, Vec<String>, Vec<String>)>,
    // Social media planner.
    sm_selected: usize,
    sm_filter: u8,
    sm_platform: Option<Platform>,
    sm_undo: Option<(usize, usize, String, String)>,
    // Audience analysis.
    au_tab: u8,
    au_persona: usize,
    au_undo: Option<(usize, usize, audience::Persona)>,
    au_scrape_job: Option<(usize, Slot<Result<audience::ScrapedAudience, String>>)>,
    au_dfs_job: Option<(usize, Slot<Result<dataforseo::DfsAudienceReport, String>>)>,
    // DataForSEO connection.
    dfs: DataForSeoSettings,
    dfs_login_input: String,
    dfs_pass_input: String,
    dfs_test_job: Option<Slot<Result<String, String>>>,
    /// Links lost and recovered in the backlink check running now.
    bl_changes: (Vec<String>, Vec<String>),
    sc_filter: String,
    sc_pages_tab: bool,
    sc_sort: u8,
    sc_rows: usize,
    sc_found: Option<Vec<PathBuf>>,
    gd_tab: u8,
    gd_rows: usize,

    // Google connections.
    google: Account,
    g_services: google::Services,
    g_sites: Vec<String>,
    g_props: Vec<google::GaProperty>,
    g_ads: Vec<google::AdsAccount>,
    g_list_notes: Vec<String>,
    g_days: u32,
    g_job: Option<GJob>,
    g_sheet_tab: usize,
    g_show_setup: bool,

    // Projects.
    new_name: String,
    new_domain: String,
    confirm_delete: Option<usize>,
    delete_now: Option<usize>,
}

impl SeoApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, start_page: Option<String>) -> Self {
        Self::create(&cc.egui_ctx, screenshot, start_page)
    }

    /// The app on any egui context (the window's, or an off-screen one for pictures).
    pub fn create(ctx: &egui::Context, screenshot: Option<PathBuf>, start_page: Option<String>) -> Self {
        setup_style(ctx);
        let persist = screenshot.is_none();
        let store = if persist { Store::load() } else { Store::sample() };
        let domain = store.project().map(|p| p.domain.clone()).unwrap_or_default();
        let sample = store.project().map(|p| p.sample).unwrap_or(false);
        SeoApp {
            page: start_page.as_deref().and_then(Page::from_arg).unwrap_or(Page::Dashboard),
            persist,
            dirty: false,
            status: String::new(),
            screenshot,
            frame: 0,
            shot_requested: false,
            compact_nav: false,
            last_report: None,
            wr_search: None,
            wr_url: String::new(),
            wr_job: None,
            shot: Arc::new(Mutex::new(None)),
            crawl: None,
            audit_url: domain.clone(),
            audit_max: 100,
            audit_tab: AuditTab::Overview,
            issue_sev: None,
            open_issue: None,
            page_filter: String::new(),
            show_log: false,
            op_url: String::new(),
            op_kw: String::new(),
            op_job: None,
            op_result: None,
            kw_seed: if sample { "sourdough bread".into() } else { String::new() },
            kw_lang: "en".into(),
            kw_search: None,
            kw_ideas: if sample { keywords::sample_ideas() } else { Vec::new() },
            kw_source: if sample { "Sample ideas (search to get live suggestions)".into() } else { String::new() },
            kw_note: None,
            kw_group: None,
            kw_intent: None,
            kw_questions: false,
            kw_filter: String::new(),
            kw_max_diff: 100,
            kw_selected: HashSet::new(),
            tr_kw: String::new(),
            tr_url: String::new(),
            tr_vol: String::new(),
            tr_editing: false,
            tr_inputs: Vec::new(),
            tr_date: model::today(),
            bl_new: String::new(),
            bl_job: None,
            cmp_new: String::new(),
            cmp_pages: 30,
            cmp_job: None,
            sc_path: String::new(),
            st_paste: String::new(),
            st_show_all: HashSet::new(),
            st_clear: false,
            lg_path: String::new(),
            lg_filter: 0,
            kw_by_searches: false,
            ab_group: 0,
            ab_mix: 0,
            br_run: None,
            br_filter: 0,
            br_notes: Vec::new(),
            lc_job: None,
            ai: if persist { ai::AiSettings::load() } else { ai::AiSettings::default() },
            ai_key_input: String::new(),
            ai_tone: 0,
            ai_job: None,
            wr_undo: None,
            ab_undo: None,
            watch_tick: 0.0,
            al_show_all: false,
            dp_path: String::new(),
            dp_job: None,
            dp_notes: Vec::new(),
            dp_tex: std::collections::HashMap::new(),
            dp_undo: None,
            sm_selected: 0,
            sm_filter: 0,
            sm_platform: None,
            sm_undo: None,
            au_tab: match start_page.as_deref() {
                Some("audience-interests") => 1,
                Some("audience-personas") | Some("personas") => 2,
                Some("audience-overlap") => 3,
                _ => 0,
            },
            au_persona: 0,
            au_undo: None,
            au_scrape_job: None,
            au_dfs_job: None,
            dfs: if persist { DataForSeoSettings::load() } else { DataForSeoSettings::default() },
            dfs_login_input: String::new(),
            dfs_pass_input: String::new(),
            dfs_test_job: None,
            bl_changes: (Vec::new(), Vec::new()),
            sc_filter: String::new(),
            sc_pages_tab: false,
            sc_sort: 0,
            sc_rows: 25,
            sc_found: None,
            gd_tab: match start_page.as_deref() {
                Some("analytics") => 1,
                Some("ads") => 2,
                _ => 0,
            },
            gd_rows: 25,
            google: if persist { Account::load() } else { Account::default() },
            g_services: google::Services { search: true, analytics: true, ads: true, sheets: true },
            g_sites: Vec::new(),
            g_props: Vec::new(),
            g_ads: Vec::new(),
            g_list_notes: Vec::new(),
            g_days: 90,
            g_job: None,
            g_sheet_tab: 0,
            g_show_setup: false,
            new_name: String::new(),
            new_domain: String::new(),
            confirm_delete: None,
            delete_now: None,
            store,
        }
    }

    fn idx(&self) -> usize {
        self.store.selected.min(self.store.projects.len().saturating_sub(1))
    }

    fn project(&self) -> Option<&Project> {
        self.store.projects.get(self.idx())
    }

    fn ua(&self) -> String {
        self.store.user_agent.clone()
    }

    fn select_project(&mut self, i: usize) {
        self.store.selected = i;
        self.audit_url = self.store.projects.get(i).map(|p| p.domain.clone()).unwrap_or_default();
        self.tr_editing = false;
        self.open_issue = None;
        self.op_url.clear();
        self.dirty = true;
    }

    // -----------------------------------------------------------------------------------------
    // Background work

    fn poll_jobs(&mut self) {
        // Brand monitoring.
        let found = self.br_run.as_ref().and_then(|(pi, r)| r.state.lock().unwrap().result.take().map(|x| (*pi, x)));
        if let Some((pi, r)) = found {
            self.br_run = None;
            match r {
                Ok((new, notes)) => {
                    if let Some(p) = self.store.projects.get_mut(pi) {
                        let n = new.len();
                        let today = model::today();
                        watch::push(&mut p.alerts, watch::mention_changes(&new, &today));
                        let mut all = new;
                        all.extend(std::mem::take(&mut p.brand.mentions));
                        all.sort_by(|a, b| b.date.cmp(&a.date));
                        all.truncate(1000);
                        p.brand.mentions = all;
                        p.brand.last_run = model::today();
                        self.status = format!("Found {n} new mentions");
                        self.dirty = true;
                    }
                    self.br_notes = notes;
                }
                Err(e) => self.status = e,
            }
        }
        // Local SEO check.
        let checked = self.lc_job.as_ref().and_then(|(pi, s)| s.lock().unwrap().take().map(|c| (*pi, c)));
        if let Some((pi, c)) = checked {
            self.lc_job = None;
            if let Some(p) = self.store.projects.get_mut(pi) {
                self.status = format!("Local check finished: score {}", c.score);
                p.business.last_check = Some(c);
                self.dirty = true;
            }
        }
        // Pictures for display ads.
        let pics = self.dp_job.as_ref().and_then(|(pi, s)| s.lock().unwrap().take().map(|r| (*pi, r)));
        if let Some((pi, (found, notes))) = pics {
            self.dp_job = None;
            self.add_pictures(pi, found);
            self.dp_notes = notes;
        }
        // DataForSEO connection test.
        let dfs_test = self.dfs_test_job.as_ref().and_then(|s| s.lock().unwrap().take());
        if let Some(r) = dfs_test {
            self.dfs_test_job = None;
            self.status = match r {
                Ok(msg) | Err(msg) => msg,
            };
        }
        // Audience website scrape.
        let au_sc = self.au_scrape_job.as_ref().and_then(|(pi, s)| s.lock().unwrap().take().map(|r| (*pi, r)));
        if let Some((pi, r)) = au_sc {
            self.au_scrape_job = None;
            match r {
                Ok(scraped) => {
                    self.status = format!("Scraped {} pages on {} — audience profile updated", scraped.pages_read, scraped.domain);
                    if let Some(p) = self.store.projects.get_mut(pi) {
                        p.audience.scraped = Some(scraped);
                        self.dirty = true;
                    }
                }
                Err(e) => self.status = e,
            }
        }
        // DataForSEO audience lookup.
        let au_dfs = self.au_dfs_job.as_ref().and_then(|(pi, s)| s.lock().unwrap().take().map(|r| (*pi, r)));
        if let Some((pi, r)) = au_dfs {
            self.au_dfs_job = None;
            match r {
                Ok(rep) => {
                    self.status = format!(
                        "Pulled DataForSEO audience for {} ({} ranked keywords, {} competing sites)",
                        rep.target,
                        rep.top_keywords.len(),
                        rep.competitors.len()
                    );
                    if let Some(p) = self.store.projects.get_mut(pi) {
                        p.audience.dataforseo = Some(rep);
                        self.dirty = true;
                    }
                }
                Err(e) => self.status = e,
            }
        }
        // AI writer.
        let written = self.ai_job.as_ref().and_then(|j| j.slot.lock().unwrap().take().map(|r| (j.project, j.kind, r)));
        if let Some((pi, kind, r)) = written {
            self.ai_job = None;
            match r {
                Err(e) => self.status = e,
                Ok(text) => self.apply_ai(pi, kind, &text),
            }
        }
        // Google account work.
        let done = self.g_job.as_ref().and_then(|j| j.result.lock().unwrap().take());
        if let Some(r) = done {
            self.g_job = None;
            self.apply_google(r);
        }
        // Site audit.
        if let Some((pi, crawl)) = &self.crawl {
            if crawl.finished() {
                let pi = *pi;
                let report = crawl.progress.lock().unwrap().report.take();
                if let (Some(report), Some(p)) = (report, self.store.projects.get_mut(pi)) {
                    self.status = format!("Audit finished: {} pages, health {}%", report.pages.len(), report.health);
                    if let Some(old) = &p.last_audit {
                        watch::push(&mut p.alerts, watch::audit_changes(old, &report, &model::today()));
                    }
                    p.audit_history.retain(|(d, _)| d != &report.date);
                    p.audit_history.push((report.date.clone(), report.health));
                    p.last_audit = Some(report);
                    self.dirty = true;
                }
                self.crawl = None;
            }
        }
        // On-page.
        if let Some(job) = &self.op_job {
            let r = job.lock().unwrap().take();
            if let Some(r) = r {
                self.op_result = Some(r);
                self.op_job = None;
            }
        }
        // Keywords.
        if let Some(s) = &self.kw_search {
            let mut st = s.state.lock().unwrap();
            if let Some(ideas) = st.ideas.take() {
                self.kw_ideas = ideas;
                self.kw_source = st.source.clone();
                self.kw_note = st.note.take();
                self.kw_group = None;
                self.kw_selected.clear();
                drop(st);
                self.kw_search = None;
            }
        }
        // Backlinks.
        if let Some((pi, job)) = &self.bl_job {
            let pi = *pi;
            let mut j = job.lock().unwrap();
            let today = model::today();
            if let Some(p) = self.store.projects.get_mut(pi) {
                for (i, st, anchor) in j.results.drain(..) {
                    if let Some(b) = p.backlinks.get_mut(i) {
                        let was_up = matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow);
                        let now_up = matches!(st, LinkStatus::Live | LinkStatus::NoFollow);
                        if was_up && st == LinkStatus::Lost {
                            self.bl_changes.0.push(b.source_url.clone());
                        } else if b.status == LinkStatus::Lost && now_up {
                            self.bl_changes.1.push(b.source_url.clone());
                        }
                        if matches!(st, LinkStatus::Live | LinkStatus::NoFollow) && b.first_seen.is_empty() {
                            b.first_seen = today.clone();
                        }
                        if !anchor.is_empty() {
                            b.anchor = anchor;
                        }
                        b.status = st;
                        b.last_checked = today.clone();
                        self.dirty = true;
                    }
                }
            }
            if j.finished {
                self.status = format!("Checked {} backlinks", j.total);
                drop(j);
                self.bl_job = None;
                let (lost, back) = std::mem::take(&mut self.bl_changes);
                if let Some(p) = self.store.projects.get_mut(pi) {
                    watch::push(&mut p.alerts, watch::link_changes(&lost, &back, &model::today()));
                }
            }
        }
        // Writing helper.
        if let Some((pi, s)) = &self.wr_search {
            let pi = *pi;
            let ideas = s.state.lock().unwrap().ideas.take();
            if let Some(ideas) = ideas {
                self.wr_search = None;
                if let Some(p) = self.store.projects.get_mut(pi) {
                    let list: Vec<String> = ideas.iter().map(|i| i.keyword.clone()).collect();
                    let related = writing::related_from_ideas(&p.draft.keyword, &list);
                    self.status = if related.is_empty() { "No related words found for that keyword".into() } else { format!("Found {} related words", related.len()) };
                    p.draft.related = related;
                    self.dirty = true;
                }
            }
        }
        if let Some((pi, slot)) = &self.wr_job {
            let pi = *pi;
            let r = slot.lock().unwrap().take();
            if let Some(r) = r {
                self.wr_job = None;
                match r {
                    Ok((title, meta, body)) => {
                        if let Some(p) = self.store.projects.get_mut(pi) {
                            let words = body.split_whitespace().count();
                            p.draft.title = title;
                            p.draft.meta = meta;
                            p.draft.body = body;
                            self.dirty = true;
                            self.status = format!("Loaded the article ({words} words)");
                        }
                    }
                    Err(e) => self.status = e,
                }
            }
        }
        // Competitors.
        if let Some((job, _)) = &self.cmp_job {
            let mut j = job.lock().unwrap();
            if j.finished {
                let results = std::mem::take(&mut j.results);
                let pi = j.project;
                drop(j);
                self.cmp_job = None;
                let blocked = results.iter().filter(|(_, r)| r.site_problem().is_some()).count();
                self.status = if results.is_empty() {
                    "Comparison stopped".into()
                } else if blocked > 0 {
                    format!("Comparison finished — {blocked} site(s) couldn't be read")
                } else {
                    "Comparison finished".into()
                };
                if let (false, Some(p)) = (results.is_empty(), self.store.projects.get_mut(pi)) {
                    p.comparison = results;
                    p.comparison_date = model::today();
                    self.dirty = true;
                }
            }
        }
    }

    fn save_if_needed(&mut self) {
        if self.dirty && self.persist {
            if let Err(e) = self.store.save() {
                self.status = format!("Could not save: {e}");
            }
        }
        self.dirty = false;
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        ctx.request_repaint();
        if self.frame >= 120 && !self.shot_requested {
            self.shot_requested = true;
            let slot = self.shot.clone();
            let c = ctx.clone();
            ctx.request_screenshot(move |img| {
                *slot.lock().unwrap() = Some(img);
                c.request_repaint();
            });
        }
        let taken = self.shot.lock().unwrap().take();
        if let Some(img) = taken {
            let [w, h] = img.resolution();
            let mut bytes = Vec::with_capacity(w * h * 4);
            for p in img.pixels() {
                bytes.extend_from_slice(&[p.r(), p.g(), p.b(), 255]);
            }
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                Some(buf) => {
                    if let Err(e) = buf.save(&path) {
                        eprintln!("could not save screenshot: {e}");
                    }
                }
                None => eprintln!("screenshot had an unexpected size"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.frame > 2000 {
            eprintln!("screenshot never arrived");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Shell

    /// The slim sidebar for narrow windows: icons only, names on hover.
    fn sidebar_compact(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 15.0, ACCENT);
            ui.painter().circle_stroke(r.center() + Vec2::new(2.0, -2.0), 6.5, Stroke::new(2.6, Color32::WHITE));
            ui.painter().line_segment([r.center() + Vec2::new(-8.0, 8.0), r.center() + Vec2::new(-2.5, 2.5)], Stroke::new(3.0, Color32::WHITE));
            ui.add_space(14.0);
            // The current project as a lettered badge; click to switch or add projects.
            let (name, domain) = self.project().map(|p| (p.name.clone(), p.domain.clone())).unwrap_or(("No project".into(), String::new()));
            let letter = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or("?".into());
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::same(8), NAVY_2);
            ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(16.0), Color32::WHITE);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{name}\n{domain}\nClick to switch or add projects")).clicked() {
                self.page = Page::Projects;
            }
        });
        ui.add_space(12.0);
        for p in [Page::Dashboard, Page::Search, Page::Audience, Page::SiteAudit, Page::OnPage, Page::Logs, Page::KeywordResearch, Page::Strategy, Page::Tracking, Page::Writing, Page::Backlinks, Page::Competitors, Page::Local, Page::Brand, Page::Social, Page::AdBuilder, Page::Display, Page::Reports, Page::Connect, Page::Projects] {
            if matches!(p, Page::SiteAudit | Page::KeywordResearch | Page::Backlinks | Page::Projects) {
                ui.add_space(6.0);
                let y = ui.cursor().top();
                ui.painter().hline(ui.max_rect().x_range().shrink(8.0), y, Stroke::new(1.0, NAVY_2));
                ui.add_space(6.0);
            }
            self.nav_item(ui, p);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        if self.compact_nav {
            return self.sidebar_compact(ui);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 15.0, ACCENT);
            ui.painter().circle_stroke(r.center() + Vec2::new(2.0, -2.0), 6.5, Stroke::new(2.6, Color32::WHITE));
            ui.painter().line_segment([r.center() + Vec2::new(-8.0, 8.0), r.center() + Vec2::new(-2.5, 2.5)], Stroke::new(3.0, Color32::WHITE));
            ui.add_space(4.0);
            ui.label(RichText::new("SEO Studio").size(19.0).strong().color(Color32::WHITE));
        });
        ui.add_space(14.0);

        // Project picker.
        ui.label(RichText::new("PROJECT").size(10.5).color(Color32::from_rgb(140, 146, 180)));
        ui.add_space(2.0);
        let names: Vec<(String, String)> = self.store.projects.iter().map(|p| (p.name.clone(), p.domain.clone())).collect();
        let current = self.idx();
        let mut pick: Option<usize> = None;
        let mut go_projects = false;
        egui::Frame::new().fill(NAVY_2).corner_radius(CornerRadius::same(8)).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (name, domain) = names.get(current).cloned().unwrap_or(("No project".into(), String::new()));
            ui.label(RichText::new(shorten(&name, 26)).color(Color32::WHITE).strong());
            ui.label(RichText::new(shorten(&domain, 30)).color(Color32::from_rgb(150, 156, 190)).size(12.0));
            if names.len() > 1 {
                ui.add_space(4.0);
                for (i, (n, _)) in names.iter().enumerate() {
                    if i != current && ui.link(RichText::new(format!("↪ {}", shorten(n, 24))).color(Color32::from_rgb(170, 176, 210)).size(12.0)).clicked() {
                        pick = Some(i);
                    }
                }
            }
            if ui.link(RichText::new("+ New project").color(Color32::from_rgb(140, 220, 205)).size(12.0)).clicked() {
                go_projects = true;
            }
        });
        if let Some(i) = pick {
            self.select_project(i);
        }
        if go_projects {
            self.page = Page::Projects;
        }
        ui.add_space(14.0);

        let groups: [(&str, &[Page]); 7] = [
            ("OVERVIEW", &[Page::Dashboard, Page::Search, Page::Audience]),
            ("SITE HEALTH", &[Page::SiteAudit, Page::OnPage, Page::Logs]),
            ("KEYWORDS & CONTENT", &[Page::KeywordResearch, Page::Strategy, Page::Tracking, Page::Writing]),
            ("LINKS & RIVALS", &[Page::Backlinks, Page::Competitors]),
            ("LOCAL & BRAND", &[Page::Local, Page::Brand, Page::Social]),
            ("ADVERTISING", &[Page::AdBuilder, Page::Display]),
            ("REPORTS", &[Page::Reports]),
        ];
        for (title, pages) in groups {
            ui.label(RichText::new(title).size(10.5).color(Color32::from_rgb(140, 146, 180)));
            ui.add_space(2.0);
            for p in pages {
                self.nav_item(ui, *p);
            }
            ui.add_space(10.0);
        }
        ui.label(RichText::new("SETUP").size(10.5).color(Color32::from_rgb(140, 146, 180)));
        ui.add_space(2.0);
        self.nav_item(ui, Page::Connect);
        self.nav_item(ui, Page::Projects);
        ui.add_space(10.0);
        ui.label(RichText::new("Your data stays on this computer").size(10.5).color(Color32::from_rgb(120, 126, 160)));
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page) {
        let selected = self.page == page;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, CornerRadius::same(7), NAVY_2);
            painter.rect_filled(egui::Rect::from_min_size(rect.min + Vec2::new(0.0, 7.0), Vec2::new(3.0, 20.0)), CornerRadius::same(2), ACCENT);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgb(30, 34, 62));
        }
        let color = if selected { Color32::WHITE } else { Color32::from_rgb(196, 200, 222) };
        if self.compact_nav {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, page.icon(), egui::FontId::proportional(17.0), if selected { ACCENT } else { color });
        } else {
            painter.text(rect.left_center() + Vec2::new(14.0, 0.0), egui::Align2::LEFT_CENTER, page.icon(), egui::FontId::proportional(14.0), if selected { ACCENT } else { color });
            painter.text(rect.left_center() + Vec2::new(40.0, 0.0), egui::Align2::LEFT_CENTER, if page == Page::Competitors { "Competitors" } else { page.title() }, egui::FontId::proportional(14.0), color);
        }
        let resp = if self.compact_nav { resp.on_hover_text(page.title()) } else { resp };
        let busy = match page {
            Page::SiteAudit => self.crawl.is_some(),
            Page::KeywordResearch => self.kw_search.is_some(),
            Page::Backlinks => self.bl_job.is_some(),
            Page::Competitors => self.cmp_job.is_some(),
            Page::Connect | Page::Search => self.g_job.is_some() || self.dfs_test_job.is_some(),
            Page::Audience => self.au_scrape_job.is_some() || self.au_dfs_job.is_some(),
            Page::OnPage => self.op_job.is_some(),
            Page::Brand => self.br_run.is_some(),
            Page::Local => self.lc_job.is_some(),
            Page::Writing => self.wr_search.is_some() || self.wr_job.is_some(),
            Page::Display => self.dp_job.is_some(),
            _ => false,
        };
        if busy {
            painter.circle_filled(rect.right_center() - Vec2::new(14.0, 0.0), 4.0, ORANGE);
        }
        let clicked = resp.clicked();
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if clicked {
            self.page = page;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.set_height(40.0);
            ui.label(RichText::new(self.page.title()).size(21.0).strong().color(TEXT));
            if let Some(p) = self.project() {
                ui.add_space(8.0);
                pill(ui, &p.domain, ACCENT_2);
                if p.sample {
                    pill(ui, "demo data", ORANGE);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.status.is_empty() {
                    ui.label(muted(self.status.clone()));
                }
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Dashboard

    /// "What changed": alerts from the automatic checks, and their settings.
    fn dashboard_alerts(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        if idx >= self.store.projects.len() {
            return;
        }
        let mut goto: Option<Page> = None;
        let mut read_all = false;
        let mut clear = false;
        let unseen = self.store.projects[idx].alerts.iter().filter(|a| !a.seen).count();
        let title = if unseen > 0 { format!("🔔 What changed · {unseen} new") } else { "🔔 What changed".to_string() };
        card(ui, &title, 0.0, |ui| {
            let p = &mut self.store.projects[idx];
            let sample = p.sample;
            if p.alerts.is_empty() {
                ui.label(muted(if p.auto.on {
                    "Nothing to report yet. Changes found by the automatic checks (and by checks you run yourself) appear here."
                } else {
                    "Turn on automatic checks below and SEO Studio re-runs your audit, backlink check, brand search and Google data on its own, then tells you here what changed."
                }));
            } else {
                let show = if self.al_show_all { p.alerts.len() } else { unseen.max(3).min(p.alerts.len()) };
                for a in p.alerts.iter().take(show) {
                    ui.horizontal(|ui| {
                        let (icon, col) = match a.level {
                            watch::AlertLevel::Good => ("▲", GREEN),
                            watch::AlertLevel::Info => ("●", BLUE),
                            watch::AlertLevel::Warning => ("!", ORANGE),
                            watch::AlertLevel::Problem => ("✘", RED),
                        };
                        ui.add_sized([16.0, 18.0], egui::Label::new(RichText::new(icon).strong().color(col)));
                        ui.label(RichText::new(search::nice_date(&a.date)).size(12.0).color(MUTED));
                        let text = RichText::new(&a.text).color(TEXT);
                        ui.add(egui::Label::new(if a.seen { text } else { text.strong() }).wrap());
                        if let Some(pg) = Page::from_arg(&a.page) {
                            if ui.small_button("Open →").clicked() {
                                goto = Some(pg);
                            }
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    if unseen > 0 && ui.small_button("✔ Mark all as read").clicked() {
                        read_all = true;
                    }
                    if p.alerts.len() > 3 {
                        let label = if self.al_show_all { "Show fewer".to_string() } else { format!("Show all ({})", p.alerts.len()) };
                        if ui.small_button(label).clicked() {
                            self.al_show_all = !self.al_show_all;
                        }
                    }
                    if ui.small_button("Clear").clicked() {
                        clear = true;
                    }
                });
            }
            ui.add_space(4.0);
            let a = &mut p.auto;
            egui::CollapsingHeader::new(RichText::new(if a.on { "Automatic checks: on" } else { "Automatic checks: off" }).strong()).id_salt(("auto_checks", idx)).default_open(!a.on && p.alerts.is_empty()).show(ui, |ui| {
                self.dirty |= ui.checkbox(&mut a.on, "Run checks on their own").changed();
                ui.add_enabled_ui(a.on, |ui| {
                    egui::Grid::new(("auto_grid", idx)).num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                        let rows: [(&str, &mut u32, &str); 4] = [
                            ("Site audit", &mut a.audit_days, &a.last_audit),
                            ("Backlink check", &mut a.links_days, &a.last_links),
                            ("Brand mentions", &mut a.mentions_days, &a.last_mentions),
                            ("Google data", &mut a.google_days, &a.last_google),
                        ];
                        for (name, days, last) in rows {
                            ui.label(name);
                            egui::ComboBox::from_id_salt((name, idx)).selected_text(watch::every_label(*days)).show_ui(ui, |ui| {
                                for (d, l) in watch::EVERY {
                                    self.dirty |= ui.selectable_value(days, d, l).changed();
                                }
                            });
                            ui.label(muted(if last.is_empty() { "not run yet".to_string() } else { format!("last {}", search::nice_date(last)) }));
                            ui.end_row();
                        }
                    });
                });
                ui.label(muted(if sample {
                    "The demo project is never checked; these alerts are made up. Turn this on in your own projects."
                } else {
                    "Checks run while SEO Studio is open (it looks once a minute for one that's due), one at a time. Google data needs a connected account; brand mentions need names to watch."
                }));
            });
        });
        ui.add_space(8.0);
        if read_all {
            for a in &mut self.store.projects[idx].alerts {
                a.seen = true;
            }
            self.dirty = true;
        }
        if clear {
            self.store.projects[idx].alerts.clear();
            self.dirty = true;
        }
        if let Some(g) = goto {
            self.page = g;
        }
    }

    fn page_dashboard(&mut self, ui: &mut egui::Ui) {
        self.dashboard_alerts(ui);
        let Some(p) = self.project() else {
            ui.label("Create a project to get started.");
            return;
        };
        let mut goto: Option<Page> = None;
        let report = p.last_audit.as_ref();
        let stats = TrackStats::of(p);
        let live = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).count();
        let lost = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Lost | LinkStatus::PageError)).count();
        let ref_domains: HashSet<String> = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).map(|b| b.referring_domain()).collect();

        let nc = ncols(ui, 4, 230.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Site Health", 150.0, |ui| {
                if let Some(r) = report {
                    ui.horizontal(|ui| {
                        gauge(ui, r.health, 120.0, "");
                        ui.vertical(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("{}", r.pages.len())).size(20.0).strong());
                            ui.label(muted("pages crawled"));
                            ui.label(muted(format!("Audited {}", r.date)));
                        });
                    });
                } else {
                    ui.label(muted("No audit yet."));
                    if ui.link("Run a site audit →").clicked() {
                        goto = Some(Page::SiteAudit);
                    }
                }
            });
            card(&mut c[1 % nc], "Visibility", 150.0, |ui| {
                ui.label(RichText::new(format!("{:.1}%", stats.visibility)).size(30.0).strong().color(ACCENT));
                delta_label(ui, stats.visibility - stats.prev_visibility, "%", false);
                ui.add_space(4.0);
                ui.label(muted(format!("Est. traffic {} visits/mo", fmt_num(stats.traffic as u64))));
            });
            card(&mut c[2 % nc], "Tracked keywords", 150.0, |ui| {
                ui.label(RichText::new(format!("{}", stats.total)).size(30.0).strong().color(TEXT));
                ui.horizontal(|ui| {
                    pill(ui, &format!("Top 3: {}", stats.top3), GREEN);
                    pill(ui, &format!("Top 10: {}", stats.top10), BLUE);
                });
                ui.label(muted(format!("Avg. position {}", if stats.avg_pos > 0.0 { format!("{:.1}", stats.avg_pos) } else { "–".into() })));
            });
            card(&mut c[3 % nc], "Backlinks", 150.0, |ui| {
                ui.label(RichText::new(format!("{}", p.backlinks.len())).size(30.0).strong().color(TEXT));
                ui.horizontal(|ui| {
                    pill(ui, &format!("Live {live}"), GREEN);
                    pill(ui, &format!("Lost {lost}"), RED);
                });
                ui.label(muted(format!("{} referring domains", ref_domains.len())));
            });
        });
        ui.add_space(8.0);

        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Site health over time", 230.0, |ui| {
                let pts: Vec<(String, f32)> = p.audit_history.iter().map(|(d, h)| (d.clone(), *h as f32)).collect();
                line_chart(ui, &pts, 180.0, ACCENT, false, "%");
            });
            card(&mut c[1 % nc], "Search visibility over time", 230.0, |ui| {
                line_chart(ui, &stats.visibility_trend, 180.0, ACCENT_2, false, "%");
            });
        });
        ui.add_space(8.0);

        let nc = ncols(ui, 3, 280.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Top site issues", 250.0, |ui| {
                if let Some(r) = report {
                    ui.horizontal(|ui| {
                        big_number(ui, &r.count(Severity::Error).to_string(), "Errors", RED);
                        ui.add_space(14.0);
                        big_number(ui, &r.count(Severity::Warning).to_string(), "Warnings", ORANGE);
                        ui.add_space(14.0);
                        big_number(ui, &r.count(Severity::Notice).to_string(), "Notices", BLUE);
                    });
                    ui.add_space(6.0);
                    for (k, pages) in r.grouped().into_iter().filter(|(k, _)| k.severity() != Severity::Notice).take(5) {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 4.0, severity_color(k.severity()));
                            if ui.link(RichText::new(shorten(k.title(), 40)).color(TEXT)).clicked() {
                                goto = Some(Page::SiteAudit);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(muted(pages.len().to_string())));
                        });
                    }
                } else {
                    ui.label(muted("Run a site audit to see issues here."));
                }
            });
            card(&mut c[1 % nc], "Keyword movers", 250.0, |ui| {
                let mut movers: Vec<(&TrackedKeyword, i64)> = p
                    .keywords
                    .iter()
                    .filter_map(|k| {
                        let cur = k.current().unwrap_or(101) as i64;
                        let prev = k.previous().unwrap_or(101) as i64;
                        (k.history.len() > 1 && cur != prev).then_some((k, prev - cur))
                    })
                    .collect();
                movers.sort_by_key(|m| -m.1.abs());
                if movers.is_empty() {
                    ui.label(muted("Record positions on two dates to see changes."));
                }
                for (k, d) in movers.into_iter().take(6) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(shorten(&k.keyword, 30)).color(TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            delta_label(ui, d as f32, "", true);
                            ui.label(muted(k.current().map(|c| c.to_string()).unwrap_or("–".into())));
                        });
                    });
                }
            });
            card(&mut c[2 % nc], "Ranking distribution", 250.0, |ui| {
                bar_chart(ui, &stats.distribution(), 190.0);
            });
        });
        ui.add_space(8.0);
        let mut make_report = false;
        card(ui, "Reports", 0.0, |ui| {
            ui.label("Save this project's site health, issues to fix, rankings, backlinks and competitors as a PDF to print or send to someone.");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "📄 Save PDF report").clicked() {
                    make_report = true;
                }
                if ui.button("Choose what's in it…").clicked() {
                    goto = Some(Page::Reports);
                }
                if let Some(path) = self.last_report.clone() {
                    if ui.button("Open last report").clicked() {
                        crate::report::open_file(&path);
                    }
                }
            });
        });
        if make_report {
            let idx = self.idx();
            self.save_report(idx, "pdf");
        }
        ui.add_space(8.0);
        card(ui, "Quick start", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (label, page) in [
                    ("🔧 Audit my site", Page::SiteAudit),
                    ("📄 Check one page for a keyword", Page::OnPage),
                    ("🔍 Find keyword ideas", Page::KeywordResearch),
                    ("📈 Update my rankings", Page::Tracking),
                    ("🔗 Check my backlinks", Page::Backlinks),
                    ("⚖ Compare with competitors", Page::Competitors),
                    ("✏ Write an article", Page::Writing),
                ] {
                    if ui.button(label).clicked() {
                        goto = Some(page);
                    }
                }
            });
        });
        if let Some(g) = goto {
            self.page = g;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Site audit

    fn page_audit(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let ua = self.ua();
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new(RichText::new("Website").strong()).extend());
                ui.add(egui::TextEdit::singleline(&mut self.audit_url).hint_text("example.com").desired_width(fitw(ui, 320.0)));
                ui.add(egui::Label::new("Page limit").extend());
                ui.add(egui::DragValue::new(&mut self.audit_max).range(5..=5000).speed(5));
                if let Some((_, c)) = &self.crawl {
                    if ui.button("⏹ Stop").clicked() {
                        c.cancel.store(true, Ordering::Relaxed);
                    }
                } else if primary_button(ui, "Start audit").clicked() {
                    match audit::start_crawl(&self.audit_url, self.audit_max, &ua, ui.ctx().clone()) {
                        Ok(c) => {
                            self.crawl = Some((idx, c));
                            self.status = "Auditing…".into();
                        }
                        Err(e) => self.status = e,
                    }
                }
            });
            ui.label(muted("Crawls the site like a search engine would (following links, respecting robots.txt) and checks each page for 28 common SEO problems."));
            if let Some((_, c)) = &self.crawl {
                let pr = c.progress.lock().unwrap();
                ui.add_space(6.0);
                let frac = pr.done as f32 / c.max_pages.max(1) as f32;
                ui.add(egui::ProgressBar::new(frac.min(1.0)).text(format!("{} pages checked · {} waiting", pr.done, pr.queued)).fill(ACCENT));
                ui.label(muted(shorten(&pr.current, 110)));
                ui.toggle_value(&mut self.show_log, "Show activity");
                if self.show_log {
                    egui::ScrollArea::vertical().max_height(140.0).stick_to_bottom(true).show(ui, |ui| {
                        for l in &pr.log {
                            ui.label(RichText::new(l).monospace().size(11.5));
                        }
                    });
                }
            }
        });
        ui.add_space(8.0);

        let Some(report) = self.store.projects.get(idx).and_then(|p| p.last_audit.clone()) else {
            card(ui, "No audit yet", 120.0, |ui| {
                ui.label("Enter your website above and press Start audit. A small site takes under a minute.");
            });
            return;
        };

        ui.horizontal_wrapped(|ui| {
            for (t, label) in [(AuditTab::Overview, "Overview"), (AuditTab::Issues, "Issues"), (AuditTab::Pages, "Crawled pages")] {
                if ui.add(egui::Button::selectable(self.audit_tab == t, RichText::new(label).size(14.0))).clicked() {
                    self.audit_tab = t;
                }
            }
            ui.separator();
            if ui.button("⬇ Export pages (CSV)").clicked() {
                self.status = export_audit(&report);
            }
        });
        ui.label(muted(format!("Last audit: {} · {}{}", report.start_url, report.date, if report.stopped_early { " · stopped at the page limit" } else { "" })));
        ui.add_space(6.0);
        match self.audit_tab {
            AuditTab::Overview => self.audit_overview(ui, &report),
            AuditTab::Issues => self.audit_issues(ui, &report),
            AuditTab::Pages => self.audit_pages(ui, &report),
        }
    }

    fn audit_overview(&mut self, ui: &mut egui::Ui, r: &AuditReport) {
        let [ok, redir, broken, failed] = r.status_breakdown();
        let mut go_issue: Option<IssueKind> = None;
        let nc = ncols(ui, 3, 280.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Site Health", 190.0, |ui| {
                ui.vertical_centered(|ui| gauge(ui, r.health, 170.0, "health score"));
            });
            card(&mut c[1 % nc], "Crawled pages", 190.0, |ui| {
                ui.label(RichText::new(r.pages.len().to_string()).size(30.0).strong());
                stacked_bar(ui, &[(ok as f32, GREEN), (redir as f32, BLUE), (broken as f32, RED), (failed as f32, MUTED)], 10.0);
                ui.add_space(4.0);
                for (n, l, col) in [(ok, "Healthy", GREEN), (redir, "Redirected", BLUE), (broken, "Broken", RED), (failed, "Unreachable", MUTED)] {
                    ui.horizontal(|ui| {
                        let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 4.0, col);
                        ui.label(l);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(n.to_string()));
                    });
                }
            });
            card(&mut c[2 % nc], "Problems found", 190.0, |ui| {
                ui.horizontal(|ui| {
                    big_number(ui, &r.count(Severity::Error).to_string(), "Errors", RED);
                    ui.add_space(18.0);
                    big_number(ui, &r.count(Severity::Warning).to_string(), "Warnings", ORANGE);
                    ui.add_space(18.0);
                    big_number(ui, &r.count(Severity::Notice).to_string(), "Notices", BLUE);
                });
                ui.add_space(8.0);
                let tick = |ok: bool| if ok { RichText::new("✔").color(GREEN) } else { RichText::new("✖").color(RED) };
                ui.horizontal_wrapped(|ui| {
                    ui.label(tick(r.robots_txt));
                    ui.label("robots.txt");
                    ui.add_space(10.0);
                    ui.label(tick(r.sitemap_xml));
                    ui.label("sitemap.xml");
                    ui.add_space(10.0);
                    ui.label(tick(r.start_url.starts_with("https")));
                    ui.label("HTTPS");
                });
                ui.label(muted(format!("Average response {} ms", r.avg_load_ms())));
            });
        });
        ui.add_space(8.0);
        card(ui, "Top issues", 0.0, |ui| {
            let groups = r.grouped();
            if groups.is_empty() {
                ui.label("No issues found. Nice work!");
            }
            for (k, pages) in groups.into_iter().take(10) {
                ui.horizontal(|ui| {
                    pill(ui, k.severity().label(), severity_color(k.severity()));
                    if ui.link(RichText::new(k.title()).color(TEXT)).clicked() {
                        go_issue = Some(k);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(muted(format!("{} pages", pages.len())));
                        meter(ui, (pages.len() * 100 / r.pages.len().max(1)) as u32, 120.0, severity_color(k.severity()));
                    });
                });
            }
        });
        if let Some(k) = go_issue {
            self.audit_tab = AuditTab::Issues;
            self.open_issue = Some(k);
            self.issue_sev = None;
        }
    }

    fn audit_issues(&mut self, ui: &mut egui::Ui, r: &AuditReport) {
        ui.horizontal(|ui| {
            for (s, label) in [(None, "All"), (Some(Severity::Error), "Errors"), (Some(Severity::Warning), "Warnings"), (Some(Severity::Notice), "Notices")] {
                let n = match s {
                    Some(s) => r.count(s),
                    None => r.pages.iter().map(|p| p.issues.len()).sum(),
                };
                if ui.add(egui::Button::selectable(self.issue_sev == s, format!("{label} ({n})"))).clicked() {
                    self.issue_sev = s;
                }
            }
        });
        ui.add_space(6.0);
        let groups: Vec<_> = r.grouped().into_iter().filter(|(k, _)| self.issue_sev.map(|s| k.severity() == s).unwrap_or(true)).collect();
        if groups.is_empty() {
            card(ui, "", 0.0, |ui| ui.label("Nothing in this group."));
        }
        for (k, pages) in groups {
            let open = self.open_issue == Some(k);
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let resp = ui
                    .horizontal(|ui| {
                        ui.label(RichText::new(if open { "▼" } else { "▶" }).color(MUTED));
                        pill(ui, k.severity().label(), severity_color(k.severity()));
                        ui.label(RichText::new(k.title()).strong().color(TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(muted(format!("{} pages", pages.len()))));
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    self.open_issue = if open { None } else { Some(k) };
                }
                if open {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("How to fix: {}", k.advice())).color(MUTED));
                    ui.add_space(4.0);
                    for &i in pages.iter().take(200) {
                        let pg = &r.pages[i];
                        ui.horizontal(|ui| {
                            ui.hyperlink_to(shorten(&pg.url, 90), &pg.url);
                            let extra = match k {
                                IssueKind::TitleTooLong | IssueKind::TitleTooShort | IssueKind::DuplicateTitle => format!("\u{201c}{}\u{201d}", shorten(&pg.title, 60)),
                                IssueKind::LowWordCount => format!("{} words", pg.word_count),
                                IssueKind::SlowPage => format!("{} ms", pg.load_ms),
                                IssueKind::ImagesMissingAlt => format!("{} of {} images", pg.images_no_alt, pg.images),
                                IssueKind::BrokenPage => format!("status {}", pg.status),
                                IssueKind::Unreachable => pg.error.clone().unwrap_or_default(),
                                IssueKind::MultipleH1 => format!("{} H1s", pg.h1.len()),
                                IssueKind::DeepPage => format!("{} clicks deep", pg.depth),
                                _ => String::new(),
                            };
                            ui.label(muted(shorten(&extra, 80)));
                        });
                    }
                    if pages.len() > 200 {
                        ui.label(muted(format!("…and {} more (export the CSV to see all)", pages.len() - 200)));
                    }
                }
            });
            ui.add_space(4.0);
        }
    }

    fn audit_pages(&mut self, ui: &mut egui::Ui, r: &AuditReport) {
        ui.horizontal(|ui| {
            ui.label("Filter");
            ui.add(egui::TextEdit::singleline(&mut self.page_filter).hint_text("part of an address or title").desired_width(fitw(ui, 260.0)));
        });
        ui.add_space(6.0);
        let f = self.page_filter.to_lowercase();
        card(ui, "", 0.0, |ui| {
            egui::ScrollArea::horizontal().id_salt(849).show(ui, |ui| {
            egui::Grid::new("pages_grid").striped(true).num_columns(7).spacing([18.0, 7.0]).show(ui, |ui| {
                for h in ["Page", "Status", "Title", "Words", "Load", "Links in", "Issues"] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for pg in r.pages.iter().filter(|p| f.is_empty() || p.url.to_lowercase().contains(&f) || p.title.to_lowercase().contains(&f)) {
                    ui.hyperlink_to(shorten(&path_of(&pg.url), 48), &pg.url);
                    let sc = if pg.status == 0 || pg.status >= 400 { RED } else if pg.status >= 300 { BLUE } else { GREEN };
                    ui.label(RichText::new(if pg.status == 0 { "fail".into() } else { pg.status.to_string() }).color(sc));
                    ui.label(shorten(&pg.title, 46));
                    ui.label(pg.word_count.to_string());
                    ui.label(format!("{} ms", pg.load_ms));
                    ui.label(pg.inlinks.to_string());
                    let e = pg.issues.iter().filter(|i| i.severity() == Severity::Error).count();
                    let w = pg.issues.iter().filter(|i| i.severity() == Severity::Warning).count();
                    ui.horizontal(|ui| {
                        if e > 0 {
                            pill(ui, &format!("{e} err"), RED);
                        }
                        if w > 0 {
                            pill(ui, &format!("{w} warn"), ORANGE);
                        }
                        if e + w == 0 {
                            pill(ui, "ok", GREEN);
                        }
                    })
                    .response
                    .on_hover_text(pg.issues.iter().map(|i| i.title()).collect::<Vec<_>>().join("\n"));
                    ui.end_row();
                }
            });
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // On-page checker

    fn page_onpage(&mut self, ui: &mut egui::Ui) {
        if self.op_url.is_empty() {
            if let Some(p) = self.project() {
                self.op_url = format!("https://{}/", p.domain);
            }
        }
        let ua = self.ua();
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Page").strong());
                ui.add(egui::TextEdit::singleline(&mut self.op_url).hint_text("https://example.com/page").desired_width(fitw(ui, 340.0)));
                ui.add(egui::Label::new(RichText::new("Target keyword").strong()).extend());
                ui.add(egui::TextEdit::singleline(&mut self.op_kw).hint_text("e.g. sourdough recipe").desired_width(fitw(ui, 220.0)));
                let busy = self.op_job.is_some();
                if ui.add_enabled(!busy, egui::Button::new(RichText::new(if busy { "Checking…" } else { "Check page" }).color(Color32::WHITE).strong()).fill(ACCENT).min_size(Vec2::new(0.0, 30.0))).clicked() {
                    let slot: Slot<Result<OnPageResult, String>> = Arc::new(Mutex::new(None));
                    let (s2, url, kw, ua, ctx) = (slot.clone(), self.op_url.clone(), self.op_kw.clone(), ua.clone(), ui.ctx().clone());
                    std::thread::spawn(move || {
                        let r = audit::onpage(&url, &kw, &ua);
                        *s2.lock().unwrap() = Some(r);
                        ctx.request_repaint();
                    });
                    self.op_job = Some(slot);
                }
            });
            ui.label(muted("Scores one page against the keyword you want it to rank for, and lists what to improve."));
        });
        ui.add_space(8.0);
        if self.op_job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading and reading the page…");
            });
        }
        match &self.op_result {
            None => {
                card(ui, "How it works", 100.0, |ui| {
                    ui.label("1. Paste the address of one of your pages.");
                    ui.label("2. Type the search phrase you want that page to be found for.");
                    ui.label("3. Press Check page to get a score and a to-do list.");
                });
            }
            Some(Err(e)) => {
                card(ui, "Couldn't check the page", 0.0, |ui| ui.label(RichText::new(e).color(RED)));
            }
            Some(Ok(r)) => {
                let mut todo: Vec<&audit::Check> = r.checks.iter().filter(|c| !c.ok).collect();
                todo.sort_by_key(|c| std::cmp::Reverse(c.weight));
                let nc = ncols(ui, 3, 280.0);
        ui.columns(nc, |c| {
                    card(&mut c[0 % nc], "On-page score", 220.0, |ui| {
                        ui.vertical_centered(|ui| {
                            gauge(ui, r.score, 180.0, if r.keyword.is_empty() { "no keyword given" } else { "for your keyword" });
                            ui.label(muted(format!("{} of {} checks passed", r.checks.iter().filter(|c| c.ok).count(), r.checks.len())));
                        });
                    });
                    card(&mut c[1 % nc], "Ideas to improve", 220.0, |ui| {
                        if todo.is_empty() {
                            ui.label(RichText::new("Everything checks out!").color(GREEN));
                        }
                        for t in todo.iter().take(7) {
                            ui.horizontal(|ui| {
                                pill(ui, if t.weight >= 8 { "High" } else if t.weight >= 5 { "Medium" } else { "Low" }, if t.weight >= 8 { RED } else if t.weight >= 5 { ORANGE } else { BLUE });
                                ui.label(&t.title);
                            });
                        }
                    });
                    card(&mut c[2 % nc], "Page facts", 220.0, |ui| {
                        let pg = &r.page;
                        fact(ui, "Status", &format!("{} · {} ms · {} KB", pg.status, pg.load_ms, pg.bytes / 1024));
                        fact(ui, "Words", &pg.word_count.to_string());
                        fact(ui, "Keyword uses", &format!("{} ({:.2}% density)", r.occurrences, r.density));
                        fact(ui, "Headings", &format!("{} H1 · {} H2", pg.h1.len(), pg.h2.len()));
                        fact(ui, "Links", &format!("{} internal · {} external", pg.internal_link_count, pg.external_link_count));
                        fact(ui, "Images", &format!("{} ({} without alt)", pg.images, pg.images_no_alt));
                    });
                });
                ui.add_space(8.0);
                let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
                    card(&mut c[0 % nc], "All checks", 0.0, |ui| {
                        for ch in &r.checks {
                            ui.horizontal(|ui| {
                                ui.label(if ch.ok { RichText::new("✔").color(GREEN).strong() } else { RichText::new("✖").color(RED).strong() });
                                ui.label(RichText::new(&ch.title).color(TEXT));
                                if !ch.detail.is_empty() {
                                    ui.label(muted(shorten(&ch.detail, 60)));
                                }
                            });
                        }
                    });
                    card(&mut c[1 % nc], "What search engines read", 0.0, |ui| {
                        let pg = &r.page;
                        ui.label(RichText::new("Title").strong());
                        ui.label(if pg.title.is_empty() { muted("(none)") } else { RichText::new(&pg.title).color(BLUE).size(16.0) });
                        ui.label(RichText::new(shorten(&pg.final_url, 80)).color(GREEN).size(12.0));
                        ui.label(if pg.meta_desc.is_empty() { muted("(no meta description)") } else { RichText::new(shorten(&pg.meta_desc, 170)).color(MUTED) });
                        ui.add_space(8.0);
                        ui.label(RichText::new("Headings").strong());
                        for h in &pg.h1 {
                            ui.label(format!("H1  {}", shorten(h, 70)));
                        }
                        for h in pg.h2.iter().take(10) {
                            ui.label(muted(format!("H2  {}", shorten(h, 70))));
                        }
                    });
                });
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Keyword research

    fn page_keywords(&mut self, ui: &mut egui::Ui) {
        let ua = self.ua();
        let mut want_volumes = false;
        let mut goto_connect = false;
        let kidx = self.idx();
        let ads_ready = self.google.connected() && self.google.can(google::SCOPE_ADS) && self.store.projects.get(kidx).is_some_and(|p| p.links.ads.is_some());
        let g_busy = self.g_job.is_some();
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new(RichText::new("Seed keyword").strong()).extend());
                let r = ui.add(egui::TextEdit::singleline(&mut self.kw_seed).hint_text("e.g. running shoes").desired_width(fitw(ui, 300.0)));
                ui.add(egui::Label::new("Language").extend());
                ui.add(egui::TextEdit::singleline(&mut self.kw_lang).desired_width(36.0));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if let Some(s) = &self.kw_search {
                    if ui.button("⏹ Stop").clicked() {
                        s.cancel.store(true, Ordering::Relaxed);
                    }
                } else if (primary_button(ui, "Find ideas").clicked() || enter) && !self.kw_seed.trim().is_empty() {
                    self.kw_search = Some(keywords::start_search(&self.kw_seed, &self.kw_lang, &ua, ui.ctx().clone()));
                }
            });
            ui.label(muted("Collects what people actually type into search boxes around your seed word, then sorts the ideas by intent, popularity and an estimated difficulty."));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("📊 Real monthly searches").strong());
                if ads_ready {
                    if let Some(p) = self.store.projects.get_mut(kidx) {
                        let cur = if p.volume_place.is_empty() { google::PLACES[0].0.to_string() } else { p.volume_place.clone() };
                        egui::ComboBox::from_id_salt("kw_place").selected_text(cur.clone()).show_ui(ui, |ui| {
                            for (name, _) in google::PLACES {
                                if ui.selectable_label(cur == *name, *name).clicked() {
                                    p.volume_place = name.to_string();
                                    self.dirty = true;
                                }
                            }
                        });
                    }
                    if g_busy {
                        ui.spinner();
                    } else if ui.button("Get from Google Ads").on_hover_text("Monthly searches, ad competition and bid prices from Google's Keyword Planner, for these ideas, your tracked keywords and your strategy list — plus up to 300 more ideas").clicked() {
                        want_volumes = true;
                    }
                } else {
                    ui.label(muted("come from Google's Keyword Planner: connect Google Ads and link an Ads account to this project."));
                    if ui.link("Open Connections").clicked() {
                        goto_connect = true;
                    }
                }
            });
            if let Some(s) = &self.kw_search {
                let st = s.state.lock().unwrap();
                ui.add(egui::ProgressBar::new(st.done as f32 / st.total.max(1) as f32).text(format!("Asking for suggestions {}/{}", st.done, st.total)).fill(ACCENT));
            }
        });
        if want_volumes {
            self.get_volumes(ui.ctx());
        }
        if goto_connect {
            self.page = Page::Connect;
        }
        ui.add_space(8.0);
        if let Some(n) = &self.kw_note {
            card(ui, "", 0.0, |ui| ui.label(RichText::new(n).color(ORANGE)));
            ui.add_space(8.0);
        }
        if self.kw_ideas.is_empty() {
            card(ui, "No ideas yet", 100.0, |ui| ui.label("Type a word or phrase your customers might search for and press Find ideas."));
            return;
        }

        let groups = keywords::groups(&self.kw_ideas);
        let f = self.kw_filter.to_lowercase();
        let visible: Vec<Idea> = self
            .kw_ideas
            .iter()
            .filter(|i| self.kw_group.as_ref().map(|g| &i.group == g).unwrap_or(true))
            .filter(|i| self.kw_intent.map(|t| i.intent == t).unwrap_or(true))
            .filter(|i| !self.kw_questions || i.question)
            .filter(|i| i.difficulty <= self.kw_max_diff)
            .filter(|i| f.is_empty() || i.keyword.contains(&f))
            .cloned()
            .collect();

        let metrics: std::collections::HashMap<String, google::KeywordMetrics> = self
            .store
            .projects
            .get(kidx)
            .map(|p| visible.iter().filter_map(|i| p.volumes.get(&i.keyword).map(|m| (i.keyword.clone(), m.clone()))).collect())
            .unwrap_or_default();
        let has_vol = !metrics.is_empty();
        let mut visible = visible;
        if has_vol && self.kw_by_searches {
            visible.sort_by_key(|i| std::cmp::Reverse(metrics.get(&i.keyword).map(|m| m.searches).unwrap_or(0)));
        }
        let wide = ui.available_width() > 860.0;
        ui.horizontal_top(|ui| {
            // Groups column (only when there's room; otherwise a drop-down below).
            if wide {
            ui.vertical(|ui| {
                ui.set_width(220.0);
                card(ui, "Groups", 0.0, |ui| {
                    if ui.selectable_label(self.kw_group.is_none(), format!("All keywords ({})", self.kw_ideas.len())).clicked() {
                        self.kw_group = None;
                    }
                    egui::ScrollArea::vertical().id_salt("groups").max_height(520.0).show(ui, |ui| {
                        for (g, n) in groups.iter().take(60) {
                            if ui.selectable_label(self.kw_group.as_deref() == Some(g), format!("{g}  ({n})")).clicked() {
                                self.kw_group = if self.kw_group.as_deref() == Some(g) { None } else { Some(g.clone()) };
                            }
                        }
                    });
                });
            });
            }
            ui.vertical(|ui| {
                card(ui, "", 0.0, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if !wide {
                            ui.label("Group");
                            egui::ComboBox::from_id_salt("kw_group")
                                .selected_text(self.kw_group.clone().unwrap_or("All keywords".into()))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut self.kw_group, None, format!("All keywords ({})", self.kw_ideas.len()));
                                    for (g, n) in groups.iter().take(60) {
                                        ui.selectable_value(&mut self.kw_group, Some(g.clone()), format!("{g}  ({n})"));
                                    }
                                });
                            ui.separator();
                        }
                        ui.label("Intent");
                        if ui.add(egui::Button::selectable(self.kw_intent.is_none(), "Any")).clicked() {
                            self.kw_intent = None;
                        }
                        for t in Intent::ALL {
                            if ui.add(egui::Button::selectable(self.kw_intent == Some(t), t.label())).clicked() {
                                self.kw_intent = if self.kw_intent == Some(t) { None } else { Some(t) };
                            }
                        }
                        ui.separator();
                        ui.checkbox(&mut self.kw_questions, "Questions only");
                        ui.separator();
                        ui.add(egui::Label::new("Max difficulty").extend());
                        ui.add(egui::Slider::new(&mut self.kw_max_diff, 10..=100));
                        ui.separator();
                        ui.add(egui::TextEdit::singleline(&mut self.kw_filter).hint_text("Include word…").desired_width(fitw(ui, 130.0)));
                        if has_vol {
                            ui.separator();
                            ui.checkbox(&mut self.kw_by_searches, "Most searched first");
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} keywords", visible.len())).strong());
                    ui.label(muted(format!("· {}", self.kw_source)));
                    if ui.max_rect().width() < 900.0 { ui.end_row(); }
                    ui.scope(|ui| {
                        if ui.button("⬇ Export CSV").clicked() {
                            self.status = export_ideas(&visible);
                        }
                        let n = self.kw_selected.len();
                        if ui.add_enabled(n > 0, egui::Button::new(format!("🧭 Add to strategy ({n})")).wrap_mode(egui::TextWrapMode::Extend)).on_hover_text("Add the ticked ideas to the Keyword Strategy list, which groups them into topics").clicked() {
                            let idx = self.idx();
                            let picked: Vec<ListKeyword> = self
                                .kw_ideas
                                .iter()
                                .filter(|i| self.kw_selected.contains(&i.keyword))
                                .map(|i| ListKeyword { keyword: i.keyword.clone(), popularity: i.popularity, difficulty: i.difficulty, source: "Keyword Research".into(), ..Default::default() })
                                .collect();
                            if let Some(p) = self.store.projects.get_mut(idx) {
                                let added = strategy::add(&mut p.keyword_list, picked);
                                self.status = format!("Added {added} keywords to Keyword Strategy");
                                self.dirty = true;
                            }
                        }
                        if ui.add_enabled(n > 0, egui::Button::new(format!("📈 Track selected ({n})")).wrap_mode(egui::TextWrapMode::Extend)).clicked() {
                            let idx = self.idx();
                            if let Some(p) = self.store.projects.get_mut(idx) {
                                let mut added = 0;
                                for k in self.kw_selected.drain() {
                                    if !p.keywords.iter().any(|t| t.keyword == k) {
                                        p.keywords.push(TrackedKeyword { keyword: k, ..Default::default() });
                                        added += 1;
                                    }
                                }
                                self.status = format!("Added {added} keywords to Position Tracking");
                                self.dirty = true;
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                card(ui, "", 0.0, |ui| {
                    egui::ScrollArea::vertical().id_salt("ideas").max_height(560.0).show(ui, |ui| {
                        egui::ScrollArea::horizontal().id_salt(1127).show(ui, |ui| {
                        egui::Grid::new("ideas_grid").striped(true).num_columns(if has_vol { 9 } else { 6 }).spacing([18.0, 7.0]).show(ui, |ui| {
                            let all = !visible.is_empty() && visible.iter().all(|i| self.kw_selected.contains(&i.keyword));
                            let mut all_now = all;
                            if ui.checkbox(&mut all_now, "").changed() {
                                for i in &visible {
                                    if all_now {
                                        self.kw_selected.insert(i.keyword.clone());
                                    } else {
                                        self.kw_selected.remove(&i.keyword);
                                    }
                                }
                            }
                            for h in ["Keyword", "Intent", "Popularity", "Difficulty (est.)", "Words"] {
                                ui.label(RichText::new(h).strong().color(MUTED));
                            }
                            if has_vol {
                                for h in ["Searches / month", "Ad competition", "Top-of-page bid"] {
                                    ui.label(RichText::new(h).strong().color(MUTED));
                                }
                            }
                            ui.end_row();
                            for i in &visible {
                                let mut on = self.kw_selected.contains(&i.keyword);
                                if ui.checkbox(&mut on, "").changed() {
                                    if on {
                                        self.kw_selected.insert(i.keyword.clone());
                                    } else {
                                        self.kw_selected.remove(&i.keyword);
                                    }
                                }
                                ui.label(RichText::new(&i.keyword).color(TEXT));
                                pill(ui, i.intent.short(), intent_color(i.intent)).on_hover_text(i.intent.label());
                                ui.horizontal(|ui| {
                                    meter(ui, i.popularity, 70.0, ACCENT_2);
                                    ui.label(muted(i.popularity.to_string()));
                                });
                                ui.horizontal(|ui| {
                                    let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                    ui.painter().circle_filled(d.center(), 5.0, difficulty_color(i.difficulty));
                                    ui.label(format!("{} · {}", i.difficulty, keywords::difficulty_label(i.difficulty)));
                                });
                                ui.label(i.words.to_string());
                                if has_vol {
                                    match metrics.get(&i.keyword) {
                                        Some(m) => {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fmt_num(m.searches as u64)).strong().color(TEXT));
                                                if m.trend.len() > 2 {
                                                    sparkline_up(ui, &m.trend, 54.0);
                                                }
                                            });
                                            let c = match m.competition.as_str() {
                                                "HIGH" => RED,
                                                "MEDIUM" => ORANGE,
                                                "LOW" => GREEN,
                                                _ => MUTED,
                                            };
                                            pill(ui, &first_cap(&m.competition), c);
                                            ui.label(m.bid_label());
                                        }
                                        None => {
                                            ui.label(muted("–"));
                                            ui.label("");
                                            ui.label("");
                                        }
                                    }
                                }
                                ui.end_row();
                            }
                        });
                        });
                    });
                });
                ui.label(muted(if has_vol {
                    "Searches per month, ad competition and bids are Google's Keyword Planner figures for the chosen country. Popularity compares ideas within this list; difficulty is an estimate from length and intent."
                } else {
                    "Popularity compares ideas within this list (from how early and how often they were suggested). Difficulty is an estimate from length and intent — not a measured value."
                }));
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Position tracking

    /// Asks Google's Keyword Planner for real search figures (through the linked Ads account).
    fn get_volumes(&mut self, ctx: &egui::Context) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let Some(ads) = p.links.ads.clone() else {
            self.status = "Link a Google Ads account to this project under Connections first.".into();
            return;
        };
        let place = google::PLACES.iter().find(|x| x.0 == p.volume_place).copied().unwrap_or(google::PLACES[0]);
        let mut kws: Vec<String> = self.kw_ideas.iter().map(|i| i.keyword.clone()).collect();
        kws.extend(p.keywords.iter().map(|k| k.keyword.clone()));
        kws.extend(p.keyword_list.iter().map(|k| k.keyword.clone()));
        for g in &p.ad_plan.groups {
            kws.extend(g.keyword_list());
        }
        let seeds: Vec<String> = if self.kw_seed.trim().is_empty() { p.keywords.iter().take(5).map(|k| k.keyword.clone()).collect() } else { vec![self.kw_seed.trim().to_string()] };
        let (acc, lang) = (self.google.clone(), self.kw_lang.clone());
        self.start_g_job("Getting search figures from Google…", ctx, move |_| GResult::Volumes {
            project: idx,
            result: google::access_token(&acc).and_then(|t| google::keyword_planner(&t, &acc.ads_developer_token, &ads, &kws, &seeds, &lang, &place, 300)),
        });
    }

    fn page_tracking(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let stats = TrackStats::of(p);
        let nc = ncols(ui, 4, 230.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Visibility", 96.0, |ui| {
                ui.label(RichText::new(format!("{:.1}%", stats.visibility)).size(26.0).strong().color(ACCENT));
                delta_label(ui, stats.visibility - stats.prev_visibility, "%", false);
            });
            card(&mut c[1 % nc], "Estimated traffic", 96.0, |ui| {
                ui.label(RichText::new(fmt_num(stats.traffic as u64)).size(26.0).strong());
                ui.label(muted("visits / month (from volumes you enter)"));
            });
            card(&mut c[2 % nc], "Average position", 96.0, |ui| {
                ui.label(RichText::new(if stats.avg_pos > 0.0 { format!("{:.1}", stats.avg_pos) } else { "–".into() }).size(26.0).strong());
                delta_label(ui, stats.prev_avg_pos - stats.avg_pos, "", false);
            });
            card(&mut c[3 % nc], "Keywords", 96.0, |ui| {
                ui.label(RichText::new(stats.total.to_string()).size(26.0).strong());
                ui.horizontal(|ui| {
                    pill(ui, &format!("Top 3: {}", stats.top3), GREEN);
                    pill(ui, &format!("Top 10: {}", stats.top10), BLUE);
                });
            });
        });
        ui.add_space(8.0);
        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Visibility trend", 200.0, |ui| line_chart(ui, &stats.visibility_trend, 160.0, ACCENT, false, "%"));
            card(&mut c[1 % nc], "Rankings distribution", 200.0, |ui| bar_chart(ui, &stats.distribution(), 160.0));
        });
        ui.add_space(8.0);

        // Add keyword and record positions.
        let mut export = false;
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Add keyword").strong());
                ui.add(egui::TextEdit::singleline(&mut self.tr_kw).hint_text("keyword (commas for several)").desired_width(fitw(ui, 220.0)));
                ui.add(egui::TextEdit::singleline(&mut self.tr_url).hint_text("your page (optional)").desired_width(fitw(ui, 180.0)));
                ui.add(egui::TextEdit::singleline(&mut self.tr_vol).hint_text("monthly searches").desired_width(fitw(ui, 130.0)));
                if primary_button(ui, "Add").clicked() && !self.tr_kw.trim().is_empty() {
                    let p = &mut self.store.projects[idx];
                    for k in self.tr_kw.split(',') {
                        let k = k.trim().to_lowercase();
                        if !k.is_empty() && !p.keywords.iter().any(|t| t.keyword == k) {
                            p.keywords.push(TrackedKeyword { keyword: k, volume: self.tr_vol.trim().replace(',', "").parse().ok(), target_url: self.tr_url.trim().to_string(), ..Default::default() });
                            if self.tr_editing {
                                self.tr_inputs.push(String::new());
                            }
                        }
                    }
                    self.tr_kw.clear();
                    self.tr_url.clear();
                    self.tr_vol.clear();
                    self.dirty = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                {
                    if self.tr_editing {
                        ui.label("Date");
                        ui.add(egui::TextEdit::singleline(&mut self.tr_date).desired_width(90.0));
                        if primary_button(ui, "Save positions").clicked() {
                            let p = &mut self.store.projects[idx];
                            let date = self.tr_date.trim().to_string();
                            for (k, input) in p.keywords.iter_mut().zip(self.tr_inputs.iter()) {
                                let t = input.trim();
                                if t.is_empty() {
                                    continue;
                                }
                                let pos: u32 = if t == "-" || t.eq_ignore_ascii_case("x") { 0 } else { t.parse().unwrap_or(0).min(100) };
                                k.history.retain(|(d, _)| d != &date);
                                k.history.push((date.clone(), pos));
                                k.history.sort_by(|a, b| a.0.cmp(&b.0));
                            }
                            self.tr_editing = false;
                            self.dirty = true;
                            self.status = format!("Saved positions for {date}");
                        }
                        if ui.button("Cancel").clicked() {
                            self.tr_editing = false;
                        }
                    } else {
                        if ui.button("✏ Record positions").on_hover_text("Type today's position for each keyword").clicked() {
                            let n = self.store.projects[idx].keywords.len();
                            self.tr_inputs = vec![String::new(); n];
                            self.tr_date = model::today();
                            self.tr_editing = true;
                        }
                        if ui.button("⬇ Export CSV").clicked() {
                            export = true;
                        }
                    }
                }
            });
            if self.tr_editing {
                ui.label(muted("Look each keyword up (🔍 opens a search in your browser), then type the position where your site appears. Use - if it isn't in the first 100 results. Leave blank to skip."));
            }
        });
        if export {
            self.status = export_tracking(&self.store.projects[idx]);
        }
        ui.add_space(6.0);

        let editing = self.tr_editing;
        let mut remove: Option<usize> = None;
        let mut open: Option<String> = None;
        let mut changed = false;
        let p = &mut self.store.projects[idx];
        let inputs = &mut self.tr_inputs;
        card(ui, "", 0.0, |ui| {
            if p.keywords.is_empty() {
                ui.label("No keywords yet. Add some above, or pick them in Keyword Research.");
                return;
            }
            egui::ScrollArea::horizontal().id_salt(1294).show(ui, |ui| {
            egui::Grid::new("track_grid").striped(true).num_columns(9).spacing([16.0, 7.0]).show(ui, |ui| {
                for h in ["Keyword", "Position", "Change", "Best", "Volume", "Est. traffic", "Your page", "Trend", ""] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for (i, k) in p.keywords.iter_mut().enumerate() {
                    ui.label(RichText::new(&k.keyword).color(TEXT));
                    if editing {
                        if let Some(inp) = inputs.get_mut(i) {
                            ui.add(egui::TextEdit::singleline(inp).hint_text(k.current().map(|c| c.to_string()).unwrap_or("–".into())).desired_width(50.0));
                        } else {
                            ui.label("");
                        }
                    } else {
                        let cur = k.current();
                        let text = cur.map(|c| c.to_string()).unwrap_or(if k.history.is_empty() { "not set".into() } else { ">100".into() });
                        ui.label(RichText::new(text).strong().color(match cur {
                            Some(1..=3) => GREEN,
                            Some(4..=10) => BLUE,
                            Some(_) => TEXT,
                            None => MUTED,
                        }));
                    }
                    match (k.current(), k.previous(), k.history.len() > 1) {
                        (Some(c), Some(pv), _) => delta_label(ui, pv as f32 - c as f32, "", true),
                        (Some(_), None, true) => {
                            pill(ui, "new", GREEN);
                        }
                        (None, Some(_), _) => {
                            pill(ui, "lost", RED);
                        }
                        _ => {
                            ui.label(muted("–"));
                        }
                    }
                    let best = k.history.iter().map(|h| h.1).filter(|v| *v > 0).min();
                    ui.label(best.map(|b| b.to_string()).unwrap_or("–".into()));
                    let mut vol_text = k.volume.map(|v| v.to_string()).unwrap_or_default();
                    if ui.add(egui::TextEdit::singleline(&mut vol_text).hint_text("–").desired_width(64.0)).changed() {
                        k.volume = vol_text.trim().replace(',', "").parse().ok();
                        changed = true;
                    }
                    let tr = k.volume.unwrap_or(0) as f32 * keywords::ctr(k.current().unwrap_or(0));
                    ui.label(if k.volume.is_some() { fmt_num(tr as u64) } else { "–".into() });
                    ui.label(muted(shorten(&k.target_url, 26)));
                    let vals: Vec<u32> = k.history.iter().map(|h| h.1).collect();
                    sparkline(ui, &vals, 80.0);
                    ui.horizontal(|ui| {
                        if ui.small_button("🔍").on_hover_text("Search this keyword in your browser").clicked() {
                            open = Some(k.keyword.clone());
                        }
                        if ui.small_button("🗑").on_hover_text("Stop tracking").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.end_row();
                }
            });
            });
        });
        if let Some(i) = remove {
            p.keywords.remove(i);
            if i < inputs.len() {
                inputs.remove(i);
            }
            changed = true;
        }
        if changed {
            self.dirty = true;
        }
        if let Some(k) = open {
            let q: String = url::form_urlencoded::byte_serialize(k.as_bytes()).collect();
            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://www.google.com/search?q={q}&num=100")));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Backlinks

    fn page_backlinks(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let live = p.backlinks.iter().filter(|b| b.status == LinkStatus::Live).count();
        let nof = p.backlinks.iter().filter(|b| b.status == LinkStatus::NoFollow).count();
        let lost = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Lost | LinkStatus::PageError)).count();
        let domains: HashSet<String> = p.backlinks.iter().map(|b| b.referring_domain()).collect();
        let domain = p.domain.clone();
        let total = p.backlinks.len();
        let nc = ncols(ui, 4, 230.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Backlinks", 80.0, |ui| ui.label(RichText::new(total.to_string()).size(26.0).strong()));
            card(&mut c[1 % nc], "Referring domains", 80.0, |ui| ui.label(RichText::new(domains.len().to_string()).size(26.0).strong()));
            card(&mut c[2 % nc], "Live (follow / nofollow)", 80.0, |ui| ui.label(RichText::new(format!("{live} / {nof}")).size(26.0).strong().color(GREEN)));
            card(&mut c[3 % nc], "Lost or broken", 80.0, |ui| ui.label(RichText::new(lost.to_string()).size(26.0).strong().color(RED)));
        });
        ui.add_space(8.0);
        let mut export = false;
        card(ui, "Add pages that link to you", 0.0, |ui| {
            ui.label(muted(format!("Paste one address per line — pages on other sites that link (or should link) to {domain}. The monitor visits each page and confirms the link is still there.")));
            ui.add(egui::TextEdit::multiline(&mut self.bl_new).hint_text("https://someblog.com/article-mentioning-you").desired_rows(3).desired_width(f32::INFINITY));
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Add").clicked() {
                    let p = &mut self.store.projects[idx];
                    let mut n = 0;
                    for line in self.bl_new.lines() {
                        let l = line.trim();
                        if l.is_empty() {
                            continue;
                        }
                        let src = audit::normalize_start(l).map(|u| u.to_string()).unwrap_or(l.to_string());
                        if p.backlinks.iter().any(|b| b.source_url == src) {
                            continue;
                        }
                        p.backlinks.push(Backlink { source_url: src, target: domain.clone(), ..Default::default() });
                        n += 1;
                    }
                    self.bl_new.clear();
                    self.status = format!("Added {n} backlinks");
                    self.dirty = true;
                }
                let busy = self.bl_job.is_some();
                if ui.add_enabled(!busy && total > 0, egui::Button::new("🔄 Check all links now")).clicked() {
                    self.start_link_check(idx, ui.ctx());
                }
                if let Some((_, j)) = &self.bl_job {
                    let j = j.lock().unwrap();
                    ui.add(egui::ProgressBar::new(j.done as f32 / j.total.max(1) as f32).text(format!("Checking {}/{}", j.done, j.total)).desired_width(fitw(ui, 240.0)).fill(ACCENT));
                }
                if ui.button("⬇ Export CSV").clicked() {
                    export = true;
                }
            });
        });
        if export {
            self.status = export_backlinks(&self.store.projects[idx]);
        }
        ui.add_space(8.0);
        // Spam-risk check, with a disavow file for Google.
        let risks: Vec<(u32, Vec<&'static str>)> = {
            let p = &self.store.projects[idx];
            p.backlinks.iter().map(|b| b.risk(&p.backlinks, &p.domain)).collect()
        };
        let risky: Vec<usize> = (0..risks.len()).filter(|i| risks[*i].0 >= 30).collect();
        if total > 0 {
            let mut save_disavow = false;
            card(ui, "Link risk check", 0.0, |ui| {
                if risky.is_empty() {
                    ui.label(RichText::new("✔ None of your links look spammy.").color(GREEN));
                    ui.label(muted("Each link is judged on its site's address, topic and link words. Google ignores most spam links by itself, so there's nothing to do."));
                    return;
                }
                ui.label(RichText::new(format!("{} of {} links look risky", risky.len(), total)).color(ORANGE).strong());
                ui.label(muted("Judged from the linking site's address, topic and link words — a guide, not a verdict. Google ignores most spam links by itself; only disavow links you didn't build and that look like paid or spam links."));
                ui.add_space(4.0);
                let p = &self.store.projects[idx];
                for i in &risky {
                    let (score, why) = &risks[*i];
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(p.backlinks[*i].referring_domain()).strong().color(TEXT));
                        pill(ui, &format!("{} risk · {score}", model::risk_label(*score)), if *score >= 60 { RED } else { ORANGE });
                    });
                    for w in why {
                        ui.label(muted(format!("   •  {w}")));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("⬇ Save disavow file").on_hover_text("A text file in Google's disavow format listing the risky sites").clicked() {
                        save_disavow = true;
                    }
                    ui.hyperlink_to("Open Google's disavow tool ↗", "https://search.google.com/search-console/disavow-links");
                });
            });
            if save_disavow {
                let p = &self.store.projects[idx];
                let mut text = format!("# Disavow file for {} made by SEO Studio on {}\n# Check each line before uploading it to Google.\n", p.domain, model::today());
                let mut seen = HashSet::new();
                for i in &risky {
                    let d = p.backlinks[*i].referring_domain();
                    if seen.insert(d.clone()) {
                        text.push_str(&format!("domain:{d}\n"));
                    }
                }
                let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
                let path = dir.join(format!("disavow-{}-{}.txt", p.domain.replace(['/', ':'], "-"), model::today()));
                self.status = match std::fs::write(&path, text) {
                    Ok(_) => format!("Saved {}", path.display()),
                    Err(e) => format!("Could not save the file: {e}"),
                };
            }
            ui.add_space(8.0);
        }
        let busy = self.bl_job.is_some();
        let p = &mut self.store.projects[idx];
        let mut remove = None;
        card(ui, "", 0.0, |ui| {
            if p.backlinks.is_empty() {
                ui.label("No backlinks yet.");
                return;
            }
            egui::ScrollArea::horizontal().id_salt(1456).show(ui, |ui| {
            egui::Grid::new("bl_grid").striped(true).num_columns(8).spacing([16.0, 7.0]).show(ui, |ui| {
                for h in ["Linking page", "Domain", "Anchor text", "Status", "Risk", "First seen", "Last checked", ""] {
                    ui.label(RichText::new(h).strong().color(MUTED));
                }
                ui.end_row();
                for (i, b) in p.backlinks.iter().enumerate() {
                    ui.hyperlink_to(shorten(&path_of(&b.source_url), 42), &b.source_url);
                    ui.label(b.referring_domain());
                    ui.label(if b.anchor.is_empty() { muted("–") } else { RichText::new(shorten(&b.anchor, 32)) });
                    let col = match b.status {
                        LinkStatus::Live => GREEN,
                        LinkStatus::NoFollow => BLUE,
                        LinkStatus::Lost => RED,
                        LinkStatus::PageError => ORANGE,
                        LinkStatus::Unchecked => MUTED,
                    };
                    pill(ui, b.status.label(), col);
                    let (score, why) = risks.get(i).cloned().unwrap_or_default();
                    let rc = match score {
                        0..=29 => GREEN,
                        30..=59 => ORANGE,
                        _ => RED,
                    };
                    let r = pill(ui, model::risk_label(score), rc);
                    if !why.is_empty() {
                        r.on_hover_text(why.join("\n"));
                    }
                    ui.label(if b.first_seen.is_empty() { "–" } else { &b.first_seen });
                    ui.label(if b.last_checked.is_empty() { "–" } else { &b.last_checked });
                    if ui.add_enabled(!busy, egui::Button::new("🗑").small()).clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            });
        });
        if let Some(i) = remove {
            p.backlinks.remove(i);
            self.dirty = true;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Competitors

    fn page_competitors(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let ua = self.ua();
        let Some(p) = self.store.projects.get(idx) else { return };
        let mine = p.domain.clone();
        let comps = p.competitors.clone();
        let sample = p.sample;
        let mut remove = None;
        let mut add: Option<String> = None;
        card(ui, "Competitors", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                pill(ui, &format!("You: {mine}"), ACCENT);
                for (i, c) in comps.iter().enumerate() {
                    pill(ui, c, ACCENT_2);
                    if ui.small_button("×").on_hover_text("Remove").clicked() {
                        remove = Some(i);
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let field = ui.add(egui::TextEdit::singleline(&mut self.cmp_new).hint_text("competitor.com").desired_width(fitw(ui, 240.0)));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let clicked = ui.add_enabled(comps.len() < 4, egui::Button::new("Add competitor")).clicked();
                if (clicked || (enter && comps.len() < 4)) && !self.cmp_new.trim().is_empty() {
                    let d = audit::host_of(&self.cmp_new).unwrap_or(self.cmp_new.trim().to_string());
                    let d = d.trim_start_matches("www.").to_string();
                    if d != mine.trim_start_matches("www.") && !comps.iter().any(|c| c == &d) {
                        add = Some(d);
                    }
                    self.cmp_new.clear();
                }
                ui.separator();
                ui.add(egui::Label::new("Pages per site").extend());
                ui.add(egui::DragValue::new(&mut self.cmp_pages).range(5..=300));
                if self.cmp_job.is_none() && primary_button(ui, "Compare sites").clicked() {
                    if comps.is_empty() {
                        self.status = "Add at least one competitor website first".into();
                    } else {
                        let job = Arc::new(Mutex::new(CompareJob { project: idx, max_pages: self.cmp_pages, ..Default::default() }));
                        let cancel = Arc::new(AtomicBool::new(false));
                        let mut sites = vec![mine.clone()];
                        sites.extend(comps.iter().cloned());
                        job.lock().unwrap().total = sites.len();
                        let (j2, c2, ua, ctx, max) = (job.clone(), cancel.clone(), ua.clone(), ui.ctx().clone(), self.cmp_pages);
                        std::thread::spawn(move || {
                            for s in sites {
                                if c2.load(Ordering::Relaxed) {
                                    break;
                                }
                                let prog = Arc::new(Mutex::new(audit::CrawlProgress::default()));
                                {
                                    let mut j = j2.lock().unwrap();
                                    j.current = s.clone();
                                    j.site_progress = prog.clone();
                                }
                                ctx.request_repaint();
                                let r = match audit::normalize_start(&s) {
                                    Some(root) => audit::run_crawl(root, max, &ua, &prog, &c2, &ctx, 4),
                                    None => AuditReport { start_url: s.clone(), ..Default::default() },
                                };
                                let mut j = j2.lock().unwrap();
                                j.results.push((s, r));
                                j.done += 1;
                                drop(j);
                                ctx.request_repaint();
                            }
                            j2.lock().unwrap().finished = true;
                            ctx.request_repaint();
                        });
                        self.cmp_job = Some((job, cancel));
                    }
                }
            });
            if let Some((j, cancel)) = &self.cmp_job {
                let j = j.lock().unwrap();
                let pages = j.site_progress.lock().unwrap().done;
                let frac = (j.done as f32 + (pages as f32 / j.max_pages.max(1) as f32).min(1.0)) / j.total.max(1) as f32;
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("Site {} of {}: {} — {} pages read", (j.done + 1).min(j.total), j.total, j.current, pages))
                            .desired_width(fitw(ui, 420.0))
                            .fill(ACCENT),
                    );
                    if ui.button("⏹ Stop").clicked() {
                        cancel.store(true, Ordering::Relaxed);
                    }
                });
            }
            ui.label(muted("Crawls a sample of pages on each site and compares their technical health and the topics they cover."));
        });
        if let Some(i) = remove {
            self.store.projects[idx].competitors.remove(i);
            self.dirty = true;
        }
        if let Some(d) = add {
            self.store.projects[idx].competitors.push(d);
            self.dirty = true;
        }
        ui.add_space(8.0);

        let all = self.store.projects[idx].comparison.clone();
        let when = self.store.projects[idx].comparison_date.clone();
        if all.is_empty() {
            if self.cmp_job.is_none() {
                card(ui, "No comparison yet", 100.0, |ui| {
                    ui.label("Add up to four competitor websites and press Compare sites.");
                    if sample {
                        ui.label(muted("The demo project's sites are made-up addresses, so create a project with your real site first."));
                    }
                });
            }
            return;
        }
        // Sites that refused or couldn't be reached are listed, not charted as zeros.
        let problems: Vec<(String, String)> = all.iter().filter_map(|(d, r)| r.site_problem().map(|m| (d.clone(), m))).collect();
        let res: Vec<(String, AuditReport)> = all.into_iter().filter(|(_, r)| r.site_problem().is_none()).collect();
        ui.label(muted(format!("Last compared {when}")));
        ui.add_space(4.0);
        if !problems.is_empty() {
            egui::Frame::new()
                .fill(Color32::from_rgb(255, 244, 230))
                .stroke(Stroke::new(1.0, Color32::from_rgb(245, 200, 150)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Some sites couldn't be compared").strong().color(Color32::from_rgb(160, 90, 20)));
                    for (d, m) in &problems {
                        ui.label(format!("• {d} {m}."));
                    }
                });
            ui.add_space(8.0);
        }
        if res.is_empty() {
            return;
        }
        let colors = [ACCENT, ACCENT_2, ORANGE, BLUE, RED];
        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Site health", 220.0, |ui| {
                let bars: Vec<(String, f32, Color32)> = res.iter().enumerate().map(|(i, (d, r))| (shorten(d, 18), r.health as f32, colors[i % colors.len()])).collect();
                bar_chart(ui, &bars, 180.0);
            });
            card(&mut c[1 % nc], "Average words per page", 220.0, |ui| {
                let bars: Vec<(String, f32, Color32)> = res
                    .iter()
                    .enumerate()
                    .map(|(i, (d, r))| {
                        let ok: Vec<_> = r.pages.iter().filter(|p| p.is_html && p.status < 400 && p.status > 0).collect();
                        (shorten(d, 18), ok.iter().map(|p| p.word_count).sum::<usize>() as f32 / ok.len().max(1) as f32, colors[i % colors.len()])
                    })
                    .collect();
                bar_chart(ui, &bars, 180.0);
            });
        });
        ui.add_space(8.0);
        card(ui, "Side by side", 0.0, |ui| {
            egui::ScrollArea::horizontal().id_salt(1597).show(ui, |ui| {
            egui::Grid::new("cmp_grid").striped(true).num_columns(res.len() + 1).spacing([28.0, 7.0]).show(ui, |ui| {
                ui.label("");
                for (d, _) in &res {
                    ui.label(RichText::new(d).strong());
                }
                ui.end_row();
                type RowFn = Box<dyn Fn(&AuditReport) -> String>;
                let rows: Vec<(&str, RowFn)> = vec![
                    ("Pages crawled", Box::new(|r| r.pages.len().to_string())),
                    ("Health score", Box::new(|r| format!("{}%", r.health))),
                    ("Errors", Box::new(|r| r.count(Severity::Error).to_string())),
                    ("Warnings", Box::new(|r| r.count(Severity::Warning).to_string())),
                    ("Average response", Box::new(|r| format!("{} ms", r.avg_load_ms()))),
                    ("Pages with a meta description", Box::new(|r| pct(r, |p| !p.meta_desc.is_empty()))),
                    ("Pages with one H1", Box::new(|r| pct(r, |p| p.h1.len() == 1))),
                    ("Pages with structured data", Box::new(|r| pct(r, |p| p.structured_data))),
                    ("Pages with 600+ words", Box::new(|r| pct(r, |p| p.word_count >= 600))),
                    (
                        "Internal links per page",
                        Box::new(|r| {
                            let ok: Vec<_> = r.pages.iter().filter(|p| p.is_html).collect();
                            format!("{:.0}", ok.iter().map(|p| p.internal_link_count).sum::<usize>() as f32 / ok.len().max(1) as f32)
                        }),
                    ),
                    ("HTTPS", Box::new(|r| yes(r.start_url.starts_with("https")).into())),
                    ("robots.txt / sitemap.xml", Box::new(|r| format!("{} / {}", yes(r.robots_txt), yes(r.sitemap_xml)))),
                ];
                for (label, f) in rows {
                    ui.label(RichText::new(label).color(MUTED));
                    for (_, r) in &res {
                        ui.label(f(r));
                    }
                    ui.end_row();
                }
            });
            });
        });
        ui.add_space(8.0);
        // Topic gap.
        let mine_report = res.iter().find(|(d, _)| d == &mine);
        let mine_terms = mine_report.map(|(_, r)| audit::topic_terms(&r.pages)).unwrap_or_default();
        let mut gap: std::collections::HashMap<String, (usize, usize)> = std::collections::HashMap::new();
        for (_, r) in res.iter().filter(|(d, _)| mine_report.is_some() && d != &mine) {
            for (t, n) in audit::topic_terms(&r.pages) {
                if !mine_terms.contains_key(&t) {
                    let e = gap.entry(t).or_default();
                    e.0 += 1;
                    e.1 += n;
                }
            }
        }
        let mut gap: Vec<(String, (usize, usize))> = gap.into_iter().filter(|(_, (_, n))| *n >= 2).collect();
        gap.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(b.1 .1.cmp(&a.1 .1)).then(a.0.cmp(&b.0)));
        let mut research: Option<String> = None;
        card(ui, "Topic gap — what competitors write about that you don't", 0.0, |ui| {
            if gap.is_empty() {
                ui.label(muted("No clear gaps found in the pages compared."));
            }
            ui.horizontal_wrapped(|ui| {
                for (t, (sites, pages)) in gap.iter().take(48) {
                    if ui.button(format!("{t}  ·  {pages}")).on_hover_text(format!("Used on {pages} competitor pages across {sites} site(s). Click to research keywords.")).clicked() {
                        research = Some(t.clone());
                    }
                }
            });
        });
        if let Some(t) = research {
            self.kw_seed = t;
            self.page = Page::KeywordResearch;
        }
    }


    // -----------------------------------------------------------------------------------------
    // Writing helper

    // -----------------------------------------------------------------------------------------
    // Google Search data (from a Search Console export)

    /// Brings a Search Console, Analytics or Ads download into the selected project.
    fn import_file(&mut self, path: &std::path::Path) {
        let idx = self.idx();
        if self.store.projects.get(idx).is_none() {
            return;
        }
        if logs::looks_like_log(path) {
            match logs::read(path) {
                Ok(r) => {
                    let p = &mut self.store.projects[idx];
                    self.status = format!("Read {} log lines: {} visits from Google", fmt_num(r.lines), fmt_num(r.google_hits));
                    match &mut p.logs {
                        Some(old) if !p.sample && !old.is_empty() && !old.files.iter().any(|f| r.files.contains(f)) => old.merge(r),
                        _ => p.logs = Some(r),
                    }
                    self.page = Page::Logs;
                    self.dirty = true;
                }
                Err(e) => self.status = e,
            }
            return;
        }
        let p = &mut self.store.projects[idx];
        let sample = p.sample;
        match sources::import_any(path) {
            Ok(sources::Imported::Search(d)) => {
                let full = !d.queries.is_empty() && !d.dates.is_empty();
                self.status = format!("Brought in {} searches and {} pages from Search Console", d.queries.len(), d.pages.len());
                match &mut p.search {
                    Some(old) if !full && !old.is_empty() && !sample => old.merge(d),
                    _ => p.search = Some(d),
                }
                self.gd_tab = 0;
            }
            Ok(sources::Imported::Analytics(d)) => {
                self.status = format!("Brought in Google Analytics: {} days, {} channels, {} pages", d.days.len(), d.channels.len(), d.pages.len());
                match &mut p.analytics {
                    Some(old) if !old.is_empty() && !sample => old.merge(d),
                    _ => p.analytics = Some(d),
                }
                self.gd_tab = 1;
            }
            Ok(sources::Imported::Ads(d)) => {
                self.status = format!("Brought in Google Ads: {} days, {} campaigns, {} keywords", d.days.len(), d.campaigns.len(), d.keywords.len());
                match &mut p.ads {
                    Some(old) if !old.is_empty() && !sample => old.merge(d),
                    _ => p.ads = Some(d),
                }
                self.gd_tab = 2;
            }
            Err(e) => {
                self.status = e;
                return;
            }
        }
        self.sc_rows = 25;
        self.page = Page::Search;
        self.dirty = true;
    }

    // -----------------------------------------------------------------------------------------
    // Google account work (sign-in, account lists, fetching, Google Sheets)

    fn start_g_job(&mut self, label: &str, ctx: &egui::Context, work: impl FnOnce(&AtomicBool) -> GResult + Send + 'static) {
        if self.g_job.is_some() {
            return;
        }
        let result = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let (r2, c2, ctx) = (result.clone(), cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let out = work(&c2);
            *r2.lock().unwrap() = Some(out);
            ctx.request_repaint();
        });
        self.g_job = Some(GJob { label: label.into(), result, cancel });
    }

    fn apply_google(&mut self, r: GResult) {
        match r {
            GResult::Volumes { project, result } => match result {
                Ok((known, ideas)) => {
                    if let Some(p) = self.store.projects.get_mut(project) {
                        for (k, m) in known.iter().chain(ideas.iter()) {
                            p.volumes.insert(k.clone(), m.clone());
                        }
                        let vols = &p.volumes;
                        for t in p.keywords.iter_mut() {
                            if let Some(m) = vols.get(&t.keyword.to_lowercase()) {
                                t.volume = Some(m.searches);
                            }
                        }
                        let max = ideas.iter().map(|(_, m)| m.searches).max().unwrap_or(1).max(1) as f32;
                        let mut added = 0;
                        for (k, m) in &ideas {
                            if !self.kw_ideas.iter().any(|i| &i.keyword == k) {
                                let pop = ((m.searches as f32 / max).sqrt() * 100.0) as u32;
                                self.kw_ideas.push(keywords::idea_from(k, pop, &self.kw_seed));
                                added += 1;
                            }
                        }
                        if added > 0 {
                            self.kw_source = "Search suggestions + Google Keyword Planner".into();
                        }
                        self.kw_by_searches = true;
                        self.status = format!("Google search figures for {} keywords, plus {added} new ideas", known.len() + ideas.len());
                        self.dirty = true;
                    }
                }
                Err(e) => self.status = e,
            },
            GResult::SignedIn(Ok(acc)) => {
                self.status = format!("Connected to Google as {}", if acc.email.is_empty() { "your account" } else { &acc.email });
                self.google = acc;
                self.google.save();
                self.g_show_setup = false;
            }
            GResult::SignedIn(Err(e)) => self.status = e,
            GResult::Lists { sites, props, ads } => {
                self.g_list_notes.clear();
                let mut note = |what: &str, e: String| self.g_list_notes.push(format!("{what}: {e}"));
                match sites {
                    Ok(v) => self.g_sites = v,
                    Err(e) => note("Search Console", e),
                }
                match props {
                    Ok(v) => self.g_props = v,
                    Err(e) => note("Analytics", e),
                }
                match ads {
                    Ok(v) => self.g_ads = v,
                    Err(e) => note("Google Ads", e),
                }
                // Pick the obvious Search Console property for a project that has none.
                let idx = self.idx();
                if let Some(p) = self.store.projects.get_mut(idx) {
                    if p.links.search_site.is_empty() {
                        let bare = p.domain.trim_start_matches("www.").to_lowercase();
                        if let Some(site) = self.g_sites.iter().find(|s| s.to_lowercase().contains(&bare)) {
                            p.links.search_site = site.clone();
                            self.dirty = true;
                        }
                    }
                }
                self.status = format!("Found {} Search Console sites, {} Analytics properties and {} Google Ads accounts", self.g_sites.len(), self.g_props.len(), self.g_ads.len());
            }
            GResult::Fetched { project, search, analytics, ads, sheet } => {
                let Some(p) = self.store.projects.get_mut(project) else { return };
                let mut got = Vec::new();
                let mut problems = Vec::new();
                if let Some(r) = search {
                    match r {
                        Ok(d) => {
                            got.push(format!("{} searches", d.queries.len()));
                            watch::push(&mut p.alerts, watch::search_changes(p.search.as_ref(), &d, &model::today()));
                            p.search = Some(d);
                        }
                        Err(e) => problems.push(format!("Search Console: {e}")),
                    }
                }
                if let Some(r) = analytics {
                    match r {
                        Ok(d) => {
                            got.push(format!("{} days of Analytics", d.days.len()));
                            p.analytics = Some(d);
                        }
                        Err(e) => problems.push(format!("Analytics: {e}")),
                    }
                }
                if let Some(r) = ads {
                    match r {
                        Ok(d) => {
                            got.push(format!("{} Ads campaigns", d.campaigns.len()));
                            p.ads = Some(d);
                        }
                        Err(e) => problems.push(format!("Google Ads: {e}")),
                    }
                }
                if let Some(r) = sheet {
                    match r {
                        Ok(sh) => {
                            got.push("the dashboard sheet updated".into());
                            p.links.sheet = Some(sh);
                        }
                        Err(e) => problems.push(format!("Google Sheets: {e}")),
                    }
                }
                self.dirty = true;
                self.status = match (got.is_empty(), problems.is_empty()) {
                    (_, true) => format!("Fetched {}", got.join(", ")),
                    (true, false) => problems.join(" · "),
                    (false, false) => format!("Fetched {}. Problems: {}", got.join(", "), problems.join(" · ")),
                };
            }
            GResult::Sheet(project, r) => match r {
                Ok(sh) => {
                    self.status = format!("Sent {} tables to Google Sheets", sh.tabs.len());
                    if let Some(p) = self.store.projects.get_mut(project) {
                        p.links.sheet = Some(sh);
                        self.dirty = true;
                    }
                }
                Err(e) => self.status = format!("Google Sheets: {e}"),
            },
        }
    }

    fn load_lists(&mut self, ctx: &egui::Context) {
        let acc = self.google.clone();
        self.start_g_job("Looking up your Google accounts…", ctx, move |_| {
            let token = match google::access_token(&acc) {
                Ok(t) => t,
                Err(e) => return GResult::Lists { sites: Err(e.clone()), props: Err(e.clone()), ads: Err(e) },
            };
            let skip = |what: &str| format!("not connected for {what} (reconnect with it ticked)");
            GResult::Lists {
                sites: if acc.can(google::SCOPE_SEARCH) { google::search_sites(&token) } else { Err(skip("Search Console")) },
                props: if acc.can(google::SCOPE_ANALYTICS) { google::analytics_properties(&token) } else { Err(skip("Analytics")) },
                ads: if !acc.can(google::SCOPE_ADS) {
                    Err(skip("Google Ads"))
                } else if acc.ads_developer_token.trim().is_empty() {
                    Err("add a developer token in the setup to read Google Ads".into())
                } else {
                    google::ads_accounts(&token, &acc.ads_developer_token)
                },
            }
        });
    }

    /// The facts the AI writer may use: the person's notes plus the business details.
    fn ai_facts(p: &Project) -> String {
        let b = &p.business;
        let mut f = Vec::new();
        if !p.ai_notes.trim().is_empty() {
            f.push(p.ai_notes.trim().to_string());
        }
        let place: Vec<&str> = [b.street.trim(), b.city.trim(), b.postcode.trim()].into_iter().filter(|x| !x.is_empty()).collect();
        if !place.is_empty() {
            f.push(format!("Address: {}", place.join(", ")));
        }
        if !b.phone.trim().is_empty() {
            f.push(format!("Phone: {}", b.phone.trim()));
        }
        if !b.category.trim().is_empty() {
            f.push(format!("Type of business: {}", b.category.trim()));
        }
        if !b.hours.trim().is_empty() {
            f.push(format!("Opening hours: {}", b.hours.trim().replace('\n', "; ")));
        }
        f.join("\n")
    }

    fn business_name(p: &Project) -> String {
        if p.business.name.trim().is_empty() { p.name.clone() } else { p.business.name.trim().to_string() }
    }

    /// Sends a request to the AI writer in the background.
    fn start_ai(&mut self, idx: usize, kind: AiKind, system: &'static str, prompt: String, max_tokens: u32, ctx: &egui::Context) {
        if self.ai_job.is_some() {
            return;
        }
        let slot: Slot<Result<String, String>> = Arc::new(Mutex::new(None));
        let (s2, settings, c2) = (slot.clone(), self.ai.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = ai::generate(&settings, system, &prompt, max_tokens);
            *s2.lock().unwrap() = Some(r);
            c2.request_repaint();
        });
        self.ai_job = Some(AiJob { project: idx, kind, slot });
        self.status = "The AI is writing…".into();
    }

    /// Puts what the AI wrote where it belongs, keeping the old text for Undo.
    fn apply_ai(&mut self, pi: usize, kind: AiKind, text: &str) {
        let Some(p) = self.store.projects.get_mut(pi) else { return };
        match kind {
            AiKind::Test => self.status = "The AI key works.".into(),
            AiKind::Draft | AiKind::Improve | AiKind::Titles => {
                let (title, meta, body) = ai::parse_draft(text);
                self.wr_undo = Some((pi, p.draft.clone()));
                if !title.is_empty() {
                    p.draft.title = title;
                }
                if !meta.is_empty() {
                    p.draft.meta = meta;
                }
                if kind != AiKind::Titles && !body.is_empty() {
                    p.draft.body = body;
                }
                let a = writing::analyze(&p.draft);
                self.status = match kind {
                    AiKind::Titles => "The AI suggested a title and description. Read them through before using them.".into(),
                    _ => format!("The AI wrote {} words (score {}). Read it through and fill in any [brackets].", a.words, a.score),
                };
                self.dirty = true;
            }
            AiKind::Display => {
                let (h, d) = ai::parse_ads(text);
                let long = ai::parse_long(text);
                if h.is_empty() && d.is_empty() && long.is_none() {
                    self.status = "The AI's ad text didn't fit Google's limits. Try again.".into();
                    return;
                }
                let dp = &mut p.display;
                self.dp_undo = Some((pi, dp.long_headline.clone(), dp.headlines.clone(), dp.descriptions.clone()));
                if let Some(l) = long {
                    dp.long_headline = l;
                }
                if !h.is_empty() {
                    dp.headlines = h.into_iter().take(display::HEADLINES).collect();
                }
                if !d.is_empty() {
                    dp.descriptions = d.into_iter().take(display::DESCRIPTIONS).collect();
                }
                dp.pad();
                self.status = "The AI wrote the display ad text. Check it before exporting.".into();
                self.dirty = true;
            }
            AiKind::Social(post_i) => {
                let Some(post) = p.social.posts.get_mut(post_i) else { return };
                let (body, tags) = ai::parse_social(text);
                if body.trim().is_empty() {
                    self.status = "The AI returned an empty post. Try again.".into();
                    return;
                }
                self.sm_undo = Some((pi, post_i, post.text.clone(), post.hashtags.clone()));
                post.text = body;
                post.hashtags = if post.platform == Platform::GoogleBusiness { String::new() } else { tags };
                self.status = "The AI wrote the post. Check it before posting.".into();
                self.dirty = true;
            }
            AiKind::Audience(per_i) => {
                let Some(parsed) = ai::parse_persona(text) else {
                    self.status = "The AI's persona answer couldn't be read. Try again.".into();
                    return;
                };
                let Some(cur) = p.audience.personas.get_mut(per_i) else { return };
                self.au_undo = Some((pi, per_i, cur.clone()));
                *cur = parsed;
                self.status = "The AI drafted this buyer persona. Review and adjust it.".into();
                self.dirty = true;
            }
            AiKind::Ads(gi) => {
                let Some(g) = p.ad_plan.groups.get_mut(gi) else { return };
                let (h, d) = ai::parse_ads(text);
                if h.is_empty() && d.is_empty() {
                    self.status = "The AI's ad text didn't fit Google's limits. Try again.".into();
                    return;
                }
                self.ab_undo = Some((pi, gi, g.headlines.clone(), g.descriptions.clone()));
                if !h.is_empty() {
                    g.headlines = h.into_iter().take(adplan::HEADLINES).collect();
                }
                if !d.is_empty() {
                    g.descriptions = d.into_iter().take(adplan::DESCRIPTIONS).collect();
                }
                g.pad();
                self.status = format!("The AI wrote {} headlines and {} descriptions. Check them before exporting.", g.filled_headlines().len(), g.filled_descriptions().len());
                self.dirty = true;
            }
        }
    }

    /// Checks every backlink of a project is still there, in the background.
    fn start_link_check(&mut self, idx: usize, ctx: &egui::Context) {
        if self.bl_job.is_some() {
            return;
        }
        let Some(p) = self.store.projects.get(idx) else { return };
        let job = Arc::new(Mutex::new(BacklinkJob::default()));
        let sources: Vec<String> = p.backlinks.iter().map(|b| b.source_url.clone()).collect();
        let (j2, ua, ctx, dom) = (job.clone(), self.ua(), ctx.clone(), p.domain.clone());
        job.lock().unwrap().total = sources.len();
        self.bl_changes = (Vec::new(), Vec::new());
        std::thread::spawn(move || {
            let agent = audit::agent(&ua);
            for (i, s) in sources.iter().enumerate() {
                let (st, anchor) = audit::check_backlink(&agent, s, &dom);
                let mut j = j2.lock().unwrap();
                j.results.push((i, st, anchor));
                j.done = i + 1;
                drop(j);
                ctx.request_repaint();
            }
            j2.lock().unwrap().finished = true;
            ctx.request_repaint();
        });
        self.bl_job = Some((idx, job));
    }

    /// Looks for new mentions of the project's brand, in the background.
    fn start_mentions(&mut self, idx: usize, ctx: &egui::Context) {
        if self.br_run.is_some() {
            return;
        }
        let Some(p) = self.store.projects.get(idx) else { return };
        let terms = p.brand.term_list();
        if terms.is_empty() {
            return;
        }
        let exclude: Vec<String> = p.brand.exclude.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
        let known: Vec<String> = p.brand.mentions.iter().map(|m| m.url.clone()).collect();
        self.br_notes.clear();
        self.br_run = Some((idx, mentions::start(terms, exclude, p.domain.clone(), known, self.kw_lang.clone(), self.ua(), ctx.clone())));
    }

    /// Runs whichever automatic check is due next (one at a time, while the app is open).
    fn run_auto_checks(&mut self, ctx: &egui::Context) {
        let today = model::today();
        for idx in 0..self.store.projects.len() {
            let p = &self.store.projects[idx];
            if !p.auto.on || p.sample {
                continue;
            }
            let a = p.auto.clone();
            let has_links = !p.backlinks.is_empty();
            let has_terms = !p.brand.term_list().is_empty();
            let has_google = self.google.connected() && (!p.links.search_site.is_empty() || p.links.analytics.is_some() || p.links.ads.is_some());
            let domain = p.domain.clone();
            if self.crawl.is_none() && watch::due(&a.last_audit, a.audit_days, &today) {
                self.store.projects[idx].auto.last_audit = today.clone();
                self.dirty = true;
                if let Ok(c) = audit::start_crawl(&domain, self.audit_max.max(50), &self.ua(), ctx.clone()) {
                    self.crawl = Some((idx, c));
                    self.status = format!("Automatic check: auditing {domain}…");
                    return;
                }
            }
            if has_links && self.bl_job.is_none() && watch::due(&a.last_links, a.links_days, &today) {
                self.store.projects[idx].auto.last_links = today.clone();
                self.dirty = true;
                self.start_link_check(idx, ctx);
                self.status = format!("Automatic check: checking {domain}'s backlinks…");
                return;
            }
            if has_terms && self.br_run.is_none() && watch::due(&a.last_mentions, a.mentions_days, &today) {
                self.store.projects[idx].auto.last_mentions = today.clone();
                self.dirty = true;
                self.start_mentions(idx, ctx);
                self.status = format!("Automatic check: looking for mentions of {domain}…");
                return;
            }
            if has_google && self.g_job.is_none() && watch::due(&a.last_google, a.google_days, &today) {
                self.store.projects[idx].auto.last_google = today.clone();
                self.dirty = true;
                self.fetch_google(idx, ctx);
                return;
            }
        }
    }

    /// Fetches everything the project is linked to, then refreshes its dashboard sheet if it has one.
    fn fetch_google(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(p) = self.store.projects.get(idx) else { return };
        let (acc, mut proj, days) = (self.google.clone(), p.clone(), self.g_days);
        self.start_g_job("Fetching from Google…", ctx, move |_| {
            let token = match google::access_token(&acc) {
                Ok(t) => t,
                Err(e) => return GResult::Fetched { project: idx, search: Some(Err(e)), analytics: None, ads: None, sheet: None },
            };
            let l = proj.links.clone();
            let search = (!l.search_site.is_empty()).then(|| google::fetch_search(&token, &l.search_site, days));
            let analytics = l.analytics.as_ref().map(|g| google::fetch_analytics(&token, g, days));
            let ads = l.ads.as_ref().map(|a| google::fetch_ads(&token, &acc.ads_developer_token, a, days));
            let sheet = l.sheet.as_ref().map(|sh| {
                if let Some(Ok(d)) = &search {
                    proj.search = Some(d.clone());
                }
                if let Some(Ok(d)) = &analytics {
                    proj.analytics = Some(d.clone());
                }
                if let Some(Ok(d)) = &ads {
                    proj.ads = Some(d.clone());
                }
                google::push_sheet(&token, Some(sh), &format!("SEO Studio — {}", proj.domain), &sources::dashboard_tabs(&proj))
            });
            GResult::Fetched { project: idx, search, analytics, ads, sheet }
        });
    }

    fn send_to_sheet(&mut self, idx: usize, ctx: &egui::Context) {
        let Some(p) = self.store.projects.get(idx) else { return };
        let (acc, proj) = (self.google.clone(), p.clone());
        self.start_g_job("Sending to Google Sheets…", ctx, move |_| {
            let r = google::access_token(&acc).and_then(|token| {
                let tabs = sources::dashboard_tabs(&proj);
                if tabs.is_empty() {
                    return Err("There's no data to send yet — fetch or bring in some first.".into());
                }
                google::push_sheet(&token, proj.links.sheet.as_ref(), &format!("SEO Studio — {}", proj.domain), &tabs)
            });
            GResult::Sheet(idx, r)
        });
    }

    /// Writes the dashboard tables as CSV files for Looker Studio's file upload, without an account.
    fn looker_files(&mut self, idx: usize) {
        let p = &self.store.projects[idx];
        let tabs = sources::dashboard_tabs(p);
        if tabs.is_empty() {
            self.status = "There's no data to save yet.".into();
            return;
        }
        let base = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join(format!("looker-studio-{}-{}", p.domain.replace(['/', ':'], "-"), model::today()));
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status = format!("Couldn't make the folder: {e}");
            return;
        }
        for (name, rows) in &tabs {
            let text: String = rows
                .iter()
                .map(|r| r.iter().map(|v| csv_field(&match v { serde_json::Value::String(s) => s.clone(), o => o.to_string() })).collect::<Vec<_>>().join(",") + "\n")
                .collect();
            let _ = std::fs::write(dir.join(format!("{name}.csv")), text);
        }
        crate::report::open_file(&dir);
        self.status = format!("Saved {} files for Looker Studio in {}", tabs.len(), dir.display());
    }

    // -----------------------------------------------------------------------------------------
    // Google Data page (Search Console, Analytics, Ads)

    fn page_google(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else {
            ui.label("Create a project to get started.");
            return;
        };
        let have = [
            p.search.as_ref().is_some_and(|d| !d.is_empty()),
            p.analytics.as_ref().is_some_and(|d| !d.is_empty()),
            p.ads.as_ref().is_some_and(|d| !d.is_empty()),
        ];
        let linked = !p.links.search_site.is_empty() || p.links.analytics.is_some() || p.links.ads.is_some();
        let mut fetch = false;
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Search Console", "Analytics", "Google Ads"].iter().enumerate() {
                let label = RichText::new(format!("{} {name}", if have[i] { "●" } else { "○" })).strong();
                if ui.selectable_label(self.gd_tab == i as u8, label).clicked() {
                    self.gd_tab = i as u8;
                    self.gd_rows = 25;
                    self.sc_rows = 25;
                }
            }
            ui.separator();
            if let Some(j) = &self.g_job {
                ui.spinner();
                ui.label(muted(&j.label));
            } else if self.google.connected() && linked {
                if ui.button("⟳ Fetch latest").on_hover_text("Fetch from your linked Google accounts").clicked() {
                    fetch = true;
                }
            }
            if ui.button("🔌 Connections").clicked() {
                self.page = Page::Connect;
            }
        });
        ui.add_space(6.0);
        if fetch {
            let ctx = ui.ctx().clone();
            self.fetch_google(idx, &ctx);
        }
        match self.gd_tab {
            1 => self.analytics_tab(ui),
            2 => self.ads_tab(ui),
            _ => self.search_tab(ui),
        }
    }

    /// What to do when a source has no data yet: connect, or bring in a download.
    fn no_google_data(&mut self, ui: &mut egui::Ui, kind: u8, intro: &str) {
        let mut import: Option<PathBuf> = None;
        let mut go_connect = false;
        card(ui, "Bring in your real Google data", 0.0, |ui| {
            ui.label(intro);
            ui.add_space(8.0);
            let nc = ncols(ui, 2, 330.0);
            ui.columns(nc, |c| {
                c[0].label(RichText::new("Connect your account").strong());
                c[0].label(muted("Sign in once with the Google account that has access, pick the site, property or Ads account for this project, and fetch the latest whenever you like."));
                c[0].add_space(4.0);
                if primary_button(&mut c[0], "🔌 Connect Google accounts").clicked() {
                    go_connect = true;
                }
                let ui = &mut c[1 % nc];
                ui.label(RichText::new("Or bring in a download").strong());
                self.uploads_ui(ui, &mut import, kind);
            });
        });
        if go_connect {
            self.page = Page::Connect;
        }
        if let Some(path) = import {
            self.import_file(&path);
        }
    }

    /// How to download a report from Google, plus the matching files found in Downloads.
    fn uploads_ui(&mut self, ui: &mut egui::Ui, import: &mut Option<PathBuf>, kind: u8) {
        let steps: &[&str] = match kind {
            1 => &[
                "In Google Analytics open Reports → Acquisition → Traffic acquisition (or Pages and screens).",
                "Set the date range, then Share this report (top right) → Download File → Download CSV.",
            ],
            2 => &[
                "In Google Ads open Campaigns (or Keywords), set the date range.",
                "Press Download (the ⬇ icon) → .csv. A Day segment gives a daily chart.",
            ],
            _ => &["In Search Console open Performance, set the date range (3 months works well).", "Press Export (top right) → Download CSV."],
        };
        for (i, st) in steps.iter().enumerate() {
            ui.label(RichText::new(format!("{}.  {st}", i + 1)).color(TEXT));
        }
        ui.label(RichText::new(format!("{}.  Drop the file onto this window, or pick it below.", steps.len() + 1)).color(TEXT));
        let link = match kind {
            1 => ("Open Google Analytics ↗", "https://analytics.google.com/"),
            2 => ("Open Google Ads ↗", "https://ads.google.com/"),
            _ => ("Open Search Console ↗", "https://search.google.com/search-console/performance/search-analytics"),
        };
        ui.hyperlink_to(link.0, link.1);
        ui.add_space(4.0);
        let found = self.sc_found.get_or_insert_with(search::find_exports).clone();
        if found.is_empty() {
            ui.label(muted("No Google downloads found in your Downloads folder yet."));
        }
        for f in &found {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Bring in").clicked() {
                    *import = Some(f.clone());
                }
                ui.label(shorten(&f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), 48));
            });
        }
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.sc_path).hint_text("or paste the file's location").desired_width(fitw(ui, 260.0)));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("Bring in file").clicked() || enter) && !self.sc_path.trim().is_empty() {
                *import = Some(PathBuf::from(self.sc_path.trim().trim_matches(['"', '\''])));
            }
            if ui.button("↻").on_hover_text("Look in Downloads again").clicked() {
                self.sc_found = None;
            }
        });
    }

    fn analytics_tab(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let p = &self.store.projects[idx];
        let Some(d) = p.analytics.clone().filter(|d| !d.is_empty()) else {
            let text = format!("Google Analytics shows how many people visit {}, where they come from and what they do. Connect it or bring in a download.", p.domain);
            self.no_google_data(ui, 1, &text);
            return;
        };
        let t = d.totals();
        ui.label(muted(format!("From {} · {} · brought in {}", d.source, d.period_label(), d.imported)));
        ui.add_space(4.0);
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Sessions", 92.0, |ui| big_number(ui, &fmt_num(t.sessions), "visits to the site", ACCENT));
            card(&mut c[1 % nc], "Users", 92.0, |ui| big_number(ui, &fmt_num(t.users), "people (roughly)", BLUE));
            card(&mut c[2 % nc], "Engagement rate", 92.0, |ui| big_number(ui, &format!("{:.0}%", t.engagement * 100.0), "visits that weren't a quick exit", ACCENT_2));
            card(&mut c[3 % nc], "Key events", 92.0, |ui| {
                let extra = if t.revenue > 0.0 { format!("revenue {}", sources::money_number(t.revenue)) } else { "sign-ups, orders, calls…".into() };
                big_number(ui, &fmt_num(t.conversions.round() as u64), &extra, GREEN)
            });
        });
        ui.add_space(8.0);
        let organic = d.organic_sessions();
        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Sessions per day", 220.0, |ui| line_chart(ui, &d.days.iter().map(|r| (r.key.clone(), r.sessions as f32)).collect::<Vec<_>>(), 180.0, ACCENT, false, ""));
            card(&mut c[1 % nc], "Where visits come from", 220.0, |ui| {
                if d.channels.is_empty() {
                    ui.label(muted("Bring in the Traffic acquisition report to see channels."));
                }
                let total = t.sessions.max(1) as f32;
                for r in d.channels.iter().take(7) {
                    ui.horizontal(|ui| {
                        ui.add_sized([120.0, 18.0], egui::Label::new(RichText::new(&r.key).color(TEXT)).truncate());
                        let share = (r.sessions as f32 / total * 100.0).round() as u32;
                        meter(ui, share, fitw(ui, 130.0), if r.key == "Organic Search" { GREEN } else { ACCENT });
                        ui.label(muted(format!("{} · {share}%", fmt_num(r.sessions))));
                    });
                }
                if let Some(o) = organic {
                    ui.add_space(4.0);
                    ui.label(muted(format!("Organic Search (unpaid Google and other search) brought {:.0}% of visits.", o as f32 / total * 100.0)));
                }
            });
        });
        ui.add_space(8.0);
        card(ui, "Landing pages", 0.0, |ui| {
            if d.pages.is_empty() {
                ui.label(muted("Bring in the Landing page report to see which pages people arrive on."));
                return;
            }
            egui::ScrollArea::horizontal().id_salt("ga_pages").show(ui, |ui| {
                egui::Grid::new("ga_pages_grid").striped(true).num_columns(5).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Page", "Sessions", "Users", "Engagement", "Key events"] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for r in d.pages.iter().take(self.gd_rows) {
                        ui.label(RichText::new(shorten(&r.key, 56)).color(TEXT)).on_hover_text(&r.key);
                        ui.label(fmt_num(r.sessions));
                        ui.label(fmt_num(r.users));
                        ui.label(format!("{:.0}%", r.engagement * 100.0));
                        ui.label(format!("{:.0}", r.conversions));
                        ui.end_row();
                    }
                });
            });
            if d.pages.len() > self.gd_rows && ui.button(format!("Show more ({} left)", d.pages.len() - self.gd_rows)).clicked() {
                self.gd_rows += 50;
            }
        });
        self.remove_source_button(ui, idx, 1);
    }

    fn ads_tab(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let p = &self.store.projects[idx];
        let Some(d) = p.ads.clone().filter(|d| !d.is_empty()) else {
            let text = format!("Google Ads shows what's spent on paid search for {}, the clicks and conversions it brings, and which keywords cost most. Connect it or bring in a download.", p.domain);
            self.no_google_data(ui, 2, &text);
            return;
        };
        let organic = p.search.clone();
        let t = d.totals();
        ui.label(muted(format!("From {} · {} · brought in {}", d.source, d.period_label(), d.imported)));
        ui.add_space(4.0);
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Cost", 92.0, |ui| big_number(ui, &d.money(t.cost), &format!("{} clicks", fmt_num(t.clicks)), RED));
            card(&mut c[1 % nc], "Cost per click", 92.0, |ui| big_number(ui, &d.money(t.cpc()), &format!("{} impressions", fmt_num(t.impressions)), TEXT));
            card(&mut c[2 % nc], "Conversions", 92.0, |ui| {
                let sub = t.cost_per_conversion().map(|c| format!("{} each", d.money(c))).unwrap_or("none recorded".into());
                big_number(ui, &format!("{:.0}", t.conversions), &sub, GREEN)
            });
            card(&mut c[3 % nc], "Return on spend", 92.0, |ui| {
                let roas = if t.cost > 0.0 && t.value > 0.0 { format!("{:.1}×", t.value / t.cost) } else { "–".into() };
                big_number(ui, &roas, &format!("conversion value {}", d.money(t.value)), ACCENT)
            });
        });
        ui.add_space(8.0);
        if !d.days.is_empty() {
            card(ui, "Paid clicks per day", 220.0, |ui| line_chart(ui, &d.days.iter().map(|r| (r.key.clone(), r.clicks as f32)).collect::<Vec<_>>(), 180.0, ORANGE, false, ""));
            ui.add_space(8.0);
        }
        let table = |ui: &mut egui::Ui, id: &str, first: &str, rows: &[sources::AdsRow], n: usize| {
            egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| {
                egui::Grid::new(id).striped(true).num_columns(6).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in [first, "Clicks", "Impressions", "Cost", "Conversions", "Cost / conv."] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for r in rows.iter().take(n) {
                        ui.label(RichText::new(shorten(&r.key, 44)).color(TEXT)).on_hover_text(&r.key);
                        ui.label(fmt_num(r.clicks));
                        ui.label(fmt_num(r.impressions));
                        ui.label(d.money(r.cost));
                        ui.label(format!("{:.1}", r.conversions));
                        ui.label(if r.conversions > 0.0 { d.money(r.cost / r.conversions) } else { "–".into() });
                        ui.end_row();
                    }
                });
            });
        };
        if !d.campaigns.is_empty() {
            card(ui, "Campaigns", 0.0, |ui| table(ui, "ads_campaigns", "Campaign", &d.campaigns, 30));
            ui.add_space(8.0);
        }
        if !d.keywords.is_empty() {
            card(ui, "Keywords", 0.0, |ui| table(ui, "ads_keywords", "Keyword", &d.keywords, self.gd_rows));
            if d.keywords.len() > self.gd_rows && ui.button(format!("Show more keywords ({} left)", d.keywords.len() - self.gd_rows)).clicked() {
                self.gd_rows += 50;
            }
            ui.add_space(8.0);
        }
        // Paid keywords the site already ranks near the top for without paying.
        if let Some(g) = organic.filter(|g| !g.queries.is_empty()) {
            let overlap: Vec<(&sources::AdsRow, f32)> = d.keywords.iter().filter_map(|k| g.position_of(&k.key).filter(|p| *p <= 3.5).map(|p| (k, p))).collect();
            card(ui, "Paying for searches you already win", 0.0, |ui| {
                if overlap.is_empty() {
                    ui.label(muted("None of the paid keywords are in the top three of Google's unpaid results yet."));
                    return;
                }
                ui.label(muted("You also appear near the top of the unpaid results for these. Test lowering their bids to see whether the clicks come anyway."));
                ui.add_space(4.0);
                egui::Grid::new("ads_overlap").striped(true).num_columns(3).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Keyword", "Unpaid position", "Spent on ads"] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for (k, pos) in overlap.iter().take(12) {
                        ui.label(RichText::new(&k.key).color(TEXT));
                        ui.label(RichText::new(format!("{pos:.1}")).color(GREEN));
                        ui.label(d.money(k.cost));
                        ui.end_row();
                    }
                });
            });
        }
        self.remove_source_button(ui, idx, 2);
    }

    fn remove_source_button(&mut self, ui: &mut egui::Ui, idx: usize, kind: u8) {
        ui.add_space(8.0);
        let mut import = None;
        let mut remove = false;
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(muted("Fetch the latest on the Connections page, or drop a newer download here."));
                if ui.small_button("Remove this data").clicked() {
                    remove = true;
                }
            });
            egui::CollapsingHeader::new("Bring in another download").id_salt(("more", kind)).show(ui, |ui| self.uploads_ui(ui, &mut import, kind));
        });
        if remove {
            let p = &mut self.store.projects[idx];
            match kind {
                1 => p.analytics = None,
                _ => p.ads = None,
            }
            self.dirty = true;
        }
        if let Some(path) = import {
            self.import_file(&path);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Connections page

    fn page_connect(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let idx = self.idx();
        let connected = self.google.connected();
        let busy = self.g_job.is_some();
        let mut connect = false;
        let mut disconnect = false;
        let mut lists = false;
        let mut fetch = false;
        let mut sheet = false;
        let mut files = false;
        let mut save_acc = false;
        let mut open: Option<String> = None;

        if let Some(j) = &self.g_job {
            let mut cancel = false;
            egui::Frame::new().fill(Color32::from_rgb(232, 246, 243)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(&j.label).strong());
                    if j.label.starts_with("Waiting") {
                        ui.label(muted("Finish signing in in your web browser."));
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
            if cancel {
                j.cancel.store(true, Ordering::Relaxed);
            }
            ui.add_space(8.0);
        }

        // 1. The Google account.
        card(ui, "Google account", 0.0, |ui| {
            if connected {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("●").color(GREEN));
                    ui.label(RichText::new(format!("Connected as {}", if self.google.email.is_empty() { "your Google account" } else { &self.google.email })).strong());
                    ui.label(muted(format!("since {}", self.google.connected_on)));
                });
                ui.horizontal_wrapped(|ui| {
                    for (scope, name) in [(google::SCOPE_SEARCH, "Search Console"), (google::SCOPE_ANALYTICS, "Analytics"), (google::SCOPE_ADS, "Google Ads"), (google::SCOPE_SHEETS, "Google Sheets")] {
                        let on = self.google.can(scope);
                        pill(ui, &format!("{} {name}", if on { "✔" } else { "–" }), if on { ACCENT } else { MUTED });
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("⟳ Load my sites and accounts")).clicked() {
                        lists = true;
                    }
                    if ui.button("Change setup / reconnect").clicked() {
                        self.g_show_setup = !self.g_show_setup;
                    }
                    if ui.button("Disconnect").clicked() {
                        disconnect = true;
                    }
                });
            } else {
                ui.label("Sign in with the Google account that can see your (or your clients') Search Console, Analytics and Ads. You'll see every site, property and Ads account it has access to.");
            }
            if !connected || self.g_show_setup {
                ui.add_space(6.0);
                egui::CollapsingHeader::new(RichText::new("First time? Set up Google access (once, about 10 minutes)").strong()).id_salt("g_setup").default_open(!self.google.has_setup()).show(ui, |ui| {
                    let step = |ui: &mut egui::Ui, n: u32, text: &str| {
                        ui.label(RichText::new(format!("{n}.  {text}")).color(TEXT));
                    };
                    step(ui, 1, "Open Google Cloud and create a project (any name, e.g. \"SEO Studio\").");
                    ui.hyperlink_to("      Open Google Cloud console ↗", "https://console.cloud.google.com/projectcreate");
                    step(ui, 2, "In APIs & Services → Library, enable: Google Search Console API, Google Analytics Data API, Google Analytics Admin API, Google Ads API and Google Sheets API.");
                    ui.hyperlink_to("      Open the API Library ↗", "https://console.cloud.google.com/apis/library");
                    step(ui, 3, "Open Google Auth Platform → Branding, fill in the app name and your email, choose External. Under Audience add your Google address as a test user.");
                    ui.label(muted("      While the app is in Testing, Google signs it out after 7 days. Press Publish app under Audience to stay connected (Google shows an \"unverified app\" notice you can continue past, as it's your own)."));
                    step(ui, 4, "Under Clients → Create client, choose Desktop app. Copy the Client ID and Client secret into the boxes below.");
                    ui.hyperlink_to("      Open Google Auth Platform ↗", "https://console.cloud.google.com/auth/clients");
                    step(ui, 5, "Google Ads only: in your Ads manager account, open Admin → API Center and copy the developer token (Google approves it first).");
                });
                ui.add_space(4.0);
                egui::Grid::new("g_creds").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    ui.label("Client ID");
                    save_acc |= ui.add(egui::TextEdit::singleline(&mut self.google.client_id).hint_text("…apps.googleusercontent.com").desired_width(fitw(ui, 380.0))).changed();
                    ui.end_row();
                    ui.label("Client secret");
                    save_acc |= ui.add(egui::TextEdit::singleline(&mut self.google.client_secret).password(true).hint_text("GOCSPX-…").desired_width(fitw(ui, 380.0))).changed();
                    ui.end_row();
                    ui.label("Ads developer token");
                    save_acc |= ui.add(egui::TextEdit::singleline(&mut self.google.ads_developer_token).password(true).hint_text("optional, for Google Ads").desired_width(fitw(ui, 380.0))).changed();
                    ui.end_row();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(muted("Ask for:"));
                    ui.checkbox(&mut self.g_services.search, "Search Console");
                    ui.checkbox(&mut self.g_services.analytics, "Analytics");
                    ui.checkbox(&mut self.g_services.ads, "Google Ads");
                    ui.checkbox(&mut self.g_services.sheets, "Google Sheets (for Looker Studio)");
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!busy && self.google.has_setup(), egui::Button::new(RichText::new("🔑 Connect with Google").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                        connect = true;
                    }
                    ui.label(muted("Your browser opens Google's own sign-in. The access is kept only on this computer."));
                });
            }
        });
        ui.add_space(8.0);

        // 2. This project's accounts.
        let Some(p) = self.store.projects.get(idx) else { return };
        let pname = p.name.clone();
        let mut links = p.links.clone();
        let (has_search, has_ga, has_ads) = (p.search.is_some(), p.analytics.is_some(), p.ads.is_some());
        let mut links_changed = false;
        card(ui, &format!("{pname}: linked accounts"), 0.0, |ui| {
            if !connected {
                ui.label(muted("Connect a Google account above to pick from your sites and accounts. You can still bring in downloads on the Google Data page."));
            } else if self.g_sites.is_empty() && self.g_props.is_empty() && self.g_ads.is_empty() {
                ui.label(muted("Press \"Load my sites and accounts\" above to choose from them, or type a Search Console property."));
            }
            for n in &self.g_list_notes {
                ui.label(RichText::new(n).size(12.0).color(ORANGE));
            }
            ui.add_space(4.0);
            egui::Grid::new("g_links").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(RichText::new("Search Console").strong());
                ui.horizontal_wrapped(|ui| {
                    if self.g_sites.is_empty() {
                        links_changed |= ui.add(egui::TextEdit::singleline(&mut links.search_site).hint_text("https://www.example.com/ or sc-domain:example.com").desired_width(fitw(ui, 320.0))).changed();
                    } else {
                        egui::ComboBox::from_id_salt("g_site").width(fitw(ui, 320.0)).selected_text(if links.search_site.is_empty() { "Choose a site…" } else { &links.search_site }).show_ui(ui, |ui| {
                            links_changed |= ui.selectable_value(&mut links.search_site, String::new(), "None").changed();
                            for site in &self.g_sites {
                                links_changed |= ui.selectable_value(&mut links.search_site, site.clone(), site).changed();
                            }
                        });
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Analytics").strong());
                let ga_name = links.analytics.as_ref().map(|g| g.name.clone()).unwrap_or_else(|| "Choose a property…".into());
                egui::ComboBox::from_id_salt("g_prop").width(fitw(ui, 320.0)).selected_text(shorten(&ga_name, 48)).show_ui(ui, |ui| {
                    links_changed |= ui.selectable_value(&mut links.analytics, None, "None").changed();
                    for g in &self.g_props {
                        links_changed |= ui.selectable_value(&mut links.analytics, Some(g.clone()), format!("{} ({})", g.name, g.property_id)).changed();
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Google Ads").strong());
                let ads_name = links.ads.as_ref().map(|a| format!("{} ({})", a.name, a.pretty_id())).unwrap_or_else(|| "Choose an account…".into());
                egui::ComboBox::from_id_salt("g_ads").width(fitw(ui, 320.0)).selected_text(shorten(&ads_name, 48)).show_ui(ui, |ui| {
                    links_changed |= ui.selectable_value(&mut links.ads, None, "None").changed();
                    for a in &self.g_ads {
                        links_changed |= ui.selectable_value(&mut links.ads, Some(a.clone()), format!("{} ({})", a.name, a.pretty_id())).changed();
                    }
                });
                ui.end_row();
                ui.label(RichText::new("Period").strong());
                ui.horizontal_wrapped(|ui| {
                    for d in [28u32, 90, 180, 365] {
                        if ui.selectable_label(self.g_days == d, format!("{d} days")).clicked() {
                            self.g_days = d;
                        }
                    }
                });
                ui.end_row();
            });
            ui.add_space(6.0);
            let any = !links.search_site.is_empty() || links.analytics.is_some() || links.ads.is_some();
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(connected && any && !busy, egui::Button::new(RichText::new("⟳ Fetch latest data").color(Color32::WHITE)).fill(ACCENT)).clicked() {
                    fetch = true;
                }
                let have: Vec<&str> = [(has_search, "Search Console"), (has_ga, "Analytics"), (has_ads, "Ads")].iter().filter(|(h, _)| *h).map(|(_, n)| *n).collect();
                ui.label(muted(if have.is_empty() { "No Google data in this project yet.".to_string() } else { format!("Has data from {}. See it on the Google Data page.", have.join(", ")) }));
            });
        });
        ui.add_space(8.0);

        // 3. Looker Studio.
        card(ui, "Live client dashboards in Looker Studio", 0.0, |ui| {
            ui.label("Looker Studio (Google's free dashboard tool) turns this data into a report you can share with a client by link, and it keeps itself up to date.");
            ui.add_space(6.0);
            ui.label(RichText::new("Straight from Google — always live").strong());
            ui.label(muted("Opens a new Looker Studio report already wired to the account. Anyone you share it with sees the latest figures."));
            ui.horizontal_wrapped(|ui| {
                let name = format!("{pname} — SEO dashboard");
                if ui.add_enabled(!links.search_site.is_empty(), egui::Button::new("Search Console report ↗")).on_disabled_hover_text("Choose a Search Console site above").clicked() {
                    open = Some(google::looker_search(&name, &links.search_site));
                }
                if ui.add_enabled(links.analytics.is_some(), egui::Button::new("Analytics report ↗")).on_disabled_hover_text("Choose an Analytics property above").clicked() {
                    open = links.analytics.as_ref().map(|g| google::looker_analytics(&name, g));
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Everything in one dashboard").strong());
            ui.label(muted("SEO Studio keeps a Google Sheet with this project's Search Console, Analytics, Ads, rankings and site health. Looker Studio reads the sheet, and each Fetch updates it."));
            ui.horizontal_wrapped(|ui| {
                let can = connected && self.google.can(google::SCOPE_SHEETS);
                let label = if links.sheet.is_some() { "⟳ Update the Google Sheet" } else { "📄 Make the Google Sheet" };
                if ui.add_enabled(can && !busy, egui::Button::new(label)).on_disabled_hover_text("Connect with Google Sheets ticked").clicked() {
                    sheet = true;
                }
                if let Some(sh) = &links.sheet {
                    ui.hyperlink_to("Open the sheet ↗", &sh.url);
                    ui.label(muted(format!("updated {}", sh.updated)));
                }
            });
            if let Some(sh) = links.sheet.clone() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Template report");
                    links_changed |= ui.add(egui::TextEdit::singleline(&mut links.looker_template).hint_text("optional: your Looker Studio template's address").desired_width(fitw(ui, 300.0))).changed();
                });
                if links.looker_template.trim().is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Start from table");
                        let cur = sh.tabs.get(self.g_sheet_tab).map(|t| t.0.clone()).unwrap_or_default();
                        egui::ComboBox::from_id_salt("g_tab").selected_text(cur).show_ui(ui, |ui| {
                            for (i, (n, _)) in sh.tabs.iter().enumerate() {
                                ui.selectable_value(&mut self.g_sheet_tab, i, n);
                            }
                        });
                    });
                    ui.label(muted("Add the other tables inside Looker with Add data → Google Sheets."));
                } else {
                    ui.label(muted(format!(
                        "The template's data sources are filled in order: {}.",
                        sh.tabs.iter().enumerate().map(|(i, (n, _))| format!("ds{i} = {n}")).collect::<Vec<_>>().join(", ")
                    )));
                }
                if primary_button(ui, "📊 Create the Looker Studio report ↗").clicked() {
                    open = Some(google::looker_sheet(&format!("{pname} — SEO dashboard"), &links.looker_template, &sh, self.g_sheet_tab));
                }
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Client's dashboard address");
                links_changed |= ui.add(egui::TextEdit::singleline(&mut links.looker_report).hint_text("paste it here once it's made, to keep it with the project").desired_width(fitw(ui, 300.0))).changed();
                if !links.looker_report.trim().is_empty() && ui.small_button("Open ↗").clicked() {
                    open = Some(links.looker_report.trim().to_string());
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("⬇ Save files for Looker Studio").on_hover_text("CSV files for Looker Studio's File upload, no Google sign-in needed").clicked() {
                    files = true;
                }
                ui.label(muted("Without a connection: upload these in Looker Studio with Add data → File upload (they don't update by themselves)."));
            });
        });

        // The AI writer's key.
        ui.add_space(8.0);
        let mut ai_save = false;
        let mut ai_remove = false;
        let mut ai_test = false;
        card(ui, "✨ AI writing", 0.0, |ui| {
            if self.ai.ready() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("●").color(GREEN));
                    ui.label(RichText::new(format!("AI key added ({})", self.ai.masked())).strong());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Model");
                    ai_save |= ui.add(egui::TextEdit::singleline(&mut self.ai.model).desired_width(200.0)).on_hover_text("Leave as it is unless you know you want another").changed();
                    if ui.add_enabled(self.ai_job.is_none(), egui::Button::new("Test the key")).clicked() {
                        ai_test = true;
                    }
                    if ui.button("Remove key").clicked() {
                        ai_remove = true;
                    }
                });
                ui.label(muted("Used by the AI writer in Writing Helper and Ad Builder. Your keyword, draft and business facts go to the AI company to be written; nothing else does."));
            } else {
                ui.label("The AI writer drafts articles, improves them and writes ad text, using your own key from the AI company (Anthropic). You pay them per use: usually a few pence an article.");
                ui.label(RichText::new("1.  Create an account and add a little credit.  2.  Under API keys, create a key.  3.  Paste it here.").color(TEXT));
                ui.hyperlink_to("Open the Anthropic console ↗", "https://console.anthropic.com/settings/keys");
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.ai_key_input).password(true).hint_text("sk-ant-…").desired_width(fitw(ui, 320.0)));
                    if ui.add_enabled(!self.ai_key_input.trim().is_empty(), egui::Button::new("Save key")).clicked() {
                        ai_save = true;
                    }
                });
                ui.label(muted("The key is kept in a private file on this computer, never in projects or reports."));
            }
        });
        if ai_save && !self.ai_key_input.trim().is_empty() {
            self.ai.api_key = std::mem::take(&mut self.ai_key_input).trim().to_string();
            ai_test = true;
        }
        if ai_save || ai_remove {
            if ai_remove {
                self.ai.api_key.clear();
            }
            if self.persist {
                if let Err(e) = self.ai.save() {
                    self.status = format!("Couldn't save the AI key: {e}");
                }
            }
            if ai_remove {
                self.status = "AI key removed".into();
            }
        }
        if ai_test {
            self.start_ai(idx, AiKind::Test, "Reply with the single word OK.", "Say OK.".into(), 5, &ctx);
        }

        // DataForSEO API connection.
        ui.add_space(8.0);
        let mut dfs_save = false;
        let mut dfs_remove = false;
        let mut dfs_test = false;
        card(ui, "📡 DataForSEO (audience, traffic & competitor database)", 0.0, |ui| {
            if self.dfs.ready() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("●").color(GREEN));
                    ui.label(RichText::new(format!("DataForSEO connected ({})", self.dfs.masked_login())).strong());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Market");
                    egui::ComboBox::from_id_salt("dfs_loc").selected_text(self.dfs.location_name()).show_ui(ui, |ui| {
                        for (code, name, lang) in dataforseo::LOCATIONS {
                            if ui.selectable_label(self.dfs.location_code == code, name).clicked() {
                                self.dfs.location_code = code;
                                self.dfs.language_code = lang.into();
                                dfs_save = true;
                            }
                        }
                    });
                    if ui.add_enabled(self.dfs_test_job.is_none(), egui::Button::new("Test connection")).clicked() {
                        dfs_test = true;
                    }
                    if self.dfs_test_job.is_some() {
                        ui.spinner();
                    }
                    if ui.button("Remove login").clicked() {
                        dfs_remove = true;
                    }
                });
                ui.label(muted("Used by Audience Analysis to pull estimated organic & paid traffic, top audience keywords with real search volumes, search intent and competing domains for any website (yours or a competitor's)."));
            } else {
                ui.label("Connect your own DataForSEO account to pull market-wide traffic estimates, ranked audience keywords, search intent and competitor overlap for any website — no GA4 access required. DataForSEO is pay-as-you-go (usually a few pence per lookup).");
                ui.label(RichText::new("1.  Create a DataForSEO account and add a little credit.  2.  Open API Access to copy your Login (email) and API Password.  3.  Paste them below.").color(TEXT));
                ui.hyperlink_to("Open DataForSEO API Access ↗", "https://app.dataforseo.com/api-access");
                ui.add_space(4.0);
                egui::Grid::new("dfs_creds").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label("Login (email)");
                    ui.add(egui::TextEdit::singleline(&mut self.dfs_login_input).hint_text("you@example.com").desired_width(fitw(ui, 280.0)));
                    ui.end_row();
                    ui.label("API password");
                    ui.add(egui::TextEdit::singleline(&mut self.dfs_pass_input).password(true).hint_text("API password from DataForSEO").desired_width(fitw(ui, 280.0)));
                    ui.end_row();
                    ui.label("Default market");
                    egui::ComboBox::from_id_salt("dfs_loc_new").selected_text(self.dfs.location_name()).show_ui(ui, |ui| {
                        for (code, name, lang) in dataforseo::LOCATIONS {
                            if ui.selectable_label(self.dfs.location_code == code, name).clicked() {
                                self.dfs.location_code = code;
                                self.dfs.language_code = lang.into();
                            }
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(4.0);
                let ready_in = !self.dfs_login_input.trim().is_empty() && !self.dfs_pass_input.trim().is_empty();
                if ui.add_enabled(ready_in, egui::Button::new("Save & test DataForSEO")).clicked() {
                    dfs_save = true;
                    dfs_test = true;
                }
                ui.label(muted("Your login and API password stay in a private file on this computer, never in projects or reports."));
            }
        });
        if dfs_save {
            if !self.dfs_login_input.trim().is_empty() && !self.dfs_pass_input.trim().is_empty() {
                self.dfs.login = std::mem::take(&mut self.dfs_login_input).trim().to_string();
                self.dfs.password = std::mem::take(&mut self.dfs_pass_input).trim().to_string();
            }
            if self.persist {
                if let Err(e) = self.dfs.save() {
                    self.status = format!("Couldn't save DataForSEO login: {e}");
                }
            }
        }
        if dfs_remove {
            self.dfs.login.clear();
            self.dfs.password.clear();
            if self.persist {
                let _ = self.dfs.save();
            }
            self.status = "DataForSEO login removed".into();
        }
        if dfs_test && self.dfs.ready() {
            let slot: Slot<Result<String, String>> = Arc::new(Mutex::new(None));
            let (s2, cfg, c2) = (slot.clone(), self.dfs.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = dataforseo::test_connection(&cfg);
                *s2.lock().unwrap() = Some(r);
                c2.request_repaint();
            });
            self.dfs_test_job = Some(slot);
            self.status = "Testing DataForSEO connection…".into();
        }

        // MCP server & standalone section skills.
        ui.add_space(8.0);
        let mcp_json = skills::mcp_config_json();
        let mut copy_mcp = false;
        let mut export_skills = false;
        let mut install_skills = false;
        card(ui, "🤖 MCP connection & AI skills (18 section skills)", 0.0, |ui| {
            ui.label("Connect AI assistants like Claude Desktop, Antigravity or Cursor directly to SEO Studio over MCP. Each section of the app also ships as its own standalone AI skill (SKILL.md) explaining what that section can do and which MCP tools to call.");
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "📋 Copy MCP config (JSON)").on_hover_text("Copies the ready-to-paste mcpServers JSON for Claude Desktop, Antigravity or Cursor").clicked() {
                    copy_mcp = true;
                }
                if ui.button("📦 Export all 18 skills (Downloads)").on_hover_text("Saves one SKILL.md folder per section into Downloads/seo-studio-skills").clicked() {
                    export_skills = true;
                }
                if ui.button("⚡ Install skills for AI tools").on_hover_text("Copies all 18 section skills into ~/.agents/skills so AI tools discover them automatically").clicked() {
                    install_skills = true;
                }
            });
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(Color32::from_rgb(246, 247, 250))
                .stroke(Stroke::new(1.0, BORDER))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&mcp_json).monospace().size(11.5).color(TEXT));
                });
            ui.add_space(6.0);
            egui::CollapsingHeader::new(RichText::new(format!("Browse all {} section skills & MCP tools", skills::ALL.len())).strong())
                .default_open(false)
                .show(ui, |ui| {
                    for sk in &skills::ALL {
                        ui.separator();
                        ui.horizontal_wrapped(|ui| {
                            pill(ui, sk.group, ACCENT_2);
                            ui.label(RichText::new(sk.section).strong().color(TEXT));
                            ui.label(RichText::new(sk.id).monospace().size(11.5).color(ACCENT));
                        });
                        ui.label(muted(sk.summary));
                        ui.label(RichText::new(format!("MCP tools: {}", sk.mcp_tools.join(", "))).size(11.5).color(MUTED));
                    }
                });
        });
        if copy_mcp {
            ctx.copy_text(mcp_json);
            self.status = "Copied SEO Studio MCP config JSON to clipboard".into();
        }
        if export_skills {
            self.status = match skills::export_skills_downloads() {
                Ok((dir, n)) => format!("Exported {n} section skills to {}", dir.display()),
                Err(e) => e,
            };
        }
        if install_skills {
            self.status = match skills::install_user_skills() {
                Ok((dir, n)) => format!("Installed {n} section skills in {}", dir.display()),
                Err(e) => e,
            };
        }

        // Act on it.
        if links_changed {
            self.store.projects[idx].links = links;
            self.dirty = true;
        }
        if save_acc {
            self.google.save();
        }
        if disconnect {
            self.google.disconnect();
            self.google.save();
            self.g_sites.clear();
            self.g_props.clear();
            self.g_ads.clear();
            self.status = "Disconnected from Google".into();
        }
        if connect {
            self.google.save();
            let (acc, services) = (self.google.clone(), self.g_services);
            self.start_g_job("Waiting for Google sign-in…", &ctx, move |cancel| GResult::SignedIn(google::sign_in(acc, services, cancel)));
        }
        if lists {
            self.load_lists(&ctx);
        }
        if fetch {
            self.fetch_google(idx, &ctx);
        }
        if sheet {
            self.send_to_sheet(idx, &ctx);
        }
        if files {
            self.looker_files(idx);
        }
        if let Some(u) = open {
            google::open_url(&u);
        }
    }

    /// Records the Search Console position of every tracked keyword it has, dated today.
    fn positions_from_search(&mut self, idx: usize) -> usize {
        let today = model::today();
        let p = &mut self.store.projects[idx];
        let Some(d) = &p.search else { return 0 };
        let mut n = 0;
        for k in p.keywords.iter_mut() {
            if let Some(pos) = d.position_of(&k.keyword) {
                k.history.retain(|(date, _)| date != &today);
                k.history.push((today.clone(), (pos.round() as u32).clamp(1, 100)));
                k.history.sort_by(|a, b| a.0.cmp(&b.0));
                n += 1;
            }
        }
        n
    }

    fn search_tab(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else {
            ui.label("Create a project to get started.");
            return;
        };
        let domain = p.domain.clone();
        let data = p.search.clone().filter(|d| !d.is_empty());
        let _ = &domain;
        let tracked: HashSet<String> = p.keywords.iter().map(|k| k.keyword.to_lowercase()).collect();
        let mut import: Option<PathBuf> = None;
        let Some(d) = data else {
            self.no_google_data(ui, 0, &format!(
                "Google Search Console shows the searches {domain} really appears for, how many people saw and clicked it, and its average position. Connect it or bring in a download to see it here, find quick wins and fill in Position Tracking."
            ));
            return;
        };

        let t = d.totals();
        let mut track: Option<(String, f32, String)> = None;
        let mut write: Option<String> = None;
        let mut research: Option<String> = None;
        let mut update = false;
        let mut remove = false;

        ui.horizontal_wrapped(|ui| {
            ui.label(muted(format!("From {} · {} · brought in {}", d.file, d.period_label(), d.imported)));
        });
        ui.add_space(4.0);
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Clicks", 92.0, |ui| big_number(ui, &fmt_num(t.clicks), "visits from Google", ACCENT));
            card(&mut c[1 % nc], "Impressions", 92.0, |ui| big_number(ui, &fmt_num(t.impressions), "times shown in results", BLUE));
            card(&mut c[2 % nc], "Click rate", 92.0, |ui| big_number(ui, &format!("{:.1}%", t.ctr * 100.0), "of people who saw it clicked", ACCENT_2));
            card(&mut c[3 % nc], "Average position", 92.0, |ui| big_number(ui, &format!("{:.1}", t.position), "1 is the top result", TEXT));
        });
        ui.add_space(8.0);
        if !d.dates.is_empty() {
            let nc = ncols(ui, 2, 380.0);
            ui.columns(nc, |c| {
                let clicks: Vec<(String, f32)> = d.dates.iter().map(|r| (r.key.clone(), r.clicks as f32)).collect();
                let pos: Vec<(String, f32)> = d.dates.iter().map(|r| (r.key.clone(), r.position)).collect();
                card(&mut c[0], "Clicks per day", 200.0, |ui| line_chart(ui, &clicks, 160.0, ACCENT, false, ""));
                card(&mut c[1 % nc], "Average position per day", 200.0, |ui| line_chart(ui, &pos, 160.0, BLUE, true, ""));
            });
            ui.add_space(8.0);
        }

        // Quick wins and pages with a low click rate.
        let wins = d.quick_wins();
        card(ui, "Quick wins — searches you're close to the top for", 0.0, |ui| {
            ui.label(muted("You already appear for these on page one or two. Improving the page that ranks could bring the extra clicks shown (estimated from a typical top-3 click rate)."));
            ui.add_space(4.0);
            if wins.is_empty() {
                ui.label(muted("Nothing in positions 4–20 with enough searches yet."));
            }
            egui::ScrollArea::horizontal().id_salt("sc_wins").show(ui, |ui| {
                egui::Grid::new("sc_wins_grid").striped(true).num_columns(6).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Search", "Position", "Shown", "Clicks", "Possible extra clicks", ""] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for o in wins.iter().take(12) {
                        let r = o.row;
                        ui.label(RichText::new(shorten(&r.key, 44)).color(TEXT)).on_hover_text(&r.key);
                        ui.label(format!("{:.1}", r.position));
                        ui.label(fmt_num(r.impressions as u64));
                        ui.label(fmt_num(r.clicks as u64));
                        ui.label(RichText::new(format!("+{}", fmt_num(o.extra_clicks as u64))).strong().color(GREEN));
                        ui.horizontal(|ui| {
                            if tracked.contains(&r.key.to_lowercase()) {
                                ui.label(muted("tracked"));
                            } else if ui.small_button("Track").on_hover_text("Add to Position Tracking").clicked() {
                                track = Some((r.key.clone(), r.position, String::new()));
                            }
                            if ui.small_button("Write").on_hover_text("Open in the Writing Helper").clicked() {
                                write = Some(r.key.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        });
        let low = d.low_ctr_pages();
        if !low.is_empty() {
            ui.add_space(8.0);
            card(ui, "Pages people see but rarely click", 0.0, |ui| {
                ui.label(muted("These rank on page one but get far fewer clicks than usual for their position. A clearer title and description in search results usually helps."));
                ui.add_space(4.0);
                egui::Grid::new("sc_low_grid").striped(true).num_columns(5).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Page", "Position", "Shown", "Click rate", "Usual for position"] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for o in low.iter().take(8) {
                        let r = o.row;
                        ui.hyperlink_to(shorten(&path_of(&r.key), 46), &r.key);
                        ui.label(format!("{:.1}", r.position));
                        ui.label(fmt_num(r.impressions as u64));
                        ui.label(RichText::new(format!("{:.1}%", r.ctr * 100.0)).color(ORANGE));
                        ui.label(format!("{:.1}%", search::expected_ctr(r.position) * 100.0));
                        ui.end_row();
                    }
                });
            });
        }
        ui.add_space(8.0);

        // Every search or page.
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(!self.sc_pages_tab, RichText::new(format!("Searches ({})", d.queries.len())).strong()).clicked() {
                    self.sc_pages_tab = false;
                    self.sc_rows = 25;
                }
                if ui.selectable_label(self.sc_pages_tab, RichText::new(format!("Pages ({})", d.pages.len())).strong()).clicked() {
                    self.sc_pages_tab = true;
                    self.sc_rows = 25;
                }
                ui.separator();
                ui.add(egui::TextEdit::singleline(&mut self.sc_filter).hint_text("filter…").desired_width(fitw(ui, 160.0)));
                ui.label(muted("Sort by"));
                for (i, l) in ["clicks", "shown", "position"].iter().enumerate() {
                    if ui.selectable_label(self.sc_sort == i as u8, *l).clicked() {
                        self.sc_sort = i as u8;
                    }
                }
            });
            ui.add_space(4.0);
            let f = self.sc_filter.trim().to_lowercase();
            let mut rows: Vec<&search::Row> = (if self.sc_pages_tab { &d.pages } else { &d.queries }).iter().filter(|r| f.is_empty() || r.key.to_lowercase().contains(&f)).collect();
            match self.sc_sort {
                1 => rows.sort_by(|a, b| b.impressions.cmp(&a.impressions)),
                2 => rows.sort_by(|a, b| a.position.total_cmp(&b.position)),
                _ => rows.sort_by(|a, b| b.clicks.cmp(&a.clicks).then(b.impressions.cmp(&a.impressions))),
            }
            let pages_tab = self.sc_pages_tab;
            egui::ScrollArea::horizontal().id_salt("sc_all").show(ui, |ui| {
                egui::Grid::new("sc_all_grid").striped(true).num_columns(6).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in [if pages_tab { "Page" } else { "Search" }, "Clicks", "Shown", "Click rate", "Position", ""] {
                        ui.label(RichText::new(h).size(12.0).color(MUTED));
                    }
                    ui.end_row();
                    for r in rows.iter().take(self.sc_rows) {
                        if pages_tab {
                            ui.hyperlink_to(shorten(&path_of(&r.key), 50), &r.key);
                        } else {
                            ui.label(RichText::new(shorten(&r.key, 50)).color(TEXT)).on_hover_text(&r.key);
                        }
                        ui.label(fmt_num(r.clicks as u64));
                        ui.label(fmt_num(r.impressions as u64));
                        ui.label(format!("{:.1}%", r.ctr * 100.0));
                        ui.label(RichText::new(format!("{:.1}", r.position)).color(if r.position <= 3.5 { GREEN } else if r.position <= 10.5 { BLUE } else { MUTED }));
                        if pages_tab {
                            ui.label("");
                        } else {
                            ui.horizontal(|ui| {
                                if tracked.contains(&r.key.to_lowercase()) {
                                    ui.label(muted("tracked"));
                                } else if ui.small_button("Track").clicked() {
                                    track = Some((r.key.clone(), r.position, String::new()));
                                }
                                if ui.small_button("Ideas").on_hover_text("Find related keywords").clicked() {
                                    research = Some(r.key.clone());
                                }
                            });
                        }
                        ui.end_row();
                    }
                });
            });
            if rows.len() > self.sc_rows && ui.button(format!("Show more ({} left)", rows.len() - self.sc_rows)).clicked() {
                self.sc_rows += 50;
            }
            if rows.is_empty() {
                ui.label(muted("Nothing matches."));
            }
        });

        if !d.devices.is_empty() || !d.countries.is_empty() {
            ui.add_space(8.0);
            let nc = ncols(ui, 2, 320.0);
            ui.columns(nc, |c| {
                let total = t.clicks.max(1) as f32;
                let show = |ui: &mut egui::Ui, rows: &[search::Row]| {
                    for r in rows.iter().take(6) {
                        ui.horizontal(|ui| {
                            let name = r.key.chars().next().map(|f| f.to_uppercase().collect::<String>() + &r.key[f.len_utf8()..].to_lowercase()).unwrap_or_default();
                            ui.add_sized([110.0, 18.0], egui::Label::new(name).truncate());
                            meter(ui, (r.clicks as f32 / total * 100.0).round() as u32, fitw(ui, 140.0), ACCENT);
                            ui.label(muted(format!("{} clicks", fmt_num(r.clicks as u64))));
                        });
                    }
                };
                if !d.devices.is_empty() {
                    card(&mut c[0], "Devices", 0.0, |ui| show(ui, &d.devices));
                }
                if !d.countries.is_empty() {
                    card(&mut c[if d.devices.is_empty() { 0 } else { 1 % nc }], "Countries", 0.0, |ui| show(ui, &d.countries));
                }
            });
        }

        ui.add_space(8.0);
        card(ui, "Keep it up to date", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "📈 Update Position Tracking").on_hover_text("Records today's Google position for every tracked keyword found in this data").clicked() {
                    update = true;
                }
                if ui.button("Remove this data").clicked() {
                    remove = true;
                }
            });
            ui.add_space(4.0);
            ui.label(muted("Fetch the latest from your connected account on the Connections page, or drop a new Search Console download here."));
            egui::CollapsingHeader::new("Bring in another download").id_salt("sc_more").show(ui, |ui| self.uploads_ui(ui, &mut import, 0));
        });

        // Act on the buttons.
        if let Some(path) = import {
            self.import_file(&path);
        }
        if let Some((k, pos, url)) = track {
            let k = k.to_lowercase();
            let p = &mut self.store.projects[idx];
            if !p.keywords.iter().any(|t| t.keyword == k) {
                p.keywords.push(TrackedKeyword { keyword: k.clone(), target_url: url, history: vec![(model::today(), (pos.round() as u32).clamp(1, 100))], ..Default::default() });
                self.status = format!("Now tracking \"{k}\" at position {pos:.0}");
                self.dirty = true;
            }
        }
        if let Some(k) = write {
            self.store.projects[idx].draft.keyword = k;
            self.page = Page::Writing;
            self.dirty = true;
        }
        if let Some(k) = research {
            self.kw_seed = k;
            self.page = Page::KeywordResearch;
        }
        if update {
            let n = self.positions_from_search(idx);
            self.status = if n == 0 { "None of your tracked keywords are in this data — use Track to add some".into() } else { format!("Updated today's position for {n} tracked keywords") };
            self.dirty = true;
        }
        if remove {
            self.store.projects[idx].search = None;
            self.dirty = true;
        }
    }

    /// Saves a report of project `idx` (`format` "pdf" or "html") with the current options.
    fn save_report(&mut self, idx: usize, format: &str) {
        let Some(p) = self.store.projects.get(idx) else { return };
        let today = model::today();
        let opts = self.store.report.clone();
        match crate::report::save(p, &track_summary(p), &today, &opts, format) {
            Ok(path) => {
                if opts.open_after {
                    crate::report::open_file(&path);
                }
                self.status = format!("Report saved to {}", path.display());
                self.store.projects[idx].reports.push(model::SavedReport {
                    path: path.display().to_string(),
                    date: today,
                    format: if format == "pdf" { "PDF".into() } else { "Web page".into() },
                });
                self.last_report = Some(path);
                self.dirty = true;
            }
            Err(e) => self.status = e,
        }
    }

    // -----------------------------------------------------------------------------------------
    // Reports

    fn page_reports(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else {
            ui.label("Create a project to get started.");
            return;
        };
        // What each section has to show for this project.
        let have_audit = p.last_audit.as_ref().map(|a| a.pages.len());
        let kw = p.keywords.len();
        let bl = p.backlinks.len();
        let cmp = p.comparison.len();
        let search_rows = p.search.as_ref().filter(|g| !g.is_empty()).map(|g| g.queries.len());
        let ga_rows = p.analytics.as_ref().filter(|g| !g.is_empty()).map(|g| g.days.len());
        let ads_rows = p.ads.as_ref().filter(|g| !g.is_empty()).map(|g| g.campaigns.len());
        let draft = !p.draft.body.trim().is_empty();
        let mut save: Option<&str> = None;
        let mut export: Option<&str> = None;
        let mut changed = false;

        let nc = ncols(ui, 2, 360.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Create a report", 0.0, |ui| {
                let o = &mut self.store.report;
                ui.label(RichText::new("Title").strong());
                changed |= ui.add(egui::TextEdit::singleline(&mut o.title).hint_text("SEO report").desired_width(f32::INFINITY)).changed();
                ui.add_space(4.0);
                ui.label(RichText::new("Prepared by").strong());
                changed |= ui.add(egui::TextEdit::singleline(&mut o.prepared_by).hint_text("optional: your name or company").desired_width(f32::INFINITY)).changed();
                ui.add_space(8.0);
                ui.label(RichText::new("Include").strong());
                let avail = |n: Option<String>| n.map(|s| muted(format!("  {s}"))).unwrap_or_else(|| RichText::new("  nothing yet").size(12.0).color(ORANGE));
                let rows: [(&mut bool, &str, Option<String>); 10] = [
                    (&mut o.summary, "Summary figures", Some("health, visibility, keywords, backlinks".into())),
                    (&mut o.search, "Google Search performance", search_rows.map(|n| format!("{n} searches from Search Console"))),
                    (&mut o.analytics, "Website visits (Analytics)", ga_rows.map(|n| format!("{n} days"))),
                    (&mut o.ads, "Paid search (Google Ads)", ads_rows.map(|n| format!("{n} campaigns"))),
                    (&mut o.audit, "Site audit and issues to fix", have_audit.map(|n| format!("{n} pages checked"))),
                    (&mut o.rankings, "Keyword rankings", (kw > 0).then(|| format!("{kw} keywords"))),
                    (&mut o.backlinks, "Backlinks", (bl > 0).then(|| format!("{bl} links"))),
                    (&mut o.competitors, "Competitor comparison", (cmp > 0).then(|| format!("{cmp} sites"))),
                    (&mut o.writing, "Content draft and its score", draft.then(|| "from the Writing Helper".to_string())),
                    (&mut o.audit_pages, "Every checked page (long)", have_audit.map(|n| format!("{n} rows"))),
                ];
                for (flag, label, note) in rows {
                    ui.horizontal_wrapped(|ui| {
                        changed |= ui.checkbox(flag, label).changed();
                        ui.label(avail(note));
                    });
                }
                ui.add_space(6.0);
                changed |= ui.checkbox(&mut o.open_after, "Open the report once it's saved").changed();
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "📄 Save as PDF").clicked() {
                        save = Some("pdf");
                    }
                    if ui.button("🌐 Save as web page").on_hover_text("A page that opens in any browser, with a button to print it").clicked() {
                        save = Some("html");
                    }
                });
                ui.label(muted("Reports are saved in your Downloads folder."));
            });
            card(&mut c[1 % nc], "Export data for spreadsheets", 0.0, |ui| {
                ui.label(muted("CSV files open in Excel, Numbers or Google Sheets."));
                ui.add_space(6.0);
                for (key, label, ok) in [
                    ("audit", "Checked pages and their issues", have_audit.is_some()),
                    ("rankings", "Keyword rankings", kw > 0),
                    ("backlinks", "Backlinks", bl > 0),
                    ("competitors", "Competitor comparison", cmp > 0),
                ] {
                    if ui.add_enabled(ok, egui::Button::new(format!("⬇ {label}"))).on_disabled_hover_text("Nothing to export yet").clicked() {
                        export = Some(key);
                    }
                }
            });
        });

        ui.add_space(8.0);
        let mut open: Option<PathBuf> = None;
        let mut forget: Option<usize> = None;
        card(ui, "Saved reports", 0.0, |ui| {
            let reports = &self.store.projects[idx].reports;
            if reports.is_empty() {
                ui.label(muted("Reports you save for this project are listed here."));
            }
            for (i, r) in reports.iter().enumerate().rev() {
                let path = PathBuf::from(&r.path);
                let exists = path.exists();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&r.date).color(TEXT));
                    pill(ui, &r.format, if r.format == "PDF" { RED } else { BLUE });
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    ui.label(if exists { RichText::new(name).color(TEXT) } else { muted(format!("{name} (moved or deleted)")) });
                    if exists {
                        if ui.small_button("Open").clicked() {
                            open = Some(path.clone());
                        }
                        if ui.small_button("Show folder").clicked() {
                            open = path.parent().map(|d| d.to_path_buf());
                        }
                    }
                    if ui.small_button("×").on_hover_text("Remove from this list (the file stays)").clicked() {
                        forget = Some(i);
                    }
                });
            }
        });

        if changed {
            self.dirty = true;
        }
        if let Some(path) = open {
            crate::report::open_file(&path);
        }
        if let Some(i) = forget {
            self.store.projects[idx].reports.remove(i);
            self.dirty = true;
        }
        if let Some(fmt) = save {
            self.save_report(idx, fmt);
        }
        if let Some(key) = export {
            let p = &self.store.projects[idx];
            self.status = match key {
                "audit" => p.last_audit.as_ref().map(export_audit).unwrap_or_default(),
                "rankings" => export_tracking(p),
                "backlinks" => export_backlinks(p),
                _ => export_comparison(p),
            };
        }
    }

    fn page_writing(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        if idx >= self.store.projects.len() {
            ui.label("Create a project to get started.");
            return;
        }
        let ua = self.ua();
        let ctx = ui.ctx().clone();
        let a = writing::analyze(&self.store.projects[idx].draft);
        let searching = self.wr_search.is_some();
        let loading = self.wr_job.is_some();
        let mut changed = false;
        let mut suggest = false;
        let mut load = false;

        card(ui, "", 0.0, |ui| {
            let d = &mut self.store.projects[idx].draft;
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new(RichText::new("Keyword").strong()).extend());
                changed |= ui.add(egui::TextEdit::singleline(&mut d.keyword).hint_text("what readers search for").desired_width(fitw(ui, 240.0))).changed();
                ui.add(egui::Label::new("Target length").extend());
                changed |= ui.add(egui::DragValue::new(&mut d.target_words).range(100..=5000).speed(10).suffix(" words")).changed();
                let label = if searching { "Finding related words…" } else { "Suggest related words" };
                if ui.add_enabled(!searching && !d.keyword.trim().is_empty(), egui::Button::new(label)).on_hover_text("Looks up what people search for around your keyword and lists words worth covering").clicked() {
                    suggest = true;
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new("Score an article already online").extend());
                ui.add(egui::TextEdit::singleline(&mut self.wr_url).hint_text("https://yoursite.com/article").desired_width(fitw(ui, 300.0)));
                if ui.add_enabled(!loading && !self.wr_url.trim().is_empty(), egui::Button::new(if loading { "Loading…" } else { "Load article" })).on_hover_text("Replaces the draft below with that page's title, description and text").clicked() {
                    load = true;
                }
            });
            ui.label(muted("Write or paste an article below and the score updates as you type. Nothing you write leaves this computer unless you use the AI writer."));
        });
        ui.add_space(8.0);

        // The AI writer.
        let mut ai_do: Option<AiKind> = None;
        let mut ai_undo = false;
        let mut goto_connect = false;
        let ai_ready = self.ai.ready();
        let ai_busy = self.ai_job.as_ref().map(|j| j.kind);
        let can_undo = self.wr_undo.as_ref().is_some_and(|(i, _)| *i == idx);
        card(ui, "✨ AI writer", 0.0, |ui| {
            if !ai_ready {
                ui.label("Let AI write a first draft for your keyword, improve your draft to fix what the score finds, or suggest a title and description. It uses your own AI key: the AI company charges you per use, usually a few pence an article.");
                if ui.button("Add an AI key in Connections").clicked() {
                    goto_connect = true;
                }
                return;
            }
            let d = &self.store.projects[idx].draft;
            let (has_kw, has_body) = (!d.keyword.trim().is_empty(), !d.body.trim().is_empty());
            ui.horizontal_wrapped(|ui| {
                ui.label("Tone");
                egui::ComboBox::from_id_salt("ai_tone").selected_text(TONES[self.ai_tone.min(TONES.len() - 1)]).show_ui(ui, |ui| {
                    for (i, t) in TONES.iter().enumerate() {
                        ui.selectable_value(&mut self.ai_tone, i, *t);
                    }
                });
            });
            ui.label(RichText::new("Facts about the business the AI may use").strong());
            self.dirty |= ui
                .add(egui::TextEdit::multiline(&mut self.store.projects[idx].ai_notes).hint_text("e.g. family-run since 1998, everything baked on site, free delivery over £20. The AI is told to invent nothing else.").desired_rows(2).desired_width(f32::INFINITY))
                .changed();
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let free = ai_busy.is_none();
                if ui.add_enabled(free && has_kw, egui::Button::new("✨ Write a first draft")).on_hover_text(if has_kw { "Replaces the title, description and article (Undo brings them back)" } else { "Type a keyword first" }).clicked() {
                    ai_do = Some(AiKind::Draft);
                }
                if ui.add_enabled(free && has_kw && has_body, egui::Button::new("✨ Improve my draft")).on_hover_text("Rewrites the draft to fix the checks that aren't green, keeping its facts").clicked() {
                    ai_do = Some(AiKind::Improve);
                }
                if ui.add_enabled(free && has_kw && has_body, egui::Button::new("✨ Suggest title & description")).clicked() {
                    ai_do = Some(AiKind::Titles);
                }
                if can_undo && ui.add_enabled(free, egui::Button::new("↶ Undo AI change")).clicked() {
                    ai_undo = true;
                }
                if matches!(ai_busy, Some(AiKind::Draft | AiKind::Improve | AiKind::Titles)) {
                    ui.spinner();
                    ui.label(muted("Writing… (up to a minute)"));
                }
            });
            ui.label(muted("AI text can be wrong or bland: read it through, fill in any [brackets] and add what only you know before publishing."));
        });
        ui.add_space(8.0);
        if goto_connect {
            self.page = Page::Connect;
        }
        if ai_undo {
            if let Some((i, old)) = self.wr_undo.take() {
                if let Some(p) = self.store.projects.get_mut(i) {
                    p.draft = old;
                    self.dirty = true;
                    self.status = "Put back the text from before the AI change".into();
                }
            }
        }
        if let Some(kind) = ai_do {
            let p = &self.store.projects[idx];
            let d = &p.draft;
            let facts = Self::ai_facts(p);
            let brief = ai::Brief {
                keyword: d.keyword.trim(),
                business: &Self::business_name(p),
                site: &p.domain,
                words: d.target_words,
                related: &d.related,
                tone: TONES[self.ai_tone.min(TONES.len() - 1)],
                notes: &facts,
            };
            let words = d.target_words;
            let (prompt, max) = match kind {
                AiKind::Draft => (ai::draft_prompt(&brief), (words * 2 + 600).min(12000)),
                AiKind::Improve => {
                    let problems: Vec<String> = a.checks.iter().filter(|c| c.level != Level::Good).map(|c| c.text.clone()).collect();
                    (ai::improve_prompt(&brief, &d.title, &d.meta, &d.body, &problems), (words.max(a.words as u32) * 2 + 600).min(12000))
                }
                _ => (ai::title_prompt(&brief, &d.body), 400),
            };
            self.start_ai(idx, kind, ai::SYSTEM_WRITER, prompt, max, &ctx);
        }

        let nc = ncols(ui, 2, 340.0);
        ui.columns(nc, |c| {
            let (left, right) = if nc == 1 { (0, 0) } else { (0, 1) };
            if nc == 1 {
                Self::writing_results(&mut c[right], &a);
            }
            card(&mut c[left], "Your draft", 0.0, |ui| {
                let d = &mut self.store.projects[idx].draft;
                let count = |n: usize, lo: usize, hi: usize| {
                    let col = if n == 0 { MUTED } else if (lo..=hi).contains(&n) { GREEN } else { ORANGE };
                    RichText::new(format!("{n} characters (aim {lo}–{hi})")).size(11.5).color(col)
                };
                ui.label(RichText::new("Title").strong());
                changed |= ui.add(egui::TextEdit::singleline(&mut d.title).hint_text("The headline people see in search results").desired_width(f32::INFINITY)).changed();
                ui.label(count(d.title.trim().chars().count(), 30, 60));
                ui.add_space(6.0);
                ui.label(RichText::new("Meta description").strong());
                changed |= ui.add(egui::TextEdit::multiline(&mut d.meta).hint_text("A one- or two-sentence summary shown under the title").desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.label(count(d.meta.trim().chars().count(), 120, 160));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Article").strong());
                    ui.label(muted("· start a line with # for a subheading"));
                });
                changed |= ui
                    .add(egui::TextEdit::multiline(&mut d.body).hint_text("Write or paste your article here…").desired_rows(20).desired_width(f32::INFINITY))
                    .changed();
                ui.label(muted(format!("{} words · {:.0} min read", a.words, a.reading_minutes.ceil())));
            });
            if nc > 1 {
                Self::writing_results(&mut c[right], &a);
            }
        });

        if changed {
            self.dirty = true;
        }
        if suggest {
            let kw = self.store.projects[idx].draft.keyword.clone();
            self.wr_search = Some((idx, keywords::start_search(&kw, "en", &ua, ctx.clone())));
        }
        if load {
            let slot: Slot<Result<(String, String, String), String>> = Arc::new(Mutex::new(None));
            let (s2, raw, c2) = (slot.clone(), self.wr_url.trim().to_string(), ctx.clone());
            std::thread::spawn(move || {
                let url = if raw.starts_with("http://") || raw.starts_with("https://") { raw } else { format!("https://{raw}") };
                let f = audit::fetch(&audit::agent(&ua), &url);
                let r = if f.status == 0 {
                    Err(format!("Couldn't reach that page: {}", f.error.unwrap_or_default()))
                } else if f.status >= 400 {
                    Err(format!("That page answered with an error (code {})", f.status))
                } else {
                    let (t, m, b) = writing::draft_from_html(&f.body);
                    if b.is_empty() { Err("Couldn't find an article on that page".into()) } else { Ok((t, m, b)) }
                };
                *s2.lock().unwrap() = Some(r);
                c2.request_repaint();
            });
            self.wr_job = Some((idx, slot));
        }
    }

    fn writing_results(ui: &mut egui::Ui, a: &writing::Analysis) {
        card(ui, "Content score", 0.0, |ui| {
            ui.vertical_centered(|ui| {
                gauge(ui, a.score, 200.0_f32.min(ui.available_width()), "content score");
            });
            ui.add_space(4.0);
            for ch in &a.checks {
                ui.horizontal(|ui| {
                    let col = match ch.level {
                        Level::Good => GREEN,
                        Level::Improve => ORANGE,
                        Level::Problem => RED,
                    };
                    let (r, _) = ui.allocate_exact_size(Vec2::new(16.0, 18.0), Sense::hover());
                    let c = r.center();
                    let p = ui.painter();
                    p.circle_filled(c, 7.5, col);
                    let w = Stroke::new(2.0, Color32::WHITE);
                    match ch.level {
                        Level::Good => {
                            p.line_segment([c + Vec2::new(-3.5, 0.2), c + Vec2::new(-1.0, 2.8)], w);
                            p.line_segment([c + Vec2::new(-1.0, 2.8), c + Vec2::new(3.6, -2.6)], w);
                        }
                        Level::Improve => {
                            p.line_segment([c + Vec2::new(-3.2, 0.0), c + Vec2::new(3.2, 0.0)], w);
                        }
                        Level::Problem => {
                            p.line_segment([c + Vec2::new(-2.8, -2.8), c + Vec2::new(2.8, 2.8)], w);
                            p.line_segment([c + Vec2::new(-2.8, 2.8), c + Vec2::new(2.8, -2.8)], w);
                        }
                    }
                    ui.add(egui::Label::new(RichText::new(&ch.text).color(TEXT)).wrap());
                });
            }
        });
        ui.add_space(8.0);
        card(ui, "Related words", 0.0, |ui| {
            if a.related.is_empty() {
                ui.label(muted("Press Suggest related words to get words readers expect an article on this topic to cover."));
            } else {
                ui.label(muted("Green ones are already in your text."));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (w, used) in &a.related {
                        pill(ui, w, if *used { GREEN } else { MUTED }).on_hover_text(if *used { "Used" } else { "Not used yet" });
                    }
                });
            }
        });
        ui.add_space(8.0);
        card(ui, "Text stats", 0.0, |ui| {
            egui::Grid::new("wr_stats").num_columns(2).spacing([24.0, 5.0]).show(ui, |ui| {
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.label(muted(k));
                    ui.label(v);
                    ui.end_row();
                };
                row(ui, "Words", a.words.to_string());
                row(ui, "Subheadings", a.headings.to_string());
                row(ui, "Sentences", format!("{} (average {:.0} words)", a.sentences, a.avg_sentence));
                row(ui, "Long sentences", a.long_sentences.to_string());
                row(ui, "Readability", format!("{:.0} — {}", a.readability, writing::readability_label(a.readability)));
                row(ui, "Keyword uses", format!("{} ({:.1}%)", a.keyword_uses, a.density));
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Projects & settings

    // -----------------------------------------------------------------------------------------
    // Keyword strategy

    fn page_strategy(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let mut pages: Vec<(String, String)> = Vec::new();
        if let Some(a) = &p.last_audit {
            for pg in a.pages.iter().filter(|pg| pg.is_html && (200..300).contains(&pg.status)) {
                pages.push((pg.url.clone(), pg.title.clone()));
            }
        }
        if let Some(d) = &p.search {
            for r in &d.pages {
                if !pages.iter().any(|(u, _)| u == &r.key) {
                    pages.push((r.key.clone(), String::new()));
                }
            }
        }
        let topics = strategy::topics(&p.keyword_list, &pages);
        let searches: std::collections::HashMap<String, u32> = p.keyword_list.iter().filter_map(|k| p.volumes.get(&k.keyword).map(|m| (k.keyword.clone(), m.searches))).collect();
        let has_search = p.search.as_ref().is_some_and(|d| !d.queries.is_empty());
        let n_tracked = p.keywords.len();
        let n = p.keyword_list.len();
        let domain = p.domain.clone();

        let mut add: Vec<ListKeyword> = Vec::new();
        let mut goto: Option<Page> = None;
        let mut export = false;
        let mut clear = false;
        card(ui, "Your keyword list", 0.0, |ui| {
            ui.label(muted(format!(
                "Collect the searches you want {domain} to be found for. They're grouped into topics: each topic gets one main page aimed at its broadest search, and supporting articles that link to it."
            )));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if ui.button("🔍 Find ideas").on_hover_text("Find ideas in Keyword Research, tick them and press Add to strategy").clicked() {
                    goto = Some(Page::KeywordResearch);
                }
                if ui.add_enabled(has_search, egui::Button::new("📶 Add my Google searches")).on_hover_text("The searches you already appear for, from Search Console").clicked() {
                    if let Some(d) = &p.search {
                        for r in &d.queries {
                            add.push(ListKeyword::from_search(&r.key, r.impressions, r.position));
                        }
                    }
                }
                if ui.add_enabled(n_tracked > 0, egui::Button::new(format!("📈 Add tracked keywords ({n_tracked})"))).clicked() {
                    for k in &p.keywords {
                        let mut l = ListKeyword::typed(&k.keyword, "Position Tracking");
                        l.popularity = k.volume.map(|v| ((v as f32).sqrt() / 3.0) as u32).unwrap_or(0).min(100);
                        if let Some(pos) = k.current() {
                            l.position = pos as f32;
                        }
                        add.push(l);
                    }
                }
                if n > 0 && ui.button("⬇ Export plan").clicked() {
                    export = true;
                }
                if n > 0 {
                    if self.st_clear {
                        ui.label(RichText::new("Remove all keywords?").color(RED));
                        if ui.button("Yes, clear").clicked() {
                            clear = true;
                            self.st_clear = false;
                        }
                        if ui.button("Keep").clicked() {
                            self.st_clear = false;
                        }
                    } else if ui.button("Clear list").clicked() {
                        self.st_clear = true;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::multiline(&mut self.st_paste).hint_text("Or type or paste keywords, one per line").desired_rows(2).desired_width(fitw(ui, 520.0)));
                if ui.button("Add").clicked() {
                    for l in self.st_paste.lines().map(str::trim).filter(|l| !l.is_empty()) {
                        add.push(ListKeyword::typed(l, "Typed in"));
                    }
                    self.st_paste.clear();
                }
            });
        });
        if let Some(g) = goto {
            self.page = g;
        }
        if !add.is_empty() {
            let added = strategy::add(&mut self.store.projects[idx].keyword_list, add);
            self.status = format!("Added {added} keywords to the list");
            self.dirty = true;
            return;
        }
        if clear {
            self.store.projects[idx].keyword_list.clear();
            self.status = "Keyword list cleared".into();
            self.dirty = true;
            return;
        }
        if export {
            self.status = export_strategy(&topics);
        }
        ui.add_space(8.0);
        if topics.is_empty() {
            card(ui, "No keywords yet", 100.0, |ui| {
                ui.label("Add keywords above. A good start is your Google searches plus 30–100 ideas from Keyword Research around what you sell.");
            });
            return;
        }

        let gaps = topics.iter().filter(|t| t.status().0 == "Gap").count();
        let ranking = topics.iter().filter(|t| t.status().0 == "Ranking").count();
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Topics", 92.0, |ui| big_number(ui, &topics.len().to_string(), &format!("from {n} keywords"), ACCENT_2));
            card(&mut c[1 % nc], "Content gaps", 92.0, |ui| big_number(ui, &gaps.to_string(), "topics with no page yet", ORANGE));
            card(&mut c[2 % nc], "On page one", 92.0, |ui| big_number(ui, &ranking.to_string(), "topics you already rank for", GREEN));
            let q: usize = topics.iter().map(|t| t.questions).sum();
            card(&mut c[3 % nc], "Questions", 92.0, |ui| big_number(ui, &q.to_string(), "good for FAQ sections and articles", BLUE));
        });
        ui.add_space(8.0);

        let mut write: Option<String> = None;
        let mut track: Option<Vec<String>> = None;
        let mut remove: Option<Vec<String>> = None;
        let mut toggle: Option<String> = None;
        let nc = ncols(ui, 2, 430.0);
        ui.columns(nc, |c| {
            for (i, t) in topics.iter().enumerate() {
                let ui = &mut c[i % nc];
                card(ui, &t.name, 0.0, |ui| {
                    let (label, advice) = t.status();
                    let sc = match label {
                        "Ranking" => GREEN,
                        "Close" => BLUE,
                        "Page exists" => ACCENT_2,
                        _ => ORANGE,
                    };
                    ui.horizontal_wrapped(|ui| {
                        pill(ui, label, sc);
                        pill(ui, t.intent.label(), intent_color(t.intent));
                        let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(d.center(), 5.0, difficulty_color(t.difficulty));
                        ui.label(muted(format!("difficulty {} · {} keywords", t.difficulty, t.keywords.len())));
                        let total: u32 = t.keywords.iter().filter_map(|k| searches.get(&k.keyword)).sum();
                        if total > 0 {
                            ui.label(RichText::new(format!("· {} searches a month", fmt_num(total as u64))).color(ACCENT_2));
                        }
                        if let Some(pos) = t.best_position {
                            ui.label(muted(format!("· best position {pos:.1}")));
                        }
                    });
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Main page:").strong());
                        ui.label(RichText::new(format!("aim for \u{201c}{}\u{201d}", t.pillar)).color(TEXT));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Your page:").strong());
                        match &t.page {
                            Some(u) => {
                                ui.hyperlink_to(shorten(&path_of(u), 48), u);
                            }
                            None => {
                                ui.label(muted("none yet"));
                            }
                        }
                    });
                    ui.label(muted(advice));
                    if t.keywords.len() > 1 {
                        ui.add_space(2.0);
                        ui.label(RichText::new("Supporting articles and sections").size(12.5).color(MUTED));
                        let all = self.st_show_all.contains(&t.name);
                        let shown = if all { t.keywords.len() } else { 7.min(t.keywords.len()) };
                        for k in &t.keywords[1..shown] {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(format!("•  {}", k.keyword)).color(TEXT));
                                if keywords::is_question(&k.keyword) {
                                    pill(ui, "question", BLUE);
                                }
                                if let Some(n) = searches.get(&k.keyword) {
                                    ui.label(muted(format!("{}/mo", fmt_num(*n as u64))));
                                }
                                if k.position > 0.0 {
                                    ui.label(muted(format!("pos. {:.1}", k.position)));
                                }
                            });
                        }
                        if t.keywords.len() > 7 && ui.link(if all { "Show fewer".to_string() } else { format!("+{} more", t.keywords.len() - 7) }).clicked() {
                            toggle = Some(t.name.clone());
                        }
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("✏ Write main page").clicked() {
                            write = Some(t.pillar.clone());
                        }
                        if ui.small_button("📈 Track topic").clicked() {
                            track = Some(t.keywords.iter().map(|k| k.keyword.clone()).collect());
                        }
                        if ui.small_button("🗑 Remove topic").clicked() {
                            remove = Some(t.keywords.iter().map(|k| k.keyword.clone()).collect());
                        }
                    });
                });
                ui.add_space(8.0);
            }
        });
        ui.label(muted("Topics are grouped by the words keywords share. Popularity and difficulty are estimates; Google positions come from Search Console or Position Tracking."));
        if let Some(name) = toggle {
            if !self.st_show_all.remove(&name) {
                self.st_show_all.insert(name);
            }
        }
        let p = &mut self.store.projects[idx];
        if let Some(k) = write {
            p.draft.keyword = k;
            self.page = Page::Writing;
        }
        if let Some(ks) = track {
            let mut added = 0;
            for k in ks {
                if !p.keywords.iter().any(|t| t.keyword == k) {
                    p.keywords.push(TrackedKeyword { keyword: k, ..Default::default() });
                    added += 1;
                }
            }
            self.status = format!("Added {added} keywords to Position Tracking");
            self.dirty = true;
        }
        if let Some(ks) = remove {
            p.keyword_list.retain(|k| !ks.contains(&k.keyword));
            self.status = format!("Removed {} keywords", ks.len());
            self.dirty = true;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Log file analyzer

    fn log_upload_ui(&mut self, ui: &mut egui::Ui, import: &mut Option<PathBuf>) {
        for (i, st) in [
            "Ask your web host or developer for the raw access logs — often called access.log, access_log or something ending in .log.gz. Most hosting control panels have them under Logs or Raw Access.",
            "Drop the file onto this window, or paste its location below. Several days' files add together.",
        ]
        .iter()
        .enumerate()
        {
            ui.label(RichText::new(format!("{}.  {st}", i + 1)).color(TEXT));
        }
        ui.add_space(4.0);
        let found = find_logs();
        for f in &found {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Read").clicked() {
                    *import = Some(f.clone());
                }
                ui.label(shorten(&f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), 48));
            });
        }
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.lg_path).hint_text("the log file's location").desired_width(fitw(ui, 300.0)));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (primary_button(ui, "Read log").clicked() || enter) && !self.lg_path.trim().is_empty() {
                *import = Some(PathBuf::from(self.lg_path.trim().trim_matches(['"', '\''])));
            }
        });
        ui.label(muted("Works with the usual Apache, Nginx and IIS formats, plain or .gz. Only counts are kept, never visitors' addresses."));
    }

    fn page_logs(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let mut import: Option<PathBuf> = None;
        let Some(r) = p.logs.clone().filter(|r| !r.is_empty()) else {
            let domain = p.domain.clone();
            card(ui, "See how Google crawls your site", 0.0, |ui| {
                ui.label(muted(format!("Your server writes down every visit to {domain}, including Google's. Reading those logs shows which pages Google reads, how often, and the errors and redirects it runs into.")));
                ui.add_space(4.0);
                self.log_upload_ui(ui, &mut import);
            });
            if let Some(path) = import {
                self.import_file(&path);
            }
            return;
        };
        let audit_pages: Vec<(String, u32)> = p
            .last_audit
            .as_ref()
            .map(|a| a.pages.iter().filter(|pg| pg.is_html && (200..300).contains(&pg.status)).map(|pg| (path_of(&pg.url), pg.inlinks)).collect())
            .unwrap_or_default();

        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(muted(format!("From {} · {} · {} lines read · brought in {}", r.files.join(", "), r.period_label(), fmt_num(r.lines), r.imported)));
            if ui.small_button("Remove").clicked() {
                remove = true;
            }
        });
        egui::CollapsingHeader::new("Add more log files").id_salt("lg_more").show(ui, |ui| self.log_upload_ui(ui, &mut import));
        if let Some(path) = import {
            self.import_file(&path);
            return;
        }
        if remove {
            self.store.projects[idx].logs = None;
            self.dirty = true;
            return;
        }
        ui.add_space(4.0);

        let days = r.days.len().max(1) as u64;
        let (ok, redirects, errors) = r.status_split();
        let google_total = (ok + redirects + errors).max(1) as f32;
        let page_hits: u64 = r.pages.iter().map(|p| p.hits as u64).sum();
        let param_hits: u64 = r.pages.iter().filter(|p| p.path.contains('?')).map(|p| p.hits as u64).sum();
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Google visits", 92.0, |ui| big_number(ui, &fmt_num(r.google_hits), &format!("about {} a day", fmt_num(r.google_hits / days)), ACCENT));
            card(&mut c[1 % nc], "Pages Google read", 92.0, |ui| big_number(ui, &fmt_num(r.pages.len() as u64), "different addresses", ACCENT_2));
            let bad = (redirects + errors) as f32 / google_total * 100.0;
            card(&mut c[2 % nc], "Wasted visits", 92.0, |ui| big_number(ui, &format!("{bad:.0}%"), "ended in an error or redirect", if bad > 10.0 { RED } else { GREEN }));
            let mobile = r.google_mobile as f32 / r.google_hits.max(1) as f32 * 100.0;
            card(&mut c[3 % nc], "Phone crawler", 92.0, |ui| big_number(ui, &format!("{mobile:.0}%"), "of Google's visits", BLUE));
        });
        ui.add_space(8.0);

        // What to do.
        let mut todo: Vec<(Color32, String)> = Vec::new();
        let err_pages = r.pages.iter().filter(|p| p.status >= 400).count();
        if err_pages > 0 {
            todo.push((RED, format!("Google got an error on {err_pages} pages last time it looked. Fix them, or redirect them to the closest working page.")));
        }
        if redirects as f32 / google_total > 0.05 {
            todo.push((ORANGE, format!("{:.0}% of Google's visits hit a redirect. Point your own links straight at the final address.", redirects as f32 / google_total * 100.0)));
        }
        if page_hits > 0 && param_hits * 100 / page_hits >= 10 {
            todo.push((ORANGE, format!("{}% of Google's page visits go to addresses with filters or sorting (a \u{201c}?\u{201d} in them). Block those in robots.txt or point them at the main page with a canonical tag.", param_hits * 100 / page_hits)));
        }
        let seen: HashSet<&str> = r.pages.iter().map(|p| p.path.split('#').next().unwrap_or("")).collect();
        let unvisited: Vec<&(String, u32)> = audit_pages.iter().filter(|(path, _)| !seen.contains(path.as_str())).collect();
        if !unvisited.is_empty() {
            todo.push((ORANGE, format!("Google didn't visit {} of the pages Site Audit found during these logs. Link to them from busier pages and list them in your sitemap.", unvisited.len())));
        }
        if let Some((_, n)) = r.bots.iter().find(|(b, _)| b == "AI crawlers") {
            todo.push((BLUE, format!("AI crawlers visited {} times. You can allow or block them in robots.txt.", fmt_num(*n))));
        }
        if todo.is_empty() {
            todo.push((GREEN, "Google's visits look healthy: few errors, few redirects and no wasted filter pages.".into()));
        }
        card(ui, "What to do", 0.0, |ui| {
            for (c, t) in &todo {
                ui.horizontal_wrapped(|ui| {
                    let (d, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().circle_filled(d.center(), 4.5, *c);
                    ui.label(RichText::new(t).color(TEXT));
                });
            }
            ui.label(muted("Anyone can claim to be Google, so a few of these visits may be fakes."));
        });
        ui.add_space(8.0);

        card(ui, "Google visits per day", 0.0, |ui| {
            let pts: Vec<(String, f32)> = r.days.iter().map(|d| (d.0.clone(), d.1 as f32)).collect();
            line_chart(ui, &pts, 180.0, ACCENT, false, "");
        });
        ui.add_space(8.0);
        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Who crawls your site", 0.0, |ui| {
                let max = r.bots.first().map(|b| b.1).unwrap_or(1).max(1);
                egui::Grid::new("lg_bots").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
                    for (b, n) in r.bots.iter().take(10) {
                        ui.label(b);
                        meter(ui, (*n * 100 / max) as u32, 140.0, if b == "Google" { ACCENT } else { ACCENT_2 });
                        ui.label(muted(fmt_num(*n)));
                        ui.end_row();
                    }
                    ui.label("People");
                    ui.label("");
                    ui.label(muted(fmt_num(r.human_hits)));
                    ui.end_row();
                });
            });
            card(&mut c[1 % nc], "What Google got back", 0.0, |ui| {
                stacked_bar(ui, &[(ok as f32, GREEN), (redirects as f32, ORANGE), (errors as f32, RED)], 12.0);
                ui.add_space(6.0);
                egui::Grid::new("lg_status").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
                    for (code, n) in r.statuses.iter().take(8) {
                        let col = match code {
                            200..=299 | 304 => GREEN,
                            300..=399 => ORANGE,
                            _ => RED,
                        };
                        pill(ui, &code.to_string(), col);
                        ui.label(status_meaning(*code));
                        ui.label(muted(format!("{} ({:.0}%)", fmt_num(*n as u64), *n as f32 / google_total * 100.0)));
                        ui.end_row();
                    }
                });
                if r.google_resources > 0 {
                    ui.label(muted(format!("Plus {} visits to scripts, styles and pictures.", fmt_num(r.google_resources))));
                }
            });
        });
        ui.add_space(8.0);

        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, t) in ["Most crawled pages", "Errors and redirects", "Pages Google hasn't visited", "Filter and sort addresses"].iter().enumerate() {
                    if ui.add(egui::Button::selectable(self.lg_filter == i as u8, *t)).clicked() {
                        self.lg_filter = i as u8;
                    }
                }
            });
            ui.add_space(4.0);
            if self.lg_filter == 2 {
                if audit_pages.is_empty() {
                    ui.label(muted("Run a Site Audit first: this compares the pages it finds with the ones Google visited."));
                } else if unvisited.is_empty() {
                    ui.label(RichText::new("✔ Google visited every page Site Audit found.").color(GREEN));
                } else {
                    egui::Grid::new("lg_unvisited").striped(true).num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
                        ui.label(RichText::new("Page").strong().color(MUTED));
                        ui.label(RichText::new("Links to it on your site").strong().color(MUTED));
                        ui.end_row();
                        for (path, inl) in unvisited.iter().take(200) {
                            ui.label(shorten(path, 70));
                            ui.label(inl.to_string());
                            ui.end_row();
                        }
                    });
                }
                return;
            }
            let rows: Vec<&logs::LogPage> = r
                .pages
                .iter()
                .filter(|p| match self.lg_filter {
                    1 => p.status >= 300 && p.status != 304,
                    3 => p.path.contains('?'),
                    _ => true,
                })
                .take(200)
                .collect();
            if rows.is_empty() {
                ui.label(RichText::new("✔ Nothing here.").color(GREEN));
                return;
            }
            egui::ScrollArea::horizontal().id_salt("lg_pages_h").show(ui, |ui| {
                egui::Grid::new("lg_pages").striped(true).num_columns(5).spacing([18.0, 6.0]).show(ui, |ui| {
                    for h in ["Page", "Google visits", "Last visit", "Last answer", "Errors"] {
                        ui.label(RichText::new(h).strong().color(MUTED));
                    }
                    ui.end_row();
                    for pg in rows {
                        ui.label(shorten(&pg.path, 70)).on_hover_text(&pg.path);
                        ui.label(fmt_num(pg.hits as u64));
                        ui.label(search::nice_date(&pg.last));
                        let col = match pg.status {
                            200..=299 | 304 => GREEN,
                            300..=399 => ORANGE,
                            _ => RED,
                        };
                        pill(ui, &format!("{} {}", pg.status, status_meaning(pg.status)), col);
                        ui.label(if pg.errors > 0 { RichText::new(pg.errors.to_string()).color(RED) } else { muted("–") });
                        ui.end_row();
                    }
                });
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Brand monitoring

    fn page_brand(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        if self.store.projects.get(idx).is_none() {
            return;
        }
        let running = self.br_run.is_some();
        let mut start = false;
        let mut stop = false;
        {
            let p = &mut self.store.projects[idx];
            if p.brand.terms.trim().is_empty() && !p.name.is_empty() && !p.sample {
                p.brand.terms = p.name.clone();
            }
            let domain = p.domain.clone();
            let notes = &self.br_notes;
            let run = &self.br_run;
            let dirty = &mut self.dirty;
            card(ui, "What to watch", 0.0, |ui| {
                ui.label(muted(format!("Finds where your business is talked about in the news and online discussions, how it's spoken of, and which mentions don't link to {domain} yet — those are easy links to ask for.")));
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Names to look for").strong());
                        if ui.add(egui::TextEdit::multiline(&mut p.brand.terms).hint_text("Your business name\nProduct names\nPeople's names").desired_rows(3).desired_width(fitw(ui, 280.0))).changed() {
                            *dirty = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Leave out results with").strong());
                        if ui.add(egui::TextEdit::multiline(&mut p.brand.exclude).hint_text("Words that mean another\nbusiness with the same name").desired_rows(3).desired_width(fitw(ui, 260.0))).changed() {
                            *dirty = true;
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some((_, r)) = run {
                        if ui.button("⏹ Stop").clicked() {
                            stop = true;
                        }
                        let st = r.state.lock().unwrap();
                        ui.add(egui::ProgressBar::new(st.done as f32 / st.total.max(1) as f32).text(st.step.clone()).desired_width(fitw(ui, 380.0)).fill(ACCENT));
                    } else if primary_button(ui, "🔍 Look for mentions").clicked() && !p.brand.terms.trim().is_empty() {
                        start = true;
                    }
                    if !p.brand.last_run.is_empty() {
                        ui.label(muted(format!("Last looked {}", search::nice_date(&p.brand.last_run))));
                    }
                });
                for n in notes {
                    ui.label(RichText::new(n).color(ORANGE).size(12.5));
                }
            });
        }
        if stop {
            if let Some((_, r)) = &self.br_run {
                r.cancel.store(true, Ordering::Relaxed);
            }
        }
        if start && !running {
            self.start_mentions(idx, ui.ctx());
        }
        ui.add_space(8.0);

        let w = self.store.projects[idx].brand.clone();
        if w.mentions.is_empty() {
            card(ui, "No mentions yet", 100.0, |ui| {
                ui.label("Add your business name above and press Look for mentions. Run it every week or two: new mentions are added to the list each time.");
            });
            return;
        }
        let today_days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64 / 86_400).unwrap_or(0);
        let (y, m, d) = model::civil_from_days(today_days - 30);
        let month_ago = format!("{y:04}-{m:02}-{d:02}");
        let recent = w.mentions.iter().filter(|m| m.date >= month_ago).count();
        let chances = w.mentions.iter().filter(|m| m.linked == mentions::Linked::No && !m.done).count();
        let pos = w.mentions.iter().filter(|m| m.tone == mentions::Tone::Positive).count();
        let neg = w.mentions.iter().filter(|m| m.tone == mentions::Tone::Negative).count();
        let sites: HashSet<&str> = w.mentions.iter().map(|m| m.source.as_str()).collect();
        let nc = ncols(ui, 4, 200.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Mentions", 92.0, |ui| big_number(ui, &w.mentions.len().to_string(), &format!("on {} sites · {recent} in the last 30 days", sites.len()), ACCENT));
            card(&mut c[1 % nc], "Link opportunities", 92.0, |ui| big_number(ui, &chances.to_string(), "mention you without a link", ORANGE));
            card(&mut c[2 % nc], "Positive", 92.0, |ui| big_number(ui, &pos.to_string(), "sound good about you", GREEN));
            card(&mut c[3 % nc], "Negative", 92.0, |ui| big_number(ui, &neg.to_string(), "may need a reply", RED));
        });
        ui.add_space(8.0);
        card(ui, "Mentions per week", 0.0, |ui| {
            let bars: Vec<(String, f32, Color32)> = w.by_week().into_iter().rev().take(16).rev().map(|(d, n)| (d.get(5..).unwrap_or(&d).to_string(), n, ACCENT_2)).collect();
            bar_chart(ui, &bars, 150.0);
        });
        ui.add_space(8.0);

        let mut act: Option<(usize, u8)> = None;
        let mut export = false;
        card(ui, "", 0.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, t) in ["All", "Link opportunities", "Negative", "Not dealt with"].iter().enumerate() {
                    if ui.add(egui::Button::selectable(self.br_filter == i as u8, *t)).clicked() {
                        self.br_filter = i as u8;
                    }
                }
                ui.separator();
                if ui.button("⬇ Export CSV").clicked() {
                    export = true;
                }
            });
            if self.br_filter == 1 {
                ui.label(muted("These pages mention you but don't link to you. A short, friendly note thanking them and asking for a link to your site often works."));
            }
            ui.add_space(4.0);
            let mut shown = 0;
            for (i, m) in w.mentions.iter().enumerate() {
                let keep = match self.br_filter {
                    1 => m.linked == mentions::Linked::No && !m.done,
                    2 => m.tone == mentions::Tone::Negative,
                    3 => !m.done,
                    _ => true,
                };
                if !keep || shown >= 200 {
                    continue;
                }
                shown += 1;
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(muted(if m.date.is_empty() { "–".to_string() } else { search::nice_date(&m.date) }));
                    ui.hyperlink_to(RichText::new(shorten(&m.title, 90)).strong(), &m.url);
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(muted(format!("{} · via {}", m.source, m.found_on)));
                    let tc = match m.tone {
                        mentions::Tone::Positive => GREEN,
                        mentions::Tone::Negative => RED,
                        mentions::Tone::Neutral => MUTED,
                    };
                    pill(ui, m.tone.label(), tc);
                    match m.linked {
                        mentions::Linked::Yes => pill(ui, "Links to you", GREEN),
                        mentions::Linked::No => pill(ui, "No link yet", ORANGE),
                        _ => pill(ui, "Link not checked", MUTED),
                    };
                    if m.done {
                        pill(ui, "Dealt with", BLUE);
                    }
                    ui.add_space(8.0);
                    if ui.small_button(if m.done { "Undo" } else { "✔ Dealt with" }).clicked() {
                        act = Some((i, 0));
                    }
                    if m.linked == mentions::Linked::Yes && ui.small_button("🔗 Add to Backlink Monitor").clicked() {
                        act = Some((i, 1));
                    }
                    if ui.small_button("🗑").on_hover_text("Not about you — remove").clicked() {
                        act = Some((i, 2));
                    }
                });
                if !m.snippet.is_empty() {
                    ui.label(muted(shorten(&m.snippet, 220)));
                }
            }
            if shown == 0 {
                ui.label(RichText::new("✔ Nothing here.").color(GREEN));
            }
            ui.add_space(4.0);
            ui.label(muted("Found in public news searches and Hacker News. Tone is a rough guess from the words used."));
        });
        if export {
            self.status = export_mentions(&w.mentions);
        }
        if let Some((i, what)) = act {
            let p = &mut self.store.projects[idx];
            match what {
                0 => p.brand.mentions[i].done = !p.brand.mentions[i].done,
                1 => {
                    let m = p.brand.mentions[i].clone();
                    if !p.backlinks.iter().any(|b| b.source_url == m.url) {
                        p.backlinks.push(Backlink { source_url: m.url, target: p.domain.clone(), status: LinkStatus::Live, first_seen: m.date, last_checked: model::today(), note: "From Brand Monitoring".into(), ..Default::default() });
                        self.status = "Added to Backlink Monitor".into();
                    }
                }
                _ => {
                    p.brand.mentions.remove(i);
                }
            }
            self.dirty = true;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Local SEO

    fn page_local(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        if self.store.projects.get(idx).is_none() {
            return;
        }
        let ua = self.ua();
        let checking = self.lc_job.is_some();
        let mut start = false;
        {
            let p = &mut self.store.projects[idx];
            if p.business.name.trim().is_empty() && !p.sample && !p.name.is_empty() {
                p.business.name = p.name.clone();
            }
            let b = &mut p.business;
            let dirty = &mut self.dirty;
            card(ui, "Your business details", 0.0, |ui| {
                ui.label(muted("Write them exactly as they should appear everywhere: on your website, Google Maps and every directory. Search engines trust a business more when these all match."));
                ui.add_space(4.0);
                let wide = ui.available_width() > 760.0;
                let cols = if wide { 4 } else { 2 };
                egui::Grid::new("lc_form").num_columns(cols).spacing([12.0, 8.0]).show(ui, |ui| {
                    let mut field = |ui: &mut egui::Ui, label: &str, v: &mut String, hint: &str, n: &mut usize| {
                        ui.label(label);
                        if ui.add(egui::TextEdit::singleline(v).hint_text(hint).desired_width(220.0)).changed() {
                            *dirty = true;
                        }
                        *n += 2;
                        if *n % cols == 0 {
                            ui.end_row();
                        }
                    };
                    let mut n = 0;
                    field(ui, "Business name", &mut b.name, "Example Ltd", &mut n);
                    field(ui, "Phone", &mut b.phone, "01234 567890", &mut n);
                    field(ui, "Street", &mut b.street, "12 High Street", &mut n);
                    field(ui, "Town or city", &mut b.city, "Springfield", &mut n);
                    field(ui, "Postcode", &mut b.postcode, "SP1 2AB", &mut n);
                    field(ui, "Country code", &mut b.country, "GB", &mut n);
                    ui.label("Kind of business");
                    egui::ComboBox::from_id_salt("lc_kind")
                        .selected_text(if b.category.is_empty() { "Local business".to_string() } else { b.category.clone() })
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for k in ["LocalBusiness", "Bakery", "Restaurant", "CafeOrCoffeeShop", "BarOrPub", "Store", "ClothingStore", "HairSalon", "BeautySalon", "Dentist", "Physician", "Plumber", "Electrician", "AutoRepair", "RealEstateAgent", "AccountingService", "LegalService", "Hotel", "ExerciseGym", "ChildCare", "VeterinaryCare", "ProfessionalService"] {
                                if ui.selectable_label(b.category == k, k).clicked() {
                                    b.category = k.to_string();
                                    *dirty = true;
                                }
                            }
                        });
                    n += 2;
                    if n % cols == 0 {
                        ui.end_row();
                    }
                });
                ui.add_space(4.0);
                ui.label("Opening hours (one line each, like Mo-Fr 09:00-17:30)");
                if ui.add(egui::TextEdit::multiline(&mut b.hours).hint_text("Mo-Fr 09:00-17:30\nSa 10:00-16:00").desired_rows(2).desired_width(fitw(ui, 360.0))).changed() {
                    *dirty = true;
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if checking {
                        ui.spinner();
                        ui.label("Reading your website…");
                    } else if primary_button(ui, "🔎 Check my website").clicked() {
                        start = true;
                    }
                    if let Some(c) = &b.last_check {
                        ui.label(muted(format!("Last checked {}", search::nice_date(&c.date))));
                    }
                });
            });
        }
        if start {
            let p = &self.store.projects[idx];
            self.lc_job = Some((idx, local::start(p.domain.clone(), p.business.clone(), ua, ui.ctx().clone())));
        }
        ui.add_space(8.0);
        let p = &self.store.projects[idx];
        let b = p.business.clone();
        let domain = p.domain.clone();

        if let Some(c) = &b.last_check {
            card(ui, "How your website shows your business", 0.0, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(170.0);
                        gauge(ui, c.score, 150.0, "local score");
                    });
                    ui.vertical(|ui| {
                        for (lvl, text) in &c.findings {
                            ui.horizontal_wrapped(|ui| {
                                let (mark, col) = match lvl {
                                    1 => ("✘", RED),
                                    2 => ("!", ORANGE),
                                    _ => ("✔", GREEN),
                                };
                                ui.label(RichText::new(mark).color(col).strong());
                                ui.label(RichText::new(text).color(TEXT));
                            });
                        }
                    });
                });
                ui.add_space(6.0);
                egui::ScrollArea::horizontal().id_salt("lc_pages_h").show(ui, |ui| {
                    egui::Grid::new("lc_pages").striped(true).num_columns(7).spacing([18.0, 6.0]).show(ui, |ui| {
                        for h in ["Page", "Name", "Phone", "Address", "Tappable phone", "Map", "Markup"] {
                            ui.label(RichText::new(h).strong().color(MUTED));
                        }
                        ui.end_row();
                        let yes = |ui: &mut egui::Ui, v: bool| {
                            ui.label(if v { RichText::new("✔").color(GREEN) } else { RichText::new("–").color(MUTED) });
                        };
                        for pg in &c.pages {
                            ui.hyperlink_to(shorten(&path_of(&pg.url), 40), &pg.url);
                            if !(200..400).contains(&pg.status) {
                                ui.label(RichText::new(format!("couldn't read (code {})", pg.status)).color(RED));
                                ui.end_row();
                                continue;
                            }
                            yes(ui, pg.has_name);
                            yes(ui, pg.has_phone);
                            yes(ui, pg.has_postcode);
                            yes(ui, pg.tel_link);
                            yes(ui, pg.map);
                            yes(ui, pg.schema);
                            ui.end_row();
                        }
                    });
                });
            });
            ui.add_space(8.0);
        }

        let list = local::listings(&b);
        let done = list.iter().filter(|l| b.listings_done.iter().any(|d| d == l.0)).count();
        let mut toggle: Option<String> = None;
        let nc = ncols(ui, 2, 440.0);
        ui.columns(nc, |c| {
            card(&mut c[0], "Map and review listings", 0.0, |ui| {
                ui.label(muted(format!("{done} of {} confirmed. Check each one shows the same name, address and phone as above; claim the ones you're missing.", list.len())));
                ui.add_space(4.0);
                for (name, what, claim, check) in &list {
                    ui.horizontal_wrapped(|ui| {
                        let mut on = b.listings_done.iter().any(|d| d == name);
                        if ui.checkbox(&mut on, "").on_hover_text("Tick once your listing is there and its details match").changed() {
                            toggle = Some(name.to_string());
                        }
                        ui.label(RichText::new(*name).strong().color(TEXT));
                        ui.label(muted(*what));
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(28.0);
                        ui.hyperlink_to("Am I listed? ↗", check);
                        ui.hyperlink_to("Claim or edit ↗", *claim);
                    });
                }
            });
            let code = local::markup(&b, &domain);
            card(&mut c[1 % nc], "Markup for your website", 0.0, |ui| {
                ui.label(muted("Paste this into your site's <head> (most website builders have a box for \u{201c}header code\u{201d}). It tells search engines your business details in their own format."));
                ui.add_space(4.0);
                let mut shown = code.as_str();
                ui.add(egui::TextEdit::multiline(&mut shown).font(egui::TextStyle::Monospace).desired_rows(10).desired_width(f32::INFINITY));
                ui.horizontal_wrapped(|ui| {
                    if ui.button("📋 Copy").clicked() {
                        ui.ctx().copy_text(code.clone());
                        self.status = "Markup copied".into();
                    }
                    ui.hyperlink_to("Test it with Google ↗", "https://search.google.com/test/rich-results");
                });
            });
        });
        if let Some(name) = toggle {
            let d = &mut self.store.projects[idx].business.listings_done;
            if let Some(i) = d.iter().position(|x| *x == name) {
                d.remove(i);
            } else {
                d.push(name);
            }
            self.dirty = true;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Ad Builder

    fn page_ad_builder(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let domain = p.domain.clone();
        let business = if p.business.name.trim().is_empty() { p.name.clone() } else { p.business.name.trim().to_string() };
        let city = p.business.city.clone();
        let vols = p.volumes.clone();
        // Topics from the keyword strategy, for making ad groups.
        let topics = strategy::topics(&p.keyword_list, &[]);
        let searches: Vec<String> = p.search.as_ref().map(|d| d.queries.iter().map(|r| r.key.to_lowercase()).collect()).unwrap_or_default();

        let mut from_topics = false;
        let mut add_empty = false;
        let mut export = false;
        {
            let plan = &mut self.store.projects[idx].ad_plan;
            if plan.final_url.is_empty() {
                plan.final_url = format!("https://{}/", domain.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/'));
            }
            let dirty = &mut self.dirty;
            card(ui, "Campaign", 0.0, |ui| {
                ui.label(muted("Plan search ads around your keyword topics: each ad group has its keywords and one responsive ad (up to 15 headlines and 4 descriptions that Google mixes). Then bring the file into Google Ads."));
                ui.add_space(4.0);
                egui::Grid::new("ab_campaign").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Campaign name");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut plan.campaign).hint_text(format!("{business} – Search")).desired_width(fitw(ui, 320.0))).changed();
                    ui.end_row();
                    ui.label("Ads open this page");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut plan.final_url).desired_width(fitw(ui, 320.0))).changed();
                    ui.end_row();
                    ui.label("Daily budget");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut plan.daily_budget).hint_text("e.g. 15").desired_width(80.0)).changed();
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!topics.is_empty(), egui::Button::new("➕ Ad groups from Keyword Strategy")).on_hover_text("One ad group per topic, buying topics first").clicked() {
                        from_topics = true;
                    }
                    if ui.button("➕ Empty ad group").clicked() {
                        add_empty = true;
                    }
                    if ui.add_enabled(!plan.groups.is_empty(), egui::Button::new("⬇ Export for Google Ads")).clicked() {
                        export = true;
                    }
                    ui.hyperlink_to("Get Google Ads Editor ↗", "https://ads.google.com/intl/en/home/tools/ads-editor/");
                });
                ui.label(muted("To bring it in: open Google Ads Editor, choose your account, then Account → Import → From file and pick the exported file. Review, then Post. New campaigns start paused."));
            });
        }
        let plan_now = self.store.projects[idx].ad_plan.clone();
        if from_topics {
            let mut topics_sorted = topics.clone();
            topics_sorted.sort_by_key(|t| (!matches!(t.intent, Intent::Transactional | Intent::Commercial), std::cmp::Reverse(t.demand)));
            let plan = &mut self.store.projects[idx].ad_plan;
            let mut n = 0;
            for t in topics_sorted.iter().filter(|t| t.name != "Other ideas").take(10) {
                if plan.groups.iter().any(|g| g.name == t.name) {
                    continue;
                }
                let kws: Vec<String> = t.keywords.iter().map(|k| k.keyword.clone()).collect();
                plan.groups.push(adplan::group_for(&t.name, &t.pillar, &kws, &business, &city));
                n += 1;
            }
            self.status = format!("Added {n} ad groups");
            self.dirty = true;
            return;
        }
        if add_empty {
            let plan = &mut self.store.projects[idx].ad_plan;
            let mut g = adplan::AdGroup { name: format!("Ad group {}", plan.groups.len() + 1), ..Default::default() };
            g.pad();
            plan.groups.push(g);
            self.ab_group = plan.groups.len() - 1;
            self.dirty = true;
            return;
        }
        if export {
            let name = format!("google-ads-{}", domain.replace(['/', ':', '.'], "-"));
            self.status = write_csv(&name, adplan::editor_rows(&plan_now));
        }
        ui.add_space(8.0);
        if plan_now.groups.is_empty() {
            card(ui, "No ad groups yet", 100.0, |ui| {
                ui.label("Make them from your Keyword Strategy topics (add keywords there first), or start an empty one.");
            });
            return;
        }

        // Ad group picker.
        self.ab_group = self.ab_group.min(plan_now.groups.len() - 1);
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, g) in plan_now.groups.iter().enumerate() {
                let bad = g.problems().iter().any(|(hard, _)| *hard);
                let label = format!("{}{}", if bad { "⚠ " } else { "" }, if g.name.is_empty() { "Ad group" } else { &g.name });
                if ui.add(egui::Button::selectable(self.ab_group == i, label)).clicked() {
                    self.ab_group = i;
                }
            }
        });
        ui.add_space(6.0);

        let gi = self.ab_group;
        let group_vol: (u32, f64, f64, usize) = {
            let g = &plan_now.groups[gi];
            let mut t = (0u32, f64::MAX, 0f64, 0usize);
            for k in g.keyword_list() {
                if let Some(m) = vols.get(&k) {
                    t.0 += m.searches;
                    t.3 += 1;
                    if m.high_bid > 0.0 {
                        t.1 = t.1.min(m.low_bid);
                        t.2 = t.2.max(m.high_bid);
                    }
                }
            }
            t
        };
        let currency = vols.values().find(|m| !m.currency.is_empty()).map(|m| m.currency.clone()).unwrap_or_default();
        let nc = ncols(ui, 2, 460.0);
        let mut suggest = false;
        let mut mix = false;
        let mut ai_ads = false;
        let mut ai_ads_undo = false;
        let ai_ready = self.ai.ready();
        let ai_writing = matches!(self.ai_job.as_ref().map(|j| j.kind), Some(AiKind::Ads(_)));
        let ai_free = self.ai_job.is_none();
        let can_undo = self.ab_undo.as_ref().is_some_and(|(p, g, _, _)| *p == idx && *g == gi);
        ui.columns(nc, |c| {
            let dirty = &mut self.dirty;
            let g = &mut self.store.projects[idx].ad_plan.groups[gi];
            card(&mut c[0], "Ad group", 0.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(fitw(ui, 240.0))).changed();
                    if ui.small_button("🗑 Remove group").clicked() {
                        remove = Some(gi);
                    }
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Keywords (one per line)").strong());
                *dirty |= ui.add(egui::TextEdit::multiline(&mut g.keywords).desired_rows(4).desired_width(f32::INFINITY)).changed();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Match");
                    for m in adplan::MatchType::ALL {
                        if ui.add(egui::Button::selectable(g.match_type == m, m.label())).on_hover_text(m.help()).clicked() {
                            g.match_type = m;
                            *dirty = true;
                        }
                    }
                });
                ui.label(muted(g.match_type.help()));
                if group_vol.3 > 0 {
                    let mut line = format!("{} searches a month for {} of these keywords", fmt_num(group_vol.0 as u64), group_vol.3);
                    if group_vol.2 > 0.0 {
                        let m = google::KeywordMetrics { low_bid: group_vol.1, high_bid: group_vol.2, currency: currency.clone(), ..Default::default() };
                        line.push_str(&format!(" · top-of-page bids {}", m.bid_label()));
                    }
                    ui.label(RichText::new(line).color(ACCENT_2));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Headlines ({} of 15, up to {} characters)", g.filled_headlines().len(), adplan::HEADLINE_MAX)).strong());
                    if ui.small_button("↻ Suggest").on_hover_text("Fill the empty boxes with ideas").clicked() {
                        suggest = true;
                    }
                    let hover = if ai_ready { "The AI writes all 15 headlines and 4 descriptions for these keywords (Undo brings yours back)" } else { "Add an AI key under Connections first" };
                    if ui.add_enabled(ai_ready && ai_free, egui::Button::new("✨ Write with AI").small()).on_hover_text(hover).clicked() {
                        ai_ads = true;
                    }
                    if can_undo && ui.add_enabled(ai_free, egui::Button::new("↶ Undo").small()).clicked() {
                        ai_ads_undo = true;
                    }
                    if ai_writing {
                        ui.spinner();
                    }
                });
                g.pad();
                for (i, h) in g.headlines.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(muted(format!("{:>2}", i + 1)));
                        *dirty |= ui.add(egui::TextEdit::singleline(h).desired_width(fitw(ui, 300.0))).changed();
                        let n = h.chars().count();
                        ui.label(RichText::new(format!("{n}/{}", adplan::HEADLINE_MAX)).size(11.5).color(if n > adplan::HEADLINE_MAX { RED } else { MUTED }));
                    });
                }
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Descriptions (up to {} characters)", adplan::DESCRIPTION_MAX)).strong());
                for (i, d) in g.descriptions.iter_mut().enumerate() {
                    ui.horizontal_top(|ui| {
                        ui.label(muted(format!("{}", i + 1)));
                        *dirty |= ui.add(egui::TextEdit::multiline(d).desired_rows(2).desired_width(fitw(ui, 380.0))).changed();
                        let n = d.chars().count();
                        ui.label(RichText::new(format!("{n}/{}", adplan::DESCRIPTION_MAX)).size(11.5).color(if n > adplan::DESCRIPTION_MAX { RED } else { MUTED }));
                    });
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Shown address:");
                    ui.label(muted(format!("{domain}/")));
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut g.path1).hint_text("path").desired_width(100.0)).changed();
                    ui.label(muted("/"));
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut g.path2).hint_text("path").desired_width(100.0)).changed();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Opens (if not the campaign's page)");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut g.final_url).hint_text("https://…").desired_width(fitw(ui, 260.0))).changed();
                });
            });
            let g = self.store.projects[idx].ad_plan.groups[gi].clone();
            let ui = &mut c[1 % nc];
            card(ui, "Preview", 0.0, |ui| {
                let hs = g.filled_headlines();
                let ds = g.filled_descriptions();
                let k = hs.len().max(1);
                let pick: Vec<&str> = (0..3.min(hs.len())).map(|i| hs[(i + self.ab_mix * 3) % k]).collect();
                let mut seen: Vec<&str> = Vec::new();
                for h in pick {
                    if !seen.contains(&h) {
                        seen.push(h);
                    }
                }
                egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0, BORDER)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Sponsored").size(12.0).strong().color(TEXT));
                    });
                    let path: Vec<&str> = [g.path1.trim(), g.path2.trim()].into_iter().filter(|x| !x.is_empty()).collect();
                    let shown = if path.is_empty() { domain.clone() } else { format!("{domain} › {}", path.join(" › ")) };
                    ui.label(RichText::new(shown).size(12.5).color(Color32::from_rgb(32, 33, 36)));
                    ui.add(egui::Label::new(RichText::new(if seen.is_empty() { "Your headline".to_string() } else { seen.join(" | ") }).size(19.0).color(Color32::from_rgb(26, 13, 171))).wrap());
                    let desc = if ds.is_empty() { "Your description".to_string() } else { ds.iter().take(2).copied().collect::<Vec<_>>().join(" ") };
                    ui.add(egui::Label::new(RichText::new(desc).size(13.5).color(Color32::from_rgb(77, 81, 86))).wrap());
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("↻ Show another mix").clicked() {
                        mix = true;
                    }
                    ui.label(muted("Google tries different mixes and learns which works best."));
                });
                ui.add_space(6.0);
                let probs = g.problems();
                if probs.is_empty() {
                    ui.label(RichText::new("✔ Ready to go.").color(GREEN));
                }
                for (hard, text) in probs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(if hard { "✘" } else { "!" }).strong().color(if hard { RED } else { ORANGE }));
                        ui.label(RichText::new(text).color(TEXT));
                    });
                }
            });
            ui.add_space(8.0);
            // Spend estimate.
            if group_vol.0 > 0 && group_vol.2 > 0.0 {
                card(ui, "What it might cost", 0.0, |ui| {
                    let (lo_clicks, hi_clicks) = (group_vol.0 as f64 * 0.03, group_vol.0 as f64 * 0.06);
                    let money = |v: f64| google::KeywordMetrics::money(&currency, v);
                    ui.label(format!(
                        "If your ads show for most of these searches and 3–6% of people click, that's about {}–{} clicks a month, costing roughly {}–{} a month.",
                        fmt_num(lo_clicks as u64),
                        fmt_num(hi_clicks as u64),
                        money(lo_clicks * group_vol.1),
                        money(hi_clicks * group_vol.2)
                    ));
                    if let Ok(b) = plan_now.daily_budget.trim().trim_start_matches(['£', '$', '€']).parse::<f64>() {
                        ui.label(muted(format!("Your daily budget allows about {} a month across the whole campaign; Google spends up to that and no more.", money(b * 30.4))));
                    }
                    ui.label(muted("A rough guide from Google's bid ranges, not a quote."));
                });
                ui.add_space(8.0);
            }
            // Negative keywords.
            let sugg = adplan::suggest_negatives(&self.store.projects[idx].ad_plan, &searches);
            let dirty = &mut self.dirty;
            let plan = &mut self.store.projects[idx].ad_plan;
            card(ui, "Negative keywords (whole campaign)", 0.0, |ui| {
                ui.label(muted("Searches with these words never show your ads, so you don't pay for people looking for jobs, free stuff or instructions."));
                *dirty |= ui.add(egui::TextEdit::multiline(&mut plan.negatives).hint_text("one per line").desired_rows(3).desired_width(f32::INFINITY)).changed();
                if !sugg.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Suggestions").size(12.5).color(MUTED));
                    ui.horizontal_wrapped(|ui| {
                        for (w, why) in sugg.iter().take(16) {
                            if ui.small_button(format!("+ {w}")).on_hover_text(why).clicked() {
                                if !plan.negatives.is_empty() && !plan.negatives.ends_with('\n') {
                                    plan.negatives.push('\n');
                                }
                                plan.negatives.push_str(w);
                                *dirty = true;
                            }
                        }
                    });
                }
            });
        });
        if mix {
            self.ab_mix += 1;
        }
        if ai_ads_undo {
            if let Some((pi, g, h, d)) = self.ab_undo.take() {
                if let Some(grp) = self.store.projects.get_mut(pi).and_then(|p| p.ad_plan.groups.get_mut(g)) {
                    grp.headlines = h;
                    grp.descriptions = d;
                    self.dirty = true;
                }
            }
        }
        if ai_ads {
            let p = &self.store.projects[idx];
            let g = &p.ad_plan.groups[gi];
            let mut kws = g.keyword_list();
            if kws.is_empty() {
                kws.push(g.name.to_lowercase());
            }
            let prompt = ai::ads_prompt(&business, &domain, &kws, &city, &Self::ai_facts(p));
            self.start_ai(idx, AiKind::Ads(gi), ai::SYSTEM_WRITER, prompt, 1500, ui.ctx());
        }
        if suggest {
            let g = &mut self.store.projects[idx].ad_plan.groups[gi];
            let main = g.keyword_list().first().cloned().unwrap_or_else(|| g.name.to_lowercase());
            g.pad();
            let have: Vec<String> = g.headlines.iter().map(|h| h.trim().to_lowercase()).collect();
            let mut fresh = adplan::suggest_headlines(&main, &business, &city).into_iter().filter(|n| !have.contains(&n.to_lowercase()));
            for h in g.headlines.iter_mut().filter(|h| h.trim().is_empty()) {
                if let Some(n) = fresh.next() {
                    *h = n;
                }
            }
            let have: Vec<String> = g.descriptions.iter().map(|h| h.trim().to_lowercase()).collect();
            let mut fresh = adplan::suggest_descriptions(&main, &business, &city).into_iter().filter(|n| !have.contains(&n.to_lowercase()));
            for d in g.descriptions.iter_mut().filter(|d| d.trim().is_empty()) {
                if let Some(n) = fresh.next() {
                    *d = n;
                }
            }
            self.dirty = true;
        }
        if let Some(i) = remove {
            self.store.projects[idx].ad_plan.groups.remove(i);
            self.ab_group = i.saturating_sub(1);
            self.dirty = true;
        }
    }

    /// Adds pictures to a project's display ad, skipping ones it already has in the same shape.
    fn add_pictures(&mut self, idx: usize, found: Vec<display::Picture>) {
        let Some(p) = self.store.projects.get_mut(idx) else { return };
        let mut n = 0;
        for f in found {
            if p.display.pictures.iter().any(|o| o.shape == f.shape && (o.path == f.path || (o.source == f.source && o.width == f.width && o.height == f.height))) {
                continue;
            }
            p.display.pictures.push(f);
            n += 1;
        }
        if n > 0 {
            self.dirty = true;
        }
        self.status = format!("Added {n} picture{}", if n == 1 { "" } else { "s" });
    }

    /// A small copy of a picture for the screen (read once, then kept).
    fn picture_texture(&mut self, ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
        if let Some(t) = self.dp_tex.get(path) {
            return t.clone();
        }
        let t = display::load(path).ok().map(|img| {
            let rgba = img.thumbnail(640, 640).to_rgba8();
            let ci = egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw());
            ctx.load_texture(format!("pic:{path}"), ci, egui::TextureOptions::LINEAR)
        });
        self.dp_tex.insert(path.to_string(), t.clone());
        t
    }

    fn page_display(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let ctx = ui.ctx().clone();
        let domain = p.domain.clone();
        let business = Self::business_name(p);
        let city = p.business.city.clone();
        let facts = Self::ai_facts(p);
        // The project's main topic and keywords, for suggestions.
        let mut keywords: Vec<(String, u32)> = p.keyword_list.iter().map(|k| (k.keyword.clone(), k.popularity)).collect();
        keywords.extend(p.keywords.iter().map(|k| (k.keyword.clone(), k.volume.map(|v| ((v as f32).sqrt() / 3.0) as u32).unwrap_or(0))));
        keywords.sort_by_key(|(_, pop)| std::cmp::Reverse(*pop));
        let mut kw_list: Vec<String> = Vec::new();
        for (k, _) in keywords {
            if !kw_list.contains(&k) && !k.contains(" near me") {
                kw_list.push(k);
            }
        }
        let topic = p.ad_plan.groups.first().and_then(|g| g.keyword_list().first().cloned()).or_else(|| kw_list.first().cloned()).unwrap_or_else(|| p.name.clone());
        let competitors = p.competitors.clone();
        let mut talk_sites: Vec<String> = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).map(|b| b.referring_domain()).collect();
        for m in &p.brand.mentions {
            let h = m.source_url.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or("").trim_start_matches("www.").to_string();
            if !h.is_empty() && !talk_sites.contains(&h) && !h.contains("news.google") && !h.contains("bing.com") {
                talk_sites.push(h);
            }
        }
        talk_sites.truncate(20);
        let interests = display::interest_ideas(&p.business.category, &kw_list);
        let ai_ready = self.ai.ready();
        let ai_writing = matches!(self.ai_job.as_ref().map(|j| j.kind), Some(AiKind::Display));
        let ai_free = self.ai_job.is_none();
        let can_undo = self.dp_undo.as_ref().is_some_and(|(i, ..)| *i == idx);
        let finding = self.dp_job.is_some();
        let ads_data = p.ads.clone();

        // 1. The campaign.
        let mut fill = false;
        let mut ai_go = false;
        let mut undo = false;
        let mut export = false;
        let mut add_path = false;
        let mut from_site = false;
        {
            let d = &mut self.store.projects[idx].display;
            d.pad();
            if d.final_url.is_empty() {
                d.final_url = format!("https://{}/", domain.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/'));
            }
            if d.business_name.is_empty() {
                d.business_name = business.chars().take(display::NAME_MAX).collect();
            }
            let dirty = &mut self.dirty;
            card(ui, "Display campaign", 0.0, |ui| {
                ui.label(muted("Display ads are pictures with text shown on millions of websites, videos and apps to people who aren't searching right now: good for being remembered, reaching people like your customers, and reminding past visitors. You give Google pictures, a logo and a few lines of text; it builds the ads in every size."));
                ui.add_space(4.0);
                egui::Grid::new("dp_campaign").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                    ui.label("Campaign name");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut d.campaign).hint_text(format!("{business} – Display")).desired_width(fitw(ui, 320.0))).changed();
                    ui.end_row();
                    ui.label("Ads open this page");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut d.final_url).desired_width(fitw(ui, 320.0))).changed();
                    ui.end_row();
                    ui.label("Daily budget");
                    ui.horizontal_wrapped(|ui| {
                        *dirty |= ui.add(egui::TextEdit::singleline(&mut d.daily_budget).hint_text("e.g. 10").desired_width(80.0)).changed();
                        if let Some(est) = display::budget_estimate(&d.daily_budget, ads_data.as_ref()) {
                            let tip = if est.from_account {
                                "Rough monthly display range estimated from your Google Ads click costs (display clicks usually cost less than search)."
                            } else {
                                "Rough monthly display range using typical small-business averages (£0.20–£0.60 per click, ~0.35%–0.6% click-through)."
                            };
                            ui.label(
                                RichText::new(format!(
                                    "~{}{:.0}/mo · est. {}–{} clicks · {}–{} views",
                                    est.currency,
                                    est.monthly_spend,
                                    fmt_num(est.clicks_low),
                                    fmt_num(est.clicks_high),
                                    fmt_num(est.views_low),
                                    fmt_num(est.views_high),
                                ))
                                .size(12.0)
                                .color(MUTED),
                            )
                            .on_hover_text(tip);
                        }
                    });
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("✍ Fill in the text for me").on_hover_text("Fills the empty text boxes from your business and main topic").clicked() {
                        fill = true;
                    }
                    let hover = if ai_ready { "The AI writes the long headline, 5 headlines and 5 descriptions (Undo brings yours back)" } else { "Add an AI key under Connections first" };
                    if ui.add_enabled(ai_ready && ai_free, egui::Button::new("✨ Write with AI")).on_hover_text(hover).clicked() {
                        ai_go = true;
                    }
                    if can_undo && ui.add_enabled(ai_free, egui::Button::new("↶ Undo")).clicked() {
                        undo = true;
                    }
                    if ai_writing {
                        ui.spinner();
                    }
                    if primary_button(ui, "⬇ Export upload kit").on_hover_text("A folder in Downloads with the pictures cut to Google's sizes, the text and step-by-step instructions").clicked() {
                        export = true;
                    }
                    ui.hyperlink_to("Open Google Ads ↗", "https://ads.google.com/");
                });
                ui.label(muted("Display clicks usually cost far less than search clicks, but fewer people buy straight away: start with a small budget and judge it after a couple of weeks."));
            });
        }
        ui.add_space(8.0);

        // Textures for every picture, read before the pictures are borrowed for editing.
        let paths: Vec<String> = self.store.projects[idx].display.pictures.iter().map(|p| p.path.clone()).collect();
        let texs: Vec<Option<egui::TextureHandle>> = paths.iter().map(|p| self.picture_texture(&ctx, p)).collect();
        let plan_now = self.store.projects[idx].display.clone();
        let first = |shape: Shape| plan_now.pictures.iter().position(|p| p.shape == shape).and_then(|i| texs[i].clone().map(|t| (t, plan_now.pictures[i].crop(shape))));
        let (wide, square, logo) = (first(Shape::Landscape), first(Shape::Square), first(Shape::Logo));

        let mut remove: Option<usize> = None;
        let mut duplicate: Option<(usize, Shape)> = None;
        let mut mix = false;
        card(ui, "Preview", 0.0, |ui| {
            display_previews(ui, &plan_now, wide.as_ref(), square.as_ref(), logo.as_ref(), self.ab_mix);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("↻ Show another mix").clicked() {
                    mix = true;
                }
                ui.label(muted("Google mixes your pictures and lines in hundreds of sizes; these are four common ones."));
            });
        });
        ui.add_space(8.0);
        let nc = ncols(ui, 2, 460.0);
        ui.columns(nc, |c| {
            // 2. Pictures.
            let dirty = &mut self.dirty;
            let dp_path = &mut self.dp_path;
            let notes = &self.dp_notes;
            let d = &mut self.store.projects[idx].display;
            card(&mut c[0], "Pictures and logos", 0.0, |ui| {
                ui.label(muted("Google needs at least one wide (1.91:1) and one square picture, and a square logo helps. Each picture is cut to its shape: the preview shows exactly what's kept."));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::TextEdit::singleline(dp_path).hint_text("a picture file or a folder of pictures").desired_width(fitw(ui, 260.0)));
                    if ui.add_enabled(!dp_path.trim().is_empty(), egui::Button::new("Add")).clicked() {
                        add_path = true;
                    }
                    if ui.add_enabled(!finding, egui::Button::new(if finding { "Looking…" } else { "🌐 Use pictures from my website" })).on_hover_text("Downloads the large pictures from the page your ads open").clicked() {
                        from_site = true;
                    }
                });
                ui.label(muted("Or drop picture files (or a folder) onto this window."));
                for n in notes {
                    ui.label(RichText::new(n).size(12.5).color(ORANGE));
                }
                ui.horizontal_wrapped(|ui| {
                    for s in Shape::ALL {
                        let n = d.of(s).len();
                        let need = matches!(s, Shape::Landscape | Shape::Square);
                        pill(ui, &format!("{}: {n}", s.label()), if n > 0 { GREEN } else if need { RED } else { MUTED });
                    }
                });
                ui.add_space(4.0);
                let existing_pairs: Vec<(String, Shape)> = d.pictures.iter().map(|p| (p.path.clone(), p.shape)).collect();
                for (i, pic) in d.pictures.iter_mut().enumerate() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        let box_size = match pic.shape {
                            Shape::Landscape => Vec2::new(130.0, 68.0),
                            Shape::Square | Shape::Logo => Vec2::new(68.0, 68.0),
                            Shape::LogoWide => Vec2::new(130.0, 32.5),
                        };
                        let (slot, _) = ui.allocate_exact_size(Vec2::new(132.0, 70.0), Sense::hover());
                        let r = egui::Rect::from_center_size(slot.center(), box_size);
                        match &texs[i] {
                            Some(t) => {
                                let (x0, y0, x1, y1) = pic.crop(pic.shape);
                                ui.painter().image(t.id(), r, egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)), Color32::WHITE);
                            }
                            None => {
                                ui.painter().rect_filled(r, CornerRadius::same(4), Color32::from_rgb(240, 240, 244));
                                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "can't show", egui::FontId::proportional(11.0), MUTED);
                            }
                        }
                        ui.painter().rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, BORDER), egui::StrokeKind::Outside);
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(display::short_name(&pic.source)).strong().color(TEXT));
                                if ui.small_button("🗑").on_hover_text("Remove").clicked() {
                                    remove = Some(i);
                                }
                            });
                            let (cw, ch) = pic.cropped_size();
                            ui.label(muted(format!("{}×{} · {} KB · kept {}×{}", pic.width, pic.height, (pic.bytes / 1024).max(1), cw, ch)));
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("Use as").size(11.5).color(MUTED));
                                egui::ComboBox::from_id_salt(("dp_shape", i)).selected_text(pic.shape.label()).show_ui(ui, |ui| {
                                    for s in Shape::ALL {
                                        *dirty |= ui.selectable_value(&mut pic.shape, s, s.label()).changed();
                                    }
                                });
                                if let Some(other) = pic.also_fits() {
                                    if !existing_pairs.iter().any(|(path, sh)| *path == pic.path && *sh == other) {
                                        let label = if other == Shape::Square { "+ Also use as square" } else { "+ Also use as wide" };
                                        if ui.small_button(label).on_hover_text("Reuse this same photo cropped for the other required shape").clicked() {
                                            duplicate = Some((i, other));
                                        }
                                    }
                                }
                            });
                            let have = pic.width as f32 / pic.height.max(1) as f32;
                            let ratio = pic.shape.ratio();
                            if (have - ratio).abs() / ratio > 0.03 {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Keep").size(11.5).color(MUTED));
                                    let opts: [(&str, f32); 3] = if have > ratio { [("Left", 0.0), ("Centre", 0.5), ("Right", 1.0)] } else { [("Top", 0.0), ("Middle", 0.5), ("Bottom", 1.0)] };
                                    for (name, v) in opts {
                                        let cur = if have > ratio { pic.focus.0 } else { pic.focus.1 };
                                        if ui.add(egui::Button::selectable((cur - v).abs() < 0.01, RichText::new(name).size(11.5))).clicked() {
                                            if have > ratio {
                                                pic.focus.0 = v;
                                            } else {
                                                pic.focus.1 = v;
                                            }
                                            *dirty = true;
                                        }
                                    }
                                });
                            }
                            for (hard, t) in pic.problems() {
                                ui.label(RichText::new(t).size(12.0).color(if hard { RED } else { ORANGE }));
                            }
                        });
                    });
                }
            });
            c[0].add_space(8.0);

            // 3. Text.
            card(&mut c[0], "Text", 0.0, |ui| {
                let counter = |ui: &mut egui::Ui, s: &str, max: usize| {
                    let n = s.trim().chars().count();
                    ui.label(RichText::new(format!("{n}/{max}")).size(11.5).color(if n > max { RED } else { MUTED }));
                };
                ui.label(RichText::new("Business name").strong());
                ui.horizontal(|ui| {
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut d.business_name).desired_width(fitw(ui, 260.0))).changed();
                    counter(ui, &d.business_name, display::NAME_MAX);
                });
                ui.add_space(4.0);
                ui.label(RichText::new("Long headline").strong());
                ui.horizontal_top(|ui| {
                    *dirty |= ui.add(egui::TextEdit::multiline(&mut d.long_headline).hint_text("Shown with the description when there's room").desired_rows(2).desired_width(fitw(ui, 380.0))).changed();
                    counter(ui, &d.long_headline, display::LONG_MAX);
                });
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Short headlines ({} of {})", d.filled_headlines().len(), display::HEADLINES)).strong());
                for h in d.headlines.iter_mut() {
                    ui.horizontal(|ui| {
                        *dirty |= ui.add(egui::TextEdit::singleline(h).desired_width(fitw(ui, 300.0))).changed();
                        counter(ui, h, display::SHORT_MAX);
                    });
                }
                ui.add_space(4.0);
                ui.label(RichText::new(format!("Descriptions ({} of {})", d.filled_descriptions().len(), display::DESCRIPTIONS)).strong());
                for t in d.descriptions.iter_mut() {
                    ui.horizontal_top(|ui| {
                        *dirty |= ui.add(egui::TextEdit::multiline(t).desired_rows(2).desired_width(fitw(ui, 380.0))).changed();
                        counter(ui, t, display::DESC_MAX);
                    });
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Button");
                    egui::ComboBox::from_id_salt("dp_call").selected_text(d.call.clone()).show_ui(ui, |ui| {
                        for c in display::CALLS {
                            *dirty |= ui.selectable_value(&mut d.call, c.to_string(), c).changed();
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, col, fallback) in [("Main colour", &mut d.main_color, [31u8, 111, 92]), ("Accent", &mut d.accent_color, [242u8, 154, 46])] {
                        ui.label(label);
                        let mut rgb = display::hex_color(col).unwrap_or(fallback);
                        if ui.color_edit_button_srgb(&mut rgb).on_hover_text("Click to pick a colour").changed() {
                            *col = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
                            *dirty = true;
                        }
                        *dirty |= ui.add(egui::TextEdit::singleline(col).desired_width(78.0)).changed();
                        ui.add_space(6.0);
                    }
                });
                ui.label(muted("Click a colour square to pick your brand colours. Google uses them on buttons and banner backgrounds."));
            });

            // 4. Checks.
            let ui = &mut c[1 % nc];
            card(ui, "Checks", 0.0, |ui| {
                let strength = plan_now.strength();
                let sc = match strength {
                    "Excellent" | "Good" => GREEN,
                    "Average" => ORANGE,
                    _ => RED,
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Ad strength").strong().color(TEXT));
                    pill(ui, strength, sc);
                });
                ui.add_space(4.0);
                let probs = plan_now.problems();
                if probs.is_empty() {
                    ui.label(RichText::new("✔ Ready to upload.").color(GREEN));
                }
                for (hard, text) in probs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(if hard { "✘" } else { "!" }).strong().color(if hard { RED } else { ORANGE }));
                        ui.label(RichText::new(text).color(TEXT));
                    });
                }
            });
            ui.add_space(8.0);

            // 5. Audience.
            let a = &mut self.store.projects[idx].display.audience;
            let dirty = &mut self.dirty;
            card(ui, "Who sees it", 0.0, |ui| {
                let add_lines = |field: &mut String, items: &[String]| -> bool {
                    let have: Vec<String> = field.lines().map(|l| l.trim().to_lowercase()).collect();
                    let mut changed = false;
                    for it in items {
                        if !have.contains(&it.to_lowercase()) {
                            if !field.is_empty() && !field.ends_with('\n') {
                                field.push('\n');
                            }
                            field.push_str(it);
                            changed = true;
                        }
                    }
                    changed
                };
                ui.label(RichText::new("Where").strong());
                *dirty |= ui.add(egui::TextEdit::singleline(&mut a.locations).hint_text("towns, regions or \"20 miles around Springfield\"").desired_width(f32::INFINITY)).changed();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("People who searched Google for").strong());
                    if !kw_list.is_empty() && ui.small_button("+ My keywords").on_hover_text("Your most popular keywords from Keyword Strategy and Position Tracking").clicked() {
                        *dirty |= add_lines(&mut a.searches, &kw_list.iter().take(10).cloned().collect::<Vec<_>>());
                    }
                });
                *dirty |= ui.add(egui::TextEdit::multiline(&mut a.searches).hint_text("one per line").desired_rows(3).desired_width(f32::INFINITY)).changed();
                ui.label(muted("Becomes a custom segment: Google finds people who searched these, then shows them your ads on other sites."));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("People who visit websites like").strong());
                    if !competitors.is_empty() && ui.small_button("+ My competitors").clicked() {
                        *dirty |= add_lines(&mut a.sites, &competitors);
                    }
                });
                *dirty |= ui.add(egui::TextEdit::multiline(&mut a.sites).hint_text("one website per line").desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.add_space(6.0);
                ui.label(RichText::new("Interests worth trying").strong());
                ui.horizontal_wrapped(|ui| {
                    for i in &interests {
                        let on = a.interests.iter().any(|x| x == i);
                        if ui.add(egui::Button::selectable(on, RichText::new(*i).size(12.0))).clicked() {
                            if on {
                                a.interests.retain(|x| x != i);
                            } else {
                                a.interests.push(i.to_string());
                            }
                            *dirty = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Only show on these sites").strong());
                    if !talk_sites.is_empty() && ui.small_button("+ Sites that link to or mention you").clicked() {
                        *dirty |= add_lines(&mut a.placements, &talk_sites);
                    }
                });
                *dirty |= ui.add(egui::TextEdit::multiline(&mut a.placements).hint_text("optional: leave empty to let Google find sites").desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.add_space(6.0);
                ui.label(RichText::new("Never show on").strong());
                ui.horizontal_wrapped(|ui| {
                    for (name, why) in display::SUGGESTED_EXCLUSIONS {
                        let on = a.exclude.lines().any(|l| l.trim() == name);
                        if ui.add(egui::Button::selectable(on, RichText::new(name).size(12.0))).on_hover_text(why).clicked() {
                            if on {
                                a.exclude = a.exclude.lines().filter(|l| l.trim() != name).collect::<Vec<_>>().join("\n");
                            } else {
                                add_lines(&mut a.exclude, &[name.to_string()]);
                            }
                            *dirty = true;
                        }
                    }
                });
                *dirty |= ui.add(egui::TextEdit::multiline(&mut a.exclude).hint_text("other websites, one per line").desired_rows(2).desired_width(f32::INFINITY)).changed();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Show to one person at most");
                    *dirty |= ui.add(egui::DragValue::new(&mut a.per_day).range(0..=20)).changed();
                    ui.label(if a.per_day == 0 { "times a day (0: Google decides)" } else { "times a day" });
                });
            });
        });

        if mix {
            self.ab_mix += 1;
        }
        if let Some((i, shape)) = duplicate {
            let d = &mut self.store.projects[idx].display;
            if let Some(mut copy) = d.pictures.get(i).cloned() {
                copy.shape = shape;
                copy.focus = (0.5, 0.5);
                d.pictures.insert((i + 1).min(d.pictures.len()), copy);
                self.dirty = true;
                self.status = format!("Added a {} crop of that picture", shape.label().to_lowercase());
            }
        }
        if let Some(i) = remove {
            let d = &mut self.store.projects[idx].display;
            if i < d.pictures.len() {
                d.pictures.remove(i);
                self.dirty = true;
            }
        }
        if fill {
            let d = &mut self.store.projects[idx].display;
            let (long, hs, ds) = display::suggest(&d.business_name.clone(), &topic, &city);
            if d.long_headline.trim().is_empty() {
                d.long_headline = long;
            }
            let have: Vec<String> = d.headlines.iter().map(|h| h.trim().to_lowercase()).collect();
            let mut fresh = hs.into_iter().filter(|h| !have.contains(&h.to_lowercase()));
            for h in d.headlines.iter_mut().filter(|h| h.trim().is_empty()) {
                if let Some(n) = fresh.next() {
                    *h = n;
                }
            }
            let have: Vec<String> = d.descriptions.iter().map(|h| h.trim().to_lowercase()).collect();
            let mut fresh = ds.into_iter().filter(|h| !have.contains(&h.to_lowercase()));
            for t in d.descriptions.iter_mut().filter(|t| t.trim().is_empty()) {
                if let Some(n) = fresh.next() {
                    *t = n;
                }
            }
            self.dirty = true;
        }
        if undo {
            if let Some((pi, long, h, ds)) = self.dp_undo.take() {
                if let Some(p) = self.store.projects.get_mut(pi) {
                    p.display.long_headline = long;
                    p.display.headlines = h;
                    p.display.descriptions = ds;
                    self.dirty = true;
                }
            }
        }
        if ai_go {
            let mut topics = vec![topic.clone()];
            topics.extend(kw_list.iter().take(8).cloned());
            let prompt = ai::display_prompt(&business, &domain, &topics, &city, &facts);
            self.start_ai(idx, AiKind::Display, ai::SYSTEM_WRITER, prompt, 1200, &ctx);
        }
        if add_path {
            let path = display::expand_path(&self.dp_path);
            let (found, notes) = display::pictures_at(&path);
            if !found.is_empty() {
                self.dp_path.clear();
            }
            self.add_pictures(idx, found);
            self.dp_notes = notes;
        }
        if from_site {
            let d = &self.store.projects[idx].display;
            let page = if d.final_url.trim().is_empty() { format!("https://{domain}/") } else { d.final_url.trim().to_string() };
            let known: Vec<String> = d.pictures.iter().map(|p| p.source.clone()).collect();
            let slot: Slot<(Vec<display::Picture>, Vec<String>)> = Arc::new(Mutex::new(None));
            let (s2, ua, c2) = (slot.clone(), self.ua(), ctx.clone());
            std::thread::spawn(move || {
                let r = display::pictures_from_site(&page, &ua, &known);
                *s2.lock().unwrap() = Some(r);
                c2.request_repaint();
            });
            self.dp_notes.clear();
            self.dp_job = Some((idx, slot));
        }
        if export {
            let d = self.store.projects[idx].display.clone();
            self.status = match display::export_kit(&d, &domain) {
                Ok((dir, notes)) if notes.is_empty() => format!("Saved the upload kit in {}", dir.display()),
                Ok((dir, notes)) => format!("Saved the upload kit in {} ({})", dir.display(), notes.join("; ")),
                Err(e) => format!("Couldn't save the kit: {e}"),
            };
        }
    }

    fn page_social(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let ctx = ui.ctx().clone();
        let today = model::today();
        let domain = p.domain.clone();
        let business = Self::business_name(p);
        let city = p.business.city.clone();
        let facts = Self::ai_facts(p);
        let default_url = if !p.display.final_url.trim().is_empty() {
            p.display.final_url.trim().to_string()
        } else {
            format!("https://{}/", domain.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/'))
        };
        let mut keywords: Vec<(String, u32)> = p.keyword_list.iter().map(|k| (k.keyword.clone(), k.popularity)).collect();
        keywords.extend(p.keywords.iter().map(|k| (k.keyword.clone(), k.volume.map(|v| ((v as f32).sqrt() / 3.0) as u32).unwrap_or(0))));
        keywords.sort_by_key(|(_, pop)| std::cmp::Reverse(*pop));
        let mut topics: Vec<String> = Vec::new();
        for (k, _) in keywords {
            if !topics.contains(&k) && !k.contains(" near me") {
                topics.push(k);
            }
        }
        if topics.is_empty() {
            topics.push(business.clone());
        }
        let pic_choices: Vec<(String, String)> = p
            .display
            .pictures
            .iter()
            .map(|pic| (pic.path.clone(), format!("{} ({})", display::short_name(&pic.source), pic.shape.label())))
            .collect();
        let default_img = p
            .display
            .pictures
            .iter()
            .find(|pic| pic.shape == Shape::Square)
            .or_else(|| p.display.pictures.iter().find(|pic| pic.shape == Shape::Landscape))
            .map(|pic| pic.path.clone())
            .unwrap_or_default();
        let logo_path = p.display.pictures.iter().find(|pic| pic.shape == Shape::Logo).map(|pic| pic.path.clone());
        let ai_ready = self.ai.ready();
        let ai_free = self.ai_job.is_none();

        // 1. Overview & actions.
        let mut add_new = false;
        let mut make_week = false;
        let mut export_csv = false;
        {
            let sm = &mut self.store.projects[idx].social;
            if sm.handle.is_empty() && !business.is_empty() {
                let slug: String = business.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
                if !slug.is_empty() {
                    sm.handle = format!("@{slug}");
                }
            }
            let due = sm.due_count(&today);
            let week = sm.planned_this_week(&today);
            let drafts = sm.posts.iter().filter(|x| x.status == PostStatus::Draft).count();
            let dirty = &mut self.dirty;
            card(ui, "Social media planner", 0.0, |ui| {
                ui.label(muted("Plan, write and check posts for Instagram, Facebook, LinkedIn, X and Google Business Profile in one place. Copy ready posts straight to each app, or export your schedule to a spreadsheet or scheduler."));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    pill(
                        ui,
                        &format!("This week: {week} of {} planned", sm.weekly_goal),
                        if week >= sm.weekly_goal as usize { GREEN } else if week > 0 { ACCENT } else { MUTED },
                    );
                    if due > 0 {
                        pill(ui, &format!("Due today: {due}"), ORANGE);
                    }
                    pill(ui, &format!("Drafts: {drafts}"), MUTED);
                    pill(ui, &format!("Total posts: {}", sm.posts.len()), ACCENT_2);
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Handle");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut sm.handle).hint_text("@yourbusiness").desired_width(150.0)).changed();
                    ui.add_space(8.0);
                    ui.label("Weekly goal");
                    *dirty |= ui.add(egui::DragValue::new(&mut sm.weekly_goal).range(1..=21)).changed();
                    ui.label(muted("posts/week"));
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "➕ New post").clicked() {
                        add_new = true;
                    }
                    if ui.button("✍ Create a week of posts").on_hover_text("Adds 5 draft posts across platforms from your top keywords and business details").clicked() {
                        make_week = true;
                    }
                    if ui.add_enabled(!sm.posts.is_empty(), egui::Button::new("⬇ Export schedule (CSV)")).on_hover_text("Saves your calendar to Downloads (works in Excel, Sheets, Buffer and Hootsuite)").clicked() {
                        export_csv = true;
                    }
                });
            });
        }
        if add_new {
            let sm = &mut self.store.projects[idx].social;
            let plat = self.sm_platform.unwrap_or(Platform::Instagram);
            sm.posts.push(social::SocialPost {
                platform: plat,
                date: today.clone(),
                time: plat.best_time().into(),
                status: PostStatus::Draft,
                topic: topics.first().cloned().unwrap_or_default(),
                link: if plat == Platform::Instagram { String::new() } else { default_url.clone() },
                image_path: if plat == Platform::Instagram { default_img.clone() } else { String::new() },
                ..Default::default()
            });
            self.sm_selected = sm.posts.len() - 1;
            self.dirty = true;
            self.status = "Added a new draft post".into();
        }
        if make_week {
            let batch = social::suggest_week(&business, &topics, &city, &default_url, &today, &default_img);
            let n = batch.len();
            let sm = &mut self.store.projects[idx].social;
            let first_new = sm.posts.len();
            sm.posts.extend(batch);
            self.sm_selected = first_new;
            self.sm_filter = 0;
            self.sm_platform = None;
            self.dirty = true;
            self.status = format!("Added {n} draft posts for this week");
        }
        if export_csv {
            let rows = self.store.projects[idx].social.csv_rows();
            let name = format!("social-schedule-{}", domain.replace(['/', ':', '.'], "-"));
            self.status = write_csv(&name, rows);
        }
        ui.add_space(8.0);

        let post_count = self.store.projects[idx].social.posts.len();
        if post_count == 0 {
            card(ui, "No posts yet", 100.0, |ui| {
                ui.label("Click \"Create a week of posts\" to draft five posts from your keywords, or start with \"New post\".");
            });
            return;
        }
        self.sm_selected = self.sm_selected.min(post_count - 1);
        let sel = self.sm_selected;

        // Preload textures for the selected post's image and logo before borrowing mutably.
        let sel_post = self.store.projects[idx].social.posts[sel].clone();
        let sel_handle = self.store.projects[idx].social.handle.clone();
        let sel_img_tex = (!sel_post.image_path.trim().is_empty())
            .then(|| self.picture_texture(&ctx, sel_post.image_path.trim()))
            .flatten();
        let logo_tex = logo_path.as_deref().and_then(|lp| self.picture_texture(&ctx, lp));

        let ai_writing = matches!(self.ai_job.as_ref().map(|j| j.kind), Some(AiKind::Social(i)) if i == sel);
        let can_undo = self.sm_undo.as_ref().is_some_and(|(pi, post_i, ..)| *pi == idx && *post_i == sel);

        let mut remove_i: Option<usize> = None;
        let mut suggest_one = false;
        let mut ai_go = false;
        let mut undo_one = false;
        let mut copy_now = false;
        let mut mark_pub = false;

        let nc = ncols(ui, 2, 460.0);
        ui.columns(nc, |c| {
            // Left: Calendar & queue.
            card(&mut c[0], "Calendar & queue", 0.0, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (code, label) in [(0u8, "All"), (1, "Scheduled"), (2, "Drafts"), (3, "Published")] {
                        if ui.add(egui::Button::selectable(self.sm_filter == code, RichText::new(label).size(12.0))).clicked() {
                            self.sm_filter = code;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(egui::Button::selectable(self.sm_platform.is_none(), RichText::new("All channels").size(11.5))).clicked() {
                        self.sm_platform = None;
                    }
                    for pl in Platform::ALL {
                        let on = self.sm_platform == Some(pl);
                        if ui.add(egui::Button::selectable(on, RichText::new(pl.short()).size(11.5))).on_hover_text(pl.label()).clicked() {
                            self.sm_platform = Some(pl);
                        }
                    }
                });
                ui.add_space(6.0);

                let posts = &self.store.projects[idx].social.posts;
                let mut order: Vec<usize> = (0..posts.len())
                    .filter(|&i| {
                        let post = &posts[i];
                        let ok_status = match self.sm_filter {
                            1 => post.status == PostStatus::Scheduled,
                            2 => post.status == PostStatus::Draft,
                            3 => post.status == PostStatus::Published,
                            _ => true,
                        };
                        let ok_plat = self.sm_platform.is_none_or(|pl| post.platform == pl);
                        ok_status && ok_plat
                    })
                    .collect();
                order.sort_by(|&a, &b| {
                    let pa = &posts[a];
                    let pb = &posts[b];
                    let rank = |s: PostStatus| match s {
                        PostStatus::Scheduled => 0,
                        PostStatus::Draft => 1,
                        PostStatus::Published => 2,
                    };
                    rank(pa.status).cmp(&rank(pb.status)).then(pa.date.cmp(&pb.date)).then(pa.time.cmp(&pb.time))
                });

                if order.is_empty() {
                    ui.label(muted("No posts match this filter."));
                }
                for i in order {
                    let post = &posts[i];
                    let selected = i == self.sm_selected;
                    let is_due = post.status == PostStatus::Scheduled
                        && watch::day_number(&post.date)
                            .zip(watch::day_number(&today))
                            .is_some_and(|(d, t)| d <= t);
                    let [r, g, b] = post.platform.color_rgb();
                    let pcol = Color32::from_rgb(r, g, b);
                    let frame = egui::Frame::new()
                        .fill(if selected { Color32::from_rgb(236, 248, 245) } else { Color32::from_rgb(250, 251, 253) })
                        .stroke(Stroke::new(1.0, if selected { ACCENT } else { BORDER }))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 8));
                    let resp = frame.show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            pill(ui, post.platform.short(), pcol);
                            ui.label(RichText::new(format!("{} {}", if post.date.is_empty() { "No date" } else { &post.date }, post.time)).size(12.0).color(MUTED));
                            let (st_label, st_col) = if is_due {
                                ("Due today", ORANGE)
                            } else {
                                match post.status {
                                    PostStatus::Scheduled => ("Scheduled", ACCENT),
                                    PostStatus::Draft => ("Draft", MUTED),
                                    PostStatus::Published => ("Published", GREEN),
                                }
                            };
                            pill(ui, st_label, st_col);
                            if ui.small_button("🗑").on_hover_text("Delete post").clicked() {
                                remove_i = Some(i);
                            }
                        });
                        let title = if !post.topic.trim().is_empty() {
                            post.topic.trim().to_string()
                        } else {
                            let line = post.text.lines().next().unwrap_or("(empty post)").trim();
                            shorten(line, 48)
                        };
                        ui.label(RichText::new(shorten(&title, 54)).strong().color(TEXT));
                        if !post.text.trim().is_empty() {
                            let preview_line = post.text.replace('\n', " ");
                            ui.label(RichText::new(shorten(&preview_line, 86)).size(12.0).color(MUTED));
                        }
                    });
                    if resp.response.interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        self.sm_selected = i;
                    }
                    ui.add_space(6.0);
                }
            });

            // Right: Live Preview + Editor + Checks.
            let right = &mut c[1 % nc];
            card(right, "Preview", 0.0, |ui| {
                social_preview(ui, &sel_post, &business, &sel_handle, sel_img_tex.as_ref(), logo_tex.as_ref());
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "📋 Copy post").on_hover_text("Copies the post text, link and hashtags ready to paste").clicked() {
                        copy_now = true;
                    }
                    if sel_post.status != PostStatus::Published && ui.button("✔ Mark published").clicked() {
                        mark_pub = true;
                    }
                    ui.hyperlink_to(format!("Open {} ↗", sel_post.platform.label()), sel_post.platform.open_url());
                });
            });
            right.add_space(8.0);

            let dirty = &mut self.dirty;
            let post = &mut self.store.projects[idx].social.posts[sel];
            card(right, "Edit post", 0.0, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Channel");
                    egui::ComboBox::from_id_salt("sm_platform").selected_text(post.platform.label()).show_ui(ui, |ui| {
                        for pl in Platform::ALL {
                            if ui.selectable_value(&mut post.platform, pl, pl.label()).changed() {
                                if post.time.trim().is_empty() {
                                    post.time = pl.best_time().into();
                                }
                                *dirty = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.label("Status");
                    egui::ComboBox::from_id_salt("sm_status").selected_text(post.status.label()).show_ui(ui, |ui| {
                        for st in PostStatus::ALL {
                            *dirty |= ui.selectable_value(&mut post.status, st, st.label()).changed();
                        }
                    });
                });
                ui.label(muted(post.platform.tip()));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Date");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.date).hint_text("YYYY-MM-DD").desired_width(96.0)).changed();
                    ui.label("Time");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.time).hint_text("11:00").desired_width(56.0)).changed();
                    for (lbl, off) in [("Today", 0i64), ("+1d", 1), ("+3d", 3), ("+7d", 7)] {
                        if ui.small_button(lbl).clicked() {
                            post.date = social::add_days(&today, off);
                            *dirty = true;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Topic");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.topic).hint_text("e.g. weekend sourdough or new offer").desired_width(f32::INFINITY)).changed();
                });
                ui.add_space(4.0);
                let len = post.char_count();
                let limit = post.platform.limit();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Post text").strong());
                    ui.label(RichText::new(format!("{len}/{limit}")).size(11.5).color(if len > limit { RED } else { MUTED }));
                });
                *dirty |= ui.add(egui::TextEdit::multiline(&mut post.text).desired_rows(5).desired_width(f32::INFINITY).hint_text("Write your post here…")).changed();
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("✍ Suggest caption").on_hover_text("Drafts a post and hashtags for this channel and topic").clicked() {
                        suggest_one = true;
                    }
                    let hover = if ai_ready { "The AI writes a post tailored to this channel (Undo brings yours back)" } else { "Add an AI key under Connections first" };
                    if ui.add_enabled(ai_ready && ai_free, egui::Button::new("✨ Write with AI")).on_hover_text(hover).clicked() {
                        ai_go = true;
                    }
                    if can_undo && ui.add_enabled(ai_free, egui::Button::new("↶ Undo")).clicked() {
                        undo_one = true;
                    }
                    if ai_writing {
                        ui.spinner();
                    }
                });
                ui.add_space(4.0);
                if post.platform != Platform::GoogleBusiness {
                    let tags_n = post.tag_list().len();
                    let max_t = post.platform.max_hashtags();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Hashtags").strong());
                        ui.label(RichText::new(format!("{tags_n} of up to {max_t}")).size(11.5).color(if tags_n > max_t { ORANGE } else { MUTED }));
                    });
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.hashtags).hint_text("#sourdough #localbakery").desired_width(f32::INFINITY)).changed();
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    ui.label("Link");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.link).hint_text("https://…").desired_width(f32::INFINITY)).changed();
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Picture");
                    let cur_label = if post.image_path.trim().is_empty() {
                        "None".to_string()
                    } else {
                        pic_choices
                            .iter()
                            .find(|(path, _)| *path == post.image_path)
                            .map(|(_, lbl)| lbl.clone())
                            .unwrap_or_else(|| display::short_name(&post.image_path))
                    };
                    egui::ComboBox::from_id_salt("sm_pic").selected_text(cur_label).show_ui(ui, |ui| {
                        if ui.selectable_label(post.image_path.is_empty(), "None").clicked() {
                            post.image_path.clear();
                            *dirty = true;
                        }
                        for (path, label) in &pic_choices {
                            if ui.selectable_label(post.image_path == *path, label).clicked() {
                                post.image_path = path.clone();
                                *dirty = true;
                            }
                        }
                    });
                    ui.label(muted("or drop an image onto this window"));
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Notes");
                    *dirty |= ui.add(egui::TextEdit::singleline(&mut post.notes).hint_text("photo idea or reminder").desired_width(f32::INFINITY)).changed();
                });
            });
            right.add_space(8.0);

            let probs = self.store.projects[idx].social.posts[sel].problems(&today);
            card(right, "Checks", 0.0, |ui| {
                if probs.is_empty() {
                    ui.label(RichText::new("✔ Ready to post.").color(GREEN));
                }
                for (hard, text) in probs {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(if hard { "✘" } else { "!" }).strong().color(if hard { RED } else { ORANGE }));
                        ui.label(RichText::new(text).color(TEXT));
                    });
                }
            });
        });

        if copy_now {
            let full = self.store.projects[idx].social.posts[sel].full_text();
            ctx.copy_text(full);
            self.status = "Copied post to clipboard — paste it into your social app".into();
        }
        if mark_pub {
            self.store.projects[idx].social.posts[sel].status = PostStatus::Published;
            self.dirty = true;
            self.status = "Marked post as published".into();
        }
        if suggest_one {
            let post = &mut self.store.projects[idx].social.posts[sel];
            let topic = if post.topic.trim().is_empty() { topics.first().cloned().unwrap_or_default() } else { post.topic.clone() };
            let (body, tags) = social::suggest_post(post.platform, &business, &topic, &city, &post.link);
            post.text = body;
            post.hashtags = tags;
            self.dirty = true;
        }
        if undo_one {
            if let Some((pi, post_i, old_text, old_tags)) = self.sm_undo.take() {
                if let Some(post) = self.store.projects.get_mut(pi).and_then(|p| p.social.posts.get_mut(post_i)) {
                    post.text = old_text;
                    post.hashtags = old_tags;
                    self.dirty = true;
                }
            }
        }
        if ai_go {
            let post = &self.store.projects[idx].social.posts[sel];
            let topic = if post.topic.trim().is_empty() { topics.first().cloned().unwrap_or_else(|| business.clone()) } else { post.topic.clone() };
            let prompt = ai::social_prompt(
                post.platform.label(),
                post.platform.limit(),
                post.platform.max_hashtags(),
                &business,
                &domain,
                &topic,
                &city,
                &facts,
            );
            self.start_ai(idx, AiKind::Social(sel), ai::SYSTEM_WRITER, prompt, 700, &ctx);
        }
        if let Some(i) = remove_i {
            let sm = &mut self.store.projects[idx].social;
            if i < sm.posts.len() {
                sm.posts.remove(i);
                self.sm_selected = self.sm_selected.min(sm.posts.len().saturating_sub(1));
                self.dirty = true;
            }
        }
    }

    fn page_audience(&mut self, ui: &mut egui::Ui) {
        let idx = self.idx();
        let Some(p) = self.store.projects.get(idx) else { return };
        let ctx = ui.ctx().clone();
        let domain = p.domain.clone();
        let business = Self::business_name(p);
        let city = p.business.city.clone();
        let facts = Self::ai_facts(p);
        let sample = p.sample;
        let ga_source = p.analytics.as_ref().map(|a| a.source.clone()).unwrap_or_default();
        let summary = audience::analyze(p);
        let scraped_now = p.audience.scraped.clone();
        let dfs_now = p.audience.dataforseo.clone();
        let ai_ready = self.ai.ready();
        let ai_free = self.ai_job.is_none();
        let dfs_ready = self.dfs.ready();
        let scraping = self.au_scrape_job.is_some();
        let dfs_busy = self.au_dfs_job.is_some();

        let mut export_csv = false;
        let mut go_connect = false;
        let mut go_competitors = false;
        let mut go_display = false;
        let mut do_scrape = false;
        let mut do_dfs = false;

        // Top summary, website scraper, DataForSEO controls & tabs card.
        {
            let aud = &mut self.store.projects[idx].audience;
            if aud.target_domain.trim().is_empty() {
                aud.target_domain = domain.clone();
            }
            let dirty = &mut self.dirty;
            card(ui, "Audience analysis", 0.0, |ui| {
                ui.label(muted("Understand any website's audience by scraping its pages directly, pulling live traffic, keywords and competitor overlap from DataForSEO, and combining your own Google Analytics & Search Console data."));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Website to analyse");
                    *dirty |= ui
                        .add(egui::TextEdit::singleline(&mut aud.target_domain).hint_text("example.com or a competitor").desired_width(fitw(ui, 240.0)))
                        .changed();
                    if ui
                        .add_enabled_ui(!scraping && !aud.target_domain.trim().is_empty(), |ui| {
                            primary_button(ui, if scraping { "Scraping…" } else { "🌐 Scrape website" })
                        })
                        .inner
                        .on_hover_text("Reads up to 10 pages on this website to detect audience type, tone, locations, currency, social channels and topics (no GA4 needed)")
                        .clicked()
                    {
                        do_scrape = true;
                    }
                    let dfs_hover = if dfs_ready {
                        format!("Pulls live estimated traffic, top audience keywords, search intent and competing domains from DataForSEO ({})", self.dfs.location_name())
                    } else {
                        "Add your DataForSEO login under Connections first".into()
                    };
                    if ui
                        .add_enabled(dfs_ready && !dfs_busy && !aud.target_domain.trim().is_empty(), egui::Button::new(if dfs_busy { "Pulling DataForSEO…" } else { "📡 Pull DataForSEO" }))
                        .on_hover_text(dfs_hover)
                        .clicked()
                    {
                        do_dfs = true;
                    }
                    if scraping || dfs_busy {
                        ui.spinner();
                    }
                    if !dfs_ready && ui.button("🔌 Set up DataForSEO").clicked() {
                        go_connect = true;
                    }
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(sc) = &scraped_now {
                        pill(ui, &format!("Scraped: {} ({} pages)", shorten(&sc.domain, 24), sc.pages_read), if sample && sc.domain == "example-bakery.test" { ORANGE } else { GREEN });
                    }
                    if let Some(d) = &dfs_now {
                        pill(ui, &format!("DataForSEO: {} ({})", shorten(&d.target, 22), d.location), if sample && d.target == "example-bakery.test" { ORANGE } else { GREEN });
                    } else {
                        pill(ui, "DataForSEO: not pulled yet", MUTED);
                    }
                    if summary.has_ga {
                        pill(ui, &format!("GA4: {}", shorten(&ga_source, 24)), if sample { ORANGE } else { ACCENT });
                    }
                    if summary.has_search {
                        pill(ui, "Search Console", ACCENT_2);
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for (code, label) in [(0u8, "Overview & Demographics"), (1, "Interests & Behavior"), (2, "Buyer Personas"), (3, "Audience Overlap")] {
                        if ui.add(egui::Button::selectable(self.au_tab == code, RichText::new(label).strong())).clicked() {
                            self.au_tab = code;
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("⬇ Export brief (CSV)").on_hover_text("Saves website scrape, DataForSEO data, demographics, intent and buyer personas to Downloads").clicked() {
                        export_csv = true;
                    }
                });
                ui.label(muted("Works for your own site or any competitor — no GA4 required. Drop any GA4 Demographics, Tech or Geography CSV onto this window to add visitor demographics."));
            });
        }
        if do_scrape {
            let target = self.store.projects[idx].audience.target_domain.trim().to_string();
            self.status = format!("Scraping {target} for audience signals…");
            let ua = self.ua();
            let slot: Slot<Result<audience::ScrapedAudience, String>> = Arc::new(Mutex::new(None));
            let (s2, c2) = (slot.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = audience::scrape_website(&target, &ua);
                *s2.lock().unwrap() = Some(r);
                c2.request_repaint();
            });
            self.au_scrape_job = Some((idx, slot));
        }
        if do_dfs {
            let target = self.store.projects[idx].audience.target_domain.trim().to_string();
            self.status = format!("Pulling DataForSEO audience data for {target}…");
            let cfg = self.dfs.clone();
            let slot: Slot<Result<dataforseo::DfsAudienceReport, String>> = Arc::new(Mutex::new(None));
            let (s2, c2) = (slot.clone(), ctx.clone());
            std::thread::spawn(move || {
                let r = dataforseo::fetch_audience(&cfg, &target);
                *s2.lock().unwrap() = Some(r);
                c2.request_repaint();
            });
            self.au_dfs_job = Some((idx, slot));
        }
        if export_csv {
            let rows = audience::csv_rows(&self.store.projects[idx], &summary);
            let name = format!("audience-analysis-{}", domain.replace(['/', ':', '.'], "-"));
            self.status = write_csv(&name, rows);
        }
        if go_connect {
            self.page = Page::Connect;
            return;
        }
        ui.add_space(8.0);

        match self.au_tab {
            0 => {
                // KPI cards (blending DataForSEO, Scraped Site & GA4 so it works even without GA4).
                let kcols = ncols(ui, 4, 210.0);
                ui.columns(kcols, |c| {
                    card(&mut c[0], "Est. search audience", 96.0, |ui| {
                        let (v, sub) = if let Some(d) = &dfs_now {
                            (format!("{}/mo", fmt_num(d.organic_etv.round() as u64)), format!("{} ranked keywords · DataForSEO", fmt_num(d.organic_keywords)))
                        } else if summary.total_sessions > 0 {
                            (fmt_num(summary.total_sessions), summary.top_channel.as_deref().map(|ch| format!("GA4 sessions · Top: {ch}")).unwrap_or_else(|| "GA4 sessions".into()))
                        } else {
                            ("—".into(), "Scrape a site or pull DataForSEO".into())
                        };
                        ui.label(RichText::new(v).size(24.0).strong().color(TEXT));
                        ui.label(muted(sub));
                    });
                    card(&mut c[1 % kcols], "Audience type", 96.0, |ui| {
                        let (v, sub) = if let Some(sc) = &scraped_now {
                            (shorten(&sc.audience_type, 26), format!("Scraped from {} pages", sc.pages_read))
                        } else {
                            ("—".into(), "Click Scrape website above".into())
                        };
                        ui.label(RichText::new(v).size(15.5).strong().color(ACCENT));
                        ui.label(muted(sub));
                    });
                    card(&mut c[2 % kcols], "Mobile & returning", 96.0, |ui| {
                        let v = summary.mobile_share.map(|m| format!("{:.0}% mobile", m * 100.0)).unwrap_or_else(|| "—".into());
                        let sub = summary
                            .returning_share
                            .map(|r| format!("{:.0}% returning visitors (GA4)", r * 100.0))
                            .unwrap_or_else(|| "Connect GA4 or Search Console".into());
                        ui.label(RichText::new(v).size(22.0).strong().color(ACCENT_2));
                        ui.label(muted(sub));
                    });
                    card(&mut c[3 % kcols], "Top age & location", 96.0, |ui| {
                        let age = summary.top_age.as_deref().unwrap_or("—");
                        let loc = summary.top_location.as_deref().unwrap_or("—");
                        ui.label(RichText::new(age).size(22.0).strong().color(TEXT));
                        ui.label(muted(format!("Top place: {}", shorten(loc, 26))));
                    });
                });
                ui.add_space(8.0);

                // Scraped website signals + DataForSEO market intelligence side-by-side.
                let nc = ncols(ui, 2, 430.0);
                ui.columns(nc, |c| {
                    card(&mut c[0], "🌐 Website audience profile (scraped)", 0.0, |ui| {
                        if let Some(sc) = &scraped_now {
                            ui.horizontal_wrapped(|ui| {
                                pill(ui, &sc.audience_type, ACCENT);
                                pill(ui, &sc.language, ACCENT_2);
                                for cur in &sc.currencies {
                                    pill(ui, cur, GREEN);
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(muted(format!("Writing tone: {}", sc.tone_level)));
                            if !sc.places.is_empty() {
                                ui.label(RichText::new(format!("Places mentioned: {}", sc.places.join(", "))).size(12.5).color(TEXT));
                            }
                            if !sc.social_channels.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new("Linked social profiles:").strong().size(12.5));
                                    for (name, url) in &sc.social_channels {
                                        ui.hyperlink_to(format!("{name} ↗"), url);
                                    }
                                });
                            }
                            if !sc.topics.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new("Main topics on the site").strong().size(12.5));
                                ui.horizontal_wrapped(|ui| {
                                    for t in sc.topics.iter().take(10) {
                                        pill(ui, t, MUTED);
                                    }
                                });
                            }
                            if !sc.clues.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new("What we saw on the pages").strong().size(12.5));
                                for clue in &sc.clues {
                                    ui.label(RichText::new(format!("• {clue}")).size(12.0).color(MUTED));
                                }
                            }
                        } else {
                            ui.label(muted("Click \"Scrape website\" above to inspect up to 10 pages on any website and uncover its audience type, locations, currencies, social channels and topics."));
                        }
                    });

                    card(&mut c[1 % nc], "📡 DataForSEO traffic & top audience searches", 0.0, |ui| {
                        if let Some(d) = &dfs_now {
                            ui.horizontal_wrapped(|ui| {
                                pill(ui, &format!("Organic: ~{}/mo", fmt_num(d.organic_etv.round() as u64)), GREEN);
                                pill(ui, &format!("Paid: ~{}/mo", fmt_num(d.paid_etv.round() as u64)), ORANGE);
                                pill(ui, &format!("Top 3: {}", fmt_num(d.top3_keywords)), ACCENT);
                                pill(ui, &format!("Top 10: {}", fmt_num(d.top10_keywords)), ACCENT_2);
                            });
                            ui.add_space(4.0);
                            ui.label(muted(format!(
                                "Target: {} ({}) · {} total organic keywords · Est. ad value ${}/mo",
                                d.target,
                                d.location,
                                fmt_num(d.organic_keywords),
                                fmt_num(d.estimated_traffic_cost.round() as u64)
                            )));
                            if !d.top_keywords.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new("Top searches bringing this audience").strong().size(12.5));
                                ui.add_space(2.0);
                                egui::Grid::new("dfs_kws").num_columns(4).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
                                    ui.label(RichText::new("Search").strong().size(11.5).color(MUTED));
                                    ui.label(RichText::new("Vol/mo").strong().size(11.5).color(MUTED));
                                    ui.label(RichText::new("Pos").strong().size(11.5).color(MUTED));
                                    ui.label(RichText::new("Intent").strong().size(11.5).color(MUTED));
                                    ui.end_row();
                                    for kw in d.top_keywords.iter().take(8) {
                                        ui.label(RichText::new(shorten(&kw.keyword, 28)).size(12.0).color(TEXT));
                                        ui.label(RichText::new(fmt_num(kw.volume)).size(12.0).color(MUTED));
                                        ui.label(RichText::new(format!("#{}", kw.position)).size(12.0).color(TEXT));
                                        let ic = match kw.intent.as_str() {
                                            "Transactional" => GREEN,
                                            "Commercial" => ORANGE,
                                            _ => ACCENT_2,
                                        };
                                        ui.label(RichText::new(&kw.intent).size(11.5).color(ic));
                                        ui.end_row();
                                    }
                                });
                            }
                            for note in &d.notes {
                                ui.label(RichText::new(note).size(11.5).color(ORANGE));
                            }
                        } else {
                            ui.label(muted("Connect DataForSEO under Connections, then click \"Pull DataForSEO\" above to see estimated monthly organic & paid traffic, top audience keywords with real search volumes, search intent and competing domains for any website."));
                        }
                    });
                });
                ui.add_space(8.0);

                // Row 2: GA4 Demographics & Devices + Geo (optional enrichment).
                let nc = ncols(ui, 2, 420.0);
                ui.columns(nc, |c| {
                    card(&mut c[0], "Age & gender", 0.0, |ui| {
                        if !summary.genders.is_empty() {
                            ui.label(RichText::new("Gender split").strong());
                            ui.add_space(4.0);
                            proportion_bar(ui, &summary.genders, &[Color32::from_rgb(214, 78, 132), Color32::from_rgb(59, 130, 246), ACCENT]);
                            ui.add_space(10.0);
                        }
                        if !summary.ages.is_empty() {
                            ui.label(RichText::new("Age groups").strong());
                            ui.add_space(4.0);
                            audience_bars(ui, &summary.ages, ACCENT_2, true);
                        } else {
                            ui.label(muted("No age or gender breakdown yet. Turn on Google Signals in Google Analytics (Admin → Data collection), then refresh Google Data — or drop a GA4 Demographics CSV onto this window."));
                        }
                    });
                    c[0].add_space(8.0);
                    card(&mut c[0], "Top cities", 0.0, |ui| {
                        if !summary.cities.is_empty() {
                            audience_bars(ui, &summary.cities[..summary.cities.len().min(8)], ACCENT, true);
                        } else {
                            ui.label(muted("No city data yet. Connect Google Analytics or drop a GA4 Demographic details (City) CSV."));
                        }
                    });

                    let right = &mut c[1 % nc];
                    card(right, "Devices", 0.0, |ui| {
                        if !summary.devices.is_empty() {
                            proportion_bar(ui, &summary.devices, &[ACCENT, ACCENT_2, ORANGE]);
                            ui.add_space(8.0);
                            audience_bars(ui, &summary.devices, ACCENT, true);
                        } else {
                            ui.label(muted("No device breakdown yet. Connect Google Analytics or Search Console."));
                        }
                    });
                    right.add_space(8.0);
                    card(right, "Top countries", 0.0, |ui| {
                        if !summary.countries.is_empty() {
                            audience_bars(ui, &summary.countries[..summary.countries.len().min(8)], Color32::from_rgb(79, 124, 232), true);
                        } else {
                            ui.label(muted("No country data yet. Connect Google Analytics or Search Console."));
                        }
                    });
                });
            }
            1 => {
                // Interests & Behavior.
                let nc = ncols(ui, 2, 440.0);
                ui.columns(nc, |c| {
                    card(&mut c[0], "Audience interests", 0.0, |ui| {
                        if !summary.interests.is_empty() {
                            ui.label(muted("Google Analytics affinity categories showing what else your visitors care about (great for Display Ads targeting)."));
                            ui.add_space(6.0);
                            audience_bars(ui, &summary.interests[..summary.interests.len().min(10)], ACCENT, true);
                        }
                        if let Some(sc) = &scraped_now {
                            if !sc.suggested_interests.is_empty() {
                                if !summary.interests.is_empty() {
                                    ui.add_space(8.0);
                                    ui.separator();
                                }
                                ui.label(RichText::new("Inferred from scraped website topics").strong().size(12.5));
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for intr in &sc.suggested_interests {
                                        pill(ui, intr, ACCENT);
                                    }
                                });
                            }
                        }
                        if summary.interests.is_empty() && scraped_now.as_ref().is_none_or(|sc| sc.suggested_interests.is_empty()) {
                            ui.label(muted("Click \"Scrape website\" above to infer audience interests from the site, or connect Google Analytics."));
                        }
                    });
                    c[0].add_space(8.0);
                    card(&mut c[0], "New vs returning visitors", 0.0, |ui| {
                        if !summary.new_vs_returning.is_empty() {
                            proportion_bar(ui, &summary.new_vs_returning, &[ACCENT_2, GREEN]);
                            ui.add_space(8.0);
                            audience_bars(ui, &summary.new_vs_returning, GREEN, true);
                            if let (Some(n), Some(r)) = (
                                summary.new_vs_returning.iter().find(|x| x.label == "New"),
                                summary.new_vs_returning.iter().find(|x| x.label == "Returning"),
                            ) {
                                let nc_rate = if n.value > 0 { n.conversions / n.value as f64 * 100.0 } else { 0.0 };
                                let rc_rate = if r.value > 0 { r.conversions / r.value as f64 * 100.0 } else { 0.0 };
                                ui.add_space(4.0);
                                ui.label(muted(format!("Conversion rate: New {:.1}% · Returning {:.1}%", nc_rate, rc_rate)));
                            }
                        } else {
                            ui.label(muted("No new vs returning split yet. Refresh Google Analytics under Connections."));
                        }
                    });

                    let right = &mut c[1 % nc];
                    card(right, "Buying journey (search intent)", 0.0, |ui| {
                        ui.label(muted("What stage your search audience is in, based on your tracked keywords, keyword strategy and Search Console queries."));
                        ui.add_space(6.0);
                        if summary.intents.is_empty() {
                            ui.label(muted("Add keywords under Keyword Research or Strategy, or connect Search Console."));
                        } else {
                            for sl in &summary.intents {
                                let col = match sl.intent {
                                    Intent::Transactional => GREEN,
                                    Intent::Commercial => ORANGE,
                                    Intent::Informational => ACCENT_2,
                                    Intent::Navigational => MUTED,
                                };
                                ui.horizontal_wrapped(|ui| {
                                    pill(ui, sl.intent.label(), col);
                                    ui.label(RichText::new(format!("{:.0}% ({} keywords)", sl.share * 100.0, sl.count)).strong().size(12.5).color(TEXT));
                                });
                                let w = ui.available_width();
                                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
                                ui.painter().rect_filled(bar_r, CornerRadius::same(4), Color32::from_rgb(238, 240, 246));
                                let fw = (bar_r.width() * sl.share).max(6.0);
                                ui.painter().rect_filled(egui::Rect::from_min_size(bar_r.min, Vec2::new(fw, 8.0)), CornerRadius::same(4), col);
                                ui.label(muted(format!("e.g. {}", sl.examples.join(" · "))));
                                ui.add_space(6.0);
                            }
                        }
                    });
                    right.add_space(8.0);
                    card(right, "Where visitors come from & convert best", 0.0, |ui| {
                        if summary.channels.is_empty() {
                            ui.label(muted("Connect Google Analytics or drop a Traffic Acquisition CSV to see which channels bring buyers."));
                        } else {
                            audience_bars(ui, &summary.channels[..summary.channels.len().min(8)], ACCENT_2, true);
                        }
                    });
                });
            }
            2 => {
                // Buyer Personas.
                let mut add_persona = false;
                let mut auto_build = false;
                let mut remove_per: Option<usize> = None;
                let mut ai_per = false;
                let mut undo_per = false;
                let mut send_display = false;

                let p_count = self.store.projects[idx].audience.personas.len();
                card(ui, "Buyer personas", 0.0, |ui| {
                    ui.label(muted("Turn your audience numbers into 2–3 clear customer profiles so your website pages, ads and social posts speak directly to real people."));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..p_count {
                            let name = &self.store.projects[idx].audience.personas[i].name;
                            let lbl = if name.trim().is_empty() { format!("Persona {}", i + 1) } else { name.clone() };
                            if ui.add(egui::Button::selectable(self.au_persona == i, lbl)).clicked() {
                                self.au_persona = i;
                            }
                        }
                        if ui.button("➕ Add persona").clicked() {
                            add_persona = true;
                        }
                        if ui.button("✍ Build from my data").on_hover_text("Drafts starter personas from your Analytics demographics, cities and top keywords").clicked() {
                            auto_build = true;
                        }
                    });
                });
                if add_persona {
                    let list = &mut self.store.projects[idx].audience.personas;
                    list.push(audience::Persona {
                        name: format!("Customer group {}", list.len() + 1),
                        age_range: summary.top_age.clone().unwrap_or_else(|| "25-44".into()),
                        location: summary.top_location.clone().unwrap_or_else(|| city.clone()),
                        ..Default::default()
                    });
                    self.au_persona = list.len() - 1;
                    self.dirty = true;
                }
                if auto_build {
                    let built = audience::build_personas(&self.store.projects[idx], &summary);
                    let list = &mut self.store.projects[idx].audience.personas;
                    let first = list.len();
                    list.extend(built);
                    self.au_persona = first;
                    self.dirty = true;
                    self.status = "Built starter buyer personas from your project data".into();
                }
                ui.add_space(8.0);

                let p_count = self.store.projects[idx].audience.personas.len();
                if p_count > 0 {
                    self.au_persona = self.au_persona.min(p_count - 1);
                    let pi_sel = self.au_persona;
                    let ai_writing = matches!(self.ai_job.as_ref().map(|j| j.kind), Some(AiKind::Audience(i)) if i == pi_sel);
                    let can_undo = self.au_undo.as_ref().is_some_and(|(p_i, per_i, _)| *p_i == idx && *per_i == pi_sel);

                    let dirty = &mut self.dirty;
                    let per = &mut self.store.projects[idx].audience.personas[pi_sel];
                    let nc = ncols(ui, 2, 440.0);
                    ui.columns(nc, |c| {
                        card(&mut c[0], "Who they are", 0.0, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let hover = if ai_ready { "The AI fills in this persona from your audience data and business notes" } else { "Add an AI key under Connections first" };
                                if ui.add_enabled(ai_ready && ai_free, egui::Button::new("✨ Draft with AI")).on_hover_text(hover).clicked() {
                                    ai_per = true;
                                }
                                if can_undo && ui.add_enabled(ai_free, egui::Button::new("↶ Undo")).clicked() {
                                    undo_per = true;
                                }
                                if ai_writing {
                                    ui.spinner();
                                }
                                if primary_button(ui, "→ Send to Display Ads").on_hover_text("Copies this persona's searches, location and interests into Display Ads targeting").clicked() {
                                    send_display = true;
                                }
                                if ui.small_button("🗑 Delete").clicked() {
                                    remove_per = Some(pi_sel);
                                }
                            });
                            ui.add_space(6.0);
                            egui::Grid::new("au_who").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                                ui.label("Persona name");
                                *dirty |= ui.add(egui::TextEdit::singleline(&mut per.name).desired_width(fitw(ui, 280.0))).changed();
                                ui.end_row();
                                ui.label("Age range");
                                *dirty |= ui.add(egui::TextEdit::singleline(&mut per.age_range).hint_text("e.g. 25-44").desired_width(fitw(ui, 180.0))).changed();
                                ui.end_row();
                                ui.label("Location");
                                *dirty |= ui.add(egui::TextEdit::singleline(&mut per.location).hint_text("town, region or country").desired_width(fitw(ui, 260.0))).changed();
                                ui.end_row();
                                ui.label("Devices");
                                *dirty |= ui.add(egui::TextEdit::singleline(&mut per.devices).hint_text("e.g. Mostly mobile").desired_width(fitw(ui, 260.0))).changed();
                                ui.end_row();
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new("What they want (goals)").strong());
                            *dirty |= ui.add(egui::TextEdit::multiline(&mut per.goals).desired_rows(2).desired_width(f32::INFINITY)).changed();
                            ui.add_space(4.0);
                            ui.label(RichText::new("What puts them off (pain points)").strong());
                            *dirty |= ui.add(egui::TextEdit::multiline(&mut per.pain_points).desired_rows(2).desired_width(f32::INFINITY)).changed();
                        });

                        card(&mut c[1 % nc], "How to reach & win them", 0.0, |ui| {
                            ui.label(RichText::new("What they search on Google").strong());
                            *dirty |= ui.add(egui::TextEdit::multiline(&mut per.searches).hint_text("one search per line").desired_rows(3).desired_width(f32::INFINITY)).changed();
                            ui.add_space(4.0);
                            ui.label(RichText::new("Best channels").strong());
                            *dirty |= ui.add(egui::TextEdit::singleline(&mut per.channels).hint_text("Organic Search, Instagram, Google Business").desired_width(f32::INFINITY)).changed();
                            ui.add_space(4.0);
                            ui.label(RichText::new("Interests").strong());
                            *dirty |= ui.add(egui::TextEdit::singleline(&mut per.interests).hint_text("comma-separated interests").desired_width(f32::INFINITY)).changed();
                            ui.add_space(4.0);
                            ui.label(RichText::new("Message that wins them over").strong());
                            *dirty |= ui.add(egui::TextEdit::multiline(&mut per.message).desired_rows(3).desired_width(f32::INFINITY)).changed();
                        });
                    });

                    if send_display {
                        let per_copy = self.store.projects[idx].audience.personas[pi_sel].clone();
                        let aud = &mut self.store.projects[idx].display.audience;
                        if !per_copy.location.trim().is_empty() && aud.locations.trim().is_empty() {
                            aud.locations = per_copy.location.clone();
                        }
                        for line in per_copy.searches.lines().map(str::trim).filter(|l| !l.is_empty()) {
                            if !aud.searches.lines().any(|l| l.trim().eq_ignore_ascii_case(line)) {
                                if !aud.searches.is_empty() && !aud.searches.ends_with('\n') {
                                    aud.searches.push('\n');
                                }
                                aud.searches.push_str(line);
                            }
                        }
                        for intr in per_copy.interests.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            if !aud.interests.iter().any(|x| x.eq_ignore_ascii_case(intr)) {
                                aud.interests.push(intr.to_string());
                            }
                        }
                        self.dirty = true;
                        self.status = format!("Sent \"{}\" targeting to Display Ads", per_copy.name);
                        go_display = true;
                    }
                    if undo_per {
                        if let Some((p_i, per_i, old)) = self.au_undo.take() {
                            if let Some(slot) = self.store.projects.get_mut(p_i).and_then(|pr| pr.audience.personas.get_mut(per_i)) {
                                *slot = old;
                                self.dirty = true;
                            }
                        }
                    }
                    if ai_per {
                        let mut kws: Vec<String> = self.store.projects[idx].keywords.iter().map(|k| k.keyword.clone()).collect();
                        kws.extend(self.store.projects[idx].keyword_list.iter().take(6).map(|k| k.keyword.clone()));
                        let sum_text = format!(
                            "Top age {}, top location {}, mobile share {}, top channel {}",
                            summary.top_age.as_deref().unwrap_or("unknown"),
                            summary.top_location.as_deref().unwrap_or("unknown"),
                            summary.mobile_share.map(|m| format!("{:.0}%", m * 100.0)).unwrap_or_else(|| "unknown".into()),
                            summary.top_channel.as_deref().unwrap_or("unknown"),
                        );
                        let prompt = ai::persona_prompt(&business, &domain, &city, &sum_text, &kws, &facts);
                        self.start_ai(idx, AiKind::Audience(pi_sel), ai::SYSTEM_WRITER, prompt, 700, &ctx);
                    }
                    if let Some(i) = remove_per {
                        let list = &mut self.store.projects[idx].audience.personas;
                        if i < list.len() {
                            list.remove(i);
                            self.au_persona = self.au_persona.min(list.len().saturating_sub(1));
                            self.dirty = true;
                        }
                    }
                }
                ui.add_space(8.0);
                let dirty = &mut self.dirty;
                card(ui, "Audience notes", 0.0, |ui| {
                    *dirty |= ui.add(egui::TextEdit::multiline(&mut self.store.projects[idx].audience.notes).hint_text("Key takeaways about your visitors…").desired_rows(2).desired_width(f32::INFINITY)).changed();
                });
            }
            _ => {
                // Audience Overlap: DataForSEO competing domains (real search-audience overlap) + crawled topic overlap.
                if let Some(d) = &dfs_now {
                    card(ui, "📡 Search audience overlap (DataForSEO)", 0.0, |ui| {
                        ui.label(muted(format!(
                            "Websites competing for the exact same Google searchers as {} in {}. Higher shared keywords means stronger audience overlap.",
                            d.target, d.location
                        )));
                        ui.add_space(6.0);
                        if d.competitors.is_empty() {
                            ui.label(muted("DataForSEO didn't return competing domains for this target yet."));
                        } else {
                            for comp in &d.competitors {
                                ui.separator();
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&comp.domain).strong().size(14.5).color(TEXT));
                                    pill(ui, &format!("{} shared keywords", fmt_num(comp.shared_keywords)), ACCENT);
                                    pill(ui, &format!("{:.0}% overlap", comp.overlap_pct * 100.0), ACCENT_2);
                                    ui.label(muted(format!("Est. {}/mo organic visits · {} total keywords", fmt_num(comp.etv.round() as u64), fmt_num(comp.total_keywords))));
                                });
                                let w = ui.available_width().min(520.0);
                                let (bar_r, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
                                ui.painter().rect_filled(bar_r, CornerRadius::same(4), Color32::from_rgb(238, 240, 246));
                                ui.painter().rect_filled(
                                    egui::Rect::from_min_size(bar_r.min, Vec2::new((bar_r.width() * comp.overlap_pct * 2.5).clamp(6.0, bar_r.width()), 8.0)),
                                    CornerRadius::same(4),
                                    ACCENT,
                                );
                            }
                        }
                    });
                    ui.add_space(8.0);
                }

                card(ui, "🌐 Website topic overlap (from crawled pages)", 0.0, |ui| {
                    ui.label(muted("Compares the topics and headings on your crawled site against your competitors' sites to see where you compete for the same readers — and where rivals reach people you don't yet cover."));
                    ui.add_space(6.0);
                    if summary.overlaps.is_empty() {
                        ui.label(RichText::new("No competitor comparison crawl run yet.").strong());
                        ui.label(muted("Run a Competitor Comparison crawl to compare page topics directly without needing an API key."));
                        ui.add_space(4.0);
                        if primary_button(ui, "⚖ Open Competitor Comparison").clicked() {
                            go_competitors = true;
                        }
                    } else {
                        for ov in &summary.overlaps {
                            ui.separator();
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(&ov.domain).strong().size(15.0).color(TEXT));
                                pill(ui, &format!("{:.0}% topic overlap", ov.overlap_pct * 100.0), ACCENT);
                            });
                            let w = ui.available_width().min(480.0);
                            let (bar_r, _) = ui.allocate_exact_size(Vec2::new(w, 10.0), Sense::hover());
                            ui.painter().rect_filled(bar_r, CornerRadius::same(5), Color32::from_rgb(238, 240, 246));
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(bar_r.min, Vec2::new((bar_r.width() * ov.overlap_pct).max(6.0), 10.0)),
                                CornerRadius::same(5),
                                ACCENT,
                            );
                            if !ov.shared.is_empty() {
                                ui.label(RichText::new(format!("Shared audience topics: {}", ov.shared.join(", "))).size(12.5).color(TEXT));
                            }
                            if !ov.rival_only.is_empty() {
                                ui.label(RichText::new(format!("Topics they reach that you don't: {}", ov.rival_only.join(", "))).size(12.5).color(ORANGE));
                            }
                            if !ov.yours_only.is_empty() {
                                ui.label(RichText::new(format!("Your unique topics: {}", ov.yours_only.join(", "))).size(12.5).color(GREEN));
                            }
                        }
                    }
                });
            }
        }
        if go_competitors {
            self.page = Page::Competitors;
        }
        if go_display {
            self.page = Page::Display;
        }
    }

    fn page_projects(&mut self, ui: &mut egui::Ui) {
        let current = self.idx();
        let n = self.store.projects.len();
        let mut select = None;
        let mut create = false;
        let nc = ncols(ui, 2, 380.0);
        ui.columns(nc, |c| {
            card(&mut c[0 % nc], "Your projects", 0.0, |ui| {
                for i in 0..n {
                    let p = &mut self.store.projects[i];
                    egui::Frame::new()
                        .fill(if i == current { Color32::from_rgb(236, 248, 245) } else { Color32::TRANSPARENT })
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label("Name");
                                if ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(fitw(ui, 190.0))).changed() {
                                    self.dirty = true;
                                }
                                ui.label("Website");
                                if ui.add(egui::TextEdit::singleline(&mut p.domain).desired_width(fitw(ui, 150.0))).changed() {
                                    self.dirty = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(muted(format!(
                                    "{} keywords · {} backlinks · {}",
                                    p.keywords.len(),
                                    p.backlinks.len(),
                                    p.last_audit.as_ref().map(|a| format!("audited {}", a.date)).unwrap_or("not audited".into())
                                )));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if self.confirm_delete == Some(i) {
                                        if ui.button(RichText::new("Yes, delete").color(RED)).clicked() {
                                            self.delete_now = Some(i);
                                            self.confirm_delete = None;
                                        }
                                        if ui.button("Keep").clicked() {
                                            self.confirm_delete = None;
                                        }
                                    } else if n > 1 && ui.button("🗑 Delete").clicked() {
                                        self.confirm_delete = Some(i);
                                    }
                                    if i != current && ui.button("Open").clicked() {
                                        select = Some(i);
                                    }
                                });
                            });
                        });
                }
            });
            card(&mut c[1 % nc], "New project", 0.0, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Name    ");
                    ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text("My shop").desired_width(fitw(ui, 240.0)));
                });
                ui.horizontal(|ui| {
                    ui.label("Website");
                    ui.add(egui::TextEdit::singleline(&mut self.new_domain).hint_text("myshop.com").desired_width(fitw(ui, 240.0)));
                });
                if primary_button(ui, "Create project").clicked() && !self.new_domain.trim().is_empty() {
                    create = true;
                }
                ui.add_space(16.0);
                ui.label(RichText::new("Settings").size(15.0).strong());
                ui.add_space(4.0);
                ui.label("Crawler name (user agent) sent to websites");
                if ui.add(egui::TextEdit::singleline(&mut self.store.user_agent).hint_text(audit::DEFAULT_UA).desired_width(f32::INFINITY)).changed() {
                    self.dirty = true;
                }
                ui.add_space(8.0);
                ui.label(muted(format!("Data is saved on this computer in {}", model::data_path().display())));
                ui.label(muted("CSV exports go to your Downloads folder."));
                ui.add_space(12.0);
                ui.label(RichText::new("Where the numbers come from").size(15.0).strong());
                ui.label(muted("Site audits, on-page checks, backlink checks and competitor comparisons are measured live from the websites themselves. Keyword ideas come from public search suggestions. Search volumes and rankings aren't published, so you enter them (the 🔍 button helps you look positions up); keyword difficulty is an estimate."));
            });
        });
        if create {
            let domain = audit::host_of(&self.new_domain).unwrap_or(self.new_domain.trim().to_string());
            let name = if self.new_name.trim().is_empty() { domain.clone() } else { self.new_name.trim().to_string() };
            self.store.projects.push(Project { name, domain, ..Default::default() });
            let i = self.store.projects.len() - 1;
            self.select_project(i);
            self.new_name.clear();
            self.new_domain.clear();
            self.page = Page::Dashboard;
            self.status = "Project created. Start with a site audit.".into();
        }
        if let Some(i) = self.delete_now.take() {
            if i < self.store.projects.len() && self.store.projects.len() > 1 && self.crawl.is_none() && self.bl_job.is_none() {
                self.store.projects.remove(i);
                select = Some(0);
                self.dirty = true;
            }
        }
        if let Some(i) = select {
            self.select_project(i);
        }
    }
}

// ---------------------------------------------------------------------------------------------

impl eframe::App for SeoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.handle_screenshot(ui.ctx());
        self.draw(ui);
    }

    fn on_exit(&mut self) {
        self.dirty = true;
        self.save_if_needed();
    }
}

impl SeoApp {
    /// One frame of the whole window.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll_jobs();
        // Automatic checks: once a minute, start whichever is due (never in picture mode).
        if self.persist && self.store.projects.iter().any(|p| p.auto.on && !p.sample) {
            let now = ctx.input(|i| i.time);
            if now - self.watch_tick >= 60.0 {
                self.watch_tick = now;
                self.run_auto_checks(&ctx);
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(60));
        }
        // A Search Console export dropped onto the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        for path in dropped {
            if self.page == Page::Display && (display::is_picture(&path) || path.is_dir()) {
                let (found, notes) = display::pictures_at(&path);
                let idx = self.idx();
                self.add_pictures(idx, found);
                self.dp_notes = notes;
            } else if self.page == Page::Social && display::is_picture(&path) {
                let idx = self.idx();
                let sel = self.sm_selected;
                if let Some(post) = self.store.projects.get_mut(idx).and_then(|p| p.social.posts.get_mut(sel)) {
                    post.image_path = path.to_string_lossy().to_string();
                    self.dirty = true;
                    self.status = format!("Attached {}", display::short_name(&post.image_path));
                }
            } else {
                self.import_file(&path);
            }
        }

        let win_w = ctx.content_rect().width();
        self.compact_nav = win_w < 780.0;
        egui::Panel::left("nav")
            .exact_size(if self.compact_nav { 62.0 } else if win_w < 1000.0 { 204.0 } else { 236.0 })
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(NAVY).inner_margin(Margin::symmetric(if self.compact_nav { 8 } else { 14 }, 14)))
            .show(ui, |ui| { egui::ScrollArea::vertical().id_salt("nav_scroll").show(ui, |ui| self.sidebar(ui)); });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 22, right: 22, top: 14, bottom: 10 }))
            .show(ui, |ui| {
                self.top_bar(ui);
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt(("main", self.page as u8)).auto_shrink([false, false]).show(ui, |ui| {
                    match self.page {
                        Page::Dashboard => self.page_dashboard(ui),
                        Page::Audience => self.page_audience(ui),
                        Page::SiteAudit => self.page_audit(ui),
                        Page::OnPage => self.page_onpage(ui),
                        Page::KeywordResearch => self.page_keywords(ui),
                        Page::Tracking => self.page_tracking(ui),
                        Page::Backlinks => self.page_backlinks(ui),
                        Page::Competitors => self.page_competitors(ui),
                        Page::Writing => self.page_writing(ui),
                        Page::Strategy => self.page_strategy(ui),
                        Page::Logs => self.page_logs(ui),
                        Page::Brand => self.page_brand(ui),
                        Page::Local => self.page_local(ui),
                        Page::Social => self.page_social(ui),
                        Page::AdBuilder => self.page_ad_builder(ui),
                        Page::Display => self.page_display(ui),
                        Page::Reports => self.page_reports(ui),
                        Page::Search => self.page_google(ui),
                        Page::Connect => self.page_connect(ui),
                        Page::Projects => self.page_projects(ui),
                    }
                    ui.add_space(20.0);
                });
            });

        self.save_if_needed();
    }

}

// ---------------------------------------------------------------------------------------------
// Helpers

fn setup_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    let mut v = egui::Visuals::light();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.extreme_bg_color = Color32::from_rgb(249, 250, 253);
    v.faint_bg_color = Color32::from_rgb(247, 248, 252);
    v.hyperlink_color = ACCENT_2;
    v.selection.bg_fill = Color32::from_rgb(196, 236, 228);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(238, 240, 247);
    v.widgets.inactive.bg_fill = Color32::from_rgb(238, 240, 247);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(226, 230, 242);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(214, 220, 238);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.noninteractive, &mut v.widgets.open] {
        w.corner_radius = CornerRadius::same(6);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    ctx.set_visuals_of(egui::Theme::Light, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 7.0);
        s.spacing.button_padding = Vec2::new(11.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Body) {
            f.size = 14.0;
        }
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Button) {
            f.size = 14.0;
        }
    });
}

fn fact(ui: &mut egui::Ui, k: &str, v: &str) {
    ui.horizontal(|ui| {
        ui.label(muted(k));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(v));
    });
}

fn delta_label(ui: &mut egui::Ui, d: f32, suffix: &str, integer: bool) {
    if d.abs() < 0.05 {
        ui.label(muted("no change"));
        return;
    }
    let arrow = if d > 0.0 { "▲ " } else { "▼ " };
    let txt = if integer { format!("{arrow}{:.0}{suffix}", d.abs()) } else { format!("{arrow}{:.1}{suffix}", d.abs()) };
    ui.label(RichText::new(txt).color(if d > 0.0 { GREEN } else { RED }).strong());
}

fn fmt_num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn pct(r: &AuditReport, f: impl Fn(&audit::PageData) -> bool) -> String {
    let ok: Vec<_> = r.pages.iter().filter(|p| p.is_html && p.status > 0 && p.status < 400).collect();
    if ok.is_empty() {
        return "–".into();
    }
    format!("{}%", ok.iter().filter(|p| f(p)).count() * 100 / ok.len())
}

fn yes(b: bool) -> &'static str {
    if b {
        "Yes"
    } else {
        "No"
    }
}

/// Ranking numbers for a project.
struct TrackStats {
    total: usize,
    top3: usize,
    top10: usize,
    avg_pos: f32,
    prev_avg_pos: f32,
    visibility: f32,
    prev_visibility: f32,
    traffic: f32,
    visibility_trend: Vec<(String, f32)>,
    buckets: [usize; 5],
}

/// The ranking figures for the printable report, the same ones the screens show.
pub fn track_summary(p: &Project) -> crate::report::TrackSummary {
    let t = TrackStats::of(p);
    crate::report::TrackSummary {
        total: t.total,
        top3: t.top3,
        top10: t.top10,
        avg_pos: t.avg_pos,
        prev_avg_pos: t.prev_avg_pos,
        visibility: t.visibility,
        prev_visibility: t.prev_visibility,
        traffic: t.traffic,
    }
}

impl TrackStats {
    fn of(p: &Project) -> TrackStats {
        let mut dates: Vec<String> = p.keywords.iter().flat_map(|k| k.history.iter().map(|h| h.0.clone())).collect();
        dates.sort();
        dates.dedup();
        let pos_at = |k: &TrackedKeyword, d: &str| k.history.iter().filter(|h| h.0.as_str() <= d).last().map(|h| h.1).unwrap_or(0);
        let vis_at = |d: &str| {
            if p.keywords.is_empty() {
                return 0.0;
            }
            p.keywords.iter().map(|k| keywords::ctr(pos_at(k, d)) / keywords::ctr(1)).sum::<f32>() / p.keywords.len() as f32 * 100.0
        };
        let avg_at = |d: &str| {
            let v: Vec<u32> = p.keywords.iter().map(|k| pos_at(k, d)).filter(|x| *x > 0).collect();
            if v.is_empty() {
                0.0
            } else {
                v.iter().sum::<u32>() as f32 / v.len() as f32
            }
        };
        let trend: Vec<(String, f32)> = dates.iter().map(|d| (d.clone(), vis_at(d))).collect();
        let last = dates.last().cloned().unwrap_or_default();
        let prev = if dates.len() > 1 { dates[dates.len() - 2].clone() } else { last.clone() };
        let mut buckets = [0; 5];
        for k in &p.keywords {
            match k.current() {
                Some(1..=3) => buckets[0] += 1,
                Some(4..=10) => buckets[1] += 1,
                Some(11..=20) => buckets[2] += 1,
                Some(_) => buckets[3] += 1,
                None => buckets[4] += 1,
            }
        }
        TrackStats {
            total: p.keywords.len(),
            top3: buckets[0],
            top10: buckets[0] + buckets[1],
            avg_pos: avg_at(&last),
            prev_avg_pos: avg_at(&prev),
            visibility: vis_at(&last),
            prev_visibility: vis_at(&prev),
            traffic: p.keywords.iter().map(|k| k.volume.unwrap_or(0) as f32 * keywords::ctr(k.current().unwrap_or(0))).sum(),
            visibility_trend: trend,
            buckets,
        }
    }

    fn distribution(&self) -> Vec<(String, f32, Color32)> {
        vec![
            ("Top 3".into(), self.buckets[0] as f32, GREEN),
            ("4–10".into(), self.buckets[1] as f32, BLUE),
            ("11–20".into(), self.buckets[2] as f32, ACCENT_2),
            ("21–100".into(), self.buckets[3] as f32, ORANGE),
            ("Not ranking".into(), self.buckets[4] as f32, Color32::from_rgb(190, 194, 210)),
        ]
    }
}

// CSV exports -----------------------------------------------------------------------------------

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn write_csv(name: &str, rows: Vec<Vec<String>>) -> String {
    let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    let path = dir.join(format!("{name}-{}.csv", model::today()));
    let text: String = rows.iter().map(|r| r.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(",") + "\n").collect();
    match std::fs::write(&path, text) {
        Ok(_) => format!("Saved {}", path.display()),
        Err(e) => format!("Could not save the file: {e}"),
    }
}

fn header(cols: &[&str]) -> Vec<String> {
    cols.iter().map(|s| s.to_string()).collect()
}

fn export_audit(r: &AuditReport) -> String {
    let mut rows = vec![header(&["URL", "Status", "Title", "Meta description", "H1", "Words", "Load ms", "Inlinks", "Depth", "Issues"])];
    for p in &r.pages {
        rows.push(vec![
            p.url.clone(),
            p.status.to_string(),
            p.title.clone(),
            p.meta_desc.clone(),
            p.h1.join(" | "),
            p.word_count.to_string(),
            p.load_ms.to_string(),
            p.inlinks.to_string(),
            p.depth.to_string(),
            p.issues.iter().map(|i| i.title()).collect::<Vec<_>>().join("; "),
        ]);
    }
    write_csv("site-audit", rows)
}

fn export_ideas(ideas: &[Idea]) -> String {
    let mut rows = vec![header(&["Keyword", "Intent", "Popularity (relative)", "Difficulty (estimate)", "Words", "Group"])];
    for i in ideas {
        rows.push(vec![i.keyword.clone(), i.intent.label().into(), i.popularity.to_string(), i.difficulty.to_string(), i.words.to_string(), i.group.clone()]);
    }
    write_csv("keyword-ideas", rows)
}

fn export_tracking(p: &Project) -> String {
    let mut dates: Vec<String> = p.keywords.iter().flat_map(|k| k.history.iter().map(|h| h.0.clone())).collect();
    dates.sort();
    dates.dedup();
    let mut head = header(&["Keyword", "Volume", "Page"]);
    head.extend(dates.iter().cloned());
    let mut rows = vec![head];
    for k in &p.keywords {
        let mut r = vec![k.keyword.clone(), k.volume.map(|v| v.to_string()).unwrap_or_default(), k.target_url.clone()];
        for d in &dates {
            r.push(k.history.iter().find(|h| &h.0 == d).map(|h| if h.1 == 0 { ">100".into() } else { h.1.to_string() }).unwrap_or_default());
        }
        rows.push(r);
    }
    write_csv("position-tracking", rows)
}

fn export_backlinks(p: &Project) -> String {
    let mut rows = vec![header(&["Linking page", "Domain", "Anchor", "Status", "First seen", "Last checked"])];
    for b in &p.backlinks {
        rows.push(vec![b.source_url.clone(), b.referring_domain(), b.anchor.clone(), b.status.label().into(), b.first_seen.clone(), b.last_checked.clone()]);
    }
    write_csv("backlinks", rows)
}

fn export_comparison(p: &Project) -> String {
    let mut rows = vec![header(&["Site", "Pages read", "Health %", "Errors", "Warnings", "Avg. words", "Avg. response ms", "Problem"])];
    for (site, r) in &p.comparison {
        let ok: Vec<_> = r.pages.iter().filter(|pg| pg.is_html && (200..400).contains(&pg.status)).collect();
        let words = ok.iter().map(|pg| pg.word_count).sum::<usize>() / ok.len().max(1);
        rows.push(vec![
            site.clone(),
            r.pages.len().to_string(),
            r.health.to_string(),
            r.count(Severity::Error).to_string(),
            r.count(Severity::Warning).to_string(),
            words.to_string(),
            r.avg_load_ms().to_string(),
            r.site_problem().unwrap_or_default(),
        ]);
    }
    write_csv("competitor-comparison", rows)
}

fn status_meaning(code: u16) -> &'static str {
    match code {
        200 => "OK",
        204 => "No content",
        206 => "Part of a file",
        301 => "Moved for good",
        302 | 307 => "Moved for now",
        308 => "Moved for good",
        304 => "Not changed",
        400 => "Bad request",
        401 | 403 => "Not allowed",
        404 => "Not found",
        410 => "Gone",
        429 => "Too many visits",
        500 => "Server error",
        502 | 504 => "Server not answering",
        503 => "Unavailable",
        _ if code >= 500 => "Server error",
        _ if code >= 400 => "Error",
        _ if code >= 300 => "Redirect",
        _ => "OK",
    }
}

/// Access logs sitting in the Downloads folder.
fn find_logs() -> Vec<PathBuf> {
    let Some(dir) = dirs::download_dir() else { return Vec::new() };
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            let fits = name.contains("access") && (name.contains("log") || name.ends_with(".gz")) || name.ends_with(".log") || name.ends_with(".log.gz");
            let m = e.metadata().ok()?;
            (fits && m.is_file()).then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), e.path()))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().take(6).map(|x| x.1).collect()
}

fn export_strategy(topics: &[strategy::Topic]) -> String {
    let mut rows = vec![header(&["Topic", "Status", "Main page search", "Your page", "Keyword", "Role", "Intent", "Popularity", "Difficulty", "Google position", "Source"])];
    for t in topics {
        for (i, k) in t.keywords.iter().enumerate() {
            rows.push(vec![
                t.name.clone(),
                t.status().0.into(),
                t.pillar.clone(),
                t.page.clone().unwrap_or_default(),
                k.keyword.clone(),
                if i == 0 { "Main page".into() } else { "Supporting".into() },
                keywords::intent_of(&k.keyword).label().into(),
                k.popularity.to_string(),
                k.difficulty.to_string(),
                if k.position > 0.0 { format!("{:.1}", k.position) } else { String::new() },
                k.source.clone(),
            ]);
        }
    }
    write_csv("keyword-strategy", rows)
}

fn export_mentions(list: &[mentions::Mention]) -> String {
    let mut rows = vec![header(&["Date", "Title", "Address", "Site", "Found via", "Tone", "Links to you", "Dealt with"])];
    for m in list {
        let linked = match m.linked {
            mentions::Linked::Yes => "Yes",
            mentions::Linked::No => "No",
            _ => "Not checked",
        };
        rows.push(vec![m.date.clone(), m.title.clone(), m.url.clone(), m.source.clone(), m.found_on.clone(), m.tone.label().into(), linked.into(), if m.done { "Yes".into() } else { String::new() }]);
    }
    write_csv("brand-mentions", rows)
}

fn first_cap(s: &str) -> String {
    let l = s.to_lowercase();
    let mut c = l.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// A tiny line of monthly searches (higher is more).
fn sparkline_up(ui: &mut egui::Ui, values: &[u32], width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
    let max = values.iter().copied().max().unwrap_or(1).max(1) as f32;
    let n = values.len().max(2) as f32 - 1.0;
    let pts: Vec<egui::Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, v)| egui::pos2(rect.left() + rect.width() * i as f32 / n, rect.bottom() - 2.0 - (rect.height() - 4.0) * (*v as f32 / max)))
        .collect();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.5, ACCENT_2)));
}

// ---------------------------------------------------------------------------------------------
// Display ad previews

type PicRef<'a> = Option<&'a (egui::TextureHandle, (f32, f32, f32, f32))>;

fn paint_pic(painter: &egui::Painter, rect: egui::Rect, pic: &(egui::TextureHandle, (f32, f32, f32, f32))) {
    let (x0, y0, x1, y1) = pic.1;
    painter.image(pic.0.id(), rect, egui::Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)), Color32::WHITE);
}

/// Wrapped text at `pos`, at most `rows` lines; returns its height.
fn paint_text(painter: &egui::Painter, pos: egui::Pos2, text: &str, size: f32, color: Color32, width: f32, rows: usize) -> f32 {
    let mut job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat { font_id: egui::FontId::proportional(size), color, ..Default::default() });
    job.wrap.max_width = width;
    job.wrap.max_rows = rows;
    let g = painter.layout_job(job);
    let h = g.size().y;
    painter.galley(pos, g, color);
    h
}

fn paint_button(painter: &egui::Painter, rect: egui::Rect, label: &str, fill: Color32) {
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.5), Color32::WHITE);
}

fn display_previews(ui: &mut egui::Ui, plan: &display::DisplayPlan, wide: PicRef, square: PicRef, logo: PicRef, mix: usize) {
    let hs = plan.filled_headlines();
    let ds = plan.filled_descriptions();
    let head = if hs.is_empty() { "Your headline" } else { hs[mix % hs.len()] };
    let desc = if ds.is_empty() { "Your description" } else { ds[mix % ds.len()] };
    let long = if plan.long_headline.trim().is_empty() { head } else { plan.long_headline.trim() };
    let name = plan.business_name.trim();
    let call = if plan.call == "Automated" { "Open" } else { plan.call.as_str() };
    let main = display::hex_color(&plan.main_color).map(|[r, g, b]| Color32::from_rgb(r, g, b)).unwrap_or(ACCENT);
    let accent = display::hex_color(&plan.accent_color).map(|[r, g, b]| Color32::from_rgb(r, g, b)).unwrap_or(ORANGE);
    let dark = Color32::from_rgb(32, 33, 36);
    let grey = Color32::from_rgb(95, 99, 104);
    let caption = |ui: &mut egui::Ui, t: &str| {
        ui.label(RichText::new(t).size(11.5).color(MUTED));
    };
    let ad_mark = |p: &egui::Painter, r: egui::Rect| {
        let m = egui::Rect::from_min_size(egui::pos2(r.right() - 18.0, r.top()), Vec2::new(18.0, 14.0));
        p.rect_filled(m, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(255, 255, 255, 220));
        p.text(m.center(), egui::Align2::CENTER_CENTER, "ⓘ", egui::FontId::proportional(10.0), Color32::from_rgb(0, 170, 210));
    };
    let alternate = (mix % 2 == 1 && square.is_some()) || wide.is_none();

    let draw_box_300 = |ui: &mut egui::Ui| {
        ui.vertical(|ui| {
            caption(ui, "On a website (300×250)");
            let (r, _) = ui.allocate_exact_size(Vec2::new(300.0, 250.0), Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, CornerRadius::ZERO, Color32::WHITE);
            let img = egui::Rect::from_min_size(r.min, Vec2::new(300.0, 157.0));
            match (alternate, wide, square) {
                (false, Some(w), _) => paint_pic(&p, img, w),
                (_, _, Some(s)) => {
                    p.rect_filled(img, CornerRadius::ZERO, main);
                    paint_pic(&p, egui::Rect::from_min_size(img.min, Vec2::splat(157.0)), s);
                    paint_text(&p, img.min + Vec2::new(167.0, 14.0), long, 14.0, Color32::WHITE, 122.0, 6);
                }
                _ => {
                    p.rect_filled(img, CornerRadius::ZERO, main);
                    paint_text(&p, img.min + Vec2::new(16.0, 18.0), long, 18.0, Color32::WHITE, 268.0, 4);
                }
            }
            let mut y = img.bottom() + 8.0;
            y += paint_text(&p, egui::pos2(r.left() + 10.0, y), head, 15.0, dark, 280.0, 1) + 3.0;
            paint_text(&p, egui::pos2(r.left() + 10.0, y), desc, 11.5, grey, 280.0, 2);
            let bottom = r.bottom() - 30.0;
            let mut x = r.left() + 10.0;
            if let Some(l) = logo {
                paint_pic(&p, egui::Rect::from_min_size(egui::pos2(x, bottom), Vec2::splat(22.0)), l);
                x += 28.0;
            }
            p.text(egui::pos2(x, bottom + 11.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(11.5), grey);
            let w = (call.len() as f32 * 7.0 + 20.0).max(56.0);
            paint_button(&p, egui::Rect::from_min_size(egui::pos2(r.right() - 10.0 - w, bottom - 1.0), Vec2::new(w, 24.0)), call, accent);
            ad_mark(&p, r);
            p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        });
    };

    let draw_phone_and_native = |ui: &mut egui::Ui, max_w: f32| {
        ui.vertical(|ui| {
            // Phone banner 320×100.
            caption(ui, "In a phone app (320×100)");
            let pw = max_w.min(320.0).max(260.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(pw, 100.0), Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, CornerRadius::ZERO, Color32::WHITE);
            let pic = square.or(logo);
            let mut x = r.left() + 10.0;
            if let Some(s) = pic {
                paint_pic(&p, egui::Rect::from_min_size(r.min, Vec2::splat(100.0)), s);
                x = r.left() + 110.0;
            }
            let tw = (r.right() - x - 52.0).max(60.0);
            let h = paint_text(&p, egui::pos2(x, r.top() + 14.0), head, 14.0, dark, tw, 2);
            p.text(egui::pos2(x, r.top() + 22.0 + h), egui::Align2::LEFT_TOP, name, egui::FontId::proportional(11.0), grey);
            let b = egui::Rect::from_center_size(egui::pos2(r.right() - 26.0, r.center().y), Vec2::splat(32.0));
            p.circle_filled(b.center(), 16.0, accent);
            p.text(b.center(), egui::Align2::CENTER_CENTER, "›", egui::FontId::proportional(22.0), Color32::WHITE);
            ad_mark(&p, r);
            p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
            ui.add_space(10.0);

            // In an article (native).
            caption(ui, "Between articles on a news site");
            let w = max_w.clamp(260.0, 420.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(w, 120.0), Sense::hover());
            let p = ui.painter_at(r);
            p.rect_filled(r, CornerRadius::ZERO, Color32::from_rgb(250, 250, 250));
            let mut x = r.left() + 10.0;
            if let Some(s) = wide.or(square) {
                let iw = if wide.is_some() { (w * 0.38).min(156.0) } else { 96.0 };
                let ih = 100.0f32.min(iw / if wide.is_some() { 1.91 } else { 1.0 });
                paint_pic(&p, egui::Rect::from_min_size(r.min + Vec2::new(10.0, (120.0 - ih) / 2.0), Vec2::new(iw, ih)), s);
                x += iw + 12.0;
            }
            let tw = (r.right() - x - 10.0).max(80.0);
            let h = paint_text(&p, egui::pos2(x, r.top() + 10.0), long, 13.5, dark, tw, 3);
            let h2 = paint_text(&p, egui::pos2(x, r.top() + 15.0 + h), desc, 11.0, grey, tw, 2);
            p.text(egui::pos2(x, (r.top() + 20.0 + h + h2).min(r.bottom() - 16.0)), egui::Align2::LEFT_TOP, format!("Ad · {name}"), egui::FontId::proportional(10.5), grey);
            p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
        });
    };

    let avail = ui.available_width();
    if avail >= 640.0 {
        let right_w = (avail - 314.0).max(320.0);
        ui.horizontal_top(|ui| {
            draw_box_300(ui);
            ui.add_space(10.0);
            draw_phone_and_native(ui, right_w);
        });
    } else {
        draw_box_300(ui);
        ui.add_space(10.0);
        draw_phone_and_native(ui, avail);
    }

    // Top-of-page banner (728×90, scales cleanly on narrow windows and shows both brand colours).
    ui.add_space(10.0);
    let bw = avail.clamp(280.0, 728.0);
    caption(ui, if bw >= 700.0 { "Top of a webpage (728×90)" } else { "Top of a webpage (banner)" });
    let (r, _) = ui.allocate_exact_size(Vec2::new(bw, 90.0), Sense::hover());
    let p = ui.painter_at(r);
    p.rect_filled(r, CornerRadius::ZERO, main);
    let mut x = r.left();
    if let Some(s) = wide.or(square) {
        let iw = if wide.is_some() && bw >= 520.0 { 160.0 } else { 90.0 };
        paint_pic(&p, egui::Rect::from_min_size(r.min, Vec2::new(iw, 90.0)), s);
        x += iw;
    }
    x += 12.0;
    let btn_w = (call.len() as f32 * 7.0 + 24.0).clamp(64.0, 120.0);
    let btn_rect = egui::Rect::from_min_size(egui::pos2(r.right() - 14.0 - btn_w, r.center().y - 14.0), Vec2::new(btn_w, 28.0));
    let tw = (btn_rect.left() - x - 12.0).max(60.0);
    let mut y = r.top() + 12.0;
    y += paint_text(&p, egui::pos2(x, y), if bw >= 560.0 { long } else { head }, 14.0, Color32::WHITE, tw, 2) + 4.0;
    if y < r.bottom() - 28.0 {
        paint_text(&p, egui::pos2(x, y), desc, 11.0, Color32::from_rgba_unmultiplied(255, 255, 255, 215), tw, 1);
    }
    let mut bx = x;
    let by = r.bottom() - 22.0;
    if let Some(l) = logo {
        paint_pic(&p, egui::Rect::from_min_size(egui::pos2(bx, by - 2.0), Vec2::splat(16.0)), l);
        bx += 22.0;
    }
    p.text(egui::pos2(bx, by + 6.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(10.5), Color32::from_rgba_unmultiplied(255, 255, 255, 220));
    paint_button(&p, btn_rect, call, accent);
    ad_mark(&p, r);
    p.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
}

fn social_preview(
    ui: &mut egui::Ui,
    post: &social::SocialPost,
    business: &str,
    handle: &str,
    image: Option<&egui::TextureHandle>,
    logo: Option<&egui::TextureHandle>,
) {
    let [r, g, b] = post.platform.color_rgb();
    let pcol = Color32::from_rgb(r, g, b);
    egui::Frame::new()
        .fill(Color32::WHITE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Header: avatar + business name + handle + platform tag.
            ui.horizontal(|ui| {
                let (av, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                if let Some(l) = logo {
                    ui.painter().image(l.id(), av, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                } else {
                    ui.painter().circle_filled(av.center(), 17.0, pcol);
                    let initial = business.chars().next().unwrap_or('S').to_uppercase().to_string();
                    ui.painter().text(av.center(), egui::Align2::CENTER_CENTER, initial, egui::FontId::proportional(14.0), Color32::WHITE);
                }
                ui.vertical(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(business).strong().color(TEXT));
                        if !handle.trim().is_empty() {
                            ui.label(RichText::new(handle.trim()).size(12.0).color(MUTED));
                        }
                    });
                    ui.label(RichText::new(format!("{} · {} {}", post.platform.label(), if post.date.is_empty() { "Unscheduled" } else { &post.date }, post.time)).size(11.5).color(MUTED));
                });
            });
            ui.add_space(8.0);
            // Body text.
            let body = if post.text.trim().is_empty() { "Your post text will appear here…" } else { post.text.trim() };
            ui.label(RichText::new(body).color(if post.text.trim().is_empty() { MUTED } else { TEXT }));
            // Hashtags.
            let tags = post.tag_list();
            if !tags.is_empty() && post.platform != Platform::GoogleBusiness {
                ui.add_space(4.0);
                ui.label(RichText::new(tags.join(" ")).size(12.5).color(ACCENT_2));
            }
            // Attached picture.
            if let Some(tex) = image {
                ui.add_space(8.0);
                let sz = tex.resolution_vec2();
                let ratio = (sz.x / sz.y.max(1.0)).clamp(0.5, 2.4);
                let mut w = ui.available_width().min(420.0);
                let mut h = w / ratio;
                if h > 240.0 {
                    h = 240.0;
                    w = (h * ratio).min(ui.available_width());
                }
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                ui.painter().rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, BORDER), egui::StrokeKind::Inside);
            }
            // Link preview strip.
            if !post.link.trim().is_empty() && post.platform != Platform::Instagram {
                ui.add_space(8.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(246, 247, 250))
                    .stroke(Stroke::new(1.0, BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(shorten(post.link.trim(), 64)).size(12.0).color(ACCENT_2));
                    });
            }
        });
}

fn audience_bars(ui: &mut egui::Ui, rows: &[audience::Slice], color: Color32, show_conv: bool) {
    let max_share = rows.iter().map(|r| r.share).fold(0.01f32, f32::max);
    for r in rows {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(shorten(&r.label, 38)).strong().size(12.5).color(TEXT));
            let mut detail = format!("{:.0}% ({})", r.share * 100.0, fmt_num(r.value));
            if show_conv && r.conversions > 0.0 {
                detail.push_str(&format!(" · {:.0} conv", r.conversions));
            }
            if r.engagement > 0.0 {
                detail.push_str(&format!(" · {:.0}% eng", r.engagement * 100.0));
            }
            ui.label(RichText::new(detail).size(11.5).color(MUTED));
        });
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 8.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(238, 240, 246));
        let fw = (rect.width() * (r.share / max_share)).clamp(6.0, rect.width());
        ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, Vec2::new(fw, 8.0)), CornerRadius::same(4), color);
        ui.add_space(5.0);
    }
}

fn proportion_bar(ui: &mut egui::Ui, rows: &[audience::Slice], palette: &[Color32]) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 16.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(238, 240, 246));
    let mut x = rect.left();
    for (i, r) in rows.iter().enumerate() {
        let seg_w = (rect.width() * r.share).min(rect.right() - x);
        if seg_w > 1.0 {
            let col = palette[i % palette.len()];
            let seg = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(seg_w, rect.height()));
            ui.painter().rect_filled(seg, CornerRadius::same(3), col);
            x += seg_w;
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (i, r) in rows.iter().enumerate() {
            let col = palette[i % palette.len()];
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 4.5, col);
            ui.label(RichText::new(format!("{} {:.0}%", r.label, r.share * 100.0)).size(12.0).color(TEXT));
            ui.add_space(6.0);
        }
    });
}

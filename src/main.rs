mod adplan;
mod ai;
mod app;
mod audience;
mod audit;
mod dataforseo;
mod display;
mod keywords;
mod local;
mod logs;
mod mcp;
mod mentions;
mod model;
mod pdf;
mod report;
mod report_pdf;
mod google;
mod headless;
mod search;
mod skills;
mod social;
mod sources;
mod strategy;
mod watch;
mod widgets;
mod writing;

use eframe::egui;

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--mcp") {
        mcp::run_stdio();
        return Ok(());
    }
    if args.iter().any(|a| a == "--mcp-config") {
        println!("{}", skills::mcp_config_json());
        return Ok(());
    }
    if let Some(dir) = arg_value(&args, "--export-skills") {
        match skills::export_skills_to(std::path::Path::new(&dir)) {
            Ok(n) => println!("Exported {n} section skills to {dir}"),
            Err(e) => eprintln!("error: {e}"),
        }
        return Ok(());
    }
    let screenshot = arg_value(&args, "--screenshot").map(std::path::PathBuf::from);
    let start_page = arg_value(&args, "--page");

    // Command-line checks without a window (handy for testing the engines).
    if let Some(site) = arg_value(&args, "--audit") {
        let root = audit::normalize_start(&site).expect("a website address");
        let progress = std::sync::Arc::new(std::sync::Mutex::new(audit::CrawlProgress::default()));
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let r = audit::run_crawl(root, 15, "", &progress, &cancel, &egui::Context::default(), 4);
        println!("health {}%  pages {}  robots {}  sitemap {}", r.health, r.pages.len(), r.robots_txt, r.sitemap_xml);
        for p in &r.pages {
            println!("{} {} words={} title={:?} issues={}", p.status, p.url, p.word_count, p.title, p.issues.len());
        }
        for (k, pages) in r.grouped() {
            println!("  [{}] {} x{}", k.severity().label(), k.title(), pages.len());
        }
        return Ok(());
    }
    if let Some(out) = arg_value(&args, "--report") {
        // Writes the selected project's report to a file (handy for testing the report).
        let store = if args.iter().any(|a| a == "--sample") { model::Store::sample() } else { model::Store::load() };
        let i = store.selected.min(store.projects.len().saturating_sub(1));
        if let Some(p) = store.projects.get(i) {
            let all = args.iter().any(|a| a == "--all");
            let opts = model::ReportSettings { audit_pages: all, writing: all, ..store.report.clone() };
            let (t, today) = (app::track_summary(p), model::today());
            let bytes = if out.ends_with(".pdf") {
                report_pdf::build_pdf(p, &t, &today, &opts)
            } else {
                report::build_html(p, &t, &today, &opts).into_bytes()
            };
            std::fs::write(&out, bytes).expect("could not write the report");
            println!("report for {} written to {out}", p.domain);
        }
        return Ok(());
    }
    if let Some(file) = arg_value(&args, "--import") {
        // Reads a Search Console, Analytics or Ads download as the app would.
        match sources::import_any(std::path::Path::new(&file)) {
            Ok(sources::Imported::Search(d)) => {
                let t = d.totals();
                println!("search console: {} | {} queries, {} pages, {} days, {} devices, {} countries", d.period_label(), d.queries.len(), d.pages.len(), d.dates.len(), d.devices.len(), d.countries.len());
                println!("clicks {} impressions {} ctr {:.2}% position {:.1}", t.clicks, t.impressions, t.ctr * 100.0, t.position);
                for o in d.quick_wins().iter().take(5) {
                    println!("  win {:?} pos {:.1} +{}", o.row.key, o.row.position, o.extra_clicks);
                }
            }
            Ok(sources::Imported::Analytics(a)) => {
                let t = a.totals();
                println!("analytics: {} days, {} channels, {} pages | sessions {} users {} key events {:.0} revenue {:.2}", a.days.len(), a.channels.len(), a.pages.len(), t.sessions, t.users, t.conversions, t.revenue);
                for r in a.channels.iter().take(5) {
                    println!("  {} {}", r.key, r.sessions);
                }
            }
            Ok(sources::Imported::Ads(a)) => {
                let t = a.totals();
                println!("ads: {} days, {} campaigns, {} keywords | clicks {} impr {} cost {:.2} conv {:.1} {}", a.days.len(), a.campaigns.len(), a.keywords.len(), t.clicks, t.impressions, t.cost, t.conversions, a.currency);
                for r in a.campaigns.iter().take(5) {
                    println!("  {} clicks {} cost {:.2}", r.key, r.clicks, r.cost);
                }
            }
            Err(e) => println!("error: {e}"),
        }
        return Ok(());
    }
    if let Some(file) = arg_value(&args, "--log") {
        // Reads a server access log as the Log File Analyzer would.
        match logs::read(std::path::Path::new(&file)) {
            Ok(r) => {
                let (ok, redir, err) = r.status_split();
                println!("{} lines ({} unreadable), {} | google {} (phone {}), people {}, pages {} | ok {ok} redirects {redir} errors {err}", r.lines, r.unreadable, r.period_label(), r.google_hits, r.google_mobile, r.human_hits, r.pages.len());
                for (b, n) in &r.bots {
                    println!("  {b}: {n}");
                }
                for p in r.pages.iter().take(5) {
                    println!("  {} x{} last {} {}", p.path, p.hits, p.last, p.status);
                }
            }
            Err(e) => println!("error: {e}"),
        }
        return Ok(());
    }
    if let Some(term) = arg_value(&args, "--mentions") {
        // Looks for mentions as Brand Monitoring would (for --domain, links are checked).
        let domain = arg_value(&args, "--domain").unwrap_or("example.invalid".into());
        let run = mentions::start(vec![term], vec![], domain, vec![], "en".into(), String::new(), egui::Context::default());
        loop {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let r = run.state.lock().unwrap().result.take();
            if let Some(Ok((found, notes))) = r {
                println!("{} mentions; notes {notes:?}", found.len());
                for m in found.iter().take(12) {
                    println!("  {} [{}] {:?} {:?} {} | {}", m.date, m.found_on, m.tone, m.linked, m.source, m.title);
                }
                return Ok(());
            }
        }
    }
    if let Some(url) = arg_value(&args, "--article") {
        // Loads an article as the writing helper would and scores it for --kw.
        let f = audit::fetch(&audit::agent(""), &url);
        let (title, meta, body) = writing::draft_from_html(&f.body);
        let d = writing::Draft { keyword: arg_value(&args, "--kw").unwrap_or_default(), title, meta, body, ..Default::default() };
        let a = writing::analyze(&d);
        println!("status {} | title {:?}\nmeta {:?}\n{} words, {} headings, readability {:.0}, score {}", f.status, d.title, d.meta, a.words, a.headings, a.readability, a.score);
        println!("{}", d.body.chars().take(500).collect::<String>());
        for c in &a.checks { println!("  - {}", c.text); }
        return Ok(());
    }
    if let Some(url) = arg_value(&args, "--fetch") {
        let ua = arg_value(&args, "--ua").unwrap_or_default();
        let f = audit::fetch(&audit::agent(&ua), &url);
        let server_says: String = f.body.chars().take(160).collect();
        println!("{} {} bytes={} {:?} {}", f.status, f.final_url, f.bytes, f.error, server_says.replace('\n', " "));
        return Ok(());
    }
    if let Some(seed) = arg_value(&args, "--ideas") {
        let s = keywords::start_search(&seed, "en", "", egui::Context::default());
        loop {
            std::thread::sleep(std::time::Duration::from_millis(200));
            let mut st = s.state.lock().unwrap();
            if let Some(ideas) = st.ideas.take() {
                println!("{} ideas from {}", ideas.len(), st.source);
                for i in ideas.iter().take(15) {
                    println!("  {:<45} {:<14} pop={:<3} diff={}", i.keyword, i.intent.label(), i.popularity, i.difficulty);
                }
                return Ok(());
            }
        }
    }

    if let Some(path) = screenshot.clone() {
        let page = start_page.clone();
        // --size 1360x2000 draws a taller (or wider) picture off-screen.
        let size = arg_value(&args, "--size")
            .and_then(|s| s.split_once('x').and_then(|(w, h)| Some(egui::vec2(w.parse().ok()?, h.parse().ok()?))))
            .unwrap_or(egui::vec2(1360.0, 860.0));
        let draw_off_screen = move || {
            if let Err(e) = headless::save_picture(&path, page, size, 1.0) {
                eprintln!("could not save screenshot: {e}");
            }
            std::process::exit(0);
        };
        if args.iter().any(|a| a == "--offscreen") {
            draw_off_screen();
        }
        // If the window can't draw (Linux stops drawing while the screen is asleep or locked),
        // draw the same interface off-screen instead.
        let started = std::time::SystemTime::now();
        let path2 = screenshot.clone().unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let saved = std::fs::metadata(&path2).and_then(|m| m.modified()).is_ok_and(|t| t >= started);
            if !saved {
                draw_off_screen();
            }
        });
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SEO Studio")
        .with_app_id("seo-studio")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([960.0, 620.0]);
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions { viewport, ..Default::default() };
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            builder.with_activate_ignoring_other_apps(false);
        }));
    }

    eframe::run_native(
        "SEO Studio",
        options,
        Box::new(move |cc| Ok(Box::new(app::SeoApp::new(cc, screenshot, start_page)))),
    )
}

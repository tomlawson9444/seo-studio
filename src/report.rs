//! A project's SEO report gathering the audit, rankings, backlinks and competitors, as a
//! self-contained web page (this file) or a PDF (`report_pdf`).

use crate::audit::{AuditReport, Severity};
use crate::model::{LinkStatus, Project, ReportSettings};
use crate::report_pdf::build_pdf;
use std::fmt::Write;
use std::path::PathBuf;

/// The ranking figures the app already computes, handed in so both agree.
pub struct TrackSummary {
    pub total: usize,
    pub top3: usize,
    pub top10: usize,
    pub avg_pos: f32,
    pub prev_avg_pos: f32,
    pub visibility: f32,
    pub prev_visibility: f32,
    pub traffic: f32,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn health_class(h: u32) -> &'static str {
    match h {
        0..=59 => "bad",
        60..=79 => "mid",
        _ => "good",
    }
}

pub fn thousands(n: f32) -> String {
    let s = format!("{:.0}", n.max(0.0));
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The top of a chart's scale: 100 for percentages, otherwise a round number above the largest value.
pub fn chart_top(points: &[(String, u32)], unit: &str) -> u32 {
    if unit == "%" {
        return 100;
    }
    let max = points.iter().map(|p| p.1).max().unwrap_or(1).max(1);
    let mut step = 1u32;
    loop {
        for m in [1, 2, 5] {
            if step * m >= max {
                return step * m;
            }
        }
        step *= 10;
    }
}

/// A simple line chart of (label, value) points as inline SVG.
fn line_svg(points: &[(String, u32)], unit: &str) -> String {
    if points.len() < 2 {
        return String::from("<p class=\"muted\">Run the audit on at least two days to see a trend.</p>");
    }
    let (w, h, pad_l, pad_b, pad_t) = (680.0f32, 180.0f32, 40.0f32, 26.0f32, 12.0f32);
    let n = points.len() as f32;
    let x = |i: usize| pad_l + (w - pad_l - 16.0) * i as f32 / (n - 1.0);
    let top = chart_top(points, unit);
    let y = |v: u32| pad_t + (h - pad_t - pad_b) * (1.0 - v.min(top) as f32 / top as f32);
    let mut svg = format!("<svg viewBox=\"0 0 {w} {h}\" class=\"chart\" role=\"img\">");
    for g in [0u32, top / 2, top] {
        let _ = write!(svg, "<line x1=\"{pad_l}\" x2=\"{}\" y1=\"{y}\" y2=\"{y}\" class=\"grid\"/><text x=\"{}\" y=\"{}\" class=\"axis\" text-anchor=\"end\">{g}{unit}</text>", w - 16.0, pad_l - 6.0, y(g) + 4.0, y = y(g));
    }
    let path: Vec<String> = points.iter().enumerate().map(|(i, (_, v))| format!("{:.1},{:.1}", x(i), y(*v))).collect();
    let _ = write!(svg, "<polygon points=\"{:.1},{:.1} {} {:.1},{:.1}\" class=\"area\"/>", x(0), y(0), path.join(" "), x(points.len() - 1), y(0));
    let _ = write!(svg, "<polyline points=\"{}\" class=\"line\"/>", path.join(" "));
    let step = (points.len() / 6).max(1);
    for (i, (label, v)) in points.iter().enumerate() {
        let r = if points.len() > 40 { 1.4 } else { 3.5 };
        let _ = write!(svg, "<circle cx=\"{:.1}\" cy=\"{:.1}\" r=\"{r}\" class=\"dot\"><title>{} — {v}{unit}</title></circle>", x(i), y(*v), esc(label));
        if i % step == 0 || i == points.len() - 1 {
            let _ = write!(svg, "<text x=\"{:.1}\" y=\"{}\" class=\"axis\" text-anchor=\"middle\">{}</text>", x(i), h - 6.0, esc(label));
        }
    }
    svg.push_str("</svg>");
    svg
}

fn change(now: f32, before: f32, lower_is_better: bool, fmt: impl Fn(f32) -> String) -> String {
    let d = now - before;
    if d.abs() < 0.05 {
        return String::new();
    }
    let good = if lower_is_better { d < 0.0 } else { d > 0.0 };
    format!(" <span class=\"{}\">{} {}</span>", if good { "up" } else { "down" }, if d > 0.0 { "▲" } else { "▼" }, fmt(d.abs()))
}

pub fn build_html(p: &Project, t: &TrackSummary, today: &str, opts: &ReportSettings) -> String {
    let mut h = String::new();
    let _ = write!(
        h,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{} — {}</title><style>{}</style></head><body><main>",
        esc(&opts.title),
        esc(&p.domain),
        CSS
    );
    let _ = write!(
        h,
        "<header><div class=\"logo\"></div><div><h1>{}</h1><p class=\"sub\">{} · <b>{}</b> · {}{}</p></div><button class=\"print\" onclick=\"window.print()\">Print or save as PDF</button></header>",
        esc(&opts.title),
        esc(&p.name),
        esc(&p.domain),
        esc(today),
        if opts.prepared_by.trim().is_empty() { String::new() } else { format!(" · Prepared by {}", esc(opts.prepared_by.trim())) }
    );
    if p.sample {
        h.push_str("<p class=\"note\">This is the demo project: its figures are made up.</p>");
    }

    if opts.summary {
    // Summary tiles.
    let live = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).count();
    let lost = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Lost | LinkStatus::PageError)).count();
    let mut domains: Vec<String> = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).map(|b| b.referring_domain()).collect();
    domains.sort();
    domains.dedup();
    h.push_str("<section class=\"tiles\">");
    match &p.last_audit {
        Some(a) => {
            let _ = write!(h, "<div class=\"tile\"><span>Site health</span><b class=\"{}\">{}%</b><small>{} pages checked on {}</small></div>", health_class(a.health), a.health, a.pages.len(), esc(&a.date));
        }
        None => h.push_str("<div class=\"tile\"><span>Site health</span><b>–</b><small>No audit yet</small></div>"),
    }
    let _ = write!(
        h,
        "<div class=\"tile\"><span>Visibility</span><b>{:.1}%{}</b><small>Est. traffic {} visits/month</small></div>",
        t.visibility,
        change(t.visibility, t.prev_visibility, false, |d| format!("{d:.1}")),
        thousands(t.traffic)
    );
    let _ = write!(
        h,
        "<div class=\"tile\"><span>Tracked keywords</span><b>{}</b><small>Top 3: {} · Top 10: {} · Avg. position {}</small></div>",
        t.total,
        t.top3,
        t.top10,
        if t.avg_pos > 0.0 { format!("{:.1}{}", t.avg_pos, change(t.avg_pos, t.prev_avg_pos, true, |d| format!("{d:.1}"))) } else { "–".into() }
    );
    let _ = write!(h, "<div class=\"tile\"><span>Backlinks</span><b>{}</b><small>{} live · {} lost · {} referring domains</small></div>", p.backlinks.len(), live, lost, domains.len());
    h.push_str("</section>");

    }

    if opts.search {
        if let Some(g) = p.search.as_ref().filter(|g| !g.is_empty()) {
            search_section(&mut h, g);
        }
    }

    if opts.analytics {
        if let Some(a) = p.analytics.as_ref().filter(|a| !a.is_empty()) {
            analytics_section(&mut h, a);
        }
    }
    if opts.ads {
        if let Some(a) = p.ads.as_ref().filter(|a| !a.is_empty()) {
            ads_section(&mut h, a);
        }
    }

    if opts.audit {
    // Site audit.
    h.push_str("<section><h2>Site audit</h2>");
    if p.audit_history.len() > 1 {
        h.push_str("<h3>Health over time</h3>");
        h.push_str(&line_svg(&p.audit_history, "%"));
    }
    match &p.last_audit {
        Some(a) => audit_section(&mut h, a),
        None => h.push_str("<p class=\"muted\">No audit has been run for this project yet.</p>"),
    }
    h.push_str("</section>");

    }

    if opts.rankings {
    // Rankings.
    h.push_str("<section><h2>Keyword rankings</h2>");
    if p.keywords.is_empty() {
        h.push_str("<p class=\"muted\">No keywords are being tracked yet.</p>");
    } else {
        let mut ks: Vec<_> = p.keywords.iter().collect();
        ks.sort_by_key(|k| (k.current().unwrap_or(999), k.keyword.clone()));
        h.push_str("<table><tr><th>Keyword</th><th class=\"num\">Position</th><th class=\"num\">Change</th><th class=\"num\">Monthly searches</th><th>Page</th></tr>");
        for k in ks {
            let pos = k.current().map(|v| v.to_string()).unwrap_or_else(|| "not in top 100".into());
            let ch = match (k.current(), k.previous()) {
                (Some(c), Some(pr)) if c < pr => format!("<span class=\"up\">▲ {}</span>", pr - c),
                (Some(c), Some(pr)) if c > pr => format!("<span class=\"down\">▼ {}</span>", c - pr),
                (Some(_), None) if k.history.len() > 1 => "<span class=\"up\">new</span>".into(),
                (None, Some(_)) => "<span class=\"down\">lost</span>".into(),
                _ => String::new(),
            };
            let _ = write!(
                h,
                "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"url\">{}</td></tr>",
                esc(&k.keyword),
                pos,
                ch,
                k.volume.map(|v| thousands(v as f32)).unwrap_or_else(|| "–".into()),
                esc(&k.target_url)
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");

    }

    if opts.backlinks {
    // Backlinks.
    h.push_str("<section><h2>Backlinks</h2>");
    if p.backlinks.is_empty() {
        h.push_str("<p class=\"muted\">No backlinks are being monitored yet.</p>");
    } else {
        h.push_str("<table><tr><th>Linking page</th><th>Anchor text</th><th>Status</th><th>Last checked</th></tr>");
        for b in &p.backlinks {
            let cls = match b.status {
                LinkStatus::Live | LinkStatus::NoFollow => "good",
                LinkStatus::Lost | LinkStatus::PageError => "bad",
                LinkStatus::Unchecked => "muted",
            };
            let _ = write!(
                h,
                "<tr><td class=\"url\">{}</td><td>{}</td><td class=\"{cls}\">{}</td><td>{}</td></tr>",
                esc(&b.source_url),
                esc(&b.anchor),
                b.status.label(),
                esc(&b.last_checked)
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");

    }

    if opts.competitors {
    // Competitors.
    h.push_str("<section><h2>Competitors</h2>");
    if p.comparison.is_empty() {
        h.push_str("<p class=\"muted\">No competitor comparison has been run yet.</p>");
    } else {
        let _ = write!(h, "<p class=\"muted\">Compared on {}.</p>", esc(&p.comparison_date));
        h.push_str("<table><tr><th>Site</th><th class=\"num\">Pages read</th><th class=\"num\">Health</th><th class=\"num\">Errors</th><th class=\"num\">Warnings</th><th class=\"num\">Avg. words</th><th class=\"num\">Avg. response</th></tr>");
        for (d, r) in &p.comparison {
            let me = if d.trim_start_matches("www.") == p.domain.trim_start_matches("www.") { " <small>(you)</small>" } else { "" };
            if let Some(problem) = r.site_problem() {
                let _ = write!(h, "<tr><td>{}{me}</td><td colspan=\"6\" class=\"muted\">Couldn't be compared: {}</td></tr>", esc(d), esc(&problem));
                continue;
            }
            let ok: Vec<_> = r.pages.iter().filter(|pg| pg.is_html && (200..400).contains(&pg.status)).collect();
            let words = ok.iter().map(|pg| pg.word_count).sum::<usize>() as f32 / ok.len().max(1) as f32;
            let _ = write!(
                h,
                "<tr><td>{}{me}</td><td class=\"num\">{}</td><td class=\"num {}\">{}%</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{} ms</td></tr>",
                esc(d),
                r.pages.len(),
                health_class(r.health),
                r.health,
                r.count(Severity::Error),
                r.count(Severity::Warning),
                thousands(words),
                r.avg_load_ms()
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");

    }

    if opts.audit_pages {
        if let Some(a) = &p.last_audit {
            h.push_str("<section><h2>Checked pages</h2><table><tr><th>Address</th><th class=\"num\">Status</th><th class=\"num\">Words</th><th class=\"num\">Issues</th></tr>");
            for pg in &a.pages {
                let _ = write!(
                    h,
                    "<tr><td class=\"url\">{}</td><td class=\"num {}\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    esc(&pg.url),
                    if pg.status >= 400 || pg.status == 0 { "bad" } else { "" },
                    if pg.status == 0 { "error".to_string() } else { pg.status.to_string() },
                    pg.word_count,
                    pg.issues.len()
                );
            }
            h.push_str("</table></section>");
        }
    }
    if opts.writing && !p.draft.body.trim().is_empty() {
        let w = crate::writing::analyze(&p.draft);
        let _ = write!(
            h,
            "<section><h2>Content draft</h2><p><b>{}</b> — keyword \"{}\": content score <b class=\"{}\">{}%</b>, {} words, readability {:.0}.</p><ul>",
            esc(&p.draft.title),
            esc(&p.draft.keyword),
            health_class(w.score),
            w.score,
            w.words,
            w.readability
        );
        for c in w.checks.iter().filter(|c| c.level != crate::writing::Level::Good) {
            let _ = write!(h, "<li>{}</li>", esc(&c.text));
        }
        h.push_str("</ul></section>");
    }

    h.push_str("<footer>Site audits, backlink checks and competitor figures were measured directly from the websites. Search volumes and positions are as entered in the app; visibility and traffic are estimates based on them.</footer>");
    h.push_str("</main></body></html>");
    h
}

fn audit_section(h: &mut String, a: &AuditReport) {
    let _ = write!(
        h,
        "<p>Checked <b>{}</b> pages from {} on {}: <span class=\"bad\">{} errors</span>, <span class=\"mid\">{} warnings</span>, {} notices. Average response {} ms. robots.txt {} · sitemap.xml {}.</p>",
        a.pages.len(),
        esc(&a.start_url),
        esc(&a.date),
        a.count(Severity::Error),
        a.count(Severity::Warning),
        a.count(Severity::Notice),
        a.avg_load_ms(),
        if a.robots_txt { "found" } else { "missing" },
        if a.sitemap_xml { "found" } else { "missing" }
    );
    let groups = a.grouped();
    if groups.is_empty() {
        h.push_str("<p class=\"good\">No issues found.</p>");
        return;
    }
    h.push_str("<h3>Issues to fix, most important first</h3><table><tr><th>Type</th><th>Issue</th><th class=\"num\">Pages</th><th>How to fix</th></tr>");
    for (kind, pages) in groups.iter() {
        let sev = kind.severity();
        let cls = match sev {
            Severity::Error => "bad",
            Severity::Warning => "mid",
            Severity::Notice => "muted",
        };
        let examples: Vec<String> = pages.iter().take(3).filter_map(|i| a.pages.get(*i)).map(|pg| esc(&pg.url)).collect();
        let _ = write!(
            h,
            "<tr><td class=\"{cls}\">{}</td><td><b>{}</b><div class=\"ex\">{}</div></td><td class=\"num\">{}</td><td>{}</td></tr>",
            sev.label(),
            esc(kind.title()),
            examples.join("<br>"),
            pages.len(),
            esc(kind.advice())
        );
    }
    h.push_str("</table>");
}

/// Writes the report (`format` "pdf" or "html") to the Downloads folder and returns where.
pub fn save(p: &Project, t: &TrackSummary, today: &str, opts: &ReportSettings, format: &str) -> Result<PathBuf, String> {
    let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| PathBuf::from("."));
    let safe: String = p.domain.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '-' }).collect();
    let ext = if format == "pdf" { "pdf" } else { "html" };
    let mut path = dir.join(format!("seo-report-{safe}-{today}.{ext}"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("seo-report-{safe}-{today}-{n}.{ext}"));
        n += 1;
    }
    let bytes = if ext == "pdf" { build_pdf(p, t, today, opts) } else { build_html(p, t, today, opts).into_bytes() };
    std::fs::write(&path, bytes).map_err(|e| format!("Could not save the report: {e}"))?;
    Ok(path)
}

/// Opens a file with the computer's default program for it (a browser for a report).
pub fn open_file(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(path).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(path).spawn();
    let _ = r;
}

const CSS: &str = r#"
:root{--ink:#1e2134;--muted:#6e738a;--line:#e2e4ee;--accent:#14a08c;--good:#22aa60;--mid:#e08a1e;--bad:#de4048;--bg:#f3f4f9}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.5 system-ui,-apple-system,"Segoe UI",Ubuntu,sans-serif}
main{max-width:960px;margin:0 auto;padding:32px 24px 48px}
header{display:flex;align-items:center;gap:16px;background:#181b34;color:#fff;border-radius:14px;padding:22px 26px;margin-bottom:20px}
header h1{margin:0;font-size:26px}.sub{margin:2px 0 0;color:#b8bcd6}.logo{width:44px;height:44px;border-radius:50%;background:radial-gradient(circle at 58% 42%,transparent 9px,#fff 9px,#fff 12px,transparent 12px),var(--accent);flex:none}
.print{margin-left:auto;background:var(--accent);color:#fff;border:0;border-radius:8px;padding:10px 16px;font:inherit;cursor:pointer}
.note{background:#fff4e6;border:1px solid #f5c896;border-radius:10px;padding:10px 14px}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(200px,1fr));gap:12px;margin-bottom:16px}
.tile{background:#fff;border:1px solid var(--line);border-radius:12px;padding:14px 16px;display:flex;flex-direction:column}
.tile span{color:var(--muted);font-size:13px}.tile b{font-size:28px;font-weight:600}.tile b span{font-size:14px}.tile small{color:var(--muted)}
section{background:#fff;border:1px solid var(--line);border-radius:12px;padding:18px 22px;margin-bottom:16px;break-inside:avoid-page}
h2{margin:0 0 10px;font-size:19px}h3{font-size:15px;margin:16px 0 6px;color:var(--muted);font-weight:600}
table{width:100%;border-collapse:collapse;font-size:14px}th{text-align:left;color:var(--muted);font-weight:500;border-bottom:1px solid var(--line);padding:6px 8px}
td{padding:7px 8px;border-bottom:1px solid #f0f1f6;vertical-align:top}tr{break-inside:avoid}.num{text-align:right;white-space:nowrap}
.url{word-break:break-all;color:#5c54e6}.ex{color:var(--muted);font-size:12px;word-break:break-all}
.good,.up{color:var(--good)}.mid{color:var(--mid)}.bad,.down{color:var(--bad)}.muted{color:var(--muted)}
.chart{width:100%;height:auto}.grid{stroke:#eceef5}.axis{fill:var(--muted);font-size:11px}.line{fill:none;stroke:var(--accent);stroke-width:2.5}.area{fill:#14a08c18}.dot{fill:#fff;stroke:var(--accent);stroke-width:2}
footer{color:var(--muted);font-size:12px;margin-top:8px}
section.tiles{background:none;border:0;padding:0}
@media print{body{background:#fff}main{padding:0}.print{display:none}section,.tile{border-color:#ccc}header{-webkit-print-color-adjust:exact;print-color-adjust:exact}}
"#;

fn search_section(h: &mut String, g: &crate::search::SearchData) {
    let t = g.totals();
    let period = g.period_label();
    h.push_str("<section><h2>Google Search performance</h2>");
    let _ = write!(
        h,
        "<p>From Google Search Console{}: <b>{}</b> clicks from <b>{}</b> impressions, a <b>{:.1}%</b> click rate and an average position of <b>{:.1}</b>.</p>",
        if period.is_empty() { String::new() } else { format!(" for {}", esc(&period)) },
        thousands(t.clicks as f32),
        thousands(t.impressions as f32),
        t.ctr * 100.0,
        t.position
    );
    if g.dates.len() > 1 {
        h.push_str("<h3>Clicks per day</h3>");
        h.push_str(&line_svg(&g.clicks_by_day(), ""));
    }
    let wins = g.quick_wins();
    if !wins.is_empty() {
        h.push_str("<h3>Quick wins: searches close to the top three</h3><table><tr><th>Search</th><th class=\"num\">Position</th><th class=\"num\">Shown</th><th class=\"num\">Clicks</th><th class=\"num\">Possible extra clicks</th></tr>");
        for o in wins.iter().take(10) {
            let r = o.row;
            let _ = write!(
                h,
                "<tr><td>{}</td><td class=\"num\">{:.1}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num up\">+{}</td></tr>",
                esc(&r.key),
                r.position,
                thousands(r.impressions as f32),
                thousands(r.clicks as f32),
                thousands(o.extra_clicks as f32)
            );
        }
        h.push_str("</table>");
    }
    for (title, first, rows, n) in [("Top searches", "Search", &g.queries, 15), ("Top pages", "Page", &g.pages, 10)] {
        if rows.is_empty() {
            continue;
        }
        let _ = write!(h, "<h3>{title}</h3><table><tr><th>{first}</th><th class=\"num\">Clicks</th><th class=\"num\">Shown</th><th class=\"num\">Click rate</th><th class=\"num\">Position</th></tr>");
        for r in rows.iter().take(n) {
            let _ = write!(
                h,
                "<tr><td{}>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{:.1}%</td><td class=\"num\">{:.1}</td></tr>",
                if first == "Page" { " class=\"url\"" } else { "" },
                esc(&r.key),
                thousands(r.clicks as f32),
                thousands(r.impressions as f32),
                r.ctr * 100.0,
                r.position
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");
}

fn analytics_section(h: &mut String, a: &crate::sources::AnalyticsData) {
    let t = a.totals();
    let period = a.period_label();
    h.push_str("<section><h2>Website visits (Google Analytics)</h2>");
    let _ = write!(
        h,
        "<p>{}<b>{}</b> sessions by about <b>{}</b> users, <b>{:.0}%</b> engaged, <b>{}</b> key events{}.</p>",
        if period.is_empty() { String::new() } else { format!("{}: ", esc(&period)) },
        thousands(t.sessions as f32),
        thousands(t.users as f32),
        t.engagement * 100.0,
        thousands(t.conversions as f32),
        if t.revenue > 0.0 { format!(" worth {}", crate::sources::money_number(t.revenue)) } else { String::new() }
    );
    if a.days.len() > 1 {
        h.push_str("<h3>Sessions per day</h3>");
        h.push_str(&line_svg(&a.sessions_by_day(), ""));
    }
    for (title, first, rows) in [("Where visits come from", "Channel", &a.channels), ("Top landing pages", "Page", &a.pages)] {
        if rows.is_empty() {
            continue;
        }
        let _ = write!(h, "<h3>{title}</h3><table><tr><th>{first}</th><th class=\"num\">Sessions</th><th class=\"num\">Users</th><th class=\"num\">Engagement</th><th class=\"num\">Key events</th></tr>");
        for r in rows.iter().take(10) {
            let _ = write!(
                h,
                "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{:.0}%</td><td class=\"num\">{:.0}</td></tr>",
                esc(&r.key),
                thousands(r.sessions as f32),
                thousands(r.users as f32),
                r.engagement * 100.0,
                r.conversions
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");
}

fn ads_section(h: &mut String, a: &crate::sources::AdsData) {
    let t = a.totals();
    let period = a.period_label();
    h.push_str("<section><h2>Paid search (Google Ads)</h2>");
    let _ = write!(
        h,
        "<p>{}<b>{}</b> spent for <b>{}</b> clicks ({} each) and <b>{:.0}</b> conversions{}.</p>",
        if period.is_empty() { String::new() } else { format!("{}: ", esc(&period)) },
        esc(&a.money(t.cost)),
        thousands(t.clicks as f32),
        esc(&a.money(t.cpc())),
        t.conversions,
        t.cost_per_conversion().map(|c| format!(" at {} each", esc(&a.money(c)))).unwrap_or_default()
    );
    if a.days.len() > 1 {
        h.push_str("<h3>Paid clicks per day</h3>");
        h.push_str(&line_svg(&a.clicks_by_day(), ""));
    }
    for (title, first, rows) in [("Campaigns", "Campaign", &a.campaigns), ("Top keywords", "Keyword", &a.keywords)] {
        if rows.is_empty() {
            continue;
        }
        let _ = write!(h, "<h3>{title}</h3><table><tr><th>{first}</th><th class=\"num\">Clicks</th><th class=\"num\">Impressions</th><th class=\"num\">Cost</th><th class=\"num\">Conversions</th></tr>");
        for r in rows.iter().take(12) {
            let _ = write!(
                h,
                "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{:.1}</td></tr>",
                esc(&r.key),
                thousands(r.clicks as f32),
                thousands(r.impressions as f32),
                esc(&a.money(r.cost)),
                r.conversions
            );
        }
        h.push_str("</table>");
    }
    h.push_str("</section>");
}

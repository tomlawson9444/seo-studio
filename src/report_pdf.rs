//! The PDF version of a project's report, drawn with the built-in PDF writer.

use crate::audit::Severity;
use crate::model::{LinkStatus, Project, ReportSettings};
use crate::pdf::{self, Doc, Rgb};
use crate::report::{TrackSummary, thousands};

const INK: Rgb = Rgb(30, 33, 52);
const MUTED: Rgb = Rgb(110, 115, 138);
const LINE: Rgb = Rgb(226, 228, 238);
const NAVY: Rgb = Rgb(24, 27, 52);
const TEAL: Rgb = Rgb(20, 160, 140);
const GOOD: Rgb = Rgb(34, 150, 86);
const MID: Rgb = Rgb(214, 128, 24);
const BAD: Rgb = Rgb(212, 56, 64);
const LINK: Rgb = Rgb(80, 72, 210);
const WHITE: Rgb = Rgb(255, 255, 255);

fn health_rgb(h: u32) -> Rgb {
    match h {
        0..=59 => BAD,
        60..=79 => MID,
        _ => GOOD,
    }
}

#[derive(Clone, Copy)]
struct Col {
    title: &'static str,
    /// Share of the content width.
    w: f32,
    right: bool,
}

struct Cell {
    text: String,
    color: Rgb,
    bold: bool,
    /// Smaller grey lines under the text (example pages, notes).
    sub: String,
}

fn cell(text: impl Into<String>) -> Cell {
    Cell { text: text.into(), color: INK, bold: false, sub: String::new() }
}

fn colored(text: impl Into<String>, color: Rgb) -> Cell {
    Cell { text: text.into(), color, bold: false, sub: String::new() }
}

const BODY: f32 = 8.6;
const SMALL: f32 = 7.0;

fn table_header(d: &mut Doc, cols: &[Col]) {
    let (x0, cw) = (d.left(), d.content_width());
    let h = 18.0;
    d.y -= h;
    d.rect(x0, d.y, cw, h, Rgb(240, 242, 248));
    let mut x = x0;
    for c in cols {
        let w = c.w * cw;
        if c.right {
            d.text_right(x + w - 5.0, d.y + 6.0, 7.8, MUTED, true, c.title);
        } else {
            d.text(x + 5.0, d.y + 6.0, 7.8, MUTED, true, c.title);
        }
        x += w;
    }
}

/// A table whose rows wrap their text and continue on the next page with the header repeated.
fn table(d: &mut Doc, cols: &[Col], rows: Vec<Vec<Cell>>) {
    let (x0, cw) = (d.left(), d.content_width());
    d.ensure(44.0);
    table_header(d, cols);
    let lead = BODY * 1.32;
    let sub_lead = SMALL * 1.3;
    for (ri, row) in rows.iter().enumerate() {
        let laid: Vec<(Vec<String>, Vec<String>)> = row
            .iter()
            .zip(cols)
            .map(|(c, col)| {
                let w = col.w * cw - 10.0;
                let sub = if c.sub.is_empty() { Vec::new() } else { c.sub.lines().flat_map(|l| pdf::wrap(l, SMALL, w)).collect() };
                let text = if c.text.is_empty() { Vec::new() } else { pdf::wrap(&c.text, BODY, w) };
                (text, sub)
            })
            .collect();
        let h = laid.iter().map(|(t, s)| t.len() as f32 * lead + s.len() as f32 * sub_lead).fold(lead, f32::max) + 8.0;
        if d.ensure(h) {
            table_header(d, cols);
        }
        let top = d.y;
        d.y -= h;
        if ri % 2 == 1 {
            d.rect(x0, d.y, cw, h, Rgb(249, 250, 253));
        }
        d.line(x0, d.y, x0 + cw, d.y, 0.4, Rgb(234, 236, 244));
        let mut x = x0;
        for ((c, col), (lines, subs)) in row.iter().zip(cols).zip(laid) {
            let w = col.w * cw;
            let mut y = top - 4.0;
            for l in &lines {
                y -= lead;
                if col.right {
                    d.text_right(x + w - 5.0, y + 2.6, BODY, c.color, c.bold, l);
                } else {
                    d.text(x + 5.0, y + 2.6, BODY, c.color, c.bold, l);
                }
            }
            for l in &subs {
                y -= sub_lead;
                d.text(x + 5.0, y + 2.2, SMALL, MUTED, false, l);
            }
            x += w;
        }
    }
    d.y -= 6.0;
}

fn section(d: &mut Doc, title: &str) {
    d.ensure(90.0);
    d.y -= 26.0;
    d.text(d.left(), d.y, 14.0, INK, true, title);
    d.y -= 7.0;
    let (x, w) = (d.left(), d.content_width());
    d.line(x, d.y, x + w, d.y, 1.2, TEAL);
    d.y -= 4.0;
}

fn note(d: &mut Doc, s: &str) {
    let (x, w) = (d.left(), d.content_width());
    d.paragraph(s, 9.0, MUTED, x, w);
}

fn subheading(d: &mut Doc, s: &str) {
    d.ensure(48.0);
    d.y -= 16.0;
    let x = d.left();
    d.text(x, d.y, 9.0, MUTED, true, s);
    d.y -= 4.0;
}

fn trend_chart(d: &mut Doc, title: &str, points: &[(String, u32)], unit: &str) {
    let (x0, cw) = (d.left(), d.content_width());
    let h = 120.0;
    d.ensure(h + 26.0);
    subheading(d, title);
    let top = crate::report::chart_top(points, unit);
    d.y -= h;
    let (left, right, bottom, top_y) = (x0 + 30.0, x0 + cw - 8.0, d.y + 16.0, d.y + h - 6.0);
    let ceil = top_y;
    let yv = |v: u32| bottom + (ceil - bottom) * v.min(top) as f32 / top as f32;
    for g in [0u32, top / 2, top] {
        d.line(left, yv(g), right, yv(g), 0.4, LINE);
        d.text_right(left - 5.0, yv(g) - 2.5, 7.0, MUTED, false, &format!("{g}{unit}"));
    }
    let n = points.len().max(2) as f32;
    let xv = |i: usize| left + (right - left) * i as f32 / (n - 1.0);
    let pts: Vec<(f32, f32)> = points.iter().enumerate().map(|(i, (_, v))| (xv(i), yv(*v))).collect();
    let mut area = vec![(xv(0), yv(0))];
    area.extend(pts.iter().cloned());
    area.push((xv(points.len() - 1), yv(0)));
    d.polygon(&area, Rgb(226, 244, 240));
    d.polyline(&pts, 1.8, TEAL);
    let step = (points.len() / 6).max(1);
    for (i, ((label, _), (x, y))) in points.iter().zip(&pts).enumerate() {
        if points.len() <= 40 {
            d.circle(*x, *y, 2.6, TEAL);
            d.circle(*x, *y, 1.3, WHITE);
        }
        if i % step == 0 || i == points.len() - 1 {
            let w = pdf::width(label, 7.0);
            d.text(x - w / 2.0, bottom - 11.0, 7.0, MUTED, false, label);
        }
    }
}

fn header(d: &mut Doc, p: &Project, title: &str, today: &str, prepared_by: &str) {
    let (x0, cw) = (d.left(), d.content_width());
    let band = 86.0;
    d.rect(0.0, pdf::PAGE_H - band, pdf::PAGE_W, band, NAVY);
    // The app's magnifier logo.
    let (lx, ly) = (x0 + 18.0, pdf::PAGE_H - band / 2.0);
    d.circle(lx, ly, 18.0, TEAL);
    d.circle(lx + 2.0, ly + 2.0, 7.4, WHITE);
    d.circle(lx + 2.0, ly + 2.0, 4.8, TEAL);
    d.line(lx - 8.5, ly - 8.5, lx - 3.4, ly - 3.4, 3.0, WHITE);
    d.text(x0 + 48.0, ly + 4.0, 21.0, WHITE, true, title);
    d.text(x0 + 48.0, ly - 14.0, 9.5, Rgb(184, 188, 214), false, &format!("{}  ·  {}  ·  {}", p.name, p.domain, today));
    if !prepared_by.is_empty() {
        d.text_right(x0 + cw, ly + 4.0, 9.5, Rgb(184, 188, 214), false, &format!("Prepared by {prepared_by}"));
    }
    d.y = pdf::PAGE_H - band - 18.0;
    if p.sample {
        d.round_rect(x0, d.y - 22.0, cw, 22.0, 6.0, Some(Rgb(255, 244, 230)), Some(Rgb(245, 200, 150)));
        d.text(x0 + 10.0, d.y - 14.5, 9.0, MID, false, "This is the demo project: its figures are made up.");
        d.y -= 30.0;
    }
}

fn summary_tiles(d: &mut Doc, p: &Project, t: &TrackSummary) {
    let (x0, cw) = (d.left(), d.content_width());
    let live = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).count();
    let lost = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Lost | LinkStatus::PageError)).count();
    let mut domains: Vec<String> = p.backlinks.iter().filter(|b| matches!(b.status, LinkStatus::Live | LinkStatus::NoFollow)).map(|b| b.referring_domain()).collect();
    domains.sort();
    domains.dedup();
    let tiles: Vec<(&str, String, Rgb, String)> = vec![
        match &p.last_audit {
            Some(a) => ("Site health", format!("{}%", a.health), health_rgb(a.health), format!("{} pages checked on {}", a.pages.len(), a.date)),
            None => ("Site health", "–".into(), INK, "No audit yet".into()),
        },
        ("Visibility", format!("{:.1}%", t.visibility), TEAL, format!("Est. traffic {} visits a month", thousands(t.traffic))),
        (
            "Tracked keywords",
            t.total.to_string(),
            INK,
            format!("Top 3: {} · Top 10: {} · Avg. position {}", t.top3, t.top10, if t.avg_pos > 0.0 { format!("{:.1}", t.avg_pos) } else { "–".into() }),
        ),
        ("Backlinks", p.backlinks.len().to_string(), INK, format!("{live} live · {lost} lost · {} referring domains", domains.len())),
    ];
    let gap = 10.0;
    let tw = (cw - gap * 3.0) / 4.0;
    let th = 74.0;
    d.ensure(th + 10.0);
    let top = d.y;
    for (i, (label, value, color, small)) in tiles.iter().enumerate() {
        let x = x0 + i as f32 * (tw + gap);
        d.round_rect(x, top - th, tw, th, 8.0, Some(WHITE), Some(LINE));
        d.text(x + 10.0, top - 16.0, 8.0, MUTED, false, label);
        d.text(x + 10.0, top - 40.0, 20.0, *color, true, value);
        let mut y = top - 54.0;
        for l in pdf::wrap(small, 7.0, tw - 20.0).iter().take(2) {
            d.text(x + 10.0, y, 7.0, MUTED, false, l);
            y -= 9.0;
        }
    }
    d.y = top - th - 4.0;
}

fn search_data(d: &mut Doc, p: &Project) {
    section(d, "Google Search performance");
    let Some(g) = p.search.as_ref().filter(|g| !g.is_empty()) else {
        note(d, "No Google Search Console data has been brought in for this project yet.");
        return;
    };
    let t = g.totals();
    let period = g.period_label();
    note(
        d,
        &format!(
            "From Google Search Console{}: {} clicks from {} impressions, a {:.1}% click rate and an average position of {:.1}.",
            if period.is_empty() { String::new() } else { format!(" for {period}") },
            thousands(t.clicks as f32),
            thousands(t.impressions as f32),
            t.ctr * 100.0,
            t.position
        ),
    );
    if g.dates.len() > 1 {
        trend_chart(d, "Clicks per day", &g.clicks_by_day(), "");
    }
    let num = |v: u32| cell(thousands(v as f32));
    let wins = g.quick_wins();
    if !wins.is_empty() {
        subheading(d, "Quick wins: searches close to the top three");
        let cols = [
            Col { title: "Search", w: 0.46, right: false },
            Col { title: "Position", w: 0.12, right: true },
            Col { title: "Shown", w: 0.14, right: true },
            Col { title: "Clicks", w: 0.12, right: true },
            Col { title: "Possible extra", w: 0.16, right: true },
        ];
        let rows = wins
            .iter()
            .take(10)
            .map(|o| vec![cell(&o.row.key), cell(format!("{:.1}", o.row.position)), num(o.row.impressions), num(o.row.clicks), colored(format!("+{}", thousands(o.extra_clicks as f32)), GOOD)])
            .collect();
        table(d, &cols, rows);
    }
    let cols = [
        Col { title: "Search", w: 0.46, right: false },
        Col { title: "Clicks", w: 0.13, right: true },
        Col { title: "Shown", w: 0.15, right: true },
        Col { title: "Click rate", w: 0.13, right: true },
        Col { title: "Position", w: 0.13, right: true },
    ];
    let row = |r: &crate::search::Row, key: String| vec![cell(key), num(r.clicks), num(r.impressions), cell(format!("{:.1}%", r.ctr * 100.0)), cell(format!("{:.1}", r.position))];
    if !g.queries.is_empty() {
        subheading(d, "Top searches");
        table(d, &cols, g.queries.iter().take(15).map(|r| row(r, r.key.clone())).collect());
    }
    if !g.pages.is_empty() {
        subheading(d, "Top pages");
        let cols = [Col { title: "Page", ..cols[0] }, cols[1], cols[2], cols[3], cols[4]];
        table(d, &cols, g.pages.iter().take(10).map(|r| row(r, r.key.clone())).collect());
    }
}

fn analytics_data(d: &mut Doc, p: &Project) {
    let Some(a) = p.analytics.as_ref().filter(|a| !a.is_empty()) else { return };
    section(d, "Website visits (Google Analytics)");
    let t = a.totals();
    let period = a.period_label();
    let organic = a.organic_sessions().map(|o| format!(" Organic Search brought {:.0}% of them.", o as f32 / t.sessions.max(1) as f32 * 100.0)).unwrap_or_default();
    note(
        d,
        &format!(
            "{}{} sessions by about {} users, with {:.0}% engaged and {} key events{}.{organic}",
            if period.is_empty() { String::new() } else { format!("{period}: ") },
            thousands(t.sessions as f32),
            thousands(t.users as f32),
            t.engagement * 100.0,
            thousands(t.conversions as f32),
            if t.revenue > 0.0 { format!(" worth {}", crate::sources::money_number(t.revenue)) } else { String::new() }
        ),
    );
    if a.days.len() > 1 {
        trend_chart(d, "Sessions per day", &a.sessions_by_day(), "");
    }
    let cols = [
        Col { title: "Channel", w: 0.40, right: false },
        Col { title: "Sessions", w: 0.15, right: true },
        Col { title: "Users", w: 0.15, right: true },
        Col { title: "Engagement", w: 0.15, right: true },
        Col { title: "Key events", w: 0.15, right: true },
    ];
    let row = |r: &crate::sources::GaRow| vec![cell(&r.key), cell(thousands(r.sessions as f32)), cell(thousands(r.users as f32)), cell(format!("{:.0}%", r.engagement * 100.0)), cell(format!("{:.0}", r.conversions))];
    if !a.channels.is_empty() {
        subheading(d, "Where visits come from");
        table(d, &cols, a.channels.iter().take(10).map(row).collect());
    }
    if !a.pages.is_empty() {
        subheading(d, "Top landing pages");
        let cols = [Col { title: "Page", ..cols[0] }, cols[1], cols[2], cols[3], cols[4]];
        table(d, &cols, a.pages.iter().take(10).map(row).collect());
    }
}

fn ads_data(d: &mut Doc, p: &Project) {
    let Some(a) = p.ads.as_ref().filter(|a| !a.is_empty()) else { return };
    section(d, "Paid search (Google Ads)");
    let t = a.totals();
    let period = a.period_label();
    note(
        d,
        &format!(
            "{}{} spent for {} clicks ({} each) and {:.0} conversions{}.",
            if period.is_empty() { String::new() } else { format!("{period}: ") },
            a.money(t.cost),
            thousands(t.clicks as f32),
            a.money(t.cpc()),
            t.conversions,
            t.cost_per_conversion().map(|c| format!(" at {} each", a.money(c))).unwrap_or_default()
        ),
    );
    if a.days.len() > 1 {
        trend_chart(d, "Paid clicks per day", &a.clicks_by_day(), "");
    }
    let cols = [
        Col { title: "Campaign", w: 0.36, right: false },
        Col { title: "Clicks", w: 0.12, right: true },
        Col { title: "Impressions", w: 0.14, right: true },
        Col { title: "Cost", w: 0.14, right: true },
        Col { title: "Conversions", w: 0.12, right: true },
        Col { title: "Cost / conv.", w: 0.12, right: true },
    ];
    let row = |r: &crate::sources::AdsRow| {
        vec![
            cell(&r.key),
            cell(thousands(r.clicks as f32)),
            cell(thousands(r.impressions as f32)),
            cell(a.money(r.cost)),
            cell(format!("{:.1}", r.conversions)),
            cell(if r.conversions > 0.0 { a.money(r.cost / r.conversions) } else { "–".into() }),
        ]
    };
    if !a.campaigns.is_empty() {
        subheading(d, "Campaigns");
        table(d, &cols, a.campaigns.iter().take(12).map(row).collect());
    }
    if !a.keywords.is_empty() {
        subheading(d, "Top keywords");
        let cols = [Col { title: "Keyword", ..cols[0] }, cols[1], cols[2], cols[3], cols[4], cols[5]];
        table(d, &cols, a.keywords.iter().take(12).map(row).collect());
    }
}

fn audit(d: &mut Doc, p: &Project) {
    section(d, "Site audit");
    let Some(a) = &p.last_audit else {
        note(d, "No audit has been run for this project yet.");
        return;
    };
    let (x0, cw) = (d.left(), d.content_width());
    let summary = format!(
        "Checked {} pages from {} on {}: {} errors, {} warnings and {} notices. Average response {} ms. robots.txt {}; sitemap.xml {}.",
        a.pages.len(),
        a.start_url,
        a.date,
        a.count(Severity::Error),
        a.count(Severity::Warning),
        a.count(Severity::Notice),
        a.avg_load_ms(),
        if a.robots_txt { "found" } else { "missing" },
        if a.sitemap_xml { "found" } else { "missing" }
    );
    d.paragraph(&summary, 9.2, INK, x0, cw);
    if p.audit_history.len() > 1 {
        trend_chart(d, "Site health over time", &p.audit_history, "%");
    }
    let groups = a.grouped();
    if groups.is_empty() {
        note(d, "No issues found.");
        return;
    }
    subheading(d, "Issues to fix, most important first");
    let cols = [
        Col { title: "Type", w: 0.10, right: false },
        Col { title: "Issue and example pages", w: 0.44, right: false },
        Col { title: "Pages", w: 0.08, right: true },
        Col { title: "How to fix", w: 0.38, right: false },
    ];
    let rows = groups
        .iter()
        .map(|(kind, pages)| {
            let sev = kind.severity();
            let col = match sev {
                Severity::Error => BAD,
                Severity::Warning => MID,
                Severity::Notice => MUTED,
            };
            let ex: Vec<String> = pages.iter().take(2).filter_map(|i| a.pages.get(*i)).map(|pg| pg.url.clone()).collect();
            vec![
                colored(sev.label(), col),
                Cell { text: kind.title().into(), color: INK, bold: true, sub: ex.join("\n") },
                cell(pages.len().to_string()),
                cell(kind.advice()),
            ]
        })
        .collect();
    table(d, &cols, rows);
}

fn rankings(d: &mut Doc, p: &Project) {
    section(d, "Keyword rankings");
    if p.keywords.is_empty() {
        note(d, "No keywords are being tracked yet.");
        return;
    }
    let mut ks: Vec<_> = p.keywords.iter().collect();
    ks.sort_by_key(|k| (k.current().unwrap_or(999), k.keyword.clone()));
    let cols = [
        Col { title: "Keyword", w: 0.33, right: false },
        Col { title: "Position", w: 0.11, right: true },
        Col { title: "Change", w: 0.12, right: true },
        Col { title: "Searches / month", w: 0.15, right: true },
        Col { title: "Page", w: 0.29, right: false },
    ];
    let rows = ks
        .iter()
        .map(|k| {
            let ch = match (k.current(), k.previous()) {
                (Some(c), Some(pr)) if c < pr => colored(format!("up {}", pr - c), GOOD),
                (Some(c), Some(pr)) if c > pr => colored(format!("down {}", c - pr), BAD),
                (Some(_), None) if k.history.len() > 1 => colored("new", GOOD),
                (None, Some(_)) => colored("lost", BAD),
                _ => cell(""),
            };
            vec![
                cell(k.keyword.clone()),
                cell(k.current().map(|v| v.to_string()).unwrap_or_else(|| "–".into())),
                ch,
                cell(k.volume.map(|v| thousands(v as f32)).unwrap_or_else(|| "–".into())),
                colored(k.target_url.clone(), LINK),
            ]
        })
        .collect();
    table(d, &cols, rows);
    note(d, "Positions and search volumes are as entered in the app; \"–\" means not in the top 100, or not entered.");
}

fn backlinks(d: &mut Doc, p: &Project) {
    section(d, "Backlinks");
    if p.backlinks.is_empty() {
        note(d, "No backlinks are being monitored yet.");
        return;
    }
    let cols = [
        Col { title: "Linking page", w: 0.44, right: false },
        Col { title: "Anchor text", w: 0.24, right: false },
        Col { title: "Status", w: 0.16, right: false },
        Col { title: "Last checked", w: 0.16, right: false },
    ];
    let rows = p
        .backlinks
        .iter()
        .map(|b| {
            let col = match b.status {
                LinkStatus::Live | LinkStatus::NoFollow => GOOD,
                LinkStatus::Lost | LinkStatus::PageError => BAD,
                LinkStatus::Unchecked => MUTED,
            };
            vec![colored(b.source_url.clone(), LINK), cell(b.anchor.clone()), colored(b.status.label(), col), cell(b.last_checked.clone())]
        })
        .collect();
    table(d, &cols, rows);
}

fn competitors(d: &mut Doc, p: &Project) {
    section(d, "Competitors");
    if p.comparison.is_empty() {
        note(d, "No competitor comparison has been run yet.");
        return;
    }
    note(d, &format!("Compared on {}, reading a sample of pages on each site.", p.comparison_date));
    let cols = [
        Col { title: "Site", w: 0.28, right: false },
        Col { title: "Pages", w: 0.10, right: true },
        Col { title: "Health", w: 0.11, right: true },
        Col { title: "Errors", w: 0.11, right: true },
        Col { title: "Warnings", w: 0.12, right: true },
        Col { title: "Avg. words", w: 0.13, right: true },
        Col { title: "Response", w: 0.15, right: true },
    ];
    let rows = p
        .comparison
        .iter()
        .map(|(site, r)| {
            let me = site.trim_start_matches("www.") == p.domain.trim_start_matches("www.");
            let name = Cell { text: if me { format!("{site} (you)") } else { site.clone() }, color: INK, bold: me, sub: String::new() };
            if let Some(problem) = r.site_problem() {
                return vec![Cell { sub: format!("Couldn't be compared: {problem}"), ..name }, cell(""), cell(""), cell(""), cell(""), cell(""), cell("")];
            }
            let ok: Vec<_> = r.pages.iter().filter(|pg| pg.is_html && (200..400).contains(&pg.status)).collect();
            let words = ok.iter().map(|pg| pg.word_count).sum::<usize>() as f32 / ok.len().max(1) as f32;
            vec![
                name,
                cell(r.pages.len().to_string()),
                colored(format!("{}%", r.health), health_rgb(r.health)),
                cell(r.count(Severity::Error).to_string()),
                cell(r.count(Severity::Warning).to_string()),
                cell(thousands(words)),
                cell(format!("{} ms", r.avg_load_ms())),
            ]
        })
        .collect();
    table(d, &cols, rows);
}

fn writing(d: &mut Doc, p: &Project) {
    let w = crate::writing::analyze(&p.draft);
    section(d, "Content draft");
    let (x0, cw) = (d.left(), d.content_width());
    d.paragraph(
        &format!(
            "\"{}\" for the keyword \"{}\": content score {}%, {} words, readability {:.0} ({}).",
            p.draft.title,
            p.draft.keyword,
            w.score,
            w.words,
            w.readability,
            crate::writing::readability_label(w.readability)
        ),
        9.2,
        INK,
        x0,
        cw,
    );
    let todo: Vec<_> = w.checks.iter().filter(|c| c.level != crate::writing::Level::Good).collect();
    if !todo.is_empty() {
        subheading(d, "To improve");
    }
    for c in todo {
        let col = if c.level == crate::writing::Level::Problem { BAD } else { MID };
        d.ensure(14.0);
        let y = d.y;
        d.circle(x0 + 4.0, y - 9.5, 2.4, col);
        d.paragraph(&c.text, 9.0, INK, x0 + 12.0, cw - 12.0);
    }
}

fn checked_pages(d: &mut Doc, p: &Project) {
    let Some(a) = &p.last_audit else { return };
    section(d, "Checked pages");
    let cols = [
        Col { title: "Address", w: 0.64, right: false },
        Col { title: "Status", w: 0.12, right: true },
        Col { title: "Words", w: 0.12, right: true },
        Col { title: "Issues", w: 0.12, right: true },
    ];
    let rows = a
        .pages
        .iter()
        .map(|pg| {
            let bad = pg.status >= 400 || pg.status == 0;
            vec![
                colored(pg.url.clone(), LINK),
                colored(if pg.status == 0 { "error".to_string() } else { pg.status.to_string() }, if bad { BAD } else { INK }),
                cell(pg.word_count.to_string()),
                cell(pg.issues.len().to_string()),
            ]
        })
        .collect();
    table(d, &cols, rows);
}

pub fn build_pdf(p: &Project, t: &TrackSummary, today: &str, opts: &ReportSettings) -> Vec<u8> {
    let title = if opts.title.trim().is_empty() { "SEO report" } else { opts.title.trim() };
    let mut d = Doc::new(&format!("{title} — {}", p.domain));
    header(&mut d, p, title, today, opts.prepared_by.trim());
    if opts.summary {
        summary_tiles(&mut d, p, t);
    }
    if opts.search && p.search.as_ref().is_some_and(|g| !g.is_empty()) {
        search_data(&mut d, p);
    }
    if opts.analytics {
        analytics_data(&mut d, p);
    }
    if opts.ads {
        ads_data(&mut d, p);
    }
    if opts.audit {
        audit(&mut d, p);
    }
    if opts.rankings {
        rankings(&mut d, p);
    }
    if opts.backlinks {
        backlinks(&mut d, p);
    }
    if opts.competitors {
        competitors(&mut d, p);
    }
    if opts.writing && !p.draft.body.trim().is_empty() {
        writing(&mut d, p);
    }
    if opts.audit_pages {
        checked_pages(&mut d, p);
    }
    d.y -= 8.0;
    note(
        &mut d,
        "Site audits, backlink checks and competitor figures were measured directly from the websites. Google Search figures come from the site's own Search Console export. Search volumes and tracked positions are as entered in the app; visibility and traffic are estimates based on them.",
    );
    d.finish(&format!("{title}  ·  {}  ·  {today}", p.domain))
}

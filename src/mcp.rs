//! Model Context Protocol (MCP) server over stdio (`seo-studio --mcp`).
//! Exposes every section of SEO Studio as an MCP tool and every section's standalone
//! SKILL.md as an MCP resource so AI clients (Claude, Antigravity, Cursor, etc.) can
//! inspect projects, run audits, scrape audiences, pull DataForSEO, draft ads/social
//! posts and export reports directly.

use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::Path;

use crate::{adplan, app, audience, audit, dataforseo, display, keywords, local, logs, mentions, model, report, report_pdf, skills, social, strategy, writing};

/// Runs the stdio JSON-RPC 2.0 MCP loop until EOF.
pub fn run_stdio() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({"jsonrpc": "2.0", "id": Value::Null, "error": {"code": -32700, "message": format!("Invalid JSON: {e}")}});
                let _ = writeln!(out, "{err}");
                let _ = out.flush();
                continue;
            }
        };
        if let Some(resp) = handle_request(&req) {
            let _ = writeln!(out, "{resp}");
            let _ = out.flush();
        }
    }
}

/// Processes one JSON-RPC 2.0 request. Returns `None` for notifications (no `id`).
pub fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req["method"].as_str().unwrap_or("");
    // Notifications have no id and expect no reply.
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id = id.unwrap();
    let params = &req["params"];
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {},
                "resources": {}
            },
            "serverInfo": {
                "name": "seo-studio",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "SEO Studio MCP server. Call skills_list or read seo-studio://skills/<id> to load any section's workflow, or call the section tools directly."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools_schema() })),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or("");
            let args = &params["arguments"];
            match call_tool(name, args) {
                Ok(data) => Ok(json!({
                    "content": [{ "type": "text", "text": serde_json::to_string_pretty(&data).unwrap_or_else(|_| data.to_string()) }],
                    "structuredContent": data,
                    "isError": false
                })),
                Err(msg) => Ok(json!({
                    "content": [{ "type": "text", "text": msg }],
                    "isError": true
                })),
            }
        }
        "resources/list" => Ok(json!({ "resources": resources_list() })),
        "resources/read" => {
            let uri = params["uri"].as_str().unwrap_or("");
            read_resource(uri).map(|(mime, text)| {
                json!({
                    "contents": [{
                        "uri": uri,
                        "mimeType": mime,
                        "text": text
                    }]
                })
            })
        }
        other => Err((-32601, format!("Unknown method: {other}"))),
    };
    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } }),
    })
}

fn tool_def(name: &str, description: &str, props: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": props,
            "required": required
        }
    })
}

pub fn tools_schema() -> Vec<Value> {
    vec![
        tool_def("skills_list", "List all 18 SEO Studio section skills, what each section can do, and which MCP tools it uses.", json!({
            "skill": { "type": "string", "description": "Optional skill id or section name to return the full SKILL.md markdown." }
        }), &[]),
        tool_def("projects_list", "List all saved SEO Studio projects, active selection and key summary stats.", json!({}), &[]),
        tool_def("dashboard_overview", "Get a project's full dashboard overview: site health, visibility, unread alerts, tracked keywords, backlinks, Google data and social posts due.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or 0-based index (defaults to the active project)." }
        }), &[]),
        tool_def("site_audit_run", "Run a live technical SEO crawl on a website URL (health score, robots.txt, sitemap, grouped errors/warnings/notices).", json!({
            "url": { "type": "string", "description": "Website address or domain to crawl (e.g. https://example.com)." },
            "max_pages": { "type": "integer", "description": "Maximum pages to crawl (1..50, default 15)." }
        }), &["url"]),
        tool_def("onpage_check", "Check a single live web page URL against a target keyword (score, title, meta, H1, word count, keyword placement and fixes).", json!({
            "url": { "type": "string", "description": "Web page URL to check." },
            "keyword": { "type": "string", "description": "Target keyword or search phrase." }
        }), &["url", "keyword"]),
        tool_def("log_file_analyze", "Parse an Apache/Nginx Combined or IIS W3C server access log file for Googlebot visits, crawl errors and top paths.", json!({
            "file_path": { "type": "string", "description": "Absolute path to the server access log file." }
        }), &["file_path"]),
        tool_def("keyword_research", "Fetch live autocomplete keyword ideas for a seed topic with intent, popularity and difficulty.", json!({
            "seed": { "type": "string", "description": "Seed keyword or topic (e.g. sourdough bread)." },
            "lang": { "type": "string", "description": "Two-letter language code (default en)." }
        }), &["seed"]),
        tool_def("keyword_strategy_show", "Group a project's keyword list into topic clusters, pillar topics and buying-intent priorities.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." }
        }), &[]),
        tool_def("position_tracking_show", "Show tracked keywords, current vs previous Google positions, top-3/top-10 counts and visibility.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." }
        }), &[]),
        tool_def("writing_score", "Score an article draft (or live URL, or the project's saved draft) for SEO, readability, word count, headings and checks.", json!({
            "keyword": { "type": "string", "description": "Target keyword." },
            "url": { "type": "string", "description": "Optional live page URL to fetch and score." },
            "title": { "type": "string", "description": "Optional draft page title." },
            "meta": { "type": "string", "description": "Optional draft meta description." },
            "body": { "type": "string", "description": "Optional draft article body." },
            "project": { "type": "string", "description": "Optional project when scoring its saved draft." }
        }), &[]),
        tool_def("backlinks_show", "List a project's backlinks, referring domains, live/lost counts and spam-risk flags.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." }
        }), &[]),
        tool_def("competitors_compare", "Show saved competitor crawl comparisons, or crawl a rival domain on demand to compare technical health and topics.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "domain": { "type": "string", "description": "Optional rival website to crawl right now (up to 10 pages)." }
        }), &[]),
        tool_def("local_seo_check", "Show a project's local business NAP/schema check, or run a live website check for NAP consistency and LocalBusiness schema.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "run_live": { "type": "boolean", "description": "When true, fetches the project's website now to verify NAP and schema." }
        }), &[]),
        tool_def("brand_mentions_search", "Return saved brand mentions, or run a live news/web feed search for a brand term and domain.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "term": { "type": "string", "description": "Optional brand term to search live right now." },
            "domain": { "type": "string", "description": "Optional domain to check whether mentions link to it." }
        }), &[]),
        tool_def("social_media_plan", "Inspect a project's social media calendar, due posts and checks, or draft a platform-checked post.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "action": { "type": "string", "enum": ["show", "draft", "week"], "description": "show (default), draft (one post), or week (5-post weekly plan)." },
            "platform": { "type": "string", "description": "For draft: Instagram, Facebook, LinkedIn, X, or GoogleBusiness." },
            "topic": { "type": "string", "description": "For draft: topic or offer to write about." }
        }), &[]),
        tool_def("ad_builder_plan", "Inspect a project's Google Search Ads plan & rule checks, or draft an ad group for a topic.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "action": { "type": "string", "enum": ["show", "suggest"], "description": "show (default) or suggest (drafts an ad group for topic)." },
            "topic": { "type": "string", "description": "For suggest: main keyword or topic." }
        }), &[]),
        tool_def("display_ads_plan", "Inspect a project's Responsive Display Ads plan, Ad Strength, rule checks & monthly budget forecast, suggest copy, or export the upload kit.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "action": { "type": "string", "enum": ["show", "suggest", "export"], "description": "show (default), suggest (draft copy), or export (write upload kit folder)." },
            "topic": { "type": "string", "description": "Optional topic when action is suggest." }
        }), &[]),
        tool_def("audience_analyze", "Analyse any website's audience using saved GA4/Search Console data, live website scraping (scrape: true), and/or live DataForSEO traffic, keywords & competitor overlap (use_dataforseo: true).", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "domain": { "type": "string", "description": "Optional website domain to scrape or look up in DataForSEO (defaults to the project's domain)." },
            "scrape": { "type": "boolean", "description": "When true, scrapes up to 10 pages on the target website for audience signals (no GA4 needed)." },
            "use_dataforseo": { "type": "boolean", "description": "When true, pulls live DataForSEO traffic, ranked keywords, intent and competitor overlap (requires DataForSEO configured under Connections)." }
        }), &[]),
        tool_def("report_export", "Export a branded HTML or PDF SEO client report for a project.", json!({
            "project": { "type": "string", "description": "Optional project domain, name or index." },
            "format": { "type": "string", "enum": ["pdf", "html"], "description": "Output format (default pdf)." },
            "output_path": { "type": "string", "description": "Optional absolute file path (defaults to Downloads)." }
        }), &[]),
    ]
}

fn resources_list() -> Vec<Value> {
    let mut res = vec![json!({
        "uri": "seo-studio://projects",
        "name": "SEO Studio projects",
        "description": "Summary of all projects saved in SEO Studio",
        "mimeType": "application/json"
    })];
    for s in &skills::ALL {
        res.push(json!({
            "uri": format!("seo-studio://skills/{}", s.id),
            "name": format!("Skill: {}", s.section),
            "description": s.description,
            "mimeType": "text/markdown"
        }));
    }
    res
}

fn read_resource(uri: &str) -> Result<(&'static str, String), (i64, String)> {
    if uri == "seo-studio://projects" {
        let data = call_tool("projects_list", &json!({})).map_err(|e| (-32000, e))?;
        return Ok(("application/json", serde_json::to_string_pretty(&data).unwrap_or_default()));
    }
    if let Some(id) = uri.strip_prefix("seo-studio://skills/") {
        if let Some(s) = skills::find(id) {
            return Ok(("text/markdown", skills::render_skill_md(s)));
        }
    }
    Err((-32002, format!("Resource not found: {uri}")))
}

fn pick_project<'a>(store: &'a model::Store, arg: Option<&str>) -> Result<&'a model::Project, String> {
    if store.projects.is_empty() {
        return Err("No projects found in SEO Studio.".into());
    }
    if let Some(q) = arg.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(i) = q.parse::<usize>() {
            if let Some(p) = store.projects.get(i) {
                return Ok(p);
            }
        }
        let low = q.to_lowercase();
        if let Some(p) = store
            .projects
            .iter()
            .find(|p| p.domain.to_lowercase().contains(&low) || p.name.to_lowercase().contains(&low))
        {
            return Ok(p);
        }
    }
    let idx = store.selected.min(store.projects.len() - 1);
    Ok(&store.projects[idx])
}

fn s_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    let store = model::Store::load();
    let ua = store.user_agent.clone();

    match name {
        "skills_list" => {
            if let Some(q) = s_arg(args, "skill") {
                let s = skills::find(q).ok_or_else(|| format!("Unknown skill: {q}"))?;
                return Ok(json!({
                    "id": s.id,
                    "section": s.section,
                    "group": s.group,
                    "mcp_tools": s.mcp_tools,
                    "markdown": skills::render_skill_md(s)
                }));
            }
            let list: Vec<Value> = skills::ALL
                .iter()
                .map(|s| {
                    json!({
                        "id": s.id,
                        "section": s.section,
                        "group": s.group,
                        "summary": s.summary,
                        "mcp_tools": s.mcp_tools,
                        "resource_uri": format!("seo-studio://skills/{}", s.id)
                    })
                })
                .collect();
            Ok(json!({ "count": list.len(), "skills": list }))
        }

        "projects_list" => {
            let items: Vec<Value> = store
                .projects
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    json!({
                        "index": i,
                        "selected": i == store.selected,
                        "name": p.name,
                        "domain": p.domain,
                        "sample": p.sample,
                        "site_health": p.last_audit.as_ref().map(|a| a.health),
                        "tracked_keywords": p.keywords.len(),
                        "backlinks": p.backlinks.len(),
                        "social_posts": p.social.posts.len(),
                        "personas": p.audience.personas.len()
                    })
                })
                .collect();
            Ok(json!({ "projects": items, "data_file": model::data_path().to_string_lossy() }))
        }

        "dashboard_overview" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let tr = app::track_summary(p);
            let today = model::today();
            let unread_alerts: Vec<Value> = p
                .alerts
                .iter()
                .filter(|a| !a.seen)
                .take(10)
                .map(|a| json!({ "date": a.date, "level": format!("{:?}", a.level), "text": a.text, "page": a.page }))
                .collect();
            Ok(json!({
                "project": p.name,
                "domain": p.domain,
                "sample": p.sample,
                "site_health": p.last_audit.as_ref().map(|a| json!({ "health": a.health, "pages": a.pages.len(), "date": a.date })),
                "tracking": { "visibility": tr.visibility, "delta": tr.visibility - tr.prev_visibility, "est_traffic": tr.traffic, "top3": tr.top3, "top10": tr.top10, "avg_pos": tr.avg_pos },
                "backlinks": p.backlinks.len(),
                "has_search_console": p.search.is_some(),
                "has_analytics": p.analytics.is_some(),
                "has_ads": p.ads.is_some(),
                "social_due_today": p.social.due_count(&today),
                "display_strength": p.display.strength(),
                "unread_alerts": unread_alerts
            }))
        }

        "site_audit_run" => {
            let raw = s_arg(args, "url").ok_or("Missing required argument: url")?;
            let max_pages = args["max_pages"].as_u64().unwrap_or(15).clamp(1, 50) as usize;
            let root = audit::normalize_start(raw).ok_or_else(|| format!("Invalid website address: {raw}"))?;
            let progress = std::sync::Arc::new(std::sync::Mutex::new(audit::CrawlProgress::default()));
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let rep = audit::run_crawl(root, max_pages, &ua, &progress, &cancel, &eframe::egui::Context::default(), 4);
            let issues: Vec<Value> = rep
                .grouped()
                .into_iter()
                .map(|(k, idxs)| {
                    json!({
                        "severity": k.severity().label(),
                        "title": k.title(),
                        "advice": k.advice(),
                        "affected_pages": idxs.len()
                    })
                })
                .collect();
            Ok(json!({
                "site": rep.start_url,
                "health": rep.health,
                "pages_crawled": rep.pages.len(),
                "robots_txt": rep.robots_txt,
                "sitemap_xml": rep.sitemap_xml,
                "issues": issues
            }))
        }

        "onpage_check" => {
            let url = s_arg(args, "url").ok_or("Missing required argument: url")?;
            let kw = s_arg(args, "keyword").ok_or("Missing required argument: keyword")?;
            let r = audit::onpage(url, kw, &ua)?;
            let checks: Vec<Value> = r
                .checks
                .iter()
                .map(|c| json!({ "passed": c.ok, "title": c.title, "detail": c.detail }))
                .collect();
            Ok(json!({
                "url": r.page.url,
                "keyword": r.keyword,
                "score": r.score,
                "status": r.page.status,
                "title": r.page.title,
                "meta": r.page.meta_desc,
                "h1": r.page.h1,
                "word_count": r.page.word_count,
                "occurrences": r.occurrences,
                "density": r.density,
                "checks": checks
            }))
        }

        "log_file_analyze" => {
            let fp = s_arg(args, "file_path").ok_or("Missing required argument: file_path")?;
            let rep = logs::read(Path::new(fp))?;
            let (ok, redir, err) = rep.status_split();
            let top_pages: Vec<Value> = rep
                .pages
                .iter()
                .take(15)
                .map(|p| json!({ "path": p.path, "hits": p.hits, "status": p.status, "last": p.last }))
                .collect();
            Ok(json!({
                "lines": rep.lines,
                "unreadable": rep.unreadable,
                "period": rep.period_label(),
                "googlebot_hits": rep.google_hits,
                "googlebot_mobile": rep.google_mobile,
                "human_hits": rep.human_hits,
                "status_split": { "ok": ok, "redirects": redir, "errors": err },
                "bots": rep.bots,
                "top_pages": top_pages
            }))
        }

        "keyword_research" => {
            let seed = s_arg(args, "seed").ok_or("Missing required argument: seed")?;
            let lang = s_arg(args, "lang").unwrap_or("en");
            let s = keywords::start_search(seed, lang, &ua, eframe::egui::Context::default());
            for _ in 0..100 {
                std::thread::sleep(std::time::Duration::from_millis(150));
                let mut st = s.state.lock().unwrap();
                if let Some(ideas) = st.ideas.take() {
                    let rows: Vec<Value> = ideas
                        .iter()
                        .take(30)
                        .map(|i| json!({ "keyword": i.keyword, "intent": i.intent.label(), "popularity": i.popularity, "difficulty": i.difficulty }))
                        .collect();
                    return Ok(json!({ "seed": seed, "source": st.source, "count": rows.len(), "ideas": rows }));
                }
            }
            Err("Keyword lookup timed out.".into())
        }

        "keyword_strategy_show" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let topics = strategy::topics(&p.keyword_list, &[]);
            let clusters: Vec<Value> = topics
                .iter()
                .map(|t| {
                    json!({
                        "topic": t.name,
                        "pillar": t.pillar,
                        "intent": t.intent.label(),
                        "demand": t.demand,
                        "keywords": t.keywords.iter().map(|k| &k.keyword).collect::<Vec<_>>()
                    })
                })
                .collect();
            Ok(json!({ "project": p.domain, "total_keywords": p.keyword_list.len(), "clusters": clusters }))
        }

        "position_tracking_show" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let tr = app::track_summary(p);
            let rows: Vec<Value> = p
                .keywords
                .iter()
                .map(|k| {
                    json!({
                        "keyword": k.keyword,
                        "current": k.current(),
                        "previous": k.previous(),
                        "volume": k.volume,
                        "target_url": k.target_url,
                        "tags": k.tags
                    })
                })
                .collect();
            Ok(json!({
                "project": p.domain,
                "visibility": tr.visibility,
                "delta": tr.visibility - tr.prev_visibility,
                "top3": tr.top3,
                "top10": tr.top10,
                "avg_pos": tr.avg_pos,
                "keywords": rows
            }))
        }

        "writing_score" => {
            let mut draft = if let Some(url) = s_arg(args, "url") {
                let f = audit::fetch(&audit::agent(&ua), url);
                let (title, meta, body) = writing::draft_from_html(&f.body);
                writing::Draft { title, meta, body, ..Default::default() }
            } else if s_arg(args, "body").is_some() || s_arg(args, "title").is_some() {
                writing::Draft {
                    title: s_arg(args, "title").unwrap_or("").into(),
                    meta: s_arg(args, "meta").unwrap_or("").into(),
                    body: s_arg(args, "body").unwrap_or("").into(),
                    ..Default::default()
                }
            } else {
                pick_project(&store, s_arg(args, "project"))?.draft.clone()
            };
            if let Some(kw) = s_arg(args, "keyword") {
                draft.keyword = kw.into();
            }
            let a = writing::analyze(&draft);
            let checks: Vec<Value> = a
                .checks
                .iter()
                .map(|c| {
                    let lvl = match c.level {
                        writing::Level::Good => "Good",
                        writing::Level::Improve => "Improve",
                        writing::Level::Problem => "Problem",
                    };
                    json!({ "level": lvl, "text": c.text })
                })
                .collect();
            Ok(json!({
                "keyword": draft.keyword,
                "title": draft.title,
                "score": a.score,
                "words": a.words,
                "headings": a.headings,
                "readability": a.readability,
                "checks": checks
            }))
        }

        "backlinks_show" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let rows: Vec<Value> = p
                .backlinks
                .iter()
                .map(|b| {
                    let (score, reasons) = b.risk(&p.backlinks, &p.domain);
                    json!({
                        "source_url": b.source_url,
                        "domain": b.referring_domain(),
                        "anchor": b.anchor,
                        "status": b.status.label(),
                        "spam_risk": score,
                        "risk_label": model::risk_label(score),
                        "risk_reasons": reasons
                    })
                })
                .collect();
            Ok(json!({ "project": p.domain, "total": rows.len(), "backlinks": rows }))
        }

        "competitors_compare" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            if let Some(rival) = s_arg(args, "domain") {
                let root = audit::normalize_start(rival).ok_or_else(|| format!("Invalid domain: {rival}"))?;
                let progress = std::sync::Arc::new(std::sync::Mutex::new(audit::CrawlProgress::default()));
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let rep = audit::run_crawl(root, 10, &ua, &progress, &cancel, &eframe::egui::Context::default(), 4);
                let mut terms: Vec<(String, usize)> = audit::topic_terms(&rep.pages).into_iter().collect();
                terms.sort_by(|a, b| b.1.cmp(&a.1));
                return Ok(json!({
                    "domain": rival,
                    "health": rep.health,
                    "pages_crawled": rep.pages.len(),
                    "top_topics": terms.into_iter().take(15).map(|(w, _)| w).collect::<Vec<_>>()
                }));
            }
            let saved: Vec<Value> = p
                .comparison
                .iter()
                .map(|(dom, rep)| json!({ "domain": dom, "health": rep.health, "pages": rep.pages.len(), "date": rep.date }))
                .collect();
            Ok(json!({ "project": p.domain, "competitors": p.competitors, "saved_comparison": saved }))
        }

        "local_seo_check" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            if args["run_live"].as_bool().unwrap_or(false) {
                let slot = local::start(p.domain.clone(), p.business.clone(), ua, eframe::egui::Context::default());
                for _ in 0..120 {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    if let Some(check) = slot.lock().unwrap().take() {
                        return Ok(serde_json::to_value(check).map_err(|e| e.to_string())?);
                    }
                }
                return Err("Local SEO check timed out.".into());
            }
            Ok(json!({
                "project": p.domain,
                "business": p.business,
                "recommended_jsonld": local::markup(&p.business, &p.domain)
            }))
        }

        "brand_mentions_search" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            if let Some(term) = s_arg(args, "term") {
                let dom = s_arg(args, "domain").unwrap_or(&p.domain).to_string();
                let run = mentions::start(vec![term.into()], vec![], dom, vec![], "en".into(), ua, eframe::egui::Context::default());
                for _ in 0..120 {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    if let Some(res) = run.state.lock().unwrap().result.take() {
                        let (found, notes) = res?;
                        let rows: Vec<Value> = found
                            .iter()
                            .take(20)
                            .map(|m| json!({ "date": m.date, "source": m.source, "title": m.title, "url": m.source_url, "tone": format!("{:?}", m.tone), "linked": format!("{:?}", m.linked) }))
                            .collect();
                        return Ok(json!({ "term": term, "count": rows.len(), "notes": notes, "mentions": rows }));
                    }
                }
                return Err("Brand mention search timed out.".into());
            }
            let rows: Vec<Value> = p
                .brand
                .mentions
                .iter()
                .take(25)
                .map(|m| json!({ "date": m.date, "source": m.source, "title": m.title, "url": m.source_url, "tone": format!("{:?}", m.tone), "linked": format!("{:?}", m.linked) }))
                .collect();
            Ok(json!({ "project": p.domain, "terms": p.brand.terms, "count": rows.len(), "mentions": rows }))
        }

        "social_media_plan" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let today = model::today();
            let action = s_arg(args, "action").unwrap_or("show");
            let business = if !p.business.name.trim().is_empty() { p.business.name.as_str() } else { p.name.as_str() };
            let url = format!("https://{}/", p.domain);
            match action {
                "draft" => {
                    let plat = match s_arg(args, "platform").unwrap_or("Instagram").to_lowercase().as_str() {
                        "facebook" | "fb" => social::Platform::Facebook,
                        "linkedin" | "in" => social::Platform::LinkedIn,
                        "x" | "twitter" => social::Platform::X,
                        "googlebusiness" | "google" | "gbp" => social::Platform::GoogleBusiness,
                        _ => social::Platform::Instagram,
                    };
                    let topic = s_arg(args, "topic").unwrap_or(business);
                    let (text, hashtags) = social::suggest_post(plat, business, topic, &p.business.city, &url);
                    let post = social::SocialPost { platform: plat, topic: topic.into(), text, hashtags, link: url, ..Default::default() };
                    Ok(json!({
                        "platform": plat.label(),
                        "full_text": post.full_text(),
                        "char_count": post.char_count(),
                        "limit": plat.limit(),
                        "problems": post.problems(&today)
                    }))
                }
                "week" => {
                    let topics: Vec<String> = p.keywords.iter().map(|k| k.keyword.clone()).collect();
                    let week = social::suggest_week(business, &topics, &p.business.city, &url, &today, "");
                    Ok(json!({ "posts": week }))
                }
                _ => Ok(json!({
                    "project": p.domain,
                    "handle": p.social.handle,
                    "weekly_goal": p.social.weekly_goal,
                    "planned_this_week": p.social.planned_this_week(&today),
                    "due_today": p.social.due_count(&today),
                    "posts": p.social.posts
                })),
            }
        }

        "ad_builder_plan" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let business = if !p.business.name.trim().is_empty() { p.business.name.as_str() } else { p.name.as_str() };
            if s_arg(args, "action") == Some("suggest") {
                let topic = s_arg(args, "topic").unwrap_or(business);
                let g = adplan::group_for(topic, topic, &[topic.to_string()], business, &p.business.city);
                return Ok(json!({
                    "ad_group": g.name,
                    "headlines": g.filled_headlines(),
                    "descriptions": g.filled_descriptions(),
                    "problems": g.problems()
                }));
            }
            let groups: Vec<Value> = p
                .ad_plan
                .groups
                .iter()
                .map(|g| {
                    json!({
                        "name": g.name,
                        "match_type": g.match_type.label(),
                        "keywords": g.keyword_list(),
                        "headlines": g.filled_headlines(),
                        "descriptions": g.filled_descriptions(),
                        "problems": g.problems()
                    })
                })
                .collect();
            Ok(json!({
                "project": p.domain,
                "campaign": p.ad_plan.campaign,
                "daily_budget": p.ad_plan.daily_budget,
                "negatives": p.ad_plan.negative_list(),
                "groups": groups
            }))
        }

        "display_ads_plan" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let action = s_arg(args, "action").unwrap_or("show");
            let business = if !p.business.name.trim().is_empty() { p.business.name.as_str() } else { p.name.as_str() };
            match action {
                "suggest" => {
                    let topic = s_arg(args, "topic").unwrap_or(business);
                    let (long, headlines, descriptions) = display::suggest(business, topic, &p.business.city);
                    Ok(json!({ "long_headline": long, "headlines": headlines, "descriptions": descriptions }))
                }
                "export" => {
                    let (dir, notes) = display::export_kit(&p.display, &p.domain)?;
                    Ok(json!({ "exported_dir": dir.to_string_lossy(), "notes": notes }))
                }
                _ => {
                    let est = display::budget_estimate(&p.display.daily_budget, p.ads.as_ref());
                    Ok(json!({
                        "project": p.domain,
                        "strength": p.display.strength(),
                        "problems": p.display.problems(),
                        "budget_estimate": est.map(|e| json!({
                            "currency": e.currency,
                            "monthly_spend": e.monthly_spend,
                            "clicks_low": e.clicks_low,
                            "clicks_high": e.clicks_high,
                            "views_low": e.views_low,
                            "views_high": e.views_high
                        })),
                        "plan": p.display
                    }))
                }
            }
        }

        "audience_analyze" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let target = s_arg(args, "domain").unwrap_or(&p.domain);
            let scraped = if args["scrape"].as_bool().unwrap_or(false) {
                Some(audience::scrape_website(target, &ua)?)
            } else {
                p.audience.scraped.clone()
            };
            let dfs_rep = if args["use_dataforseo"].as_bool().unwrap_or(false) {
                let cfg = dataforseo::DataForSeoSettings::load();
                Some(dataforseo::fetch_audience(&cfg, target)?)
            } else {
                p.audience.dataforseo.clone()
            };
            let summary = audience::analyze(p);
            Ok(json!({
                "target": target,
                "scraped_website": scraped,
                "dataforseo": dfs_rep,
                "ga4_summary": {
                    "has_ga": summary.has_ga,
                    "total_sessions": summary.total_sessions,
                    "top_age": summary.top_age,
                    "top_location": summary.top_location,
                    "mobile_share": summary.mobile_share,
                    "returning_share": summary.returning_share,
                    "top_channel": summary.top_channel
                },
                "buying_intent": summary.intents.iter().map(|i| json!({ "intent": i.intent.label(), "share": i.share, "count": i.count, "examples": i.examples })).collect::<Vec<_>>(),
                "personas": p.audience.personas
            }))
        }

        "report_export" => {
            let p = pick_project(&store, s_arg(args, "project"))?;
            let fmt = s_arg(args, "format").unwrap_or("pdf").to_lowercase();
            let ext = if fmt == "html" { "html" } else { "pdf" };
            let out_path = if let Some(custom) = s_arg(args, "output_path") {
                std::path::PathBuf::from(custom)
            } else {
                let base = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_else(|| std::path::PathBuf::from("."));
                base.join(format!("seo-report-{}-{}.{ext}", p.domain.replace(['/', ':', '.'], "-"), model::today()))
            };
            let (tr, today) = (app::track_summary(p), model::today());
            let bytes = if ext == "pdf" {
                report_pdf::build_pdf(p, &tr, &today, &store.report)
            } else {
                report::build_html(p, &tr, &today, &store.report).into_bytes()
            };
            std::fs::write(&out_path, bytes).map_err(|e| format!("Couldn't write report: {e}"))?;
            Ok(json!({ "project": p.domain, "format": ext, "path": out_path.to_string_lossy() }))
        }

        other => Err(format!("Unknown tool: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_mcp_protocol_and_tools() {
        let init = handle_request(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}})).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "seo-studio");
        assert!(handle_request(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());

        let tools = handle_request(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).unwrap();
        let list = tools["result"]["tools"].as_array().unwrap();
        assert_eq!(list.len(), 19);

        let res_list = handle_request(&json!({"jsonrpc": "2.0", "id": 3, "method": "resources/list"})).unwrap();
        assert_eq!(res_list["result"]["resources"].as_array().unwrap().len(), 19);

        let skill_read = handle_request(&json!({"jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": {"uri": "seo-studio://skills/seo-studio-audience-analysis"}})).unwrap();
        let md = skill_read["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(md.contains("audience_analyze"));

        let call = handle_request(&json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "skills_list", "arguments": {}}})).unwrap();
        assert_eq!(call["result"]["isError"], false);
        assert_eq!(call["result"]["structuredContent"]["count"], 18);

        let wr = handle_request(&json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "writing_score", "arguments": {"keyword": "sourdough bread", "title": "Sourdough Bread Guide", "meta": "Learn how to bake sourdough bread at home.", "body": "# Sourdough Bread\nSourdough bread is simple to bake at home with flour, water and salt."}}})).unwrap();
        assert_eq!(wr["result"]["isError"], false);
        assert!(wr["result"]["structuredContent"]["score"].as_u64().unwrap() > 0);
    }
}

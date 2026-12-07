//! Built-in Agent Skills: one standalone SKILL.md for every section of SEO Studio,
//! describing what that section can do and which MCP tools to call.

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug)]
pub struct SectionSkill {
    pub id: &'static str,
    pub section: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    pub summary: &'static str,
    pub mcp_tools: &'static [&'static str],
    pub capabilities: &'static [&'static str],
    pub workflow: &'static [&'static str],
}

pub const ALL: [SectionSkill; 18] = [
    SectionSkill {
        id: "seo-studio-dashboard",
        section: "Dashboard",
        group: "Overview",
        description: "Check an SEO project's overall health, search visibility, alerts, tracked rankings, backlinks and weekly priorities through the SEO Studio MCP server.",
        summary: "Gives a single-glance status check of any project, including recent automatic-check alerts and what changed.",
        mcp_tools: &["projects_list", "dashboard_overview"],
        capabilities: &[
            "List every project saved in SEO Studio and see which one is selected",
            "Read site health score, crawled page count, search visibility and estimated traffic",
            "Review unread automatic-check alerts (lost links, brand mentions, ranking jumps, audit changes)",
            "Spot due social media posts and priority next actions",
        ],
        workflow: &[
            "Call `projects_list` to find the project name or index.",
            "Call `dashboard_overview` with the project domain or index.",
            "Summarise health, visibility, unread alerts and the top 3 actions in plain English.",
        ],
    },
    SectionSkill {
        id: "seo-studio-google-data",
        section: "Google Data",
        group: "Overview",
        description: "Inspect connected or imported Google Search Console, Google Analytics 4 and Google Ads figures, quick-win queries and Looker Studio tables via SEO Studio MCP.",
        summary: "Reads real search clicks, impressions, quick-win keywords, GA4 sessions/conversions and Google Ads spend.",
        mcp_tools: &["dashboard_overview", "audience_analyze", "report_export"],
        capabilities: &[
            "Inspect Google Search Console clicks, impressions, CTR, average position and quick-win keywords sitting on positions 4–20",
            "Inspect Google Analytics 4 sessions, engagement rates, key events and top landing pages",
            "Inspect Google Ads clicks, cost, cost-per-click and conversions",
        ],
        workflow: &[
            "Call `dashboard_overview` to check which Google data sources are loaded for the project.",
            "Call `audience_analyze` to see top search queries, converting channels, devices and locations.",
            "Highlight quick wins where improving a page title or content can lift clicks quickly.",
        ],
    },
    SectionSkill {
        id: "seo-studio-audience-analysis",
        section: "Audience Analysis",
        group: "Overview",
        description: "Analyse any website's audience by scraping its pages, pulling live DataForSEO traffic/keywords/competitor overlap, combining GA4 demographics, and building buyer personas via SEO Studio MCP.",
        summary: "Uncovers who visits or buys from any website using website scraping, DataForSEO and GA4.",
        mcp_tools: &["audience_analyze"],
        capabilities: &[
            "Scrape up to 10 pages on any website (no GA4 needed) to detect audience type, tone, language, currencies, locations, active social profiles, calls to action and topics",
            "Pull live DataForSEO market intelligence (estimated organic/paid traffic, top audience keywords with real search volumes & intent, and competing domains with shared-keyword overlap)",
            "Combine GA4 age, gender, device, city, country and new-vs-returning conversion data when connected",
            "Read and build editable buyer personas grounded in real evidence",
        ],
        workflow: &[
            "Call `audience_analyze` with `domain` and `scrape: true` to inspect any website immediately.",
            "Pass `use_dataforseo: true` when DataForSEO is configured to pull real search volumes and competing domains.",
            "Translate the evidence into clear buyer personas, channel priorities and messaging angles.",
        ],
    },
    SectionSkill {
        id: "seo-studio-site-audit",
        section: "Site Audit",
        group: "Site Health",
        description: "Crawl a website for technical SEO issues (broken links, missing titles/meta/H1s, slow pages, robots.txt, sitemap, redirects) and compute a Site Health score via SEO Studio MCP.",
        summary: "Runs a live technical SEO crawl and groups every issue by severity.",
        mcp_tools: &["site_audit_run", "dashboard_overview"],
        capabilities: &[
            "Crawl any website URL (configurable page limit) without needing third-party credentials",
            "Check robots.txt, XML sitemap, HTTP status codes, titles, meta descriptions, headings, images and canonical tags",
            "Compute an overall Site Health percentage and group issues into Errors, Warnings and Notices",
        ],
        workflow: &[
            "Call `site_audit_run` with `url` (and optional `max_pages`, default 15).",
            "Group findings by Errors first, then Warnings, listing affected pages and plain-English fixes.",
        ],
    },
    SectionSkill {
        id: "seo-studio-onpage-checker",
        section: "On-Page Checker",
        group: "Site Health",
        description: "Audit a single web page against a target keyword for title, meta description, H1, word count, readability, internal links and concrete on-page SEO fixes via SEO Studio MCP.",
        summary: "Checks one specific URL for a target search phrase and gives exact fixes.",
        mcp_tools: &["onpage_check"],
        capabilities: &[
            "Fetch any live page URL and analyse its title tag, meta description, H1/H2 structure and body copy",
            "Verify whether the target keyword appears naturally in the title, heading, intro and body",
            "Return an on-page score and a prioritised checklist of exact improvements",
        ],
        workflow: &[
            "Call `onpage_check` with `url` and `keyword`.",
            "Present the current score, what already passes, and the exact title/meta/heading edits to make next.",
        ],
    },
    SectionSkill {
        id: "seo-studio-log-analyzer",
        section: "Log File Analyzer",
        group: "Site Health",
        description: "Parse a web server access log (Apache/Nginx Combined or IIS W3C) to inspect Googlebot visits, mobile vs desktop crawl share, status codes and wasted crawl budget via SEO Studio MCP.",
        summary: "Reads raw server access logs to show how Googlebot actually crawls a site.",
        mcp_tools: &["log_file_analyze"],
        capabilities: &[
            "Read Combined and W3C server access log files directly from disk",
            "Separate Googlebot (desktop & smartphone), Bingbot, AI crawlers and human visitors",
            "Highlight 404/5xx errors, redirect chains and most-crawled URLs",
        ],
        workflow: &[
            "Call `log_file_analyze` with the absolute `file_path` of the server log.",
            "Report Googlebot hit count, mobile share, error rate and any paths wasting crawl budget.",
        ],
    },
    SectionSkill {
        id: "seo-studio-keyword-research",
        section: "Keyword Research",
        group: "Keywords & Content",
        description: "Discover live keyword ideas from a seed topic with search intent, popularity, difficulty and saved Google Keyword Planner volumes via SEO Studio MCP.",
        summary: "Finds real search suggestions and classifies buyer vs informational intent.",
        mcp_tools: &["keyword_research"],
        capabilities: &[
            "Expand any seed topic into dozens of real search suggestions and question keywords",
            "Classify each keyword's intent (Transactional, Commercial, Informational, Navigational)",
            "Score relative popularity and difficulty, enriched with real Google volumes when saved",
        ],
        workflow: &[
            "Call `keyword_research` with `seed` (and optional `lang`, default `en`).",
            "Group the strongest opportunities by buying intent vs blog/guide ideas.",
        ],
    },
    SectionSkill {
        id: "seo-studio-keyword-strategy",
        section: "Keyword Strategy",
        group: "Keywords & Content",
        description: "Cluster a project's keyword list into pillar topics, sub-pages and content priorities via SEO Studio MCP.",
        summary: "Organises raw keywords into clear topic clusters and a page-by-page plan.",
        mcp_tools: &["keyword_strategy_show", "keyword_research"],
        capabilities: &[
            "Group saved keywords into cohesive topic clusters with a suggested pillar page",
            "Highlight buying-intent clusters vs informational support articles",
            "Surface total cluster demand and keyword counts",
        ],
        workflow: &[
            "Call `keyword_strategy_show` for the target project.",
            "Recommend which pillar page and supporting articles to build or optimise first.",
        ],
    },
    SectionSkill {
        id: "seo-studio-position-tracking",
        section: "Position Tracking",
        group: "Keywords & Content",
        description: "Review tracked keyword rankings, historical position changes, top-3/top-10 counts, estimated visibility and target landing pages via SEO Studio MCP.",
        summary: "Tracks how target keywords move up or down in Google over time.",
        mcp_tools: &["position_tracking_show"],
        capabilities: &[
            "List every tracked keyword with current position, previous position and change",
            "Report top-3, top-10, average position and overall search visibility",
            "Identify keywords close to page 1 (positions 11–20) for quick wins",
        ],
        workflow: &[
            "Call `position_tracking_show` for the project.",
            "Call out biggest winners, drops that need attention, and page-2 keywords close to breaking into the top 10.",
        ],
    },
    SectionSkill {
        id: "seo-studio-writing-helper",
        section: "Writing Helper",
        group: "Keywords & Content",
        description: "Score an article draft or live page URL for SEO, readability, word count, headings and target keyword coverage via SEO Studio MCP.",
        summary: "Evaluates content quality and gives concrete writing improvements.",
        mcp_tools: &["writing_score"],
        capabilities: &[
            "Score any pasted title, meta description and article body against a target keyword",
            "Fetch and score any live article URL directly",
            "Measure readability grade, word count, heading count and specific content checks",
        ],
        workflow: &[
            "Call `writing_score` with `keyword` and either `url` or `title`/`meta`/`body` (or omit to score the project's saved draft).",
            "Explain the score and list the highest-impact edits to lift it.",
        ],
    },
    SectionSkill {
        id: "seo-studio-backlink-monitor",
        section: "Backlink Monitor",
        group: "Links & Rivals",
        description: "Inspect a project's backlinks, live vs lost status, referring domains, anchor text and spam-risk scores via SEO Studio MCP.",
        summary: "Monitors links pointing to your site and flags toxic or lost links.",
        mcp_tools: &["backlinks_show"],
        capabilities: &[
            "List all tracked backlinks with Live, NoFollow, Lost or Page Error status",
            "Count unique referring domains and anchor text patterns",
            "Flag high spam-risk links with plain-English reasons",
        ],
        workflow: &[
            "Call `backlinks_show` for the project.",
            "Highlight any lost links worth reclaiming and any high-risk links to review or disavow.",
        ],
    },
    SectionSkill {
        id: "seo-studio-competitor-comparison",
        section: "Competitor Comparison",
        group: "Links & Rivals",
        description: "Compare a project's site against competitors' crawled sites for technical health, page counts, shared topics and content gaps via SEO Studio MCP.",
        summary: "Benchmarks your site head-to-head against rival domains.",
        mcp_tools: &["competitors_compare", "audience_analyze"],
        capabilities: &[
            "Review saved competitor crawl comparisons (health, page counts, issues)",
            "Crawl a competitor domain on demand to benchmark technical SEO and topics",
            "Combine with `audience_analyze` to view DataForSEO shared-keyword overlap",
        ],
        workflow: &[
            "Call `competitors_compare` for the project (optionally passing `domain` to crawl a rival now).",
            "Highlight where rivals beat you on health or topic coverage and where you lead.",
        ],
    },
    SectionSkill {
        id: "seo-studio-local-seo",
        section: "Local SEO",
        group: "Local & Brand",
        description: "Check a local business's Name/Address/Phone (NAP) consistency, opening hours and LocalBusiness schema on its website via SEO Studio MCP.",
        summary: "Verifies local search signals for Google Maps and local pack rankings.",
        mcp_tools: &["local_seo_check"],
        capabilities: &[
            "Inspect saved business details (name, phone, address, city, category, hours)",
            "Run a live check of the business website for NAP consistency, clickable phone/map links and LocalBusiness JSON-LD schema",
            "Surface clear local SEO fixes",
        ],
        workflow: &[
            "Call `local_seo_check` for the project (pass `run_live: true` to fetch and check the website now).",
            "List missing schema or NAP mismatches in plain language.",
        ],
    },
    SectionSkill {
        id: "seo-studio-brand-monitoring",
        section: "Brand Monitoring",
        group: "Local & Brand",
        description: "Search web and news feeds for brand mentions, analyse sentiment/tone and find unlinked mentions worth turning into backlinks via SEO Studio MCP.",
        summary: "Tracks where a brand is talked about online and spots link-building outreach targets.",
        mcp_tools: &["brand_mentions_search"],
        capabilities: &[
            "Read saved brand mentions with source, date, tone and link status",
            "Run a live search across news/web feeds for any brand name and domain",
            "Flag positive unlinked mentions as high-value backlink outreach opportunities",
        ],
        workflow: &[
            "Call `brand_mentions_search` for the project (or pass `term` and `domain` for a live search).",
            "Separate linked mentions, unlinked outreach opportunities and any negative mentions to address.",
        ],
    },
    SectionSkill {
        id: "seo-studio-social-media",
        section: "Social Media",
        group: "Local & Brand",
        description: "Inspect a project's social media content calendar, check due posts, or draft platform-checked posts for Instagram, Facebook, LinkedIn, X and Google Business Profile via SEO Studio MCP.",
        summary: "Plans, checks and drafts social media posts across five channels.",
        mcp_tools: &["social_media_plan"],
        capabilities: &[
            "List scheduled, draft and published posts with due-today counts and weekly goal progress",
            "Draft platform-tailored captions and hashtags for Instagram, Facebook, LinkedIn, X or Google Business Profile",
            "Check character limits, hashtag counts and scheduling issues",
        ],
        workflow: &[
            "Call `social_media_plan` with `action: \"show\"` to review the calendar, or `action: \"draft\"` with `platform` and `topic` to generate a ready post.",
            "Verify every post fits the platform's character and hashtag guidelines.",
        ],
    },
    SectionSkill {
        id: "seo-studio-ad-builder",
        section: "Ad Builder",
        group: "Advertising",
        description: "Review Google Search Ad groups, check headline/description rules, or generate responsive search ad copy for a topic via SEO Studio MCP.",
        summary: "Plans Google Search Ads within Google's character and policy rules.",
        mcp_tools: &["ad_builder_plan"],
        capabilities: &[
            "Inspect saved search ad groups, match types, headlines, descriptions and negative keywords",
            "Check every ad group against Google's 30-char headline, 90-char description and punctuation rules",
            "Draft a new responsive search ad group for any topic and business",
        ],
        workflow: &[
            "Call `ad_builder_plan` with `action: \"show\"` to inspect current ad groups or `action: \"suggest\"` with `topic` to draft one.",
            "Report any rule blockers and suggested negative keywords.",
        ],
    },
    SectionSkill {
        id: "seo-studio-display-ads",
        section: "Display Ads",
        group: "Advertising",
        description: "Inspect responsive Google Display Ads, check Ad Strength & image/text rules, estimate monthly budget & reach, suggest ad copy, or export the upload kit via SEO Studio MCP.",
        summary: "Plans Google Display campaigns, checks assets, forecasts reach and builds upload kits.",
        mcp_tools: &["display_ads_plan"],
        capabilities: &[
            "Inspect headlines, long headline, descriptions, brand colours, pictures and audience targeting",
            "Check Ad Strength (Incomplete / Average / Good / Excellent) and every Google rule",
            "Calculate rough monthly spend, click and view estimates from a daily budget",
            "Generate suggested display ad text or export the cropped upload kit folder",
        ],
        workflow: &[
            "Call `display_ads_plan` with `action: \"show\"`, `\"suggest\"` or `\"export\"`.",
            "Highlight Ad Strength, any missing assets and the monthly budget/reach forecast.",
        ],
    },
    SectionSkill {
        id: "seo-studio-reports",
        section: "Reports",
        group: "Reports",
        description: "Export a branded HTML or PDF SEO client report for any project via SEO Studio MCP.",
        summary: "Creates client-ready HTML and PDF reports combining audit, rankings, backlinks and Google data.",
        mcp_tools: &["report_export", "dashboard_overview"],
        capabilities: &[
            "Generate a complete client-ready HTML or PDF report from a project's latest data",
            "Include Executive Summary, Search Console, Analytics, Ads, Site Audit, Rankings, Backlinks and Competitors",
            "Save the finished report directly to a chosen output path",
        ],
        workflow: &[
            "Call `dashboard_overview` to confirm the project has fresh data.",
            "Call `report_export` with `format` (`pdf` or `html`) and optional `output_path`.",
            "Return the saved file path and a brief summary of what the report covers.",
        ],
    },
];

/// Renders a standalone `SKILL.md` file with YAML frontmatter for one section skill.
pub fn render_skill_md(s: &SectionSkill) -> String {
    let mut out = format!(
        "---\nname: {}\ndescription: {}\n---\n\n# SEO Studio — {}\n\n{}\n\n## MCP tools used\n\n",
        s.id, s.description, s.section, s.summary
    );
    for t in s.mcp_tools {
        out.push_str(&format!("- `{t}` (on the `seo-studio` MCP server)\n"));
    }
    out.push_str("\n## What this section can do\n\n");
    for c in s.capabilities {
        out.push_str(&format!("- {c}\n"));
    }
    out.push_str("\n## How to use it\n\n");
    for (i, step) in s.workflow.iter().enumerate() {
        out.push_str(&format!("{}. {step}\n", i + 1));
    }
    out.push_str(
        "\n## Setup\n\n\
         Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` \
         (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).\n",
    );
    out
}

/// Finds a skill by its id (e.g. `seo-studio-site-audit`) or section slug (e.g. `site-audit`).
pub fn find(name: &str) -> Option<&'static SectionSkill> {
    let q = name.trim().to_lowercase();
    ALL.iter().find(|s| {
        s.id == q
            || s.id.strip_prefix("seo-studio-") == Some(q.as_str())
            || s.section.to_lowercase() == q
    })
}

/// Writes every section's `<skill-id>/SKILL.md` into `dir` and returns the number of skills written.
pub fn export_skills_to(dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    for s in &ALL {
        let sub = dir.join(s.id);
        std::fs::create_dir_all(&sub).map_err(|e| format!("Couldn't create {}: {e}", sub.display()))?;
        std::fs::write(sub.join("SKILL.md"), render_skill_md(s))
            .map_err(|e| format!("Couldn't write {}/SKILL.md: {e}", s.id))?;
    }
    Ok(ALL.len())
}

/// Exports all section skills into a new folder in Downloads.
pub fn export_skills_downloads() -> Result<(PathBuf, usize), String> {
    let base = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("seo-studio-skills");
    let n = export_skills_to(&dir)?;
    Ok((dir, n))
}

/// Installs all section skills into `~/.agents/skills/` (the standard user skills directory).
pub fn install_user_skills() -> Result<(PathBuf, usize), String> {
    let home = dirs::home_dir().ok_or_else(|| "Couldn't find your home folder.".to_string())?;
    let dir = home.join(".agents").join("skills");
    let n = export_skills_to(&dir)?;
    Ok((dir, n))
}

/// Ready-to-paste `mcpServers` JSON config pointing to this executable with `--mcp`.
pub fn mcp_config_json() -> String {
    let exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "seo-studio".into());
    serde_json::to_string_pretty(&serde_json::json!({
        "mcpServers": {
            "seo-studio": {
                "command": exe,
                "args": ["--mcp"]
            }
        }
    }))
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_and_exports_all_section_skills() {
        assert_eq!(ALL.len(), 18);
        for s in &ALL {
            let md = render_skill_md(s);
            assert!(md.starts_with("---\nname: seo-studio-"), "{}", s.id);
            assert!(md.contains(&format!("description: {}", s.description)));
            assert!(!s.mcp_tools.is_empty());
        }
        assert_eq!(find("audience-analysis").map(|s| s.id), Some("seo-studio-audience-analysis"));
        assert!(mcp_config_json().contains("\"--mcp\""));

        let dir = std::env::temp_dir().join(format!("seo-studio-skills-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let n = export_skills_to(&dir).unwrap();
        assert_eq!(n, 18);
        assert!(dir.join("seo-studio-display-ads").join("SKILL.md").exists());
        assert!(dir.join("seo-studio-audience-analysis").join("SKILL.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

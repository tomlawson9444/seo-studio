# SEO Studio

A standalone desktop SEO & marketing suite built with Rust and `eframe`/`egui`. All project data and API credentials stay locally on your computer.

## Features

### Overview
- **Dashboard & Automatic Checks**: Site health, visibility, tracked keywords, backlinks, scheduled background checks, and change alerts.
- **Google Data**: Connect Google Search Console, Google Analytics 4, Google Ads, and Looker Studio (or drop exported CSV/ZIP downloads directly onto the window).
- **Audience Analysis**: Analyse any website's audience by scraping up to 10 pages (no GA4 needed), pulling live traffic, keywords, search intent, and competing domains from **DataForSEO**, combining GA4 demographics/devices/geography, building editable buyer personas, and exporting an Audience Brief CSV.

### Site Health
- **Site Audit**: Live technical crawler with Site Health score, robots.txt & XML sitemap checks, and issues grouped by severity.
- **On-Page Checker**: Single-page SEO check against a target keyword with concrete fixes.
- **Log File Analyzer**: Parses Apache/Nginx Combined and IIS W3C server logs for Googlebot hits, crawl errors, and top crawled paths.

### Keywords & Content
- **Keyword Research**: Live search suggestions with intent classification, popularity/difficulty scores, and real Google Keyword Planner search volumes.
- **Keyword Strategy**: Clusters keywords into pillar topics and content priorities.
- **Position Tracking**: Tracks keyword rankings over time, visibility, and top-3 / top-10 counts.
- **Writing Helper**: Scores article drafts or live URLs for SEO, readability, headings, and keyword coverage, with optional AI drafting & rewrites.

### Links, Rivals, Local & Brand
- **Backlink Monitor**: Tracks live/lost backlinks, referring domains, and spam-risk flags.
- **Competitor Comparison**: Crawls rival websites side-by-side for health and topic gaps.
- **Local SEO**: Checks NAP consistency and generates `LocalBusiness` JSON-LD schema.
- **Brand Monitoring**: Searches web/news feeds for brand mentions, sentiment, and unlinked outreach opportunities.
- **Social Media Planner**: Draft, check, preview, schedule, copy, and export posts for Instagram, Facebook, LinkedIn, X, and Google Business Profile.

### Advertising & Reports
- **Ad Builder**: Plans Google Search Ad groups with length/policy checks and Google Ads Editor CSV export.
- **Display Ads**: Crops and checks images/logos, previews ads in four common sizes (`300×250`, `320×100`, native news card, `728×90` banner), picks brand colours visually, forecasts monthly budget/clicks/views, and exports a ready-to-upload kit.
- **Reports**: Exports branded client-ready HTML and PDF reports.

### MCP Server & 18 Standalone AI Skills
SEO Studio includes a built-in stdio Model Context Protocol (MCP) server (`--mcp`) with 19 tools covering every section, plus 18 standalone section skills in [`skills/`](skills/) (`SKILL.md` files).

```json
{
  "mcpServers": {
    "seo-studio": {
      "command": "/path/to/seo-studio",
      "args": ["--mcp"]
    }
  }
}
```

You can copy the exact MCP config or install/export all 18 skills directly from **Connections → MCP connection & AI skills**.

## Build & Run

Requires [Rust](https://rustup.rs/).

```bash
cargo run --release
```

### Useful CLI options

- `--mcp`: Start the stdio MCP server.
- `--mcp-config`: Print the ready-to-paste `mcpServers` JSON config.
- `--export-skills <dir>`: Export all 18 section `SKILL.md` folders into `<dir>`.
- `--screenshot <file.png>`: Render and save a screenshot of the app window and exit.
- `--audit <url>`: Run a CLI technical crawl of a website.
- `--report <file.pdf|file.html>`: Export a report from the CLI.

## Tests

```bash
cargo test
```

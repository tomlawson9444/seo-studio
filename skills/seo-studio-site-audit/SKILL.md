---
name: seo-studio-site-audit
description: Crawl a website for technical SEO issues (broken links, missing titles/meta/H1s, slow pages, robots.txt, sitemap, redirects) and compute a Site Health score via SEO Studio MCP.
---

# SEO Studio — Site Audit

Runs a live technical SEO crawl and groups every issue by severity.

## MCP tools used

- `site_audit_run` (on the `seo-studio` MCP server)
- `dashboard_overview` (on the `seo-studio` MCP server)

## What this section can do

- Crawl any website URL (configurable page limit) without needing third-party credentials
- Check robots.txt, XML sitemap, HTTP status codes, titles, meta descriptions, headings, images and canonical tags
- Compute an overall Site Health percentage and group issues into Errors, Warnings and Notices

## How to use it

1. Call `site_audit_run` with `url` (and optional `max_pages`, default 15).
2. Group findings by Errors first, then Warnings, listing affected pages and plain-English fixes.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

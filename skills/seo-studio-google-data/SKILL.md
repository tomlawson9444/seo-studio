---
name: seo-studio-google-data
description: Inspect connected or imported Google Search Console, Google Analytics 4 and Google Ads figures, quick-win queries and Looker Studio tables via SEO Studio MCP.
---

# SEO Studio — Google Data

Reads real search clicks, impressions, quick-win keywords, GA4 sessions/conversions and Google Ads spend.

## MCP tools used

- `dashboard_overview` (on the `seo-studio` MCP server)
- `audience_analyze` (on the `seo-studio` MCP server)
- `report_export` (on the `seo-studio` MCP server)

## What this section can do

- Inspect Google Search Console clicks, impressions, CTR, average position and quick-win keywords sitting on positions 4–20
- Inspect Google Analytics 4 sessions, engagement rates, key events and top landing pages
- Inspect Google Ads clicks, cost, cost-per-click and conversions

## How to use it

1. Call `dashboard_overview` to check which Google data sources are loaded for the project.
2. Call `audience_analyze` to see top search queries, converting channels, devices and locations.
3. Highlight quick wins where improving a page title or content can lift clicks quickly.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

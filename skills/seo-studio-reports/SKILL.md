---
name: seo-studio-reports
description: Export a branded HTML or PDF SEO client report for any project via SEO Studio MCP.
---

# SEO Studio — Reports

Creates client-ready HTML and PDF reports combining audit, rankings, backlinks and Google data.

## MCP tools used

- `report_export` (on the `seo-studio` MCP server)
- `dashboard_overview` (on the `seo-studio` MCP server)

## What this section can do

- Generate a complete client-ready HTML or PDF report from a project's latest data
- Include Executive Summary, Search Console, Analytics, Ads, Site Audit, Rankings, Backlinks and Competitors
- Save the finished report directly to a chosen output path

## How to use it

1. Call `dashboard_overview` to confirm the project has fresh data.
2. Call `report_export` with `format` (`pdf` or `html`) and optional `output_path`.
3. Return the saved file path and a brief summary of what the report covers.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

---
name: seo-studio-dashboard
description: Check an SEO project's overall health, search visibility, alerts, tracked rankings, backlinks and weekly priorities through the SEO Studio MCP server.
---

# SEO Studio — Dashboard

Gives a single-glance status check of any project, including recent automatic-check alerts and what changed.

## MCP tools used

- `projects_list` (on the `seo-studio` MCP server)
- `dashboard_overview` (on the `seo-studio` MCP server)

## What this section can do

- List every project saved in SEO Studio and see which one is selected
- Read site health score, crawled page count, search visibility and estimated traffic
- Review unread automatic-check alerts (lost links, brand mentions, ranking jumps, audit changes)
- Spot due social media posts and priority next actions

## How to use it

1. Call `projects_list` to find the project name or index.
2. Call `dashboard_overview` with the project domain or index.
3. Summarise health, visibility, unread alerts and the top 3 actions in plain English.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

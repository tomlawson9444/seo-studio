---
name: seo-studio-backlink-monitor
description: Inspect a project's backlinks, live vs lost status, referring domains, anchor text and spam-risk scores via SEO Studio MCP.
---

# SEO Studio — Backlink Monitor

Monitors links pointing to your site and flags toxic or lost links.

## MCP tools used

- `backlinks_show` (on the `seo-studio` MCP server)

## What this section can do

- List all tracked backlinks with Live, NoFollow, Lost or Page Error status
- Count unique referring domains and anchor text patterns
- Flag high spam-risk links with plain-English reasons

## How to use it

1. Call `backlinks_show` for the project.
2. Highlight any lost links worth reclaiming and any high-risk links to review or disavow.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

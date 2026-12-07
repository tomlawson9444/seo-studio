---
name: seo-studio-competitor-comparison
description: Compare a project's site against competitors' crawled sites for technical health, page counts, shared topics and content gaps via SEO Studio MCP.
---

# SEO Studio — Competitor Comparison

Benchmarks your site head-to-head against rival domains.

## MCP tools used

- `competitors_compare` (on the `seo-studio` MCP server)
- `audience_analyze` (on the `seo-studio` MCP server)

## What this section can do

- Review saved competitor crawl comparisons (health, page counts, issues)
- Crawl a competitor domain on demand to benchmark technical SEO and topics
- Combine with `audience_analyze` to view DataForSEO shared-keyword overlap

## How to use it

1. Call `competitors_compare` for the project (optionally passing `domain` to crawl a rival now).
2. Highlight where rivals beat you on health or topic coverage and where you lead.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

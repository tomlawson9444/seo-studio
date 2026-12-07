---
name: seo-studio-brand-monitoring
description: Search web and news feeds for brand mentions, analyse sentiment/tone and find unlinked mentions worth turning into backlinks via SEO Studio MCP.
---

# SEO Studio — Brand Monitoring

Tracks where a brand is talked about online and spots link-building outreach targets.

## MCP tools used

- `brand_mentions_search` (on the `seo-studio` MCP server)

## What this section can do

- Read saved brand mentions with source, date, tone and link status
- Run a live search across news/web feeds for any brand name and domain
- Flag positive unlinked mentions as high-value backlink outreach opportunities

## How to use it

1. Call `brand_mentions_search` for the project (or pass `term` and `domain` for a live search).
2. Separate linked mentions, unlinked outreach opportunities and any negative mentions to address.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

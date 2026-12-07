---
name: seo-studio-ad-builder
description: Review Google Search Ad groups, check headline/description rules, or generate responsive search ad copy for a topic via SEO Studio MCP.
---

# SEO Studio — Ad Builder

Plans Google Search Ads within Google's character and policy rules.

## MCP tools used

- `ad_builder_plan` (on the `seo-studio` MCP server)

## What this section can do

- Inspect saved search ad groups, match types, headlines, descriptions and negative keywords
- Check every ad group against Google's 30-char headline, 90-char description and punctuation rules
- Draft a new responsive search ad group for any topic and business

## How to use it

1. Call `ad_builder_plan` with `action: "show"` to inspect current ad groups or `action: "suggest"` with `topic` to draft one.
2. Report any rule blockers and suggested negative keywords.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

---
name: seo-studio-display-ads
description: Inspect responsive Google Display Ads, check Ad Strength & image/text rules, estimate monthly budget & reach, suggest ad copy, or export the upload kit via SEO Studio MCP.
---

# SEO Studio — Display Ads

Plans Google Display campaigns, checks assets, forecasts reach and builds upload kits.

## MCP tools used

- `display_ads_plan` (on the `seo-studio` MCP server)

## What this section can do

- Inspect headlines, long headline, descriptions, brand colours, pictures and audience targeting
- Check Ad Strength (Incomplete / Average / Good / Excellent) and every Google rule
- Calculate rough monthly spend, click and view estimates from a daily budget
- Generate suggested display ad text or export the cropped upload kit folder

## How to use it

1. Call `display_ads_plan` with `action: "show"`, `"suggest"` or `"export"`.
2. Highlight Ad Strength, any missing assets and the monthly budget/reach forecast.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

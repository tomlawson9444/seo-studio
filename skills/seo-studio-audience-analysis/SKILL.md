---
name: seo-studio-audience-analysis
description: Analyse any website's audience by scraping its pages, pulling live DataForSEO traffic/keywords/competitor overlap, combining GA4 demographics, and building buyer personas via SEO Studio MCP.
---

# SEO Studio — Audience Analysis

Uncovers who visits or buys from any website using website scraping, DataForSEO and GA4.

## MCP tools used

- `audience_analyze` (on the `seo-studio` MCP server)

## What this section can do

- Scrape up to 10 pages on any website (no GA4 needed) to detect audience type, tone, language, currencies, locations, active social profiles, calls to action and topics
- Pull live DataForSEO market intelligence (estimated organic/paid traffic, top audience keywords with real search volumes & intent, and competing domains with shared-keyword overlap)
- Combine GA4 age, gender, device, city, country and new-vs-returning conversion data when connected
- Read and build editable buyer personas grounded in real evidence

## How to use it

1. Call `audience_analyze` with `domain` and `scrape: true` to inspect any website immediately.
2. Pass `use_dataforseo: true` when DataForSEO is configured to pull real search volumes and competing domains.
3. Translate the evidence into clear buyer personas, channel priorities and messaging angles.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

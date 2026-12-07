---
name: seo-studio-local-seo
description: Check a local business's Name/Address/Phone (NAP) consistency, opening hours and LocalBusiness schema on its website via SEO Studio MCP.
---

# SEO Studio — Local SEO

Verifies local search signals for Google Maps and local pack rankings.

## MCP tools used

- `local_seo_check` (on the `seo-studio` MCP server)

## What this section can do

- Inspect saved business details (name, phone, address, city, category, hours)
- Run a live check of the business website for NAP consistency, clickable phone/map links and LocalBusiness JSON-LD schema
- Surface clear local SEO fixes

## How to use it

1. Call `local_seo_check` for the project (pass `run_live: true` to fetch and check the website now).
2. List missing schema or NAP mismatches in plain language.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

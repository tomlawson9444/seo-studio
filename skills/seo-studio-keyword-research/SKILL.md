---
name: seo-studio-keyword-research
description: Discover live keyword ideas from a seed topic with search intent, popularity, difficulty and saved Google Keyword Planner volumes via SEO Studio MCP.
---

# SEO Studio — Keyword Research

Finds real search suggestions and classifies buyer vs informational intent.

## MCP tools used

- `keyword_research` (on the `seo-studio` MCP server)

## What this section can do

- Expand any seed topic into dozens of real search suggestions and question keywords
- Classify each keyword's intent (Transactional, Commercial, Informational, Navigational)
- Score relative popularity and difficulty, enriched with real Google volumes when saved

## How to use it

1. Call `keyword_research` with `seed` (and optional `lang`, default `en`).
2. Group the strongest opportunities by buying intent vs blog/guide ideas.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

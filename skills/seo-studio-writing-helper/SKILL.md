---
name: seo-studio-writing-helper
description: Score an article draft or live page URL for SEO, readability, word count, headings and target keyword coverage via SEO Studio MCP.
---

# SEO Studio — Writing Helper

Evaluates content quality and gives concrete writing improvements.

## MCP tools used

- `writing_score` (on the `seo-studio` MCP server)

## What this section can do

- Score any pasted title, meta description and article body against a target keyword
- Fetch and score any live article URL directly
- Measure readability grade, word count, heading count and specific content checks

## How to use it

1. Call `writing_score` with `keyword` and either `url` or `title`/`meta`/`body` (or omit to score the project's saved draft).
2. Explain the score and list the highest-impact edits to lift it.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

---
name: seo-studio-onpage-checker
description: Audit a single web page against a target keyword for title, meta description, H1, word count, readability, internal links and concrete on-page SEO fixes via SEO Studio MCP.
---

# SEO Studio — On-Page Checker

Checks one specific URL for a target search phrase and gives exact fixes.

## MCP tools used

- `onpage_check` (on the `seo-studio` MCP server)

## What this section can do

- Fetch any live page URL and analyse its title tag, meta description, H1/H2 structure and body copy
- Verify whether the target keyword appears naturally in the title, heading, intro and body
- Return an on-page score and a prioritised checklist of exact improvements

## How to use it

1. Call `onpage_check` with `url` and `keyword`.
2. Present the current score, what already passes, and the exact title/meta/heading edits to make next.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

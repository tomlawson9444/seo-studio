---
name: seo-studio-position-tracking
description: Review tracked keyword rankings, historical position changes, top-3/top-10 counts, estimated visibility and target landing pages via SEO Studio MCP.
---

# SEO Studio — Position Tracking

Tracks how target keywords move up or down in Google over time.

## MCP tools used

- `position_tracking_show` (on the `seo-studio` MCP server)

## What this section can do

- List every tracked keyword with current position, previous position and change
- Report top-3, top-10, average position and overall search visibility
- Identify keywords close to page 1 (positions 11–20) for quick wins

## How to use it

1. Call `position_tracking_show` for the project.
2. Call out biggest winners, drops that need attention, and page-2 keywords close to breaking into the top 10.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

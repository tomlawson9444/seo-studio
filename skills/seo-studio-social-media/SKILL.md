---
name: seo-studio-social-media
description: Inspect a project's social media content calendar, check due posts, or draft platform-checked posts for Instagram, Facebook, LinkedIn, X and Google Business Profile via SEO Studio MCP.
---

# SEO Studio — Social Media

Plans, checks and drafts social media posts across five channels.

## MCP tools used

- `social_media_plan` (on the `seo-studio` MCP server)

## What this section can do

- List scheduled, draft and published posts with due-today counts and weekly goal progress
- Draft platform-tailored captions and hashtags for Instagram, Facebook, LinkedIn, X or Google Business Profile
- Check character limits, hashtag counts and scheduling issues

## How to use it

1. Call `social_media_plan` with `action: "show"` to review the calendar, or `action: "draft"` with `platform` and `topic` to generate a ready post.
2. Verify every post fits the platform's character and hashtag guidelines.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

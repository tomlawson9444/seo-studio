---
name: seo-studio-log-analyzer
description: Parse a web server access log (Apache/Nginx Combined or IIS W3C) to inspect Googlebot visits, mobile vs desktop crawl share, status codes and wasted crawl budget via SEO Studio MCP.
---

# SEO Studio — Log File Analyzer

Reads raw server access logs to show how Googlebot actually crawls a site.

## MCP tools used

- `log_file_analyze` (on the `seo-studio` MCP server)

## What this section can do

- Read Combined and W3C server access log files directly from disk
- Separate Googlebot (desktop & smartphone), Bingbot, AI crawlers and human visitors
- Highlight 404/5xx errors, redirect chains and most-crawled URLs

## How to use it

1. Call `log_file_analyze` with the absolute `file_path` of the server log.
2. Report Googlebot hit count, mobile share, error rate and any paths wasting crawl budget.

## Setup

Connect your AI client to the `seo-studio` MCP server by running the SEO Studio executable with `--mcp` (you can copy the ready-to-paste JSON snippet from SEO Studio → Connections → MCP & AI Skills).

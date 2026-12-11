# Changelog

All notable changes to Scout are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - Unreleased

First public release.

### Added

- Topics described in plain language. Your AI provider drafts keywords, excluded keywords, sources, a reader profile and scoring criteria, and you can edit everything before saving.
- Sources: arXiv, OpenAlex, Semantic Scholar, PubMed, Crossref, RSS/Atom feeds, Google News, Hacker News, Reddit, GitHub (repository search and releases) and YouTube, with a preview of what each source would fetch.
- Cheap triage of every new item (relevance, Value, Risk, a one-line summary and tags) and on-demand or automatic deep analysis of the full document (TL;DR, key points, claims, red flags, risk breakdown, questions to verify, read priority).
- Document downloads with an "all", "relevant only" or "manual" policy.
- AI providers: Anthropic Claude, or any OpenAI-compatible endpoint such as OpenAI, OpenRouter, Ollama and LM Studio. Separate models for triage and deep analysis.
- Notifications through desktop, Telegram, Discord, Slack, Microsoft Teams, Email (SMTP), ntfy, Gotify, Pushover, Matrix and a generic webhook, with per-topic thresholds, instant, per-scan, daily or weekly delivery, quiet hours, a rate limit and a message template.
- Inbox with filters, search, sorting, stars, read/archived states and export to Markdown, BibTeX, CSV and JSON.
- Topic import and export as JSON.
- Usage and cost meter per topic, model and day, with an optional monthly budget warning.
- API keys and channel secrets stored in the operating system keychain.
- System tray, start with the OS, background scanning on a per-topic schedule and an update check.
- Headless command line: `scout scan [--topic ID]` and `scout topics`.
- Installers for Windows (.msi, .exe), macOS (.dmg for Apple Silicon and Intel) and Linux (.AppImage, .deb, .rpm).

[Unreleased]: https://github.com/scout-app/scout/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/scout-app/scout/releases/tag/v0.1.0

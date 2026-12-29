<p align="center">
  <img src="assets/banner.png" alt="Scout" width="840">
</p>

<p align="center">
  <strong>Your own research and news scout, for any topic.</strong>
</p>

<p align="center">
  <a href="https://github.com/A-TWJ/scout/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/A-TWJ/scout?sort=semver&display_name=tag"></a>
  <a href="https://github.com/A-TWJ/scout/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/A-TWJ/scout/ci.yml?branch=main&label=CI"></a>
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/license-Apache--2.0-blue"></a>
  <img alt="Platforms: Windows, macOS, Linux" src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-informational">
</p>

Scout is a desktop app that keeps up with a field so you don't have to. Describe what you follow in one sentence, and your own AI model sets up the topic: keywords, sources and a profile of what matters to you. Scout then watches papers, news, forums, GitHub and YouTube, scores every new item for **Value** (how useful it is to you) and **Risk** (hype, weak evidence, unrealistic claims), reads the promising ones in full, and notifies you on your desktop, phone or team chat. It runs quietly in the tray, works with Anthropic Claude or any OpenAI-compatible model, including local ones, keeps your keys in the OS keychain and keeps all your data on your computer.

## Features

- **Plain-language topics.** One sentence in, a complete topic out: reader profile, keywords, excluded keywords, sources and scoring criteria. Edit anything, preview any source before saving.
- **14 kinds of sources.** arXiv, OpenAlex, Semantic Scholar, PubMed, Europe PMC, Crossref, RSS/Atom, Google News, Hacker News, Reddit, GitHub (repository search and releases) and YouTube, plus following a paper's new citations or an author's new work.
- **Find any paper.** Look a paper up on OpenAlex by DOI, arXiv or PubMed id, link or title, right from the inbox search, or drop PDFs from your computer on the window. Add it to a topic, or start a whole topic from it.
- **Papers without a topic.** Just want to read one paper? Save it to **My papers** and score it, analyze it, ask questions about it and explore its citations, with nothing to set up.
- **Citation graphs.** See the papers a paper cites and the papers citing it, a few levels deep, each scored for your topic or against the paper you started from.
- **Two-stage scoring.** Cheap triage of every new item (relevance, Value, Risk, a one-liner and tags), then deep analysis of the full document on demand or automatically: TL;DR, key points, claims, red flags, a risk breakdown, questions to verify and a read priority.
- **Bring your own AI.** Anthropic Claude, OpenAI, OpenRouter, Ollama, LM Studio or any OpenAI-compatible endpoint, with separate models for triage and deep analysis.
- **11 notification channels.** Desktop, Telegram, Discord, Slack, Microsoft Teams, Email (SMTP), ntfy, Gotify, Pushover, Matrix and generic webhooks, with per-topic thresholds, instant, per-scan, daily or weekly delivery, quiet hours and a rate limit. Digests can open with a short AI briefing: the main themes, what matters most and what looks overhyped.
- **Ask about any item.** Ask your own questions in the reader ("Is the dataset public?") and get answers grounded in the item's full text, which say when the document doesn't cover it. Conversations are saved per item.
- **Learns your taste.** Thumbs up or down on any item. Triage uses a topic's recent reactions as calibration, and **Suggest improvements** proposes a better reader profile and keywords from them, shown as a diff you can apply or dismiss.
- **A real inbox.** Filters, search, stars, read and archived states, sorting by Value or Risk, export to Markdown, BibTeX, CSV and JSON.
- **Send to Zotero.** Send papers and articles to your Zotero library, with authors, DOI or arXiv id, Scout's tags and scores, and its summary as a note. Scout remembers what it sent.
- **One story, one item.** The same paper from arXiv, OpenAlex and Crossref, or the Hacker News and Reddit posts linking to it, are grouped under one item with an "Also on" line, and triaged only once.
- **Cost under control.** A usage meter per topic, model, day and kind of work, a monthly budget that can stop automatic AI work, and a local or cheaper provider for the quick triage if you want one.
- **Read in place.** Open a paper's PDF inside Scout, highlight, annotate and draw on it, find words in it and in your notes, and ask about a passage with the answer citing its pages. Ask the assistant where something is (a passage, a figure, a table, an equation) and it takes you there; ask it to highlight, underline, box or circle things and it does. Scans can be read on your computer so they work like any PDF. Looking anything up online is off unless you turn it on.
- **Yours to keep.** Back up everything to one file and restore it on another computer.
- **Private by design.** Keys in the OS keychain, data in a local SQLite database, no account, no server, no telemetry.
- **Always on, never in the way.** Runs in the tray, starts with your computer if you like, scans on a schedule, and has a headless CLI for cron jobs.
- **One-click updates.** Scout tells you when a new version is out, shows what changed, and downloads, verifies and installs it for you.

## Screenshots

<p align="center">
  <img src="docs/images/inbox.png" alt="Scout inbox: items scored for Value and Risk, with a deep analysis showing the summary and red flags" width="900">
</p>
<p align="center"><sub>The inbox. Every item gets a Value and a Risk score; a deep analysis adds a summary, why it matters to you, and red flags.</sub></p>

<table>
  <tr>
    <td width="50%"><img src="docs/images/new-topic.png" alt="Creating a topic from one sentence"><br><sub><b>Describe a topic in one sentence.</b> Scout's AI drafts the sources, keywords and scoring for you to review.</sub></td>
    <td width="50%"><img src="docs/images/topic-editor.png" alt="Topic editor with keywords and sources"><br><sub><b>Everything stays editable.</b> Keywords, exclusions, sources, schedule, scoring and notification rules.</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/analysis.png" alt="Deep analysis of a research paper"><br><sub><b>Deep analysis reads the whole document:</b> problem, idea, evidence, limits and what to verify.</sub></td>
    <td width="50%"><img src="docs/images/notifications.png" alt="Notification channels"><br><sub><b>Get notified anywhere:</b> desktop, Telegram, Discord, Slack, Teams, email, ntfy, Gotify, Pushover, Matrix or a webhook.</sub></td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/images/inbox-light.png" alt="Scout in light theme" width="70%"><br><sub>Light and dark themes, following your system by default.</sub></td>
  </tr>
</table>

## Download & install

Get the latest version from the [Releases page](https://github.com/A-TWJ/scout/releases/latest).

| System | File |
| ------ | ---- |
| Windows 10/11 (64-bit) | `Scout_<version>_x64-setup.exe` or `Scout_<version>_x64_en-US.msi` |
| macOS, Apple Silicon (M1 and later) | `Scout_<version>_aarch64.dmg` |
| macOS, Intel | `Scout_<version>_x64.dmg` |
| Linux, any distribution | `Scout_<version>_amd64.AppImage` |
| Debian, Ubuntu, Mint | `Scout_<version>_amd64.deb` |
| Fedora, openSUSE, RHEL | `Scout-<version>-1.x86_64.rpm` |

> [!NOTE]
> The installers are **not code-signed yet**, so Windows and macOS warn you the first time. The steps below are needed only once. You can always [build Scout from source](docs/building.md) instead.

### Windows

1. Run the `.exe` (per-user install) or the `.msi`.
2. If Microsoft Defender SmartScreen says *"Windows protected your PC"*, click **More info**, then **Run anyway**.

Scout uses Microsoft Edge WebView2, which is part of Windows 10 and 11. The installer adds it if it is missing.

### macOS

1. Open the `.dmg` and drag **Scout** into **Applications**.
2. Because the app is not notarized, macOS blocks the first launch. Either:
   - in Finder, **right-click** (or Control-click) Scout in Applications, choose **Open**, then **Open** again; on macOS 15 and later, open it once, then go to **System Settings → Privacy & Security** and click **Open Anyway**; or
   - remove the quarantine flag in Terminal:

     ```sh
     xattr -dr com.apple.quarantine /Applications/Scout.app
     ```

If macOS says the app *"is damaged and can't be opened"*, that is the same quarantine check; the `xattr` command fixes it.

### Linux

**AppImage** (any distribution):

```sh
chmod +x Scout_*_amd64.AppImage
./Scout_*_amd64.AppImage
```

If it fails to start, your system may need FUSE 2 (`sudo apt install libfuse2` on Ubuntu 22.04, `libfuse2t64` on 24.04 and later).

**Debian / Ubuntu:**

```sh
sudo apt install ./Scout_*_amd64.deb
```

**Fedora / openSUSE:**

```sh
sudo dnf install ./Scout-*.x86_64.rpm
```

Scout stores keys through the Secret Service API, so a keyring such as GNOME Keyring or KWallet should be running (it is on most desktops).

### Updating

When a new version is out, Scout shows a notice on start (turn it off in **Settings → General → Check for updates**), and **Settings → About → Check now** looks on demand. Click **Update**, read what changed, then **Download and install**: Scout downloads the new version, checks its signature, installs it and restarts. Nothing is installed without that click.

- **Windows** and **macOS**: updates install in place, from the `.exe`, `.msi` or `.dmg` install alike.
- **Linux**: the AppImage updates itself. The `.deb` and `.rpm` packages can't, so Scout links to the release page instead; install the new package the same way as the first one.
- **Beta versions**: from 0.5.0 on, turn on **Settings → General → Get beta versions** to be offered betas too, to try new features before everyone else and help find problems. Betas may have bugs; tell us what you find with **Settings → About → Report a problem**. Turn it off to go back to regular releases: you keep the beta you have until a regular release is newer.
- **Coming from 0.2.x?** Versions before 0.3.0 can only link to the release page. Install 0.3.0 by hand once (over your current install; your data is kept), and later updates are one click.

## Quick start

1. **Connect your AI.** On first launch, pick a provider and paste your API key, or point Scout at a local Ollama or LM Studio server. Press **Test**.
2. **Describe a topic.** For example: *"Practical advances in retrieval-augmented generation that a small team could deploy, for an ML engineer who has read the classics."* Review the draft Scout creates and save it.
3. **Scan.** Press **Scan now**. Items arrive scored by Value and Risk; open the best ones, run a deep analysis, and add a notification channel so the next finds come to you.

The [getting started guide](docs/getting-started.md) walks through it in more detail.

## How scoring works

Every item gets two independent scores from 0 to 100:

| Score | Question it answers | Measured against |
| ----- | ------------------- | ---------------- |
| **Value** | How useful is this to *you*? | The topic's reader profile and value criteria |
| **Risk** | How much should you doubt it? | Hype, weak or missing evidence, unrealistic assumptions, unverifiable claims, plus the topic's own risk criteria |

Scoring happens in two stages to keep costs low:

1. **Triage** reads the title and abstract of every new item with a cheap, fast model and gives relevance, Value, Risk, a one-line summary and tags.
2. **Deep analysis** reads the full document (natively as PDF with Claude, or as extracted text) with a stronger model, for the items you pick or automatically above a Value threshold. It adds novelty, evidence quality, maturity, a must-read / skim / skip priority, a summary, key points, claims, red flags, a per-factor risk breakdown, actionable ideas and questions to verify.

High Value with low Risk is what you read first. High Value with high Risk is interesting but needs checking. Scores are a model's opinion that helps you prioritize, not a verdict. More in [docs/topics.md](docs/topics.md#how-scoring-works).

## Sources

| Source | What it finds |
| ------ | ------------- |
| arXiv | Preprints in physics, CS, math, biology, finance and more |
| OpenAlex | Papers, articles and preprints across all of science |
| New citations of a paper | New works citing a paper you follow (via OpenAlex) |
| New work by an author | New papers by an author you follow (via OpenAlex) |
| Semantic Scholar | Papers with citation data, across all fields |
| PubMed | Biomedical and life-science literature |
| Europe PMC | Life-science literature and preprints from bioRxiv, medRxiv and other servers |
| Crossref | Journal articles, books and proceedings by DOI metadata |
| RSS / Atom | Any blog, journal, newsletter or site with a feed |
| Google News | News coverage of your keywords |
| Hacker News | Stories and discussions from the tech community |
| Reddit | Posts from chosen subreddits or all of Reddit |
| GitHub | Repository search and new releases of projects you follow |
| YouTube | New videos from the channels you follow |

Parameters of each source: [docs/sources.md](docs/sources.md).

## Notification channels

| Channel | Channel | Channel |
| ------- | ------- | ------- |
| Desktop | Microsoft Teams | Pushover |
| Telegram | Email (SMTP) | Matrix |
| Discord | ntfy | Webhook (JSON) |
| Slack | Gotify | |

Per topic you choose the channels, the minimum Value, the maximum Risk, must-read only, and whether to send instantly, once per scan, or as a daily or weekly digest, optionally opened by a short AI briefing. Quiet hours, a rate limit and a message template apply globally. Step-by-step setup for every channel: [docs/notifications.md](docs/notifications.md).

## AI providers

| Provider | Key needed | Notes |
| -------- | ---------- | ----- |
| Anthropic Claude | Yes | Native PDF reading for deep analysis |
| OpenAI | Yes | |
| OpenRouter | Yes | Hundreds of models behind one key |
| Ollama | No | Local and free; nothing leaves your computer |
| LM Studio | No | Local and free |
| Any OpenAI-compatible API | Depends | Groq, Together, vLLM, llama.cpp server, ... |

Setup, model choice and cost estimates: [docs/ai-providers.md](docs/ai-providers.md).

## Privacy

Scout has no server and collects nothing. Your topics, items, analyses and documents stay in a local database on your computer; API keys and channel secrets are kept in the operating system's keychain. Scout only talks to the sources you enabled, OpenAlex when you look up papers, the AI provider you chose, the notification channels you set up, Zotero if you send items there, and GitHub for the optional update check and the updates you choose to install. With a local model, even the AI step stays on your machine. Details: [docs/privacy.md](docs/privacy.md).

## Command line

The same binary runs headless, using the app's database and settings:

```sh
scout topics              # list topics and their ids
scout scan                # scan all enabled topics once
scout scan --topic 3      # scan one topic
```

See [docs/cli.md](docs/cli.md) for binary locations and cron / Task Scheduler examples.

## Building from source

You need Rust (stable), Node.js 20+ and the Tauri system dependencies for your OS.

```sh
npm install
npm run tauri dev      # run in development
npm run tauri build    # build installers into src-tauri/target/release/bundle/
```

Release builds also produce signed update bundles. Without the release signing key, build with `npm run tauri build -- --config '{"bundle":{"createUpdaterArtifacts":false}}'` (see [docs/building.md](docs/building.md#build-installers)).

Full instructions, including the Linux packages and how releases are made: [docs/building.md](docs/building.md). How the code fits together: [docs/architecture.md](docs/architecture.md).

## Documentation

[Getting started](docs/getting-started.md) ·
[Topics](docs/topics.md) ·
[Sources](docs/sources.md) ·
[AI providers](docs/ai-providers.md) ·
[Notifications](docs/notifications.md) ·
[Zotero](docs/zotero.md) ·
[CLI](docs/cli.md) ·
[Privacy](docs/privacy.md) ·
[FAQ](docs/faq.md) ·
[Building](docs/building.md) ·
[Architecture](docs/architecture.md)

## Contributing

Contributions are welcome: bug reports, new sources and channels, documentation and code. Please read [CONTRIBUTING.md](CONTRIBUTING.md) and our [Code of Conduct](CODE_OF_CONDUCT.md). Security issues: see [SECURITY.md](SECURITY.md).

## License

Copyright 2026 A-TwJ. Scout is licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE).

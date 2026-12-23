# Getting started

This guide takes you from a fresh install to your first scored items in about five minutes.

## 1. Install Scout

Download the installer for your system from the [latest release](../../../releases/latest) and follow the notes in the [README](../README.md#download--install). The builds are not code-signed yet, so Windows and macOS show a warning the first time; the README explains how to get past it.

## 2. Connect an AI provider

Scout uses **your own** AI provider for everything smart: drafting topics, triage and deep analysis. On first launch the onboarding asks you to pick one:

| Provider | What you need |
| -------- | ------------- |
| Anthropic Claude | An API key from [console.anthropic.com](https://console.anthropic.com) |
| OpenAI | An API key from [platform.openai.com](https://platform.openai.com/api-keys) |
| OpenRouter | An API key from [openrouter.ai](https://openrouter.ai/keys), gives access to many models |
| Ollama / LM Studio | Nothing: runs models on your own computer, free and offline |
| Custom | Any OpenAI-compatible endpoint: its base URL, a key if needed, and model names |

Paste the key and press **Test**. The key goes straight into your operating system's keychain. Pick a cheap, fast model for **triage** (it reads every new item) and a stronger one for **deep analysis** (it reads full documents, only for the items that matter).

Details, model suggestions and cost notes: [ai-providers.md](ai-providers.md).

## 3. Create your first topic

Describe what you want to follow in one sentence, the more specific the better:

> New results on solid-state battery electrolytes, for an R&D engineer evaluating suppliers. I care about cycle life data and manufacturability, not press releases.

Scout's AI turns this into a full draft:

- a **name**, icon and color,
- a **reader profile** (who you are and what is valuable to you),
- **keywords** and **excluded keywords**,
- a set of **sources** (for example arXiv, OpenAlex, Google News and a subreddit) with their settings,
- **scoring criteria** for Value and Risk.

Review the draft, use **Preview** on a source to see what it would fetch, change whatever you like and save. Everything about topics: [topics.md](topics.md).

Only want to read a paper or two? You can skip the topic. Type the paper's title, DOI or link in the inbox search box and press **Enter**, or drop a PDF on the window, then **Save to My papers**. See [My papers](topics.md#my-papers-papers-without-a-topic).

## 4. Scan

Press **Scan now**. Scout collects new items from every source, removes duplicates and items matching an excluded keyword, and triages each one. Watch the progress at the top of the window. After that, the topic is scanned automatically on its schedule (every 6 hours by default) as long as Scout is running, including when it sits in the tray.

## 5. Read your inbox

Items arrive with a **Value** score (how useful it is to you) and a **Risk** score (how much you should doubt it). Sort by Value, filter to unread or must-read, and open an item to see its summary. Press **Analyze** to have the full document read and get key points, claims, red flags, a risk breakdown and questions to verify. Use **Ask about this** below the summary to ask your own questions about the item; the answers come from its full text.

## 6. Get notified

Under **Settings → Notifications**, add a channel (desktop notifications work out of the box; Telegram, Discord, Slack, email and others take a minute to set up), press **Test**, then choose in each topic which channels to use and which items qualify. Step-by-step guides: [notifications.md](notifications.md).

## Next steps

- Let Scout start with your computer and stay in the tray (Settings).
- Turn on automatic deep analysis for high-Value items in a topic's automation settings.
- Keep an eye on the usage meter, and set a monthly budget (Settings → Usage).
- Back up now and then (Settings → General → Backup).
- Run scans from a script or cron job with the [command-line interface](cli.md).

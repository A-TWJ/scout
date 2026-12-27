# FAQ

### Is Scout free?

Yes. Scout is open source under the Apache License 2.0. You pay your AI provider for the tokens you use, or nothing if you run a local model with Ollama or LM Studio. All built-in sources are free public APIs and feeds.

### Do I need an AI key?

You need an AI provider for drafting topics, triage and analysis. That can be a paid API (Anthropic, OpenAI, OpenRouter, ...) or a free local server (Ollama, LM Studio) that needs no key. See [ai-providers.md](ai-providers.md).

### How much does it cost to run?

It depends on how many new items your topics bring in and which models you use. Triage with a small model is typically a few cents a day for an active topic; deep analysis of long papers with a large model costs more per item. **Settings → Usage** shows exactly what you spend, and you can set a monthly budget warning. See [Costs](ai-providers.md#costs).

### Where are my keys stored?

In your operating system's keychain (Windows Credential Manager, macOS Keychain, Secret Service on Linux), never in exports. Only when no keychain is available does Scout fall back to its local database, with a warning. See [privacy.md](privacy.md).

### Does Scout send my data anywhere?

Only where you point it: to the sources you enabled, to OpenAlex when you look up a paper or a citation graph, to your AI provider, to your notification channels, and to GitHub for the update check if enabled and for the updates you choose to install. There is no Scout server and no telemetry.

### How do I update Scout?

Click **Update** on the notice Scout shows when a new version is out, or go to **Settings → About → Check now**. Scout shows what changed; **Download and install** downloads the new version, checks its signature, installs it and restarts. On Linux this works for the AppImage; with the `.deb` or `.rpm` package Scout opens the release page and you install the new package by hand. See [Updating](../README.md#updating).

### Can I try new features early?

From 0.5.0 on, turn on **Settings → General → Get beta versions**. Scout then also offers beta versions, which get new features before everyone else and may have bugs. They update the same way, and the update window says what is new to try. Found a problem? **Settings → About → Report a problem** opens an issue on GitHub. When you turn the setting off, you keep the beta you have and get the next regular release that is newer than it.

If you are on 0.2.x, install 0.3.0 by hand once from the [Releases page](https://github.com/A-TWJ/scout/releases/latest), over your current install (your data is kept). From then on, updates are one click.

### Windows says "Windows protected your PC" / macOS says the app "is damaged" or "can't be opened".

The installers are not code-signed yet, so the operating system warns about them. See [Download & install](../README.md#download--install) for the one-time steps on each platform.

### On Linux, Scout cannot save my key.

Scout stores keys through the Secret Service API. Make sure a provider such as GNOME Keyring or KWallet is installed and unlocked. Minimal window managers often need `gnome-keyring` started with your session. Without any keychain, Scout falls back to storing secrets in its local database and logs a warning (see [privacy.md](privacy.md)).

### What do Value and Risk mean?

**Value** (0-100) is how useful an item is to you, judged against the topic's reader profile. **Risk** (0-100) is how much you should doubt it: hype, weak evidence, unrealistic assumptions, unverifiable claims. They are independent. See [How scoring works](topics.md#how-scoring-works).

### Why are some scores shown as approximate?

They come from triage, which only reads the title and abstract. Run a deep analysis on the item to get scores based on the full document.

### Can I trust the scores?

Treat them as a well-informed first opinion that helps you decide what to read first. They are produced by a language model, which can be wrong. The red flags, claims and questions to verify in a deep analysis are there to help you check.

### An analysis failed, or items were never scored. Do I have to redo them one by one?

No. While items are unfinished (their triage or analysis failed, or they were never scored), a line above the item list says how many and why, and **Retry all** runs again whatever each one needs. **Show** lists them. A topic's next scans also try them again on their own, a few times. See [the inbox](topics.md#the-inbox).

### The analysis says "Based on the abstract only". How do I get the whole paper read?

Scout couldn't get the PDF: the site only serves it to a web browser, the paper is behind a login, or the item has no PDF link. With a contact email set (Settings → General), Scout first asks Unpaywall for a free copy of a paper that has a DOI; when there is none, the abstract is what is left. When the site only answers a browser (the note under the scores says so), click **Open document**: Scout gets the PDF through a small browser window of its own, and **Re-analyze** then reads the full text. Otherwise download the PDF in your browser, click **Attach the PDF…** under the scores, pick the file, and run **Re-analyze**. See [the inbox](topics.md#the-inbox).

### I only want to read a paper or two. Do I need a topic?

No. Type the paper's title, DOI or link in the inbox search box and click **Find online**, or drop a PDF on the window, then **Save to My papers**. See [My papers](topics.md#my-papers-papers-without-a-topic).

### Why did Scout miss an item I expected?

Common reasons: it was published before the topic's look-back window, it matched an excluded keyword, the source's result limit was reached, or the keywords did not match its title or abstract. Use **Preview** on the source to see what it returns, and check the log for errors from that source.

### Scans are slow.

Most time goes into AI calls. Increase **AI concurrency** in Settings (for cloud providers), use a faster triage model, reduce **max results per source**, or turn off auto analyze. Some sources (arXiv, Reddit) also ask clients to pace their requests.

### I get too many notifications.

Raise the topic's **min Value**, lower its **max Risk**, enable **must-read only**, switch to per-scan, daily or weekly mode, set a lower **max notifications per hour** or enable **quiet hours** in Settings.

### Does Scout keep scanning when I close the window?

Yes, if **minimize to tray** is enabled (the default). Quit from the tray menu to stop it. You can also let Scout start with your computer and start minimized.

### Can I run Scout on a server without a display?

Use the [command-line interface](cli.md) (`scout scan`) from cron or a task scheduler. It still needs the desktop libraries installed and access to a keychain for your keys.

### Can I move my setup to another computer?

Yes. **Settings → General → Backup → Back up…** writes everything Scout keeps to one zip file: topics, items, scores, analyses, your questions, settings and, if you leave the switch on, the downloaded documents. On the other computer, install Scout and pick **Restore…**. Scout restarts with the backup in place and moves what it held before to a folder beside its data (`before-restore-…`), which you can delete once you are satisfied. API keys and channel secrets live in the keychain and are never part of a backup: enter them again on the new computer.

To copy one topic's setup only, use **Export topic** and **Import topic…**.

Don't keep Scout's data folder itself in a cloud-synced folder (Dropbox, OneDrive, iCloud): a database that is synced while it is open can be damaged. Back up to such a folder instead.

### How do I add a new source or notification channel?

Open a [feature request](../../../issues/new?template=feature_request.yml), or add it yourself: [CONTRIBUTING.md](../CONTRIBUTING.md#adding-a-source) explains how.

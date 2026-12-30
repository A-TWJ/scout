# Changelog

All notable changes to Scout are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **Document reader.** **Open document** now opens an item's PDF inside Scout, with page navigation, zoom and selectable text. It remembers the page you stopped on. **Open in the system viewer** (in the reader, the item's **…** menu and the right-click menu) opens the file the old way; documents that are not PDFs still open that way.
- **Highlights and notes.** Select text in the reader to highlight it in one of five colours, write a comment on it, or copy it. Notes can also be written on a page or on the paper as a whole. They are listed beside the document, in reading order, each a click away from its place. They are kept with the item (and move, back up and restore with it), are part of its Markdown export, and are found by the inbox search.
- **The assistant beside the document.** The conversation about an item (Ask about this) shows next to its PDF. Select a passage and click **Ask** to ask about it: the passage goes with the question. Answers cite pages as [p. 12], which jump to the page; under an item's analysis the same references open the reader there. **Save as a note** keeps an answer with your notes.
- **Looking things up online, only if you turn it on.** Two separate settings in **Settings → AI providers**, both off by default:
  - **Related papers from OpenAlex**: adds a switch to Ask. With it on, Scout proposes search terms for your question, shows them to you to change or remove, and sends the ones you approve to OpenAlex. Works with every AI provider.
  - **Web search by your AI provider**: adds a second switch. With it on, the provider may run up to three web searches for an answer (Anthropic's API only; about $0.01 a search).

  Each switch in Ask starts off for every item. An answer that used the network says so and lists the searches and the pages it read; every search is written to the activity log.
- **The assistant can show and mark things in the document.** Beside the open PDF, ask "Where do they describe the test setup?" and the reader goes to the place and points at it. Ask it to highlight, underline, strike through, box, circle or note passages, or to put an arrow beside one ("Highlight the main result", "Mark the claims in green and the caveats in pink") and it does, only when you ask. Each answer lists what it did, a click away from its place; its marks are labelled **Assistant** in your notes and in the Markdown export, and **Undo** under the answer removes them together. A passage Scout cannot find in the document is reported, not marked somewhere else. Works with every AI provider.
- **Figures, tables and equations as a whole.** "Show me Figure 3", "Circle Table 2", "Put an arrow at equation (4)": the assistant names the figure or table by its caption, or the equation by its number, and Scout finds what belongs to it by looking at the page, so the pointer or the mark goes around the figure itself and not only its caption.
- **The assistant draws diagrams.** Ask it, beside the open PDF, to "draw a diagram of the training pipeline on this page" and it puts one on the page: boxes, decisions, stores and notes joined by arrows, with lines drawn by hand where it wants them. The model only describes the diagram; Scout places the blocks, finds each connector a way around them, and checks the result (every connector from its block to its block, through no block, along no other connector). A description with faults goes back to the model once to be corrected, and the model is then shown a picture of the finished diagram on the page, once, to confirm it or describe it again (**Let the model look at diagrams it draws** in **Settings → AI providers**, on by default: one more request for each diagram). The diagram goes where the page is empty; on a page without room it lies over part of the page and Scout says so. Drag it to move it; it is listed in the **Notes** tab and removed with **Undo** like the assistant's other marks.
- **Drawing on the page.** The pencil in the reader's toolbar lets you draw on a page by hand, in five colours; **Ctrl+Z** takes back the last line and **Esc** puts the pen down. A drawing is kept with your highlights and notes, can carry a comment, and is deleted from the **Notes** tab.
- **Scanned PDFs can be read.** A scan is pictures of pages, with no text to select. The reader now says so and offers **Read the text**: Scout recognises the text on your computer, page by page, and keeps it with the item. After that the scan can be selected, highlighted and asked about like any PDF, the assistant can quote, show and mark it, and a provider that cannot read PDFs itself answers from the recognised text instead of the abstract. The first time, Scout downloads the two files this takes (12 MB). It reads the Latin alphabet only.
- **Documents from sites that only answer a web browser** (IACR ePrint and others that run a browser check, or turn away anything that is not a browser). **Open document** now opens a small window on the site, which passes the check like the browser it is, takes the PDF and closes; the document is then the item's like any other, for reading, deep analysis and questions. If the site wants something of you (a box to tick, a sign-in), you do it in that window. Before, such an item could only be opened as a web page and was analyzed from its abstract. When the document of an item that was analyzed from its abstract arrives this way, Scout offers to analyze it again. If the window gets nothing, Scout opens the item's page and offers **Choose the PDF…**, to take a copy you downloaded in your own browser.
- **Get the documents** of several selected items at once (the **…** of the bar for selected items, or the right-click menu): Scout fetches them one after another, through a browser window where a site needs one, so a check a site runs on its visitors is passed once for all of them. It says how many arrived and offers the deep analysis for those that were analyzed from the abstract.
- **Find in the document** (**Ctrl+F**, or the magnifying glass in the reader's header): every place the words are at is marked, **Enter** and **Shift+Enter** go from one to the next. Capital letters, accents, punctuation and line breaks make no difference, and a scan is searched in what Scout read of it.
- **Search your notes.** The command palette (**Ctrl+K**) finds your highlights and notes on any document by their words, and opens the document on the one you choose. With five or more highlights and notes on a document, the **Notes** tab has a box to narrow them down.
- A highlight can be drawn as an **underline**, a **strike-through**, a **box**, a **circle** or an **arrow** instead of colour over the text: change it in the **Notes** tab.

### Changed

- Questions about a PDF are answered from its text page by page, so answers can say which page they come from.
- A passage the assistant names is found even when a few of its letters differ from the document's (a slip in the quote, or a letter misread in a scan).

### Fixed

- The reader's zoom buttons jumped to 200% or 300% from the fitted size, and zooming out from there did nothing. They now go one size at a time, starting from the size on screen.

## [0.6.0] - 2026-12-24

### Added

- **Backup and restore** in **Settings → General**: everything Scout keeps (topics, items, scores, analyses, questions, settings and, if you want, the downloaded documents) in one zip file, to keep safe or to move to another computer. Restoring replaces what Scout holds and restarts it; what it held before is moved to a folder beside its data. API keys stay in the keychain and are never part of a backup. Also `scout backup <file>` on the command line.
- **Test topic** in the topic editor: asks every enabled source with the topic as it stands, without saving, and shows what a scan would find, what the excluded keywords drop, what is already in the topic, what the first scan would cost to triage, and, on request, how a few of the items would be scored.
- **Europe PMC** as a source: PubMed and PubMed Central records together with preprints from bioRxiv, medRxiv, Research Square and other servers, by keyword, with free PDFs when there are any.
- Scout asks **Unpaywall** for an open-access copy when a paper with a DOI has no PDF it can download (no link, a paywall, a site that only serves browsers), before falling back to the abstract. It needs the contact email and can be turned off in **Settings → General → Sources**.
- **Another provider for the quick triage** (**Settings → AI providers**): triage and citation graph scoring can run on a local or cheaper provider while the active one keeps deep analysis and your questions.
- **Stop automatic AI work when the budget is reached** (**Settings → Usage**): scans still collect, but stop scoring and analyzing on their own until next month. Reaching the budget now shows in the status bar, as a message in the window and as a desktop notification, instead of one line in the activity log. The budget setting moved to **Settings → Usage**, which also splits the cost **by kind of work** (triage, deep analysis, questions, citation graphs and so on).
- A topic's name above its list is a menu: **Edit topic**, **Scan now**, **Mark all read**, **Duplicate topic**, **Export topic**. Before, editing a topic was only on a double-click or right-click of its sidebar row. My papers has the same kind of menu.
- **Duplicate topic** opens a copy in the editor; nothing is created until you save it.
- **Import topic…** in the sidebar's **+** menu and the command palette.
- **Pause and resume scheduled scans** from the status bar and the command palette, not only from the tray menu. While they are paused the status bar says so.
- A **…** menu in the reader with **Move to**, **Attach or replace the PDF**, **Mark unread** and **Delete**, which were only in the right-click menu. The bar shown for several selected items has the same under **…** (with the thumbs, Move and Export), and now fits a narrow list.
- Keys: **Y** marks the selected items useful, **N** marks them not relevant and archives them, **Del** deletes after asking, and **?** lists every shortcut (also in the command palette).
- Command palette: **Edit** and **Duplicate** the topic shown, **Mark all read**, **Import topic…**, **Pause scheduled scans**, **Back up or restore Scout…**, **Keyboard shortcuts**.

### Changed

- **Delete asks first**, and says that archiving is the way to only clear items out of the way. **Mark all read** asks before it marks 50 items or more, or every topic at once.
- A topic imported from a file or pasted opens in the editor as a draft. Before, it was saved and scanned at once.
- **Excluded keywords match whole words and phrases**, plurals included. Before, a short word also dropped every longer word that contains it. End a word with `*` to keep that behaviour for it. The activity log names the first items a scan dropped.
- Starting many deep analyses by hand (5 or more) says what they cost and asks first.
- One word per thing: the tabs **Not analyzed**, **Useful** and **Not relevant** (were Pending, Liked, Disliked), **Unarchive** (was Move to inbox), **Open PDFs…**, **Import topic** and **Export topic**.
- The lightest text (dates, counts, hints) and the green and amber of scores in the light theme are darker, to be readable at small sizes.
- The topic editor says what its fields do: the description is read by the AI, and the look-back window applies to every scan.

### Fixed

- **Deleted items came back.** The next scan found a deleted item again, added it as new and scored it again. Scans now leave deleted items alone; adding one by hand brings it back.
- **Items published while Scout was closed for longer than a topic's look-back window were never collected.** The next scan now reaches back to the last one, 60 days at most, and each source does so on its own: one that was failing catches up on its gap once it answers again.
- **Cached input was counted at the full price**, so follow-up questions and triage showed a higher cost than Anthropic charges. Cache reads and writes are now priced as they are billed.
- `scout scan` never sent the daily and weekly digests, or what quiet hours and the hourly limit held back, unless the app was also running. It now does, for every channel but the desktop one, whose notifications wait for the app.
- Scout's window now has a content security policy, and Markdown written by a model or in release notes never loads an image: the link is shown instead. Before, an answer could make the window fetch a picture from any server.
- Citation graph scoring was counted as triage in the usage figures.
- Leaving the topic editor with **Ctrl ,** dropped unsaved changes without asking.

## [0.5.1] - 2026-12-24

### Fixed

- On Windows, the window went blank when leaving the inbox (opening Settings, a topic or a citation graph) or switching between the tabs above the item list. Restarting brought it back until the next time. This affected 0.5.0 with a current WebView2.

## [0.5.0] - 2026-12-23

### Added

- **My papers**: work with papers without setting up a topic. Find a paper or drop a PDF, click **Save to My papers**, and read, triage, analyze, ask about, export or send it to Zotero and explore its citations like any item. My papers sits in the sidebar, is never scanned and sends no notifications. With no topic to match, its papers are scored in general, in relation to the subject each one addresses, and show no Relevance score. **Settings → General → My papers** takes an optional note about you, which Value then takes into account, and can run the deep analysis as soon as a paper is saved.
- **Score for** in a citation graph, next to Depth: **Topic** scores each paper for the topic as before, **Starting paper** scores it in relation to the paper the graph starts from, whatever the topic: what it is worth to someone working from that paper, with a reason that says how the two relate. Graphs opened from My papers are always scored this way. Scores against a paper are kept per paper and are not carried over to items.
- **Retry all** for unfinished items: items whose triage or deep analysis failed, and items never scored (no AI provider at the time, a stopped scan). A line above the item list says how many and what went wrong most often, **Show** lists them in an **Unfinished** view, and **Retry all** runs again whatever each one needs, asking first before many of them. Items never scored count when they were found in the last 30 days. Without a working AI provider it leads to the AI settings. Also **Run N unfinished items again** in the command palette.
- A topic's scans try again, on their own, the triage of recent items earlier scans left unscored or that failed for a passing reason, until an item has failed three times in a row, and a failed automatic deep analysis once more.
- **Move to**: move items between topics and My papers from the right-click menu or the selection bar, with their document, analysis, questions and stars. They are triaged again for their new place, and the topic they left doesn't bring them back.
- **Attach a PDF** to any item, for papers whose PDF Scout can't download (sites that only serve browsers, paywalls) or that have no PDF link. An analysis based on the abstract now says why there was no document and offers **Attach the PDF…**. The same action replaces a document that turned out to be the wrong file.
- The inbox search box also finds a certain paper: paste a DOI, an arXiv, PubMed or OpenAlex id, or a link to one (a publisher's page that carries the DOI included), and the list shows the paper if Scout has it, whichever source reported it. **Find online** in the box looks the same text up on OpenAlex; Enter does too when the text is an id or a link, or found nothing here. **Find "…" online** also appears under the search results.
- Find a paper: PubMed ids and links, several ids or links pasted together, **More results** for title searches, several PDFs at once (dropped or picked), and scanned PDFs without a text layer, which are saved under their file name.
- **Explore from here** in a citation graph keeps what the graph scores for, and **Back** returns to the graph you came from. **Score the other N** in the status line scores the papers a stopped or failed run left without a score.
- **Open a PDF…** and **Go to My papers** in the command palette. A DOI, an id or a link typed there offers **Find paper online** first.
- **Get beta versions** in **Settings → General**: also offers beta versions, to try new features before everyone else and help find problems. Turning it on checks for one right away. Betas are GitHub pre-releases and update like any other version; with the setting off, Scout offers regular releases only. Beta updates can reach you from this version on. **Report a problem** in **Settings → About** opens a new issue on GitHub.

### Changed

- In Find a paper, one click adds the paper where you clearly are: the topic you came from (or your only topic), or My papers when you came from there or have no topic. The arrow next to the button lists the other places; with several topics and none in view the button asks. With several results the list stays open after adding one.
- With no topics yet, the empty inbox offers **Find a paper** and **Open a PDF…** next to **New topic**, the scan buttons are hidden, and the setup guide says the topic step can be skipped.
- From a paper in My papers, the reader's **Follow** menu offers **New topic from this paper** and following its citations or its authors in a topic you pick.
- A PDF saved without a match on OpenAlex can be explored and followed like any paper: **Citations** shows the references read from it, and Scout asks OpenAlex about it again each time.
- The update window shows what changed: release notes now carry the changelog of the version.
- A triage that succeeds no longer clears the error of a failed deep analysis.

### Fixed

- Items stored without a PDF link were analyzed from the abstract even after their source started to give one. Scout now works the PDF link out from the item's page where the two go together (arXiv, IACR ePrint, bioRxiv and medRxiv, OpenReview, the ACL Anthology), and a later scan fills in a link the feed has started to give.
- Links to bioRxiv and medRxiv pages, and publisher links ending in `/full`, `.pdf` and the like, now find their paper.
- From My papers, **Send starred items to Zotero** in the command palette sent the starred items of every topic.

## [0.4.0] - 2026-12-22

### Added

- **Find a paper**: look up a paper on OpenAlex by DOI, arXiv id, OpenAlex id, link or title words, from the command palette or from **Search online** when an inbox search finds nothing. Results show the topics a paper is already in; **Add to** a topic adds it as a new item, triaged like any other.
- Papers from PDFs on your computer: drop a PDF on the window or use **Open a PDF…** in Find a paper. Scout reads its DOI or arXiv id, title, abstract and references locally, finds the paper on OpenAlex (or keeps what the PDF says when it isn't there), and when added to a topic keeps a copy of the PDF as the item's document. The file itself is never uploaded.
- Start a topic from a paper: paste a DOI, arXiv id or link in the new-topic box, pick **or start from a PDF**, or choose **New topic from this paper** in the reader's Follow menu, in Find a paper or in a citation graph. The AI drafts the topic from the paper's details and abstract; without AI you get a simpler draft from its OpenAlex keywords. The topic follows the paper's new citations and starts with the paper as its first item.
- **Citation graph**: the papers a paper cites and the papers citing it, 1 to 3 levels deep (the most cited first, up to 80 papers), from **Citations** in the reader, **Explore citations** in the item menu, Find a paper or the command palette. Double-click a paper to add the papers around it. Papers are scored for a topic in the background with its triage model (once per paper and topic, with a cost estimate and a Stop button), and can be added to the topic, explored or followed from the side panel. A PDF OpenAlex doesn't know shows the references it cites.

### Changed

- The OpenAlex rate limits are described as OpenAlex now sets them: a daily budget of $0.10 shared by your network without a key (about 100 searches or 1,000 lookups) and $1 with a free key.

### Fixed

- RSS feeds that attach the PDF as an enclosure, such as the IACR ePrint feed, now give their items a PDF link. When a site only serves the PDF to a web browser, the download error says so.

## [0.3.0] - 2026-12-17

### Added

- Thumbs up / thumbs down on items, in the reader and the item list's right-click menu, with **Liked** and **Disliked** inbox views. A thumbs down offers to archive the item.
- Triage learns from your reactions: new items of a topic are scored with that topic's recently liked and disliked items as examples (up to 8 of each, kept short; no change when there are none).
- **Suggest improvements** in the topic editor: after 5 or more reactions, proposes a better reader profile, keywords and excluded keywords from what you liked and disliked, shown as a diff you can apply or dismiss.
- The same paper or story reported by several sources (same DOI, arXiv id, linked URL or title) is grouped under one item. The inbox shows it once with an "Also on" badge, the reader links each other source (with Hacker News points and comments), and only the first item is triaged, analyzed and notified. Triage is told which other sources covered it.
- **Ask about this** in the reader: ask questions about an item and get answers from its full text (downloaded first if needed; the abstract when there is none, and the answer says so). Uses the deep model, keeps the conversation with the item, and caches the document on Anthropic so follow-up questions are cheap. **Clear conversation** deletes it.
- Follow a paper or an author: on a paper in the reader, **Follow** offers **Follow citations of this paper** and **Follow** for each of its first 10 authors. This adds a **New citations of a paper** or **New work by an author** source (from OpenAlex) to the item's topic, scanned on its schedule. Both can also be added in the topic editor from a DOI, arXiv id, OpenAlex URL or title, or by searching an author's name. They use the OpenAlex API key if one is stored and share OpenAlex's request queue.
- **Add an AI briefing to digests** (per topic, off by default): daily and weekly digests, and per-scan messages with 5 or more items, open with a few sentences from the deep analysis model on the main themes, the items that matter most and anything that looks overhyped. Shown in every channel, shortened before any item is cut where a service limits length, and at the top of the topic's inbox until dismissed. If it fails or takes over 2 minutes, the digest goes out without it. Its cost appears in the usage meter.
- One-click updates: when a new version is out, Scout shows what changed and **Download and install** downloads it, verifies its signature, installs it and restarts. Works on Windows, macOS and the Linux AppImage; `.deb` and `.rpm` installs still link to the release page. Coming from 0.2.x, install 0.3.0 by hand once; later updates are one click.
- **Send to Zotero**: add your Zotero API key in the new **Settings > Integrations** tab, pick a collection, and send items from the reader, the item list's right-click menu, the export menu, or all starred items at once. Papers become preprints or journal articles with their DOI or arXiv id, news, posts, repositories and videos get matching Zotero types, and Scout's tags, Value/Risk scores and TL;DR (as a child note) can come along. Scout marks items already in Zotero and only sends them again when you ask.

## [0.2.1] - 2026-12-15

### Changed

- Choosing AI models no longer requires typing exact model ids: each model field is a dropdown of common models for the provider (with the recommended one marked, and prices filled in), the models the provider itself offers (loaded automatically once a key is stored; embedding and speech models are hidden), and a "Custom model name…" option.

## [0.2.0] - 2026-12-12

### Added

- Optional API keys for OpenAlex, Semantic Scholar, PubMed and GitHub in **Settings → General → Source API keys**, stored in the OS keychain. They raise each service's rate limit (for example, Semantic Scholar no longer depends on the shared keyless pool).
- A rate-limit overview for every source in the documentation.

### Changed

- Two sources of the same kind never query their service at the same time, even within one topic.
- arXiv queries are strictly one connection at a time, and PDF downloads from arxiv.org are paced 3 seconds apart.
- When arXiv answers "rate exceeded", the scan skips its remaining arXiv searches instead of adding to the block.
- RSS feeds are fetched conditionally (ETag / Last-Modified), so unchanged feeds are not downloaded again.
- The shortest scan interval is now 15 minutes, matching the topic editor.
- OpenAlex no longer receives the contact email, which it stopped using in 2026.
- Reddit is labelled best effort: Reddit now blocks most automated access by apps without an approved API application.

### Fixed

- PubMed titles and abstracts with character references such as `&#956;` are decoded correctly.

## [0.1.0] - 2026-12-12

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

[Unreleased]: https://github.com/A-TWJ/scout/compare/v0.6.0...HEAD
[0.6.0]: https://github.com/A-TWJ/scout/compare/v0.5.1...v0.6.0
[0.5.1]: https://github.com/A-TWJ/scout/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/A-TWJ/scout/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/A-TWJ/scout/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/A-TWJ/scout/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/A-TWJ/scout/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/A-TWJ/scout/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/A-TWJ/scout/releases/tag/v0.1.0

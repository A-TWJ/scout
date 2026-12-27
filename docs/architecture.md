# Architecture

Scout is a single desktop process built with [Tauri 2](https://v2.tauri.app). A Rust backend does all the work (fetching, AI calls, storage, scheduling, notifications) and a React UI running in the system webview talks to it through typed Tauri commands and events. The same binary also runs headless as a command-line tool.

```
┌──────────────────────── Scout process ────────────────────────┐
│                                                               │
│  React UI (src/)                 Rust backend (src-tauri/src) │
│  ┌──────────────┐  invoke()   ┌──────────────┐                │
│  │ views/       │ ──────────► │ commands.rs  │                │
│  │ lib/api.ts   │ ◄────────── │              │                │
│  │ lib/store.ts │   events    └──────┬───────┘                │
│  └──────────────┘                    │                        │
│                         ┌────────────┴─────────────┐          │
│                         │ core/                    │          │
│                         │  db · secrets · pipeline │          │
│                         │  scheduler · dispatch    │          │
│                         │  tray · cli · export     │          │
│                         └──┬─────────┬─────────┬───┘          │
│                            │         │         │              │
│                      sources/      ai/      notify/           │
└────────────────────────────┼─────────┼─────────┼──────────────┘
                             ▼         ▼         ▼
                  arXiv, RSS, ...   AI provider  Telegram, email, ...
```

## Repository layout

| Path | Contents |
| ---- | -------- |
| `src/` | The UI: React 19, TypeScript, Tailwind CSS v4. |
| `src/lib/types.ts` | TypeScript mirror of the Rust data types. |
| `src/lib/api.ts` | One typed wrapper per Tauri command, plus event listeners. The only way the UI talks to the backend. |
| `src/lib/store.ts` | App state (zustand): current route, selection, filters, topics, settings, scan status. |
| `src/components/ui.tsx` | Shared UI primitives (buttons, inputs, dialogs, score pills, ...). |
| `src/styles/index.css` | Design tokens for the light and dark themes. |
| `src/views/` | Screens: onboarding, inbox, topic editor, citation graph (`views/graph/`, drawn with [React Flow](https://reactflow.dev) by xyflow, MIT; its in-canvas attribution link is hidden because it would open inside the app window, so it is credited here; the view loads lazily, keeping React Flow out of the startup bundle), settings (AI, notifications, usage). |
| `src-tauri/src/models.rs` | All shared data types, serialized as camelCase JSON. |
| `src-tauri/src/events.rs` | The `EventSink` trait used to report progress to the UI or to stdout. |
| `src-tauri/src/commands.rs` | The Tauri commands behind `api.ts`. |
| `src-tauri/src/core/` | Database, keychain access, scan pipeline, scheduler, notification dispatch, tray, CLI, export, Zotero. |
| `src-tauri/src/sources/` | One module per source kind, plus the registry and document downloads. |
| `src-tauri/src/ai/` | AI providers (Anthropic and OpenAI-compatible), prompts and response parsing. |
| `src-tauri/src/notify/` | One module per notification channel, plus rule checks and message rendering. |

## Modules

### `sources`

Each source kind is described by a `SourceInfo` in the registry: its `kind` id (for example `arxiv`), name, description, category (`research`, `news`, `community`, `code` or `general`), whether it searches with the topic's keywords, and the `FieldSpec`s of its parameters. The UI builds the source settings form from these specs, so adding a source needs no UI code.

`fetch(kind, ctx, params)` returns `NewItem`s. The `FetchCtx` carries the shared HTTP client, the earliest publication date (`since`, from the topic's look-back window), the result limit, the topic keywords and the optional contact email. Every item gets a globally stable `externalId` such as `arxiv:2401.01234`, `doi:10.1000/xyz` or `hn:123`.

Two kinds follow one OpenAlex entity instead of searching: `citations` (works citing a paper) and `author` (works by an author). They share OpenAlex's lock and API key. `resolve_paper` and `search_authors` find the ids to follow, and `core/follow.rs` adds such a source to a topic without duplicates.

OpenAlex also answers on-demand lookups (`search_works`, `lookup_work`, `get_works`, `works_by_dois`, `citing_works`). They return `WorkRecord`s, an item plus its OpenAlex id, year, citation count, referenced works and keywords, and batch up to 100 ids in one request. All of them hold the same OpenAlex lock as scans.

`download_document` fetches a PDF for deep analysis and returns nothing when a URL turns out to be a landing page rather than a document.

### `ai`

An `AiClient` wraps one `ProviderConfig` (kind, base URL, triage and deep models, prices) and its key. Two wire formats are supported: the Anthropic Messages API, and the OpenAI-compatible Chat Completions API used by OpenAI, OpenRouter, Ollama, LM Studio and many others.

- `triage` reads the title, abstract and metadata of one item and returns relevance, Value, Risk, a one-line summary, a short reason and tags. It uses the cheaper triage model. When the reader has rated items of the topic, up to 8 liked and 8 disliked examples (short title and summary lines, from that topic only) are appended to the system prompt as calibration.
- `analyze` reads the full document when one is available (native PDF input on Anthropic when enabled, extracted text otherwise, the abstract as a last resort) and returns the full `Analysis`. It uses the deep model.
- `ask` answers a free-text question about one item from the same document input as `analyze`, plus the earlier analysis and the last few questions and answers. The answer is Markdown, not a tool call. On Anthropic the item and document sit in a cached block at the start of the conversation, so follow-up questions read them from the prompt cache. Conversations are stored per item (`item_chat` table, deleted with the item).
- `generate_topic` turns one sentence into a complete draft `Topic` using the list of available sources. `generate_topic_from_paper` does the same from one paper's metadata and abstract, with the deep model.
- `briefing` writes a short plain-text briefing for a digest from its items' titles, scores, summaries, tags and red flags (bounded, most valuable first), with the deep model. Dispatch prepends it to the message with `notify::add_briefing`; channels with length limits cut the briefing, never the item list.
- `suggest_topic` proposes a new reader profile, keywords and excluded keywords from the topic's liked and disliked items (`TopicSuggestion`). Nothing is saved: the editor applies it to the draft.
- `test` and `list_models` back the provider settings screen.

Item and document text is passed to the model as untrusted content to evaluate, never as instructions. Every call reports its token `Usage`, which feeds the cost meter.

### `notify`

Each channel kind is described by a `ChannelInfo` with its fields and Markdown setup help. Secret fields are stored in the keychain. `qualifies(rules, item)` checks an item against a topic's thresholds, `build_message` renders a `Message` (title, plain text, Markdown, HTML) from the message template, and `send` delivers it through one channel, which picks the format it supports best.

### `core`

- **Database**: a single SQLite file (bundled SQLite, no external server) holding topics, items, AI results, channels, provider configs, settings, logs and usage records.
- **Secrets**: API keys and secret channel fields live in the OS keychain (service `app.scout.desktop`: Windows Credential Manager, macOS Keychain, Secret Service on Linux). If no keychain is available, they fall back to a table in the local database with a one-time warning. Secret values are never sent to the UI.
- **Paths**: the data folder is `<OS data dir>/Scout`, or `SCOUT_HOME` if set. It holds `scout.db` and the `documents` folder.
- **Pipeline**: the scan of one topic (below).
- **Scheduler**: scans each enabled topic every `scanIntervalMinutes`, runs digests at their hour and weekday, and reports the next scan time.
- **Dispatch**: groups qualifying items per topic and mode, applies quiet hours and the hourly rate limit, and sends to the topic's channels.
- **Tray, autostart, single instance**: Scout keeps running in the tray when the window is closed (if enabled) and only one instance runs at a time.
- **CLI**: `scout scan`, `scout topics` and `scout backup` reuse the same core with an `EventSink` that prints to stdout.
- **Backup** (`core/backup.rs`): a zip with a manifest, a `VACUUM INTO` snapshot of the database (secrets removed) and the documents folder. A restore is unpacked into `restore-pending` beside the live data, its document paths are rewritten for this computer, and `Core::open` swaps it in before the database is opened at the next start, moving the previous data to `before-restore-<time>`.
- **Document reader** (`src/views/reader/`): PDF.js (the legacy build, with its worker, fonts and decoders bundled; see `vite.config.ts`) draws pages on a canvas with a selectable text layer. The bytes come from the `read_document` command, which only ever serves a file Scout keeps as an item's document; the webview has no file access of its own. Highlights and notes are rows of `annotations` (page, quote, rectangles as fractions of the page, comment), never written into the PDF.
- **Questions with context** (`core/ask.rs`): `AskOptions` carries the selected passage and, only when the reader chose them for that question and the matching setting is on, searches for OpenAlex (`plan_lookup` proposes them with the active provider's triage model; the reader approves) and web search (Anthropic's `web_search` server tool, `ai/anthropic.rs`). What an answer was given from the network is stored with it (`item_chat.sources_json`). For questions a PDF's text is sent page by page (`ai/pdf.rs: paged`) so answers can cite pages.
- **The assistant acting on the document** (`ai/actions.rs`, `src/views/reader/pdf.ts: locate`): a question asked beside the open document carries `AskOptions.view` (the page on screen), sent to the model as a `<reader_view>` line. The answer may then end with a `<document_actions>` block, one JSON object per line: `show` (go to a place and point at it) or `highlight`, `underline`, `box`, `note`, each naming a passage by page and quote. This is plain text in the answer, not provider tool calling, so it is one request and works the same with every provider. `actions::split` takes the block out of the text and checks it; the actions are stored with the answer (`item_chat.actions_json`). The reader does them: `locate` finds the quote in PDF.js's text of the page (comparing letters and digits only, looking on neighbouring pages too) and returns line rectangles like a selection's. Marks are ordinary `annotations` rows with `author = 'assistant'`, `style` (`fill`, `underline`, `strike`, `box`, `circle`, `arrow`) and the answer's id in `chat_id`, which is what **Undo** removes. A quote that is not letter for letter the page's is still found by its start and end, or with a few letters wrong (`pdf.ts: nearly`). With `"target": "figure" | "table" | "equation"` the quote is a caption or an equation number and the thing is taken as a whole: `layout.ts` reads the page (its lines of text grouped into columns and running text, and its pixels drawn off screen at one pixel a point) and grows a box from the caption, or around the number, until running text, another caption or a wide gap. Without `view` the model is told not to write the block, and one written anyway is dropped.
- **PDFs from sites that only answer a browser** (`fetch_window.rs`): a download refused with a browser check (`cf-mitigated: challenge`) or a 403 is a `NeedsBrowser` error, which `reader_document` passes on as `needs_browser`. On **Open document** the UI then calls `fetch_document_in_window`: a second webview window opens on the site (the item's page, or the front page of the PDF's host), an initialization script in it asks for the PDF every few seconds and, once the answer is one, saves it as a blob download, which the window's `on_download` hook directs to a file in the topic's documents folder. `docs::adopt` checks that it is a PDF and makes it the item's document. The page in that window is remote content: no capability names it, so it cannot call any command. It is never used by scans or the CLI.
- **Drawings**: a line drawn with the reader's pen is a list of points as fractions of the page; lines drawn one after another on a page are one `annotations` row of kind `drawing` (`strokes_json`), whose rectangle is the box around them.
- **Scanned documents** (`core/ocr.rs`, `page_text`): a page with no text of its own (`pdf.ts: isScanned`) can be read by Scout. The reader draws the page off screen and sends its grey pixels with `recognize_page` (a raw request body); the `ocrs` engine finds the words, in overlapping pieces because its detector shrinks a whole page too far, and recognises them line by line. What was read is kept per page in `page_text` and becomes the page's text everywhere: the selectable layer over the image (`PdfPane: layRead`), `locate`, and, for a provider that is not sent the PDF itself, the document text of a question (`AskExtra.recognised`, answer marked `recognised-text`). The two model files are fetched once by `prepare_ocr`, checked against fixed SHA-256 sums and kept under `models/` in the data folder; they are not in the installer and not in backups.
- **Removed items**: the `moved_out` table records what the reader moved out of a topic or deleted, so `items::insert_new` does not bring it back with a scan; adding an item by hand clears the record.
- **Providers per job** (`providers::client`): triage and graph scoring use `Settings.triage_provider` when set, everything else the active provider. `providers::scans_may_spend` is where a scan stops once the monthly budget is used up, when the reader asked for that.
- **Zotero** (`core/zotero/`): `map.rs` turns an `Item` into a Zotero Web API item (type per source, creators, DOI or arXiv id, tags, child note) and parses Zotero's write answers; `api.rs` checks keys, lists collections and creates items in batches of 50 with a write token, paced and honouring `Backoff` and `Retry-After`. The key is in the keychain, the options in `Settings.zotero`, and the `zotero_items` table remembers the Zotero key of each item sent (deleted with the item).
- **Papers** (`core/papers.rs`, `core/pdf_meta.rs`): **Find a paper** looks papers up on OpenAlex by id or title words and marks where each already is in the inbox. `read_local` reads a PDF from the user's computer with local heuristics (`pdf_meta`: DOI or arXiv id, title, abstract, year, references) under a `file:<sha256 prefix>` id, and `resolve_local` matches it on OpenAlex. `add_to_topic` stores a paper as a new item (copying a local PDF into the topic's documents folder as its document) and triages it. `PaperRef` names a paper by item, typed reference, file path or found `Paper`; `topic_ops::generate_from_paper` turns one into a draft topic (a skeleton from OpenAlex keywords, refined by AI when a provider is set up, plus a citations source). In the UI, `hooks/useFileDrop.ts` listens for Tauri's drag-and-drop events and opens Find a paper on the first PDF dropped on the window.
- **My papers**: papers saved without a topic are items of one built-in topic row with `kind: "library"` (`Topic::library`, created by `topics::library` the first time it is asked for). `topics::list` leaves it out, so the scheduler, digests, the CLI and the topic list never see it; `topic_ops` refuses to edit or delete it (only `update_library` sets its reader profile and analysis on save) and `scan_now` to scan it. Everything that works on an item (triage, analysis, questions, documents, export, Zotero, citation graphs) finds it through `topics::get` like any topic, and `ai/prompts.rs` swaps the topic wording for a reviewer in the paper's own field. The UI keeps it apart from the topics (`library` in the store; `places` joins the two). `items::move_to` moves items, with their copies, between any two of these places, and notes them in `moved_out` so the scans of the topic they left skip them; `item_ops::move_items` moves their documents along.
- **Unfinished items**: a failed triage or analysis leaves `error` on the item, with `error_kind` (0 may pass on a retry, 1 needs the user to fix a setting, 2 the item can't be done; from `AiError::failure_kind`) and `error_tries`. `items::unfinished` lists what can be run again, with the items found in the last 30 days and never scored in a place that scores what comes in; `jobs::run_unfinished` runs them on demand, and each scan (`pipeline.rs`, `items::AutoRetry`) takes on up to 50 of its topic's: only the work the topic does on its own, items of its look-back window, kind 0, and a failed triage three times in a row at most (an analysis twice).
- **Documents**: `docs::ensure` downloads an item's PDF, working the link out from the item's page (`sources::pdf_url_for`) when none was stored, and `papers::attach_document` takes a PDF from the user's computer instead. An analysis made from the abstract keeps why in `Analysis.doc_note`.
- **Citation graphs** (`core/graph.rs`): `build` grows a graph around a seed paper in rounds, two OpenAlex requests per round however many papers it expands (works citing any of them, most cited first, and the works they cite, ranked by how many of them cite each), with caps per round and 80 papers in all. A PDF OpenAlex does not know gives a references-only graph, its parsed references looked up by DOI. `annotate` fills in the topic's scores from its items or the `paper_cache` table (papers seen in graphs, per topic, with their triage), and `score` triages the rest in the background, reporting through `scout://graph-scores`. Adding a cached paper to the topic reuses its triage. With `GraphBasis::Paper` ("Starting paper": the reader's choice in a topic, always in My papers) the papers are scored against the graph's seed instead: `ai::triage_related` sends the seed with each paper, no topic, and the scores are kept per seed in `paper_relation`, never carried over to items.
- **Updates**: `check_updates` asks the GitHub releases API for the latest version (with **Get beta versions** on, the newest of the recent releases, pre-releases included) and whether this copy can install it in place (`installable`: Windows, macOS and the Linux AppImage, not `.deb`/`.rpm`). `prepare_update` then hands that release's own `latest.json` to the Tauri updater plugin, which verifies the download against the public key in `tauri.conf.json`; the UI installs it and restarts through the process plugin. Otherwise it links to the release page.

## Data flow of a scan

```
 schedule / "Scan now" / scout scan
          │
          ▼
 1. collecting   for each enabled source of the topic: fetch(kind, ctx, params)
          │      ─ drop items older than the look-back window
          │      ─ dedupe by (topic, externalId)
          │      ─ link copies of the same work/story (DOI, arXiv id, URL, title)
          │        to their primary item (core/grouping.rs)
          │      ─ drop items matching an excluded keyword
          │      ─ store new items
          ▼
 2. triaging     if autoTriage: one cheap AI call per new item
          │      → relevance, Value, Risk, one-liner, tags
          ▼
 3. downloading  per downloadPolicy: all | relevant (relevance ≥ downloadMinRelevance) | manual
          ▼
 4. analyzing    if autoAnalyze and triage Value ≥ analyzeMinValue:
          │      deep analysis of the full document → Analysis
          ▼
 5. notifying    items that pass the topic's rules (minValue, maxRisk, mustReadOnly)
                 → instant / per-scan message now, or queued for the daily/weekly digest
                 → quiet hours and max notifications per hour applied
                 → each selected channel
```

AI calls run in parallel up to the `aiConcurrency` setting. Progress is reported through the `EventSink`:

| Event | Payload | Used for |
| ----- | ------- | -------- |
| `scout://scan-status` | `ScanStatus` (running, topic, phase, done/total, next scan) | progress bar, tray |
| `scout://items-changed` | `{ topicId }` | refreshing the inbox |
| `scout://busy-items` | item ids with an AI call in flight | spinners on rows |
| `scout://log` | `LogEntry` | the log view |
| `scout://navigate` | `{ itemId?, topicId? }` | opening an item from the tray or a notification |
| `scout://graph-scores` | `GraphScores` (run, topic, scores so far, done) | scores appearing on a citation graph |

Triage and deep analysis can also be requested by hand for any item (`triageItems`, `analyzeItems`), and `openDocument` downloads a document on demand.

## Scores

Every item ends up with up to three scores from 0 to 100: **relevance** (is it on topic), **Value** (how useful to this reader, judged against the topic's reader profile and value criteria) and **Risk** (credibility risk: hype, weak evidence, unrealistic assumptions, judged with the risk criteria). The item list shows the best available scores: those from the deep analysis if it exists, otherwise the triage scores, which the UI marks as approximate. See [topics.md](topics.md#how-scoring-works).

## Contracts

- `models.rs` ⇄ `types.ts`: the data types. Change both together.
- `commands.rs` ⇄ `api.ts`: command names and argument names. Tauri converts the camelCase argument keys in `api.ts` to snake_case Rust parameters.
- The public functions listed at the top of each backend module's `mod.rs` are what `core` calls. Keep their signatures stable.

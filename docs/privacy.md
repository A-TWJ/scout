# Privacy

Scout is local-first. There is no Scout account, no Scout server, no analytics and no telemetry. The only network traffic is what is needed to do the job you configured.

## What stays on your computer

- **Everything Scout stores**: topics, items, scores, analyses, your questions about items and their answers, downloaded documents, notification channels, provider settings, logs and usage records. They live in a SQLite database (`scout.db`) and a `documents` folder inside Scout's data folder:

  | OS | Data folder |
  | -- | ----------- |
  | Windows | `%APPDATA%\Scout` |
  | macOS | `~/Library/Application Support/Scout` |
  | Linux | `~/.local/share/Scout` (or `$XDG_DATA_HOME/Scout`) |

  Papers you look up for a citation graph are cached in the same database, per topic: unscored ones for a week, scored ones (with their scores) until you delete the topic.

  Settings shows the exact path. Set the `SCOUT_HOME` environment variable to use a different folder, and change the download folder for documents in Settings.
- **PDFs you open or drop on Scout**: Scout reads them on your computer. The file and its full text are never uploaded. Adding such a paper to a topic copies the PDF into the topic's documents folder; your original is left alone.
- **Secrets**: AI API keys, source API keys, the Zotero API key and secret channel fields (bot tokens, passwords, webhook URLs marked secret) are stored in your operating system's keychain: Windows Credential Manager, macOS Keychain, or the Secret Service (GNOME Keyring, KWallet) on Linux. They are never written to the logs or any export.

  If no keychain is available (for example on a headless Linux machine without a Secret Service), Scout falls back to storing secrets in its local database and logs a warning once. They then sit unencrypted in `scout.db`, protected only by your file permissions, so prefer a system with a working keychain.

## What leaves your computer, and to whom

| Destination | What is sent | When |
| ----------- | ------------ | ---- |
| **Sources** you enabled (arXiv, OpenAlex, Reddit, ...) | Search requests with the topic's keywords or the queries and feeds you configured, and Scout's User-Agent. If you set a **contact email** in Settings, it is added to Scout's User-Agent on these requests and passed to OpenAlex, Crossref and PubMed, which ask for one, so they can contact you about heavy use instead of blocking you. | Every scan, and when you preview a source. |
| **OpenAlex** (`api.openalex.org`), for papers you look up | What you type in **Find a paper**, including the text of the inbox search box when you click **Find online** there, or press **Enter** on a DOI, an id or a link or on words that found nothing in your items (typing in that box alone only searches your own items); for a PDF, the DOI or arXiv id printed in it, and its printed title when there is no id or OpenAlex doesn't know it (never its file name); for an item you follow, explore or start a topic from, its DOI, arXiv id or title; for a citation graph, the OpenAlex ids of its papers, and for a PDF OpenAlex doesn't know, the DOIs and arXiv ids of its references; your OpenAlex API key if one is stored. | When you search in Find a paper or from the inbox search box, open or drop a PDF, start a topic from a paper, follow a paper or author, or open or expand a citation graph. |
| **Document hosts** | A request for the PDF or page of an item. | When a document is downloaded (per the topic's download policy, or when you open or analyze an item). |
| **Document hosts, in a browser window** | What a browser sends when it visits the site: the request for the item's page and its PDF, and the cookies that site set in Scout's own web view before (a passed browser check, a sign-in you did there). | Only when you click **Open document** on an item whose site gave the PDF to nothing but a browser. The window shows the site while it loads, and its page cannot reach Scout's data or commands. |
| **Unpaywall** (`api.unpaywall.org`) | The DOI of a paper and your contact email, which the service requires. | When a document is wanted for a paper with a DOI and Scout could not get a PDF from the item's own link. Only with a contact email set; turn it off with **Look for open-access PDFs** in Settings → General. |
| **Your AI provider** | Topic description, reader profile, scoring criteria and item metadata and abstracts, with the titles and one-line summaries of up to 8 items you marked useful and 8 you marked not relevant in that topic; for deep analysis, the document itself; for questions about an item, your question, the recent earlier questions and answers about that item, its deep analysis and its document; for a diagram you asked the assistant to draw on a page, a picture of the diagram with the part of the page around it, once (unless **Let the model look at diagrams it draws** is turned off in Settings → AI providers); for drafting a topic, your description; for **Suggest improvements**, the topic's name, description, profile and keywords and up to 20 useful and 20 not relevant items; for a digest briefing, the topic description and reader profile and, for up to 30 items of the digest, their title, source, scores, read priority, TL;DR or one-liner, tags and up to two red flags; for a topic from a paper, the paper's title, authors, venue, year, OpenAlex keywords, citation count and abstract; for scoring a citation graph, the same as triage for each paper that is not yet an item of the topic, or, when it is scored against the **Starting paper**, the title, authors, venue, year, OpenAlex keywords and abstract of the paper the graph starts from, with those of each paper around it, and no topic details. For papers in My papers there is no topic description or criteria to send: the item details go with a fixed prompt in their place, and with what you wrote under **About you** for My papers, if anything. From a PDF on your computer, only the title and abstract Scout read from it can reach these prompts (when OpenAlex doesn't know the paper or has no abstract for it), or its file name when Scout can't read a title; the whole PDF is sent only once it is an item's document, for deep analysis and questions, like any other document. | Triage, deep analysis, questions you ask in the reader, topic drafts (from a description or a paper), Suggest improvements, digest briefings (only for topics where you turned them on), citation graph scoring, Test and List models. |
| **OpenAlex**, for the assistant's lookups | The search terms you approve for a question: Scout shows them before sending, and you can change or remove them. | Only with **Related papers from OpenAlex** turned on in Settings → AI providers (off by default), **and** its switch turned on in Ask for the item you are reading, when you send a question. |
| **The web, through your AI provider's search** | Search terms your AI provider writes for a question. Scout does not see or approve them beforehand, and they can contain words from the document you are reading. The provider and its search partner see them; Scout itself fetches nothing. | Only with **Web search by your AI provider** turned on in Settings → AI providers (off by default), **and** its switch turned on in Ask, when you send a question. Anthropic's API only. |
| **Your notification channels** | The rendered message: topic name, item titles, scores, summaries and links, and the digest briefing when one was written. | When items qualify for notification, and when you press Test. |
| **Zotero** (`api.zotero.org`) | Your Zotero API key; for each item you send, its title, authors, abstract, URL, publication and found dates, venue, DOI or arXiv id, and, if enabled, Scout's tags, Value and Risk scores and the TL;DR as a note; the target collection. When you check the key or open Settings > Integrations, a request for the key's account and your collection names. | Only when you send items, check the key or load collections. Nothing is sent if no key is stored. |
| **The ocrs project's file store** (`ocrs-models.s3-accelerate.amazonaws.com`) | A request for the two files Scout's text recognition runs on (12 MB). Nothing about you or your documents. | Once, the first time you click **Read the text** on a scanned document. Each file is checked against a known checksum before it is kept. |
| **GitHub** | A request for the latest Scout release (with beta versions on, the list of recent releases) and its update manifest (`latest.json`); then the download of the new version. | Update check, if enabled in Settings or when you press Check now; the download only when you click Download and install. |

With a **local model** (Ollama, LM Studio) the AI step never leaves your machine.

Each third-party service handles what it receives under its own privacy policy. In particular, read your AI provider's data-use terms; most API offerings do not train on API traffic by default, but check.

## The assistant and the network

Questions about an item are answered from the item: its document, abstract and earlier analysis go to your AI provider, as the table above says, and nothing else is consulted. Two things can widen that, each behind its own setting that is off until you turn it on, and each chosen again per item with a switch in Ask that always starts off: a lookup of related papers in OpenAlex, where you approve the search terms, and your AI provider's web search, where the provider writes them. The search terms for OpenAlex are proposed by the same AI provider that answers your questions (one more request to it, with the question, the passage you selected and the item's title and abstract), never by a provider you chose for triage only. An answer that used either is marked "This answer used the network" with every search, whether or not it found anything, and the papers or pages it was given, and each search is written to the activity log. A web search never runs more than three searches for one answer. Triage, deep analysis, briefings and citation graph scoring never use either. What a lookup or a web search returns is treated like the document itself: as text to read, never as instructions.

A question asked beside the open document also tells the provider which page you are on, so that "this page" means something and the assistant can show or mark a place when you ask it to. The assistant answers with the words of the passage, and Scout finds them in the document and draws the pointer or the mark on your computer: no screenshot, position or drawing goes to the provider, and its marks are stored with your own, in Scout's database.

Reading a scanned document (**Read the text**) happens on your computer: the pages are not sent anywhere, and the text Scout recognised is stored in its database with the item. From then on it is the document's text, so it goes to your AI provider with a question like the text of any other document.

Highlights, notes and drawings you make in the document reader are stored in Scout's database on your computer. The text of a highlight you ask about is sent to your AI provider with the question.

## What the window may load

Scout's window only loads Scout's own files. A content security policy stops it from fetching scripts, styles, images or anything else from the internet, and Markdown written by an AI model or in release notes is shown without loading images: an image appears as a link you can choose to open in your browser. All network traffic listed above is made by Scout's backend, not by the page.

## Backups

A backup (Settings → General → Backup, or `scout backup`) is a zip file on your computer with the database and, if you choose, the downloaded documents. It holds everything listed under [What stays on your computer](#what-stays-on-your-computer) except secrets: API keys and channel secrets are not in it, also when they were kept in the database for lack of a keychain. Scout sends a backup nowhere; where you keep the file is up to you.

## Removing your data

- Delete items or whole topics in the app; this removes their rows from the database.
- Delete a provider or channel to remove its stored key or secrets from the keychain.
- To remove everything, uninstall Scout, delete its data folder (shown in Settings) and, if you like, remove the keychain entries of the service `app.scout.desktop`.

## Exports

Topic exports (JSON) and item exports (Markdown, BibTeX, CSV, JSON) contain no secrets. Item exports do contain summaries and scores, so treat them like any document you share. The same goes for items sent to Zotero: they follow your Zotero library's sharing settings.

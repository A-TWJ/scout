# Topics

A **topic** is one thing you want to follow: a research field, a technology, a market, a company, an open-source project. Each topic has its own sources, scoring rules, automation and notification rules, and its own section in the inbox.

## Creating a topic

The fastest way is to describe it in one sentence and let your AI provider draft it. The draft is not saved until you press **Save**, so edit freely. You can also start from an empty topic, or import one (see [Sharing topics](#sharing-topics)).

Good descriptions say **what** to follow and **who you are**:

- "Practical advances in retrieval-augmented generation that a small team could deploy, not leaderboard chasing."
- "Regulatory news about the EU AI Act that affects a mid-size SaaS company."
- "New releases and notable discussions around the Bevy game engine."

### Starting from a paper

If one paper sums up what you want to follow, start from it. Paste its DOI, arXiv id or link in the description box (the button changes to **Set up from this paper**), or click **or start from a PDF** and pick a PDF on your computer (also offered in onboarding). You can also pick **New topic from this paper** in the reader's **Follow** menu, in the **…** menu of a paper in [Find a paper](#finding-a-paper), or on a paper in a [citation graph](#exploring-citations).

Scout looks the paper up on OpenAlex and drafts a topic for following its line of work: the problem it addresses, its methods, follow-up work and competing approaches. The AI reads the paper's title, authors, venue, year, OpenAlex keywords and abstract (one deep-model call). Without an AI provider, or if the call fails, you still get a simpler draft: named after the paper, with up to 12 of its OpenAlex keywords and keyword searches on arXiv and OpenAlex. Either way the topic uses research scoring and, when OpenAlex knows the paper, gets a **New citations of a paper** source for it. When you save, the paper becomes the topic's first item (with your PDF as its document, if you started from one).

A PDF that OpenAlex doesn't know (or can't be asked about) has no OpenAlex keywords, so without AI the draft has no keywords and its sources would find nothing: Scout says so, and you add keywords before saving. A PDF whose title Scout can't read is not sent to the AI for the draft; the draft is named after the file, which you can change. If you have unsaved changes to a topic open, Scout asks before replacing them with the new draft.

## Topic settings

### Basics

| Setting | Meaning |
| ------- | ------- |
| Name, icon, color | How the topic appears in the sidebar and in notifications. |
| Description | Your main statement of the topic. |
| Reader profile | Who you are and what is valuable to you. **Value scores are measured against this**, so be concrete: your role, what you already know, what you would act on. |
| Keywords | Search terms used by every source that searches by keyword (most of them). A few precise terms work better than many vague ones. |
| Excluded keywords | Items whose title or abstract contains one of these are dropped before triage, so they cost nothing. |
| Enabled | Disabled topics are not scanned on schedule. |

### Scanning

| Setting | Default | Meaning |
| ------- | ------- | ------- |
| Scan interval | 360 min | How often the topic is scanned while Scout runs. The minimum is 15 minutes. |
| Look-back window | 14 days | Only items published within this many days are collected, on every scan. After Scout was closed or offline for longer than this, the next scan reaches back to the last scan that collected (60 days at most), so nothing published in between is lost. Each source keeps its own mark, so one that was failing catches up once it answers again. |
| Max results per source | 50 | Upper limit of items each source returns per scan. |

### Sources

A topic has any number of sources, each with a label, an on/off switch and its own parameters. Sources that search by keyword use the topic's keywords unless you give them their own query. Use **Preview** to run a source once without saving anything, and **Test topic** (below) to run them all. All sources and their parameters: [sources.md](sources.md).

### Scoring

| Setting | Meaning |
| ------- | ------- |
| Kind | `research`, `news` or `general`. Picks the base wording of the scoring rubric: research leans on methods and evidence, news on sourcing and substance. |
| Value criteria | Extra guidance on what makes an item valuable to you, on top of the reader profile. |
| Risk criteria | What counts as a credibility problem in this field, for example "results only in simulation", "vendor benchmark without methodology", "no code or data". |

### Automation

| Setting | Default | Meaning |
| ------- | ------- | ------- |
| Auto triage | on | Triage every new item right after collection. |
| Auto analyze | off | Run the deep analysis automatically for items whose triage Value is at least the threshold. |
| Analyze when Value ≥ | 75 | Threshold for auto analyze. |
| Download documents | relevant | `all`: download every document; `relevant`: only when triage relevance is at least the threshold; `manual`: only when you open or analyze an item. |
| Download when relevance ≥ | 50 | Threshold for the `relevant` policy. |

Deep analysis costs much more than triage, so start with auto analyze off, look at what triage gives you, then turn it on with a high threshold.

### Notifications

| Setting | Default | Meaning |
| ------- | ------- | ------- |
| Enabled | on | Send notifications for this topic. |
| Channels | none | Which of your channels to use. |
| Min Value | 60 | Only items with at least this Value. |
| Max Risk | 60 | Only items with at most this Risk. |
| Must-read only | off | Only items the deep analysis marked as must-read. |
| Mode | per scan | `instant`: one message per item as soon as it is scored; `per scan`: one message per scan listing all qualifying items; `daily` or `weekly`: a digest. |
| Digest hour / weekday | 8:00 / Monday | When daily and weekly digests are sent (local time). |
| Add an AI briefing to digests | off | Open daily and weekly digests (and per-scan messages with 5 or more items) with a short briefing from the deep model. See [Notifications](notifications.md#ai-briefing). |

Global options (quiet hours, rate limit, message template) are in Settings. See [notifications.md](notifications.md).

## How scoring works

Scout scores in two stages, to keep costs low.

**1. Triage** (every new item, cheap model). The model reads the title, abstract and metadata and returns:

- **Relevance** 0-100: is this on topic at all?
- **Value** 0-100: how useful is it to *this reader*, given the reader profile and value criteria?
- **Risk** 0-100: how much should you doubt it? High for hype, weak or missing evidence, unrealistic assumptions, marketing dressed as research, unverifiable claims.
- a one-line summary, a short reason and tags.

Triage scores are shown as approximate (they come from the abstract only).

**2. Deep analysis** (on demand or automatic, stronger model). The model reads the full document when one is available, otherwise the extracted text or the abstract, and returns:

- Value, Risk and relevance, plus **novelty** and **evidence quality** when they apply,
- **maturity**: idea, simulation, prototype, production, survey, news, opinion...
- **read priority**: must-read, skim or skip,
- a TL;DR, why it matters to you, a Markdown summary and key points,
- the main **claims**, **red flags** and a **risk breakdown** by factor,
- **actionable ideas** and **questions to verify**,
- what it was based on: full document, extracted text or abstract.

Once an item is analyzed, its analysis scores replace the triage scores everywhere.

Value and Risk are independent: a high-Value, high-Risk item is interesting but needs checking; a low-Value, low-Risk item is solid but not for you. A good default inbox view is "Value high, Risk low".

The scores are an AI's judgement, not a fact. Use them to decide what to read first, not what to believe.

### Excluded keywords

Items with an excluded word or phrase in their title or abstract are dropped before any AI call. A keyword matches whole words, with plurals: `sensor` drops "sensor" and "sensors", not "sensory". End a word with `*` to also drop every longer word that starts with it (`nano*`). Case does not matter. The activity log names the first items each scan dropped, and **Test topic** lists them before you save.

### Test topic

**Test topic**, at the bottom of the topic editor, asks every enabled source with the topic exactly as it stands in the editor (keywords, exclusions, look-back window, result limits), without saving anything and without using AI. It shows how many items each source returned and which sources failed, what the excluded keywords dropped, how many items are already in the topic, and what a scan would add, with what scoring them is likely to cost from what a triage has cost you lately. **Score the first 5** runs the quick triage on a few of them, so you can see how the profile and criteria judge them before a scan scores hundreds; that costs what five triages cost, and nothing is stored.

### Duplicating, exporting and importing

The topic's name above its list is a menu: **Edit topic**, **Scan now**, **Mark all read**, **Duplicate topic** and **Export topic** (the same is in the right-click menu of its sidebar row). **Duplicate topic** opens a copy in the editor, and **Import topic…** (the **+** next to *Topics*, or the command palette) opens a topic from a file or pasted JSON the same way: nothing is created or scanned until you save it. An exported topic holds its setup only: no items, no API keys, no notification channels.

## Teaching Scout your taste

**Reactions.** Every item has a thumbs up (useful, **Y**) and a thumbs down (not relevant) in the reader, under **…** in the bar shown for several selected items, and in the item list's right-click menu. **N** marks the selected items not relevant and archives them in one go. Rated items show a small thumb in the list. A thumbs down offers to archive the item too. Click the same thumb again to remove the reaction.

Reactions calibrate future triage of the same topic. When new items are triaged, the prompt includes up to 8 of the topic's most recently liked and up to 8 most recently disliked items (title plus the triage one-liner, each cut to a short line) as examples of what you found useful or not. Reactions never cross topics: a topic only ever sees its own. With no reactions the prompt is unchanged. The examples add at most about 1,200 input tokens to each triage call, and are the same for every item of a scan, so providers with prompt caching (Anthropic) charge little for them after the first item. Deep analysis does not use them.

**Suggest improvements.** Once a topic has at least 5 reactions, **Suggest improvements** in the topic editor's *Your profile* section asks the deep model to propose a better reader profile, keyword list and excluded keyword list from up to 20 liked and 20 disliked items. The proposal is shown as a diff (removed text and keywords in red, added in green) with a short rationale. **Apply to topic** copies it into the editor, where you can still adjust it before **Save changes**; **Dismiss** discards it. Excluded keywords that appear in an item you liked are never proposed. Each suggestion is one deep-model call and is counted in the usage meter under the topic.

## The inbox

Views: all, unread, starred, must-read, analyzed, not analyzed, useful, not relevant, archived, and **Unfinished** while something is. You can filter by minimum Value and maximum Risk, search (every word must match the title, authors, venue, source, tags or summaries) and sort by publication date, fetch date, Value or Risk. The same paper or story reported by several sources is shown once, with an **Also on** line listing the other sources (see [Same story from several sources](sources.md#same-story-from-several-sources)). Items can be starred, rated with a thumbs up or down (see [Teaching Scout your taste](#teaching-scout-your-taste)), marked read, archived or deleted, exported as Markdown, BibTeX, CSV or JSON, and sent to Zotero (see [zotero.md](zotero.md)).

**Unfinished items.** Some items end up without the scores they should have: the AI provider was down or overloaded, a request timed out, the key ran out of credit, no provider was set up when a scan found them, or a scan was stopped. While a topic (or My papers) has such items, a line above its list says how many and what went wrong most often. **Show** lists them (the **Unfinished** view, next to **All**), and **Retry all** runs them again in one click: the triage or the deep analysis that failed, and a triage for what was found in the last 30 days and never scored. Ten or more deep analyses, or 200 or more triages, ask first. Without a working AI provider the button is **Set up AI** instead. In **All items** it covers everything; **Run N unfinished items again** in the command palette does the same.

A topic's next scans also try again, on their own, what the topic does automatically: the triage of items found within its look-back window that were left unscored or failed for a passing reason (overload, network), until an item has failed three times in a row, and, with automatic deep analysis on, a failed analysis once more. A failure that needs you (a wrong key, no credit) waits for **Retry all**. An item that can't be done at all (a document too large for the model, a request the model declined) keeps its error on its row and is not counted as unfinished; open it to see why. Archived items are left alone, and so are unscored items of a topic whose automatic triage is off.

**Reading a document.** **Open document** (or **O**) opens an item's PDF in Scout's own reader: scroll or type a page number, zoom with **−** and **+** (**Fit** fits the width), and select text as in any PDF viewer. Scout remembers the page you stopped on. **Open in the system viewer**, in the reader's header and in the item's **…** and right-click menus, hands the file to your usual PDF program instead. Documents that are not PDFs (a saved web page) always open that way.

**Sites that only answer a browser.** Some sites give a PDF to a web browser and to nothing else: they run a check first that only a browser passes (IACR ePrint does), or refuse what is not one. A scan cannot download from them, so such an item is triaged and analyzed from its abstract, and its analysis says so. **Open document** gets the PDF another way: it opens a small window on the site, which is a browser and passes the check like one, takes the PDF and closes itself, usually within a few seconds. If the site asks something of you (a box to tick, a sign-in for a journal you subscribe to), do it in that window; Scout takes the PDF as soon as the site gives it, and gives up after three minutes or when you close the window. After that the PDF is the item's document: Scout offers **Analyze again** when the item was analyzed from its abstract, to have the full text read. This only happens when you ask for a document yourself, never during a scan.

For several such items at once, select them and choose **Get the documents** (under **…** in the bar for selected items, or in the right-click menu). Scout fetches their documents one after another without opening them, with a plain download where the site allows it and through the window where it does not, so a check is passed once, in the first window. **Stop** in the notice, or closing the window, ends it. At the end Scout says how many documents arrived and offers the deep analysis for the items that were analyzed from the abstract.

If the PDF shows in the window and the window stays open, press the download button of that view: Scout takes what the window saves. And if the window gets nothing at all, Scout opens the item's page in your browser and offers **Choose the PDF…**: download the PDF there and pick the file.

**Finding words.** **Ctrl+F** (or the magnifying glass in the reader's header) looks for words in the open document. Every place they are at is marked and counted; **Enter** goes to the next and **Shift+Enter** to the one before. Capital letters, accents, punctuation and the end of a line make no difference. A scan is searched in what Scout read of it, so have it read first. Your highlights and notes are searched from the command palette (**Ctrl+K**): type a word or two and the ones that have them are listed under **Your notes**, on whatever document they are; choosing one opens that document on it. The search box above the item list finds items by their notes as well. With five or more highlights and notes on a document, the **Notes** tab has a box that narrows the list to those with the words you type.

**Scanned documents.** A scan is pictures of pages: it is shown, but has no text to select, and the assistant has nothing to quote. When a document (or some of its pages) is a scan, a bar above it says so and offers **Read the text**. Scout then recognises the text itself, on your computer, one page after another (a few seconds a page), and keeps what it read with the item, so this is done once. You can go on reading meanwhile, and **Stop** keeps the pages read so far. Afterwards the pages can be selected, highlighted and asked about like any other, the assistant can show and mark places in them, and an AI provider that does not read PDFs itself gets the recognised text instead of only the abstract. The recognition needs two files (12 MB) that are not part of Scout's installer: it downloads them the first time, from the open-source project that makes them, and says so in the activity log. It reads the Latin alphabet only, and it makes mistakes on poor scans, so what it read is near the page, not letter for letter.

**Highlights and notes.** Select text in the reader and pick a colour to highlight it, **Note** to highlight it and write a comment, **Ask** to ask about it, or copy it. **Note on page N** and **Note on the paper** add notes that are not tied to a passage. Everything you mark is listed in the **Notes** tab beside the document, in reading order: click a page number to go to the place, change a highlight's colour, draw it as an underline, a strike-through, a box, a circle or an arrow instead of colour over the text, edit or delete. Highlights and notes are stored with the item in Scout's database, never written into the PDF. They move with the item, are part of backups and of the item's Markdown export, and the inbox search finds an item by the words of its highlights and notes. If you replace an item's PDF with another file, highlights keep their page and position, so check them when the new file is laid out differently.

**Drawing.** The pencil in the reader's header turns the mouse into a pen: draw on the page in one of five colours. **Ctrl+Z** takes back the last line, **Esc** (or the pencil again) puts the pen down. Lines drawn one after another on a page are one drawing; it is listed in the **Notes** tab like a highlight, can carry a comment, and is deleted there. While the pen is in hand, text is not selected.

**Asking beside the document.** The **Ask** tab shows the same conversation as **Ask about this** under the item's analysis. With a passage selected, **Ask** puts it above the question box and the question is about that passage. Answers cite the pages they rely on as [p. 12]: click one to go to the page. **Save as a note** on an answer keeps it in your notes, on the page of the passage it was about.

**Having the assistant show and mark things.** Beside the open document the assistant can act on it, when you ask:

- *"Where do they describe the test setup?"*, *"Take me to the limitations"*: the reader goes to the place and points at it for a few seconds, without marking anything.
- *"Highlight the main result"*, *"Underline every number they report for the baseline"*, *"Box the definition and add a note saying what it leaves out"*, *"Mark the claims in green and the caveats in pink"*: the assistant highlights, underlines, strikes through, boxes, circles or notes the passages, or puts an arrow beside them.
- *"Show me Figure 3"*, *"Circle the table with the ablations"*, *"Put an arrow at equation (4)"*: a figure, a table or a displayed equation is taken as a whole. The assistant names it by its caption or its number, and Scout works out from the page what belongs to it. When it cannot tell, the caption alone is shown or marked; an equation whose number it does not find is reported as not found.
- *"Draw a diagram of how the parts connect, on this page"*, *"Sketch the training pipeline as a flowchart"*: the assistant draws a diagram on the page, of boxes, decisions, stores and notes joined by arrows, with lines drawn by hand where it wants them.

**How a diagram is made and checked.** The model does not draw: it describes the blocks, what connects them and, if it wants, lines by hand. Scout places the blocks (or takes the places the model gave them), finds every connector a way around the blocks, and then checks its own drawing: each connector goes from its block to its block in straight stretches, through no block, and along no connector it has nothing to do with. When the description has faults (a connector to a block that is not there, two blocks in one place, many connectors crossing), the model is told what the check found and answers once more; the sounder of the two diagrams is kept. After that the model is shown a picture of the diagram where it lies on the page, once, and either confirms it or describes it again, in which case Scout draws the second one in its place. Under the answer you can read all of it: how many blocks and connectors, what the check found, and what the model made of the picture. That look is one more request for each diagram, with the picture; turn it off with **Let the model look at diagrams it draws** in **Settings → AI providers**. A model that takes no pictures is simply not asked.

The diagram goes into empty space on the page the assistant names (the one you are reading, if it names none), as large as fits and no larger than the paper's own text. Dense pages rarely have room for more than a few blocks: the diagram then lies over part of the page, and Scout says so. Drag a diagram to move it on its page. It is the assistant's, like its other marks: listed in the **Notes** tab, removed with **Undo** under the answer or deleted there.

Under such an answer is a list of what it did; click a line to go to its place. Marks are made only when you ask for them in that question. They are kept with your own highlights and notes, labelled **Assistant** in the **Notes** tab and in the Markdown export, and you can change or delete each one like your own. **Undo** under the answer removes all the marks that answer made at once; **Mark it** makes them again.

The assistant names a passage by its words and Scout finds them in the document, so a place is exact when the words are there, and a passage Scout cannot find is listed as **Not found in the document** instead of being marked somewhere else. For a figure, table or equation it goes by the caption or label. On a scanned PDF without text it can only go to a page. Nothing of this leaves your computer beyond the question itself: the assistant sends back the words to find, and Scout does the rest. The one exception is the look at a diagram described above, which sends your AI provider a picture of the part of the page the diagram lies on. It works with every AI provider, local ones included; small local models follow such requests less reliably.

**Looking things up online.** An answer comes from the item alone. Two settings under **Settings → AI providers → Looking things up online** let you allow more; both are off unless you turn them on, and each adds a switch to Ask that starts off for every item:

- **Related papers from OpenAlex.** With its switch on, sending a question first asks your AI provider's quick model for search terms (the provider that answers your questions, even when another one does the triage), shows them to you (change, remove or add up to three, or answer without searching), and sends the ones you approve to OpenAlex. The titles and abstracts found go to your AI provider with the question. Works with every provider, local ones included.
- **Web search by your AI provider.** With its switch on, the provider may run up to three web searches for the answer, never more. The provider writes the search terms itself, and they can contain words from the document. Only Anthropic's own API can do this from Scout, at about $0.01 a search on top of the tokens.

An answer that used either says so, with each search and the papers or pages it was given, and every search is written to the activity log, one that found nothing included.

A question keeps being answered while you look at your notes or hide the side panel: the **Ask** tab shows that it is working.

**Deleting items.** **Delete** (the **…** menu in the reader, the right-click menu, or **Del**) removes items for good, with their scores, analysis, questions and downloaded document, after asking. Scans don't bring a deleted item back; adding it by hand with Find a paper does. To only clear items out of the way, archive them (**E**).

**Keyboard.** Press **?** in the inbox for the list of shortcuts.

**Moving items.** Open the **…** menu in the reader, right-click an item, or select several, and pick **Move to** to put them in another topic or in My papers, with their document (moved to the new place's folder), analysis, questions, stars and thumbs. Their triage was made for where they were, so items without a deep analysis are triaged again when the new place scores what comes in; a deep analysis stays until you run **Re-analyze**. An item the destination already has stays where it is. The topic an item left doesn't bring it back with its next scans, unless you add it there again.

**When Scout can't get the PDF.** Some sites only serve a PDF to a web browser (IACR ePrint, for one), some papers are behind a login, and some items carry no PDF link at all. Deep analysis then reads the abstract only and says so, with the reason. Download the PDF in your browser and click **Attach the PDF…** under the scores (or **Attach a PDF…** under the title, or in the right-click menu), pick the file, then **Re-analyze**: the analysis and your questions now read the whole document. The same button replaces a document Scout has (**Use another PDF…**, **Replace its PDF…**), for when the one it downloaded is the wrong file. For items stored without a PDF link, Scout also works one out from the item's page where the two go together (arXiv, IACR ePrint, bioRxiv and medRxiv, OpenReview, the ACL Anthology), and a later scan fills in a link the feed has started to give.

## Asking about an item

The reader has an **Ask about this** panel below the summary. Type a question about the item ("Is the dataset public?", "What hardware did they test on?", "How does this compare to TAGE?") and press Enter (Shift+Enter starts a new line). The deep model answers from the item itself: the full document when Scout has it (downloaded first if needed, read the same way as for deep analysis, natively as a PDF on Anthropic with native PDF on, otherwise as extracted text cut to the same length), the earlier deep analysis if there is one, and the item's metadata and abstract. If the document doesn't contain the answer, the answer says so; anything from outside the item is labeled as such. When no document can be found, Scout answers from the abstract and marks the answer **From the abstract only**.

The conversation is saved with the item, so you can come back to it, and follow-up questions see the recent earlier questions and answers (the last 6 exchanges, fewer on local models). Scout keeps the last 30 exchanges per item. **Clear conversation** deletes it; deleting the item deletes it too.

Each question is one deep-model call, counted in the usage meter under the topic. Every question resends the document, so on Anthropic it is placed in a cached prompt block: follow-up questions within a few minutes are charged at the much lower cache-read price. OpenAI and other providers with automatic prompt caching benefit the same way. The panel is disabled until an AI provider with a key is set up.

## Following a paper or an author

On a paper (an item with a DOI, arXiv, OpenAlex, PubMed or Semantic Scholar id, or a PDF you saved), the reader's **Follow** menu looks the paper up on OpenAlex and offers **Follow citations of this paper** and **Follow** for each of its first 10 authors. Picking one adds a **New citations of a paper** or **New work by an author** source to the item's topic and saves it, so new citing works or new works by that author arrive with the topic's next scans and are scored like any other item. What the topic already follows shows as **Following**; nothing is added twice. Remove or pause these sources in the topic editor like any other. See [Sources](sources.md#new-citations-of-a-paper).

## Finding a paper

**Find a paper** looks papers up on OpenAlex. Type a DOI, an arXiv, PubMed or OpenAlex id, a link to the paper (a DOI or arXiv link, a PubMed page, or a publisher's page that carries the DOI), or words from the title. An id finds that one paper; several ids or links pasted together (up to 10) find each of them; title words list the 10 most relevant matches, with authors, venue, year, abstract and citation count, and **More results** brings the next 10.

Open it from:

- **the inbox search box.** The list below it shows what Scout already has, also when you paste a DOI, an id or a link. Click **Find online** in the box to look the same text up on OpenAlex. **Enter** does it too when the text is a DOI, an id or a link, or when the words found nothing in your items; otherwise Enter does nothing, so a filter typed out of habit is never sent anywhere. **Find "…" online** under the results and in the empty list does the same.
- **the magnifier next to My papers** in the sidebar.
- **the command palette**: **Find a paper online**, or type something and pick **Find paper "…" online**. A DOI, id or link puts that row first.

Papers Scout already has show **In <topic>** with their Value score; click it to open the item. The button next to a paper adds it where you clearly are: **Add to <topic>** when you came from a topic (or have only one), **Save to My papers** when you came from My papers or have no topic yet. The arrow beside it lists the other places. With several topics and none in view there is no place to guess, so the button is **Add to…** and you pick. The paper becomes a new item (labelled **Found by search**), triaged like any new item when the place has auto triage on. With one result the new item opens right away; with several the list stays, so you can add more, and the notice offers **Open**. The **…** menu offers **New topic from this paper**, **Explore citations**, **Open link** and **Follow new citations in** one of your topics.

### My papers: papers without a topic

You don't need a topic to work with a paper. **My papers**, in the sidebar, holds the papers you saved yourself. Find a paper or drop a PDF, click **Save to My papers**, and you can read it, open its document, triage it, run a deep analysis, ask questions about it, explore its citations, send it to Zotero and export it, exactly as in a topic.

My papers has no sources, scans or notifications. Since there is no topic to match, Scout scores these papers in general, in relation to the subject each one addresses: **Value** is how much the paper contributes to that subject, as an expert in its field would judge it, **Risk** is the same credibility risk as everywhere else, and there is no Relevance score. Thumbs up and down still calibrate the Value of the papers you save later. In its citation graph, the papers around a saved paper are scored in relation to that paper (see [Exploring citations](#exploring-citations)).

Two things can be set, in **Settings → General → My papers** (also from the right-click menu of My papers):

- **About you**: optional. Who you are and what you look for in a paper; Value then takes it into account.
- **Analyze papers when I save them**: runs the deep analysis right away instead of the quick triage.

To put a saved paper in a topic later, or the other way round, right-click it and pick **Move to** (see [The inbox](#the-inbox)). To keep up with what follows from a saved paper, open its **Follow** menu: **New topic from this paper** drafts a topic around it, **Follow its new citations in** adds the paper's citations as a source of a topic you already have, and each author can be followed in a topic the same way.

### Papers from PDFs on your computer

Drop PDFs anywhere on Scout's window, or click **Open PDFs…** in Find a paper (up to 10 at a time, each at most 60 MB). Scout reads each PDF on your computer: the DOI or arXiv id it prints, its title, abstract, year and reference list. It then looks the paper up on OpenAlex, by the DOI or arXiv id, otherwise (or when OpenAlex doesn't know that id) by the title the PDF prints. A PDF whose title Scout can't read is shown under its file name, which is never searched for.

- **Matched on OpenAlex**: the paper takes OpenAlex's details. If Scout picked the wrong one, click **Not this paper?** to search by the title printed in the PDF.
- **Not found online**: the paper is described by what Scout read from the PDF, which can be rough. **Search by title** searches OpenAlex for the PDF's title, to pick the paper yourself.
- **A scanned PDF** (no text layer): Scout can't read anything from it, so it goes by its file name. Type the title in the box and search to give it its details; the PDF stays attached to the paper you pick. Saved as it is, a model that reads PDFs itself (Anthropic, with native PDF on) can still analyze it.
- **Couldn't reach OpenAlex**: Scout is offline or OpenAlex refused the request (for example its rate limit). **Try again** asks once more; when the limit is the problem, **Add an OpenAlex key** opens Settings.

When you save it to My papers or add it to a topic, Scout copies the PDF into that place's documents folder as the item's document, so deep analysis and questions read it without downloading anything. Your original file is left alone. The item is labelled **Your files**. The same file read twice is recognised as the same paper.

A PDF saved without a match is still a paper: **Citations** shows the references Scout read from it, **Follow** and **New topic from this paper** look it up by its title, and each of them asks OpenAlex again, in case it knows the paper by now.

## Exploring citations

A **citation graph** shows a paper with the papers it cites on its left and the papers citing it on its right, each scored for one of your topics or against the paper the graph starts from. Open it with **Citations** in the reader's header, **Explore citations** in a paper's right-click menu or in Find a paper, or **Explore citations of "…"** in the command palette for the selected item.

- **Depth** 1 shows the 10 most cited papers it cites and the 10 most cited papers citing it. Depth 2 and 3 add up to 25 papers per level around the papers just added. A graph holds at most 80 papers; when some are left out, the status line says **showing the most cited**.
- **Double-click** a paper to add the papers around it. Click a paper to see its details, scores and the reason for them, and to **Add to <topic>**, **Explore from here** (a new graph starting from it, scored the same way; **Back** returns to the graph you came from), **Follow new citations** or start a **New topic from this paper**.
- Columns are sorted by Value, then by citations. Papers already in your inbox are marked.

**Scores.** **Score for**, next to Depth, chooses what Value and Risk are measured against:

- **Topic** (the default in a topic): each paper is scored for the topic, like an item of its inbox. Papers that are already items of the topic show their scores; the others are scored with the topic's triage.
- **Starting paper**: each paper is scored in relation to the paper the graph starts from, whatever the topic. Value is what it is worth to someone working from that paper: a foundation it rests on, the method or result it extends or competes with, or later work that extends, applies, replicates or challenges it. A famous paper that says little about its subject scores low. Risk stays the credibility of the paper's own claims. The reason says how the two relate. The starting paper itself shows its score from your inbox, or is scored in general, in relation to its own subject.

A graph opened from My papers is always scored against the **starting paper**, as there is no topic to score for.

Scoring uses the same cheap triage call as new items (title, authors, venue, abstract), as long as an AI provider is set up. Once there are scores, the status line says what they are for, with the progress and an estimated cost; **Stop** ends it. When some papers can't be scored, Scout says how many; select one to see why. **Score the other N** in the status line scores what a stopped or failed run left. Each paper is scored once per topic, and once per paper it is scored against: opening the graph again, or switching back and forth, reuses the scores. Adding a paper to the topic reuses its score for the topic; a score against a paper is not carried over, and the new item is triaged like any other. When you open the graph from outside a topic, pick the topic (or My papers) in the header.

**From a PDF.** For a PDF that OpenAlex knows, the graph is the same as for any paper. For one it doesn't know, Scout can only show what the PDF cites: references that give a DOI or arXiv id are looked up on OpenAlex, and the status line says how many were found and how many were not. Papers citing it can't be found.

The graph uses only a few OpenAlex requests (see [Sources](sources.md#rate-limits)). If OpenAlex refuses because your network has used its daily budget, Scout offers to add an OpenAlex key.

## Sharing topics

**Export** writes a topic as JSON: description, profile, keywords, sources, scoring, automation and notification rules. It contains no API keys or channel secrets. **Import** reads such a file into a new topic, so you can share good setups with colleagues or across machines.

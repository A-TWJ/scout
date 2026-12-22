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
| Look-back window | 14 days | Only items published within this many days are collected. |
| Max results per source | 50 | Upper limit of items each source returns per scan. |

### Sources

A topic has any number of sources, each with a label, an on/off switch and its own parameters. Sources that search by keyword use the topic's keywords unless you give them their own query. Use **Preview** to run a source once without saving anything. All sources and their parameters: [sources.md](sources.md).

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

## Teaching Scout your taste

**Reactions.** Every item has a thumbs up (useful) and a thumbs down (not relevant) in the reader, and in the item list's right-click menu. Rated items show a small thumb in the list. A thumbs down offers to archive the item too. Click the same thumb again to remove the reaction.

Reactions calibrate future triage of the same topic. When new items are triaged, the prompt includes up to 8 of the topic's most recently liked and up to 8 most recently disliked items (title plus the triage one-liner, each cut to a short line) as examples of what you found useful or not. Reactions never cross topics: a topic only ever sees its own. With no reactions the prompt is unchanged. The examples add at most about 1,200 input tokens to each triage call, and are the same for every item of a scan, so providers with prompt caching (Anthropic) charge little for them after the first item. Deep analysis does not use them.

**Suggest improvements.** Once a topic has at least 5 reactions, **Suggest improvements** in the topic editor's *Your profile* section asks the deep model to propose a better reader profile, keyword list and excluded keyword list from up to 20 liked and 20 disliked items. The proposal is shown as a diff (removed text and keywords in red, added in green) with a short rationale. **Apply to topic** copies it into the editor, where you can still adjust it before **Save changes**; **Dismiss** discards it. Excluded keywords that appear in an item you liked are never proposed. Each suggestion is one deep-model call and is counted in the usage meter under the topic.

## The inbox

Views: all, unread, starred, must-read, analyzed, not analyzed, liked, disliked, archived, and **Failed** while something failed. You can filter by minimum Value and maximum Risk, search (every word must match the title, authors, venue, source, tags or summaries) and sort by publication date, fetch date, Value or Risk. The same paper or story reported by several sources is shown once, with an **Also on** line listing the other sources (see [Same story from several sources](sources.md#same-story-from-several-sources)). Items can be starred, rated with a thumbs up or down (see [Teaching Scout your taste](#teaching-scout-your-taste)), marked read, archived or deleted, exported as Markdown, BibTeX, CSV or JSON, and sent to Zotero (see [zotero.md](zotero.md)).

**When triage or analysis fails.** An item whose triage or deep analysis failed (the provider was down or overloaded, the request timed out, the key ran out of credit) keeps the error on its row. While there are such items, a line above the list says how many, **Show** lists them (the **Failed** view), and **Retry all** runs the triage or the analysis again for each of them, whichever one failed. In a topic or My papers it retries that place's items; in **All items**, everything. **Retry N failed items** in the command palette does the same from anywhere. Archived items are left alone.

## Asking about an item

The reader has an **Ask about this** panel below the summary. Type a question about the item ("Is the dataset public?", "What hardware did they test on?", "How does this compare to TAGE?") and press Enter (Shift+Enter starts a new line). The deep model answers from the item itself: the full document when Scout has it (downloaded first if needed, read the same way as for deep analysis, natively as a PDF on Anthropic with native PDF on, otherwise as extracted text cut to the same length), the earlier deep analysis if there is one, and the item's metadata and abstract. If the document doesn't contain the answer, the answer says so; anything from outside the item is labeled as such. When no document can be found, Scout answers from the abstract and marks the answer **From the abstract only**.

The conversation is saved with the item, so you can come back to it, and follow-up questions see the recent earlier questions and answers (the last 6 exchanges, fewer on local models). Scout keeps the last 30 exchanges per item. **Clear conversation** deletes it; deleting the item deletes it too.

Each question is one deep-model call, counted in the usage meter under the topic. Every question resends the document, so on Anthropic it is placed in a cached prompt block: follow-up questions within a few minutes are charged at the much lower cache-read price. OpenAI and other providers with automatic prompt caching benefit the same way. The panel is disabled until an AI provider with a key is set up.

## Following a paper or an author

On a paper (an item with a DOI, arXiv, OpenAlex, PubMed or Semantic Scholar id), the reader's **Follow** menu looks the paper up on OpenAlex and offers **Follow citations of this paper** and **Follow** for each of its first 10 authors. Picking one adds a **New citations of a paper** or **New work by an author** source to the item's topic and saves it, so new citing works or new works by that author arrive with the topic's next scans and are scored like any other item. What the topic already follows shows as **Following**; nothing is added twice. Remove or pause these sources in the topic editor like any other. See [Sources](sources.md#new-citations-of-a-paper).

## Finding a paper

**Find a paper** looks up one paper on OpenAlex. Type a DOI, an arXiv id, an OpenAlex id, a link that contains a DOI or arXiv id, or words from the title. An id finds that one paper; title words list the 10 most relevant matches, with authors, venue, year, abstract and citation count.

Open it from:

- **the inbox search box.** The list below it shows what Scout already has, also when you paste a DOI, an arXiv id or a link. Press **Enter** (or click **Find online**) to look the same text up on OpenAlex. **Find "…" online** under the results and in the empty list does the same.
- **the + next to My papers** in the sidebar.
- **the command palette**: **Find a paper online**, or type something and pick **Find paper "…" online**. A DOI, arXiv id or link puts that row first.

Papers Scout already has show **In <topic>** with their Value score; click it to open the item. The button next to a paper adds it where you are: **Add to <topic>** when you came from a topic (or have only one), **Save to My papers** when you came from My papers or have several topics and none selected. The arrow beside it lists the other places. The paper becomes a new item (labelled **Found by search**), triaged like any new item when the topic has auto triage on. The **…** menu offers **New topic from this paper**, **Explore citations**, **Open link** and **Follow new citations in** one of your topics.

### My papers: papers without a topic

You don't need a topic to work with a paper. **My papers**, in the sidebar, holds the papers you saved yourself. Find a paper or drop a PDF, click **Save to My papers**, and you can read it, open its document, triage it, run a deep analysis, ask questions about it, explore its citations, send it to Zotero and export it, exactly as in a topic.

My papers has no sources, scans or notifications, and nothing to set up. Since there is no topic to match, Scout scores these papers on their own merits: **Value** is what an expert in the paper's own field gains from reading it, **Risk** is the same credibility risk as everywhere else, and there is no Relevance score. Thumbs up and down still calibrate the Value of the papers you save later. In its citation graph, the papers around it are scored in relation to that paper (see [Exploring citations](#exploring-citations)).

To keep up with what follows from a saved paper, open its **Follow** menu: **New topic from this paper** drafts a topic around it, and **Follow its new citations in** adds the paper's citations as a source of a topic you already have.

### Papers from PDFs on your computer

Drop a PDF anywhere on Scout's window, or click **Open a PDF…** in Find a paper. Scout reads the PDF on your computer (it must have a text layer and be at most 60 MB): the DOI or arXiv id it prints, its title, abstract, year and reference list. It then looks the paper up on OpenAlex, by the DOI or arXiv id, otherwise (or when OpenAlex doesn't know that id) by the title the PDF prints. A PDF whose title Scout can't read is shown under its file name, which is never searched for.

- **Matched on OpenAlex**: the paper takes OpenAlex's details. If Scout picked the wrong one, click **Not this paper?** to search by the title printed in the PDF.
- **Not found online**: the paper is described by what Scout read from the PDF, which can be rough. **Search by title** searches OpenAlex for the PDF's title, to pick the paper yourself.
- **Couldn't reach OpenAlex**: Scout is offline or OpenAlex refused the request (for example its rate limit). **Try again** asks once more; when the limit is the problem, **Add an OpenAlex key** opens Settings.

When you save it to My papers or add it to a topic, Scout copies the PDF into that place's documents folder as the item's document, so deep analysis and questions read it without downloading anything. Your original file is left alone. The item is labelled **Your files**. The same file read twice is recognised as the same paper.

## Exploring citations

A **citation graph** shows a paper with the papers it cites on its left and the papers citing it on its right, each scored for one of your topics, or on its own merits for My papers. Open it with **Citations** in the reader's header, **Explore citations** in a paper's right-click menu or in Find a paper, or **Explore citations of "…"** in the command palette for the selected item.

- **Depth** 1 shows the 10 most cited papers it cites and the 10 most cited papers citing it. Depth 2 and 3 add up to 25 papers per level around the papers just added. A graph holds at most 80 papers; when some are left out, the status line says **showing the most cited**.
- **Double-click** a paper to add the papers around it. Click a paper to see its details, scores and the reason for them, and to **Add to <topic>**, **Explore from here** (a new graph starting from it), **Follow new citations** or start a **New topic from this paper**.
- Columns are sorted by Value, then by citations. Papers already in your inbox are marked.

**Scores.** **Score for**, next to Depth, chooses what Value and Risk are measured against:

- **Topic** (the default in a topic): each paper is scored for the topic, like an item of its inbox. Papers that are already items of the topic show their scores; the others are scored with the topic's triage.
- **This paper**: each paper is scored in relation to the paper the graph starts from, whatever the topic. Value is what it is worth to someone working from that paper: a foundation it rests on, the method or result it extends or competes with, or later work that extends, applies, replicates or challenges it. A famous paper that says little about its subject scores low. Risk stays the credibility of the paper's own claims. The reason says how the two relate. The starting paper itself shows its score from your inbox, or is scored on its own merits.

A graph opened from My papers is always scored for **This paper**, as there is no topic to score for.

Scoring uses the same cheap triage call as new items (title, authors, venue, abstract), as long as an AI provider is set up. The status line says what the scores are for, with the progress and an estimated cost; **Stop** ends it. When some papers can't be scored, Scout says how many; select one to see why. **Score N unscored** in the status line scores what a stopped or failed run left. Each paper is scored once per topic, and once per paper it is scored against: opening the graph again, or switching back and forth, reuses the scores. Adding a paper to the topic reuses its score for the topic; a score against a paper is not carried over, and the new item is triaged like any other. When you open the graph from outside a topic, pick the topic (or My papers) in the header.

**From a PDF.** For a PDF that OpenAlex knows, the graph is the same as for any paper. For one it doesn't know, Scout can only show what the PDF cites: references that give a DOI or arXiv id are looked up on OpenAlex, and the status line says how many were found and how many were not. Papers citing it can't be found.

The graph uses only a few OpenAlex requests (see [Sources](sources.md#rate-limits)). If OpenAlex refuses because your network has used its daily budget, Scout offers to add an OpenAlex key.

## Sharing topics

**Export** writes a topic as JSON: description, profile, keywords, sources, scoring, automation and notification rules. It contains no API keys or channel secrets. **Import** reads such a file into a new topic, so you can share good setups with colleagues or across machines.

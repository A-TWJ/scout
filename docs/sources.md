# Sources

A source is one place Scout looks for new items. Each topic can have any number of sources, including several of the same kind (for example two RSS sources with different feed lists). In the topic editor, every source has a **label**, an **on/off switch**, the parameters below, and a **Preview** button that runs it once without saving anything.

## Common behaviour

- **Keywords.** Sources marked "uses keywords" search with the topic's keywords unless you fill in their own **Search query**. Leave the query empty in most cases; set it when a service has a powerful query syntax you want to use.
- **Look-back window.** Only items published within the topic's look-back window (14 days by default) are collected.
- **Result limit.** Each source returns at most the topic's **max results per source** (50 by default) per scan.
- **Duplicates and coverage.** An item already stored in the topic (same stable id, such as `arxiv:2401.01234` or `doi:10.1000/xyz`, from the same kind of source) is skipped. When another source reports the same work or story, it is linked to the first item as a copy instead of appearing twice. See [Same story from several sources](#same-story-from-several-sources).
- **Excluded keywords** drop items before triage, whatever source they came from.
- **Politeness.** Every request has a timeout and identifies itself as Scout. Set a **contact email** in Settings: it is added to the User-Agent and passed to Crossref and PubMed, which give better service to clients that identify themselves. See [Rate limits](#rate-limits) below.
- **API keys.** OpenAlex, Semantic Scholar, PubMed and GitHub accept an optional key that raises their limits. Enter it once in **Settings → General → Source API keys**; it is stored in the OS keychain and used by every topic. The OpenAlex key is also used by the citation and author sources, [Find a paper](topics.md#finding-a-paper) and [citation graphs](topics.md#exploring-citations).
- **Documents.** When an item links to a PDF (arXiv, open-access papers), Scout can download it for deep analysis, following the topic's download policy.

## Same story from several sources

One paper often arrives from arXiv, OpenAlex, Semantic Scholar and Crossref, and again as a Hacker News, Reddit, Google News or feed item that links to it. Within a topic, Scout keeps one **primary** item and links the others to it as copies. The inbox lists only the primary; its row shows a small badge with the number of other sources (hover for their names), and the reader shows an **Also on:** line with a link to each copy (the discussion page for Hacker News and Reddit, with Hacker News points and comments).

Two items are linked when, strongest signal first:

1. they have the same **DOI**;
2. they have the same **arXiv id**, taken from the id, the link or the PDF link, with the version ignored (`2401.01234v2` = `2401.01234`, `abs` = `pdf`);
3. they point to the same **URL** (a Hacker News or Reddit post linking an article that a feed also reports), compared without `http`/`https`, `www.`, trailing slash, `#fragment` and tracking parameters such as `utm_*`;
4. their **titles** are identical after normalization (case, punctuation and spacing ignored, a leading `[R]`-style tag and a trailing `[pdf]` dropped), the title has at least 20 characters and 3 words, and the two were published within a year of each other.

Matching is deliberately conservative, because hiding a different item is worse than showing a duplicate. Items whose DOIs or arXiv ids disagree are never linked (two papers with the same title, or a preprint and a differently numbered paper). URL and title matches never link two items of the same source, so a feed's recurring "Weekly roundup" posts stay separate. Short generic titles ("Show HN: Ember", "Chip news today") are not matched on title. Site home pages are not matched on URL.

Which item is primary: the first one seen stays primary. Within one scan, papers (arXiv, OpenAlex, Semantic Scholar, PubMed, Europe PMC, Crossref) are stored before other items, so a paper rather than a post about it becomes the primary. If a post arrives in one scan and the paper in a later one, the post stays primary and the paper is listed under **Also on**.

Copies are not triaged, analyzed or notified on their own, so they cost nothing. When the primary is triaged, the prompt mentions the other sources that already reported it ("Also covered by: 2 other sources (Hacker News, r/hardware)") as context; copies that arrive after triage are only shown in the inbox, and stored scores are never changed because of them. Counts, filters and views count primaries only. Starring, reactions, archiving and export act on the primary; Markdown and JSON exports include its **Also on** links. Deleting the primary deletes its copies.

## Overview

| Kind id | Name | Category | Uses keywords | API key |
| ------- | ---- | -------- | ------------- | ------- |
| `arxiv` | arXiv | research | yes | no |
| `openalex` | OpenAlex | research | yes | optional |
| `citations` | New citations of a paper | research | no | OpenAlex key, optional |
| `author` | New work by an author | research | no | OpenAlex key, optional |
| `semantic_scholar` | Semantic Scholar | research | yes | optional (recommended) |
| `pubmed` | PubMed | research | yes | optional |
| `europepmc` | Europe PMC | research | yes | no |
| `crossref` | Crossref | research | yes | no |
| `rss` | RSS / Atom feeds | general | optional filter | no |
| `google_news` | Google News | news | yes | no |
| `hackernews` | Hacker News | community | yes | no |
| `reddit` | Reddit | community | yes | no |
| `github` | GitHub | code | yes | optional |
| `youtube` | YouTube | general | optional filter | no |

The kind id is what appears in topic export files (`sources[].kind`), and the parameter keys below are the keys of `sources[].params`. API keys are never part of a topic or its export.

## Rate limits

Every service limits how often an app may call it. Scout stays within the published limits on its own:

- Topics are scanned one at a time, at most every 15 minutes each (every 6 hours by default).
- Two sources of the same kind never query their service at the same time, even within one topic. The citation and author sources, Find a paper, PDF lookups and citation graphs count as OpenAlex here: all OpenAlex requests of Scout run one at a time.
- A "too many requests" (429) or "temporarily unavailable" (503) answer is retried up to three times, waiting as long as the server asks (up to 30 seconds).
- RSS feeds are fetched conditionally: when a feed has not changed since the last scan, the server answers without sending it again.

| Source | Limit without a key | With a key | Scout |
| ------ | ------------------- | ---------- | ----- |
| arXiv | 1 request every 3 seconds, one connection at a time | no keys | Queries and PDF downloads from arxiv.org are paced 3 seconds apart across all topics. |
| OpenAlex | $0.10 of requests a day, shared by everyone on your network (your IP address): a search costs $0.001 (about 100 a day), a lookup by id or filter $0.0001 (about 1,000 a day); 10 requests per second | $1 a day of your own (about 1,000 searches or 10,000 lookups), 30 per second ([free key](https://help.openalex.org/api/authentication/)) | 1 search per scan. |
| OpenAlex citations and authors | the OpenAlex limits; these are filtered listings, not searches | same as OpenAlex | 1 request per followed paper or author per scan (2 when the paper is given by DOI or arXiv id instead of its OpenAlex id), queued behind every other OpenAlex request. Looking up a paper or author to follow is 1 request. |
| OpenAlex: Find a paper, PDFs, citation graphs | the OpenAlex limits | same as OpenAlex | Only when you use them. Finding a paper: 1 request (a search when looked up by title). Reading a PDF: up to 2 (a lookup by the id it carries, if any, then a title search if needed). A citation graph: 1 request to look up the paper, then 2 lookups per level, and 2 for each paper you double-click; a PDF OpenAlex doesn't know needs 1 lookup per 100 references instead. |
| Semantic Scholar | one pool shared by every keyless app, refused when busy | 1 request per second of your own ([request a key](https://www.semanticscholar.org/product/api#api-key-form)) | 1 request per scan. |
| PubMed | 3 requests per second | 10 per second ([NCBI account settings](https://account.ncbi.nlm.nih.gov/settings/)) | 2 requests per scan, one after the other. |
| Europe PMC | 10 requests per second | no keys | 1 request per scan. |
| Crossref | 1 search per second, one at a time | with a contact email: 3 per second, 3 at a time | 1 request per scan. |
| Unpaywall (open-access PDFs) | 100,000 requests a day per email address | no keys | 1 request for a paper with a DOI whose PDF Scout could not get, when its document is wanted. Needs the contact email. |
| Hacker News | 10,000 requests per hour | no keys | Up to 10 searches per scan. |
| GitHub | 10 searches per minute | 30 per minute ([personal access token](https://github.com/settings/personal-access-tokens/new)) | At most 3 searches per scan; release feeds do not count. |
| Google News, YouTube | not published | no keys | 1 request per search or channel. |
| Reddit | most automated access blocked (see [Reddit](#reddit)) | needs an API application approved by Reddit | Requests 3 seconds apart; retried on the next scan. |

---

## arXiv

Preprints from [arXiv.org](https://arxiv.org). Follow whole categories and/or search titles and abstracts for the topic keywords. Items include a PDF link, so they can always be analyzed in full.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Categories | `categories` | list | empty | arXiv category codes, one per line, e.g. `cs.AR`, `cs.LG`, `q-bio.NC`. See the [category taxonomy](https://arxiv.org/category_taxonomy). |
| Include all new papers in these categories | `includeAllInCategories` | on/off | off | On: every new paper in the categories is collected. Off: only papers in the categories that match the topic keywords. |
| Search keywords across all of arXiv | `searchAllArxiv` | on/off | on | Also search titles and abstracts in every category for the topic keywords. |

Tip: for a narrow field, pick one or two categories with **include all** off and **search all** on. arXiv asks clients to wait about 3 seconds between requests, so Scout paces arXiv requests accordingly.

## OpenAlex

Over 250 million scholarly works (journals, conferences, preprints, books) from [OpenAlex](https://openalex.org), searched by title, abstract and full text.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search for any of the topic keywords. Supports `AND`, `OR`, `NOT` and `"quoted phrases"`, e.g. `"solid-state battery" AND (electrolyte OR anode)`. |
| Open access only | `openAccessOnly` | on/off | off | Only works with a free full text, so they can be downloaded and analyzed in depth. |
| Work type | `workType` | select | Any | `article`, `preprint`, `review`, `book-chapter`, `dissertation` or `dataset`. |

## New citations of a paper

New works that cite one paper, from OpenAlex's citation graph, newest first. Use it to see who builds on a paper that matters to you.

The easiest way to set it up is from the reader: on a paper, open **Follow** and pick **Follow citations of this paper**. Scout looks the paper up on OpenAlex (by DOI, arXiv id or OpenAlex id, else by its exact title) and adds this source to the item's topic. In the topic editor, **Add source → New citations of a paper** takes a DOI, an arXiv id (`arXiv:1706.03762`), an OpenAlex id or URL, or the paper's exact title, and shows which paper it found.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Paper | `workId` | text | required | The followed paper: its OpenAlex work id (`W2741809807`), DOI or arXiv id. An OpenAlex id saves one request per scan. |
| Paper title | `title` | text | empty | Shown in the source list and as the items' source. Not used for the search. |

Citations reach OpenAlex when the citing work is indexed, often days or weeks after it appears. Only citing works published within the look-back window are collected, so a long look-back (for example 60 days) suits this source.

## New work by an author

New papers, preprints and other works by one author, from OpenAlex, newest first.

From the reader: on a paper, open **Follow** and pick one of its authors (up to the first 10 are listed). In the topic editor, **Add source → New work by an author** searches OpenAlex by name or ORCID and lists the matches with their institution and number of works, so you can tell namesakes apart.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Author | `authorId` | text | required | The followed author: their OpenAlex author id (`A5023888391`) or ORCID (`0000-0002-1825-0097`). |
| Author name | `name` | text | empty | Shown in the source list and as the items' source. Not used for the search. |

Following the same paper or author twice in one topic is not possible: the reader shows **Following** instead. Items from these sources are mapped exactly like OpenAlex search results, so a work that also arrives from arXiv or the OpenAlex search is grouped with it. These two kinds are never added by "describe a topic in one sentence", since they need exact ids.

## Semantic Scholar

[Semantic Scholar](https://www.semanticscholar.org)'s graph of 200M+ papers across all fields, with links to open-access PDFs. Without an API key it is shared by every keyless app and often refuses requests when busy; Scout logs this and tries again on the next scan. A free key (**Settings → General → Source API keys**) makes it reliable.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search for any of the topic keywords. Bulk mode supports `"phrases"`, `+` (and), `\|` (or) and `-` (not). |
| Search mode | `mode` | select | `bulk` | `bulk`: newest matching papers first. `relevance`: ranked by match quality, plain-text queries only. |
| Open access only | `openAccessOnly` | on/off | off | Only papers with a freely downloadable PDF. |
| Fields of study | `fieldsOfStudy` | text | empty | Comma-separated Semantic Scholar fields of study, e.g. `Computer Science,Engineering`. |

## PubMed

Biomedical and life-science literature from MEDLINE and PubMed Central via NCBI's E-utilities, with abstracts and links to free full text when available.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search titles and abstracts for any of the topic keywords. Accepts full [PubMed query syntax](https://pubmed.ncbi.nlm.nih.gov/help/), e.g. `crispr[tiab] AND (therapy OR clinical trial[pt])`. |
| Date to filter on | `dateType` | select | `edat` | `edat`: date added to PubMed (catches new records reliably). `pdat`: publication date. |
| Free full text only | `freeFullTextOnly` | on/off | off | Only records with a free full text (e.g. in PubMed Central). |

## Europe PMC

Life-science and medical literature from [Europe PMC](https://europepmc.org): PubMed and PubMed Central records together with preprints from bioRxiv, medRxiv, Research Square and other servers, with links to free full text when there is one. It needs no key. Records Europe PMC shares with PubMed or Crossref are shown once (see [Same story from several sources](#same-story-from-several-sources)).

New means listed by Europe PMC within the look-back window. An issue dated months ahead counts as published the day its record appears.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search for any of the topic keywords. Accepts [Europe PMC's query syntax](https://europepmc.org/Help#SSR), e.g. `("gene therapy" OR crispr) AND TITLE:delivery`. |
| Include | `include` | select | everything | Everything, preprints only, or no preprints. |
| Open access only | `openAccessOnly` | on/off | off | Only records whose full text is free to read and reuse. |

## Crossref

Metadata for 150M+ DOIs registered by publishers via [Crossref](https://www.crossref.org): journal articles, proceedings, books and reports. Abstracts are included only when the publisher deposits them, so triage of some Crossref items relies on the title alone.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search for the topic keywords. Crossref ranks by relevance to all words; results are then sorted by date. |
| Work type | `workType` | select | Any | `journal-article`, `proceedings-article`, `posted-content` (preprints), `book-chapter` or `report`. |

## RSS / Atom feeds

Any blog, journal, newsletter or site that publishes an RSS, Atom or JSON feed. Feeds are read as they are, without a keyword search.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Feed URLs | `feeds` | list | required | One feed URL per line. Most sites link their feed as "RSS" or expose `/feed`, `/rss` or `/atom.xml`. |
| Only items matching the topic keywords | `matchKeywords` | on/off | off | Keep only items whose title or summary contains at least one topic keyword. Useful for broad feeds. |

Tips: many journals publish per-issue or "latest articles" feeds; Substack newsletters have one at `https://<name>.substack.com/feed`; Mastodon accounts at `https://<server>/@<user>.rss`.

## Google News

News articles from thousands of publishers, found with a Google News search for the topic keywords.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to search for any of the topic keywords. Supports `"phrases"`, `OR`, `-exclusions` and `site:example.com`. |
| Language | `language` | text | `en-US` | Interface language code, e.g. `en-US`, `en-GB`, `fr`, `de`, `es-419`, `pt-BR`, `ja`. |
| Region | `region` | text | `US` | Two-letter country code of the edition, e.g. `US`, `GB`, `FR`, `DE`, `IN`, `JP`. |

Google News links point to the publisher's article. News items often carry little more than a headline, so set the topic's scoring kind to `news` or `general` for news-heavy topics.

## Hacker News

Stories submitted to [news.ycombinator.com](https://news.ycombinator.com) that match the topic keywords, via the Algolia HN Search API.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search query | `query` | text | empty | Leave empty to run one search per topic keyword. All words of a query must match. |
| Minimum points | `minPoints` | number | 5 | Skip stories with fewer upvotes. `0` keeps everything, including brand-new submissions. |

## Reddit

**Best effort.** Posts from subreddits, optionally filtered by a keyword search. Scout uses Reddit's public feeds, which need no account but do not include vote counts, so there is no minimum-score filter.

Since 2026 Reddit blocks most automated access from apps that do not have an API application approved under its Responsible Builder Policy, and approval is not self-service. Expect this source to return nothing at times; Scout reports "Reddit is limiting automated access" and tries again on the next scan.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Subreddits | `subreddits` | list | empty | One subreddit per line, with or without the `r/` prefix. Leave empty to search all of Reddit (requires keyword search). |
| Search for the topic keywords | `searchKeywords` | on/off | off | On: only posts matching the keywords (or the query below). Off: every new post in the subreddits. |
| Search query | `query` | text | empty | Overrides the topic keywords when keyword search is on. Supports `OR`, `"phrases"` and `title:word`. |
| Listing | `sort` | select | `new` | Which posts to read when not searching: `new`, `hot`, `top` (favors well-received posts within the look-back window) or `rising`. |

Requests are spaced out to respect Reddit's limits, so many subreddits make a scan take a little longer.

## GitHub

New or recently active repositories matching the topic keywords, and new releases of repositories you follow. Uses the public GitHub API without a token.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Search repositories | `searchRepos` | on/off | on | Find repositories whose name, description or topics match the keywords (or the query below). |
| Search query | `query` | text | empty | Overrides the topic keywords for the repository search. Accepts [GitHub search qualifiers](https://docs.github.com/search-github/searching-on-github/searching-for-repositories), e.g. `vector database language:rust`. |
| Repositories that were | `dateField` | select | `created` | `created`: repositories created during the look-back window. `pushed`: any repository with commits during the window. |
| Minimum stars | `minStars` | number | 5 | Skip repositories with fewer stars. |
| Follow releases of | `repos` | list | empty | One repository per line, as `owner/repo` or its GitHub URL. New releases of each are collected, with their release notes. |

Without a token GitHub allows 10 searches per minute per network, which is plenty for a handful of topics; many topic keywords are combined into at most three searches per scan. A personal access token in **Settings → General → Source API keys** raises the limit to 30 per minute. A fine-grained token with read-only access to public repositories and no extra permissions is enough.

## YouTube

New videos from YouTube channels: talks, conference recordings, tutorials and news shows. Scout reads each channel's public feed, which lists its most recent uploads; no API key is needed.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Channels | `channels` | list | required | One per line: a channel id (`UC...`), an `@handle` or a channel URL. Handles are resolved automatically. |
| Only items matching the topic keywords | `matchKeywords` | on/off | off | Keep only videos whose title or description contains at least one topic keyword. |

Videos have no document to download, so deep analysis is based on the title and description.

---

Missing a source? [Request it](../../../issues/new?template=feature_request.yml) or [add it](../CONTRIBUTING.md#adding-a-source).

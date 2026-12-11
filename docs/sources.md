# Sources

A source is one place Scout looks for new items. Each topic can have any number of sources, including several of the same kind (for example two RSS sources with different feed lists). In the topic editor, every source has a **label**, an **on/off switch**, the parameters below, and a **Preview** button that runs it once without saving anything.

## Common behaviour

- **Keywords.** Sources marked "uses keywords" search with the topic's keywords unless you fill in their own **Search query**. Leave the query empty in most cases; set it when a service has a powerful query syntax you want to use.
- **Look-back window.** Only items published within the topic's look-back window (14 days by default) are collected.
- **Result limit.** Each source returns at most the topic's **max results per source** (50 by default) per scan.
- **Duplicates.** Items are deduplicated per topic by a stable id (such as `arxiv:2401.01234` or `doi:10.1000/xyz`) and by normalized title, so a paper found on both arXiv and OpenAlex appears once.
- **Excluded keywords** drop items before triage, whatever source they came from.
- **Politeness.** Every request has a timeout and identifies itself as Scout. Set a **contact email** in Settings: it is added to the User-Agent and passed to OpenAlex, Crossref and PubMed, which give better service to clients that identify themselves. arXiv and Reddit requests are paced automatically.
- **Documents.** When an item links to a PDF (arXiv, open-access papers), Scout can download it for deep analysis, following the topic's download policy.

## Overview

| Kind id | Name | Category | Uses keywords | API key |
| ------- | ---- | -------- | ------------- | ------- |
| `arxiv` | arXiv | research | yes | no |
| `openalex` | OpenAlex | research | yes | no |
| `semantic_scholar` | Semantic Scholar | research | yes | no |
| `pubmed` | PubMed | research | yes | no |
| `crossref` | Crossref | research | yes | no |
| `rss` | RSS / Atom feeds | general | optional filter | no |
| `google_news` | Google News | news | yes | no |
| `hackernews` | Hacker News | community | yes | no |
| `reddit` | Reddit | community | yes | no |
| `github` | GitHub | code | yes | no |
| `youtube` | YouTube | general | optional filter | no |

The kind id is what appears in topic export files (`sources[].kind`), and the parameter keys below are the keys of `sources[].params`.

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

## Semantic Scholar

[Semantic Scholar](https://www.semanticscholar.org)'s graph of 200M+ papers across all fields, with links to open-access PDFs. The public API is rate limited and may occasionally refuse requests; Scout logs this and tries again on the next scan.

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

Posts from subreddits, optionally filtered by a keyword search. Scout uses Reddit's public feeds, which need no account but do not include vote counts, so there is no minimum-score filter.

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

The unauthenticated GitHub API allows a limited number of requests per hour per IP address, which is plenty for a handful of topics. Many topic keywords are combined into a few searches to stay within the limit.

## YouTube

New videos from YouTube channels: talks, conference recordings, tutorials and news shows. Scout reads each channel's public feed, which lists its most recent uploads; no API key is needed.

| Parameter | Key | Type | Default | Description |
| --------- | --- | ---- | ------- | ----------- |
| Channels | `channels` | list | required | One per line: a channel id (`UC...`), an `@handle` or a channel URL. Handles are resolved automatically. |
| Only items matching the topic keywords | `matchKeywords` | on/off | off | Keep only videos whose title or description contains at least one topic keyword. |

Videos have no document to download, so deep analysis is based on the title and description.

---

Missing a source? [Request it](../../../issues/new?template=feature_request.yml) or [add it](../CONTRIBUTING.md#adding-a-source).

# Zotero

Scout can send items to your [Zotero](https://www.zotero.org) library through the Zotero Web API, with their authors, abstract, date, link, DOI or arXiv id, and optionally Scout's tags, scores and summary.

## Set up

1. Open [zotero.org/settings/keys/new](https://www.zotero.org/settings/keys/new) (also linked from Scout) and create a key with **Allow library access** and **Allow write access** for your personal library.
2. In Scout, open **Settings > Integrations**, paste the key under **Zotero** and press **Save**. Scout checks the key with Zotero and shows the library's user name. The key is kept in your system's keychain. **Check** verifies it again later.
3. Optional:
   - **Collection**: where new items go. **Library root** by default; Scout lists your first 100 collections.
   - **Add tags**: Scout's tags for the item, plus its scores as `Value: 80` and `Risk: 20`. On by default.
   - **Attach the summary as a note**: the TL;DR of the deep analysis (or the triage one-liner when there is no analysis) is added as a child note titled "Scout summary". On by default.

To disconnect, press **Clear** and then **Remove**. Sending to a key of a different Zotero account resets the collection and forgets which items were sent to the old account.

## Send items

- **Reader**: the library button next to **Export** sends the item. Once it is in Zotero the button turns green; its menu opens the item in the Zotero web library or sends it again as a new item. Without a key, the button leads to Settings.
- **Item list**: right-click one or more items and choose **Send to Zotero**. Items already in Zotero are skipped; if every selected item is already there, the menu offers **Send to Zotero again**.
- **Export menu** (reader and multi-selection bar): **Send to Zotero**.
- **Starred items**: in the **Starred** view, the library button in the header sends every starred item of the topic (or of all topics) that is not in Zotero yet. The command palette (`Ctrl/Cmd K`) has the same action.

Items are sent in batches of 50. A message reports how many were sent and, if any failed, why (for example "Sent 3 items, 1 failed: ..."); details are in the activity log. Scout remembers the Zotero item each Scout item became, shows a library icon on those rows and does not send them twice unless you ask it to. Deleting an item in Scout does not touch the Zotero copy.

## How items are mapped

| Scout item | Zotero item type | Notes |
| ---------- | ---------------- | ----- |
| arXiv paper, or any paper with an arXiv link | Preprint | Repository `arXiv`, Archive ID `arXiv:2401.01234`, DOI `10.48550/arXiv.2401.01234` |
| Paper with a DOI or a journal (OpenAlex, Crossref, PubMed, Semantic Scholar, followed papers and authors) | Journal article | Publication and DOI |
| Other paper | Preprint | Repository: the source |
| Google News | Newspaper article | Publication: the publisher |
| RSS / Atom | Blog post | Blog title: the feed |
| Hacker News, Reddit | Forum post | Forum: the source; the poster as the author |
| GitHub repository or release | Computer program | Owner as programmer; the release tag as version |
| YouTube | Video recording | Channel as director |
| Anything else | Web page | |

Author lists are split into first and last names ("Ada Lovelace", "Lovelace, Ada", "Ludwig van Beethoven"); single names and organisations ("OpenAI Research Team") stay whole, as do user, owner and channel names. Every item also gets its title, abstract, URL, publication date and the date Scout found it (as Accessed).

Scout respects Zotero's rate limits: requests go one at a time, rate-limited answers are retried after the wait Zotero asks for, and a write token makes sure a retried batch is not created twice.

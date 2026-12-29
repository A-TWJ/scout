// Item and topic actions shared by the list, the reader, menus and the palette.
// Every backend call reports failures with a toast and refreshes what it changed.

import { open as openDialog, save } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { deepCostEstimate } from "../../hooks/useDeepCostHint";
import { useUi } from "../../hooks/useUi";
import { api, errMsg } from "../../lib/api";
import { confirmDestructive } from "../forms/confirm";
import { placeOf, useApp, type GraphBack } from "../../lib/store";
import type { ExportFormat, Feedback, FollowKind, GraphBasis, Item, ItemId, ItemRow, ItemStatus, Paper, PaperRef, Topic, TopicId, ZoteroSendResult } from "../../lib/types";

async function attempt<T>(fn: () => Promise<T>): Promise<T | undefined> {
  try {
    return await fn();
  } catch (e) {
    toast.error(errMsg(e));
    return undefined;
  }
}

/** Reload item lists and counts after a change. */
export function refreshItems() {
  const s = useApp.getState();
  s.bumpItems();
  s.loadStats().catch(() => {});
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** From this many deep analyses started by hand on, Scout says what they cost and asks first. */
const CONFIRM_SELECTED_ANALYSES = 5;

/** "About $1.20 with <model>." for this many deep analyses, when the price is known. */
async function deepCostNote(count: number): Promise<string> {
  const cost = await deepCostEstimate(count);
  return cost ? ` ${cost}, if each has a full document.` : "";
}

export async function analyzeItems(ids: ItemId[]) {
  if (!ids.length) return;
  if (ids.length >= CONFIRM_SELECTED_ANALYSES) {
    const cost = await deepCostNote(ids.length);
    const ask = `Run the deep analysis for ${ids.length} items? Each one reads a full document with your deep analysis model.${cost}`;
    if (!(await confirmDestructive(ask, "Analyze them all?", "Analyze"))) return;
  }
  const ok = await attempt(() => api.analyzeItems(ids));
  if (ok !== undefined) toast(`Analyzing ${plural(ids.length, "item")}`, { description: "Results appear as each one finishes." });
}

export async function triageItems(ids: ItemId[]) {
  if (!ids.length) return;
  const ok = await attempt(() => api.triageItems(ids));
  if (ok !== undefined) toast(`Triaging ${plural(ids.length, "item")}`);
}

/** From this many deep analyses, or quick triages, on, running the unfinished items again asks first. */
const CONFIRM_ANALYSES = 10;
const CONFIRM_TRIAGES = 200;

/** Runs the unfinished items of a topic (or My papers), or of everything, again: the triage or
 *  analysis that failed, and a triage for what was never scored. Many analyses ask first. */
export async function runUnfinished(topicId: TopicId | null) {
  const plan = await attempt(() => api.runUnfinishedItems(topicId, true));
  if (!plan) return;
  if (plan.triage + plan.analyze === 0) {
    toast("Nothing to run again");
    return;
  }
  if (plan.analyze >= CONFIRM_ANALYSES || plan.triage >= CONFIRM_TRIAGES) {
    const what = [
      plan.analyze > 0 ? `the deep analysis for ${plural(plan.analyze, "item")} (each reads a full document with your deep analysis model)` : "",
      plan.triage > 0 ? `the quick triage for ${plural(plan.triage, "item")}` : "",
    ].filter(Boolean);
    const cost = plan.analyze > 0 ? await deepCostNote(plan.analyze) : "";
    if (!(await confirmDestructive(`Run ${what.join(" and ")}?${cost}`, "Run them all?", "Run"))) return;
  }
  const run = await attempt(() => api.runUnfinishedItems(topicId, false));
  if (!run) return;
  const n = run.triage + run.analyze;
  if (n === 0) toast("These are already running");
  else toast(`Running ${plural(n, "item")} again`, { description: "Results appear as each one finishes." });
}

/** Moves items to another topic or to My papers, with their documents, analyses and questions. */
export async function moveItems(ids: ItemId[], topicId: TopicId) {
  if (!ids.length) return;
  const res = await attempt(() => api.moveItems(ids, topicId));
  if (!res) return;
  const s = useApp.getState();
  const place = placeOf(s, topicId);
  const name = place?.name ?? "the topic";
  // Moved out of the place being shown: the reader would keep an item that is gone from the list.
  if (res.moved > 0 && s.selectedTopicId != null && s.selectedTopicId !== topicId && s.selectedItemId != null && ids.includes(s.selectedItemId)) {
    s.selectItem(null);
  }
  refreshItems();
  const stayed = res.alreadyThere > 0 ? `${plural(res.alreadyThere, "item")} stayed: ${name} already has ${res.alreadyThere === 1 ? "it" : "them"}.` : undefined;
  if (res.moved === 0) toast(stayed ? `${name} already has ${ids.length === 1 ? "this item" : "these items"}` : "Nothing was moved");
  else
    toast.success(`Moved ${plural(res.moved, "item")} to ${name}`, {
      description: stayed ?? (place?.automation.autoTriage ? "They are scored again for their new place." : undefined),
      action: { label: "Show", onClick: () => showItem(topicId, ids[0]) },
    });
}

/** Asks for a PDF on this computer and makes it the item's document, for a paper whose PDF
 *  Scout could not download itself. */
export async function attachPdf(id: ItemId) {
  const path = await attempt(() => openDialog({ multiple: false, filters: [{ name: "PDF", extensions: ["pdf"] }] }));
  if (typeof path !== "string") return;
  const ok = await attempt(() => api.attachDocument(id, path));
  if (ok === undefined) return;
  refreshItems();
  toast.success("PDF attached", {
    description: "Analyze the item again to have the whole document read.",
    action: { label: "Analyze", onClick: () => void analyzeItems([id]) },
  });
}

export async function setStatus(ids: ItemId[], status: ItemStatus, quiet = false) {
  if (!ids.length) return;
  const ok = await attempt(() => api.setItemsStatus(ids, status));
  if (ok === undefined) return;
  refreshItems();
  if (!quiet && status === "archived") {
    toast(`Archived ${plural(ids.length, "item")}`, {
      action: { label: "Undo", onClick: () => void setStatus(ids, "read", true) },
    });
  }
}

export async function setStarred(ids: ItemId[], starred: boolean) {
  if (!ids.length) return;
  const ok = await attempt(() => Promise.all(ids.map((id) => api.setStarred(id, starred))));
  if (ok !== undefined) refreshItems();
}

/** Thumbs up / down (null clears). A thumbs down offers to archive, like archiving offers undo;
 *  `quiet` leaves that out, for a caller that archives itself. */
export async function setFeedback(ids: ItemId[], feedback: Feedback | null, quiet = false) {
  if (!ids.length) return;
  const ok = await attempt(() => api.setFeedback(ids, feedback));
  if (ok === undefined) return;
  refreshItems();
  if (feedback === "down" && !quiet) {
    toast("Marked not relevant", {
      description: "Scout uses this to calibrate future scores.",
      action: { label: "Archive", onClick: () => void setStatus(ids, "archived") },
    });
  }
}

/** "Not relevant" and out of the way in one go (the N key): thumbs down, then archive. Undo
 *  puts each item back as it was, unread ones included. */
export async function dismissItems(items: Pick<ItemRow, "id" | "status" | "feedback">[]) {
  if (!items.length) return;
  const ids = items.map((r) => r.id);
  const undo = async () => {
    for (const feedback of ["up", "down", null] as const) {
      const had = items.filter((r) => (r.feedback ?? null) === feedback).map((r) => r.id);
      if (had.length) await attempt(() => api.setFeedback(had, feedback));
    }
    for (const status of ["new", "read", "archived"] as const) {
      const had = items.filter((r) => r.status === status).map((r) => r.id);
      if (had.length) await attempt(() => api.setItemsStatus(had, status));
    }
    refreshItems();
  };
  const ok = await attempt(() => api.setFeedback(ids, "down"));
  if (ok === undefined) return;
  const archived = await attempt(() => api.setItemsStatus(ids, "archived"));
  refreshItems();
  if (archived === undefined) return;
  toast(`Marked ${ids.length === 1 ? "it" : plural(ids.length, "item")} not relevant and archived`, {
    description: "Scout uses this to calibrate future scores.",
    action: { label: "Undo", onClick: () => void undo() },
  });
}

/** Deletes items for good, after asking: there is no undo, and scans don't bring them back. */
export async function deleteItems(ids: ItemId[]) {
  if (!ids.length) return;
  const one = ids.length === 1;
  const ask =
    `Delete ${one ? "this item" : `these ${ids.length} items`}? ` +
    `${one ? "Its" : "Their"} scores, analysis, questions and downloaded document are removed, and scans won't bring ${one ? "it" : "them"} back. ` +
    `To only clear ${one ? "it" : "them"} out of the way, archive instead.`;
  if (!(await confirmDestructive(ask, one ? "Delete item?" : `Delete ${ids.length} items?`))) return;
  const ok = await attempt(() => api.deleteItems(ids));
  if (ok === undefined) return;
  const s = useApp.getState();
  if (s.selectedItemId != null && ids.includes(s.selectedItemId)) s.selectItem(null);
  refreshItems();
  toast(`Deleted ${plural(ids.length, "item")}`);
}

/** What is said while a window of Scout's gets a PDF from a site that answers only a browser. */
const THROUGH_A_WINDOW =
  "This site gives its PDF only to a web browser. Scout is getting it through a window: if the site asks you something there, do it in that window. " +
  "If the PDF shows there and the window stays open, press the download button of that view.";

/** Whether an item's analysis was made without its document, which is there now. */
const fromAbstract = (item: Pick<Item, "analysis"> | null | undefined) => item?.analysis?.basedOn === "abstract";

/** Opens an item's document: a PDF in Scout's own reader (at `page`, if given), anything else
 *  the way the system opens it; without a document, the item's page. A PDF its site gives only
 *  to a web browser is fetched through a window that is one. */
export async function openDocument(id: ItemId, page?: number) {
  const t = toast.loading("Opening document…");
  try {
    let doc = await api.readerDocument(id);
    if (doc.kind === "link" && doc.needsBrowser) {
      toast.loading(THROUGH_A_WINDOW, { id: t });
      try {
        doc = await api.fetchDocumentInWindow(id);
      } catch (e) {
        // The reader's own browser may get what Scout's window did not: the file can then be attached.
        toast.error(`${errMsg(e)} Opening the item's page instead.`, {
          id: t,
          duration: 20000,
          description: "If you download the PDF in your browser, Scout can take it from there.",
          action: { label: "Choose the PDF…", onClick: () => void attachPdf(id) },
        });
        await api.openDocument(id);
        return;
      }
      // Scans analyze such an item from its abstract: the document was out of their reach.
      const item = await api.getItem(id).catch(() => null);
      if (fromAbstract(item)) {
        toast("The whole document is here now", {
          description: "This item was analyzed from its abstract alone.",
          duration: 12000,
          action: { label: "Analyze again", onClick: () => void analyzeItems([id]) },
        });
      }
    }
    if (doc.kind === "pdf") useApp.getState().navigate({ name: "reader", itemId: id, page });
    else await api.openDocument(id);
    toast.dismiss(t);
    refreshItems();
  } catch (e) {
    toast.error(errMsg(e), { id: t });
  }
}

/** Gets the documents of several items, one after another: a plain download where the site
 *  allows it, else through a window that is a browser (a check its site runs on visitors is
 *  passed once, in the first of them). Nothing is opened. Closing the window, or Stop, ends it. */
export async function getDocuments(ids: ItemId[]) {
  if (!ids.length) return;
  const run = { stop: false };
  const t = toast.loading("Getting documents…");
  const got: ItemId[] = [];
  const stale: ItemId[] = [];
  let had = 0;
  let none = 0;
  let failed = 0;
  let done = 0;
  for (const id of ids) {
    if (run.stop) break;
    const progress = `Getting documents: ${done + 1} of ${ids.length}`;
    const stop = { label: "Stop", onClick: () => void (run.stop = true) };
    toast.loading(progress, { id: t, action: stop });
    try {
      const before = await api.getItem(id);
      let doc = await api.readerDocument(id);
      if (doc.kind === "link" && doc.needsBrowser) {
        toast.loading(progress, { id: t, description: THROUGH_A_WINDOW, action: stop });
        doc = await api.fetchDocumentInWindow(id);
      }
      if (doc.kind === "link") none++;
      else if (before.docPath) had++;
      else {
        got.push(id);
        if (fromAbstract(before)) stale.push(id);
      }
    } catch (e) {
      // Closing the window is the reader's way of saying: enough.
      if (/window was closed/i.test(errMsg(e))) run.stop = true;
      else failed++;
    }
    done++;
  }
  refreshItems();
  const left = ids.length - done;
  const notes = [
    had > 0 ? `${plural(had, "item")} had ${had === 1 ? "its" : "theirs"} already.` : "",
    none > 0 ? `${plural(none, "item")} ${none === 1 ? "has" : "have"} no PDF that Scout can get.` : "",
    failed > 0 ? `${plural(failed, "document")} did not arrive: the activity log says why.` : "",
    left > 0 || (run.stop && done < ids.length) ? `Stopped with ${plural(Math.max(left, 1), "item")} to go.` : "",
    stale.length > 0 ? `${plural(stale.length, "item")} ${stale.length === 1 ? "was" : "were"} analyzed from the abstract alone.` : "",
  ].filter(Boolean);
  toast(got.length > 0 ? `Got ${plural(got.length, "document")}` : "No new documents", {
    id: t,
    description: notes.join(" ") || undefined,
    duration: 12000,
    action: stale.length > 0 ? { label: stale.length === 1 ? "Analyze it again" : `Analyze ${stale.length} again`, onClick: () => void analyzeItems(stale) } : undefined,
  });
}

/** Opens an item's document with the system's own viewer, whatever it is. */
export async function openDocumentOutside(id: ItemId) {
  const t = toast.loading("Opening document…");
  try {
    await api.openDocument(id);
    toast.dismiss(t);
    refreshItems();
  } catch (e) {
    toast.error(errMsg(e), { id: t });
  }
}

export async function openLink(url: string | null | undefined) {
  if (!url) return;
  await attempt(() => openUrl(url));
}

export const EXPORT_FORMATS: { format: ExportFormat; label: string; ext: string }[] = [
  { format: "markdown", label: "Markdown", ext: "md" },
  { format: "bibtex", label: "BibTeX", ext: "bib" },
  { format: "csv", label: "CSV", ext: "csv" },
  { format: "json", label: "JSON", ext: "json" },
];

export async function exportItems(ids: ItemId[], format: ExportFormat) {
  if (!ids.length) return;
  const f = EXPORT_FORMATS.find((x) => x.format === format) ?? EXPORT_FORMATS[0];
  const path = await attempt(() =>
    save({
      title: `Export ${plural(ids.length, "item")}`,
      defaultPath: `scout-export.${f.ext}`,
      filters: [{ name: f.label, extensions: [f.ext] }],
    }),
  );
  if (!path) return;
  const written = await attempt(() => api.exportItems(ids, format, path));
  if (written === undefined) return;
  toast.success(`Exported ${plural(ids.length, "item")}`, {
    description: written,
    action: { label: "Show", onClick: () => void attempt(() => revealItemInDir(written)) },
  });
}

// ---------------------------------------------------------------- Zotero

/** True when a Zotero key is stored and checked. */
export function zoteroReady(): boolean {
  return (useApp.getState().settings?.zotero.userId ?? 0) > 0;
}

function reportZotero(res: ZoteroSendResult, resendIds: ItemId[]) {
  refreshItems();
  const notes = res.notesFailed > 0 ? ` ${plural(res.notesFailed, "summary note")} could not be added.` : "";
  if (res.failed.length > 0) {
    const first = res.failed[0];
    const more = res.failed.length > 1 ? ` (and ${res.failed.length - 1} more, see the activity log)` : "";
    toast.error(`Sent ${plural(res.sent, "item")}, ${res.failed.length} failed: ${first.message}${more}`, {
      description: `${first.title}.${notes}`,
    });
    return;
  }
  if (res.sent === 0 && res.skipped > 0) {
    toast(res.skipped === 1 ? "Already in Zotero" : `All ${res.skipped} items are already in Zotero`, {
      description: "Send again to add another copy.",
      action: { label: "Send again", onClick: () => void sendToZotero(resendIds, true) },
    });
    return;
  }
  const skipped = res.skipped > 0 ? ` ${res.skipped} already there.` : "";
  if (notes) toast.warning(`Sent ${plural(res.sent, "item")} to Zotero`, { description: `${skipped}${notes}`.trim() });
  else toast.success(`Sent ${plural(res.sent, "item")} to Zotero`, skipped ? { description: skipped.trim() } : undefined);
}

/** Sends items to Zotero. Items sent before are skipped unless `resend` is set. */
export async function sendToZotero(ids: ItemId[], resend = false) {
  if (!ids.length) return;
  const t = toast.loading(`Sending ${plural(ids.length, "item")} to Zotero…`);
  try {
    const res = await api.sendToZotero(ids, resend);
    toast.dismiss(t);
    reportZotero(res, ids);
  } catch (e) {
    toast.error(errMsg(e), { id: t });
  }
}

/** Sends the starred items of a topic (or of all topics) that are not in Zotero yet. */
export async function sendStarredToZotero(topicId: TopicId | null) {
  const t = toast.loading("Sending starred items to Zotero…");
  try {
    const res = await api.sendStarredToZotero(topicId);
    toast.dismiss(t);
    if (res.sent === 0 && res.skipped > 0 && res.failed.length === 0) {
      refreshItems();
      toast("All starred items are already in Zotero");
    } else {
      reportZotero(res, []);
    }
  } catch (e) {
    toast.error(errMsg(e), { id: t });
  }
}

// ---------------------------------------------------------------- topics & scanning

export async function scanNow(topicId: TopicId | null) {
  // My papers is never scanned: from there, scanning means every topic.
  const topics = useApp.getState().topics;
  if (topics.length === 0) {
    toast("No topics to scan yet", { description: "A scan fetches new items for your topics. Create one, or find a paper to read it now." });
    return;
  }
  const topic = topics.find((t) => t.id === topicId);
  const ok = await attempt(() => api.scanNow(topic?.id ?? null));
  if (ok === undefined) return;
  toast(topic ? `Scanning ${topic.name}` : "Scanning all topics");
}

/** Adds a source following a paper's citations or an author's new work to the topic. Resolves true when the topic follows it afterwards. */
export async function followSource(topicId: TopicId, kind: FollowKind, id: string, name: string): Promise<boolean> {
  const res = await attempt(() => api.followSource(topicId, kind, id, name));
  if (!res) return false;
  const what = kind === "citations" ? `new citations of “${name}”` : `new work by ${name}`;
  if (res.added) {
    useApp.getState().loadTopics().catch(() => {});
    toast.success(`Following ${what}`, { description: `Added as a source of ${res.topic.name}. New items arrive with its next scans.` });
  } else {
    toast(`Already following ${what}`, { description: `${res.topic.name} has this source already.` });
  }
  return true;
}

/** Shows an item in its topic, clearing search and filters that could hide it. */
export function showItem(topicId: TopicId, itemId: ItemId) {
  const s = useApp.getState();
  s.selectTopic(topicId);
  s.setFilter({ view: "all", search: null, minValue: null, maxRisk: null });
  s.selectItem(itemId);
  useUi.getState().setSelection([itemId], itemId);
}

/** Adds a found paper to a topic, or to My papers; `localPath` is a PDF from the user's computer
 *  to keep as its document. With `show` the new item is opened there, otherwise the toast
 *  offers to. Resolves to the item, or null when it could not be added. */
export async function addPaper(topicId: TopicId, paper: Paper, localPath: string | null = null, show = true): Promise<ItemId | null> {
  const id = await attempt(() => api.addPaper(topicId, paper, localPath));
  if (id === undefined) return null;
  const topic = placeOf(useApp.getState(), topicId);
  refreshItems();
  if (show) showItem(topicId, id);
  toast.success(topic ? addedTo(topic) : "Paper added", {
    description: paper.title,
    action: show ? undefined : { label: "Open", onClick: () => openAdded(topicId, id) },
  });
  return id;
}

/** Shows an item added from "Find a paper", closing the dialog it was added in. */
async function openAdded(topicId: TopicId, itemId: ItemId) {
  if (!(await canLeaveEditor())) return;
  useUi.getState().setFindPaper(null);
  showItem(topicId, itemId);
}

/** "Save to My papers", "Add to <topic>". */
export const addTo = (place: Topic) => `${place.kind === "library" ? "Save" : "Add"} to ${place.name}`;
/** "Saved to My papers", "Added to <topic>". */
export const addedTo = (place: Topic) => `${place.kind === "library" ? "Saved" : "Added"} to ${place.name}`;

/** Whether the screen may change: no topic editor with unsaved changes is open, or the user
 *  chose to discard them. */
export async function canLeaveEditor(): Promise<boolean> {
  if (useApp.getState().route.name !== "topic-editor" || !useUi.getState().editorDirty) return true;
  return confirmDestructive("You have unsaved changes to this topic. Leave without saving?", "Discard changes?", "Discard");
}

/** "New topic from this paper": the topic editor drafts a topic around it, once unsaved
 *  changes to an open topic are discarded. */
export async function newTopicFromPaper(ref: PaperRef, localPath: string | null = null) {
  if (await canLeaveEditor()) useApp.getState().startTopicFromPaper(ref, localPath);
}

/** Opens the citation graph around a paper, scored for `topicId` (or a topic picked there).
 *  `from` carries over what the graph it is opened from scores for, and the way back to it. */
export function exploreCitations(
  seed: PaperRef,
  topicId: TopicId | null,
  from?: { basis: GraphBasis; back: GraphBack[]; pick: TopicId | null },
) {
  useApp.getState().navigate({ name: "graph", topicId, seed, ...from });
}

/** PDFs read in one go: each is looked up on OpenAlex. */
export const MAX_PDFS = 10;

/** Opens "Find a paper" on PDFs from the user's computer, the first few when there are many. */
export function openPdfs(paths: string[]) {
  if (paths.length === 0) return;
  if (paths.length > MAX_PDFS) toast(`Scout opened the first ${MAX_PDFS} PDFs; add the others afterwards.`);
  useUi.getState().setFindPaperFiles(paths.slice(0, MAX_PDFS));
}

/** Asks for PDFs on the user's computer and opens "Find a paper" on them. */
export async function pickPdf() {
  const picked = await attempt(() => openDialog({ multiple: true, filters: [{ name: "PDF", extensions: ["pdf"] }] }));
  if (picked) openPdfs(Array.isArray(picked) ? picked : [picked]);
}

export async function stopScan() {
  await attempt(() => api.stopScan());
}

/** From this many unread items on, marking all read asks first: it can't be undone. */
const CONFIRM_MARK_READ = 50;

export async function markAllRead(topicId: TopicId | null) {
  const s = useApp.getState();
  const unread = s.stats.filter((x) => topicId == null || x.topicId === topicId);
  const count = unread.reduce((n, x) => n + x.unread, 0);
  if (count === 0) {
    toast("Nothing unread here");
    return;
  }
  // Everything at once, or a lot: one click should not wipe out what was still to read.
  const everywhere = topicId == null && unread.filter((x) => x.unread > 0).length > 1;
  if (everywhere || count >= CONFIRM_MARK_READ) {
    const where = topicId == null ? (everywhere ? " in every topic and My papers" : "") : ` in ${placeOf(s, topicId)?.name ?? "this topic"}`;
    if (!(await confirmDestructive(`Mark ${plural(count, "unread item")}${where} as read? This can't be undone.`, "Mark all read?", "Mark read"))) return;
  }
  const ok = await attempt(() => api.markAllRead(topicId));
  if (ok === undefined) return;
  refreshItems();
  toast(`Marked ${plural(count, "item")} read`);
}

/** Opens the topic editor on a copy of a topic. Nothing is saved until the reader does. */
export async function duplicateTopic(topicId: TopicId) {
  if (!(await canLeaveEditor())) return;
  const copy = await attempt(() => api.duplicateTopic(topicId));
  if (!copy) return;
  // The editor it opens in says the rest: the name ends in "(copy)" and nothing is created yet.
  useApp.getState().startTopicDraft(copy);
}

/** Opens the topic editor on a topic read from a file or pasted. Nothing is saved until the reader does. */
export async function openImportedTopic(topic: Topic) {
  if (!(await canLeaveEditor())) return;
  useApp.getState().startTopicDraft(topic);
}

/** Pauses or resumes the scans Scout starts on its own. Scans started by hand still run. */
export async function setScansPaused(paused: boolean) {
  const ok = await attempt(() => api.setScansPaused(paused));
  if (ok === undefined) return;
  toast(paused ? "Scheduled scans paused" : "Scheduled scans resumed", {
    description: paused ? "Topics are scanned only when you start a scan." : undefined,
    action: paused ? { label: "Resume", onClick: () => void setScansPaused(false) } : undefined,
  });
}

/** Save a topic's setup (no items or secrets) as a JSON file. */
export async function exportTopic(topicId: TopicId) {
  const topic = useApp.getState().topics.find((t) => t.id === topicId);
  const base = (topic?.name || "topic").replace(/[^\w\- ]+/g, "").trim().replace(/\s+/g, "-").toLowerCase();
  let path: string | null;
  try {
    path = await save({ defaultPath: `${base || "topic"}.scout.json`, filters: [{ name: "Scout topic", extensions: ["json"] }] });
  } catch (e) {
    toast.error(errMsg(e));
    return;
  }
  if (!path) return;
  const saved = await attempt(() => api.exportTopicFile(topicId, path));
  if (saved === undefined) return;
  toast.success("Topic exported", {
    description: saved,
    action: { label: "Show", onClick: () => void revealItemInDir(saved).catch(() => {}) },
  });
}

export async function deleteTopic(topicId: TopicId) {
  const ok = await attempt(() => api.deleteTopic(topicId));
  if (ok === undefined) return;
  const s = useApp.getState();
  if (s.selectedTopicId === topicId) s.selectTopic(null);
  await Promise.all([s.loadTopics().catch(() => {}), s.loadStats().catch(() => {})]);
  s.bumpItems();
  toast("Topic deleted");
}

export async function toggleTheme() {
  const s = useApp.getState();
  const dark = document.documentElement.classList.contains("dark");
  await attempt(() => s.updateSettings({ theme: dark ? "light" : "dark" }));
}

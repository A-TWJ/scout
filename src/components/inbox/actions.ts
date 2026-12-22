// Item and topic actions shared by the list, the reader, menus and the palette.
// Every backend call reports failures with a toast and refreshes what it changed.

import { open as openDialog, save } from "@tauri-apps/plugin-dialog";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { useUi } from "../../hooks/useUi";
import { api, errMsg } from "../../lib/api";
import { confirmDestructive } from "../forms/confirm";
import { placeOf, useApp } from "../../lib/store";
import type { ExportFormat, Feedback, FollowKind, ItemId, ItemStatus, Paper, PaperRef, Topic, TopicId, ZoteroSendResult } from "../../lib/types";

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

export async function analyzeItems(ids: ItemId[]) {
  if (!ids.length) return;
  const ok = await attempt(() => api.analyzeItems(ids));
  if (ok !== undefined) toast(`Analyzing ${plural(ids.length, "item")}`, { description: "Results appear as each one finishes." });
}

export async function triageItems(ids: ItemId[]) {
  if (!ids.length) return;
  const ok = await attempt(() => api.triageItems(ids));
  if (ok !== undefined) toast(`Triaging ${plural(ids.length, "item")}`);
}

/** Runs triage or analysis again for every item it failed on, in a topic (or My papers) or everywhere. */
export async function retryFailed(topicId: TopicId | null) {
  const n = await attempt(() => api.retryFailedItems(topicId));
  if (n === undefined) return;
  if (n === 0) toast("Nothing to retry");
  else toast(`Retrying ${plural(n, "item")}`, { description: "Results appear as each one finishes." });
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

/** Thumbs up / down (null clears). A thumbs down offers to archive, like archiving offers undo. */
export async function setFeedback(ids: ItemId[], feedback: Feedback | null) {
  if (!ids.length) return;
  const ok = await attempt(() => api.setFeedback(ids, feedback));
  if (ok === undefined) return;
  refreshItems();
  if (feedback === "down") {
    toast("Marked not relevant", {
      description: "Scout uses this to calibrate future scores.",
      action: { label: "Archive", onClick: () => void setStatus(ids, "archived") },
    });
  }
}

export async function deleteItems(ids: ItemId[]) {
  if (!ids.length) return;
  const ok = await attempt(() => api.deleteItems(ids));
  if (ok === undefined) return;
  const s = useApp.getState();
  if (s.selectedItemId != null && ids.includes(s.selectedItemId)) s.selectItem(null);
  refreshItems();
  toast(`Deleted ${plural(ids.length, "item")}`);
}

export async function openDocument(id: ItemId) {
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

/** Adds a found paper to a topic, or to My papers, and shows it there; `localPath` is a PDF
 *  from the user's computer to keep as its document. Resolves true on success. */
export async function addPaper(topicId: TopicId, paper: Paper, localPath: string | null = null): Promise<boolean> {
  const id = await attempt(() => api.addPaper(topicId, paper, localPath));
  if (id === undefined) return false;
  const topic = placeOf(useApp.getState(), topicId);
  refreshItems();
  showItem(topicId, id);
  toast.success(topic ? addedTo(topic) : "Paper added", { description: paper.title });
  return true;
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

/** Opens the citation graph around a paper, scored for `topicId` (or a topic picked there). */
export function exploreCitations(seed: PaperRef, topicId: TopicId | null) {
  useApp.getState().navigate({ name: "graph", topicId, seed });
}

/** Asks for a PDF on the user's computer and opens "Find a paper" on it. */
export async function pickPdf() {
  const path = await attempt(() => openDialog({ multiple: false, filters: [{ name: "PDF", extensions: ["pdf"] }] }));
  if (typeof path === "string") useUi.getState().setFindPaperFile(path);
}

export async function stopScan() {
  await attempt(() => api.stopScan());
}

export async function markAllRead(topicId: TopicId | null) {
  const ok = await attempt(() => api.markAllRead(topicId));
  if (ok !== undefined) refreshItems();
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

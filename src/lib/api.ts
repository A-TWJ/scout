// Typed wrappers for every Tauri command. This is the contract with
// src-tauri/src/commands.rs: the command name and argument names must match.
// Tauri converts camelCase argument keys here to snake_case Rust parameters.

import type { Update } from "@tauri-apps/plugin-updater";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  BackupInfo,
  Channel,
  ChannelInfo,
  ChatMessage,
  DocAction,
  CitationGraph,
  GraphBasis,
  LibrarySettings,
  MoveResult,
  NoteHit,
  UnfinishedRun,
  ExportFormat,
  Feedback,
  FollowAuthor,
  FollowKind,
  FollowResult,
  FollowTargets,
  GraphScores,
  GraphScoring,
  Item,
  ItemFilter,
  ItemId,
  ItemRow,
  ItemStatus,
  LogEntry,
  Paper,
  PaperRef,
  ProviderConfig,
  ScanStatus,
  Settings,
  SourceInfo,
  Topic,
  TopicBriefing,
  TopicFromPaper,
  TopicId,
  TopicStats,
  TopicSuggestion,
  NewItemPreview,
  UpdateInfo,
  UsageSummary,
  ZoteroAccount,
  ZoteroCollection,
  ZoteroSendResult,
  TopicTest,
  TriageSample,
  Annotation,
  AskContext,
  AskOptions,
  ReaderDoc,
  OcrState,
  PageText,
} from "./types";

export const api = {
  // ---- topics
  /** The topics the user follows; My papers is not among them. */
  listTopics: () => invoke<Topic[]>("list_topics"),
  /** My papers: where papers saved without a topic are kept. */
  getLibrary: () => invoke<Topic>("get_library"),
  /** Sets the reader profile of My papers and whether saved papers are analyzed right away. */
  saveLibrary: (settings: LibrarySettings) => invoke<Topic>("save_library", { settings }),
  getTopic: (id: TopicId) => invoke<Topic>("get_topic", { id }),
  /** Insert (id 0) or update. Returns the saved topic. */
  saveTopic: (topic: Topic) => invoke<Topic>("save_topic", { topic }),
  deleteTopic: (id: TopicId) => invoke<void>("delete_topic", { id }),
  /** A Topic with sensible defaults (id 0) that the editor starts from. */
  newTopicTemplate: () => invoke<Topic>("new_topic_template"),
  /** AI drafts a full topic (keywords, sources, profile, scoring) from one sentence. Not saved. */
  generateTopic: (description: string) => invoke<Topic>("generate_topic", { description }),
  /** Drafts a topic around a paper (with AI when a provider is set up). Not saved. */
  generateTopicFromPaper: (paper: PaperRef) => invoke<TopicFromPaper>("generate_topic_from_paper", { paper }),
  /** AI proposes a better profile and keywords from the topic's liked and disliked items. Not saved. */
  suggestTopicChanges: (topic: Topic) => invoke<TopicSuggestion>("suggest_topic_changes", { topic }),
  topicStats: () => invoke<TopicStats[]>("topic_stats"),
  exportTopic: (id: TopicId) => invoke<string>("export_topic", { id }),
  /** Reads pasted topic JSON as a draft for the editor (id 0). Not saved. */
  importTopic: (json: string) => invoke<Topic>("import_topic", { json }),
  /** Writes the topic JSON to a file; returns the final path. */
  exportTopicFile: (id: TopicId, path: string) => invoke<string>("export_topic_file", { id, path }),
  /** Reads a topic JSON file as a draft for the editor (id 0). Not saved. */
  importTopicFile: (path: string) => invoke<Topic>("import_topic_file", { path }),
  /** A copy of a topic as a draft for the editor (id 0). Not saved. */
  duplicateTopic: (id: TopicId) => invoke<Topic>("duplicate_topic", { id }),
  /** What the topic in the editor would find if scanned now. Nothing is stored and no AI is used. */
  testTopic: (topic: Topic) => invoke<TopicTest>("test_topic", { topic }),
  /** The quick triage a few items of a topic test would get (at most 5). Nothing is stored. */
  testTopicTriage: (topic: Topic, items: NewItemPreview[]) => invoke<TriageSample[]>("test_topic_triage", { topic, items }),

  // ---- sources
  listSourceKinds: () => invoke<SourceInfo[]>("list_source_kinds"),
  /** Source kinds that have an API key stored in the keychain. */
  sourceKeysStored: () => invoke<string[]>("source_keys_stored"),
  /** Stores a source's API key; an empty key removes it. */
  setSourceKey: (kind: string, key: string) => invoke<void>("set_source_key", { kind, key }),
  /** Runs one source once and returns what it would fetch, without saving. */
  previewSource: (kind: string, params: Record<string, unknown>, keywords: string[]) =>
    invoke<NewItemPreview[]>("preview_source", { kind, params, keywords }),
  /** The item's paper on OpenAlex and its first authors, marked when its topic follows them. */
  followTargets: (itemId: ItemId) => invoke<FollowTargets>("follow_targets", { itemId }),
  /** Looks up a DOI, arXiv id, OpenAlex id or URL, or an exact title on OpenAlex. */
  resolvePaper: (input: string) => invoke<FollowTargets>("resolve_paper", { input }),
  /** OpenAlex authors matching a name, ORCID or author id. */
  searchAuthors: (query: string) => invoke<FollowAuthor[]>("search_authors", { query }),
  /** Adds a source following this paper (id: OpenAlex work id) or author to the topic and saves it. */
  followSource: (topicId: TopicId, kind: FollowKind, id: string, name: string) =>
    invoke<FollowResult>("follow_source", { topicId, kind, id, name }),
  /** Papers on OpenAlex matching a DOI, arXiv id, link or title words, marked when already in the inbox. */
  searchPapers: (query: string, page = 1) => invoke<Paper[]>("search_papers", { query, page }),
  /** Adds a found paper to a topic (or returns the item it already is there). */
  addPaper: (topicId: TopicId, paper: Paper, localPath: string | null = null) =>
    invoke<ItemId>("add_paper", { topicId, paper, localPath }),
  /** Reads a PDF from the user's computer and, when `online`, looks it up on OpenAlex. */
  readLocalPaper: (path: string, online = true) => invoke<Paper>("read_local_paper", { path, online }),
  /** The citation graph around a paper, 1 to 3 levels deep, with the scores known for the topic
   *  or, with basis "paper", against the paper itself. */
  citationGraph: (topicId: TopicId | null, seed: PaperRef, depth: number, basis: GraphBasis) =>
    invoke<CitationGraph>("citation_graph", { topicId, seed, depth, basis }),
  /** Adds the works citing and cited by one paper of the graph. */
  expandGraph: (graph: CitationGraph, workId: string) => invoke<CitationGraph>("expand_graph", { graph, workId }),
  /** Fills in the scores known for the topic, or against the graph's paper, and scores the other
   *  papers in the background (see onGraphScores). */
  scoreGraph: (topicId: TopicId, graph: CitationGraph, basis: GraphBasis) =>
    invoke<GraphScoring>("score_graph", { topicId, graph, basis }),
  stopGraphScores: () => invoke<void>("stop_graph_scores"),

  // ---- items
  listItems: (filter: ItemFilter) => invoke<ItemRow[]>("list_items", { filter }),
  getItem: (id: ItemId) => invoke<Item>("get_item", { id }),
  setItemsStatus: (ids: ItemId[], status: ItemStatus) => invoke<void>("set_items_status", { ids, status }),
  setStarred: (id: ItemId, starred: boolean) => invoke<void>("set_starred", { id, starred }),
  /** Thumbs up / down on items; null clears the reaction. */
  setFeedback: (ids: ItemId[], feedback: Feedback | null) => invoke<void>("set_feedback", { ids, feedback }),
  deleteItems: (ids: ItemId[]) => invoke<void>("delete_items", { ids }),
  /** Queue cheap triage for these items. Progress arrives through events. */
  triageItems: (ids: ItemId[]) => invoke<void>("triage_items", { ids }),
  /** Queue deep analysis for these items. */
  analyzeItems: (ids: ItemId[]) => invoke<void>("analyze_items", { ids }),
  /** Runs the unfinished items of a topic (or of everything) again: what failed, and a triage for
   *  what was never scored. With `dryRun` nothing starts; the answer says how many there are. */
  runUnfinishedItems: (topicId: TopicId | null, dryRun: boolean) =>
    invoke<UnfinishedRun>("run_unfinished_items", { topicId, dryRun }),
  /** Moves items to another topic or to My papers. */
  moveItems: (ids: ItemId[], topicId: TopicId) => invoke<MoveResult>("move_items", { ids, topicId }),
  /** Makes a PDF on this computer the item's document. */
  attachDocument: (id: ItemId, path: string) => invoke<void>("attach_document", { id, path }),
  /** Download the document if needed, then open it with the OS viewer. Returns the path. */
  openDocument: (id: ItemId) => invoke<string>("open_document", { id }),
  /** The questions and answers about an item, oldest first. */
  itemChat: (itemId: ItemId) => invoke<ChatMessage[]>("item_chat", { itemId }),
  /** Asks the deep model a question about the item's document; resolves with the whole conversation.
   *  `options`: the selected passage, and what may be looked up online for this one question. */
  askItem: (itemId: ItemId, question: string, options: AskOptions | null = null) =>
    invoke<ChatMessage[]>("ask_item", { itemId, question, options }),
  /** Proposes searches of OpenAlex for a question; nothing is searched until the reader sends them with it. */
  planLookup: (itemId: ItemId, question: string, context: AskContext | null) =>
    invoke<string[]>("plan_lookup", { itemId, question, context }),
  /** What opening the item's document comes to, downloading it first when needed. */
  readerDocument: (id: ItemId) => invoke<ReaderDoc>("reader_document", { id }),
  /** Fetches the item's PDF through a window that loads its site like a browser (for sites that
   *  give the file to nothing else). Resolves once the document is there, or says why it is not. */
  fetchDocumentInWindow: (id: ItemId) => invoke<ReaderDoc>("fetch_document_in_window", { id }),
  /** The bytes of the item's PDF, for Scout's reader. */
  readDocument: (id: ItemId) => invoke<ArrayBuffer>("read_document", { id }),
  /** The reader's highlights and notes on an item, in reading order. */
  listAnnotations: (itemId: ItemId) => invoke<Annotation[]>("list_annotations", { itemId }),
  /** The highlights and notes, on any item's document, that have every word of `query`. */
  searchNotes: (query: string) => invoke<NoteHit[]>("search_notes", { query }),
  /** Adds a highlight or note (id 0), or changes the colour and comment of one. */
  saveAnnotation: (annotation: Annotation) => invoke<Annotation>("save_annotation", { annotation }),
  deleteAnnotation: (id: number) => invoke<void>("delete_annotation", { id }),
  /** Whether Scout can read scanned pages yet. */
  ocrState: () => invoke<OcrState>("ocr_state"),
  /** Downloads what reading scanned pages takes (12 MB, once). */
  prepareOcr: () => invoke<OcrState>("prepare_ocr"),
  /** What Scout read on the pages of an item's scan so far. */
  listPageText: (itemId: ItemId) => invoke<PageText[]>("list_page_text", { itemId }),
  /** Reads the text of one page from its image (a byte of grey per pixel) and keeps it. */
  recognizePage: (itemId: ItemId, page: number, width: number, height: number, grey: Uint8Array) =>
    invoke<PageText>("recognize_page", grey, { headers: { "x-item": String(itemId), "x-page": String(page), "x-width": String(width), "x-height": String(height) } }),
  /** Shows the model a picture (a PNG) of a diagram one of its answers drew, to confirm or
   *  correct it. `index`: which of the answer's actions. Returns the action as it is now. */
  lookAtDiagram: (itemId: ItemId, chatId: number, index: number, png: Uint8Array) =>
    invoke<DocAction>("look_at_diagram", png, { headers: { "x-item": String(itemId), "x-chat": String(chatId), "x-index": String(index) } }),
  clearItemChat: (itemId: ItemId) => invoke<void>("clear_item_chat", { itemId }),
  /** The latest digest briefing of a topic, unless dismissed. */
  topicBriefing: (topicId: TopicId) => invoke<TopicBriefing | null>("topic_briefing", { topicId }),
  dismissBriefing: (topicId: TopicId) => invoke<void>("dismiss_briefing", { topicId }),
  /** Mark every item of a topic (or all topics) read. */
  markAllRead: (topicId: TopicId | null) => invoke<void>("mark_all_read", { topicId }),
  /** Writes the export file and returns its path. */
  exportItems: (ids: ItemId[], format: ExportFormat, path: string) =>
    invoke<string>("export_items", { ids, format, path }),

  // ---- Zotero
  /** Checks and stores the Zotero API key (empty removes it); returns the saved settings. */
  setZoteroKey: (key: string) => invoke<Settings>("set_zotero_key", { key }),
  checkZotero: () => invoke<ZoteroAccount>("check_zotero"),
  zoteroCollections: () => invoke<ZoteroCollection[]>("zotero_collections"),
  /** Items sent before are skipped unless `resend` is set. */
  sendToZotero: (ids: ItemId[], resend: boolean) => invoke<ZoteroSendResult>("send_to_zotero", { ids, resend }),
  sendStarredToZotero: (topicId: TopicId | null) => invoke<ZoteroSendResult>("send_starred_to_zotero", { topicId }),

  // ---- scanning
  scanNow: (topicId: TopicId | null) => invoke<void>("scan_now", { topicId }),
  stopScan: () => invoke<void>("stop_scan"),
  scanStatus: () => invoke<ScanStatus>("scan_status"),
  /** Pauses or resumes scheduled scans, as the tray menu does. */
  setScansPaused: (paused: boolean) => invoke<void>("set_scans_paused", { paused }),
  getLogs: (limit: number) => invoke<LogEntry[]>("get_logs", { limit }),
  clearLogs: () => invoke<void>("clear_logs"),

  // ---- AI providers
  listProviders: () => invoke<ProviderConfig[]>("list_providers"),
  /** Ready-made templates (Anthropic, OpenAI, OpenRouter, Ollama, LM Studio, custom) for "Add provider". */
  providerPresets: () => invoke<ProviderConfig[]>("provider_presets"),
  /** Make this provider the one used for all AI calls. */
  setActiveProvider: (id: string) => invoke<void>("set_active_provider", { id }),
  /** apiKey: undefined/null keeps the stored key, "" deletes it. */
  saveProvider: (provider: ProviderConfig, apiKey?: string | null) =>
    invoke<ProviderConfig>("save_provider", { provider, apiKey: apiKey ?? null }),
  deleteProvider: (id: string) => invoke<void>("delete_provider", { id }),
  /** Sends a tiny request; resolves with a short success message. */
  testProvider: (id: string) => invoke<string>("test_provider", { id }),
  listModels: (id: string) => invoke<string[]>("list_models", { id }),

  // ---- notification channels
  listChannelKinds: () => invoke<ChannelInfo[]>("list_channel_kinds"),
  listChannels: () => invoke<Channel[]>("list_channels"),
  /** secrets: only the keys present are updated; "" deletes a stored secret. */
  saveChannel: (channel: Channel, secrets: Record<string, string>) =>
    invoke<Channel>("save_channel", { channel, secrets }),
  deleteChannel: (id: string) => invoke<void>("delete_channel", { id }),
  testChannel: (id: string) => invoke<void>("test_channel", { id }),

  // ---- settings & misc
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  usageSummary: (days: number) => invoke<UsageSummary>("usage_summary", { days }),
  checkUpdates: () => invoke<UpdateInfo>("check_updates"),
  /** The signed update for the release `checkUpdates` reports, as the updater's `Update` takes it. */
  prepareUpdate: () => invoke<ConstructorParameters<typeof Update>[0] | null>("prepare_update"),
  /** Writes everything Scout keeps (without API keys) to one zip file. */
  createBackup: (path: string, withDocuments: boolean) => invoke<BackupInfo>("create_backup", { path, withDocuments }),
  /** What a backup file holds. */
  inspectBackup: (path: string) => invoke<BackupInfo>("inspect_backup", { path }),
  /** Readies a backup to replace the current data; it takes effect when Scout restarts. */
  restoreBackup: (path: string) => invoke<BackupInfo>("restore_backup", { path }),
  dataDir: () => invoke<string>("data_dir"),
  appVersion: () => invoke<string>("app_version"),
};

// ---- events emitted by the backend
export const EVENTS = {
  log: "scout://log", // payload: LogEntry
  itemsChanged: "scout://items-changed", // payload: { topicId: number | null }
  scanStatus: "scout://scan-status", // payload: ScanStatus
  busyItems: "scout://busy-items", // payload: number[]
  navigate: "scout://navigate", // payload: { itemId?: number, topicId?: number } (from tray/notification click)
  graphScores: "scout://graph-scores", // payload: GraphScores
} as const;

export function onLog(cb: (e: LogEntry) => void): Promise<UnlistenFn> {
  return listen<LogEntry>(EVENTS.log, (e) => cb(e.payload));
}
export function onItemsChanged(cb: (topicId: TopicId | null) => void): Promise<UnlistenFn> {
  return listen<{ topicId: TopicId | null }>(EVENTS.itemsChanged, (e) => cb(e.payload.topicId));
}
export function onScanStatus(cb: (s: ScanStatus) => void): Promise<UnlistenFn> {
  return listen<ScanStatus>(EVENTS.scanStatus, (e) => cb(e.payload));
}
export function onBusyItems(cb: (ids: ItemId[]) => void): Promise<UnlistenFn> {
  return listen<ItemId[]>(EVENTS.busyItems, (e) => cb(e.payload));
}
export function onNavigate(cb: (t: { itemId?: ItemId; topicId?: TopicId }) => void): Promise<UnlistenFn> {
  return listen<{ itemId?: ItemId; topicId?: TopicId }>(EVENTS.navigate, (e) => cb(e.payload));
}
export function onGraphScores(cb: (s: GraphScores) => void): Promise<UnlistenFn> {
  return listen<GraphScores>(EVENTS.graphScores, (e) => cb(e.payload));
}

/** Tauri rejects with a string; normalize to a readable message. */
export function errMsg(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

/** Whether an OpenAlex error is its rate limit or daily budget (an API key helps). */
export const isRateLimited = (msg: string | null | undefined): boolean => !!msg && /HTTP 429|rate limit|budget/i.test(msg);

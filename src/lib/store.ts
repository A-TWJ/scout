// Global UI state shared by all views.

import { useMemo } from "react";
import { create } from "zustand";
import { api } from "./api";
import type { GraphBasis, ItemFilter, ItemId, LibrarySettings, PaperRef, ScanStatus, Settings, Topic, TopicId, TopicStats } from "./types";

/** Which main screen is shown. */
export type Route =
  | { name: "inbox" }
  | { name: "settings"; tab?: "general" | "ai" | "notifications" | "integrations" | "usage" | "about" }
  | { name: "topic-editor"; topicId: TopicId | null } // null = create new
  // Citation graph; topicId null = no topic chosen yet. `basis` and `back` carry over from the
  // graph it was opened from ("Explore from here"): what to score for, and the way back.
  // `pick` is the topic chosen in the header when the graph has none of its own.
  | { name: "graph"; topicId: TopicId | null; seed: PaperRef; basis?: GraphBasis; back?: GraphBack[]; pick?: TopicId | null }
  // The document reader on an item's PDF, at a page when one is asked for, or on one of its
  // notes (by id).
  | { name: "reader"; itemId: ItemId; page?: number; note?: number }
  | { name: "onboarding" };

/** A citation graph to go back to, with the title it was shown under. */
export interface GraphBack {
  topicId: TopicId | null;
  /** The topic picked in its header, when it had none of its own. */
  pick: TopicId | null;
  seed: PaperRef;
  title: string;
}

/** A paper to draft a new topic from, with a PDF from the user's computer to keep as its document. */
export interface PaperStart {
  ref: PaperRef;
  localPath: string | null;
}

interface AppState {
  route: Route;
  /** The topics the user follows. */
  topics: Topic[];
  /** My papers: papers saved without a topic. Selected and listed like a topic, never scanned or edited. */
  library: Topic | null;
  stats: TopicStats[];
  settings: Settings | null;
  scan: ScanStatus | null;
  busyItems: ItemId[];

  /** null = "All topics". */
  selectedTopicId: TopicId | null;
  selectedItemId: ItemId | null;
  filter: ItemFilter;
  /** Bumped whenever item lists must reload. */
  itemsVersion: number;
  /** "New topic from this paper": what the topic editor drafts from when it opens. */
  topicFromPaper: PaperStart | null;
  /** An imported or duplicated topic the editor opens on, unsaved. */
  topicDraft: Topic | null;

  navigate: (r: Route) => void;
  selectTopic: (id: TopicId | null) => void;
  selectItem: (id: ItemId | null) => void;
  setFilter: (patch: Partial<ItemFilter>) => void;
  setScan: (s: ScanStatus) => void;
  setBusy: (ids: ItemId[]) => void;
  bumpItems: () => void;
  /** Opens the topic editor on a new topic drafted around a paper. */
  startTopicFromPaper: (ref: PaperRef, localPath?: string | null) => void;
  clearTopicFromPaper: () => void;
  /** Opens the topic editor on an unsaved topic: an import, or the copy of a topic. */
  startTopicDraft: (topic: Topic) => void;
  clearTopicDraft: () => void;

  loadTopics: () => Promise<void>;
  /** Sets the reader profile of My papers and whether saved papers are analyzed right away. */
  saveLibrary: (settings: LibrarySettings) => Promise<void>;
  loadStats: () => Promise<void>;
  loadSettings: () => Promise<void>;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
}

export const useApp = create<AppState>((set, get) => ({
  route: { name: "inbox" },
  topics: [],
  library: null,
  stats: [],
  settings: null,
  scan: null,
  busyItems: [],
  selectedTopicId: null,
  selectedItemId: null,
  filter: { view: "all", sort: "published" },
  itemsVersion: 0,
  topicFromPaper: null,
  topicDraft: null,

  navigate: (route) => set({ route }),
  selectTopic: (id) => set({ selectedTopicId: id, selectedItemId: null, route: { name: "inbox" } }),
  selectItem: (id) => set({ selectedItemId: id }),
  setFilter: (patch) => set({ filter: { ...get().filter, ...patch } }),
  setScan: (scan) => set({ scan, busyItems: scan.busyItems ?? get().busyItems }),
  setBusy: (busyItems) => set({ busyItems }),
  bumpItems: () => set({ itemsVersion: get().itemsVersion + 1 }),
  startTopicFromPaper: (ref, localPath = null) =>
    set({ topicFromPaper: { ref, localPath }, route: { name: "topic-editor", topicId: null } }),
  clearTopicFromPaper: () => set({ topicFromPaper: null }),
  startTopicDraft: (topic) => set({ topicDraft: { ...topic, id: 0 }, topicFromPaper: null, route: { name: "topic-editor", topicId: null } }),
  clearTopicDraft: () => set({ topicDraft: null }),

  saveLibrary: async (settings) => set({ library: await api.saveLibrary(settings) }),
  loadTopics: async () => {
    // My papers is loaded on its own, so the topics show even if it can't be.
    const library = api.getLibrary().catch(() => get().library);
    set({ topics: await api.listTopics() });
    set({ library: await library });
  },
  loadStats: async () => set({ stats: await api.topicStats() }),
  loadSettings: async () => set({ settings: await api.getSettings() }),
  updateSettings: async (patch) => {
    const cur = get().settings;
    if (!cur) return;
    const saved = await api.saveSettings({ ...cur, ...patch });
    set({ settings: saved });
  },
}));

/** Everywhere an item can be: My papers first, then the topics. */
export const places = (s: Pick<AppState, "topics" | "library">): Topic[] => (s.library ? [s.library, ...s.topics] : s.topics);

/** The topic, or My papers, with this id. */
export const placeOf = (s: Pick<AppState, "topics" | "library">, id: TopicId | null | undefined): Topic | undefined =>
  id == null ? undefined : s.library?.id === id ? s.library : s.topics.find((t) => t.id === id);

/** "📚 My papers": a topic's name with its icon. */
export const placeLabel = (t: Topic) => `${t.icon ? `${t.icon} ` : ""}${t.name}`;

/** My papers and the topics, for lists and menus. */
export function usePlaces(): Topic[] {
  const topics = useApp((s) => s.topics);
  const library = useApp((s) => s.library);
  return useMemo(() => places({ topics, library }), [topics, library]);
}

/** Apply Settings.theme to <html>. Call on load and when settings change. */
export function applyTheme(theme: Settings["theme"] | undefined) {
  const dark =
    theme === "dark" || ((theme ?? "system") === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
}

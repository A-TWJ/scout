// Global UI state shared by all views.

import { create } from "zustand";
import { api } from "./api";
import type { ItemFilter, ItemId, PaperRef, ScanStatus, Settings, Topic, TopicId, TopicStats } from "./types";

/** Which main screen is shown. */
export type Route =
  | { name: "inbox" }
  | { name: "settings"; tab?: "general" | "ai" | "notifications" | "integrations" | "usage" | "about" }
  | { name: "topic-editor"; topicId: TopicId | null } // null = create new
  | { name: "graph"; topicId: TopicId | null; seed: PaperRef } // citation graph; null = no topic chosen yet
  | { name: "onboarding" };

/** A paper to draft a new topic from, with a PDF from the user's computer to keep as its document. */
export interface PaperStart {
  ref: PaperRef;
  localPath: string | null;
}

interface AppState {
  route: Route;
  topics: Topic[];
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

  loadTopics: () => Promise<void>;
  loadStats: () => Promise<void>;
  loadSettings: () => Promise<void>;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
}

export const useApp = create<AppState>((set, get) => ({
  route: { name: "inbox" },
  topics: [],
  stats: [],
  settings: null,
  scan: null,
  busyItems: [],
  selectedTopicId: null,
  selectedItemId: null,
  filter: { view: "all", sort: "published" },
  itemsVersion: 0,
  topicFromPaper: null,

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

  loadTopics: async () => set({ topics: await api.listTopics() }),
  loadStats: async () => set({ stats: await api.topicStats() }),
  loadSettings: async () => set({ settings: await api.getSettings() }),
  updateSettings: async (patch) => {
    const cur = get().settings;
    if (!cur) return;
    const saved = await api.saveSettings({ ...cur, ...patch });
    set({ settings: saved });
  },
}));

/** Apply Settings.theme to <html>. Call on load and when settings change. */
export function applyTheme(theme: Settings["theme"] | undefined) {
  const dark =
    theme === "dark" || ((theme ?? "system") === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
}

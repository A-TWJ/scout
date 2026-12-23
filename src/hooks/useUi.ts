// UI-only state that is not part of the shared app store: overlays, the log buffer
// and the inbox multi-selection.

import { create } from "zustand";
import type { ItemId, LogEntry, TopicId } from "../lib/types";

const MAX_LOGS = 1000;

interface UiState {
  paletteOpen: boolean;
  logOpen: boolean;
  logs: LogEntry[];
  /** Multi-selection in the item list (always contains the focused item when non-empty). */
  selection: ItemId[];
  /** Anchor for shift-click ranges. */
  anchor: ItemId | null;
  /** "Find a paper" dialog: open with a query (may be empty) or PDFs to read, or closed.
   *  `target` is where the paper should go when the dialog was opened from that place. */
  findPaper: (({ query: string } | { files: string[] }) & { target?: TopicId }) | null;
  /** The open topic editor has unsaved changes. */
  editorDirty: boolean;
  /** "Import topic" dialog. */
  importTopicOpen: boolean;
  /** The list of keyboard shortcuts. */
  shortcutsOpen: boolean;

  setPaletteOpen: (open: boolean) => void;
  setLogOpen: (open: boolean) => void;
  setLogs: (logs: LogEntry[]) => void;
  pushLog: (e: LogEntry) => void;
  clearLogs: () => void;
  setSelection: (ids: ItemId[], anchor?: ItemId | null) => void;
  setFindPaper: (query: string | null, target?: TopicId) => void;
  /** Opens "Find a paper" on PDFs from the user's computer. */
  setFindPaperFiles: (paths: string[]) => void;
  setEditorDirty: (dirty: boolean) => void;
  setImportTopicOpen: (open: boolean) => void;
  setShortcutsOpen: (open: boolean) => void;
}

export const useUi = create<UiState>((set, get) => ({
  paletteOpen: false,
  logOpen: false,
  logs: [],
  selection: [],
  anchor: null,
  findPaper: null,
  editorDirty: false,
  importTopicOpen: false,
  shortcutsOpen: false,

  setPaletteOpen: (paletteOpen) => set({ paletteOpen }),
  setLogOpen: (logOpen) => set({ logOpen }),
  setLogs: (logs) => set({ logs: logs.slice(-MAX_LOGS) }),
  pushLog: (e) => {
    const logs = get().logs;
    const next = logs.length >= MAX_LOGS ? logs.slice(logs.length - MAX_LOGS + 1) : logs.slice();
    next.push(e);
    set({ logs: next });
  },
  clearLogs: () => set({ logs: [] }),
  setSelection: (selection, anchor) => set(anchor === undefined ? { selection } : { selection, anchor }),
  setFindPaper: (query, target) => set({ findPaper: query === null ? null : { query, target } }),
  // Picking a PDF inside the open dialog keeps where the paper should go.
  setFindPaperFiles: (files) => set({ findPaper: { files, target: get().findPaper?.target } }),
  setEditorDirty: (editorDirty) => set({ editorDirty }),
  setImportTopicOpen: (importTopicOpen) => set({ importTopicOpen }),
  setShortcutsOpen: (shortcutsOpen) => set({ shortcutsOpen }),
}));

/** Focus the item search box (used by "/" and the command palette). */
export const SEARCH_INPUT_ID = "scout-item-search";
export const READER_SCROLL_ID = "scout-reader-scroll";

export function focusSearch() {
  const el = document.getElementById(SEARCH_INPUT_ID) as HTMLInputElement | null;
  el?.focus();
  el?.select();
}

/** True when a key event originates from a text field, where shortcuts must not fire. */
export function isTypingTarget(t: EventTarget | null): boolean {
  if (!(t instanceof HTMLElement)) return false;
  if (t.isContentEditable) return true;
  const tag = t.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
}

/** True when a modal (dialog, menu) is open and should own the keyboard. */
export function overlayOpen(): boolean {
  return !!document.querySelector('[role="dialog"], [role="menu"], [role="alertdialog"]');
}

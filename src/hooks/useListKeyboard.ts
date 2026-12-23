import { useEffect, useRef } from "react";
import { analyzeItems, deleteItems, dismissItems, openDocument, openLink, setFeedback, setStarred, setStatus } from "../components/inbox/actions";
import { useApp } from "../lib/store";
import type { ItemId, ItemRow } from "../lib/types";
import { READER_SCROLL_ID, isTypingTarget, overlayOpen, useUi } from "./useUi";

interface Options {
  rows: ItemRow[];
  focusedId: ItemId | null;
  targets: ItemRow[];
  focus: (id: ItemId | null) => void;
  scrollToIndex: (i: number) => void;
}

/**
 * Inbox keyboard: j/k or arrows move, Enter opens the link, o opens the document,
 * s star, e archive, u read/unread, a analyze, y useful, n not relevant (and archive),
 * Delete deletes after asking, Space pages the reader, Esc clears the selection,
 * Mod+A selects all. The full list is in ShortcutsDialog.
 */
export function useListKeyboard(opts: Options) {
  const ref = useRef(opts);
  ref.current = opts;

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (useApp.getState().route.name !== "inbox") return;
      if (isTypingTarget(e.target) || overlayOpen()) return;
      const { rows, focusedId, targets, focus, scrollToIndex } = ref.current;
      const mod = e.ctrlKey || e.metaKey;
      if (e.altKey) return;

      if (mod) {
        if (e.key.toLowerCase() === "a" && rows.length) {
          e.preventDefault();
          useUi.getState().setSelection(rows.map((r) => r.id));
        }
        return;
      }

      const idx = focusedId == null ? -1 : rows.findIndex((r) => r.id === focusedId);
      const move = (delta: number) => {
        if (!rows.length) return;
        const next = idx < 0 ? 0 : Math.max(0, Math.min(rows.length - 1, idx + delta));
        focus(rows[next].id);
        scrollToIndex(next);
      };
      const ids = targets.map((r) => r.id);
      const current = idx >= 0 ? rows[idx] : null;
      // The row to go on with once the targets leave the list, like a mail client.
      const next = () =>
        rows.slice(idx + 1).find((r) => !ids.includes(r.id)) ?? rows.slice(0, Math.max(0, idx)).reverse().find((r) => !ids.includes(r.id));

      switch (e.key) {
        case "j":
        case "ArrowDown":
          e.preventDefault();
          move(1);
          break;
        case "k":
        case "ArrowUp":
          e.preventDefault();
          move(-1);
          break;
        case "Enter":
          if (current) {
            e.preventDefault();
            void openLink(current.url);
          } else move(0);
          break;
        case "o":
          if (current) void openDocument(current.id);
          break;
        case "s":
          if (ids.length) void setStarred(ids, !targets.every((r) => r.starred));
          break;
        case "u":
          if (ids.length) void setStatus(ids, targets.some((r) => r.status === "new") ? "read" : "new");
          break;
        case "a":
          if (ids.length) void analyzeItems(ids);
          break;
        case "e": {
          if (!ids.length) break;
          const archived = targets.every((r) => r.status === "archived");
          const after = next();
          void setStatus(ids, archived ? "read" : "archived");
          if (!archived) focus(after?.id ?? null);
          break;
        }
        case "y":
          if (ids.length) void setFeedback(ids, targets.every((r) => r.feedback === "up") ? null : "up");
          break;
        case "n": {
          if (!ids.length) break;
          const after = next();
          void dismissItems(targets);
          focus(after?.id ?? null);
          break;
        }
        case "Delete":
          if (ids.length) void deleteItems(ids);
          break;
        case " ": {
          const reader = document.getElementById(READER_SCROLL_ID);
          if (reader) {
            e.preventDefault();
            reader.scrollBy({ top: (e.shiftKey ? -1 : 1) * reader.clientHeight * 0.85, behavior: "smooth" });
          }
          break;
        }
        case "Escape":
          if (useUi.getState().selection.length > 1 && focusedId != null) focus(focusedId);
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

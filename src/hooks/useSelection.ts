import { useCallback, useEffect, type MouseEvent } from "react";
import { useApp } from "../lib/store";
import type { ItemId, ItemRow } from "../lib/types";
import { isMac } from "./useHotkeys";
import { useUi } from "./useUi";

/**
 * Multi-selection for the item list: click selects one, Ctrl/Cmd toggles,
 * Shift selects a range from the anchor. The store's selectedItemId is the
 * focused item shown in the reader.
 */
export function useSelection(rows: ItemRow[]) {
  const selection = useUi((s) => s.selection);
  const setSelection = useUi((s) => s.setSelection);
  const focusedId = useApp((s) => s.selectedItemId);
  const selectItem = useApp((s) => s.selectItem);

  // Drop selected ids that are no longer listed after a reload.
  useEffect(() => {
    const { selection: cur } = useUi.getState();
    if (!cur.length) return;
    const present = new Set(rows.map((r) => r.id));
    const kept = cur.filter((id) => present.has(id));
    if (kept.length !== cur.length) setSelection(kept);
  }, [rows, setSelection]);

  const focus = useCallback(
    (id: ItemId | null) => {
      selectItem(id);
      setSelection(id == null ? [] : [id], id);
    },
    [selectItem, setSelection],
  );

  const onRowClick = useCallback(
    (e: MouseEvent, row: ItemRow) => {
      const { selection: cur, anchor } = useUi.getState();
      const toggle = isMac ? e.metaKey : e.ctrlKey;
      if (e.shiftKey && anchor != null) {
        const a = rows.findIndex((r) => r.id === anchor);
        const b = rows.findIndex((r) => r.id === row.id);
        if (a >= 0 && b >= 0) {
          const [lo, hi] = a < b ? [a, b] : [b, a];
          const range = rows.slice(lo, hi + 1).map((r) => r.id);
          const merged = toggle ? Array.from(new Set([...cur, ...range])) : range;
          setSelection(merged);
          selectItem(row.id);
          return;
        }
      }
      if (toggle) {
        if (cur.includes(row.id)) {
          const rest = cur.filter((id) => id !== row.id);
          setSelection(rest, row.id);
          if (useApp.getState().selectedItemId === row.id) selectItem(rest.length ? rest[rest.length - 1] : null);
        } else {
          const base = cur.length ? cur : focusedId != null ? [focusedId] : [];
          setSelection([...base, row.id], row.id);
          selectItem(row.id);
        }
        return;
      }
      focus(row.id);
    },
    [rows, focusedId, focus, selectItem, setSelection],
  );

  const selectedSet = new Set(selection);
  /** Rows the batch actions apply to: the multi-selection, else the focused row. */
  const targets = selection.length
    ? rows.filter((r) => selectedSet.has(r.id))
    : rows.filter((r) => r.id === focusedId);

  return { selection, selectedSet, focusedId, targets, focus, onRowClick, setSelection };
}

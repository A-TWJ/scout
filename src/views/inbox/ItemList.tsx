import { useVirtualizer } from "@tanstack/react-virtual";
import { useCallback, useMemo, useRef } from "react";
import { BatchBar } from "../../components/inbox/BatchBar";
import { BriefingCard } from "../../components/inbox/BriefingCard";
import { FilterBar } from "../../components/inbox/FilterBar";
import { ItemContextMenu } from "../../components/inbox/ItemContextMenu";
import { ItemRowView, ROW_HEIGHT } from "../../components/inbox/ItemRowView";
import { ListEmpty, ListError, ListSkeleton } from "../../components/inbox/ListStates";
import { UnfinishedNotice } from "../../components/inbox/UnfinishedNotice";
import { setStarred } from "../../components/inbox/actions";
import { useItemRows } from "../../hooks/useItemRows";
import { useListKeyboard } from "../../hooks/useListKeyboard";
import { useNow } from "../../hooks/useNow";
import { useSelection } from "../../hooks/useSelection";
import { useUi } from "../../hooks/useUi";
import { placeLabel, useApp, usePlaces } from "../../lib/store";
import type { ItemRow } from "../../lib/types";

export default function ItemList() {
  const { rows, loading, error, truncated } = useItemRows();
  const busyItems = useApp((s) => s.busyItems);
  const all = usePlaces();
  const selectedTopicId = useApp((s) => s.selectedTopicId);
  const search = useApp((s) => s.filter.search ?? "");
  const { selection, selectedSet, focusedId, targets, focus, onRowClick } = useSelection(rows);
  const now = useNow(60_000);
  const scrollRef = useRef<HTMLDivElement>(null);

  const busy = useMemo(() => new Set(busyItems), [busyItems]);
  // Label rows with their topic (or My papers) only when several are mixed in the list.
  // My papers counts once it holds a paper.
  const mixed = useApp((s) => s.topics.length + (s.stats.some((x) => x.topicId === s.library?.id && x.total > 0) ? 1 : 0) > 1);
  const topicLabels = useMemo(
    () => (selectedTopicId == null && mixed ? new Map(all.map((t) => [t.id, placeLabel(t)])) : null),
    [selectedTopicId, mixed, all],
  );

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 12,
    getItemKey: (i) => rows[i]?.id ?? i,
  });

  const scrollToIndex = useCallback((i: number) => virtualizer.scrollToIndex(i, { align: "auto" }), [virtualizer]);
  useListKeyboard({ rows, focusedId, targets, focus, scrollToIndex });

  const toggleStar = useCallback((row: ItemRow) => void setStarred([row.id], !row.starred), []);

  const onContextOpen = useCallback(
    (rowId: number | null) => {
      if (rowId == null) return false;
      if (!selectedSet.has(rowId)) focus(rowId);
      return true;
    },
    [selectedSet, focus],
  );

  let body;
  if (loading && rows.length === 0) body = <ListSkeleton />;
  else if (error && rows.length === 0) body = <ListError message={error} />;
  else if (rows.length === 0) body = <ListEmpty />;
  else
    body = (
      <ItemContextMenu targets={targets} onOpen={onContextOpen}>
        <div ref={scrollRef} role="listbox" aria-multiselectable className="h-full overflow-y-auto outline-none">
          <div style={{ height: virtualizer.getTotalSize(), position: "relative" }}>
            {virtualizer.getVirtualItems().map((v) => {
              const row = rows[v.index];
              return (
                <div key={v.key} style={{ position: "absolute", top: 0, left: 0, right: 0, transform: `translateY(${v.start}px)` }}>
                  <ItemRowView
                    row={row}
                    focused={row.id === focusedId}
                    selected={selectedSet.has(row.id)}
                    busy={busy.has(row.id)}
                    now={now}
                    topicLabel={topicLabels?.get(row.topicId)}
                    onClick={onRowClick}
                    onToggleStar={toggleStar}
                  />
                </div>
              );
            })}
          </div>
          {truncated && (
            <div className="px-4 py-3 text-center text-[11.5px] text-faint">Showing the first {rows.length} items. Narrow the filter to see more.</div>
          )}
          {search && (
            <div className="px-4 py-3 text-center text-[11.5px] text-faint">
              Not here?{" "}
              <button className="font-medium text-muted underline underline-offset-2 hover:text-fg" onClick={() => useUi.getState().setFindPaper(search)}>
                Find “{search.length > 40 ? `${search.slice(0, 40)}…` : search}” online
              </button>
            </div>
          )}
        </div>
      </ItemContextMenu>
    );

  return (
    <section className="relative flex h-full min-w-0 flex-col bg-surface">
      <FilterBar count={rows.length} />
      <BriefingCard />
      <UnfinishedNotice />
      <div className="relative min-h-0 flex-1">
        {body}
        {selection.length > 1 && <BatchBar targets={targets} onClear={() => focus(focusedId)} />}
        {loading && rows.length > 0 && <div className="absolute inset-x-0 top-0 h-px animate-pulse bg-fg/40" />}
      </div>
    </section>
  );
}

import { AlertCircle, Layers, LibraryBig, Star, ThumbsDown, ThumbsUp } from "lucide-react";
import { memo, type MouseEvent } from "react";
import type { ItemRow } from "../../lib/types";
import { ScorePill, Spinner, cx } from "../ui";
import { itemDate, shortAgo, shortAuthors } from "./format";

export const ROW_HEIGHT = 78;

export interface RowProps {
  row: ItemRow;
  focused: boolean;
  selected: boolean;
  busy: boolean;
  now: number;
  topicLabel?: string;
  onClick: (e: MouseEvent, row: ItemRow) => void;
  onToggleStar: (row: ItemRow) => void;
}

export const ItemRowView = memo(function ItemRowView({ row, focused, selected, busy, now, topicLabel, onClick, onToggleStar }: RowProps) {
  const isNew = row.status === "new";
  const date = itemDate(row.published, row.fetchedAt);
  const mustRead = row.priority === "must-read";
  const secondLine = row.oneLiner || (row.authors ? shortAuthors(row.authors) : "");

  return (
    <div
      data-row-id={row.id}
      role="option"
      aria-selected={selected || focused}
      onMouseDown={(e) => e.shiftKey && e.preventDefault()}
      onClick={(e) => onClick(e, row)}
      style={{ height: ROW_HEIGHT }}
      className={cx(
        "group relative flex cursor-default gap-2.5 border-b border-border/70 py-2.5 pl-3 pr-3",
        focused ? "bg-hover" : selected ? "bg-hover/70" : "hover:bg-hover/40",
        row.status === "archived" && "opacity-60",
      )}
    >
      {focused && <span className="absolute inset-y-0 left-0 w-[2px] bg-fg" />}

      <div className="flex w-2 shrink-0 justify-center pt-[6px]">
        {busy ? (
          <Spinner className="h-2.5 w-2.5 text-muted" />
        ) : row.error ? (
          <AlertCircle size={11} className="-mt-px text-bad" aria-label="Error" />
        ) : isNew ? (
          <span className="h-[7px] w-[7px] rounded-full bg-fg" aria-label="Unread" />
        ) : null}
      </div>

      <div className="flex min-w-0 flex-1 flex-col">
        <div className="flex items-baseline gap-2">
          <span className={cx("min-w-0 flex-1 truncate text-[13px] leading-5", isNew ? "font-semibold text-fg" : "font-normal text-fg/90")} title={row.title}>
            {row.title}
          </span>
          <span className="shrink-0 font-mono text-[11px] tabular-nums text-faint" title={date?.toLocaleString()}>
            {shortAgo(date, now)}
          </span>
        </div>
        <div className={cx("truncate text-[12.5px] leading-5", row.error ? "text-bad/90" : "text-muted")} title={row.error ?? undefined}>
          {row.error ? row.error : secondLine || <span className="text-faint">No summary yet</span>}
        </div>
        <div className="mt-auto flex items-center gap-1.5 text-[11.5px] leading-4">
          <span className="min-w-0 truncate text-faint">
            {topicLabel && <span className="text-muted">{topicLabel}</span>}
            {topicLabel && row.sourceLabel && <span className="px-1 text-border-strong">/</span>}
            {row.sourceLabel || row.sourceKind}
          </span>
          {row.alsoOn.length > 0 && (
            <span
              className="flex shrink-0 items-center gap-0.5 rounded-[4px] border border-border px-1 py-px text-[10px] leading-3 text-muted"
              title={`Also on: ${row.alsoOn.join(" · ")}`}
              aria-label={`Also on ${row.alsoOn.length} other source${row.alsoOn.length === 1 ? "" : "s"}`}
            >
              <Layers size={9} />+{row.alsoOn.length}
            </span>
          )}
          {mustRead && (
            <span className="shrink-0 rounded-[4px] bg-fg px-1 py-px text-[10px] font-semibold leading-3 text-bg">Must-read</span>
          )}
          <div className="flex-1" />
          {row.inZotero && (
            <span title="In Zotero" className="shrink-0">
              <LibraryBig size={11} className="text-faint" aria-label="In Zotero" />
            </span>
          )}
          {row.feedback === "up" && <ThumbsUp size={11} className="shrink-0 text-good" aria-label="Useful" />}
          {row.feedback === "down" && <ThumbsDown size={11} className="shrink-0 text-bad" aria-label="Not relevant" />}
          <button
            aria-label={row.starred ? "Unstar" : "Star"}
            onClick={(e) => {
              e.stopPropagation();
              onToggleStar(row);
            }}
            className={cx(
              "flex h-4 w-4 items-center justify-center rounded transition-opacity",
              row.starred ? "text-warn" : "text-faint opacity-0 hover:text-fg group-hover:opacity-100",
            )}
          >
            <Star size={12} fill={row.starred ? "currentColor" : "none"} />
          </button>
          <span title="Value" className="shrink-0">
            <ScorePill kind="value" score={row.value} approx={row.scoresFromTriage} className="min-w-8 text-[11px]" />
          </span>
          <span title="Risk" className="shrink-0">
            <ScorePill kind="risk" score={row.risk} approx={row.scoresFromTriage} className="min-w-8 text-[11px]" />
          </span>
        </div>
      </div>
    </div>
  );
});

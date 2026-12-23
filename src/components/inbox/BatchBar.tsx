import * as DM from "@radix-ui/react-dropdown-menu";
import { Archive, Circle, CircleDot, Download, FolderInput, Gauge, Sparkles, Star, ThumbsDown, ThumbsUp, Trash2, X } from "lucide-react";
import type { ReactNode } from "react";
import { usePlaces } from "../../lib/store";
import type { ItemRow } from "../../lib/types";
import { menuContent, menuItem, menuLabel } from "../layout/menu";
import { Tip } from "../ui";
import { analyzeItems, deleteItems, moveItems, setFeedback, setStarred, setStatus, triageItems } from "./actions";
import { ExportMenu } from "./ExportMenu";

/** Floating action bar shown while several items are selected. */
export function BatchBar({ targets, onClear }: { targets: ItemRow[]; onClear: () => void }) {
  const ids = targets.map((r) => r.id);
  const allStarred = targets.every((r) => r.starred);
  const allUseful = targets.every((r) => r.feedback === "up");
  const allIrrelevant = targets.every((r) => r.feedback === "down");
  const all = usePlaces();
  const elsewhere = all.filter((t) => targets.some((r) => r.topicId !== t.id));
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-3 z-10 flex justify-center px-3">
      <div className="pointer-events-auto flex items-center gap-0.5 rounded-lg border border-border bg-elevated p-1 shadow-pop animate-slide-up">
        <span className="px-2 text-[12px] font-medium tabular-nums text-fg">{ids.length} selected</span>
        <span className="mx-0.5 h-4 w-px bg-border" />
        <BarButton label="Analyze" onClick={() => void analyzeItems(ids)}>
          <Sparkles size={14} />
        </BarButton>
        <BarButton label="Triage" onClick={() => void triageItems(ids)}>
          <Gauge size={14} />
        </BarButton>
        <BarButton label="Mark read" onClick={() => void setStatus(ids, "read")}>
          <Circle size={14} />
        </BarButton>
        <BarButton label="Mark unread" onClick={() => void setStatus(ids, "new")}>
          <CircleDot size={14} />
        </BarButton>
        <BarButton label={allStarred ? "Unstar" : "Star"} onClick={() => void setStarred(ids, !allStarred)}>
          <Star size={14} fill={allStarred ? "currentColor" : "none"} />
        </BarButton>
        <BarButton label={allUseful ? "Remove “Useful”" : "Useful"} onClick={() => void setFeedback(ids, allUseful ? null : "up")}>
          <ThumbsUp size={14} fill={allUseful ? "currentColor" : "none"} />
        </BarButton>
        <BarButton label={allIrrelevant ? "Remove “Not relevant”" : "Not relevant"} onClick={() => void setFeedback(ids, allIrrelevant ? null : "down")}>
          <ThumbsDown size={14} fill={allIrrelevant ? "currentColor" : "none"} />
        </BarButton>
        <BarButton label="Archive" onClick={() => void setStatus(ids, "archived")}>
          <Archive size={14} />
        </BarButton>
        {elsewhere.length > 0 && (
          <DM.Root>
            <DM.Trigger asChild>
              <button aria-label="Move to" className="flex h-7 items-center gap-1 rounded-md px-2 text-[12px] text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover">
                <FolderInput size={14} /> Move
              </button>
            </DM.Trigger>
            <DM.Portal>
              <DM.Content side="top" align="center" sideOffset={6} className={`${menuContent} max-w-[280px]`}>
                <DM.Label className={menuLabel}>Move {ids.length} items to</DM.Label>
                {elsewhere.map((t) => (
                  <DM.Item key={t.id} className={menuItem} onSelect={() => void moveItems(ids, t.id)}>
                    <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
                    <span className="truncate">{t.name}</span>
                  </DM.Item>
                ))}
              </DM.Content>
            </DM.Portal>
          </DM.Root>
        )}
        <ExportMenu ids={ids} side="top">
          <button aria-label="Export" className="flex h-7 items-center gap-1 rounded-md px-2 text-[12px] text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover">
            <Download size={14} /> Export
          </button>
        </ExportMenu>
        <BarButton label="Delete…" onClick={() => void deleteItems(ids)}>
          <Trash2 size={14} />
        </BarButton>
        <span className="mx-0.5 h-4 w-px bg-border" />
        <BarButton label="Clear selection (Esc)" onClick={onClear}>
          <X size={14} />
        </BarButton>
      </div>
    </div>
  );
}

function BarButton({ label, onClick, children }: { label: string; onClick: () => void; children: ReactNode }) {
  return (
    <Tip label={label} side="top">
      <button
        aria-label={label}
        onClick={onClick}
        className="flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg"
      >
        {children}
      </button>
    </Tip>
  );
}

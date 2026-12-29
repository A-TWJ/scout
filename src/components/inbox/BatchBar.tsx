import * as DM from "@radix-ui/react-dropdown-menu";
import { Archive, ChevronRight, Circle, CircleDot, Download, FileDown, FolderInput, Gauge, MoreHorizontal, Sparkles, Star, ThumbsDown, ThumbsUp, Trash2, X } from "lucide-react";
import type { ReactNode } from "react";
import { usePlaces } from "../../lib/store";
import type { ItemRow } from "../../lib/types";
import { menuContent, menuItem, menuItemDanger, menuSeparator, menuShortcut } from "../layout/menu";
import { Tip, cx } from "../ui";
import { EXPORT_FORMATS, analyzeItems, deleteItems, exportItems, getDocuments, moveItems, setFeedback, setStarred, setStatus, triageItems } from "./actions";

/** Floating action bar shown while several items are selected: the everyday actions as
 *  buttons, the rest under "More", so it fits the narrowest list. */
export function BatchBar({ targets, onClear }: { targets: ItemRow[]; onClear: () => void }) {
  const ids = targets.map((r) => r.id);
  const allStarred = targets.every((r) => r.starred);
  const allUseful = targets.every((r) => r.feedback === "up");
  const allIrrelevant = targets.every((r) => r.feedback === "down");
  const all = usePlaces();
  const elsewhere = all.filter((t) => targets.some((r) => r.topicId !== t.id));
  const sub = cx(menuItem, "data-[state=open]:bg-hover");
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-3 z-10 flex justify-center px-3">
      <div className="pointer-events-auto flex items-center gap-0.5 rounded-lg border border-border bg-elevated p-1 shadow-pop animate-slide-up">
        <span className="whitespace-nowrap px-2 text-[12px] font-medium tabular-nums text-fg">{ids.length} selected</span>
        <span className="mx-0.5 h-4 w-px bg-border" />
        <BarButton label="Analyze (A)" onClick={() => void analyzeItems(ids)}>
          <Sparkles size={14} />
        </BarButton>
        <BarButton label="Mark read (U)" onClick={() => void setStatus(ids, "read")}>
          <Circle size={14} />
        </BarButton>
        <BarButton label={allStarred ? "Unstar (S)" : "Star (S)"} onClick={() => void setStarred(ids, !allStarred)}>
          <Star size={14} fill={allStarred ? "currentColor" : "none"} />
        </BarButton>
        <BarButton label="Archive (E)" onClick={() => void setStatus(ids, "archived")}>
          <Archive size={14} />
        </BarButton>
        <DM.Root>
          <Tip label="More: triage, documents, useful, move, export, delete" side="top">
            <DM.Trigger
              aria-label="More actions"
              className="flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover data-[state=open]:text-fg"
            >
              <MoreHorizontal size={15} />
            </DM.Trigger>
          </Tip>
          <DM.Portal>
            <DM.Content side="top" align="end" sideOffset={6} className={menuContent}>
              <DM.Item className={menuItem} onSelect={() => void triageItems(ids)}>
                <Gauge size={14} /> Triage
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void getDocuments(ids)}>
                <FileDown size={14} /> Get the documents
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void setStatus(ids, "new")}>
                <CircleDot size={14} /> Mark unread
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void setFeedback(ids, allUseful ? null : "up")}>
                <ThumbsUp size={14} /> {allUseful ? "Remove “Useful”" : "Useful"}
                <span className={menuShortcut}>Y</span>
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void setFeedback(ids, allIrrelevant ? null : "down")}>
                <ThumbsDown size={14} /> {allIrrelevant ? "Remove “Not relevant”" : "Not relevant"}
              </DM.Item>
              <DM.Separator className={menuSeparator} />
              {elsewhere.length > 0 && (
                <DM.Sub>
                  <DM.SubTrigger className={sub}>
                    <FolderInput size={14} /> Move to
                    <ChevronRight size={13} className="ml-auto" />
                  </DM.SubTrigger>
                  <DM.Portal>
                    <DM.SubContent sideOffset={4} className={cx(menuContent, "max-w-[280px]")}>
                      {elsewhere.map((t) => (
                        <DM.Item key={t.id} className={menuItem} onSelect={() => void moveItems(ids, t.id)}>
                          <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
                          <span className="truncate">{t.name}</span>
                        </DM.Item>
                      ))}
                    </DM.SubContent>
                  </DM.Portal>
                </DM.Sub>
              )}
              <DM.Sub>
                <DM.SubTrigger className={sub}>
                  <Download size={14} /> Export
                  <ChevronRight size={13} className="ml-auto" />
                </DM.SubTrigger>
                <DM.Portal>
                  <DM.SubContent sideOffset={4} className={menuContent}>
                    {EXPORT_FORMATS.map((f) => (
                      <DM.Item key={f.format} className={menuItem} onSelect={() => void exportItems(ids, f.format)}>
                        {f.label}
                        <span className={menuShortcut}>.{f.ext}</span>
                      </DM.Item>
                    ))}
                  </DM.SubContent>
                </DM.Portal>
              </DM.Sub>
              <DM.Separator className={menuSeparator} />
              <DM.Item className={cx(menuItem, menuItemDanger)} onSelect={() => void deleteItems(ids)}>
                <Trash2 size={14} /> Delete… <span className={menuShortcut}>Del</span>
              </DM.Item>
            </DM.Content>
          </DM.Portal>
        </DM.Root>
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

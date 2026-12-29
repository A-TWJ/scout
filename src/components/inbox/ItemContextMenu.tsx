import * as CM from "@radix-ui/react-context-menu";
import { Archive, ArchiveRestore, ChevronRight, Circle, CircleDot, ExternalLink, FileDown, FileText, FolderInput, Gauge, LibraryBig, Network, Paperclip, Sparkles, Star, StarOff, ThumbsDown, ThumbsUp, Trash2 } from "lucide-react";
import type { ReactNode } from "react";
import { useApp, usePlaces } from "../../lib/store";
import { useSourceKinds } from "../../views/topic/sources/useSourceKinds";
import type { ItemRow } from "../../lib/types";
import { menuContent, menuItem, menuItemDanger, menuSeparator, menuShortcut } from "../layout/menu";
import { cx } from "../ui";
import { EXPORT_FORMATS, analyzeItems, attachPdf, deleteItems, exploreCitations, exportItems, getDocuments, openDocument, openDocumentOutside, moveItems, openLink, sendToZotero, setFeedback, setStarred, setStatus, triageItems } from "./actions";

/**
 * Right-click menu for the item list. `targets` are the rows the menu acts on
 * (the multi-selection, or the row that was right-clicked).
 */
export function ItemContextMenu({
  targets,
  children,
  onOpen,
}: {
  targets: ItemRow[];
  children: ReactNode;
  /** Called on right-click with the row under the pointer; return false to suppress the menu. */
  onOpen: (rowId: number | null) => boolean;
}) {
  const ids = targets.map((r) => r.id);
  const single = targets.length === 1 ? targets[0] : null;
  const allStarred = targets.length > 0 && targets.every((r) => r.starred);
  const anyNew = targets.some((r) => r.status === "new");
  const allArchived = targets.length > 0 && targets.every((r) => r.status === "archived");
  const allLiked = targets.length > 0 && targets.every((r) => r.feedback === "up");
  const allDisliked = targets.length > 0 && targets.every((r) => r.feedback === "down");
  const n = targets.length;
  const suffix = n > 1 ? ` ${n} items` : "";
  const zoteroReady = useApp((s) => (s.settings?.zotero.userId ?? 0) > 0);
  // Items already in Zotero are skipped, unless every target is: then the reader asked to send again.
  const allInZotero = targets.length > 0 && targets.every((r) => r.inZotero);
  const kinds = useSourceKinds();
  // A PDF saved as it was has no source kind of its own, but is a paper all the same.
  const research = !!single && (single.sourceKind === "local" || !!kinds?.some((k) => k.kind === single.sourceKind && k.category === "research"));
  const all = usePlaces();
  const elsewhere = all.filter((t) => targets.some((r) => r.topicId !== t.id));

  return (
    <CM.Root>
      <CM.Trigger
        asChild
        onContextMenu={(e) => {
          const el = (e.target as HTMLElement).closest<HTMLElement>("[data-row-id]");
          if (!onOpen(el ? Number(el.dataset.rowId) : null)) e.preventDefault();
        }}
      >
        {children}
      </CM.Trigger>
      <CM.Portal>
        <CM.Content className={menuContent}>
          {single && (
            <>
              <CM.Item className={menuItem} onSelect={() => void openDocument(single.id)}>
                <FileText size={14} /> Open document <span className={menuShortcut}>O</span>
              </CM.Item>
              {single.hasDoc && (
                <CM.Item className={menuItem} onSelect={() => void openDocumentOutside(single.id)}>
                  <span className="w-3.5" /> Open in the system viewer
                </CM.Item>
              )}
              <CM.Item className={menuItem} disabled={!single.url} onSelect={() => void openLink(single.url)}>
                <ExternalLink size={14} /> Open link <span className={menuShortcut}>↵</span>
              </CM.Item>
              {research && (
                <CM.Item className={menuItem} onSelect={() => exploreCitations({ kind: "item", id: single.id }, single.topicId)}>
                  <Network size={14} /> Explore citations
                </CM.Item>
              )}
              <CM.Item className={menuItem} onSelect={() => void attachPdf(single.id)}>
                <Paperclip size={14} /> {single.hasDoc ? "Replace its PDF…" : "Attach a PDF…"}
              </CM.Item>
              <CM.Separator className={menuSeparator} />
            </>
          )}
          <CM.Item className={menuItem} onSelect={() => void analyzeItems(ids)}>
            <Sparkles size={14} /> {single?.analyzed ? "Re-analyze" : "Analyze"}
            {suffix} <span className={menuShortcut}>A</span>
          </CM.Item>
          <CM.Item className={menuItem} onSelect={() => void triageItems(ids)}>
            <Gauge size={14} /> Triage{suffix}
          </CM.Item>
          {n > 1 && (
            <CM.Item className={menuItem} onSelect={() => void getDocuments(ids)}>
              <FileDown size={14} /> Get the documents{suffix}
            </CM.Item>
          )}
          <CM.Separator className={menuSeparator} />
          <CM.Item className={menuItem} onSelect={() => void setStatus(ids, anyNew ? "read" : "new")}>
            {anyNew ? <Circle size={14} /> : <CircleDot size={14} />} {anyNew ? "Mark read" : "Mark unread"}
            <span className={menuShortcut}>U</span>
          </CM.Item>
          <CM.Item className={menuItem} onSelect={() => void setStarred(ids, !allStarred)}>
            {allStarred ? <StarOff size={14} /> : <Star size={14} />} {allStarred ? "Unstar" : "Star"}
            <span className={menuShortcut}>S</span>
          </CM.Item>
          <CM.Item className={menuItem} onSelect={() => void setFeedback(ids, allLiked ? null : "up")}>
            <ThumbsUp size={14} /> {allLiked ? "Remove “Useful”" : "Useful"}
            <span className={menuShortcut}>Y</span>
          </CM.Item>
          <CM.Item className={menuItem} onSelect={() => void setFeedback(ids, allDisliked ? null : "down")}>
            <ThumbsDown size={14} /> {allDisliked ? "Remove “Not relevant”" : "Not relevant"}
          </CM.Item>
          <CM.Item className={menuItem} onSelect={() => void setStatus(ids, allArchived ? "read" : "archived")}>
            {allArchived ? <ArchiveRestore size={14} /> : <Archive size={14} />} {allArchived ? "Unarchive" : "Archive"}
            <span className={menuShortcut}>E</span>
          </CM.Item>
          {elsewhere.length > 0 && (
            <CM.Sub>
              <CM.SubTrigger className={cx(menuItem, "data-[state=open]:bg-hover")}>
                <FolderInput size={14} /> Move{suffix} to
                <ChevronRight size={13} className="ml-auto" />
              </CM.SubTrigger>
              <CM.Portal>
                <CM.SubContent sideOffset={4} className={cx(menuContent, "max-w-[280px]")}>
                  {elsewhere.map((t) => (
                    <CM.Item key={t.id} className={menuItem} onSelect={() => void moveItems(ids, t.id)}>
                      <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
                      <span className="truncate">{t.name}</span>
                    </CM.Item>
                  ))}
                </CM.SubContent>
              </CM.Portal>
            </CM.Sub>
          )}
          <CM.Sub>
            <CM.SubTrigger className={cx(menuItem, "data-[state=open]:bg-hover")}>
              <span className="w-3.5" /> Export{suffix}
              <ChevronRight size={13} className="ml-auto" />
            </CM.SubTrigger>
            <CM.Portal>
              <CM.SubContent sideOffset={4} className={menuContent}>
                {EXPORT_FORMATS.map((f) => (
                  <CM.Item key={f.format} className={menuItem} onSelect={() => void exportItems(ids, f.format)}>
                    {f.label}
                    <span className={menuShortcut}>.{f.ext}</span>
                  </CM.Item>
                ))}
              </CM.SubContent>
            </CM.Portal>
          </CM.Sub>
          <CM.Item
            className={menuItem}
            disabled={!zoteroReady}
            title={zoteroReady ? undefined : "Add your Zotero key in Settings > Integrations"}
            onSelect={() => void sendToZotero(ids, allInZotero)}
          >
            <LibraryBig size={14} /> {allInZotero ? "Send to Zotero again" : "Send to Zotero"}
            {suffix}
          </CM.Item>
          <CM.Separator className={menuSeparator} />
          <CM.Item className={cx(menuItem, menuItemDanger)} onSelect={() => void deleteItems(ids)}>
            <Trash2 size={14} /> Delete{suffix}… <span className={menuShortcut}>Del</span>
          </CM.Item>
        </CM.Content>
      </CM.Portal>
    </CM.Root>
  );
}

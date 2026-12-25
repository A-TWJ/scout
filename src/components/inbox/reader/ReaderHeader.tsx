import * as DM from "@radix-ui/react-dropdown-menu";
import { Archive, ArchiveRestore, ChevronDown, ChevronRight, Circle, CircleDot, ExternalLink, FileDown, FileText, FolderInput, Gauge, MoreHorizontal, Network, Paperclip, Sparkles, Star, ThumbsDown, ThumbsUp, Trash2 } from "lucide-react";
import { usePlaces } from "../../../lib/store";
import type { Item } from "../../../lib/types";
import { menuContent, menuItem, menuItemDanger, menuSeparator, menuShortcut } from "../../layout/menu";
import { Button, Tip, cx } from "../../ui";
import { analyzeItems, attachPdf, deleteItems, exploreCitations, moveItems, openDocument, openDocumentOutside, openLink, setFeedback, setStarred, setStatus, triageItems } from "../actions";
import { ExportMenu } from "../ExportMenu";
import { hostOf, itemDate, longDate } from "../format";
import { FollowMenu, isFollowable } from "./FollowMenu";
import { ZoteroButton } from "./ZoteroButton";

export function ReaderHeader({ item, busy, costHint }: { item: Item; busy: boolean; costHint: string | null }) {
  const date = itemDate(item.published, item.fetchedAt);
  const host = hostOf(item.url);
  const archived = item.status === "archived";
  const analyzed = !!item.analysis;
  const source = item.sourceLabel || item.sourceKind;
  // Feeds often repeat the source name as the venue; show it once.
  const venue = item.venue && item.venue.trim().toLowerCase() !== source.trim().toLowerCase() ? item.venue : "";

  return (
    <header>
      <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1 text-[12px] text-muted">
        <span className="font-medium text-fg/80">{source}</span>
        {venue && <span className="truncate">{venue}</span>}
        {date && <time dateTime={date.toISOString()}>{longDate(date)}</time>}
      </div>

      <h1 className="selectable mt-2 text-[21px] font-semibold leading-[1.3] tracking-[-0.015em] text-fg text-balance">{item.title}</h1>
      {item.authors && <p className="selectable mt-1.5 line-clamp-2 text-[13px] leading-5 text-muted">{item.authors}</p>}

      <div className="mt-2 flex flex-wrap items-center gap-3 text-[12px]">
        {item.url && (
          <button onClick={() => void openLink(item.url)} className="inline-flex items-center gap-1 text-muted underline decoration-border-strong underline-offset-2 hover:text-fg hover:decoration-fg">
            {host || "Source page"}
            <ExternalLink size={11} />
          </button>
        )}
        {item.pdfUrl && (
          <button onClick={() => void openLink(item.pdfUrl)} className="inline-flex items-center gap-1 text-muted underline decoration-border-strong underline-offset-2 hover:text-fg hover:decoration-fg">
            PDF
            <ExternalLink size={11} />
          </button>
        )}
        {item.docPath ? (
          <span className="inline-flex items-center gap-1 text-faint">
            <FileDown size={12} /> Downloaded
          </span>
        ) : (
          <button
            onClick={() => void attachPdf(item.id)}
            title="Use a PDF from this computer as this item's document, for analysis and questions"
            className="inline-flex items-center gap-1 text-muted underline decoration-border-strong underline-offset-2 hover:text-fg hover:decoration-fg"
          >
            Attach a PDF…
          </button>
        )}
      </div>

      {item.alsoOn.length > 0 && (
        <div className="mt-1.5 flex flex-wrap items-center gap-x-1.5 gap-y-1 text-[12px] text-faint">
          <span>Also on:</span>
          {item.alsoOn.map((copy, i) => (
            <span key={copy.id} className="inline-flex items-center gap-1.5">
              {i > 0 && <span className="text-border-strong">·</span>}
              <button
                onClick={() => void openLink(copy.url)}
                disabled={!copy.url}
                title={copy.title}
                className="text-muted underline decoration-border-strong underline-offset-2 hover:text-fg hover:decoration-fg disabled:no-underline"
              >
                {copy.sourceLabel || copy.sourceKind}
              </button>
              {copy.note && <span>{copy.note}</span>}
            </span>
          ))}
        </div>
      )}

      <div className="mt-4 flex flex-wrap items-center gap-1.5">
        <Button size="sm" variant="primary" icon={<FileText size={13} />} onClick={() => void openDocument(item.id)}>
          Open document
        </Button>
        <Button size="sm" variant="outline" icon={<ExternalLink size={13} />} disabled={!item.url} onClick={() => void openLink(item.url)}>
          Open link
        </Button>
        <Tip label={costHint ? `Deep analysis. ${costHint}` : "Deep analysis of the full document"}>
          <Button size="sm" variant="outline" loading={busy} icon={<Sparkles size={13} />} onClick={() => void analyzeItems([item.id])}>
            {busy ? "Analyzing" : analyzed ? "Re-analyze" : "Analyze"}
          </Button>
        </Tip>
        <Tip label="Quick score from the abstract">
          <Button size="sm" variant="ghost" icon={<Gauge size={13} />} disabled={busy} onClick={() => void triageItems([item.id])}>
            Triage
          </Button>
        </Tip>
        <div className="flex-1" />
        <Tip label={item.feedback === "up" ? "Remove “Useful” (Y)" : "Useful: score items like this higher (Y)"}>
          <button
            aria-label="Useful"
            aria-pressed={item.feedback === "up"}
            onClick={() => void setFeedback([item.id], item.feedback === "up" ? null : "up")}
            className={cx(
              "flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-hover",
              item.feedback === "up" ? "text-good" : "text-muted hover:text-fg",
            )}
          >
            <ThumbsUp size={15} fill={item.feedback === "up" ? "currentColor" : "none"} />
          </button>
        </Tip>
        <Tip label={item.feedback === "down" ? "Remove “Not relevant”" : "Not relevant: score items like this lower (N also archives)"}>
          <button
            aria-label="Not relevant"
            aria-pressed={item.feedback === "down"}
            onClick={() => void setFeedback([item.id], item.feedback === "down" ? null : "down")}
            className={cx(
              "flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-hover",
              item.feedback === "down" ? "text-bad" : "text-muted hover:text-fg",
            )}
          >
            <ThumbsDown size={15} fill={item.feedback === "down" ? "currentColor" : "none"} />
          </button>
        </Tip>
        <Tip label={item.starred ? "Unstar (S)" : "Star (S)"}>
          <button
            aria-label={item.starred ? "Unstar" : "Star"}
            onClick={() => void setStarred([item.id], !item.starred)}
            className={cx(
              "flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-hover",
              item.starred ? "text-warn" : "text-muted hover:text-fg",
            )}
          >
            <Star size={15} fill={item.starred ? "currentColor" : "none"} />
          </button>
        </Tip>
        <Tip label={archived ? "Unarchive (E)" : "Archive (E)"}>
          <button
            aria-label={archived ? "Unarchive" : "Archive"}
            onClick={() => void setStatus([item.id], archived ? "read" : "archived")}
            className="flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg"
          >
            {archived ? <ArchiveRestore size={15} /> : <Archive size={15} />}
          </button>
        </Tip>
        {isFollowable(item) && (
          <Tip label="Papers it cites and papers citing it, each with Value and Risk">
            <button
              onClick={() => exploreCitations({ kind: "item", id: item.id }, item.topicId)}
              className="flex h-7 items-center gap-1 rounded-md px-2 text-[12.5px] text-muted transition-colors hover:bg-hover hover:text-fg"
            >
              <Network size={13} /> Citations
            </button>
          </Tip>
        )}
        {isFollowable(item) && <FollowMenu item={item} />}
        <ZoteroButton item={item} />
        <ExportMenu ids={[item.id]}>
          <button className="flex h-7 items-center gap-1 rounded-md px-2 text-[12.5px] text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover">
            Export <ChevronDown size={12} />
          </button>
        </ExportMenu>
        <MoreMenu item={item} />
      </div>
    </header>
  );
}

/** What else can be done with the open item: the actions of its right-click menu that have no
 *  button of their own. */
function MoreMenu({ item }: { item: Item }) {
  const elsewhere = usePlaces().filter((t) => t.id !== item.topicId);
  const unread = item.status === "new";
  return (
    <DM.Root>
      <Tip label="More: move, PDF, delete">
        <DM.Trigger
          aria-label="More actions"
          className="flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover data-[state=open]:text-fg"
        >
          <MoreHorizontal size={15} />
        </DM.Trigger>
      </Tip>
      <DM.Portal>
        <DM.Content align="end" sideOffset={4} className={menuContent}>
          <DM.Item className={menuItem} onSelect={() => void setStatus([item.id], unread ? "read" : "new")}>
            {unread ? <Circle size={14} /> : <CircleDot size={14} />} {unread ? "Mark read" : "Mark unread"}
            <span className={menuShortcut}>U</span>
          </DM.Item>
          {item.docPath && (
            <DM.Item className={menuItem} onSelect={() => void openDocumentOutside(item.id)}>
              <ExternalLink size={14} /> Open in the system viewer
            </DM.Item>
          )}
          <DM.Item className={menuItem} onSelect={() => void attachPdf(item.id)}>
            <Paperclip size={14} /> {item.docPath ? "Replace its PDF…" : "Attach a PDF…"}
          </DM.Item>
          {elsewhere.length > 0 && (
            <DM.Sub>
              <DM.SubTrigger className={cx(menuItem, "data-[state=open]:bg-hover")}>
                <FolderInput size={14} /> Move to
                <ChevronRight size={13} className="ml-auto" />
              </DM.SubTrigger>
              <DM.Portal>
                <DM.SubContent sideOffset={4} className={cx(menuContent, "max-w-[280px]")}>
                  {elsewhere.map((t) => (
                    <DM.Item key={t.id} className={menuItem} onSelect={() => void moveItems([item.id], t.id)}>
                      <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
                      <span className="truncate">{t.name}</span>
                    </DM.Item>
                  ))}
                </DM.SubContent>
              </DM.Portal>
            </DM.Sub>
          )}
          <DM.Separator className={menuSeparator} />
          <DM.Item className={cx(menuItem, menuItemDanger)} onSelect={() => void deleteItems([item.id])}>
            <Trash2 size={14} /> Delete… <span className={menuShortcut}>Del</span>
          </DM.Item>
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

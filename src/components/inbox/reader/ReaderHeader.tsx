import { Archive, ArchiveRestore, ChevronDown, ExternalLink, FileDown, FileText, Gauge, Network, Sparkles, Star, ThumbsDown, ThumbsUp } from "lucide-react";
import type { Item } from "../../../lib/types";
import { Button, Tip, cx } from "../../ui";
import { analyzeItems, attachPdf, exploreCitations, openDocument, openLink, setFeedback, setStarred, setStatus, triageItems } from "../actions";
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
        <Tip label={item.feedback === "up" ? "Remove thumbs up" : "Useful: score items like this higher"}>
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
        <Tip label={item.feedback === "down" ? "Remove thumbs down" : "Not relevant: score items like this lower"}>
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
        <Tip label={archived ? "Move to inbox" : "Archive (E)"}>
          <button
            aria-label={archived ? "Move to inbox" : "Archive"}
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
      </div>
    </header>
  );
}

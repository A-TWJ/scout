import { FileCheck2, FileText } from "lucide-react";
import { useApp } from "../../../lib/store";
import type { Item } from "../../../lib/types";
import { cx, scoreTone } from "../../ui";
import { attachPdf } from "../actions";

const toneText = { good: "text-good", warn: "text-warn", bad: "text-bad", neutral: "text-faint" } as const;
const toneFill = { good: "bg-good", warn: "bg-warn", bad: "bg-bad", neutral: "bg-faint" } as const;

/**
 * The reader's instrument panel: Value and Risk as large readouts on a 0-100
 * scale, then the secondary scores, maturity, read priority and the basis note.
 */
export function ScoreBoard({ item }: { item: Item }) {
  const a = item.analysis;
  const t = item.triage;
  const approx = !a;
  const value = a?.value ?? item.value ?? t?.value ?? null;
  const risk = a?.risk ?? item.risk ?? t?.risk ?? null;
  const relevance = a?.relevance ?? item.relevance ?? t?.relevance ?? null;
  const priority = a?.readPriority ?? item.priority ?? null;
  // A paper in My papers has no topic to be relevant to.
  const inLibrary = useApp((s) => s.library?.id === item.topicId);

  return (
    <div className="rounded-lg border border-border bg-surface">
      <div className="grid grid-cols-2 divide-x divide-border">
        <Gauge label="Value" hint="How useful this is to you" score={value} kind="value" approx={approx} />
        <Gauge label="Risk" hint="Credibility risk: hype, weak evidence, shaky assumptions" score={risk} kind="risk" approx={approx} />
      </div>
      <div className="flex flex-wrap items-center gap-x-5 gap-y-2 border-t border-border px-4 py-2.5">
        {!inLibrary && <Mini label="Relevance" score={relevance} approx={approx} />}
        {a && <Mini label="Novelty" score={a.novelty} />}
        {a && <Mini label="Evidence" score={a.evidenceQuality} />}
        <div className="flex-1" />
        {a?.maturity && <span className="rounded-full border border-border px-2 py-px text-[11.5px] text-muted">{a.maturity}</span>}
        {priority && <PriorityBadge priority={priority} />}
      </div>
      <div className="flex items-center gap-1.5 border-t border-border px-4 py-2 text-[11.5px] text-faint">
        {a ? (
          a.basedOn === "abstract" ? (
            <>
              <FileText size={12} className="shrink-0" />
              <span className="min-w-0 break-words">Based on the abstract only{a.docNote ? `: ${a.docNote}` : ""}.</span>
              {!item.docPath && (
                <button
                  className="shrink-0 font-medium text-muted underline underline-offset-2 hover:text-fg"
                  title="Pick the paper's PDF on this computer, then analyze again to have it read"
                  onClick={() => void attachPdf(item.id)}
                >
                  Attach the PDF…
                </button>
              )}
            </>
          ) : (
            <>
              <FileCheck2 size={12} /> Based on the full document{a.basedOn === "extracted-text" ? " (extracted text)" : ""}
            </>
          )
        ) : t ? (
          <>
            <FileText size={12} /> Estimated from the abstract by triage. Run a deep analysis for firm scores.
          </>
        ) : (
          <>Not scored yet</>
        )}
      </div>
    </div>
  );
}

function Gauge({ label, hint, score, kind, approx }: { label: string; hint: string; score: number | null; kind: "value" | "risk"; approx: boolean }) {
  const tone = scoreTone(score, kind);
  const pct = score == null ? 0 : Math.max(0, Math.min(100, score));
  return (
    <div className="px-4 pb-3.5 pt-3" title={hint}>
      <div className="flex items-baseline justify-between">
        <span className="text-[12px] font-medium text-muted">{label}</span>
        <span className="text-[11px] text-faint">{kind === "value" ? "higher is better" : "lower is better"}</span>
      </div>
      <div className={cx("mt-1 flex items-baseline gap-0.5 font-mono tabular-nums leading-none", toneText[tone])}>
        {approx && score != null && <span className="text-[20px] opacity-60">~</span>}
        <span className="text-[34px] font-semibold tracking-[-0.03em]">{score ?? "–"}</span>
        <span className="ml-1 text-[12px] text-faint">/100</span>
      </div>
      <div className="relative mt-3 h-[3px] rounded-full bg-subtle">
        <div className={cx("absolute inset-y-0 left-0 rounded-full transition-[width] duration-500", toneFill[tone], approx && "opacity-60")} style={{ width: `${pct}%` }} />
        {[25, 50, 75].map((tick) => (
          <span key={tick} className="absolute -top-[2px] h-[7px] w-px bg-border-strong" style={{ left: `${tick}%` }} />
        ))}
      </div>
    </div>
  );
}

function Mini({ label, score, approx }: { label: string; score: number | null | undefined; approx?: boolean }) {
  return (
    <div className="flex items-center gap-2">
      <span className="text-[12px] text-muted">{label}</span>
      <span className="font-mono text-[12.5px] font-semibold tabular-nums text-fg">
        {score == null ? "–" : `${approx ? "~" : ""}${score}`}
      </span>
      <span className="relative h-[3px] w-10 rounded-full bg-subtle">
        <span className="absolute inset-y-0 left-0 rounded-full bg-fg/70" style={{ width: `${Math.max(0, Math.min(100, score ?? 0))}%` }} />
      </span>
    </div>
  );
}

export function PriorityBadge({ priority }: { priority: string }) {
  if (priority === "must-read") return <span className="rounded-full bg-fg px-2 py-px text-[11.5px] font-semibold text-bg">Must-read</span>;
  if (priority === "skim") return <span className="rounded-full border border-border-strong px-2 py-px text-[11.5px] font-medium text-fg">Skim</span>;
  if (priority === "skip") return <span className="rounded-full border border-border px-2 py-px text-[11.5px] text-faint">Skip</span>;
  return <span className="rounded-full border border-border px-2 py-px text-[11.5px] text-muted">{priority}</span>;
}

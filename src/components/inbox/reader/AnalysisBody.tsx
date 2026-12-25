import { AlertTriangle, ChevronRight } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import type { Analysis, RiskFactor } from "../../../lib/types";
import { safeMarkdown } from "../../forms/Markdown";
import { cx, scoreTone } from "../../ui";
import { openLink } from "../actions";

const markdownParts = safeMarkdown((href) => void openLink(href));

export function Section({ title, children, className }: { title: string; children: ReactNode; className?: string }) {
  return (
    <section className={cx("mt-7", className)}>
      <h2 className="mb-2 text-[13px] font-semibold text-fg">{title}</h2>
      {children}
    </section>
  );
}

export function BulletList({ items, marker = "dot" }: { items: string[]; marker?: "dot" | "q" }) {
  return (
    <ul className="selectable space-y-1.5">
      {items.map((t, i) => (
        <li key={i} className="flex gap-2.5 text-[13.5px] leading-[1.6] text-fg/90">
          {marker === "q" ? (
            <span className="mt-px shrink-0 font-mono text-[12px] text-faint">?</span>
          ) : (
            <span className="mt-[9px] h-1 w-1 shrink-0 rounded-full bg-fg/40" />
          )}
          <span className="min-w-0">{t}</span>
        </li>
      ))}
    </ul>
  );
}

/** `onPage`: where a link to a page of the item's document ("#page-12") goes. */
export function Markdown({ children, onPage }: { children: string; onPage?: (page: number) => void }) {
  const parts = useMemo(
    () =>
      onPage
        ? safeMarkdown((href) => {
            const page = /^#page-(\d+)$/.exec(href);
            if (page) onPage(Number(page[1]));
            else void openLink(href);
          })
        : markdownParts,
    [onPage],
  );
  return (
    <div
      className={cx(
        "selectable prose prose-sm max-w-none text-[13.5px] leading-[1.65] dark:prose-invert",
        "prose-headings:font-semibold prose-headings:text-fg prose-headings:tracking-[-0.01em] prose-h1:text-[16px] prose-h2:text-[15px] prose-h3:text-[14px]",
        "prose-p:text-fg/90 prose-li:text-fg/90 prose-strong:text-fg prose-a:text-fg prose-a:underline-offset-2",
        "prose-code:rounded prose-code:bg-subtle prose-code:px-1 prose-code:py-px prose-code:font-normal prose-code:before:content-none prose-code:after:content-none",
        "prose-pre:border prose-pre:border-border prose-pre:bg-subtle prose-pre:text-fg",
        "prose-blockquote:border-border-strong prose-blockquote:text-muted prose-th:text-fg prose-hr:border-border",
      )}
    >
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={parts}>
        {children}
      </ReactMarkdown>
    </div>
  );
}

export function AnalysisBody({ analysis: a, abstract }: { analysis: Analysis; abstract: string }) {
  return (
    <div>
      {a.tldr && (
        <p className="selectable mt-7 border-l-2 border-fg pl-4 text-[15px] font-medium leading-[1.55] text-fg text-pretty">{a.tldr}</p>
      )}

      {a.whyItMatters && (
        <Section title="Why it matters to you">
          <p className="selectable text-[13.5px] leading-[1.65] text-fg/90">{a.whyItMatters}</p>
        </Section>
      )}

      {a.redFlags.length > 0 && (
        <section className="mt-7 rounded-lg border border-warn/30 bg-warn/[0.06] px-4 py-3">
          <h2 className="mb-2 flex items-center gap-1.5 text-[13px] font-semibold text-warn">
            <AlertTriangle size={14} /> Red flags
          </h2>
          <ul className="selectable space-y-1.5">
            {a.redFlags.map((f, i) => (
              <li key={i} className="flex gap-2.5 text-[13.5px] leading-[1.6] text-fg/90">
                <span className="mt-[9px] h-1 w-1 shrink-0 rounded-full bg-warn" />
                <span>{f}</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      {a.summaryMarkdown && (
        <Section title="Summary">
          <Markdown>{a.summaryMarkdown}</Markdown>
        </Section>
      )}

      {a.keyPoints.length > 0 && (
        <Section title="Key points">
          <BulletList items={a.keyPoints} />
        </Section>
      )}

      {a.claims.length > 0 && (
        <Section title="Claims">
          <BulletList items={a.claims} />
        </Section>
      )}

      {a.riskBreakdown.length > 0 && (
        <Section title="Risk breakdown">
          <RiskBars factors={a.riskBreakdown} />
        </Section>
      )}

      {a.actionableIdeas.length > 0 && (
        <Section title="Actionable ideas">
          <BulletList items={a.actionableIdeas} />
        </Section>
      )}

      {a.questionsToVerify.length > 0 && (
        <Section title="Questions to verify">
          <BulletList items={a.questionsToVerify} marker="q" />
        </Section>
      )}

      <Tags tags={a.tags} />
      <AbstractDisclosure abstract={abstract} />
    </div>
  );
}

const barFill = { good: "bg-good", warn: "bg-warn", bad: "bg-bad", neutral: "bg-faint" } as const;

function RiskBars({ factors }: { factors: RiskFactor[] }) {
  return (
    <div className="space-y-2.5">
      {factors.map((f, i) => {
        const pct = Math.max(0, Math.min(100, f.score));
        return (
          <div key={i}>
            <div className="flex items-center gap-3">
              <span className="w-40 shrink-0 truncate text-[12.5px] text-fg/90" title={f.name}>
                {f.name}
              </span>
              <div className="relative h-1.5 flex-1 overflow-hidden rounded-full bg-subtle">
                <div className={cx("absolute inset-y-0 left-0 rounded-full", barFill[scoreTone(f.score, "risk")])} style={{ width: `${pct}%` }} />
              </div>
              <span className="w-7 shrink-0 text-right font-mono text-[12px] tabular-nums text-muted">{f.score}</span>
            </div>
            {f.note && <p className="selectable mt-0.5 pl-[172px] text-[12px] leading-[1.5] text-muted">{f.note}</p>}
          </div>
        );
      })}
    </div>
  );
}

export function Tags({ tags }: { tags: string[] }) {
  if (!tags.length) return null;
  return (
    <div className="mt-7 flex flex-wrap gap-1.5">
      {tags.map((t) => (
        <span key={t} className="rounded-md border border-border bg-subtle px-1.5 py-px text-[11.5px] text-muted">
          {t}
        </span>
      ))}
    </div>
  );
}

export function AbstractDisclosure({ abstract, open }: { abstract: string; open?: boolean }) {
  if (!abstract.trim()) return null;
  return (
    <details open={open} className="group mt-7 rounded-lg border border-border">
      <summary className="flex cursor-default list-none items-center gap-1.5 px-3.5 py-2.5 text-[13px] font-medium text-fg [&::-webkit-details-marker]:hidden">
        <ChevronRight size={14} className="text-faint transition-transform group-open:rotate-90" />
        Original abstract
      </summary>
      <p className="selectable whitespace-pre-line border-t border-border px-4 py-3 text-[13px] leading-[1.65] text-fg/85">{abstract}</p>
    </details>
  );
}

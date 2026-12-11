import { Sparkles } from "lucide-react";
import type { Item } from "../../../lib/types";
import { Button } from "../../ui";
import { analyzeItems } from "../actions";
import { AbstractDisclosure, Tags } from "./AnalysisBody";

/** Shown until a deep analysis exists: the triage verdict and a call to action. */
export function TriageBody({ item, costHint }: { item: Item; costHint: string | null }) {
  const t = item.triage;
  return (
    <div>
      {t?.oneLiner && <p className="selectable mt-7 border-l-2 border-border-strong pl-4 text-[15px] leading-[1.55] text-fg text-pretty">{t.oneLiner}</p>}
      {t?.reason && (
        <div className="mt-5">
          <h2 className="mb-1.5 text-[13px] font-semibold text-fg">Why it was scored this way</h2>
          <p className="selectable text-[13.5px] leading-[1.65] text-fg/85">{t.reason}</p>
        </div>
      )}

      <div className="mt-7 flex items-center gap-4 rounded-lg border border-border bg-subtle/60 px-4 py-3.5">
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-fg text-bg">
          <Sparkles size={17} />
        </div>
        <div className="min-w-0 flex-1">
          <div className="text-[13.5px] font-semibold text-fg">Run a deep analysis</div>
          <div className="mt-0.5 text-[12.5px] leading-snug text-muted">
            Reads the {item.pdfUrl || item.docPath ? "full document" : "available text"} for a summary, claims, red flags and firm scores.
            {costHint && <span className="text-faint"> {costHint}.</span>}
          </div>
        </div>
        <Button variant="primary" onClick={() => void analyzeItems([item.id])}>
          Analyze
        </Button>
      </div>

      <Tags tags={t?.tags ?? []} />
      <AbstractDisclosure abstract={item.abstract} open={!t} />
    </div>
  );
}

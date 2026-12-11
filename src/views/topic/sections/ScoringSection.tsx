import { Label } from "../../../components/forms/layout";
import { Textarea, cx } from "../../../components/ui";
import { SCORING_KINDS, type SectionProps } from "../topicMeta";
import { EditorSection } from "./EditorSection";

export function ScoringSection({ topic, set }: SectionProps) {
  const scoring = topic.scoring;
  const patch = (p: Partial<typeof scoring>) => set({ scoring: { ...scoring, ...p } });

  return (
    <EditorSection
      id="scoring"
      title="Scoring"
      description="Every item gets a Value score (how useful it is to you) and a Risk score (how likely it is hype, weak evidence or unrealistic). Pick the rubric that fits the material."
    >
      <div className="grid grid-cols-3 gap-2" role="radiogroup" aria-label="Scoring rubric">
        {SCORING_KINDS.map((k) => {
          const active = scoring.kind === k.value;
          return (
            <button
              key={k.value}
              type="button"
              role="radio"
              aria-checked={active}
              onClick={() => patch({ kind: k.value })}
              className={cx(
                "rounded-lg border p-3 text-left transition-colors",
                active ? "border-accent bg-accent-soft ring-1 ring-accent" : "border-border bg-surface hover:border-border-strong",
              )}
            >
              <div className="flex items-center gap-2 text-[13px] font-semibold text-fg">
                <span className={cx("h-3 w-3 rounded-full border", active ? "border-[4px] border-accent" : "border-border-strong")} />
                {k.label}
              </div>
              <div className="mt-1.5 text-[11.5px] leading-snug text-muted">{k.help}</div>
            </button>
          );
        })}
      </div>

      <div className="mt-5 grid grid-cols-2 gap-4">
        <div>
          <Label>What makes an item valuable</Label>
          <Textarea
            rows={5}
            value={scoring.valueCriteria}
            onChange={(e) => patch({ valueCriteria: e.target.value })}
            placeholder="e.g. Measured results on real silicon. Open-source RTL. Comparisons against a strong baseline."
          />
        </div>
        <div>
          <Label>What counts as risk</Label>
          <Textarea
            rows={5}
            value={scoring.riskCriteria}
            onChange={(e) => patch({ riskCriteria: e.target.value })}
            placeholder="e.g. Simulation-only claims presented as products. Vendor benchmarks without methodology. 'Revolutionary' with no numbers."
          />
        </div>
      </div>
    </EditorSection>
  );
}

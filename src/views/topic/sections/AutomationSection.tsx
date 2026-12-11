import { Segmented, Slider } from "../../../components/forms/controls";
import { Switch, cx } from "../../../components/ui";
import type { Automation, DownloadPolicy } from "../../../lib/types";
import type { SectionProps } from "../topicMeta";
import { EditorSection, ToggleRow } from "./EditorSection";

const POLICY_HELP: Record<DownloadPolicy, string> = {
  all: "Download every item's document as soon as it's found.",
  relevant: "Download only items whose triage relevance reaches the threshold.",
  manual: "Download only when you open an item or run deep analysis.",
};

export function AutomationSection({ topic, set }: SectionProps) {
  const a = topic.automation;
  const patch = (p: Partial<Automation>) => set({ automation: { ...a, ...p } });

  return (
    <EditorSection id="automation" title="Automation" description="What Scout does on its own after each scan. Everything here can also be run by hand from the inbox.">
      <div className="divide-y divide-border">
        <ToggleRow label="Triage new items" help="Score every new item from its title and abstract with the cheap triage model.">
          <Switch checked={a.autoTriage} onChange={(autoTriage) => patch({ autoTriage, autoAnalyze: autoTriage && a.autoAnalyze })} />
        </ToggleRow>

        <div className={cx(!a.autoTriage && "opacity-50")}>
          <ToggleRow label="Deep-analyze promising items" help="Read the full document with the deep model when triage value reaches the threshold.">
            <Switch checked={a.autoAnalyze} disabled={!a.autoTriage} onChange={(autoAnalyze) => patch({ autoAnalyze })} />
          </ToggleRow>
          {a.autoAnalyze && a.autoTriage && (
            <div className="pb-3 animate-fade-in">
              <div className="mb-1.5 text-[12px] text-muted">Minimum triage value</div>
              <Slider value={a.analyzeMinValue} onChange={(analyzeMinValue) => patch({ analyzeMinValue })} className="max-w-md" />
            </div>
          )}
        </div>

        <div className="py-2.5">
          <div className="flex items-start justify-between gap-8">
            <div>
              <div className="text-[13px] font-medium text-fg">Download documents</div>
              <div className="mt-0.5 text-[12px] text-muted">{POLICY_HELP[a.downloadPolicy]}</div>
            </div>
            <Segmented
              value={a.downloadPolicy}
              onChange={(downloadPolicy) => patch({ downloadPolicy })}
              options={[
                { value: "all", label: "All" },
                { value: "relevant", label: "Relevant" },
                { value: "manual", label: "Manual" },
              ]}
            />
          </div>
          {a.downloadPolicy === "relevant" && (
            <div className="mt-3 animate-fade-in">
              <div className="mb-1.5 text-[12px] text-muted">Minimum relevance</div>
              <Slider value={a.downloadMinRelevance} onChange={(downloadMinRelevance) => patch({ downloadMinRelevance })} className="max-w-md" />
            </div>
          )}
        </div>
      </div>
    </EditorSection>
  );
}

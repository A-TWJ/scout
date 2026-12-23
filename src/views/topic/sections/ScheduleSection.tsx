import { useState } from "react";
import { NumberInput, Segmented } from "../../../components/forms/controls";
import { Label } from "../../../components/forms/layout";
import { INTERVAL_PRESETS, fmtInterval, type SectionProps } from "../topicMeta";
import { EditorSection } from "./EditorSection";

export function ScheduleSection({ topic, set }: SectionProps) {
  const isPreset = INTERVAL_PRESETS.some((p) => p.value === topic.scanIntervalMinutes);
  const [custom, setCustom] = useState(!isPreset);
  const choice = custom ? "custom" : String(topic.scanIntervalMinutes);

  return (
    <EditorSection id="schedule" title="Schedule" description="How often Scout scans this topic while the app is running, in the background too.">
      <Label>Scan every</Label>
      <div className="flex flex-wrap items-center gap-3">
        <Segmented
          value={choice}
          onChange={(v) => {
            if (v === "custom") setCustom(true);
            else {
              setCustom(false);
              set({ scanIntervalMinutes: Number(v) });
            }
          }}
          options={[...INTERVAL_PRESETS.map((p) => ({ value: String(p.value), label: p.label })), { value: "custom", label: "Custom" }]}
        />
        {custom && (
          <div className="flex items-center gap-2 animate-fade-in">
            <NumberInput
              value={topic.scanIntervalMinutes}
              min={15}
              max={60 * 24 * 14}
              step={15}
              suffix="min"
              onChange={(scanIntervalMinutes) => set({ scanIntervalMinutes })}
              className="w-32"
            />
            <span className="text-[12px] text-muted">{fmtInterval(topic.scanIntervalMinutes)}</span>
          </div>
        )}
      </div>

      <div className="mt-5 grid grid-cols-2 gap-6">
        <div>
          <Label>Look back</Label>
          <NumberInput value={topic.lookbackDays} min={1} max={365} suffix="days" onChange={(lookbackDays) => set({ lookbackDays })} className="w-32" />
          <div className="mt-1 text-xs text-muted">Each scan collects what was published in this window. After Scout was closed for longer, the next scan reaches back to the last one, 60 days at most.</div>
        </div>
        <div>
          <Label>Results per source</Label>
          <NumberInput value={topic.maxResultsPerSource} min={1} max={500} suffix="max" onChange={(maxResultsPerSource) => set({ maxResultsPerSource })} className="w-32" />
          <div className="mt-1 text-xs text-muted">A cap per source and scan. Higher means more AI triage calls.</div>
        </div>
      </div>
    </EditorSection>
  );
}

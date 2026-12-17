import { Check, Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { Segmented, Slider } from "../../../components/forms/controls";
import { Label } from "../../../components/forms/layout";
import { NativeSelect, Spinner, Switch, cx } from "../../../components/ui";
import { api } from "../../../lib/api";
import type { Channel, NotifyRules } from "../../../lib/types";
import { channelIcon } from "../../settings/notifications/channelMeta";
import { WEEKDAYS, type SectionProps } from "../topicMeta";
import { EditorSection, ToggleRow } from "./EditorSection";

const HOURS = Array.from({ length: 24 }, (_, h) => ({ value: String(h), label: `${String(h).padStart(2, "0")}:00` }));

export function NotifySection({ topic, set, onAddChannel }: SectionProps & { onAddChannel: () => void }) {
  const n = topic.notify;
  const patch = (p: Partial<NotifyRules>) => set({ notify: { ...n, ...p } });
  const [channels, setChannels] = useState<Channel[] | null>(null);

  useEffect(() => {
    api
      .listChannels()
      .then(setChannels)
      .catch(() => setChannels([]));
  }, []);

  const toggleChannel = (id: string) =>
    patch({ channelIds: n.channelIds.includes(id) ? n.channelIds.filter((c) => c !== id) : [...n.channelIds, id] });

  return (
    <EditorSection
      id="notifications"
      title="Notifications"
      description="Get told about items that clear your bar."
      action={<Switch checked={n.enabled} onChange={(enabled) => patch({ enabled })} />}
    >
      <div className={cx("space-y-5 transition-opacity", !n.enabled && "pointer-events-none opacity-45")} aria-disabled={!n.enabled}>
        <div>
          <Label>Send to</Label>
          {channels === null ? (
            <Spinner className="h-4 w-4 text-muted" />
          ) : (
            <div className="flex flex-wrap gap-1.5">
              {channels.map((c) => {
                const on = n.channelIds.includes(c.id);
                return (
                  <button
                    key={c.id}
                    type="button"
                    role="checkbox"
                    aria-checked={on}
                    onClick={() => toggleChannel(c.id)}
                    className={cx(
                      "inline-flex h-8 items-center gap-2 rounded-md border px-2.5 text-[12.5px] transition-colors",
                      on ? "border-accent bg-accent-soft text-fg" : "border-border bg-surface text-muted hover:border-border-strong hover:text-fg",
                      !c.enabled && "opacity-60",
                    )}
                    title={c.enabled ? undefined : "This channel is paused in Settings"}
                  >
                    {on ? <Check size={13} /> : channelIcon(c.kind, 13)}
                    {c.name}
                  </button>
                );
              })}
              <button
                type="button"
                onClick={onAddChannel}
                className="inline-flex h-8 items-center gap-1.5 rounded-md border border-dashed border-border-strong px-2.5 text-[12.5px] text-muted hover:text-fg"
              >
                <Plus size={13} />
                {channels.length ? "Add channel" : "Set up a channel first"}
              </button>
            </div>
          )}
        </div>

        <div className="grid grid-cols-2 gap-6">
          <div>
            <Label>Minimum value</Label>
            <Slider value={n.minValue} onChange={(minValue) => patch({ minValue })} />
          </div>
          <div>
            <Label>Maximum risk</Label>
            <Slider value={n.maxRisk} onChange={(maxRisk) => patch({ maxRisk })} />
          </div>
        </div>

        <ToggleRow label="Must-read only" help="Only items the deep analysis marked as must-read.">
          <Switch checked={n.mustReadOnly} onChange={(mustReadOnly) => patch({ mustReadOnly })} />
        </ToggleRow>

        <div>
          <Label>Delivery</Label>
          <Segmented
            value={n.mode}
            onChange={(mode) => patch({ mode })}
            options={[
              { value: "instant", label: "Instantly" },
              { value: "per-scan", label: "After each scan" },
              { value: "daily", label: "Daily digest" },
              { value: "weekly", label: "Weekly digest" },
            ]}
          />
          {(n.mode === "daily" || n.mode === "weekly") && (
            <div className="mt-3 flex items-center gap-2 text-[12.5px] text-muted animate-fade-in">
              {n.mode === "weekly" && (
                <>
                  Every
                  <NativeSelect
                    value={String(n.digestWeekday)}
                    onChange={(v) => patch({ digestWeekday: Number(v) })}
                    options={WEEKDAYS.map((d, i) => ({ value: String(i), label: d }))}
                    className="w-32"
                  />
                </>
              )}
              {n.mode === "daily" ? "Every day at" : "at"}
              <NativeSelect value={String(n.digestHour)} onChange={(v) => patch({ digestHour: Number(v) })} options={HOURS} className="w-24" />
            </div>
          )}
        </div>

        {n.mode !== "instant" && (
          <ToggleRow
            label="Add an AI briefing to digests"
            help={
              <>
                Open {n.mode === "per-scan" ? "messages with 5 or more items" : "each digest"} with a few sentences on the main themes, the items that matter most
                and anything that looks overhyped. Written by the deep analysis model, one call per digest. If it fails, the digest is sent without it.
              </>
            }
          >
            <Switch checked={n.briefing} onChange={(briefing) => patch({ briefing })} />
          </ToggleRow>
        )}
      </div>
    </EditorSection>
  );
}

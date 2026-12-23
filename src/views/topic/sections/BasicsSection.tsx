import * as Popover from "@radix-ui/react-popover";
import { Check } from "lucide-react";
import { useState } from "react";
import { Label } from "../../../components/forms/layout";
import { Input, Switch, Textarea, cx } from "../../../components/ui";
import { TOPIC_COLORS, TOPIC_EMOJI, type SectionProps } from "../topicMeta";
import { EditorSection } from "./EditorSection";

export function BasicsSection({ topic, set }: SectionProps) {
  return (
    <EditorSection id="basics" title="Basics">
      <div className="flex items-end gap-3">
        <div>
          <Label>Icon</Label>
          <EmojiPicker value={topic.icon} color={topic.color} onChange={(icon) => set({ icon })} />
        </div>
        <div className="flex-1">
          <Label required htmlFor="topic-name">
            Name
          </Label>
          <Input id="topic-name" value={topic.name} placeholder="e.g. Solid-state batteries" onChange={(e) => set({ name: e.target.value })} className="h-10 text-[14px]" />
        </div>
        <label className="flex h-10 items-center gap-2 pl-2 text-[12.5px] text-muted">
          Enabled
          <Switch checked={topic.enabled} onChange={(enabled) => set({ enabled })} />
        </label>
      </div>

      <div className="mt-4">
        <Label>Color</Label>
        <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="Topic color">
          {TOPIC_COLORS.map((c) => (
            <button
              key={c}
              type="button"
              role="radio"
              aria-checked={topic.color.toLowerCase() === c}
              aria-label={c}
              onClick={() => set({ color: c })}
              style={{ background: c }}
              className={cx(
                "flex h-6 w-6 items-center justify-center rounded-full text-white transition-transform hover:scale-110",
                topic.color.toLowerCase() === c && "ring-2 ring-fg ring-offset-2 ring-offset-surface",
              )}
            >
              {topic.color.toLowerCase() === c && <Check size={12} strokeWidth={3} />}
            </button>
          ))}
        </div>
      </div>

      <div className="mt-4">
        <Label htmlFor="topic-desc">Description</Label>
        <Textarea
          id="topic-desc"
          value={topic.description}
          rows={2}
          className="min-h-0"
          placeholder="What this topic covers, in a sentence. The AI reads this: it scores items as an expert in it."
          onChange={(e) => set({ description: e.target.value })}
        />
      </div>
    </EditorSection>
  );
}

function EmojiPicker({ value, color, onChange }: { value: string; color: string; onChange: (v: string) => void }) {
  const [open, setOpen] = useState(false);
  const [custom, setCustom] = useState("");
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger asChild>
        <button
          type="button"
          aria-label="Choose icon"
          className="flex h-10 w-10 items-center justify-center rounded-lg border border-border text-[20px] transition-colors hover:border-border-strong"
          style={{ background: `color-mix(in srgb, ${color || "#71717a"} 14%, transparent)` }}
        >
          {value || "🔭"}
        </button>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Content side="bottom" align="start" sideOffset={6} className="z-50 w-[300px] rounded-lg border border-border bg-elevated p-2 shadow-pop animate-scale-in">
          <div className="grid grid-cols-8 gap-0.5">
            {TOPIC_EMOJI.map((e) => (
              <button
                key={e}
                type="button"
                onClick={() => {
                  onChange(e);
                  setOpen(false);
                }}
                className={cx("flex h-8 w-8 items-center justify-center rounded text-[18px] hover:bg-hover", value === e && "bg-hover ring-1 ring-border-strong")}
              >
                {e}
              </button>
            ))}
          </div>
          <form
            className="mt-2 flex gap-1.5 border-t border-border pt-2"
            onSubmit={(ev) => {
              ev.preventDefault();
              const v = [...custom.trim()].slice(0, 2).join("");
              if (v) {
                onChange(v);
                setCustom("");
                setOpen(false);
              }
            }}
          >
            <Input value={custom} onChange={(e) => setCustom(e.target.value)} placeholder="Or type / paste any emoji" className="h-7" />
          </form>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

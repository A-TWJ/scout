import { RotateCcw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Group } from "../../../components/forms/layout";
import { Button, Input, Textarea, cx } from "../../../components/ui";
import type { MessageTemplate } from "../../../lib/types";

const PLACEHOLDERS: { key: string; help: string }[] = [
  { key: "topic", help: "Topic name" },
  { key: "count", help: "Number of items in the message" },
  { key: "title", help: "Item title" },
  { key: "value", help: "Value score 0-100" },
  { key: "risk", help: "Risk score 0-100" },
  { key: "priority", help: "must-read, skim or skip" },
  { key: "tldr", help: "One-line summary" },
  { key: "url", help: "Link to the item" },
  { key: "source", help: "Where it was found" },
];

const DEFAULT_TEMPLATE: MessageTemplate = {
  title: "Scout · {topic}: {count} new",
  itemLine: "{title}\nValue {value} · Risk {risk} · {source}\n{tldr}\n{url}",
};

const SAMPLE_TOPIC = { topic: "Solid-state batteries", count: "2" };
const SAMPLE_ITEMS: Record<string, string>[] = [
  {
    title: "Sulfide electrolyte reaches 1,000 cycles at room temperature",
    value: "86",
    risk: "18",
    priority: "must-read",
    tldr: "A lithium-argyrodite cell keeps 91% capacity after 1,000 cycles without external pressure.",
    url: "https://arxiv.org/abs/2412.01234",
    source: "arXiv",
  },
  {
    title: "Startup claims 'infinite-life' solid battery ready for cars next year",
    value: "34",
    risk: "81",
    priority: "skip",
    tldr: "Press release with no cell data, test conditions or independent validation.",
    url: "https://example.com/news/infinite-battery",
    source: "Hacker News",
  },
];

function render(tpl: string, vars: Record<string, string>): string {
  return tpl.replace(/\{(\w+)\}/g, (m, k: string) => vars[k] ?? m);
}

export function TemplateEditor({ value, onSave }: { value: MessageTemplate; onSave: (t: MessageTemplate) => Promise<boolean> }) {
  const [draft, setDraft] = useState(value);
  const [saving, setSaving] = useState(false);
  const focused = useRef<"title" | "itemLine">("itemLine");
  const titleRef = useRef<HTMLInputElement>(null);
  const lineRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => setDraft(value), [value]);
  const dirty = draft.title !== value.title || draft.itemLine !== value.itemLine;

  const insert = (key: string) => {
    const which = focused.current;
    const el = which === "title" ? titleRef.current : lineRef.current;
    const token = `{${key}}`;
    const cur = draft[which];
    const start = el?.selectionStart ?? cur.length;
    const end = el?.selectionEnd ?? cur.length;
    setDraft({ ...draft, [which]: cur.slice(0, start) + token + cur.slice(end) });
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(start + token.length, start + token.length);
    });
  };

  const save = async () => {
    setSaving(true);
    if (await onSave(draft)) toast.success("Message template saved");
    setSaving(false);
  };

  return (
    <Group
      title="Message template"
      description="How notifications read. Click a placeholder to insert it where your cursor is."
      action={
        <div className="flex gap-1.5">
          <Button size="sm" variant="ghost" icon={<RotateCcw size={12} />} onClick={() => setDraft(DEFAULT_TEMPLATE)}>
            Reset
          </Button>
          <Button size="sm" variant="primary" disabled={!dirty} loading={saving} onClick={save}>
            Save template
          </Button>
        </div>
      }
    >
      <div className="grid grid-cols-2 divide-x divide-border">
        <div className="space-y-3 p-4">
          <div>
            <div className="mb-1.5 text-[12.5px] font-medium text-fg">Title</div>
            <Input
              ref={titleRef}
              value={draft.title}
              onFocus={() => (focused.current = "title")}
              onChange={(e) => setDraft({ ...draft, title: e.target.value })}
              className="font-mono text-[12px]"
            />
          </div>
          <div>
            <div className="mb-1.5 text-[12.5px] font-medium text-fg">Each item</div>
            <Textarea
              ref={lineRef}
              value={draft.itemLine}
              rows={5}
              onFocus={() => (focused.current = "itemLine")}
              onChange={(e) => setDraft({ ...draft, itemLine: e.target.value })}
              className="font-mono text-[12px]"
            />
          </div>
          <div className="flex flex-wrap gap-1">
            {PLACEHOLDERS.map((p) => (
              <button
                key={p.key}
                type="button"
                title={p.help}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => insert(p.key)}
                className="rounded border border-border bg-subtle px-1.5 py-0.5 font-mono text-[11px] text-muted transition-colors hover:border-border-strong hover:text-fg"
              >
                {`{${p.key}}`}
              </button>
            ))}
          </div>
        </div>
        <TemplatePreview template={draft} />
      </div>
    </Group>
  );
}

function TemplatePreview({ template }: { template: MessageTemplate }) {
  return (
    <div className="rounded-r-lg bg-subtle/50 p-4">
      <div className="mb-2 text-[12px] font-medium text-faint">Preview with sample items</div>
      <div className="rounded-lg border border-border bg-elevated p-3 shadow-card">
        <div className="mb-2 text-[13px] font-semibold text-fg">{render(template.title, SAMPLE_TOPIC)}</div>
        <div className="space-y-2.5">
          {SAMPLE_ITEMS.map((item, i) => (
            <div key={i} className={cx("whitespace-pre-wrap break-words text-[12px] leading-relaxed text-muted selectable", i > 0 && "border-t border-border pt-2.5")}>
              {render(template.itemLine, { ...SAMPLE_TOPIC, ...item })}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

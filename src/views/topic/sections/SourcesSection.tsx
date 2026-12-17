import { Eye, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { defaultParams } from "../../../components/DynamicForm";
import { Note } from "../../../components/forms/layout";
import { Badge, Button, Switch, Tip, cx } from "../../../components/ui";
import type { SourceConfig, SourceInfo } from "../../../lib/types";
import type { SectionProps } from "../topicMeta";
import { SourceEditDialog } from "../sources/SourceEditDialog";
import { SourceKindPicker } from "../sources/SourceKindPicker";
import { SourcePreviewDialog } from "../sources/SourcePreviewDialog";
import { useSourceKinds } from "../sources/useSourceKinds";
import { EditorSection } from "./EditorSection";

export function SourcesSection({ topic, set }: SectionProps) {
  const kinds = useSourceKinds();
  const [picking, setPicking] = useState(false);
  const [editing, setEditing] = useState<{ source: SourceConfig; isNew: boolean } | null>(null);
  const [previewing, setPreviewing] = useState<SourceConfig | null>(null);

  const info = (kind: string) => kinds?.find((k) => k.kind === kind);
  const sources = topic.sources;

  const update = (id: string, patch: Partial<SourceConfig>) => set({ sources: sources.map((s) => (s.id === id ? { ...s, ...patch } : s)) });
  const remove = (id: string) => set({ sources: sources.filter((s) => s.id !== id) });

  const pick = (k: SourceInfo) => {
    setPicking(false);
    setEditing({ isNew: true, source: { id: crypto.randomUUID(), kind: k.kind, enabled: true, label: k.name, params: defaultParams(k.fields) } });
  };

  const commit = (s: SourceConfig) => {
    const exists = sources.some((x) => x.id === s.id);
    set({ sources: exists ? sources.map((x) => (x.id === s.id ? s : x)) : [...sources, s] });
    setEditing(null);
  };

  const needsKeywords = topic.keywords.length === 0 && sources.some((s) => s.enabled && info(s.kind)?.usesKeywords);

  return (
    <EditorSection
      id="sources"
      title="Sources"
      description="Where Scout looks. Each scan fetches new items from every enabled source."
      action={
        <Button icon={<Plus size={14} />} onClick={() => setPicking(true)}>
          Add source
        </Button>
      }
    >
      {needsKeywords && (
        <Note tone="warn" className="mb-3">
          Some sources search by keyword, but this topic has none yet. Add keywords above.
        </Note>
      )}

      {sources.length === 0 ? (
        <button
          type="button"
          onClick={() => setPicking(true)}
          className="flex w-full flex-col items-center rounded-lg border border-dashed border-border-strong px-6 py-8 text-center transition-colors hover:bg-hover/40"
        >
          <span className="text-[13px] font-medium text-fg">No sources yet</span>
          <span className="mt-1 text-[12.5px] text-muted">Add arXiv, RSS feeds, Reddit, Hacker News, GitHub and more.</span>
        </button>
      ) : (
        <ul className="divide-y divide-border rounded-lg border border-border bg-surface shadow-card">
          {sources.map((s) => {
            const i = info(s.kind);
            return (
              <li key={s.id} className="group flex items-center gap-3 px-3.5 py-2.5">
                <Switch checked={s.enabled} onChange={(enabled) => update(s.id, { enabled })} />
                <button type="button" className="min-w-0 flex-1 text-left" onClick={() => setEditing({ source: s, isNew: false })}>
                  <div className={cx("truncate text-[13px] font-medium", s.enabled ? "text-fg" : "text-muted")}>{s.label || i?.name || s.kind}</div>
                  <div className="mt-0.5 truncate text-[11.5px] text-faint">{paramSummary(s, i)}</div>
                </button>
                <Badge className={i ? undefined : "border-warn/30 text-warn"}>{i?.name ?? s.kind}</Badge>
                <div className="flex opacity-60 transition-opacity group-hover:opacity-100">
                  <Tip label="Preview">
                    <Button size="icon" variant="ghost" aria-label="Preview" onClick={() => setPreviewing(s)}>
                      <Eye size={14} />
                    </Button>
                  </Tip>
                  <Tip label="Edit">
                    <Button size="icon" variant="ghost" aria-label="Edit" onClick={() => setEditing({ source: s, isNew: false })}>
                      <Pencil size={14} />
                    </Button>
                  </Tip>
                  <Tip label="Remove">
                    <Button size="icon" variant="ghost" aria-label="Remove" className="hover:text-bad" onClick={() => remove(s.id)}>
                      <Trash2 size={14} />
                    </Button>
                  </Tip>
                </div>
              </li>
            );
          })}
        </ul>
      )}

      <SourceKindPicker open={picking} onOpenChange={setPicking} kinds={kinds} onPick={pick} />

      {editing && (
        <SourceEditDialog
          source={editing.source}
          info={info(editing.source.kind)}
          isNew={editing.isNew}
          keywords={topic.keywords}
          onCancel={() => setEditing(null)}
          onSave={commit}
        />
      )}

      {previewing && (
        <SourcePreviewDialog
          open
          onOpenChange={(o) => !o && setPreviewing(null)}
          kind={previewing.kind}
          label={previewing.label}
          params={previewing.params}
          keywords={topic.keywords}
        />
      )}
    </EditorSection>
  );
}

/** A short human summary of the non-empty params, e.g. "categories: cs.AR, cs.LG". */
function paramSummary(s: SourceConfig, info: SourceInfo | undefined): string {
  if (s.kind === "citations" || s.kind === "author") {
    const name = String((s.kind === "citations" ? s.params?.title : s.params?.name) ?? "");
    const id = String((s.kind === "citations" ? s.params?.workId : s.params?.authorId) ?? "");
    if (!id) return "Not set up yet";
    return [name, `OpenAlex ${id}`].filter(Boolean).join(" · ");
  }
  const parts: string[] = [];
  for (const [k, v] of Object.entries(s.params ?? {})) {
    if (v == null || v === "" || v === false || (Array.isArray(v) && v.length === 0)) continue;
    const label = info?.fields.find((f) => f.key === k)?.label ?? k;
    const text = Array.isArray(v) ? v.join(", ") : v === true ? "on" : String(v);
    parts.push(`${label}: ${text}`);
  }
  if (!parts.length) return info?.usesKeywords ? "Searches with the topic keywords" : "Default settings";
  return parts.join("; ");
}

import { Eye } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { DynamicForm, cleanParams, missingRequired } from "../../../components/DynamicForm";
import { Label, Note } from "../../../components/forms/layout";
import { Button, Dialog, Input } from "../../../components/ui";
import type { SourceConfig, SourceInfo } from "../../../lib/types";
import { SourcePreviewDialog } from "./SourcePreviewDialog";

/** Edit one source's label and params. Changes apply to the topic draft only. */
export function SourceEditDialog({
  source,
  info,
  isNew,
  keywords,
  onCancel,
  onSave,
}: {
  source: SourceConfig;
  info: SourceInfo | undefined;
  isNew: boolean;
  keywords: string[];
  onCancel: () => void;
  onSave: (s: SourceConfig) => void;
}) {
  const [draft, setDraft] = useState(source);
  const [preview, setPreview] = useState(false);
  const fields = info?.fields ?? [];

  useEffect(() => setDraft(source), [source]);

  const submit = () => {
    const missing = missingRequired(fields, draft.params);
    if (missing.length) {
      toast.error(`Fill in: ${missing.join(", ")}`);
      return;
    }
    onSave({ ...draft, label: draft.label.trim() || info?.name || draft.kind, params: cleanParams(fields, draft.params) });
  };

  return (
    <>
      <Dialog
        open
        onOpenChange={(o) => !o && onCancel()}
        width={600}
        title={isNew ? `Add ${info?.name ?? draft.kind}` : `Edit ${draft.label}`}
        description={info?.description}
        footer={
          <div className="flex w-full items-center gap-2">
            <Button icon={<Eye size={14} />} onClick={() => setPreview(true)}>
              Preview
            </Button>
            <div className="flex-1" />
            <Button variant="ghost" onClick={onCancel}>
              Cancel
            </Button>
            <Button variant="primary" onClick={submit}>
              {isNew ? "Add source" : "Done"}
            </Button>
          </div>
        }
      >
        <div className="space-y-4">
          <div>
            <Label>Label</Label>
            <Input value={draft.label} placeholder={info?.name} onChange={(e) => setDraft({ ...draft, label: e.target.value })} />
            <div className="mt-1 text-xs text-muted">Shown next to every item from this source.</div>
          </div>
          {info?.usesKeywords && (
            <Note>
              Searches with the topic's keywords{keywords.length ? `: ${keywords.slice(0, 6).join(", ")}${keywords.length > 6 ? "…" : ""}` : ". Add some in the Keywords section, or this source finds nothing."}
            </Note>
          )}
          {!info && <Note tone="warn">This source type isn't available in this version of Scout.</Note>}
          <DynamicForm fields={fields} values={draft.params} onChange={(params) => setDraft({ ...draft, params })} />
        </div>
      </Dialog>
      <SourcePreviewDialog
        open={preview}
        onOpenChange={setPreview}
        kind={draft.kind}
        label={draft.label || info?.name || draft.kind}
        params={cleanParams(fields, draft.params)}
        keywords={keywords}
      />
    </>
  );
}

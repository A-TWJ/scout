import { openUrl } from "@tauri-apps/plugin-opener";
import { ExternalLink, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { RadarSweep } from "../../../components/forms/brand";
import { Note } from "../../../components/forms/layout";
import { Button, Dialog, EmptyState } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import type { NewItemPreview } from "../../../lib/types";

/** Runs a source once and lists what it would fetch. Nothing is saved. */
export function SourcePreviewDialog({
  open,
  onOpenChange,
  kind,
  label,
  params,
  keywords,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  kind: string;
  label: string;
  params: Record<string, unknown>;
  keywords: string[];
}) {
  const [items, setItems] = useState<NewItemPreview[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const run = useCallback(async () => {
    setLoading(true);
    setError(null);
    setItems(null);
    try {
      setItems(await api.previewSource(kind, params, keywords));
    } catch (e) {
      setError(errMsg(e));
    } finally {
      setLoading(false);
    }
  }, [kind, params, keywords]);

  useEffect(() => {
    if (open) void run();
    // Run once per opening; edits while open don't re-fetch automatically.
  }, [open]);

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      width={720}
      title={`Preview: ${label}`}
      description={items ? `${items.length} item${items.length === 1 ? "" : "s"} this source would fetch right now. Nothing is saved.` : "Fetching from the source…"}
      footer={
        <Button icon={<RefreshCw size={13} />} loading={loading} onClick={run}>
          Fetch again
        </Button>
      }
    >
      {loading && (
        <div className="flex flex-col items-center py-12 text-center">
          <RadarSweep size={72} />
          <div className="mt-4 text-[12.5px] text-muted">Asking {label}…</div>
        </div>
      )}
      {error && <Note tone="bad">{error}</Note>}
      {items && items.length === 0 && (
        <div className="py-10">
          <EmptyState title="Nothing found">Try broader keywords, a longer lookback or different parameters.</EmptyState>
        </div>
      )}
      {items && items.length > 0 && (
        <ul className="-mx-1 divide-y divide-border">
          {items.map((it) => (
            <li key={it.externalId || it.url} className="group px-1 py-3">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-medium leading-snug text-fg selectable">{it.title}</div>
                  <div className="mt-0.5 truncate text-[12px] text-muted">
                    {[it.authors, it.venue, it.published?.slice(0, 10)].filter(Boolean).join(", ")}
                  </div>
                  {it.abstract && <p className="mt-1 line-clamp-2 text-[12px] leading-relaxed text-faint selectable">{it.abstract}</p>}
                </div>
                {it.url && (
                  <Button size="icon" variant="ghost" aria-label="Open in browser" onClick={() => openUrl(it.url).catch(() => undefined)}>
                    <ExternalLink size={14} />
                  </Button>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </Dialog>
  );
}

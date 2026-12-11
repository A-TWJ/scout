import { Search } from "lucide-react";
import { useMemo, useState } from "react";
import { ChoiceCard } from "../../../components/forms/controls";
import { Badge, Dialog, Input, Spinner } from "../../../components/ui";
import type { SourceInfo } from "../../../lib/types";
import { CATEGORY_LABELS, CATEGORY_ORDER } from "./useSourceKinds";

/** Picker of source kinds grouped by category. */
export function SourceKindPicker({
  open,
  onOpenChange,
  kinds,
  onPick,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  kinds: SourceInfo[] | null;
  onPick: (k: SourceInfo) => void;
}) {
  const [q, setQ] = useState("");

  const groups = useMemo(() => {
    const needle = q.trim().toLowerCase();
    const list = (kinds ?? []).filter((k) => !needle || `${k.name} ${k.description} ${k.kind}`.toLowerCase().includes(needle));
    const cats = [...new Set([...CATEGORY_ORDER, ...list.map((k) => k.category)])];
    return cats.map((c) => ({ category: c, items: list.filter((k) => k.category === c) })).filter((g) => g.items.length);
  }, [kinds, q]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange} title="Add a source" description="Where Scout should look for new items." width={720}>
      <div className="relative mb-4">
        <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
        <Input autoFocus value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search sources" className="pl-8" />
      </div>
      {kinds === null ? (
        <div className="flex justify-center py-10 text-muted">
          <Spinner />
        </div>
      ) : groups.length === 0 ? (
        <div className="py-8 text-center text-[13px] text-muted">No source matches “{q}”.</div>
      ) : (
        <div className="space-y-5">
          {groups.map((g) => (
            <div key={g.category}>
              <div className="mb-2 text-[12px] font-medium text-faint">{CATEGORY_LABELS[g.category] ?? g.category}</div>
              <div className="grid grid-cols-2 gap-2">
                {g.items.map((k) => (
                  <ChoiceCard
                    key={k.kind}
                    title={k.name}
                    description={k.description}
                    badge={k.usesKeywords ? <Badge>Uses keywords</Badge> : undefined}
                    onClick={() => onPick(k)}
                  />
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </Dialog>
  );
}

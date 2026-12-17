import * as DM from "@radix-ui/react-dropdown-menu";
import { LibraryBig } from "lucide-react";
import type { ReactNode } from "react";
import { useApp } from "../../lib/store";
import type { ItemId } from "../../lib/types";
import { menuContent, menuItem, menuLabel, menuSeparator } from "../layout/menu";
import { EXPORT_FORMATS, exportItems, sendToZotero } from "./actions";

/** Dropdown that picks an export format, then a file path, for the given items. Also sends them to Zotero. */
export function ExportMenu({ ids, children, side = "bottom" }: { ids: ItemId[]; children: ReactNode; side?: "top" | "bottom" }) {
  const zoteroReady = useApp((s) => (s.settings?.zotero.userId ?? 0) > 0);
  return (
    <DM.Root>
      <DM.Trigger asChild>{children}</DM.Trigger>
      <DM.Portal>
        <DM.Content side={side} align="end" sideOffset={4} className={menuContent}>
          <DM.Label className={menuLabel}>Export as</DM.Label>
          {EXPORT_FORMATS.map((f) => (
            <DM.Item key={f.format} className={menuItem} onSelect={() => void exportItems(ids, f.format)}>
              {f.label}
              <span className="ml-auto pl-4 font-mono text-[11px] text-faint">.{f.ext}</span>
            </DM.Item>
          ))}
          <DM.Separator className={menuSeparator} />
          <DM.Item className={menuItem} disabled={!zoteroReady} onSelect={() => void sendToZotero(ids)}>
            <LibraryBig size={14} /> Send to Zotero
          </DM.Item>
          {!zoteroReady && <div className="max-w-56 px-2 pb-1.5 text-[11.5px] text-faint">Add your Zotero key in Settings &gt; Integrations.</div>}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

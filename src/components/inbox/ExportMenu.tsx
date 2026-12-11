import * as DM from "@radix-ui/react-dropdown-menu";
import type { ReactNode } from "react";
import type { ItemId } from "../../lib/types";
import { menuContent, menuItem, menuLabel } from "../layout/menu";
import { EXPORT_FORMATS, exportItems } from "./actions";

/** Dropdown that picks an export format, then a file path, for the given items. */
export function ExportMenu({ ids, children, side = "bottom" }: { ids: ItemId[]; children: ReactNode; side?: "top" | "bottom" }) {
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
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

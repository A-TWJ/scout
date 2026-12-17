import * as DM from "@radix-ui/react-dropdown-menu";
import { ExternalLink, LibraryBig, Send } from "lucide-react";
import { useApp } from "../../../lib/store";
import type { Item } from "../../../lib/types";
import { menuContent, menuItem, menuLabel } from "../../layout/menu";
import { Tip, cx } from "../../ui";
import { openLink, sendToZotero } from "../actions";

const btn = "flex h-7 w-7 items-center justify-center rounded-md transition-colors hover:bg-hover data-[state=open]:bg-hover";

/** Sends the item to Zotero; once it is there, shows that and offers to open it or send it again. */
export function ZoteroButton({ item }: { item: Item }) {
  const zotero = useApp((s) => s.settings?.zotero);
  const navigate = useApp((s) => s.navigate);
  const ready = (zotero?.userId ?? 0) > 0;

  if (!ready) {
    return (
      <Tip label="Send to Zotero: add your Zotero key in Settings first">
        <button
          aria-label="Set up Zotero"
          aria-disabled
          onClick={() => navigate({ name: "settings", tab: "integrations" })}
          className={cx(btn, "text-faint/70 hover:text-muted")}
        >
          <LibraryBig size={15} />
        </button>
      </Tip>
    );
  }

  if (!item.zoteroKey) {
    return (
      <Tip label="Send to Zotero">
        <button aria-label="Send to Zotero" onClick={() => void sendToZotero([item.id])} className={cx(btn, "text-muted hover:text-fg")}>
          <LibraryBig size={15} />
        </button>
      </Tip>
    );
  }

  const webUrl = zotero?.username ? `https://www.zotero.org/${encodeURIComponent(zotero.username)}/items/${item.zoteroKey}` : null;
  return (
    <DM.Root>
      <Tip label="In Zotero">
        <DM.Trigger aria-label="In Zotero" className={cx(btn, "text-good")}>
          <LibraryBig size={15} />
        </DM.Trigger>
      </Tip>
      <DM.Portal>
        <DM.Content align="end" sideOffset={4} className={menuContent}>
          <DM.Label className={menuLabel}>In Zotero</DM.Label>
          {webUrl && (
            <DM.Item className={menuItem} onSelect={() => void openLink(webUrl)}>
              <ExternalLink size={14} /> Open in Zotero web library
            </DM.Item>
          )}
          <DM.Item className={menuItem} onSelect={() => void sendToZotero([item.id], true)}>
            <Send size={14} /> Send again as a new item
          </DM.Item>
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

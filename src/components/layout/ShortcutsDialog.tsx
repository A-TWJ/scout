import type { ReactNode } from "react";
import { MOD } from "../../hooks/useHotkeys";
import { useUi } from "../../hooks/useUi";
import { Dialog, Kbd } from "../ui";

const GROUPS: { title: string; rows: { keys: ReactNode[]; does: string }[] }[] = [
  {
    title: "Moving around",
    rows: [
      { keys: ["J", "K"], does: "Next and previous item (the arrow keys work too)" },
      { keys: ["Space"], does: "Page down in the reader; with Shift, page up" },
      { keys: ["/"], does: "Search the items" },
      { keys: [MOD, "K"], does: "Commands, topics, and search of your items and notes" },
      { keys: [MOD, "F"], does: "Find words in the open document" },
      { keys: [MOD, ","], does: "Settings" },
      { keys: ["Esc"], does: "Back to the inbox, or clear the selection" },
      { keys: ["?"], does: "This list" },
    ],
  },
  {
    title: "The selected items",
    rows: [
      { keys: ["O"], does: "Open the document" },
      { keys: ["↵"], does: "Open the link in your browser" },
      { keys: ["A"], does: "Analyze" },
      { keys: ["S"], does: "Star or unstar" },
      { keys: ["U"], does: "Mark read or unread" },
      { keys: ["E"], does: "Archive (or unarchive) and move on" },
      { keys: ["Y"], does: "Useful: score items like this higher" },
      { keys: ["N"], does: "Not relevant: score items like this lower, archive and move on" },
      { keys: ["Del"], does: "Delete, after asking" },
      { keys: [MOD, "A"], does: "Select every item in the list" },
    ],
  },
  {
    title: "Scanning",
    rows: [{ keys: [MOD, "R"], does: "Scan the topic shown, or every topic" }],
  },
];

/** Every keyboard shortcut. Opened with "?" or from the command palette. */
export function ShortcutsDialog() {
  const open = useUi((s) => s.shortcutsOpen);
  const setOpen = useUi((s) => s.setShortcutsOpen);
  return (
    <Dialog open={open} onOpenChange={setOpen} width={520} title="Keyboard shortcuts" description="They work in the inbox while you are not typing in a field.">
      <div className="space-y-5">
        {GROUPS.map((g) => (
          <section key={g.title}>
            <h3 className="mb-1.5 text-[12px] font-medium text-muted">{g.title}</h3>
            <dl className="divide-y divide-border rounded-lg border border-border">
              {g.rows.map((r) => (
                <div key={r.does} className="flex items-center gap-4 px-3 py-1.5">
                  <dt className="flex w-24 shrink-0 gap-1">
                    {r.keys.map((k, i) => (
                      <Kbd key={i}>{k}</Kbd>
                    ))}
                  </dt>
                  <dd className="text-[12.5px] text-fg">{r.does}</dd>
                </div>
              ))}
            </dl>
          </section>
        ))}
        <p className="text-[12px] text-muted">Shift-click selects a range of items, {MOD}-click adds or removes one. Right-click an item, a topic or My papers for everything that can be done with it.</p>
      </div>
    </Dialog>
  );
}

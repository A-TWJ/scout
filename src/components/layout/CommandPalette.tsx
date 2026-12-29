import * as RDialog from "@radix-ui/react-dialog";
import { CheckCheck, Contrast, Copy, FileSearch, FileUp, HardDriveDownload, Highlighter, Inbox, Keyboard, LibraryBig, Network, Pause, Pencil, Play, Plus, RefreshCw, RotateCw, Search, Settings, SquareTerminal, StickyNote, Upload } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { MOD } from "../../hooks/useHotkeys";
import { focusSearch, useUi } from "../../hooks/useUi";
import { api } from "../../lib/api";
import { isPaperRef } from "../../lib/paperRef";
import { useApp } from "../../lib/store";
import type { Annotation, Item, NoteHit } from "../../lib/types";
import { canLeaveEditor, duplicateTopic, exploreCitations, markAllRead, pickPdf, runUnfinished, scanNow, sendStarredToZotero, setScansPaused, toggleTheme } from "../inbox/actions";
import { failedIn, unscoredIn } from "../inbox/UnfinishedNotice";
import { isFollowable } from "../inbox/reader/FollowMenu";
import { cx } from "../ui";

interface Command {
  id: string;
  group: string;
  label: string;
  hint?: string;
  /** What it belongs to, in plain letters by the label. */
  detail?: string;
  icon: ReactNode;
  keywords?: string;
  run: () => void;
}

function matches(cmd: Command, q: string): boolean {
  if (!q) return true;
  const hay = `${cmd.label} ${cmd.keywords ?? ""} ${cmd.group}`.toLowerCase();
  return q
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
    .every((w) => hay.includes(w));
}

/** Groups whose rows are answers to what was typed, not commands to pick among by it. */
const NOTES = "Your notes";
const ANSWERS = ["Search", NOTES];
/** Notes shown for a search. */
const MAX_NOTES = 8;

/** The part of a note or highlight that has the first of the words looked for. */
function snippet(a: Annotation, query: string): string {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const has = (s: string) => words.some((w) => s.toLowerCase().includes(w));
  const text = (has(a.comment) || !a.quote ? a.comment : a.quote).replace(/[*_`#>]+/g, "").replace(/\s+/g, " ").trim();
  const at = Math.min(...words.map((w) => text.toLowerCase().indexOf(w)).filter((i) => i >= 0), text.length);
  const from = at > 36 ? at - 24 : 0;
  return `${from > 0 ? "…" : ""}${text.slice(from, from + 110)}`;
}

export function CommandPalette() {
  const open = useUi((s) => s.paletteOpen);
  const setOpen = useUi((s) => s.setPaletteOpen);
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) {
      setQ("");
      setActive(0);
    }
  }, [open]);

  const commands = useCommands(q, open);
  const shown = useMemo(() => commands.filter((c) => ANSWERS.includes(c.group) || matches(c, q)), [commands, q]);

  useEffect(() => setActive(0), [q]);
  useEffect(() => {
    listRef.current?.querySelector(`[data-idx="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const run = (c: Command | undefined) => {
    if (!c) return;
    setOpen(false);
    c.run();
  };

  let lastGroup = "";
  return (
    <RDialog.Root open={open} onOpenChange={setOpen}>
      <RDialog.Portal>
        <RDialog.Overlay className="fixed inset-0 z-40 bg-black/30 animate-fade-in" />
        <RDialog.Content
          aria-describedby={undefined}
          className="fixed left-1/2 top-[14vh] z-50 w-[560px] max-w-[calc(100vw-48px)] -translate-x-1/2 overflow-hidden rounded-xl border border-border bg-elevated shadow-pop animate-scale-in focus:outline-none"
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") {
              e.preventDefault();
              setActive((a) => Math.min(shown.length - 1, a + 1));
            } else if (e.key === "ArrowUp") {
              e.preventDefault();
              setActive((a) => Math.max(0, a - 1));
            } else if (e.key === "Enter") {
              e.preventDefault();
              run(shown[active]);
            }
          }}
        >
          <RDialog.Title className="sr-only">Command palette</RDialog.Title>
          <div className="flex h-12 items-center gap-2.5 border-b border-border px-4">
            <Search size={16} className="text-faint" />
            <input
              autoFocus
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Type a command, a topic, or words to search your items and notes…"
              className="h-full flex-1 bg-transparent text-[14px] text-fg placeholder:text-faint focus:outline-none"
            />
          </div>
          <div ref={listRef} className="max-h-[360px] overflow-y-auto p-1.5">
            {shown.length === 0 && <div className="px-3 py-8 text-center text-[13px] text-faint">No matching commands</div>}
            {shown.map((c, i) => {
              const header = c.group !== lastGroup ? c.group : null;
              lastGroup = c.group;
              return (
                <div key={c.id}>
                  {header && <div className="px-2.5 pb-1 pt-2 text-[11px] font-medium text-faint">{header}</div>}
                  <button
                    data-idx={i}
                    onMouseMove={() => setActive(i)}
                    onClick={() => run(c)}
                    className={cx(
                      "flex h-9 w-full items-center gap-2.5 rounded-md px-2.5 text-left text-[13px]",
                      i === active ? "bg-hover text-fg" : "text-muted",
                    )}
                  >
                    <span className={cx("flex w-4 justify-center", i === active ? "text-fg" : "text-faint")}>{c.icon}</span>
                    <span className="min-w-0 flex-1 truncate">{c.label}</span>
                    {c.detail && <span className="max-w-[42%] shrink-0 truncate text-[11.5px] text-faint">{c.detail}</span>}
                    {c.hint && <span className="font-mono text-[11px] text-faint">{c.hint}</span>}
                  </button>
                </div>
              );
            })}
          </div>
          <div className="flex items-center gap-4 border-t border-border px-4 py-2 text-[11px] text-faint">
            <span>↑↓ to move</span>
            <span>↵ to run</span>
            <span>Esc to close</span>
          </div>
        </RDialog.Content>
      </RDialog.Portal>
    </RDialog.Root>
  );
}

function useCommands(q: string, open: boolean): Command[] {
  const topics = useApp((s) => s.topics);
  const library = useApp((s) => s.library);
  const selectedTopicId = useApp((s) => s.selectedTopicId);
  const zoteroReady = useApp((s) => (s.settings?.zotero.userId ?? 0) > 0);
  const paused = useApp((s) => !!s.scan?.paused);
  const selectedItem = useSelectedPaper(open);
  const notes = useNoteHits(q, open);
  // Counted for the place the command acts on (`here`), like the notice above its list.
  const unfinished = useApp((s) => failedIn(s.stats, s.selectedTopicId) + unscoredIn(s.stats, s.selectedTopicId));

  return useMemo(() => {
    const app = () => useApp.getState();
    const list: Command[] = [];
    const query = q.trim();
    if (query) {
      const search: Command[] = [
        {
          id: "search",
          group: "Search",
          label: `Search items for “${query}”`,
          icon: <Search size={14} />,
          run: () => {
            app().navigate({ name: "inbox" });
            app().setFilter({ search: query });
            requestAnimationFrame(focusSearch);
          },
        },
        {
          id: "find-paper",
          group: "Search",
          label: `Find paper “${query}” online`,
          icon: <FileSearch size={14} />,
          run: () => useUi.getState().setFindPaper(query),
        },
      ];
      // A DOI, arXiv id or link names one paper: looking it up comes first.
      list.push(...(isPaperRef(query) ? search.reverse() : search));
      // What the reader highlighted or noted with these words, on any document: opened there.
      for (const { annotation: a, title } of notes.slice(0, MAX_NOTES)) {
        list.push({
          id: `note-${a.id}`,
          group: NOTES,
          label: snippet(a, query),
          detail: title,
          hint: a.page != null ? `p. ${a.page}` : undefined,
          icon: a.kind === "note" ? <StickyNote size={14} /> : <Highlighter size={14} />,
          run: () => app().navigate({ name: "reader", itemId: a.itemId, page: a.page ?? undefined, note: a.id }),
        });
      }
    }
    // My papers is never scanned: with it selected, scanning means every topic. Everything
    // else that is about "here" counts it as a place like any topic.
    const current = topics.find((t) => t.id === selectedTopicId);
    const here = current ?? (library?.id === selectedTopicId ? library : undefined);
    list.push(
      {
        id: "scan",
        group: "Actions",
        label: current ? `Scan ${current.name} now` : "Scan all topics now",
        hint: `${MOD} R`,
        icon: <RefreshCw size={14} />,
        keywords: "refresh fetch update",
        run: () => void scanNow(current?.id ?? null),
      },
      ...(current
        ? [
            {
              id: "scan-all",
              group: "Actions",
              label: "Scan all topics now",
              icon: <RefreshCw size={14} />,
              keywords: "refresh fetch update",
              run: () => void scanNow(null),
            },
          ]
        : []),
      ...(zoteroReady
        ? [
            {
              id: "zotero-starred",
              group: "Actions",
              label: here ? `Send starred items of ${here.name} to Zotero` : "Send starred items to Zotero",
              icon: <LibraryBig size={14} />,
              keywords: "zotero library export citations",
              run: () => void sendStarredToZotero(here?.id ?? null),
            },
          ]
        : []),
      ...(unfinished > 0
        ? [
            {
              id: "run-unfinished",
              group: "Actions",
              label: `Run ${unfinished} unfinished item${unfinished === 1 ? "" : "s"} again${here ? ` in ${here.name}` : ""}`,
              icon: <RotateCw size={14} />,
              keywords: "retry failed triage analysis analyze error rerun unscored score",
              run: () => void runUnfinished(here?.id ?? null),
            },
          ]
        : []),
      ...(selectedItem
        ? [
            {
              id: "explore-citations",
              group: "Actions",
              label: `Explore citations of “${selectedItem.title.length > 60 ? `${selectedItem.title.slice(0, 60)}…` : selectedItem.title}”`,
              icon: <Network size={14} />,
              keywords: "citation graph references cited openalex",
              run: () => exploreCitations({ kind: "item", id: selectedItem.id }, selectedItem.topicId),
            },
          ]
        : []),
      ...(here
        ? [
            {
              id: "mark-read",
              group: "Actions",
              label: `Mark all read in ${here.name}`,
              icon: <CheckCheck size={14} />,
              keywords: "unread clear done",
              run: () => void markAllRead(here.id),
            },
          ]
        : []),
      ...(current
        ? [
            {
              id: "edit-topic",
              group: "Actions",
              label: `Edit ${current.name}`,
              icon: <Pencil size={14} />,
              keywords: "topic settings keywords sources schedule notifications change",
              run: () => void canLeaveEditor().then((ok) => ok && app().navigate({ name: "topic-editor", topicId: current.id })),
            },
            {
              id: "duplicate-topic",
              group: "Actions",
              label: `Duplicate ${current.name}`,
              icon: <Copy size={14} />,
              keywords: "topic copy clone",
              run: () => void duplicateTopic(current.id),
            },
          ]
        : []),
      {
        id: "find-paper-empty",
        group: "Actions",
        label: "Find a paper online",
        icon: <FileSearch size={14} />,
        keywords: "search doi arxiv openalex add",
        run: () => useUi.getState().setFindPaper(""),
      },
      {
        id: "open-pdf",
        group: "Actions",
        label: "Open PDFs…",
        icon: <FileUp size={14} />,
        keywords: "paper file local read add",
        run: () => void pickPdf(),
      },
      {
        id: "new-topic",
        group: "Actions",
        label: "New topic",
        icon: <Plus size={14} />,
        keywords: "create add",
        run: () => app().navigate({ name: "topic-editor", topicId: null }),
      },
      {
        id: "import-topic",
        group: "Actions",
        label: "Import topic…",
        icon: <Upload size={14} />,
        keywords: "json file shared add",
        run: () => useUi.getState().setImportTopicOpen(true),
      },
      {
        id: "pause-scans",
        group: "Actions",
        label: paused ? "Resume scheduled scans" : "Pause scheduled scans",
        icon: paused ? <Play size={14} /> : <Pause size={14} />,
        keywords: "schedule automatic stop background",
        run: () => void setScansPaused(!paused),
      },
      {
        id: "inbox",
        group: "Actions",
        label: "Go to all items",
        icon: <Inbox size={14} />,
        keywords: "inbox home",
        run: () => app().selectTopic(null),
      },
      ...(library
        ? [
            {
              id: "library",
              group: "Actions",
              label: `Go to ${library.name}`,
              icon: <span className="text-[13px] leading-none">{library.icon}</span>,
              keywords: "saved papers library reading list",
              run: () => app().selectTopic(library.id),
            },
          ]
        : []),
      {
        id: "settings",
        group: "Actions",
        label: "Open settings",
        hint: `${MOD} ,`,
        icon: <Settings size={14} />,
        keywords: "preferences options",
        run: () => app().navigate({ name: "settings" }),
      },
      {
        id: "backup",
        group: "Actions",
        label: "Back up or restore Scout…",
        icon: <HardDriveDownload size={14} />,
        keywords: "backup export data move computer zip",
        run: () => app().navigate({ name: "settings", tab: "general" }),
      },
      {
        id: "shortcuts",
        group: "Actions",
        label: "Keyboard shortcuts",
        hint: "?",
        icon: <Keyboard size={14} />,
        keywords: "keys help hotkeys",
        run: () => useUi.getState().setShortcutsOpen(true),
      },
      {
        id: "theme",
        group: "Actions",
        label: "Toggle light / dark theme",
        icon: <Contrast size={14} />,
        keywords: "appearance mode",
        run: () => void toggleTheme(),
      },
      {
        id: "activity",
        group: "Actions",
        label: "Toggle activity log",
        icon: <SquareTerminal size={14} />,
        keywords: "logs console",
        run: () => {
          const ui = useUi.getState();
          ui.setLogOpen(!ui.logOpen);
        },
      },
    );
    for (const t of topics) {
      list.push({
        id: `topic-${t.id}`,
        group: "Topics",
        label: t.name,
        keywords: t.keywords.join(" "),
        icon: <span className="text-[13px] leading-none">{t.icon || "•"}</span>,
        run: () => app().selectTopic(t.id),
      });
    }
    return list;
  }, [q, topics, library, selectedTopicId, zoteroReady, selectedItem, unfinished, paused, notes]);
}

/** The reader's highlights and notes that have the words typed, a moment after the last key. */
function useNoteHits(q: string, open: boolean): NoteHit[] {
  const [hits, setHits] = useState<NoteHit[]>([]);
  useEffect(() => {
    const query = q.trim();
    if (!open || query.length < 2) return setHits([]);
    let live = true;
    const wait = window.setTimeout(() => void api.searchNotes(query).then((list) => live && setHits(list), () => {}), 150);
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
  }, [q, open]);
  return hits;
}

/** The item selected in the inbox while the palette is open, when it is a paper. */
function useSelectedPaper(open: boolean): Item | null {
  const id = useApp((s) => (s.route.name === "inbox" ? s.selectedItemId : null));
  const [item, setItem] = useState<Item | null>(null);
  useEffect(() => {
    setItem(null);
    if (!open || id == null) return;
    let live = true;
    api
      .getItem(id)
      .then((it) => live && setItem(isFollowable(it) ? it : null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [open, id]);
  return item;
}

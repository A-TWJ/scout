import * as CM from "@radix-ui/react-context-menu";
import * as DM from "@radix-ui/react-dropdown-menu";
import { CheckCheck, CircleDot, FileSearch, FileUp, Flame, Inbox, Plus, RefreshCw, Search, Settings, Star, Upload } from "lucide-react";
import { useMemo, type ReactNode } from "react";
import { MOD } from "../../hooks/useHotkeys";
import { useUi } from "../../hooks/useUi";
import { useApp } from "../../lib/store";
import type { ItemView } from "../../lib/types";
import { markAllRead, pickPdf, scanNow } from "../inbox/actions";
import { Kbd, Spinner, Tip, cx } from "../ui";
import { Logo } from "./Logo";
import { menuContent, menuItem, menuSeparator } from "./menu";
import { TopicRow } from "./TopicRow";

const SMART_VIEWS: { view: ItemView; label: string; icon: ReactNode; count: "total" | "unread" | "starred" | "mustRead" }[] = [
  { view: "all", label: "All items", icon: <Inbox size={15} />, count: "total" },
  { view: "unread", label: "Unread", icon: <CircleDot size={15} />, count: "unread" },
  { view: "starred", label: "Starred", icon: <Star size={15} />, count: "starred" },
  { view: "must-read", label: "Must-read", icon: <Flame size={15} />, count: "mustRead" },
];

export function Sidebar() {
  const topics = useApp((s) => s.topics);
  const stats = useApp((s) => s.stats);
  const route = useApp((s) => s.route);
  const selectedTopicId = useApp((s) => s.selectedTopicId);
  const view = useApp((s) => s.filter.view);
  const scan = useApp((s) => s.scan);
  const navigate = useApp((s) => s.navigate);
  const selectTopic = useApp((s) => s.selectTopic);
  const setFilter = useApp((s) => s.setFilter);
  const setPaletteOpen = useUi((s) => s.setPaletteOpen);
  const setFindPaper = useUi((s) => s.setFindPaper);
  const library = useApp((s) => s.library);

  const totals = useMemo(
    () =>
      stats.reduce(
        (a, s) => ({ total: a.total + s.total, unread: a.unread + s.unread, starred: a.starred + s.starred, mustRead: a.mustRead + s.mustRead }),
        { total: 0, unread: 0, starred: 0, mustRead: 0 },
      ),
    [stats],
  );
  const unreadByTopic = useMemo(() => new Map(stats.map((s) => [s.topicId, s.unread])), [stats]);
  const inInbox = route.name === "inbox";
  const scanning = !!scan?.running;
  const inLibrary = inInbox && library != null && selectedTopicId === library.id;
  const libraryUnread = library ? (unreadByTopic.get(library.id) ?? 0) : 0;

  return (
    <aside className="flex h-full min-w-0 flex-col bg-bg">
      <div className="flex h-11 shrink-0 items-center gap-2 px-3" data-tauri-drag-region>
        <Logo size={20} />
        <span className="text-[14px] font-semibold tracking-[-0.01em] text-fg">Scout</span>
        <div className="flex-1" />
        {topics.length > 0 && (
          <Tip label={<span>Scan all topics <Kbd>{MOD}</Kbd> <Kbd>R</Kbd></span>}>
            <button
              aria-label="Scan all topics"
              onClick={() => void scanNow(null)}
              className="flex h-6 w-6 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg"
            >
              {scanning ? <Spinner className="h-3.5 w-3.5" /> : <RefreshCw size={14} />}
            </button>
          </Tip>
        )}
      </div>

      <div className="px-2 pb-2">
        <button
          onClick={() => setPaletteOpen(true)}
          className="flex h-7 w-full items-center gap-2 rounded-md border border-border bg-surface px-2 text-[12.5px] text-faint shadow-card transition-colors hover:border-border-strong hover:text-muted"
        >
          <Search size={13} />
          <span className="flex-1 text-left">Search or jump to…</span>
          <Kbd>{MOD} K</Kbd>
        </button>
      </div>

      <nav className="space-y-px px-2">
        {SMART_VIEWS.map((v) => {
          const active = inInbox && selectedTopicId == null && view === v.view;
          const n = totals[v.count];
          return (
            <button
              key={v.view}
              onClick={() => {
                selectTopic(null);
                setFilter({ view: v.view });
              }}
              className={cx(
                "flex h-7 w-full items-center gap-2 rounded-md px-2 text-[13px] transition-colors",
                active ? "bg-hover font-medium text-fg" : "text-muted hover:bg-hover/60 hover:text-fg",
              )}
            >
              <span className={cx("shrink-0", active ? "text-fg" : "text-faint")}>{v.icon}</span>
              <span className="flex-1 text-left">{v.label}</span>
              {n > 0 && <span className="font-mono text-[11px] tabular-nums text-faint">{n > 9999 ? "9999+" : n}</span>}
            </button>
          );
        })}
      </nav>

      {library && (
        <div className="mt-3 px-2">
          <CM.Root>
            <CM.Trigger asChild>
              <div
                className={cx(
                  "flex h-7 items-center rounded-md pr-1 text-[13px] transition-colors",
                  inLibrary ? "bg-hover font-medium text-fg" : "text-muted hover:bg-hover/60 hover:text-fg",
                )}
              >
                <button onClick={() => selectTopic(library.id)} className="flex h-full min-w-0 flex-1 items-center gap-2 rounded-md pl-2 text-left">
                  <span className="flex h-4 w-4 shrink-0 items-center justify-center text-[13px] leading-none">{library.icon}</span>
                  <span className="flex-1 truncate">{library.name}</span>
                  {libraryUnread > 0 && <span className="pr-1 font-mono text-[11px] font-normal tabular-nums text-faint">{libraryUnread > 999 ? "999+" : libraryUnread}</span>}
                </button>
                <Tip label="Find a paper or open a PDF">
                  <button
                    aria-label="Find a paper"
                    onClick={() => setFindPaper("", library.id)}
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded text-faint transition-colors hover:bg-hover hover:text-fg"
                  >
                    <FileSearch size={13} />
                  </button>
                </Tip>
              </div>
            </CM.Trigger>
            <CM.Portal>
              <CM.Content className={menuContent}>
                <CM.Item className={menuItem} onSelect={() => setFindPaper("", library.id)}>
                  <FileSearch size={14} /> Find a paper…
                </CM.Item>
                <CM.Item className={menuItem} onSelect={() => void pickPdf()}>
                  <FileUp size={14} /> Open PDFs…
                </CM.Item>
                <CM.Item className={menuItem} disabled={libraryUnread === 0} onSelect={() => void markAllRead(library.id)}>
                  <CheckCheck size={14} /> Mark all read
                </CM.Item>
                <CM.Separator className={menuSeparator} />
                <CM.Item className={menuItem} onSelect={() => navigate({ name: "settings", tab: "general" })}>
                  <Settings size={14} /> My papers settings
                </CM.Item>
              </CM.Content>
            </CM.Portal>
          </CM.Root>
        </div>
      )}

      <div className="mt-4 flex items-center justify-between px-4 pb-1">
        <span className="text-[11.5px] font-medium text-faint">Topics</span>
        <DM.Root>
          <Tip label="New topic, or import one">
            <DM.Trigger
              aria-label="Add a topic"
              className="flex h-5 w-5 items-center justify-center rounded text-faint transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover data-[state=open]:text-fg"
            >
              <Plus size={14} />
            </DM.Trigger>
          </Tip>
          <DM.Portal>
            <DM.Content align="start" sideOffset={4} className={menuContent}>
              <DM.Item className={menuItem} onSelect={() => navigate({ name: "topic-editor", topicId: null })}>
                <Plus size={14} /> New topic
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => useUi.getState().setImportTopicOpen(true)}>
                <Upload size={14} /> Import topic…
              </DM.Item>
            </DM.Content>
          </DM.Portal>
        </DM.Root>
      </div>

      <div className="min-h-0 flex-1 space-y-px overflow-y-auto px-2 pb-2">
        {topics.map((t) => (
          <TopicRow
            key={t.id}
            topic={t}
            unread={unreadByTopic.get(t.id) ?? 0}
            active={(inInbox || route.name === "topic-editor") && selectedTopicId === t.id}
            scanning={scanning && scan?.topicId === t.id}
          />
        ))}
        {topics.length === 0 && (
          <button
            onClick={() => navigate({ name: "topic-editor", topicId: null })}
            className="mt-1 w-full rounded-md border border-dashed border-border px-3 py-3 text-left text-[12.5px] text-muted transition-colors hover:border-border-strong hover:text-fg"
          >
            <span className="font-medium text-fg">Create your first topic</span>
            <span className="mt-0.5 block text-faint">Describe what to watch and Scout will find the sources.</span>
          </button>
        )}
      </div>

      <div className="shrink-0 border-t border-border p-2">
        <button
          onClick={() => navigate({ name: "topic-editor", topicId: null })}
          className="flex h-7 w-full items-center gap-2 rounded-md px-2 text-[13px] text-muted transition-colors hover:bg-hover hover:text-fg"
        >
          <Plus size={15} className="text-faint" /> New topic
        </button>
        <button
          onClick={() => navigate({ name: "settings" })}
          className={cx(
            "flex h-7 w-full items-center gap-2 rounded-md px-2 text-[13px] transition-colors",
            route.name === "settings" ? "bg-hover font-medium text-fg" : "text-muted hover:bg-hover hover:text-fg",
          )}
        >
          <Settings size={15} className="text-faint" />
          <span className="flex-1 text-left">Settings</span>
          <span className="font-mono text-[10.5px] text-faint">{MOD},</span>
        </button>
      </div>
    </aside>
  );
}

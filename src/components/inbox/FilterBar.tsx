import * as DM from "@radix-ui/react-dropdown-menu";
import * as Popover from "@radix-ui/react-popover";
import { ArrowDownWideNarrow, Check, CheckCheck, ChevronDown, Copy, Download, FileSearch, FileUp, LibraryBig, Pencil, RefreshCw, Search, Settings, SlidersHorizontal, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { SEARCH_INPUT_ID, useUi } from "../../hooks/useUi";
import { isPaperRef } from "../../lib/paperRef";
import { placeOf, useApp } from "../../lib/store";
import type { ItemSort, ItemView, Topic } from "../../lib/types";
import { menuContent, menuItem, menuLabel, menuSeparator, popoverContent } from "../layout/menu";
import { Spinner, Tip, cx } from "../ui";
import { duplicateTopic, exportTopic, markAllRead, pickPdf, scanNow, sendStarredToZotero } from "./actions";
import { failedIn, unscoredIn } from "./UnfinishedNotice";

export const VIEW_TABS: { view: ItemView; label: string }[] = [
  { view: "all", label: "All" },
  { view: "unread", label: "Unread" },
  { view: "starred", label: "Starred" },
  { view: "must-read", label: "Must-read" },
  { view: "analyzed", label: "Analyzed" },
  { view: "not-analyzed", label: "Not analyzed" },
  { view: "liked", label: "Useful" },
  { view: "disliked", label: "Not relevant" },
  { view: "archived", label: "Archived" },
];

const UNFINISHED_TAB: { view: ItemView; label: string } = { view: "unfinished", label: "Unfinished" };

const SORTS: { sort: ItemSort; label: string }[] = [
  { sort: "published", label: "Newest published" },
  { sort: "fetched", label: "Recently found" },
  { sort: "value", label: "Highest value" },
  { sort: "risk", label: "Lowest risk" },
];

const iconBtn =
  "relative flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg data-[state=open]:bg-hover data-[state=open]:text-fg";

export function FilterBar({ count }: { count: number }) {
  const topicId = useApp((s) => s.selectedTopicId);
  const topic = useApp((s) => placeOf(s, topicId));
  const hasTopics = useApp((s) => s.topics.length > 0);
  const filter = useApp((s) => s.filter);
  const setFilter = useApp((s) => s.setFilter);
  const scan = useApp((s) => s.scan);
  const zoteroReady = useApp((s) => (s.settings?.zotero.userId ?? 0) > 0);
  // The Unfinished tab is only there while something is (or while it is being looked at),
  // right after All so it is never scrolled out of sight.
  const anyUnfinished = useApp((s) => failedIn(s.stats, topicId) + unscoredIn(s.stats, topicId) > 0);
  const tabs = anyUnfinished || filter.view === "unfinished" ? [VIEW_TABS[0], UNFINISHED_TAB, ...VIEW_TABS.slice(1)] : VIEW_TABS;
  const title = topic ? topic.name : tabs.find((v) => v.view === filter.view && v.view !== "all")?.label ?? "All items";
  const scanningThis = !!scan?.running && (topicId == null || scan.topicId === topicId);
  // A view chosen elsewhere (the sidebar, a notice) may be scrolled out of the strip.
  const activeTab = useRef<HTMLButtonElement>(null);
  // In braces: newer browser engines return a promise from scrollIntoView, and an effect must
  // return nothing or its cleanup.
  useEffect(() => {
    void activeTab.current?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [filter.view]);

  return (
    <div className="shrink-0 border-b border-border">
      <div className="flex h-11 items-center gap-1 pl-4 pr-2" data-tauri-drag-region>
        {topic ? (
          <PlaceMenu place={topic} />
        ) : (
          <h1 className="min-w-0 truncate text-[14px] font-semibold tracking-[-0.01em] text-fg">{title}</h1>
        )}
        <span className="ml-1.5 font-mono text-[11.5px] tabular-nums text-faint">{count}</span>
        <div className="flex-1" />
        {topic?.kind === "library" || !hasTopics ? (
          // Nothing to scan here: papers arrive when the reader finds or opens one.
          <Tip label="Find a paper or open a PDF">
            <button aria-label="Find a paper" className={iconBtn} onClick={() => useUi.getState().setFindPaper("")}>
              <FileSearch size={15} />
            </button>
          </Tip>
        ) : (
          <Tip label={topic ? `Scan ${topic.name}` : "Scan all topics"}>
            <button aria-label="Scan now" className={iconBtn} onClick={() => void scanNow(topicId)}>
              {scanningThis ? <Spinner className="h-3.5 w-3.5" /> : <RefreshCw size={14} />}
            </button>
          </Tip>
        )}
        <Tip label="Mark all read">
          <button aria-label="Mark all read" className={iconBtn} onClick={() => void markAllRead(topicId)}>
            <CheckCheck size={15} />
          </button>
        </Tip>
        {zoteroReady && filter.view === "starred" && (
          <Tip label="Send starred items not yet in Zotero">
            <button aria-label="Send starred to Zotero" className={iconBtn} onClick={() => void sendStarredToZotero(topicId)}>
              <LibraryBig size={15} />
            </button>
          </Tip>
        )}
        <SortMenu sort={filter.sort} onChange={(sort) => setFilter({ sort })} />
        <ScoreFilter />
      </div>
      <div className="px-3 pb-2">
        <SearchBox results={count} />
      </div>
      <div className="flex gap-0.5 overflow-x-auto px-3 pr-6 [scrollbar-width:none] [mask-image:linear-gradient(to_right,black_calc(100%-28px),transparent)]" role="tablist">
        {tabs.map((t) => {
          const active = filter.view === t.view;
          return (
            <button
              key={t.view}
              role="tab"
              aria-selected={active}
              ref={active ? activeTab : undefined}
              onClick={() => setFilter({ view: t.view })}
              className={cx(
                "relative h-8 shrink-0 px-2 text-[12.5px] transition-colors",
                active ? "font-medium text-fg" : "text-muted hover:text-fg",
              )}
            >
              {t.label}
              {active && <span className="absolute inset-x-2 -bottom-px h-[1.5px] rounded-full bg-fg" />}
            </button>
          );
        })}
      </div>
    </div>
  );
}

/** The name of the topic (or My papers) being shown, as a button: what can be done with the
 *  place itself is one click away, the topic's settings first. */
function PlaceMenu({ place }: { place: Topic }) {
  const navigate = useApp((s) => s.navigate);
  const library = place.kind === "library";
  return (
    <DM.Root>
      <DM.Trigger
        title={library ? "My papers: find a paper, settings" : "Edit this topic, scan, duplicate, export"}
        className="-ml-1.5 flex h-7 min-w-0 items-center gap-1 rounded-md pl-1.5 pr-1 text-left transition-colors hover:bg-hover data-[state=open]:bg-hover"
      >
        {place.icon && <span className="mr-0.5 text-[15px] leading-none">{place.icon}</span>}
        <h1 className="min-w-0 truncate text-[14px] font-semibold tracking-[-0.01em] text-fg">{place.name}</h1>
        <ChevronDown size={13} className="shrink-0 text-faint" />
      </DM.Trigger>
      <DM.Portal>
        <DM.Content align="start" sideOffset={4} className={menuContent}>
          {library ? (
            <>
              <DM.Item className={menuItem} onSelect={() => useUi.getState().setFindPaper("", place.id)}>
                <FileSearch size={14} /> Find a paper…
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void pickPdf()}>
                <FileUp size={14} /> Open PDFs…
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void markAllRead(place.id)}>
                <CheckCheck size={14} /> Mark all read
              </DM.Item>
              <DM.Separator className={menuSeparator} />
              <DM.Item className={menuItem} onSelect={() => navigate({ name: "settings", tab: "general" })}>
                <Settings size={14} /> My papers settings
              </DM.Item>
            </>
          ) : (
            <>
              <DM.Item className={menuItem} onSelect={() => navigate({ name: "topic-editor", topicId: place.id })}>
                <Pencil size={14} /> Edit topic
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void scanNow(place.id)}>
                <RefreshCw size={14} /> Scan now
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void markAllRead(place.id)}>
                <CheckCheck size={14} /> Mark all read
              </DM.Item>
              <DM.Separator className={menuSeparator} />
              <DM.Item className={menuItem} onSelect={() => void duplicateTopic(place.id)}>
                <Copy size={14} /> Duplicate topic
              </DM.Item>
              <DM.Item className={menuItem} onSelect={() => void exportTopic(place.id)}>
                <Download size={14} /> Export topic
              </DM.Item>
            </>
          )}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

function SearchBox({ results }: { results: number }) {
  const search = useApp((s) => s.filter.search ?? "");
  const setFilter = useApp((s) => s.setFilter);
  const [text, setText] = useState(search);
  const timer = useRef<number | undefined>(undefined);

  // Follow changes made elsewhere (command palette, topic switch).
  useEffect(() => setText(search), [search]);
  useEffect(() => () => window.clearTimeout(timer.current), []);

  const update = (v: string) => {
    setText(v);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setFilter({ search: v.trim() || null }), 220);
  };
  // The list shows what Scout already has; "Find online" looks the same text up on OpenAlex.
  // Enter does that only when it is clearly what is meant: a DOI, an id or a link, or words
  // that found nothing here. Otherwise Enter would send every filter typed out of habit.
  const findOnline = () => text.trim() && useUi.getState().setFindPaper(text.trim());
  const onEnter = !!text.trim() && (isPaperRef(text.trim()) || (results === 0 && text.trim() === search));

  return (
    <div className="relative">
      <Search size={13} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
      <input
        id={SEARCH_INPUT_ID}
        value={text}
        onChange={(e) => update(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            if (text) update("");
            else e.currentTarget.blur();
          } else if (e.key === "Enter" && !e.nativeEvent.isComposing && onEnter) {
            findOnline();
          }
        }}
        placeholder="Search, or paste a DOI or link"
        className={cx(
          "h-7 w-full rounded-md border border-border bg-surface pl-7 text-[12.5px] text-fg placeholder:text-faint transition-colors hover:border-border-strong focus:border-border-strong focus:outline-none focus:ring-2 focus:ring-fg/5",
          text ? (onEnter ? "pr-[118px]" : "pr-[104px]") : "pr-12",
        )}
      />
      {text ? (
        <div className="absolute right-1.5 top-1/2 flex -translate-y-1/2 items-center gap-0.5">
          <Tip label="Look it up on OpenAlex">
            <button
              onClick={findOnline}
              className="flex h-5 items-center gap-1 rounded px-1.5 text-[11px] text-muted transition-colors hover:bg-hover hover:text-fg"
            >
              Find online {onEnter && <span className="font-mono text-[10.5px] text-faint">↵</span>}
            </button>
          </Tip>
          <button
            aria-label="Clear search"
            onClick={() => update("")}
            className="flex h-5 w-5 items-center justify-center rounded text-faint hover:bg-hover hover:text-fg"
          >
            <X size={12} />
          </button>
        </div>
      ) : (
        <span className="pointer-events-none absolute right-2 top-1/2 -translate-y-1/2 rounded border border-border px-1 font-mono text-[10.5px] text-faint">/</span>
      )}
    </div>
  );
}

function SortMenu({ sort, onChange }: { sort: ItemSort; onChange: (s: ItemSort) => void }) {
  return (
    <DM.Root>
      <Tip label="Sort">
        <DM.Trigger aria-label="Sort" className={iconBtn}>
          <ArrowDownWideNarrow size={15} />
        </DM.Trigger>
      </Tip>
      <DM.Portal>
        <DM.Content align="end" sideOffset={4} className={menuContent}>
          <DM.Label className={menuLabel}>Sort by</DM.Label>
          {SORTS.map((s) => (
            <DM.Item key={s.sort} className={menuItem} onSelect={() => onChange(s.sort)}>
              <span className="flex w-3.5 justify-center">{sort === s.sort && <Check size={13} />}</span>
              {s.label}
            </DM.Item>
          ))}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

function ScoreFilter() {
  const minValue = useApp((s) => s.filter.minValue ?? null);
  const maxRisk = useApp((s) => s.filter.maxRisk ?? null);
  const setFilter = useApp((s) => s.setFilter);
  const active = minValue != null || maxRisk != null;

  return (
    <Popover.Root>
      <Tip label="Filter by score">
        <Popover.Trigger aria-label="Filter by score" className={iconBtn}>
          <SlidersHorizontal size={14} />
          {active && <span className="absolute right-1 top-1 h-1.5 w-1.5 rounded-full bg-fg" />}
        </Popover.Trigger>
      </Tip>
      <Popover.Portal>
        <Popover.Content align="end" sideOffset={4} className={cx(popoverContent, "w-64")}>
          <RangeRow
            label="Minimum value"
            value={minValue ?? 0}
            display={minValue == null ? "Any" : `≥ ${minValue}`}
            onChange={(v) => setFilter({ minValue: v <= 0 ? null : v })}
          />
          <RangeRow
            label="Maximum risk"
            value={maxRisk ?? 100}
            display={maxRisk == null ? "Any" : `≤ ${maxRisk}`}
            onChange={(v) => setFilter({ maxRisk: v >= 100 ? null : v })}
          />
          {active && (
            <button
              onClick={() => setFilter({ minValue: null, maxRisk: null })}
              className="mt-2 h-6 w-full rounded-md text-[12px] text-muted transition-colors hover:bg-hover hover:text-fg"
            >
              Reset
            </button>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function RangeRow({ label, value, display, onChange }: { label: string; value: number; display: string; onChange: (v: number) => void }) {
  const [local, setLocal] = useState(value);
  useEffect(() => setLocal(value), [value]);
  return (
    <label className="block py-1.5">
      <div className="mb-1.5 flex items-center justify-between text-[12.5px]">
        <span className="text-fg">{label}</span>
        <span className="font-mono text-[11.5px] tabular-nums text-muted">{local === value ? display : local}</span>
      </div>
      <input
        type="range"
        min={0}
        max={100}
        step={5}
        value={local}
        onChange={(e) => setLocal(Number(e.target.value))}
        onPointerUp={() => onChange(local)}
        onKeyUp={() => onChange(local)}
        className="w-full accent-[var(--color-fg)]"
      />
    </label>
  );
}

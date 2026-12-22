import * as DM from "@radix-ui/react-dropdown-menu";
import { ChevronDown, ExternalLink, Inbox, MoreHorizontal, Plus, Quote, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useUi } from "../../hooks/useUi";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Paper, Topic } from "../../lib/types";
import { RadarSweep } from "../forms/brand";
import { Note } from "../forms/layout";
import { menuContent, menuItem, menuLabel, menuSeparator } from "../layout/menu";
import { Button, Dialog, EmptyState, Input, ScorePill } from "../ui";
import { addPaper, followSource, openLink, showItem } from "./actions";

/** Looks a paper up on OpenAlex by DOI, arXiv id, link or title words, and adds it to a topic. */
export function FindPaperDialog() {
  const initial = useUi((s) => s.findPaper);
  const setFindPaper = useUi((s) => s.setFindPaper);
  const open = initial !== null;
  const [query, setQuery] = useState("");
  const [searched, setSearched] = useState("");
  const [papers, setPapers] = useState<Paper[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const run = useRef(0);

  const search = async (q: string) => {
    const text = q.trim();
    if (!text) return;
    const n = ++run.current;
    setSearched(text);
    setLoading(true);
    setError(null);
    setPapers(null);
    try {
      const found = await api.searchPapers(text);
      if (n === run.current) setPapers(found);
    } catch (e) {
      if (n === run.current) setError(errMsg(e));
    } finally {
      if (n === run.current) setLoading(false);
    }
  };

  useEffect(() => {
    if (initial === null) return;
    setQuery(initial);
    setPapers(null);
    setError(null);
    if (initial.trim()) void search(initial);
    else {
      run.current++;
      setLoading(false);
    }
  }, [initial]);

  const close = () => setFindPaper(null);
  const rateLimited = !!error && /HTTP 429|rate limit|budget/i.test(error);

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && close()}
      width={720}
      title="Find a paper"
      description="Search OpenAlex and add a paper to one of your topics."
    >
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          void search(query);
        }}
      >
        <Input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="DOI, arXiv id, link or title words"
          aria-label="Paper to find"
          className="flex-1"
        />
        <Button type="submit" variant="primary" icon={<Search size={13} />} loading={loading} disabled={!query.trim()}>
          Search
        </Button>
      </form>

      <div className="mt-3">
        {loading && (
          <div className="flex flex-col items-center py-12 text-center">
            <RadarSweep size={72} />
            <div className="mt-4 text-[12.5px] text-muted">Asking OpenAlex…</div>
          </div>
        )}
        {error && (
          <Note tone="bad">
            <div className="selectable break-words">{error}</div>
            <div className="mt-2 flex gap-2">
              <Button size="sm" variant="outline" onClick={() => void search(searched)}>
                Try again
              </Button>
              {rateLimited && (
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => {
                    close();
                    useApp.getState().navigate({ name: "settings", tab: "general" });
                  }}
                >
                  Add an OpenAlex key
                </Button>
              )}
            </div>
          </Note>
        )}
        {papers && papers.length === 0 && (
          <div className="py-10">
            <EmptyState title="No paper found">
              OpenAlex has nothing matching “{searched}”. Try the DOI or a few distinctive words from the title.
            </EmptyState>
          </div>
        )}
        {papers && papers.length > 0 && (
          <ul className="-mx-1 divide-y divide-border">
            {papers.map((p) => (
              <PaperRow key={p.externalId} paper={p} onAdded={close} />
            ))}
          </ul>
        )}
      </div>
    </Dialog>
  );
}

function PaperRow({ paper, onAdded }: { paper: Paper; onAdded: () => void }) {
  const topics = useApp((s) => s.topics);
  const year = paper.year ?? paper.published?.slice(0, 4);
  const meta = [paper.authors, paper.venue, year].filter(Boolean).join(", ");
  return (
    <li className="px-1 py-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="text-[13px] font-medium leading-snug text-fg selectable">{paper.title}</div>
          {meta && <div className="mt-0.5 truncate text-[12px] text-muted">{meta}</div>}
          {paper.abstract && <p className="mt-1 line-clamp-2 text-[12px] leading-relaxed text-faint selectable">{paper.abstract}</p>}
          <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-faint">
            {paper.citedByCount > 0 && <span>{paper.citedByCount.toLocaleString()} citations</span>}
            {paper.inInbox.map((r) => {
              const t = topics.find((x) => x.id === r.topicId);
              return (
                <button
                  key={r.itemId}
                  onClick={() => {
                    showItem(r.topicId, r.itemId);
                    onAdded();
                  }}
                  className="inline-flex items-center gap-1.5 rounded px-1 text-muted hover:bg-hover hover:text-fg"
                  title="Open in the inbox"
                >
                  <Inbox size={12} /> In {t ? `${t.icon ? `${t.icon} ` : ""}${t.name}` : "your inbox"}
                  {r.value != null && <ScorePill score={r.value} kind="value" />}
                </button>
              );
            })}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <AddButton paper={paper} topics={topics} onAdded={onAdded} />
          <MoreMenu paper={paper} topics={topics} />
        </div>
      </div>
    </li>
  );
}

/** "Add to <topic>" when there is one topic left to add to, else a menu of topics. */
function AddButton({ paper, topics, onAdded }: { paper: Paper; topics: Topic[]; onAdded: () => void }) {
  const selected = useApp((s) => s.selectedTopicId);
  const [busy, setBusy] = useState(false);
  const free = topics.filter((t) => !paper.inInbox.some((r) => r.topicId === t.id));
  if (free.length === 0) return null;

  const add = async (t: Topic) => {
    setBusy(true);
    const ok = await addPaper(t.id, paper);
    setBusy(false);
    if (ok) onAdded();
  };

  if (free.length === 1) {
    return (
      <Button size="sm" variant="outline" icon={<Plus size={13} />} loading={busy} onClick={() => void add(free[0])}>
        Add to {free[0].name}
      </Button>
    );
  }
  const ordered = [...free].sort((a, b) => Number(b.id === selected) - Number(a.id === selected));
  return (
    <DM.Root>
      <DM.Trigger asChild>
        <Button size="sm" variant="outline" icon={<Plus size={13} />} loading={busy}>
          Add to topic <ChevronDown size={12} />
        </Button>
      </DM.Trigger>
      <DM.Portal>
        <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[300px]`}>
          {ordered.map((t) => (
            <DM.Item key={t.id} className={menuItem} onSelect={() => void add(t)}>
              <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
              <span className="truncate">{t.name}</span>
            </DM.Item>
          ))}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

function MoreMenu({ paper, topics }: { paper: Paper; topics: Topic[] }) {
  const workId = paper.openalexId;
  if (!paper.url && !(workId && topics.length > 0)) return null;
  return (
    <DM.Root>
      <DM.Trigger asChild>
        <Button size="icon" variant="ghost" aria-label="More actions">
          <MoreHorizontal size={15} />
        </Button>
      </DM.Trigger>
      <DM.Portal>
        <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[320px]`}>
          {paper.url && (
            <DM.Item className={menuItem} onSelect={() => void openLink(paper.url)}>
              <ExternalLink size={13} /> Open link
            </DM.Item>
          )}
          {workId && topics.length > 0 && (
            <>
              {paper.url && <DM.Separator className={menuSeparator} />}
              <DM.Label className={menuLabel}>Follow new citations in</DM.Label>
              {topics.map((t) => (
                <DM.Item key={t.id} className={menuItem} onSelect={() => void followSource(t.id, "citations", workId, paper.title)}>
                  <Quote size={13} />
                  <span className="truncate">{t.name}</span>
                </DM.Item>
              ))}
            </>
          )}
        </DM.Content>
      </DM.Portal>
    </DM.Root>
  );
}

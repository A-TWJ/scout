import * as DM from "@radix-ui/react-dropdown-menu";
import { Check, ChevronDown, ExternalLink, FilePlus2, FileText, FileUp, Inbox, MoreHorizontal, Network, Plus, Quote, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useUi } from "../../hooks/useUi";
import { api, errMsg, isRateLimited } from "../../lib/api";
import { placeLabel, useApp, usePlaces } from "../../lib/store";
import type { Paper, Topic } from "../../lib/types";
import { RadarSweep } from "../forms/brand";
import { Note } from "../forms/layout";
import { menuContent, menuItem, menuLabel, menuSeparator } from "../layout/menu";
import { Button, Dialog, EmptyState, Input, ScorePill } from "../ui";
import { addPaper, addTo, canLeaveEditor, exploreCitations, followSource, openLink, pickPdf, showItem } from "./actions";

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;

/** Settings → General, where the OpenAlex key goes. */
const openKeySettings = () => useApp.getState().navigate({ name: "settings", tab: "general" });

/** Looks a paper up on OpenAlex by DOI, arXiv id, link or title words, or reads a PDF from
 *  the user's computer, and adds it to a topic. */
export function FindPaperDialog() {
  const initial = useUi((s) => s.findPaper);
  const setFindPaper = useUi((s) => s.setFindPaper);
  const open = initial !== null;
  const [query, setQuery] = useState("");
  const [searched, setSearched] = useState("");
  const [papers, setPapers] = useState<Paper[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** What is running: "Asking OpenAlex…", "Reading the PDF…", or nothing. */
  const [loading, setLoading] = useState<string | null>(null);
  /** The PDF from the user's computer that goes with the paper they add. */
  const [file, setFile] = useState<string | null>(null);
  /** Whether the results are the PDF itself rather than a search. */
  const [fromFile, setFromFile] = useState(false);
  const run = useRef(0);
  const retry = useRef<() => void>(() => {});

  const start = async (label: string, fetch: () => Promise<Paper[]>) => {
    const n = ++run.current;
    setLoading(label);
    setError(null);
    setPapers(null);
    try {
      const found = await fetch();
      if (n === run.current) setPapers(found);
    } catch (e) {
      if (n === run.current) setError(errMsg(e));
    } finally {
      if (n === run.current) setLoading(null);
    }
  };

  const search = (q: string) => {
    const text = q.trim();
    if (!text) return;
    setSearched(text);
    setFromFile(false);
    retry.current = () => void search(text);
    void start("Asking OpenAlex…", () => api.searchPapers(text));
  };

  const readFile = (path: string, online = true) => {
    setFile(path);
    setFromFile(true);
    retry.current = () => readFile(path, online);
    void start("Reading the PDF…", async () => [await api.readLocalPaper(path, online)]);
  };

  useEffect(() => {
    if (initial === null) return;
    setPapers(null);
    setError(null);
    if ("file" in initial) {
      setQuery("");
      readFile(initial.file);
      return;
    }
    setFile(null);
    setQuery(initial.query);
    if (initial.query.trim()) search(initial.query);
    else {
      run.current++;
      setLoading(null);
    }
  }, [initial]);

  const close = () => setFindPaper(null);
  const forgetFile = () => {
    setFile(null);
    if (fromFile) {
      run.current++;
      setLoading(null);
      setPapers(null);
      setError(null);
    }
  };
  const rateLimited = isRateLimited(error);
  const searchTitle = (title: string) => {
    setQuery(title);
    search(title);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && close()}
      width={720}
      title="Find a paper"
      description="Search OpenAlex or open a PDF. Save the paper to My papers, or add it to a topic."
    >
      <form
        className="flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          search(query);
        }}
      >
        <Input
          autoFocus
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="DOI, arXiv id, link or title words — or drop a PDF"
          aria-label="Paper to find"
          className="flex-1"
        />
        <Button type="submit" variant="primary" icon={<Search size={13} />} loading={loading !== null && !fromFile} disabled={!query.trim()}>
          Search
        </Button>
        <Button type="button" variant="secondary" icon={<FileUp size={13} />} onClick={() => void pickPdf()}>
          Open a PDF…
        </Button>
      </form>

      {file && (
        <div className="mt-2 flex min-w-0 items-center gap-1.5 text-[12px] text-muted">
          <FileText size={13} className="shrink-0" />
          <span className="truncate" title={file}>
            {fileName(file)}
          </span>
          {!fromFile && (
            <>
              <span className="shrink-0 text-faint">goes with the paper you add ·</span>
              <button type="button" className="shrink-0 font-medium text-fg underline underline-offset-2" onClick={() => readFile(file, false)}>
                Use the PDF as it is
              </button>
            </>
          )}
          <button type="button" onClick={forgetFile} className="shrink-0 rounded p-0.5 text-faint hover:bg-hover hover:text-fg" aria-label="Forget this PDF" title="Forget this PDF">
            <X size={12} />
          </button>
        </div>
      )}

      <div className="mt-3">
        {loading && (
          <div className="flex flex-col items-center py-12 text-center">
            <RadarSweep size={72} />
            <div className="mt-4 text-[12.5px] text-muted">{loading}</div>
          </div>
        )}
        {error && (
          <Note tone="bad">
            <div className="selectable break-words">{error}</div>
            <div className="mt-2 flex gap-2">
              <Button size="sm" variant="outline" onClick={() => retry.current()}>
                Try again
              </Button>
              {rateLimited && (
                <Button
                  size="sm"
                  variant="outline"
                  onClick={async () => {
                    if (!(await canLeaveEditor())) return;
                    close();
                    openKeySettings();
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
              <PaperRow
                key={p.externalId}
                paper={p}
                localPath={p.local?.path ?? file}
                onAdded={close}
                onSearchTitle={searchTitle}
                onRetry={() => retry.current()}
              />
            ))}
          </ul>
        )}
      </div>
    </Dialog>
  );
}

function PaperRow({
  paper,
  localPath,
  onAdded,
  onSearchTitle,
  onRetry,
}: {
  paper: Paper;
  /** A PDF from the user's computer to add with the paper. */
  localPath: string | null;
  onAdded: () => void;
  /** Searches OpenAlex for a title (the PDF's own, for a PDF matched wrongly or not at all). */
  onSearchTitle: (title: string) => void;
  /** Reads the PDF again and looks it up on OpenAlex. */
  onRetry: () => void;
}) {
  const topics = useApp((s) => s.topics);
  const all = usePlaces();
  const year = paper.year ?? paper.published?.slice(0, 4);
  const meta = [paper.authors, paper.venue, year].filter(Boolean).join(", ");
  const citations = paper.citedByCount > 0 ? `${paper.citedByCount.toLocaleString()} citations` : "";
  const pdfTitle = paper.local?.pdfTitle ?? "";
  const lookupError = paper.local?.lookupError ?? null;
  const link = "ml-1 rounded px-1 text-muted underline underline-offset-2 hover:text-fg";
  return (
    <li className="px-1 py-3">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="text-[13px] font-medium leading-snug text-fg selectable">{paper.title}</div>
          {meta && <div className="mt-0.5 truncate text-[12px] text-muted">{meta}</div>}
          {paper.abstract && <p className="mt-1 line-clamp-2 text-[12px] leading-relaxed text-faint selectable">{paper.abstract}</p>}
          <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-faint">
            {paper.local?.matched && (
              <span className="inline-flex items-center gap-1">
                <Check size={12} className="text-good" /> Matched on OpenAlex{citations && ` · ${citations}`}
                {pdfTitle && (
                  <button type="button" onClick={() => onSearchTitle(pdfTitle)} className={link} title="Search OpenAlex by the PDF's own title">
                    Not this paper?
                  </button>
                )}
              </span>
            )}
            {paper.local && !paper.local.matched && lookupError && (
              <span className="inline-flex min-w-0 flex-wrap items-center gap-1 text-warn">
                <FileText size={12} className="shrink-0" />
                <span className="selectable break-words">Couldn't reach OpenAlex: {lookupError}</span>
                <button type="button" onClick={onRetry} className={link}>
                  Try again
                </button>
                {isRateLimited(lookupError) && (
                  <button
                    type="button"
                    onClick={async () => {
                      if (!(await canLeaveEditor())) return;
                      onAdded();
                      openKeySettings();
                    }}
                    className={link}
                  >
                    Add an OpenAlex key
                  </button>
                )}
              </span>
            )}
            {paper.local && !paper.local.matched && !lookupError && (
              <span className="inline-flex items-center gap-1">
                <FileText size={12} /> Not found online — using the PDF
                {pdfTitle && (
                  <button type="button" onClick={() => onSearchTitle(pdfTitle)} className={link}>
                    Search by title
                  </button>
                )}
              </span>
            )}
            {!paper.local && citations && <span>{citations}</span>}
            {paper.inInbox.map((r) => {
              const t = all.find((x) => x.id === r.topicId);
              return (
                <button
                  key={r.itemId}
                  onClick={async () => {
                    if (!(await canLeaveEditor())) return;
                    showItem(r.topicId, r.itemId);
                    onAdded();
                  }}
                  className="inline-flex items-center gap-1.5 rounded px-1 text-muted hover:bg-hover hover:text-fg"
                  title="Open in the inbox"
                >
                  <Inbox size={12} /> In {t ? placeLabel(t) : "your inbox"}
                  {r.value != null && <ScorePill score={r.value} kind="value" />}
                </button>
              );
            })}
          </div>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <AddButton paper={paper} localPath={localPath} onAdded={onAdded} />
          <MoreMenu paper={paper} localPath={localPath} topics={topics} onLeave={onAdded} />
        </div>
      </div>
    </li>
  );
}

/** One click adds the paper where the reader is: the place the dialog was opened from, else
 *  the topic being viewed, else the only topic there is, else My papers, which needs no
 *  topic. The arrow lists the other places it isn't in yet. */
function AddButton({
  paper,
  localPath,
  onAdded,
}: {
  paper: Paper;
  localPath: string | null;
  onAdded: () => void;
}) {
  const all = usePlaces();
  const target = useUi((s) => s.findPaper?.target);
  const selected = useApp((s) => s.selectedTopicId);
  const onlyTopic = useApp((s) => (s.topics.length === 1 ? s.topics[0].id : null));
  const [busy, setBusy] = useState(false);
  const free = all.filter((t) => !paper.inInbox.some((r) => r.topicId === t.id));
  if (free.length === 0) return null;
  const preferred = target ?? selected ?? onlyTopic;
  const [first, ...rest] = [...free].sort((a, b) => Number(b.id === preferred) - Number(a.id === preferred));

  const add = async (t: Topic) => {
    if (!(await canLeaveEditor())) return;
    setBusy(true);
    const ok = await addPaper(t.id, paper, localPath);
    setBusy(false);
    if (ok) onAdded();
  };

  return (
    <div className="flex items-center">
      <Button
        size="sm"
        variant="outline"
        icon={<Plus size={13} />}
        loading={busy}
        onClick={() => void add(first)}
        className={rest.length > 0 ? "rounded-r-none" : undefined}
      >
        <span className="max-w-[160px] truncate">{addTo(first)}</span>
      </Button>
      {rest.length > 0 && (
        <DM.Root>
          <DM.Trigger asChild>
            <Button size="sm" variant="outline" disabled={busy} aria-label="Add somewhere else" className="rounded-l-none border-l-0 !px-1.5">
              <ChevronDown size={12} />
            </Button>
          </DM.Trigger>
          <DM.Portal>
            <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[300px]`}>
              <DM.Label className={menuLabel}>Or add it to</DM.Label>
              {rest.map((t) => (
                <DM.Item key={t.id} className={menuItem} onSelect={() => void add(t)}>
                  <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
                  <span className="truncate">{t.name}</span>
                </DM.Item>
              ))}
            </DM.Content>
          </DM.Portal>
        </DM.Root>
      )}
    </div>
  );
}

function MoreMenu({
  paper,
  localPath,
  topics,
  onLeave,
}: {
  paper: Paper;
  localPath: string | null;
  topics: Topic[];
  /** Closes the dialog. */
  onLeave: () => void;
}) {
  const workId = paper.openalexId;
  // The paper as shown (kept even after "Not this paper?"), with the PDF that goes with it.
  const newTopic = async () => {
    if (!(await canLeaveEditor())) return;
    onLeave();
    useApp.getState().startTopicFromPaper({ kind: "paper", paper }, localPath);
  };
  // Scored for the topic the paper is in, else the topic being viewed (or one picked there).
  const explore = async () => {
    if (!(await canLeaveEditor())) return;
    onLeave();
    const topic = paper.inInbox[0]?.topicId ?? useApp.getState().selectedTopicId;
    exploreCitations({ kind: "paper", paper }, topic);
  };
  const canExplore = !!workId || (paper.local?.references.length ?? 0) > 0;
  return (
    <DM.Root>
      <DM.Trigger asChild>
        <Button size="icon" variant="ghost" aria-label="More actions">
          <MoreHorizontal size={15} />
        </Button>
      </DM.Trigger>
      <DM.Portal>
        <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[320px]`}>
          <DM.Item className={menuItem} onSelect={() => void newTopic()}>
            <FilePlus2 size={13} /> New topic from this paper
          </DM.Item>
          {canExplore && (
            <DM.Item className={menuItem} onSelect={() => void explore()}>
              <Network size={13} /> Explore citations
            </DM.Item>
          )}
          {paper.url && (
            <DM.Item className={menuItem} onSelect={() => void openLink(paper.url)}>
              <ExternalLink size={13} /> Open link
            </DM.Item>
          )}
          {workId && topics.length > 0 && (
            <>
              <DM.Separator className={menuSeparator} />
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

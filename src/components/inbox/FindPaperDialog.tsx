import * as DM from "@radix-ui/react-dropdown-menu";
import { Check, ChevronDown, ExternalLink, FilePlus2, FileText, FileUp, Inbox, MoreHorizontal, Network, Plus, Quote, Search, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { useUi } from "../../hooks/useUi";
import { api, errMsg, isRateLimited } from "../../lib/api";
import { placeLabel, useApp, usePlaces } from "../../lib/store";
import type { InboxRef, Paper, Topic } from "../../lib/types";
import { RadarSweep } from "../forms/brand";
import { Note } from "../forms/layout";
import { menuContent, menuItem, menuLabel, menuSeparator } from "../layout/menu";
import { Button, Dialog, EmptyState, Input, ScorePill } from "../ui";
import { addPaper, addTo, canLeaveEditor, exploreCitations, followSource, openLink, pickPdf, showItem } from "./actions";

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;

/** Title search results come this many at a time (papers.rs SEARCH_RESULTS). */
const PAGE = 10;

/** Settings → General, where the OpenAlex key goes. */
const openKeySettings = () => useApp.getState().navigate({ name: "settings", tab: "general" });

/** Looks papers up on OpenAlex by DOI, arXiv id, link or title words, or reads PDFs from the
 *  user's computer, and saves them to My papers or adds them to a topic. */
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
  /** Whether the results are PDFs themselves rather than a search. */
  const [fromFile, setFromFile] = useState(false);
  /** Pages of title results shown, and whether another one may follow. */
  const [page, setPage] = useState(1);
  const [more, setMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  /** Several PDFs as they were read, to come back to after searching for one of them by title. */
  const [pdfs, setPdfs] = useState<Paper[] | null>(null);
  const run = useRef(0);
  const retry = useRef<() => void>(() => {});

  const start = async (label: string, fetch: () => Promise<Paper[]>, onDone?: (found: Paper[]) => void) => {
    const n = ++run.current;
    setLoading(label);
    setError(null);
    setPapers(null);
    setMore(false);
    setPage(1);
    try {
      const found = await fetch();
      if (n !== run.current) return;
      setPapers(found);
      onDone?.(found);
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
    void start(
      "Asking OpenAlex…",
      () => api.searchPapers(text),
      (found) => setMore(found.length >= PAGE),
    );
  };

  const showMore = async () => {
    const n = run.current;
    setLoadingMore(true);
    try {
      const next = await api.searchPapers(searched, page + 1);
      if (n !== run.current) return;
      setPapers((cur) => [...(cur ?? []), ...next.filter((p) => !cur?.some((c) => c.externalId === p.externalId))]);
      setPage(page + 1);
      setMore(next.length >= PAGE);
    } catch (e) {
      if (n === run.current) toast.error(errMsg(e));
    } finally {
      setLoadingMore(false);
    }
  };

  const readFiles = (paths: string[], online = true) => {
    setFile(paths.length === 1 ? paths[0] : null);
    setFromFile(true);
    retry.current = () => readFiles(paths, online);
    void start(paths.length === 1 ? "Reading the PDF…" : `Reading ${paths.length} PDFs…`, async () => {
      const read: Paper[] = [];
      const failed: string[] = [];
      for (const path of paths) {
        try {
          read.push(await api.readLocalPaper(path, online));
        } catch (e) {
          failed.push(`${fileName(path)}: ${errMsg(e)}`);
        }
      }
      if (read.length === 0) throw new Error(failed[0] ?? "No PDF could be read.");
      if (failed.length > 0) toast.warning(`Couldn't read ${failed.length} of ${paths.length} PDFs`, { description: failed[0] });
      setPdfs(read.length > 1 ? read : null);
      return read;
    });
  };

  useEffect(() => {
    if (initial === null) return;
    setPapers(null);
    setError(null);
    setPdfs(null);
    if ("files" in initial) {
      setQuery("");
      readFiles(initial.files);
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
  /** Searches OpenAlex by a PDF's own title, keeping that PDF to go with the paper picked. */
  const searchTitle = (title: string, path: string | null) => {
    if (path) setFile(path);
    setQuery(title);
    search(title);
  };
  // With one result the reader goes on to read it; with several the list stays to pick more.
  const single = (papers?.length ?? 0) <= 1;
  const onAdded = (paper: Paper, ref: InboxRef) => {
    if (single && !pdfs) return close();
    // By key, not identity: the PDFs kept aside are the same papers in another list.
    const key = (p: Paper) => p.local?.path ?? p.externalId;
    const added = (list: Paper[] | null) => list?.map((p) => (key(p) === key(paper) ? { ...p, inInbox: [...p.inInbox, ref] } : p)) ?? list;
    setPapers(added);
    setPdfs(added);
  };
  /** After a title search for one of several PDFs: the PDFs again, as they were read. */
  const backToPdfs = () => {
    run.current++;
    setLoading(null);
    setError(null);
    setFile(null);
    setFromFile(true);
    setMore(false);
    setQuery("");
    setPapers(pdfs);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && close()}
      width={720}
      title="Find a paper"
      description="Search OpenAlex or open PDFs. Save a paper to My papers, or add it to a topic."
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
          placeholder="DOI, arXiv or PubMed id, link or title words — or drop PDFs"
          aria-label="Paper to find"
          className="flex-1"
        />
        <Button type="submit" variant="primary" icon={<Search size={13} />} loading={loading !== null && !fromFile} disabled={!query.trim()}>
          Search
        </Button>
        <Button type="button" variant="secondary" icon={<FileUp size={13} />} onClick={() => void pickPdf()}>
          Open PDFs…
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
              <button type="button" className="shrink-0 font-medium text-fg underline underline-offset-2" onClick={() => readFiles([file], false)}>
                Use the PDF as it is
              </button>
            </>
          )}
          <button type="button" onClick={forgetFile} className="shrink-0 rounded p-0.5 text-faint hover:bg-hover hover:text-fg" aria-label="Forget this PDF" title="Forget this PDF">
            <X size={12} />
          </button>
        </div>
      )}

      {pdfs && !fromFile && (
        <button type="button" onClick={backToPdfs} className="mt-2 text-[12px] font-medium text-muted underline underline-offset-2 hover:text-fg">
          Back to the {pdfs.length} PDFs
        </button>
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
                key={p.local?.path ?? p.externalId}
                paper={p}
                localPath={p.local?.path ?? file}
                show={single && !pdfs}
                onAdded={(ref) => onAdded(p, ref)}
                onLeave={close}
                onSearchTitle={(title) => searchTitle(title, p.local?.path ?? null)}
                onRetry={() => retry.current()}
              />
            ))}
          </ul>
        )}
        {papers && more && (
          <div className="mt-2 flex justify-center">
            <Button size="sm" variant="ghost" loading={loadingMore} onClick={() => void showMore()}>
              More results
            </Button>
          </div>
        )}
      </div>
    </Dialog>
  );
}

function PaperRow({
  paper,
  localPath,
  show,
  onAdded,
  onLeave,
  onSearchTitle,
  onRetry,
}: {
  paper: Paper;
  /** A PDF from the user's computer to add with the paper. */
  localPath: string | null;
  /** Whether adding the paper opens it (the only result) or leaves the list as it is. */
  show: boolean;
  /** The paper became an item. */
  onAdded: (ref: InboxRef) => void;
  /** Closes the dialog. */
  onLeave: () => void;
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
                      onLeave();
                      openKeySettings();
                    }}
                    className={link}
                  >
                    Add an OpenAlex key
                  </button>
                )}
              </span>
            )}
            {paper.local && !paper.local.matched && !lookupError && paper.local.noText && (
              <span className="inline-flex items-start gap-1">
                <FileText size={12} className="mt-px shrink-0" />
                <span>
                  A scanned PDF: Scout can't read its text, so it goes by its file name. A model that reads PDFs can still analyze it. To find its
                  details, type the title above and search.
                </span>
              </span>
            )}
            {paper.local && !paper.local.matched && !lookupError && !paper.local.noText && (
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
                    onLeave();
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
          <AddButton paper={paper} localPath={localPath} show={show} onAdded={onAdded} />
          <MoreMenu paper={paper} localPath={localPath} topics={topics} onLeave={onLeave} />
        </div>
      </div>
    </li>
  );
}

/** One click adds the paper where the reader clearly is: the place the dialog was opened
 *  from, else the topic being viewed, else the only topic there is, else (with no topic at
 *  all) My papers. The arrow lists the other places it isn't in yet. With several topics and
 *  none in view there is no place to guess, so the button asks. */
function AddButton({
  paper,
  localPath,
  show,
  onAdded,
}: {
  paper: Paper;
  localPath: string | null;
  show: boolean;
  onAdded: (ref: InboxRef) => void;
}) {
  const all = usePlaces();
  const target = useUi((s) => s.findPaper?.target);
  const selected = useApp((s) => s.selectedTopicId);
  const fallback = useApp((s) => (s.topics.length === 1 ? s.topics[0].id : s.topics.length === 0 ? s.library?.id : null));
  const [busy, setBusy] = useState(false);
  const free = all.filter((t) => !paper.inInbox.some((r) => r.topicId === t.id));
  if (free.length === 0) return null;
  const preferred = target ?? selected ?? fallback;
  const first = free.find((t) => t.id === preferred);
  const rest = free.filter((t) => t !== first);

  const add = async (t: Topic) => {
    if (show && !(await canLeaveEditor())) return;
    setBusy(true);
    const id = await addPaper(t.id, paper, localPath, show);
    setBusy(false);
    if (id != null) onAdded({ topicId: t.id, itemId: id, value: null, risk: null });
  };

  const places = (
    <DM.Portal>
      <DM.Content side="bottom" align="end" sideOffset={4} className={`${menuContent} max-w-[300px]`}>
        {first && <DM.Label className={menuLabel}>Or put it in</DM.Label>}
        {rest.map((t) => (
          <DM.Item key={t.id} className={menuItem} onSelect={() => void add(t)}>
            <span className="w-3.5 text-center text-[12px] leading-none">{t.icon || "•"}</span>
            <span className="truncate">{t.name}</span>
          </DM.Item>
        ))}
      </DM.Content>
    </DM.Portal>
  );

  if (!first) {
    return (
      <DM.Root>
        <DM.Trigger asChild>
          <Button size="sm" variant="outline" icon={<Plus size={13} />} loading={busy}>
            Add to… <ChevronDown size={12} />
          </Button>
        </DM.Trigger>
        {places}
      </DM.Root>
    );
  }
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
            <Button size="sm" variant="outline" disabled={busy} aria-label="Put it somewhere else" className="rounded-l-none border-l-0 !px-1.5">
              <ChevronDown size={12} />
            </Button>
          </DM.Trigger>
          {places}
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

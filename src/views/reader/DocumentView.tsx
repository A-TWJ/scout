// The document reader: an item's PDF with the reader's highlights and notes on it, and the
// conversation about the item beside it. Loaded on first use, with PDF.js.

import { Copy, ExternalLink, Highlighter, MessageSquare, MessageSquarePlus, Minus, PanelRightClose, PanelRightOpen, Plus, StickyNote } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { BackToInbox } from "../../components/forms/layout";
import { AskPanel } from "../../components/inbox/reader/AskPanel";
import { Button, Spinner, Tip, cx } from "../../components/ui";
import { useDeepCostHint } from "../../hooks/useDeepCostHint";
import { usePersistedNumber } from "../../hooks/usePersistedNumber";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Annotation, AskContext, ChatMessage, HighlightColor, Item, ItemId } from "../../lib/types";
import { NotesPanel } from "./NotesPanel";
import { PdfPane, type PdfPaneHandle } from "./PdfPane";
import { HIGHLIGHT_COLORS, openPdf, selectedPassages, selectionEnd, type Passage, type PdfDoc } from "./pdf";

const ZOOMS = [0.5, 0.67, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
const pageKey = (id: ItemId) => `scout.reader.page.${id}`;

function lastPage(id: ItemId): number {
  try {
    return Math.max(1, Number(localStorage.getItem(pageKey(id))) || 1);
  } catch {
    return 1;
  }
}

export default function DocumentView({ itemId, page: wanted }: { itemId: ItemId; page?: number }) {
  const navigate = useApp((s) => s.navigate);
  const selectItem = useApp((s) => s.selectItem);
  const [item, setItem] = useState<Item | null>(null);
  const [pdf, setPdf] = useState<PdfDoc | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [annotations, setAnnotations] = useState<Annotation[]>([]);
  const [page, setPage] = useState(wanted ?? lastPage(itemId));
  // Zoom 0 means "fit the width"; anything else is CSS pixels per PDF point.
  const [zoom, setZoom] = usePersistedNumber("scout.reader.zoom", 0, 0, 3);
  const [fit, setFit] = useState(1);
  const [sideWidth] = usePersistedNumber("scout.reader.side", 400, 300, 640);
  const [sideOpen, setSideOpen] = useState(true);
  const [tab, setTab] = useState<"notes" | "ask">("notes");
  const [answering, setAnswering] = useState(false);
  const [focus, setFocus] = useState<number | null>(null);
  const [flash, setFlash] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; passages: Passage[] } | null>(null);
  const [context, setContext] = useState<AskContext | null>(null);
  // A note being written: kept once it has text.
  const [draft, setDraft] = useState<{ page: number | null } | null>(null);
  const pane = useRef<PdfPaneHandle>(null);
  const costHint = useDeepCostHint(true);
  const scale = zoom > 0 ? zoom : fit;

  // The item, its PDF and what the reader has marked on it.
  useEffect(() => {
    let live = true;
    let task: ReturnType<typeof openPdf> | null = null;
    setPdf(null);
    setError(null);
    api.getItem(itemId).then((it) => live && setItem(it), () => {});
    api.listAnnotations(itemId).then((list) => live && setAnnotations(list), () => {});
    api
      .readDocument(itemId)
      .then((bytes) => {
        if (!live) return;
        task = openPdf(bytes);
        return task.promise.then((doc) => live && setPdf(doc));
      })
      .catch((e) => live && setError(errMsg(e)));
    return () => {
      live = false;
      void task?.destroy();
    };
  }, [itemId]);

  const onPage = useCallback(
    (n: number) => {
      setPage(n);
      try {
        localStorage.setItem(pageKey(itemId), String(n));
      } catch {
        // Remembering the page is a convenience only.
      }
    },
    [itemId],
  );
  const onFit = useCallback((available: number, pageWidth: number) => setFit(Math.min(1.8, Math.max(0.5, available / pageWidth))), []);

  const goToPage = (n: number) => pane.current?.goToPage(n);
  const goTo = (a: Annotation) => {
    pane.current?.goToAnnotation(a);
    setFlash(a.id);
    window.setTimeout(() => setFlash((f) => (f === a.id ? null : f)), 1600);
  };

  // The menu by a selection: shown once the mouse or the keyboard has finished selecting.
  useEffect(() => {
    const update = () => {
      const passages = selectedPassages();
      const at = selectionEnd();
      setMenu(passages.length > 0 && at ? { ...at, passages } : null);
    };
    // Only what happens on the pages counts: a click in the side panel leaves things as they are.
    const onUp = (e: Event) => {
      if (!(e.target instanceof Element) || e.target.closest("[data-pdf-pane]")) window.setTimeout(update, 0);
    };
    const hide = () => window.getSelection()?.isCollapsed && setMenu(null);
    document.addEventListener("mouseup", onUp);
    document.addEventListener("keyup", onUp);
    document.addEventListener("selectionchange", hide);
    return () => {
      document.removeEventListener("mouseup", onUp);
      document.removeEventListener("keyup", onUp);
      document.removeEventListener("selectionchange", hide);
    };
  }, []);

  const blank = (patch: Partial<Annotation>): Annotation => ({
    id: 0,
    itemId,
    kind: "highlight",
    color: "yellow",
    page: null,
    quote: "",
    prefix: "",
    suffix: "",
    rects: [],
    comment: "",
    chatId: null,
    createdAt: 0,
    updatedAt: 0,
    ...patch,
  });
  const reload = () => api.listAnnotations(itemId).then(setAnnotations, () => {});
  const add = async (a: Annotation): Promise<Annotation | null> => {
    try {
      const saved = await api.saveAnnotation(a);
      await reload();
      return saved;
    } catch (e) {
      toast.error(`Couldn't save it: ${errMsg(e)}`);
      return null;
    }
  };

  /** Highlights what is selected, a highlight per page it runs over. Returns the first. */
  const highlight = async (color: HighlightColor, passages: Passage[]): Promise<Annotation | null> => {
    let first: Annotation | null = null;
    for (const p of passages) first = first ?? (await add(blank({ ...p, color })));
    window.getSelection()?.removeAllRanges();
    setMenu(null);
    return first;
  };
  const noteOnSelection = async (passages: Passage[]) => {
    const made = await highlight("yellow", passages);
    if (!made) return;
    setSideOpen(true);
    setTab("notes");
    setFocus(made.id);
  };
  const askAbout = (quote: string, onPage: number | null) => {
    setContext({ page: onPage, quote });
    setSideOpen(true);
    setTab("ask");
    // The passage now shows above the question box.
    window.getSelection()?.removeAllRanges();
    setMenu(null);
  };
  const clearContext = useCallback(() => setContext(null), []);
  const saveDraft = async (text: string) => {
    const onPage = draft?.page ?? null;
    setDraft(null);
    if (text.trim()) await add(blank({ kind: "note", page: onPage, comment: text.trim() }));
  };
  const change = async (a: Annotation, patch: { color?: HighlightColor; comment?: string }) => {
    if (a.kind === "note" && patch.comment === "" && !a.quote) return remove(a);
    setAnnotations((list) => list.map((x) => (x.id === a.id ? { ...x, ...patch } : x)));
    try {
      await api.saveAnnotation({ ...a, ...patch });
    } catch (e) {
      toast.error(`Couldn't save it: ${errMsg(e)}`);
      void reload();
    }
  };
  const remove = async (a: Annotation) => {
    setAnnotations((list) => list.filter((x) => x.id !== a.id));
    try {
      await api.deleteAnnotation(a.id);
      toast(a.kind === "highlight" ? "Highlight removed" : "Note deleted", {
        action: { label: "Undo", onClick: () => void add({ ...a, id: 0 }) },
      });
    } catch (e) {
      toast.error(errMsg(e));
      void reload();
    }
  };
  const saveAnswer = async (answer: ChatMessage, question: ChatMessage | null) => {
    const about = question?.context ?? null;
    const made = await add(blank({ kind: "note", page: about?.page ?? null, quote: about?.quote ?? "", comment: `${question ? `**${question.content}**\n\n` : ""}${answer.content}`, chatId: answer.id }));
    if (made) toast.success("Saved as a note", { action: { label: "Show", onClick: () => (setTab("notes"), setFocus(made.id)) } });
  };

  const step = (dir: 1 | -1) => {
    const at = ZOOMS.reduce((best, z, i) => (Math.abs(z - scale) < Math.abs(ZOOMS[best] - scale) ? i : best), 0);
    setZoom(ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, at + dir))]);
  };
  const back = () => {
    if (item) selectItem(item.id);
    navigate({ name: "inbox" });
  };
  const pages = pdf?.numPages ?? 0;

  return (
    <div className="flex h-full flex-col bg-bg animate-fade-in">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-border px-4">
        <BackToInbox onBack={back} />
        <div className="h-4 w-px bg-border" />
        <div className="min-w-0 flex-1 truncate text-[13px] font-medium text-fg" title={item?.title}>
          {item?.title ?? ""}
        </div>
        {pdf && (
          <>
            <PageBox page={page} pages={pages} onGo={goToPage} />
            <div className="flex items-center">
              <Tip label="Zoom out">
                <button aria-label="Zoom out" className={iconBtn} onClick={() => step(-1)}>
                  <Minus size={14} />
                </button>
              </Tip>
              <Tip label={zoom > 0 ? "Fit the width" : "Fits the width"}>
                <button className="h-7 min-w-12 rounded-md px-1.5 font-mono text-[11.5px] tabular-nums text-muted hover:bg-hover hover:text-fg" onClick={() => setZoom(0)}>
                  {zoom > 0 ? `${Math.round(zoom * 100)}%` : "Fit"}
                </button>
              </Tip>
              <Tip label="Zoom in">
                <button aria-label="Zoom in" className={iconBtn} onClick={() => step(1)}>
                  <Plus size={14} />
                </button>
              </Tip>
            </div>
          </>
        )}
        <Tip label="Open in your system's PDF viewer">
          <button aria-label="Open in the system viewer" className={iconBtn} onClick={() => api.openDocument(itemId).catch((e) => toast.error(errMsg(e)))}>
            <ExternalLink size={14} />
          </button>
        </Tip>
        <Tip label={sideOpen ? "Hide notes and questions" : "Show notes and questions"}>
          <button aria-label="Toggle the side panel" className={iconBtn} onClick={() => setSideOpen((o) => !o)}>
            {sideOpen ? <PanelRightClose size={15} /> : <PanelRightOpen size={15} />}
          </button>
        </Tip>
      </header>

      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1">
          {error ? (
            <div className="flex h-full flex-col items-center justify-center gap-3 p-8 text-center">
              <div className="text-[14px] font-semibold text-fg">Scout couldn't show this document</div>
              <div className="max-w-md text-[13px] text-muted">{error}</div>
              <Button onClick={() => api.openDocument(itemId).catch((e) => toast.error(errMsg(e)))}>Open in the system viewer</Button>
            </div>
          ) : !pdf ? (
            <div className="flex h-full items-center justify-center gap-2 text-[13px] text-muted">
              <Spinner /> Opening the document…
            </div>
          ) : (
            <PdfPane ref={pane} pdf={pdf} scale={scale} annotations={annotations} flash={flash} onPage={onPage} onFit={onFit} startPage={page} onPick={(a) => (setSideOpen(true), setTab("notes"), setFocus(a.id))} />
          )}
        </div>

        {/* Hidden, not removed, when closed: a question being answered goes on. */}
        <aside style={{ width: sideWidth }} className={cx("h-full shrink-0 flex-col border-l border-border bg-surface", sideOpen ? "flex" : "hidden")}>
          <div className="flex shrink-0 gap-0.5 border-b border-border px-2 pt-1.5" role="tablist">
            <TabButton active={tab === "notes"} onClick={() => setTab("notes")} icon={<Highlighter size={13} />}>
              Notes{annotations.length > 0 && <span className="font-normal text-faint"> · {annotations.length}</span>}
            </TabButton>
            <TabButton active={tab === "ask"} onClick={() => setTab("ask")} icon={answering && tab !== "ask" ? <Spinner className="h-3 w-3" /> : <MessageSquare size={13} />}>
              Ask
            </TabButton>
          </div>
          <div className="min-h-0 flex-1">
            {tab === "notes" && (
              <NotesPanel
                annotations={annotations}
                focus={focus}
                page={page}
                onGo={goTo}
                onChange={(a, patch) => void change(a, patch)}
                onDelete={(a) => void remove(a)}
                draft={draft}
                onAddNote={(p) => setDraft({ page: p })}
                onDraftDone={(text) => void saveDraft(text)}
                onAsk={(a) => askAbout(a.quote, a.page)}
              />
            )}
            {item && (
              <div className={cx("h-full", tab !== "ask" && "hidden")}>
                <AskPanel item={item} costHint={costHint} variant="panel" context={context} onClearContext={clearContext} onPage={goToPage} onSaveNote={(m, q) => void saveAnswer(m, q)} onBusy={setAnswering} />
              </div>
            )}
          </div>
        </aside>
      </div>

      {menu && (
        <SelectionMenu
          at={menu}
          onHighlight={(color) => void highlight(color, menu.passages)}
          onNote={() => void noteOnSelection(menu.passages)}
          onAsk={() => askAbout(menu.passages.map((p) => p.quote).join(" "), menu.passages[0].page)}
          onCopy={() => {
            void navigator.clipboard.writeText(menu.passages.map((p) => p.quote).join(" ")).then(() => toast("Copied"));
            setMenu(null);
          }}
        />
      )}
    </div>
  );
}

const iconBtn = "flex h-7 w-7 items-center justify-center rounded-md text-muted transition-colors hover:bg-hover hover:text-fg";

function TabButton({ active, onClick, icon, children }: { active: boolean; onClick: () => void; icon: React.ReactNode; children: React.ReactNode }) {
  return (
    <button
      role="tab"
      aria-selected={active}
      onClick={onClick}
      className={cx("relative flex h-8 items-center gap-1.5 px-2.5 text-[12.5px] transition-colors", active ? "font-medium text-fg" : "text-muted hover:text-fg")}
    >
      {icon}
      {children}
      {active && <span className="absolute inset-x-2 -bottom-px h-[1.5px] rounded-full bg-fg" />}
    </button>
  );
}

/** "12 / 34", where the 12 can be typed over. */
function PageBox({ page, pages, onGo }: { page: number; pages: number; onGo: (n: number) => void }) {
  const [draft, setDraft] = useState<string | null>(null);
  const go = () => {
    const n = Number(draft);
    if (draft != null && Number.isInteger(n) && n >= 1 && n <= pages) onGo(n);
    setDraft(null);
  };
  return (
    <div className="flex items-center gap-1 font-mono text-[11.5px] tabular-nums text-muted">
      <input
        aria-label="Page"
        value={draft ?? String(page)}
        onChange={(e) => setDraft(e.target.value.replace(/\D/g, ""))}
        onFocus={(e) => e.target.select()}
        onBlur={go}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        className="h-6 w-10 rounded border border-border bg-surface text-center text-fg focus:border-border-strong focus:outline-none"
      />
      <span>/ {pages}</span>
    </div>
  );
}

/** What can be done with the selected text, by the end of the selection. */
function SelectionMenu({ at, onHighlight, onNote, onAsk, onCopy }: { at: { x: number; y: number }; onHighlight: (c: HighlightColor) => void; onNote: () => void; onAsk: () => void; onCopy: () => void }) {
  const left = Math.min(window.innerWidth - 300, Math.max(8, at.x - 140));
  const top = Math.min(window.innerHeight - 48, at.y + 8);
  const action = "flex h-7 items-center gap-1.5 rounded-md px-2 text-[12px] text-muted transition-colors hover:bg-hover hover:text-fg";
  return (
    <div data-selection-menu style={{ left, top }} className="fixed z-30 flex items-center gap-0.5 rounded-lg border border-border bg-elevated p-1 shadow-pop animate-scale-in" onMouseDown={(e) => e.preventDefault()}>
      <span className="flex items-center gap-1 px-1.5">
        {HIGHLIGHT_COLORS.map((c) => (
          <button key={c.color} aria-label={`Highlight in ${c.label.toLowerCase()}`} title={`Highlight in ${c.label.toLowerCase()}`} onClick={() => onHighlight(c.color)} className="h-4 w-4 rounded-full ring-1 ring-black/10 transition-transform hover:scale-110" style={{ background: c.css }} />
        ))}
      </span>
      <span className="mx-0.5 h-4 w-px bg-border" />
      <button className={action} onClick={onNote}>
        <StickyNote size={13} /> Note
      </button>
      <button className={action} onClick={onAsk}>
        <MessageSquarePlus size={13} /> Ask
      </button>
      <button className={action} aria-label="Copy" title="Copy" onClick={onCopy}>
        <Copy size={13} />
      </button>
    </div>
  );
}

// The document reader: an item's PDF with the reader's highlights and notes on it, and the
// conversation about the item beside it. Loaded on first use, with PDF.js.
//
// An answer given here can act on the document: point at the place it is about, and make the
// marks the reader asked the assistant for. Those marks are kept like the reader's own, say
// whose they are, and are undone together from the answer that made them.
//
// The reader can also draw on a page by hand. And a document that is a scan, with no text of
// its own, can be read by Scout on this computer: its pages then have text like any other.
//
// Words can be looked for in the document (Ctrl+F): every place they are at is marked, and the
// reader steps from one to the next.
//
// Asked to, the assistant draws a diagram on a page: Scout draws it from the model's description
// where the page has room, and the model is shown a picture of the result once, to confirm it
// or describe it again.

import { ArrowRight, ChevronDown, ChevronUp, Copy, ExternalLink, Highlighter, MapPin, MessageSquare, MessageSquarePlus, Minus, PanelRightClose, PanelRightOpen, Pencil, Plus, ScanText, Search, StickyNote, Undo2, Workflow, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type RefObject } from "react";
import { toast } from "sonner";
import { BackToInbox } from "../../components/forms/layout";
import { AskPanel } from "../../components/inbox/reader/AskPanel";
import { Button, Spinner, Tip, cx } from "../../components/ui";
import { useDeepCostHint } from "../../hooks/useDeepCostHint";
import { MOD, isMac } from "../../hooks/useHotkeys";
import { usePersistedNumber } from "../../hooks/usePersistedNumber";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Annotation, AskContext, ChatMessage, DocAction, HighlightColor, Item, ItemId, MarkStyle } from "../../lib/types";
import { findSpot, moved, picture, place } from "./diagram";
import { NotesPanel } from "./NotesPanel";
import { PdfPane, type PdfPaneHandle, type Pointer } from "./PdfPane";
import { FIND_FROM, HIGHLIGHT_COLORS, colorCss, findAll, inkCss, locate, openPdf, pageImage, readLines, scannedPages, selectedPassages, selectionEnd, setRead, type Found, type Passage, type PdfDoc, type Rect } from "./pdf";

const ZOOMS = [0.5, 0.67, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
/** The page image Scout reads a scan from: large enough for small print, and no larger than
 *  the four pieces the recognition looks at it in (core/ocr.rs). */
const READ_SIZE = { width: 1040, height: 1520 };

/** Where the reading of a scan stands. */
interface Scan {
  /** The pages that are pictures of text and have not been read. */
  unread: number[];
  /** The page being read now; 0 while what the reading needs is being fetched. */
  reading: number | null;
  /** Whether what the reading needs is on this computer already. */
  ready: boolean;
  /** Asked to stop: it does after the page it is on. */
  stopping?: boolean;
}
const pageKey = (id: ItemId) => `scout.reader.page.${id}`;

function lastPage(id: ItemId): number {
  try {
    return Math.max(1, Number(localStorage.getItem(pageKey(id))) || 1);
  } catch {
    return 1;
  }
}

/** No place of a search. */
const NOWHERE: Found[] = [];

/** `note`: one of the item's notes or highlights to open the document on. */
export default function DocumentView({ itemId, page: wanted, note }: { itemId: ItemId; page?: number; note?: number }) {
  const navigate = useApp((s) => s.navigate);
  const selectItem = useApp((s) => s.selectItem);
  const [item, setItem] = useState<Item | null>(null);
  const [pdf, setPdf] = useState<PdfDoc | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [annotations, setAnnotations] = useState<Annotation[]>([]);
  const [page, setPage] = useState(wanted ?? lastPage(itemId));
  // Zoom 0 means "fit the width"; anything else is CSS pixels per PDF point. Kept as a percentage.
  const [percent, setPercent] = usePersistedNumber("scout.reader.zoomPercent", 0, 0, 300);
  const zoom = percent / 100;
  const setZoom = (z: number) => setPercent(z * 100);
  const [fit, setFit] = useState(1);
  const [sideWidth] = usePersistedNumber("scout.reader.side", 400, 300, 640);
  const [sideOpen, setSideOpen] = useState(true);
  const [tab, setTab] = useState<"notes" | "ask">("notes");
  const [answering, setAnswering] = useState(false);
  const [focus, setFocus] = useState<number | null>(null);
  const [flash, setFlash] = useState<number | null>(null);
  // What the assistant points at, for a few seconds.
  const [pointer, setPointer] = useState<Pointer | null>(null);
  const pointing = useRef(0);
  // While an answer's marks are being made.
  const [acting, setActing] = useState(false);
  // Diagrams: whether the model is shown what it drew, the answer whose diagram it is looking
  // at now, and what answers do on the document since the model described a diagram again.
  const lookOn = useApp((s) => s.settings?.assistantDiagramLook ?? true);
  const [looking, setLooking] = useState<number | null>(null);
  const [redone, setRedone] = useState<Record<number, DocAction[]>>({});
  const [menu, setMenu] = useState<{ x: number; y: number; passages: Passage[] } | null>(null);
  // Set while the reader draws by hand: the colour of the pen.
  const [pen, setPen] = useState<HighlightColor | null>(null);
  // The drawing the next line goes into: lines drawn one after another on a page are one drawing.
  const drawing = useRef<{ id: number; page: number; color: HighlightColor; strokes: number[][] } | null>(null);
  const saving = useRef<Promise<void>>(Promise.resolve());
  // A scan and how far Scout has read it; `read` counts the pages read since it was opened.
  const [scan, setScan] = useState<Scan | null>(null);
  const [read, setReadCount] = useState(0);
  // The reading that is going on, if one is: it stops when told to, or when the document goes.
  const reading = useRef<{ stop: boolean } | null>(null);
  const [context, setContext] = useState<AskContext | null>(null);
  // A note being written: kept once it has text.
  const [draft, setDraft] = useState<{ page: number | null } | null>(null);
  // The words looked for in the document (null: not looking), where they are (null: still
  // looking) and which of those places the reader is at.
  const [find, setFind] = useState<string | null>(null);
  const [found, setFound] = useState<Found[] | null>(null);
  const [foundAt, setFoundAt] = useState(0);
  const findBox = useRef<HTMLInputElement>(null);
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

  // A scan: what Scout read of it before is its text again, and the pages still to read are counted.
  useEffect(() => {
    if (!pdf) return;
    let live = true;
    const drop = () => {
      if (reading.current) reading.current.stop = true;
      reading.current = null;
    };
    drop();
    setScan(null);
    void (async () => {
      for (const p of await api.listPageText(itemId).catch(() => [])) setRead(pdf, p);
      if (!live) return;
      setReadCount((n) => n + 1);
      // The document may be closed while its pages are still being looked at.
      const unread = (await scannedPages(pdf).catch(() => [])).filter((n) => !readLines(pdf, n));
      if (unread.length === 0) return;
      const ready = await api.ocrState().then((s) => s.ready, () => false);
      if (live) setScan({ unread, reading: null, ready });
    })();
    return () => {
      live = false;
      drop();
    };
  }, [pdf, itemId]);

  /** Reads the scanned pages, one after another, until done or stopped. */
  const readScan = async () => {
    if (!pdf || !scan || reading.current) return;
    const run = { stop: false };
    reading.current = run;
    let unread = scan.unread;
    let ready = scan.ready;
    try {
      setScan({ unread, reading: 0, ready });
      if (!ready) ready = (await api.prepareOcr()).ready;
      for (const n of scan.unread) {
        if (run.stop) break;
        setScan({ unread, reading: n, ready });
        const size = (await pdf.getPage(n)).getViewport({ scale: 1 });
        const image = await pageImage(pdf, n, Math.min(3, READ_SIZE.width / size.width, READ_SIZE.height / size.height));
        const got = await api.recognizePage(itemId, n, image.width, image.height, image.grey);
        // The page was read and is kept, even if the reading was stopped meanwhile.
        if (reading.current !== run) return;
        setRead(pdf, got);
        setReadCount((c) => c + 1);
        unread = unread.filter((p) => p !== n);
      }
      if (unread.length === 0) toast.success("Scout has read the scan: its text can be selected, and the assistant can quote and mark it.");
    } catch (e) {
      if (reading.current === run) toast.error(`Couldn't read the scan: ${errMsg(e)}`);
    }
    // Another document was opened meanwhile: its state is not this reading's to set.
    if (reading.current !== run) return;
    reading.current = null;
    setScan(unread.length > 0 ? { unread, reading: null, ready } : null);
  };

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
  /** Takes the reader to a place and points at it for a moment. No lines: the top of the page. */
  const pointAt = (onPage: number, rects: Rect[]) => {
    pane.current?.goToPlace(onPage, rects);
    window.clearTimeout(pointing.current);
    setPointer(rects.length > 0 ? { page: onPage, rects, key: Date.now() } : null);
    pointing.current = window.setTimeout(() => setPointer(null), 7000);
  };
  useEffect(() => () => window.clearTimeout(pointing.current), []);
  const goTo = (a: Annotation) => {
    pane.current?.goToAnnotation(a);
    setFlash(a.id);
    window.setTimeout(() => setFlash((f) => (f === a.id ? null : f)), 1600);
  };

  // Opened on one of its notes (found by a search of all notes): the note is shown, in the
  // document and in the list, once both are there.
  const shownNote = useRef<number | null>(null);
  useEffect(() => {
    const a = note != null && pdf && shownNote.current !== note ? annotations.find((x) => x.id === note) : null;
    if (!a) return;
    shownNote.current = a.id;
    setSideOpen(true);
    setTab("notes");
    setFocus(a.id);
    // After the pages have their place.
    window.setTimeout(() => goTo(a), 350);
  }, [note, pdf, annotations]);

  // Looking for words: a moment after the last key, through the whole document. The reader
  // is taken to the first place from the page being read on.
  useEffect(() => {
    if (!pdf || find == null) return;
    if (find.trim().length < FIND_FROM) return setFound(NOWHERE);
    let live = true;
    setFound(null);
    const wait = window.setTimeout(() => {
      void findAll(pdf, find, () => live).then(
        (places) => {
          if (!live) return;
          const first = Math.max(0, places.findIndex((f) => f.page >= page));
          setFound(places);
          setFoundAt(first);
          if (places.length > 0) pane.current?.goToPlace(places[first].page, places[first].rects);
        },
        () => live && setFound(NOWHERE),
      );
    }, 180);
    return () => {
      live = false;
      window.clearTimeout(wait);
    };
    // The page is where the reader is when the words change, not a reason to look again.
  }, [pdf, find]);
  const openFind = () => {
    // What is selected is what is looked for, when it is a few words.
    const selected = window.getSelection()?.toString().replace(/\s+/g, " ").trim() ?? "";
    setFind((f) => (selected.length >= FIND_FROM && selected.length <= 80 ? selected : (f ?? "")));
    requestAnimationFrame(() => {
      findBox.current?.focus();
      findBox.current?.select();
    });
  };
  const closeFind = () => {
    setFind(null);
    setFound(null);
  };
  const stepFind = (dir: 1 | -1) => {
    if (!found?.length) return;
    const next = (foundAt + dir + found.length) % found.length;
    setFoundAt(next);
    pane.current?.goToPlace(found[next].page, found[next].rects);
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const dialog = e.target instanceof Element && e.target.closest("[role=dialog]");
      if ((isMac ? e.metaKey : e.ctrlKey) && !e.altKey && e.key.toLowerCase() === "f" && !dialog) {
        // The web view's own search would look through the whole window.
        e.preventDefault();
        if (pdf) openFind();
      } else if (e.key === "F3" && find != null) {
        e.preventDefault();
        stepFind(e.shiftKey ? -1 : 1);
      } else if (e.key === "Escape" && find != null && !dialog && !(e.target instanceof HTMLTextAreaElement)) {
        e.preventDefault();
        closeFind();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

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
    style: "fill",
    author: "reader",
    page: null,
    quote: "",
    prefix: "",
    suffix: "",
    rects: [],
    strokes: [],
    shapes: [],
    comment: "",
    chatId: null,
    createdAt: 0,
    updatedAt: 0,
    ...patch,
  });
  const reload = () => api.listAnnotations(itemId).then(setAnnotations, () => {});

  /** A line the reader drew: it joins the drawing being made on that page, or starts one. */
  const onStroke = (onPage: number, points: number[]) => {
    const color = pen ?? "pink";
    saving.current = saving.current.then(async () => {
      const same = drawing.current?.page === onPage && drawing.current.color === color ? drawing.current : null;
      const keep = async (into: typeof same) => {
        const saved = await api.saveAnnotation(blank({ id: into?.id ?? 0, kind: "drawing", page: onPage, color, strokes: [...(into?.strokes ?? []), points] }));
        drawing.current = { id: saved.id, page: onPage, color, strokes: saved.strokes };
      };
      try {
        // The drawing may have been deleted meanwhile: the line then starts a new one.
        await keep(same).catch((e) => (same ? keep(null) : Promise.reject(e)));
      } catch (e) {
        toast.error(`Couldn't save the drawing: ${errMsg(e)}`);
      }
      await reload();
    });
  };
  /** Takes back the last line of the drawing being made. */
  const undoStroke = () => {
    saving.current = saving.current.then(async () => {
      const cur = drawing.current;
      if (!cur) return;
      try {
        if (cur.strokes.length <= 1) {
          await api.deleteAnnotation(cur.id);
          drawing.current = null;
        } else {
          const saved = await api.saveAnnotation(blank({ id: cur.id, kind: "drawing", page: cur.page, color: cur.color, strokes: cur.strokes.slice(0, -1) }));
          drawing.current = { ...cur, strokes: saved.strokes };
        }
      } catch {
        drawing.current = null;
      }
      await reload();
    });
  };
  const takePen = (color: HighlightColor | null) => {
    if (color !== pen) drawing.current = null;
    setPen(color);
    if (color) {
      window.getSelection()?.removeAllRanges();
      setMenu(null);
    }
  };
  // While drawing: Escape puts the pen down, Ctrl+Z takes back a line.
  useEffect(() => {
    if (!pen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        takePen(null);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !(e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement)) {
        e.preventDefault();
        undoStroke();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });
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
  const change = async (a: Annotation, patch: { color?: HighlightColor; style?: MarkStyle; comment?: string }) => {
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
      if (drawing.current?.id === a.id) drawing.current = null;
      toast(a.kind === "highlight" ? "Highlight removed" : a.kind === "drawing" ? "Drawing removed" : a.kind === "diagram" ? "Diagram removed" : "Note deleted", {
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

  /** Removes the marks an answer made, all of them at once. */
  const undoMarks = async (chatId: number) => {
    try {
      const made = (await api.listAnnotations(itemId)).filter((a) => a.chatId === chatId && a.author === "assistant");
      for (const a of made) await api.deleteAnnotation(a.id);
      if (made.length > 0) toast(made.length === 1 ? "Removed the assistant's mark" : `Removed the assistant's ${made.length} marks`);
    } catch (e) {
      toast.error(errMsg(e));
    }
    await reload();
  };

  /** A diagram dragged to another place on its page. */
  const moveDiagram = useCallback((a: Annotation, dx: number, dy: number) => {
    if (!a.rects[0]) return;
    const there = { ...a, shapes: moved(a.shapes, a.rects[0], dx, dy) };
    api.saveAnnotation(there).then(
      (saved) => setAnnotations((list) => list.map((x) => (x.id === saved.id ? saved : x))),
      (e) => toast.error(`Couldn't move the diagram: ${errMsg(e)}`),
    );
  }, []);

  /** Draws a diagram on its page (the one being read, when it names none) where the page has
   *  room for it, as the assistant's. `others`: what is on the document already. */
  const drawDiagram = async (a: DocAction, chatId: number, others: Annotation[]): Promise<{ mark: Annotation; free: boolean } | null> => {
    if (!pdf || !a.drawing) return null;
    const onPage = Math.min(pdf.numPages, Math.max(1, a.page ?? page));
    const size = (await pdf.getPage(onPage)).getViewport({ scale: 1 });
    const taken = others.filter((x) => x.page === onPage && (x.kind === "drawing" || x.kind === "diagram")).flatMap((x) => x.rects);
    const spot = await findSpot(pdf, onPage, a.drawing, taken);
    const shapes = place(a.drawing, spot, size.width, size.height);
    const mark = await api.saveAnnotation({ ...blank({ kind: "diagram", page: onPage, shapes, comment: a.diagram?.title || a.note }), author: "assistant", chatId });
    return { mark, free: spot.free };
  };

  /** Shows the model each diagram an answer drew, as a picture of where it lies on the page,
   *  once. A diagram it describes again is drawn again in place of the first. */
  const lookAt = async (chatId: number, actions: DocAction[], placed: { index: number; mark: Annotation }[]) => {
    if (!pdf) return;
    setLooking(chatId);
    let now = actions;
    try {
      for (const { index, mark } of placed) {
        if (actions[index].drawing?.looked || mark.page == null) continue;
        const seen = await api.lookAtDiagram(itemId, chatId, index, await picture(pdf, mark.page, mark.shapes, mark.rects[0]));
        now = now.map((a, i) => (i === index ? seen : a));
        const kept = now;
        setRedone((r) => ({ ...r, [chatId]: kept }));
        if (seen.drawing?.looked !== "corrected") continue;
        // Unless the reader removed the diagram meanwhile.
        const others = await api.listAnnotations(itemId);
        if (!others.some((x) => x.id === mark.id)) continue;
        await api.deleteAnnotation(mark.id);
        await drawDiagram({ ...seen, page: mark.page }, chatId, others.filter((x) => x.id !== mark.id));
        toast("The model looked at its diagram and drew it again.");
      }
    } catch {
      // The diagram stands as Scout checked it.
    } finally {
      setLooking(null);
      await reload();
    }
  };

  /** Does on the document what an answer asks for: goes to the place it shows, and makes the
   *  marks and diagrams the reader asked the assistant for. `again`: the marks only, after
   *  they were undone. */
  const act = async (m: ChatMessage, again = false) => {
    if (!pdf || acting) return;
    setActing(true);
    let shown: { page: number; rects: Rect[] } | null = null;
    let marked: { page: number; rects: Rect[] } | null = null;
    let lost = 0;
    let made = 0;
    let crowded = 0;
    const actions = redone[m.id] ?? m.actions ?? [];
    const placed: { index: number; mark: Annotation }[] = [];
    const others = [...annotations];
    try {
      for (const [index, a] of actions.entries()) {
        if (a.kind === "diagram") {
          const put = await drawDiagram(a, m.id, others);
          if (!put) continue;
          others.push(put.mark);
          placed.push({ index, mark: put.mark });
          if (!put.free) crowded++;
          made++;
          marked ??= { page: put.mark.page ?? 1, rects: put.mark.rects };
          continue;
        }
        const place = a.quote ? await locate(pdf, a.page, a.quote, a.until, a.target) : null;
        if (a.quote && !place) lost++;
        if (a.kind === "show") {
          if (!again) shown ??= place ?? (a.page ? { page: a.page, rects: [] } : null);
          continue;
        }
        // A note stays on its page when its passage is not found; a mark needs the passage.
        let mark: Annotation;
        if (a.kind === "note") mark = blank({ kind: "note", page: place?.page ?? a.page, quote: place?.quote ?? "", prefix: place?.prefix ?? "", suffix: place?.suffix ?? "", rects: place?.rects ?? [], comment: a.note });
        else if (place) mark = blank({ ...place, style: a.kind === "highlight" ? "fill" : a.kind, color: a.color || "yellow", comment: a.note });
        else continue;
        await api.saveAnnotation({ ...mark, author: "assistant", chatId: m.id });
        made++;
        if (place) marked ??= place;
      }
    } catch (e) {
      toast.error(`Couldn't mark the document: ${errMsg(e)}`);
    } finally {
      setActing(false);
    }
    if (made > 0) await reload();
    const to = shown ?? marked;
    if (to) pointAt(to.page, to.rects);
    if (made > 0) toast(made === 1 ? "The assistant made 1 mark on the document" : `The assistant made ${made} marks on the document`, { action: { label: "Undo", onClick: () => void undoMarks(m.id) } });
    if (lost > 0) toast.warning(lost === 1 ? "A passage the answer names was not found in the document." : `${lost} passages the answer names were not found in the document.`);
    if (crowded > 0) toast.warning("The page has no free space for the diagram: it lies over part of the page. Drag it to where it is least in the way, or delete it in the Notes tab.", { duration: 9000 });
    if (!again && lookOn && placed.length > 0) void lookAt(m.id, actions, placed);
  };

  /** Goes to what one of an answer's actions is about. */
  const showAction = async (a: DocAction, chatId: number, actions: DocAction[]) => {
    if (!pdf) return;
    if (a.kind === "diagram") {
      // The diagrams of an answer are on the document in the order it describes them.
      const mark = annotations.filter((x) => x.chatId === chatId && x.kind === "diagram")[actions.filter((x) => x.kind === "diagram").indexOf(a)];
      if (mark) goTo(mark);
      else toast("That diagram is not on the document any more.");
      return;
    }
    if (!a.quote && !a.page) return setTab("notes");
    const place = a.quote ? await locate(pdf, a.page, a.quote, a.until, a.target) : null;
    if (place) return pointAt(place.page, place.rects);
    if (a.page) pointAt(a.page, []);
    if (a.quote) toast(a.page ? `Those words were not found in the document. This is page ${a.page}, the one the answer names.` : "Those words were not found in the document.");
  };

  /** The next size up or down from the one on screen, which may be the fitted one. */
  const step = (dir: 1 | -1) => {
    const next = dir > 0 ? ZOOMS.find((z) => z > scale + 0.01) : [...ZOOMS].reverse().find((z) => z < scale - 0.01);
    if (next) setZoom(next);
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
            {pen && (
              <div data-pen-bar className="flex items-center gap-1.5 rounded-md border border-border px-1.5 py-1">
                {HIGHLIGHT_COLORS.map((c) => (
                  <button key={c.color} aria-label={`Draw in ${c.label.toLowerCase()}`} title={`Draw in ${c.label.toLowerCase()}`} aria-pressed={pen === c.color} onClick={() => takePen(c.color)} className={cx("h-3.5 w-3.5 rounded-full ring-offset-1 ring-offset-bg transition-opacity", pen === c.color ? "ring-1 ring-fg" : "opacity-50 hover:opacity-100")} style={{ background: c.ink }} />
                ))}
                <Tip label="Take back the last line (Ctrl+Z)">
                  <button aria-label="Take back the last line" className="ml-0.5 flex h-5 w-5 items-center justify-center rounded text-muted hover:bg-hover hover:text-fg" onClick={undoStroke}>
                    <Undo2 size={13} />
                  </button>
                </Tip>
              </div>
            )}
            <Tip label={pen ? "Stop drawing (Esc)" : "Draw on the page"}>
              <button aria-label="Draw on the page" aria-pressed={!!pen} className={cx(iconBtn, pen && "bg-hover text-fg")} onClick={() => takePen(pen ? null : "pink")}>
                <Pencil size={14} />
              </button>
            </Tip>
            <Tip label={`Find in the document (${MOD}+F)`}>
              <button aria-label="Find in the document" aria-pressed={find != null} className={cx(iconBtn, find != null && "bg-hover text-fg")} onClick={() => (find == null ? openFind() : closeFind())}>
                <Search size={14} />
              </button>
            </Tip>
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
            <div className="flex h-full flex-col">
              {scan && (
                <ScanBar
                  scan={scan}
                  pages={pages}
                  onRead={() => void readScan()}
                  onStop={() => {
                    if (reading.current) reading.current.stop = true;
                    setScan((s) => s && { ...s, stopping: true });
                  }}
                />
              )}
              <div className="relative min-h-0 flex-1">
                {find != null && <FindBar box={findBox} words={find} found={found} at={foundAt} unread={scan?.unread.length ?? 0} onWords={setFind} onStep={stepFind} onClose={closeFind} />}
                <PdfPane
                  ref={pane}
                  pdf={pdf}
                  scale={scale}
                  annotations={annotations}
                  flash={flash}
                  pointer={pointer}
                  found={find != null && found ? found : NOWHERE}
                  foundAt={foundAt}
                  pen={pen}
                  read={read}
                  onPage={onPage}
                  onFit={onFit}
                  onStroke={onStroke}
                  onMove={moveDiagram}
                  startPage={page}
                  onPick={(a) => (setSideOpen(true), setTab("notes"), setFocus(a.id))}
                />
              </div>
            </div>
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
                <AskPanel
                  item={item}
                  costHint={costHint}
                  variant="panel"
                  context={context}
                  onClearContext={clearContext}
                  onPage={goToPage}
                  onSaveNote={(m, q) => void saveAnswer(m, q)}
                  onBusy={setAnswering}
                  view={pdf ? { page, pages } : null}
                  onAnswer={(m) => void act(m)}
                  renderActions={(m) => (
                    <AnswerActions
                      pdf={pdf}
                      read={read}
                      actions={redone[m.id] ?? m.actions ?? []}
                      made={annotations.filter((a) => a.chatId === m.id && a.author === "assistant").length}
                      diagrams={annotations.filter((a) => a.chatId === m.id && a.kind === "diagram")}
                      looking={looking === m.id}
                      busy={acting}
                      onShow={(a) => void showAction(a, m.id, redone[m.id] ?? m.actions ?? [])}
                      onUndo={() => void undoMarks(m.id)}
                      onAgain={() => void act(m, true)}
                    />
                  )}
                />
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

const DID: Record<DocAction["kind"], string> = { show: "Shown", highlight: "Highlighted", underline: "Underlined", strike: "Struck through", box: "Boxed", circle: "Circled", arrow: "Arrow", note: "Note", diagram: "Diagram" };

/** What there is to say of a diagram under the answer that drew it: what it is made of, what
 *  Scout's check found, and what the model made of the picture. */
function diagramLine(a: DocAction, looking: boolean): string {
  const d = a.drawing;
  if (!d) return "";
  const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  const crossed = d.crossings > 0 ? `, connectors cross ${d.crossings === 1 ? "once" : `${d.crossings} times`}` : "";
  const checked = d.problems.length === 0 ? `Scout's check found nothing wrong${crossed}.` : `Scout's check found ${count(d.problems.length, "fault")}${crossed}.`;
  const looked = d.looked === "confirmed" ? " The model looked at it and confirmed it." : d.looked === "corrected" ? " The model looked at it and described it again: this is its second drawing." : d.looked === "unclear" ? " The model was shown it and gave no clear verdict." : looking ? " The model is looking at it…" : "";
  return `${count(d.blocks, "block")}, ${count(d.connectors, "connector")}. ${checked}${looked}`;
}
const WHOLE: Record<DocAction["target"], string> = { "": "", figure: "the figure", table: "the table", equation: "the equation" };
const SWATCH: Partial<Record<DocAction["kind"], string>> = {
  highlight: "h-2.5 w-3 rounded-[2px]",
  underline: "h-0 w-3 border-b-2",
  strike: "h-0 w-3 border-b-2",
  box: "h-2.5 w-3 rounded-[2px] border-[1.5px]",
  circle: "h-2.5 w-3 rounded-full border-[1.5px]",
};

/** The words looked for in the document, how many places they are at, and the way from one
 *  to the next. `unread`: scanned pages Scout has not read, which cannot be searched. */
function FindBar({
  box,
  words,
  found,
  at,
  unread,
  onWords,
  onStep,
  onClose,
}: {
  box: RefObject<HTMLInputElement | null>;
  words: string;
  found: Found[] | null;
  at: number;
  unread: number;
  onWords: (words: string) => void;
  onStep: (dir: 1 | -1) => void;
  onClose: () => void;
}) {
  const asked = words.trim().length >= FIND_FROM;
  const none = asked && found?.length === 0;
  const step = "flex h-6 w-6 items-center justify-center rounded text-muted transition-colors hover:bg-hover hover:text-fg disabled:opacity-40 disabled:hover:bg-transparent";
  return (
    <div data-find-bar className="absolute right-6 top-3 z-20 rounded-lg border border-border bg-elevated shadow-pop animate-scale-in">
      <div className="flex items-center gap-0.5 p-1 pl-2.5">
        <Search size={13} className="shrink-0 text-faint" />
        <input
          ref={box}
          aria-label="Find in the document"
          value={words}
          onChange={(e) => onWords(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter") return;
            e.preventDefault();
            onStep(e.shiftKey ? -1 : 1);
          }}
          placeholder="Find in the document"
          className="mx-1.5 h-6 w-44 bg-transparent text-[12.5px] text-fg placeholder:text-faint focus:outline-none"
        />
        <span data-find-count className={cx("min-w-16 whitespace-nowrap pr-1 text-right font-mono text-[11px] tabular-nums", none ? "text-warn" : "text-muted")}>
          {!asked ? "" : !found ? "…" : none ? "Not found" : `${at + 1} / ${found.length}`}
        </span>
        <button aria-label="Previous place" title="Previous (Shift+Enter)" className={step} disabled={!found?.length} onClick={() => onStep(-1)}>
          <ChevronUp size={14} />
        </button>
        <button aria-label="Next place" title="Next (Enter)" className={step} disabled={!found?.length} onClick={() => onStep(1)}>
          <ChevronDown size={14} />
        </button>
        <button aria-label="Stop looking" title="Close (Esc)" className={step} onClick={onClose}>
          <X size={14} />
        </button>
      </div>
      {none && unread > 0 && <div className="max-w-[330px] border-t border-border px-2.5 py-1.5 text-[11.5px] leading-snug text-muted">{unread === 1 ? "1 page is a scan" : `${unread} pages are scans`} Scout has not read: there is no text to look through on {unread === 1 ? "it" : "them"} yet.</div>}
    </div>
  );
}

/** Says that a document is a scan, and has Scout read it when the reader wants that. */
function ScanBar({ scan, pages, onRead, onStop }: { scan: Scan; pages: number; onRead: () => void; onStop: () => void }) {
  return (
    <div data-scan-bar className="flex shrink-0 items-center gap-3 border-b border-border bg-surface px-4 py-2 text-[12.5px] text-muted">
      <ScanText size={15} className="shrink-0 text-fg" />
      {scan.reading == null ? (
        <>
          <span className="min-w-0 flex-1">
            {scan.unread.length === pages ? "This document is a scan" : scan.unread.length === 1 ? "1 page of this document is a scan" : `${scan.unread.length} pages of this document are scans`}: pictures of pages, with no text to select, search or quote. Scout can read {scan.unread.length === 1 ? "it" : "them"} on this computer{scan.ready ? "" : " (it downloads 12 MB for that, once)"}.
          </span>
          <Button size="sm" variant="outline" onClick={onRead}>
            Read the text
          </Button>
        </>
      ) : (
        <>
          <span className="flex min-w-0 flex-1 items-center gap-2">
            <Spinner className="h-3 w-3" />
            {scan.stopping ? "Stopping after this page…" : scan.reading === 0 ? "Getting ready to read…" : `Reading page ${scan.reading} of ${pages}…`}
          </span>
          <Button size="sm" variant="ghost" disabled={scan.stopping} onClick={onStop}>
            Stop
          </Button>
        </>
      )}
    </div>
  );
}

/** What an answer did on the document: each place a click away, its marks undone in one go. */
function AnswerActions({
  pdf,
  read,
  actions,
  made,
  diagrams,
  looking,
  busy,
  onShow,
  onUndo,
  onAgain,
}: {
  pdf: PdfDoc | null;
  /** Changes when Scout has read more of a scan: places are looked for again. */
  read: number;
  actions: DocAction[];
  /** How many of its marks are on the document now. */
  made: number;
  /** The diagrams of it that are on the document, in the order it drew them. */
  diagrams: Annotation[];
  /** The model is being shown a diagram of it. */
  looking: boolean;
  busy: boolean;
  onShow: (a: DocAction) => void;
  onUndo: () => void;
  onAgain: () => void;
}) {
  // Where each passage is in this document: the page can be another than the answer says, and
  // the words may not be there at all. Null while looking.
  const [places, setPlaces] = useState<(Passage | null)[] | null>(null);
  useEffect(() => {
    if (!pdf) return;
    let live = true;
    void Promise.all(actions.map((a) => (a.quote ? locate(pdf, a.page, a.quote, a.until, a.target).catch(() => null) : null))).then((found) => live && setPlaces(found));
    return () => {
      live = false;
    };
  }, [pdf, actions, read]);
  if (actions.length === 0) return null;
  const diagramOf = (a: DocAction) => diagrams[actions.filter((x) => x.kind === "diagram").indexOf(a)];
  const pageOf = (a: DocAction, i: number) => (a.kind === "diagram" ? (diagramOf(a)?.page ?? a.page) : (places?.[i]?.page ?? a.page));
  const missing = (a: DocAction, i: number) => !!a.quote && places != null && !places[i];
  const marks = actions.some((a) => a.kind !== "show");
  const link = "underline decoration-border-strong underline-offset-2 hover:text-fg disabled:opacity-50";
  return (
    <div data-answer-actions className="mt-2 rounded-md border border-border bg-subtle/50 p-1 text-[11.5px] leading-snug">
      {actions.map((a, i) => (
        <button key={i} title="Show it in the document" onClick={() => onShow(a)} className="flex w-full items-start gap-1.5 rounded px-1.5 py-1 text-left text-muted transition-colors hover:bg-hover hover:text-fg">
          <span className="mt-[3px] flex h-3 w-3 shrink-0 items-center justify-center">
            {a.kind === "show" ? (
              <MapPin size={12} />
            ) : a.kind === "note" ? (
              <StickyNote size={12} />
            ) : a.kind === "diagram" ? (
              <Workflow size={12} />
            ) : a.kind === "arrow" ? (
              <ArrowRight size={12} strokeWidth={2.5} style={{ color: inkCss(a.color || "yellow") }} />
            ) : (
              <span className={cx("block", SWATCH[a.kind])} style={a.kind === "highlight" ? { background: colorCss(a.color || "yellow") } : { borderColor: inkCss(a.color || "yellow") }} />
            )}
          </span>
          <span className="min-w-0 flex-1">
            <span className="font-medium text-fg">
              {DID[a.kind]}
              {pageOf(a, i) ? ` · p. ${pageOf(a, i)}` : ""}
              {a.target && places?.[i] ? ` · ${WHOLE[a.target]}` : ""}
            </span>
            {a.quote && (
              <span className="line-clamp-2">
                “{a.quote}
                {a.until ? ` … ${a.until}` : ""}”
              </span>
            )}
            {a.kind === "diagram" && (
              <span data-diagram-line className="block">
                {a.diagram?.title ? `${a.diagram.title}. ` : ""}
                {diagramLine(a, looking)}
              </span>
            )}
            {a.kind === "diagram" && (a.drawing?.problems.length ?? 0) > 0 && (
              <span className="line-clamp-3 text-warn" title={a.drawing?.problems.join("\n")}>
                {a.drawing?.problems[0]}
              </span>
            )}
            {a.note && <span className="line-clamp-2 text-fg/80">{a.note}</span>}
            {missing(a, i) && <span className="block text-warn">Not found in the document</span>}
          </span>
        </button>
      ))}
      {marks && (
        <div className="mt-0.5 flex items-center gap-2 border-t border-border px-1.5 pb-0.5 pt-1.5 text-faint">
          {made > 0 ? (
            <>
              <span>{made === 1 ? "1 mark on the document" : `${made} marks on the document`}</span>
              <button className={link} disabled={busy} onClick={onUndo}>
                Undo
              </button>
            </>
          ) : (
            <>
              <span>{busy ? "Marking…" : "Nothing of this is marked on the document"}</span>
              {!busy && (
                <button className={link} onClick={onAgain}>
                  Mark it
                </button>
              )}
            </>
          )}
        </div>
      )}
    </div>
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

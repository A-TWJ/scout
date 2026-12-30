// The pages of a PDF, one under the other. Only the pages near what is on screen are drawn;
// the others keep their place as blank sheets of the right size.

import { memo, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type Ref } from "react";
import type { Annotation, HighlightColor, PageWord } from "../../lib/types";
import { cx } from "../../components/ui";
import { ArrowBigRight } from "lucide-react";
import { DIAGRAM_FONT, PAPER, PAPER_EDGE, drawn as drawnOf, frame } from "./diagram";
import { colorCss, frames, inkCss, isScanned, pdfjs, readLines, type Found, type PdfDoc, type Rect } from "./pdf";

export interface PdfPaneHandle {
  /** Brings a page to the top of the view. */
  goToPage: (page: number, smooth?: boolean) => void;
  /** Brings a highlight into view. */
  goToAnnotation: (a: Annotation) => void;
  /** Brings a place on a page into view: the lines of a passage, or the top of the page. */
  goToPlace: (page: number, rects: Rect[]) => void;
}

/** A place the assistant points at for a moment. `key` changes with every pointing. */
export interface Pointer {
  page: number;
  rects: Rect[];
  key: number;
}

interface Size {
  w: number;
  h: number;
}

/** Sharpness of the page images: the screen's own density, capped so a long zoomed page
 *  does not take hundreds of megabytes. */
const MAX_DENSITY = 2;
/** Pages this far outside the view (in pixels) are still kept drawn. */
const KEEP_DRAWN = "1400px 0px";
const GAP = 16;
/** The width of a line drawn by hand, in PDF points. */
const PEN_WIDTH = 1.6;
/** Points kept of one line drawn by hand. */
const MAX_POINTS = 1500;
/** A page where a search found nothing. */
const NOTHING: { rects: Rect[]; current: boolean }[] = [];

export function PdfPane({
  pdf,
  scale,
  annotations,
  flash,
  pointer,
  found,
  foundAt,
  pen,
  read,
  onPage,
  onPick,
  onFit,
  onStroke,
  onMove,
  startPage,
  ref,
}: {
  pdf: PdfDoc;
  /** CSS pixels per PDF point. */
  scale: number;
  annotations: Annotation[];
  /** A highlight to draw attention to for a moment. */
  flash: number | null;
  /** A place being pointed at. */
  pointer: Pointer | null;
  /** Where the words the reader searches for are, and which of the places they are at now. */
  found: Found[];
  foundAt: number;
  /** Set while the reader draws by hand: the colour of the pen. */
  pen: HighlightColor | null;
  /** Changes whenever Scout has read another scanned page, so its text can be laid over it. */
  read: number;
  /** The page most of the view shows, as the reader scrolls. */
  onPage: (page: number) => void;
  /** A click on a highlight. */
  onPick: (a: Annotation) => void;
  /** The width available for a page, and the width of the first page in PDF points. */
  onFit: (available: number, pageWidth: number) => void;
  /** A line drawn by hand on a page, as [x, y, x, y, …] in fractions of the page. */
  onStroke: (page: number, points: number[]) => void;
  /** A diagram dragged on its page, by this part of the page each way. */
  onMove: (a: Annotation, dx: number, dy: number) => void;
  startPage: number;
  ref: Ref<PdfPaneHandle>;
}) {
  const scroller = useRef<HTMLDivElement>(null);
  const [sizes, setSizes] = useState<Record<number, Size>>({});
  const [first, setFirst] = useState<Size | null>(null);
  const [near, setNear] = useState<Set<number>>(new Set());
  const pages = pdf.numPages;

  // The first page's size stands in for the others until each is opened.
  useEffect(() => {
    let live = true;
    void pdf.getPage(1).then((p) => {
      const v = p.getViewport({ scale: 1 });
      if (live) setFirst({ w: v.width, h: v.height });
    });
    return () => {
      live = false;
    };
  }, [pdf]);

  // Tell the view how wide a page may be, now and whenever the pane is resized.
  useEffect(() => {
    const el = scroller.current;
    if (!el || !first) return;
    const report = () => onFit(el.clientWidth - 48, first.w);
    report();
    const ro = new ResizeObserver(report);
    ro.observe(el);
    return () => ro.disconnect();
  }, [first, onFit]);

  // Which pages are on or near the screen.
  useEffect(() => {
    const root = scroller.current;
    if (!root || !first) return;
    const io = new IntersectionObserver(
      (entries) =>
        setNear((old) => {
          const next = new Set(old);
          for (const e of entries) {
            const n = Number((e.target as HTMLElement).dataset.page);
            if (e.isIntersecting) next.add(n);
            else next.delete(n);
          }
          return next;
        }),
      { root, rootMargin: KEEP_DRAWN },
    );
    root.querySelectorAll("[data-page]").forEach((el) => io.observe(el));
    return () => io.disconnect();
  }, [first, pages]);

  const pageEl = (n: number) => scroller.current?.querySelector<HTMLElement>(`[data-page="${n}"]`) ?? null;

  const goToPlace = (page: number, rects: Rect[]) => {
    const el = pageEl(Math.min(pages, Math.max(1, page)));
    if (!el || !scroller.current) return;
    if (rects.length === 0) return scroller.current.scrollTo({ top: el.offsetTop - GAP, behavior: "smooth" });
    const top = Math.min(...rects.map((r) => r[1]), 1);
    scroller.current.scrollTo({ top: el.offsetTop + top * el.offsetHeight - scroller.current.clientHeight / 3, behavior: "smooth" });
  };
  useImperativeHandle(ref, () => ({
    goToPage: (page, smooth = true) => {
      const el = pageEl(Math.min(pages, Math.max(1, page)));
      if (el && scroller.current) scroller.current.scrollTo({ top: el.offsetTop - GAP, behavior: smooth ? "smooth" : "auto" });
    },
    goToAnnotation: (a) => {
      if (a.page) goToPlace(a.page, a.rects);
    },
    goToPlace,
  }));

  // Open where the reader left off, once the sheets have their size.
  const opened = useRef(false);
  useLayoutEffect(() => {
    if (opened.current || !first) return;
    opened.current = true;
    const el = startPage > 1 ? pageEl(startPage) : null;
    if (el && scroller.current) scroller.current.scrollTop = el.offsetTop - GAP;
  });

  // The page under the middle of the view is the one being read.
  const onScroll = () => {
    const root = scroller.current;
    if (!root) return;
    const mid = root.scrollTop + root.clientHeight / 2;
    for (const el of root.querySelectorAll<HTMLElement>("[data-page]")) {
      if (el.offsetTop + el.offsetHeight >= mid) {
        onPage(Number(el.dataset.page));
        return;
      }
    }
  };

  const onSize = useCallback((n: number, size: Size) => {
    setSizes((old) => (old[n]?.w === size.w && old[n]?.h === size.h ? old : { ...old, [n]: size }));
  }, []);
  const foundOn = new Map<number, { rects: Rect[]; current: boolean }[]>();
  found.forEach((f, i) => {
    const list = foundOn.get(f.page) ?? [];
    list.push({ rects: f.rects, current: i === foundAt });
    foundOn.set(f.page, list);
  });

  return (
    <div ref={scroller} onScroll={onScroll} className="h-full overflow-auto bg-subtle px-6 py-4" data-pdf-pane>
      {first &&
        Array.from({ length: pages }, (_, i) => i + 1).map((n) => (
          <PdfPage
            key={n}
            pdf={pdf}
            n={n}
            scale={scale}
            size={sizes[n] ?? first}
            draw={near.has(n)}
            marks={annotations.filter((a) => a.page === n && a.kind !== "note")}
            flash={flash}
            pointer={pointer?.page === n ? pointer : null}
            found={foundOn.get(n) ?? NOTHING}
            pen={pen}
            read={read}
            onSize={onSize}
            onPick={onPick}
            onStroke={onStroke}
            onMove={onMove}
          />
        ))}
    </div>
  );
}

let ruler: CanvasRenderingContext2D | null = null;

/** Lays the words Scout read on a scanned page over its image, so they can be selected like
 *  the text of any other page. `size`: the page in PDF points. */
function layRead(layer: HTMLElement, lines: PageWord[][], size: Size) {
  ruler ??= document.createElement("canvas").getContext("2d");
  if (ruler) ruler.font = "100px sans-serif";
  const nodes: Node[] = [];
  for (const line of lines) {
    line.forEach((w, i) => {
      const span = document.createElement("span");
      // The space after a word is part of it, so that what is selected reads as words.
      span.textContent = i + 1 < line.length ? `${w.text} ` : w.text;
      const height = w.h * size.h;
      const natural = ((ruler?.measureText(w.text).width ?? 0) * height) / 100;
      span.style.left = `${w.x * 100}%`;
      span.style.top = `${w.y * 100}%`;
      span.style.fontFamily = "sans-serif";
      span.style.setProperty("--font-height", `${height}px`);
      span.style.setProperty("--scale-x", String(natural > 0 ? (w.w * size.w) / natural : 1));
      nodes.push(span);
    });
    const br = document.createElement("br");
    br.setAttribute("role", "presentation");
    nodes.push(br);
  }
  layer.replaceChildren(...nodes);
  layer.dataset.read = "true";
}

/** A line drawn by hand as the path of an SVG whose box is the page (0 to 1 both ways): through
 *  the middle of each stretch, so it bends where the hand did and has no corners. */
function strokePath(p: number[]): string {
  if (p.length < 4) return "";
  let d = `M${p[0]} ${p[1]}`;
  for (let i = 2; i < p.length - 2; i += 2) d += ` Q${p[i]} ${p[i + 1]} ${(p[i] + p[i + 2]) / 2} ${(p[i + 1] + p[i + 3]) / 2}`;
  return `${d} L${p[p.length - 2]} ${p[p.length - 1]}`;
}

/** A diagram the assistant drew, where it lies on its page: paper under it, then its connectors,
 *  blocks and words. The page is `size` points. It can be dragged to another place on the page. */
const Diagram = memo(function Diagram({ a, size, lit, onMove }: { a: Annotation; size: Size; lit: boolean; onMove: (a: Annotation, dx: number, dy: number) => void }) {
  const parts = useMemo(() => drawnOf(a.shapes, size.w, size.h), [a.shapes, size.w, size.h]);
  const under = a.rects[0] ? frame(a.rects[0], size.w, size.h) : null;
  // While it is dragged: how far, in points of the page.
  const [drag, setDrag] = useState<{ x: number; y: number } | null>(null);
  const from = useRef<{ x: number; y: number; scale: number } | null>(null);
  const down = (e: React.PointerEvent<SVGRectElement>) => {
    const box = e.currentTarget.ownerSVGElement?.getBoundingClientRect();
    if (e.button !== 0 || !box) return;
    e.currentTarget.setPointerCapture?.(e.pointerId);
    from.current = { x: e.clientX, y: e.clientY, scale: size.w / box.width };
  };
  const move = (e: React.PointerEvent<SVGRectElement>) => {
    const f = from.current;
    if (!f) return;
    const [x, y] = [(e.clientX - f.x) * f.scale, (e.clientY - f.y) * f.scale];
    // A click that trembles is no drag.
    if (drag || Math.hypot(x, y) > 3) setDrag({ x, y });
  };
  const up = (e: React.PointerEvent<SVGRectElement>) => {
    from.current = null;
    if (drag && e.type !== "pointercancel") onMove(a, drag.x / size.w, drag.y / size.h);
    // Where it was dropped is where it is, once it comes back saved.
    window.setTimeout(() => setDrag(null), drag ? 400 : 0);
  };
  useEffect(() => setDrag(null), [a.shapes]);
  return (
    <svg data-diagram={a.id} viewBox={`0 0 ${size.w} ${size.h}`} className={cx("pointer-events-none absolute inset-0 z-[2] h-full w-full", lit && "animate-pulse")}>
      <g transform={drag ? `translate(${drag.x} ${drag.y})` : undefined}>
      {under && (
        <rect
          x={under.x}
          y={under.y}
          width={under.w}
          height={under.h}
          rx={4}
          fill={PAPER}
          stroke={lit || drag ? "rgba(0,0,0,0.4)" : PAPER_EDGE}
          strokeWidth={0.75}
          className={cx("pointer-events-auto", drag ? "cursor-grabbing" : "cursor-grab")}
          onPointerDown={down}
          onPointerMove={move}
          onPointerUp={up}
          onPointerCancel={up}
        >
          <title>Drag to move the diagram</title>
        </rect>
      )}
      {parts.map((d) => (
        <g key={d.key}>
          {d.path && <path d={d.path} fill={d.fill} stroke={d.stroke} strokeWidth={d.width} strokeDasharray={d.dash} strokeLinecap={d.round ? "round" : "butt"} strokeLinejoin="round" />}
          {d.text?.lines.map((line, k) => (
            <text key={k} x={d.text?.x} y={(d.text?.y ?? 0) + k * (d.text?.step ?? 0)} fontSize={d.text?.font} fontFamily={DIAGRAM_FONT} fontWeight={d.text?.bold ? 600 : 400} textAnchor="middle" fill={d.text?.color}>
              {line}
            </text>
          ))}
        </g>
      ))}
      </g>
    </svg>
  );
});

const PdfPage = memo(function PdfPage({
  pdf,
  n,
  scale,
  size,
  draw,
  marks,
  flash,
  pointer,
  found,
  pen,
  read,
  onSize,
  onPick,
  onStroke,
  onMove,
}: {
  pdf: PdfDoc;
  n: number;
  scale: number;
  size: Size;
  draw: boolean;
  marks: Annotation[];
  flash: number | null;
  pointer: Pointer | null;
  found: { rects: Rect[]; current: boolean }[];
  pen: HighlightColor | null;
  read: number;
  onSize: (n: number, size: Size) => void;
  onPick: (a: Annotation) => void;
  onStroke: (page: number, points: number[]) => void;
  onMove: (a: Annotation, dx: number, dy: number) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [failed, setFailed] = useState(false);
  // The line being drawn by hand, until the pen is lifted.
  const [line, setLine] = useState<number[] | null>(null);
  const drawing = useRef<number[] | null>(null);

  useEffect(() => {
    const c = canvas.current;
    const layer = text.current;
    if (!draw || !c || !layer) return;
    let stopped = false;
    let rendering: { cancel: () => void; promise: Promise<unknown> } | null = null;
    let textLayer: { cancel: () => void } | null = null;
    void (async () => {
      try {
        const page = await pdf.getPage(n);
        if (stopped) return;
        const viewport = page.getViewport({ scale });
        const pageSize = { w: viewport.width / scale, h: viewport.height / scale };
        onSize(n, pageSize);
        const density = Math.min(window.devicePixelRatio || 1, MAX_DENSITY);
        c.width = Math.floor(viewport.width * density);
        c.height = Math.floor(viewport.height * density);
        rendering = page.render({ canvas: c, viewport, transform: density === 1 ? undefined : [density, 0, 0, density, 0, 0] });
        await rendering.promise;
        if (stopped) return;
        layer.replaceChildren();
        delete layer.dataset.read;
        const tl = new pdfjs.TextLayer({ textContentSource: page.streamTextContent(), container: layer, viewport });
        textLayer = tl;
        await tl.render();
        // A scanned page has no text of its own: what Scout read on it stands in.
        const lines = readLines(pdf, n);
        if (!stopped && lines && (await isScanned(pdf, n)) && !stopped) layRead(layer, lines, pageSize);
        setFailed(false);
      } catch (e) {
        // A cancelled drawing (the page scrolled away, the zoom changed) is no failure.
        if (!stopped && (e as { name?: string })?.name !== "RenderingCancelledException") setFailed(true);
      }
    })();
    return () => {
      stopped = true;
      rendering?.cancel();
      textLayer?.cancel();
    };
  }, [pdf, n, scale, draw, onSize]);

  // A scanned page that was just read gets its text without being drawn again.
  useEffect(() => {
    const layer = text.current;
    const lines = readLines(pdf, n);
    if (!draw || !layer || !lines || layer.dataset.read) return;
    let live = true;
    void isScanned(pdf, n).then((scan) => live && scan && layRead(layer, lines, size));
    return () => {
      live = false;
    };
  }, [pdf, n, draw, read, size]);

  // A sheet far from the view gives its memory back.
  useEffect(() => {
    if (draw) return;
    if (canvas.current) canvas.current.width = canvas.current.height = 0;
    text.current?.replaceChildren();
    if (text.current) delete text.current.dataset.read;
  }, [draw]);

  // A click that selects nothing, on a mark, picks it: a highlight before a drawing around it.
  const onClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (pen || !window.getSelection()?.isCollapsed) return;
    const box = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - box.left) / box.width;
    const y = (e.clientY - box.top) / box.height;
    const under = (a: Annotation) => a.rects.some(([rx, ry, rw, rh]) => x >= rx && x <= rx + rw && y >= ry && y <= ry + rh);
    const hit = marks.find((a) => a.kind === "highlight" && under(a)) ?? marks.find(under);
    if (hit) onPick(hit);
  };

  // Drawing by hand: from where the pen goes down to where it is lifted, one line.
  const at = (e: React.PointerEvent<HTMLDivElement>): [number, number] => {
    const box = e.currentTarget.getBoundingClientRect();
    const part = (v: number) => Math.round(Math.min(1, Math.max(0, v)) * 1e4) / 1e4;
    return [part((e.clientX - box.left) / box.width), part((e.clientY - box.top) / box.height)];
  };
  const penDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    drawing.current = at(e);
    setLine(drawing.current);
  };
  const penMove = (e: React.PointerEvent<HTMLDivElement>) => {
    const points = drawing.current;
    if (!points || points.length >= 2 * MAX_POINTS) return;
    const [x, y] = at(e);
    const box = e.currentTarget.getBoundingClientRect();
    // Not a point for every tremble of the hand.
    if (Math.hypot((x - points[points.length - 2]) * box.width, (y - points[points.length - 1]) * box.height) < 1.5) return;
    points.push(x, y);
    setLine([...points]);
  };
  const penUp = (e: React.PointerEvent<HTMLDivElement>) => {
    const points = drawing.current;
    drawing.current = null;
    if (!points || e.type === "pointercancel") return setLine(null);
    // A tap leaves a dot.
    if (points.length === 2) points.push(points[0] + 0.0005, points[1] + 0.0005);
    // The line stays as drawn until it comes back saved (or, if that fails, for a moment).
    const kept = [...points];
    setLine(kept);
    window.setTimeout(() => setLine((l) => (l === kept ? null : l)), 2500);
    onStroke(n, points);
  };
  const drawn = marks.reduce((count, a) => count + a.strokes.length, 0);
  useEffect(() => {
    if (!drawing.current) setLine(null);
  }, [drawn]);

  const style = {
    width: size.w * scale,
    height: size.h * scale,
    marginBottom: GAP,
    "--scale-factor": scale,
    "--user-unit": 1,
    "--total-scale-factor": scale,
  } as CSSProperties;
  const drawings = marks.filter((a) => a.kind === "drawing");
  const stroke = { fill: "none", strokeWidth: PEN_WIDTH * scale, strokeLinecap: "round", strokeLinejoin: "round", vectorEffect: "non-scaling-stroke" } as const;

  return (
    <div data-page={n} onClick={onClick} style={style} className="relative mx-auto bg-white shadow-card ring-1 ring-black/5">
      <canvas ref={canvas} className="absolute inset-0 h-full w-full" />
      <div className="pointer-events-none absolute inset-0">
        {marks.flatMap((a) => {
          if (a.kind !== "highlight") return [];
          const lit = flash === a.id && "animate-pulse ring-2 ring-black/40";
          const ink = inkCss(a.color);
          // A frame, a circle and an arrow go with the passage as a block; the others follow its lines.
          if (a.style === "box" || a.style === "circle") {
            return frames(a.rects).map(([x, y, w, h], i) => {
              // Round like an ellipse around something blocky, like a pill around a line or two of text.
              const long = h * size.h < 30 && w * size.w > 3 * h * size.h;
              const round = a.style === "circle";
              const [dx, dy] = !round ? [4, 3] : long ? [7, 5] : [w * size.w * scale * 0.16 + 4, h * size.h * scale * 0.16 + 4];
              return (
                <div
                  key={`${a.id}-${i}`}
                  data-mark={a.style}
                  className={cx("absolute border-2", !round && "rounded-[3px]", lit)}
                  style={{ left: `calc(${x * 100}% - ${dx}px)`, top: `calc(${y * 100}% - ${dy}px)`, width: `calc(${w * 100}% + ${2 * dx}px)`, height: `calc(${h * 100}% + ${2 * dy}px)`, borderColor: ink, borderRadius: round ? (long ? 9999 : "50%") : undefined }}
                />
              );
            });
          }
          if (a.style === "arrow") {
            const [[x, , w]] = frames(a.rects);
            // It points at the first line (or at the middle of a figure), from the margin; from
            // the other side when the passage starts at the edge of the page.
            const [, y, , h] = a.rects[0];
            const left = x * size.w > 34;
            const length = 26 * scale;
            return [
              <svg
                key={a.id}
                data-mark="arrow"
                viewBox="0 0 26 12"
                className={cx("absolute", lit)}
                style={{ left: left ? `calc(${x * 100}% - ${length + 5}px)` : `calc(${(x + w) * 100}% + 5px)`, top: `calc(${(y + h / 2) * 100}% - ${6 * scale}px)`, width: length, height: 12 * scale, transform: left ? undefined : "scaleX(-1)" }}
              >
                <path d="M1 6 H19 M14 1.5 L24.5 6 L14 10.5 Z" fill={ink} stroke={ink} strokeWidth={2.2} strokeLinecap="round" strokeLinejoin="round" />
              </svg>,
            ];
          }
          return a.rects.map(([x, y, w, h], i) => {
            const at = { left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` };
            if (a.style === "underline") return <div key={`${a.id}-${i}`} data-mark="underline" className={cx("absolute border-b-2", lit)} style={{ ...at, borderColor: ink }} />;
            if (a.style === "strike") return <div key={`${a.id}-${i}`} data-mark="strike" className={cx("absolute border-b-2", lit)} style={{ ...at, height: `${h * 55}%`, borderColor: ink }} />;
            return <div key={`${a.id}-${i}`} data-mark="fill" className={cx("absolute rounded-[2px] mix-blend-multiply", lit)} style={{ ...at, background: colorCss(a.color), opacity: 0.45 }} />;
          });
        })}
        {found.flatMap((f, k) =>
          f.rects.map(([x, y, w, h], i) => (
            <div
              key={`found-${k}-${i}`}
              data-found={f.current ? "current" : "other"}
              className={cx("absolute rounded-[2px] mix-blend-multiply", f.current ? "bg-orange-400/70 ring-2 ring-orange-500" : "bg-amber-300/60")}
              style={{ left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` }}
            />
          )),
        )}
      </div>
      <div ref={text} className="textLayer" />
      {marks.map((a) => a.kind === "diagram" && <Diagram key={a.id} a={a} size={size} lit={flash === a.id} onMove={onMove} />)}
      {(drawings.length > 0 || line) && (
        <svg viewBox="0 0 1 1" preserveAspectRatio="none" className="pointer-events-none absolute inset-0 z-[2] h-full w-full overflow-visible">
          {drawings.map((a) => (
            <g key={a.id} data-drawing={a.id} stroke={inkCss(a.color)} className={cx(flash === a.id && "animate-pulse")}>
              {a.strokes.map((s, i) => (
                <path key={i} d={strokePath(s)} {...stroke} />
              ))}
            </g>
          ))}
          {line && pen && <path d={strokePath(line.length === 2 ? [...line, ...line] : line)} stroke={inkCss(pen)} {...stroke} />}
        </svg>
      )}
      {pen && <div data-pen className="absolute inset-0 z-[3] cursor-crosshair touch-none" onPointerDown={penDown} onPointerMove={penMove} onPointerUp={penUp} onPointerCancel={penUp} />}
      {pointer && (
        <div className="pointer-events-none absolute inset-0 z-10">
          {frames(pointer.rects).map(([x, y, w, h], i) => (
            <div
              key={`${pointer.key}-${i}`}
              data-pointer
              className="reader-pointer absolute rounded-[4px]"
              style={{ left: `calc(${x * 100}% - 5px)`, top: `calc(${y * 100}% - 4px)`, width: `calc(${w * 100}% + 10px)`, height: `calc(${h * 100}% + 8px)` }}
            >
              {i === 0 && <ArrowBigRight size={22} className="reader-pointer-arrow absolute right-full top-0 mr-1.5" />}
            </div>
          ))}
        </div>
      )}
      {failed && <div className="absolute inset-0 flex items-center justify-center text-[12.5px] text-neutral-500">Page {n} could not be drawn.</div>}
    </div>
  );
});

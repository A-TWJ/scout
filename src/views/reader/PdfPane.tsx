// The pages of a PDF, one under the other. Only the pages near what is on screen are drawn;
// the others keep their place as blank sheets of the right size.

import { memo, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type CSSProperties, type Ref } from "react";
import type { Annotation } from "../../lib/types";
import { cx } from "../../components/ui";
import { ArrowBigRight } from "lucide-react";
import { colorCss, frames, inkCss, pdfjs, type PdfDoc, type Rect } from "./pdf";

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

export function PdfPane({
  pdf,
  scale,
  annotations,
  flash,
  pointer,
  onPage,
  onPick,
  onFit,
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
  /** The page most of the view shows, as the reader scrolls. */
  onPage: (page: number) => void;
  /** A click on a highlight. */
  onPick: (a: Annotation) => void;
  /** The width available for a page, and the width of the first page in PDF points. */
  onFit: (available: number, pageWidth: number) => void;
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
            marks={annotations.filter((a) => a.page === n && a.kind === "highlight")}
            flash={flash}
            pointer={pointer?.page === n ? pointer : null}
            onSize={onSize}
            onPick={onPick}
          />
        ))}
    </div>
  );
}

const PdfPage = memo(function PdfPage({
  pdf,
  n,
  scale,
  size,
  draw,
  marks,
  flash,
  pointer,
  onSize,
  onPick,
}: {
  pdf: PdfDoc;
  n: number;
  scale: number;
  size: Size;
  draw: boolean;
  marks: Annotation[];
  flash: number | null;
  pointer: Pointer | null;
  onSize: (n: number, size: Size) => void;
  onPick: (a: Annotation) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const text = useRef<HTMLDivElement>(null);
  const [failed, setFailed] = useState(false);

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
        onSize(n, { w: viewport.width / scale, h: viewport.height / scale });
        const density = Math.min(window.devicePixelRatio || 1, MAX_DENSITY);
        c.width = Math.floor(viewport.width * density);
        c.height = Math.floor(viewport.height * density);
        rendering = page.render({ canvas: c, viewport, transform: density === 1 ? undefined : [density, 0, 0, density, 0, 0] });
        await rendering.promise;
        if (stopped) return;
        layer.replaceChildren();
        const tl = new pdfjs.TextLayer({ textContentSource: page.streamTextContent(), container: layer, viewport });
        textLayer = tl;
        await tl.render();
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

  // A sheet far from the view gives its memory back.
  useEffect(() => {
    if (draw) return;
    if (canvas.current) canvas.current.width = canvas.current.height = 0;
    text.current?.replaceChildren();
  }, [draw]);

  // A click that selects nothing, on a highlight, picks it.
  const onClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (!window.getSelection()?.isCollapsed) return;
    const box = e.currentTarget.getBoundingClientRect();
    const x = (e.clientX - box.left) / box.width;
    const y = (e.clientY - box.top) / box.height;
    const hit = marks.find((a) => a.rects.some(([rx, ry, rw, rh]) => x >= rx && x <= rx + rw && y >= ry && y <= ry + rh));
    if (hit) onPick(hit);
  };

  const style = {
    width: size.w * scale,
    height: size.h * scale,
    marginBottom: GAP,
    "--scale-factor": scale,
    "--user-unit": 1,
    "--total-scale-factor": scale,
  } as CSSProperties;

  return (
    <div data-page={n} onClick={onClick} style={style} className="relative mx-auto bg-white shadow-card ring-1 ring-black/5">
      <canvas ref={canvas} className="absolute inset-0 h-full w-full" />
      <div className="pointer-events-none absolute inset-0">
        {marks.flatMap((a) => {
          const lit = flash === a.id && "animate-pulse ring-2 ring-black/40";
          // A frame goes around the passage with a little room; the other two follow its lines.
          if (a.style === "box") {
            return frames(a.rects).map(([x, y, w, h], i) => (
              <div
                key={`${a.id}-${i}`}
                data-mark="box"
                className={cx("absolute rounded-[3px] border-2", lit)}
                style={{ left: `calc(${x * 100}% - 4px)`, top: `calc(${y * 100}% - 3px)`, width: `calc(${w * 100}% + 8px)`, height: `calc(${h * 100}% + 6px)`, borderColor: inkCss(a.color) }}
              />
            ));
          }
          return a.rects.map(([x, y, w, h], i) => {
            const at = { left: `${x * 100}%`, top: `${y * 100}%`, width: `${w * 100}%`, height: `${h * 100}%` };
            return a.style === "underline" ? (
              <div key={`${a.id}-${i}`} data-mark="underline" className={cx("absolute border-b-2", lit)} style={{ ...at, borderColor: inkCss(a.color) }} />
            ) : (
              <div key={`${a.id}-${i}`} data-mark="fill" className={cx("absolute rounded-[2px] mix-blend-multiply", lit)} style={{ ...at, background: colorCss(a.color), opacity: 0.45 }} />
            );
          });
        })}
      </div>
      <div ref={text} className="textLayer" />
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

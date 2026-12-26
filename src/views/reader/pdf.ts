// PDF.js, set up once for the document reader. Everything it needs ships with Scout: the
// worker is a file of the app, and the character maps, fonts and decoders are copied to
// /pdfjs at build time (vite.config.ts). Nothing is fetched from the network.
//
// The "legacy" build is the one that also runs on the older WebKit of macOS and Linux webviews.

import * as pdfjs from "pdfjs-dist/legacy/build/pdf.mjs";
import workerUrl from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import type { Annotation } from "../../lib/types";

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

export type PdfDoc = pdfjs.PDFDocumentProxy;
export type PdfPageProxy = pdfjs.PDFPageProxy;
export { pdfjs };

/** Opens a PDF from its bytes. Scripts and forms in the file are never run. */
export function openPdf(data: ArrayBuffer) {
  return pdfjs.getDocument({
    data: new Uint8Array(data),
    cMapUrl: "/pdfjs/cmaps/",
    cMapPacked: true,
    standardFontDataUrl: "/pdfjs/standard_fonts/",
    wasmUrl: "/pdfjs/wasm/",
    iccUrl: "/pdfjs/iccs/",
    enableXfa: false,
    // Pages are drawn on the main thread: simple, and enough for reading.
    disableWorkerRendering: true,
  });
}

export type Rect = Annotation["rects"][number];

/** A passage the reader has selected on one page, ready to become a highlight or a question. */
export interface Passage {
  page: number;
  quote: string;
  prefix: string;
  suffix: string;
  rects: Rect[];
}

/** The text of a range as it reads: line ends become spaces, and a word hyphenated across
 *  lines is put back together. */
function rangeText(range: Range): string {
  const root = range.commonAncestorContainer;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
  let out = "";
  let node: Node | null = root.nodeType === Node.TEXT_NODE ? root : walker.nextNode();
  for (; node; node = walker.nextNode()) {
    if (!range.intersectsNode(node)) continue;
    if (node.nodeType === Node.TEXT_NODE) {
      const text = (node as Text).data;
      const from = node === range.startContainer ? range.startOffset : 0;
      const to = node === range.endContainer ? range.endOffset : text.length;
      out += text.slice(from, to);
    } else if (node.nodeName === "BR") {
      out += "\n";
    }
  }
  return out;
}

const tidy = (s: string) =>
  s
    .replace(/(\p{L})-\n(\p{Ll})/gu, "$1$2")
    .replace(/\s+/g, " ")
    .trim();

interface Box {
  left: number;
  right: number;
  top: number;
  bottom: number;
}

/** One box per line of a passage, as fractions of the page, out of a box for every run of its
 *  text (several to a line). `page`: where the page is, in the units of the boxes. */
function lineRects(runs: Box[], page: { left: number; top: number; width: number; height: number }): Rect[] {
  const boxes = runs.filter((r) => r.right - r.left > 1 && r.bottom - r.top > 1);
  if (boxes.length === 0) return [];
  // A box much taller than a line of text is a whole block the range happens to span.
  const height = (b: Box) => b.bottom - b.top;
  const heights = boxes.map(height).sort((a, b) => a - b);
  const line = heights[Math.floor(heights.length / 2)];
  const lines: Box[] = [];
  for (const r of boxes.filter((b) => height(b) <= line * 3).sort((a, b) => a.top - b.top || a.left - b.left)) {
    const last = lines[lines.length - 1];
    const overlap = last ? Math.min(last.bottom, r.bottom) - Math.max(last.top, r.top) : 0;
    if (last && overlap > Math.min(height(last), height(r)) * 0.5 && r.left <= last.right + line) {
      last.left = Math.min(last.left, r.left);
      last.right = Math.max(last.right, r.right);
      last.top = Math.min(last.top, r.top);
      last.bottom = Math.max(last.bottom, r.bottom);
    } else {
      lines.push({ left: r.left, right: r.right, top: r.top, bottom: r.bottom });
    }
  }
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  return lines.map((l) => {
    const x = clamp((l.left - page.left) / page.width);
    const y = clamp((l.top - page.top) / page.height);
    return [x, y, clamp((l.right - page.left) / page.width) - x, clamp((l.bottom - page.top) / page.height) - y] as Rect;
  });
}

/** The lines of a passage as the blocks they form: lines under one another go into one frame,
 *  and a passage that runs on at the top of the next column gets a second one. */
export function frames(rects: Rect[]): Rect[] {
  const out: Rect[] = [];
  for (const [x, y, w, h] of rects) {
    const last = out[out.length - 1];
    const below = last && y >= last[1] - h * 0.5 && y - (last[1] + last[3]) < h * 1.5;
    if (last && below) {
      const right = Math.max(last[0] + last[2], x + w);
      const bottom = Math.max(last[1] + last[3], y + h);
      last[0] = Math.min(last[0], x);
      last[2] = right - last[0];
      last[3] = bottom - last[1];
    } else {
      out.push([x, y, w, h]);
    }
  }
  return out;
}

/** The current selection as passages, one per page it touches. Empty when nothing is selected
 *  in the document's text. */
export function selectedPassages(): Passage[] {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return [];
  const range = sel.getRangeAt(0);
  const pageOf = (n: Node) => (n.nodeType === Node.ELEMENT_NODE ? (n as Element) : n.parentElement)?.closest<HTMLElement>("[data-page]") ?? null;
  const first = pageOf(range.startContainer);
  const last = pageOf(range.endContainer);
  if (!first || !last) return [];
  const out: Passage[] = [];
  for (let el: HTMLElement | null = first; el; el = el.nextElementSibling as HTMLElement | null) {
    const layer = el.querySelector(".textLayer");
    if (layer) {
      const part = document.createRange();
      part.selectNodeContents(layer);
      if (el === first) part.setStart(range.startContainer, range.startOffset);
      if (el === last) part.setEnd(range.endContainer, range.endOffset);
      const quote = tidy(rangeText(part));
      const rects = lineRects([...part.getClientRects()], el.getBoundingClientRect());
      if (quote && rects.length > 0) {
        const before = document.createRange();
        before.selectNodeContents(layer);
        before.setEnd(part.startContainer, part.startOffset);
        const after = document.createRange();
        after.selectNodeContents(layer);
        after.setStart(part.endContainer, part.endOffset);
        out.push({ page: Number(el.dataset.page), quote, prefix: tidy(rangeText(before)).slice(-80), suffix: tidy(rangeText(after)).slice(0, 80), rects });
      }
    }
    if (el === last) break;
  }
  return out;
}

/** Where the selection ends on screen, to put a menu by it. */
export function selectionEnd(): { x: number; y: number } | null {
  const sel = window.getSelection();
  if (!sel || sel.isCollapsed || sel.rangeCount === 0) return null;
  const boxes = [...sel.getRangeAt(0).getClientRects()].filter((r) => r.width > 1 && r.height > 1);
  const last = boxes[boxes.length - 1];
  return last ? { x: last.right, y: last.bottom } : null;
}

// ---- finding a passage by its words (what the assistant points at and marks)

/** A run of text of a page as PDF.js reports it, with what is needed to say where it is. */
interface Run {
  /** Where its text starts in the page's text. */
  at: number;
  str: string;
  family: string;
  /** The box of the characters `from` to `to`, in the page's own units from its top left. */
  box: (from: number, to: number) => Box;
}

interface PageText {
  /** The text as it reads, a "\n" at the end of each line. */
  raw: string;
  /** Its letters and digits alone (see `bare`), and for each the place in `raw` it comes from. */
  flat: string;
  back: number[];
  runs: Run[];
  width: number;
  height: number;
}

/** Letters and digits only, in lower case and without accents. Passages are compared like this,
 *  so that spacing, hyphenation, ligatures and kinds of quotation mark make no difference. */
const bare = (s: string) => s.normalize("NFKD").toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

const pageTexts = new WeakMap<PdfDoc, Map<number, Promise<PageText>>>();

function pageText(pdf: PdfDoc, n: number): Promise<PageText> {
  let pages = pageTexts.get(pdf);
  if (!pages) pageTexts.set(pdf, (pages = new Map()));
  let text = pages.get(n);
  if (!text) pages.set(n, (text = readPageText(pdf, n)));
  return text;
}

let ruler: CanvasRenderingContext2D | null = null;
/** How far into a run of text a character is, from 0 to 1, as the text layer would place it. */
function fraction(str: string, upTo: number, family: string): number {
  if (upTo <= 0) return 0;
  if (upTo >= str.length) return 1;
  ruler ??= document.createElement("canvas").getContext("2d");
  if (!ruler) return upTo / str.length;
  ruler.font = `100px ${family}`;
  const whole = ruler.measureText(str).width;
  return whole > 0 ? Math.min(1, ruler.measureText(str.slice(0, upTo)).width / whole) : upTo / str.length;
}

async function readPageText(pdf: PdfDoc, n: number): Promise<PageText> {
  const page = await pdf.getPage(n);
  const viewport = page.getViewport({ scale: 1 });
  const content = await page.getTextContent();
  const runs: Run[] = [];
  let raw = "";
  for (const item of content.items) {
    if (!("str" in item)) continue;
    if (item.str.trim()) {
      const style = content.styles[item.fontName];
      const family = style?.fontFamily || "sans-serif";
      const [a, b, c, d, e, f] = item.transform as number[];
      // Along the line of text, and from its baseline towards the top of the letters.
      const along = Math.hypot(a, b) || 1;
      const up = Math.hypot(c, d) || 1;
      const size = item.height || up;
      const known = !!style && Number.isFinite(style.ascent) && Number.isFinite(style.descent) && style.ascent > 0;
      const top = (known ? style.ascent : 0.85) * size;
      const bottom = (known ? -Math.abs(style.descent) : -0.2) * size;
      const { str, width } = item;
      runs.push({
        at: raw.length,
        str,
        family,
        box: (from, to) => {
          const xs: number[] = [];
          const ys: number[] = [];
          for (const u of [fraction(str, from, family) * width, fraction(str, to, family) * width]) {
            for (const v of [bottom, top]) {
              const [x, y] = viewport.convertToViewportPoint(e + (a / along) * u + (c / up) * v, f + (b / along) * u + (d / up) * v);
              xs.push(x);
              ys.push(y);
            }
          }
          return { left: Math.min(...xs), right: Math.max(...xs), top: Math.min(...ys), bottom: Math.max(...ys) };
        },
      });
    }
    raw += item.str;
    if (item.hasEOL) raw += "\n";
  }
  const flat: string[] = [];
  const back: number[] = [];
  let at = 0;
  for (const ch of raw) {
    const kept = bare(ch);
    flat.push(kept);
    for (let k = 0; k < kept.length; k++) back.push(at);
    at += ch.length;
  }
  return { raw, flat: flat.join(""), back, runs, width: viewport.width, height: viewport.height };
}

/** Where a passage is in a page's text, as a range of `raw`. Word for word first; with `loosely`,
 *  a long passage that is not quite the page's own is still placed by how it starts or ends. */
function findIn(text: PageText, quote: string, until: string, loosely: boolean): [number, number] | null {
  const q = bare(quote);
  if (q.length < 3) return null;
  let start = text.flat.indexOf(q);
  let end = start + q.length;
  if (start < 0) {
    if (!loosely || q.length < 40) return null;
    const head = q.slice(0, 28);
    const tail = q.slice(-28);
    const headAt = text.flat.indexOf(head);
    if (headAt >= 0) {
      const tailAt = text.flat.indexOf(tail, headAt + head.length);
      start = headAt;
      end = tailAt >= 0 && tailAt - headAt < q.length * 1.5 + 60 ? tailAt + tail.length : Math.min(text.flat.length, headAt + q.length);
    } else {
      const tailAt = text.flat.indexOf(tail);
      if (tailAt < 0) return null;
      end = tailAt + tail.length;
      start = Math.max(0, end - q.length);
    }
  }
  // A long passage is given by how it starts and how it ends.
  const u = bare(until);
  if (u.length >= 3 && !q.endsWith(u)) {
    const untilAt = text.flat.indexOf(u, end);
    if (untilAt >= 0 && untilAt - end < 8000) end = untilAt + u.length;
  }
  const last = text.back[end - 1];
  let from = text.back[start];
  let to = last + ((text.raw.codePointAt(last) ?? 0) > 0xffff ? 2 : 1);
  // The comparison knows no punctuation: take what opens and closes the passage with it.
  while (from > 0 && /[(\[“‘"']/.test(text.raw[from - 1])) from--;
  while (to < text.raw.length && /[.,;:!?)\]”’"'%]/.test(text.raw[to])) to++;
  return [from, to];
}

/** Pages to look on, nearest to the one named first: a model can be a page off. */
function nearestPages(page: number, pages: number): number[] {
  const out = [page];
  for (let d = 1; out.length < Math.min(pages, 80); d++) {
    if (page + d <= pages) out.push(page + d);
    if (page - d >= 1) out.push(page - d);
  }
  return out;
}

/** Finds a passage in the document by its words: on the page given, or failing that on the
 *  pages around it. `until`: the last words of a long passage of which `quote` is the start.
 *  Null when the document has no such words (or no text at all, like a scan). */
export async function locate(pdf: PdfDoc, page: number | null, quote: string, until = ""): Promise<Passage | null> {
  const order = nearestPages(Math.min(pdf.numPages, Math.max(1, page ?? 1)), pdf.numPages);
  for (const loosely of [false, true]) {
    for (const n of order) {
      const text = await pageText(pdf, n);
      const found = findIn(text, quote, until, loosely);
      if (!found) continue;
      const [from, to] = found;
      const boxes = text.runs
        .filter((r) => r.at < to && r.at + r.str.length > from)
        .map((r) => ({ r, a: Math.max(0, from - r.at), b: Math.min(r.str.length, to - r.at) }))
        .filter(({ r, a, b }) => r.str.slice(a, b).trim())
        .map(({ r, a, b }) => r.box(a, b));
      const rects = lineRects(boxes, { left: 0, top: 0, width: text.width, height: text.height });
      if (rects.length === 0) continue;
      return { page: n, quote: tidy(text.raw.slice(from, to)), prefix: tidy(text.raw.slice(0, from)).slice(-80), suffix: tidy(text.raw.slice(to)).slice(0, 80), rects };
    }
  }
  return null;
}

/** `css`: the colour laid over the text. `ink`: the same colour for a line, strong enough on white. */
export const HIGHLIGHT_COLORS: { color: Annotation["color"]; label: string; css: string; ink: string }[] = [
  { color: "yellow", label: "Yellow", css: "#facc15", ink: "#d99a06" },
  { color: "green", label: "Green", css: "#4ade80", ink: "#16a34a" },
  { color: "blue", label: "Blue", css: "#60a5fa", ink: "#2563eb" },
  { color: "pink", label: "Pink", css: "#f472b6", ink: "#db2777" },
  { color: "purple", label: "Purple", css: "#a78bfa", ink: "#7c3aed" },
];

export const colorCss = (color: string) => HIGHLIGHT_COLORS.find((c) => c.color === color)?.css ?? HIGHLIGHT_COLORS[0].css;
export const inkCss = (color: string) => HIGHLIGHT_COLORS.find((c) => c.color === color)?.ink ?? HIGHLIGHT_COLORS[0].ink;

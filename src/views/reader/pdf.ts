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

/** One box per line of a selection, as fractions of the page: the browser reports a box for
 *  every run of text, several to a line. */
function lineRects(range: Range, page: DOMRect): Rect[] {
  const boxes = [...range.getClientRects()].filter((r) => r.width > 1 && r.height > 1);
  if (boxes.length === 0) return [];
  // A box much taller than a line of text is a whole block the range happens to span.
  const heights = boxes.map((r) => r.height).sort((a, b) => a - b);
  const line = heights[Math.floor(heights.length / 2)];
  const lines: { left: number; right: number; top: number; bottom: number }[] = [];
  for (const r of boxes.filter((b) => b.height <= line * 3).sort((a, b) => a.top - b.top || a.left - b.left)) {
    const last = lines[lines.length - 1];
    const overlap = last ? Math.min(last.bottom, r.bottom) - Math.max(last.top, r.top) : 0;
    if (last && overlap > Math.min(last.bottom - last.top, r.height) * 0.5 && r.left <= last.right + line) {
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
      const rects = lineRects(part, el.getBoundingClientRect());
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

export const HIGHLIGHT_COLORS: { color: Annotation["color"]; label: string; css: string }[] = [
  { color: "yellow", label: "Yellow", css: "#facc15" },
  { color: "green", label: "Green", css: "#4ade80" },
  { color: "blue", label: "Blue", css: "#60a5fa" },
  { color: "pink", label: "Pink", css: "#f472b6" },
  { color: "purple", label: "Purple", css: "#a78bfa" },
];

export const colorCss = (color: string) => HIGHLIGHT_COLORS.find((c) => c.color === color)?.css ?? HIGHLIGHT_COLORS[0].css;

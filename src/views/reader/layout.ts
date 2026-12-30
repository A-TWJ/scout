// What a page is made of, as far as it takes to find a figure, a table or a displayed equation
// as a whole: the assistant names one by its caption or its number, and Scout looks at the page
// (its lines of text, and its pixels drawn off screen) for what belongs to it. Nothing here
// knows the PDF's inner structure, so it works the same on a scan Scout has read.
//
// It is a reading of the page, not a certainty: when it finds nothing convincing it says so,
// and the caller falls back to the words.

import { bare, pageImage, pageText, rectsOf, type Box, type PageText, type Passage, type PdfDoc, type Rect, type Target } from "./pdf";

/** A stretch of text on one line with no wide gap in it: a line of a column, a cell of a table,
 *  a label in a figure. In PDF points from the top left of the page. */
interface Seg extends Box {
  text: string;
  /** The height of its letters' boxes: of most of them, whatever stands out in between. */
  size: number;
  /** A line of running text: as wide as its column, or the short last line of such a paragraph. */
  body: boolean;
  /** How it starts says it is the caption of something. */
  caption: boolean;
}

interface Layout {
  width: number;
  height: number;
  /** The height of a line of the running text. */
  line: number;
  segs: Seg[];
  /** The columns of running text, left to right, as [left, right]. */
  columns: [number, number][];
  /** For each pixel (one per PDF point), whether something is drawn there. */
  ink: Uint8Array;
  /** The same without what is text. */
  drawn: Uint8Array;
  /** The size of those two, in pixels. */
  w: number;
  h: number;
}

/** How a caption opens: "Figure 3:", "Table 2.", "Fig. 4 |". ("Figure 3 shows" opens a sentence.) */
const CAPTION = /^\s*(fig(ure)?s?\.?|tab(le)?\.?|algorithm|listing|scheme|chart|plate)\s*\d+[a-z]?\s*[.:|—–-]/i;
const layouts = new WeakMap<PdfDoc, Map<number, Promise<Layout>>>();

function layoutOf(pdf: PdfDoc, n: number, text: PageText): Promise<Layout> {
  let pages = layouts.get(pdf);
  if (!pages) layouts.set(pdf, (pages = new Map()));
  const key = text.read ? -n : n;
  let layout = pages.get(key);
  if (!layout) pages.set(key, (layout = readLayout(pdf, n, text)));
  return layout;
}

/** Where something is drawn on a page, its text included: a byte for every PDF point, row after row. */
export async function pageInk(pdf: PdfDoc, n: number): Promise<{ ink: Uint8Array; w: number; h: number }> {
  const L = await layoutOf(pdf, n, await pageText(pdf, n));
  return { ink: L.ink, w: L.w, h: L.h };
}

const mid = (values: number[]) => [...values].sort((a, b) => a - b)[Math.floor(values.length / 2)] ?? 0;

async function readLayout(pdf: PdfDoc, n: number, text: PageText): Promise<Layout> {
  // Text set at an angle labels something drawn: it counts as part of the drawing.
  const runs = text.runs
    .filter((r) => !r.turned)
    .map((r) => ({ ...r.box(0, r.str.length), text: r.str }))
    .filter((r) => r.right - r.left > 0.5 && r.bottom - r.top > 1);
  // The usual height of a letter box on this page: that of most of its text.
  const heights: number[] = [];
  for (const r of runs) for (let k = 0; k < Math.max(1, Math.round((r.right - r.left) / 20)); k++) heights.push(r.bottom - r.top);
  const line = mid(heights) || 10;

  // Runs on one line of the page, then cut where the gap is wider than words leave.
  const rows: (typeof runs)[] = [];
  for (const r of [...runs].sort((a, b) => a.top - b.top || a.left - b.left)) {
    const row = rows
      .slice(-8)
      .find((row) => Math.min(row[0].bottom, r.bottom) - Math.max(row[0].top, r.top) > 0.5 * Math.min(row[0].bottom - row[0].top, r.bottom - r.top));
    if (row) row.push(r);
    else rows.push([r]);
  }
  const segs: Seg[] = [];
  const sizes = new Map<Seg, number[]>();
  for (const row of rows) {
    row.sort((a, b) => a.left - b.left);
    let seg: Seg | null = null;
    for (const r of row) {
      if (seg && r.left - seg.right <= 1.6 * Math.max(line, r.bottom - r.top)) {
        seg.text += (r.left - seg.right > 0.15 * line ? " " : "") + r.text;
        seg.right = Math.max(seg.right, r.right);
        seg.top = Math.min(seg.top, r.top);
        seg.bottom = Math.max(seg.bottom, r.bottom);
      } else {
        seg = { left: r.left, right: r.right, top: r.top, bottom: r.bottom, text: r.text, size: 0, body: false, caption: false };
        segs.push(seg);
        sizes.set(seg, []);
      }
      // A letter of a formula in a line of text is set taller than the words around it.
      for (let k = 0; k < Math.max(1, Math.round((r.right - r.left) / 10)); k++) sizes.get(seg)?.push(r.bottom - r.top);
    }
  }
  for (const s of segs) s.size = mid(sizes.get(s) ?? []) || s.bottom - s.top;
  segs.sort((a, b) => a.top - b.top || a.left - b.left);
  const wide = (s: Box) => s.right - s.left;
  const usual = (s: Seg) => s.size > 0.7 * line && s.size < 1.35 * line;

  // Columns: where many long lines lie over one another.
  const cover = new Uint16Array(Math.ceil(text.width) + 1);
  for (const s of segs) if (usual(s) && wide(s) >= 12 * line) for (let x = Math.max(0, Math.floor(s.left)); x < Math.min(cover.length, s.right); x++) cover[x]++;
  const most = cover.reduce((a, b) => Math.max(a, b), 0);
  const columns: [number, number][] = [];
  if (most > 0) {
    let from = -1;
    for (let x = 0; x <= cover.length; x++) {
      const inside = x < cover.length && cover[x] >= Math.max(1, 0.25 * most);
      if (inside && from < 0) from = x;
      if (!inside && from >= 0) {
        const last = columns[columns.length - 1];
        if (last && from - last[1] < line) last[1] = x;
        else columns.push([from, x]);
        from = -1;
      }
    }
  }
  const real = columns.filter(([a, b]) => b - a >= 8 * line);
  if (real.length === 0) real.push(segs.length > 0 ? [Math.min(...segs.map((s) => s.left)), Math.max(...segs.map((s) => s.right))] : [0, text.width]);

  const columnOf = (s: Box) => real.reduce((best, c) => (overlap(s, c) > overlap(s, best) ? c : best), real[0]);
  for (const s of segs) {
    s.caption = CAPTION.test(s.text);
    // Running text fills its column from the left (a heading row of a table does not).
    const c = columnOf(s);
    s.body = usual(s) && wide(s) >= 0.6 * (c[1] - c[0]) && s.left <= c[0] + 0.12 * (c[1] - c[0]);
  }
  // The short last line of a paragraph belongs to it.
  for (const s of segs) {
    if (s.body || !usual(s)) continue;
    s.body = segs.some((b) => b.body && s.top - b.bottom < 0.9 * line && s.top - b.bottom > -0.5 * line && Math.abs(s.left - b.left) < 1.5 * line && s.right <= b.right + line);
  }

  // What is drawn on the page, one pixel a point; the paper is the commonest shade.
  const image = await pageImage(pdf, n, 1);
  const shades = new Uint32Array(256);
  for (let i = 0; i < image.grey.length; i += 7) shades[image.grey[i]]++;
  const paper = shades.reduce((best, count, shade) => (count > shades[best] ? shade : best), 255);
  const ink = new Uint8Array(image.grey.length);
  for (let i = 0; i < ink.length; i++) ink[i] = image.grey[i] < paper - 40 ? 1 : 0;
  const drawn = ink.slice();
  const sx = image.width / text.width;
  const sy = image.height / text.height;
  for (const r of runs) {
    const [x0, x1] = [Math.max(0, Math.floor(r.left * sx) - 1), Math.min(image.width, Math.ceil(r.right * sx) + 1)];
    for (let y = Math.max(0, Math.floor(r.top * sy) - 1); y < Math.min(image.height, Math.ceil(r.bottom * sy) + 1); y++) drawn.fill(0, y * image.width + x0, y * image.width + x1);
  }
  return { width: text.width, height: text.height, line, segs, columns: real, ink, drawn, w: image.width, h: image.height };
}

const overlap = (s: Box, [a, b]: [number, number]) => Math.min(s.right, b) - Math.max(s.left, a);

/** The columns a caption (or a label) is set in, as one stretch from left to right. */
function across(L: Layout, of: Box): [number, number] {
  const width = of.right - of.left;
  const hit = L.columns.filter((c) => overlap(of, c) > 0.3 * Math.min(width, c[1] - c[0]));
  const pad = 0.015 * L.width;
  // Beside the columns of text (a figure that fills the place of one): up to the next column.
  if (hit.length === 0) {
    const before = L.columns.filter((c) => c[1] <= of.left + pad).map((c) => c[1] + pad);
    const after = L.columns.filter((c) => c[0] >= of.right - pad).map((c) => c[0] - pad);
    return [Math.max(0, ...before), Math.min(L.width, ...after)];
  }
  return [Math.max(0, Math.min(of.left, ...hit.map((c) => c[0])) - pad), Math.min(L.width, Math.max(of.right, ...hit.map((c) => c[1])) + pad)];
}

/** Goes up (-1) or down (1) the page from `from`, between `x0` and `x1`, over what is drawn
 *  there, until running text, another caption or a wide empty gap. The rows it covered, or
 *  null when there is nothing next to where it started. */
function reach(L: Layout, x0: number, x1: number, from: number, dir: -1 | 1, skip: (s: Seg) => boolean): [number, number] | null {
  const sy = L.h / L.height;
  const sx = L.w / L.width;
  const [px0, px1] = [Math.max(0, Math.floor(x0 * sx)), Math.min(L.w, Math.ceil(x1 * sx))];
  const stop = new Uint8Array(L.h);
  for (const s of L.segs) {
    if (!(s.body || s.caption) || skip(s) || overlap(s, [x0, x1]) < 0.2 * (s.right - s.left)) continue;
    stop.fill(1, Math.max(0, Math.floor(s.top * sy) - 1), Math.min(L.h, Math.ceil(s.bottom * sy) + 2));
  }
  const gap = 2.2 * L.line * sy;
  let first = -1;
  let last = -1;
  let empty = 0;
  for (let y = Math.round(from * sy); y >= 0 && y < L.h; y += dir) {
    if (stop[y]) break;
    let any = false;
    for (let i = y * L.w + px0; i < y * L.w + px1; i++) {
      if (L.ink[i]) {
        any = true;
        break;
      }
    }
    if (any) {
      if (first < 0) first = y;
      last = y;
      empty = 0;
    } else if (++empty > (first < 0 ? 2 * gap : gap)) break;
  }
  if (first < 0) return null;
  return [Math.min(first, last) / sy, (Math.max(first, last) + 1) / sy];
}

/** The box around everything drawn between two heights and two sides, and how much of it is
 *  not text. */
function drawnIn(L: Layout, x0: number, x1: number, top: number, bottom: number): { box: Box; drawn: number } | null {
  const sy = L.h / L.height;
  const sx = L.w / L.width;
  const [px0, px1] = [Math.max(0, Math.floor(x0 * sx)), Math.min(L.w, Math.ceil(x1 * sx))];
  let [l, r, t, b, drawn] = [L.w, -1, L.h, -1, 0];
  for (let y = Math.max(0, Math.floor(top * sy)); y < Math.min(L.h, Math.ceil(bottom * sy)); y++) {
    for (let x = px0; x < px1; x++) {
      if (!L.ink[y * L.w + x]) continue;
      if (x < l) l = x;
      if (x > r) r = x;
      if (y < t) t = y;
      if (y > b) b = y;
      drawn += L.drawn[y * L.w + x];
    }
  }
  if (r < 0) return null;
  return { box: { left: l / sx, right: (r + 1) / sx, top: t / sy, bottom: (b + 1) / sy }, drawn };
}

const union = (a: Box, b: Box): Box => ({ left: Math.min(a.left, b.left), right: Math.max(a.right, b.right), top: Math.min(a.top, b.top), bottom: Math.max(a.bottom, b.bottom) });

/** The lines of a caption that starts with `first`: those right under it, set like it. */
function captionBlock(L: Layout, first: Seg): Box {
  let box: Box = { ...first };
  let lines = 1;
  for (const s of L.segs) {
    if (s === first || lines >= 12 || s.caption) continue;
    const under = s.top - box.bottom;
    if (under > -0.5 * L.line && under < 0.7 * L.line && overlap(s, [box.left, box.right]) > 0.5 * Math.min(s.right - s.left, box.right - box.left) && Math.abs(s.size - first.size) < 0.25 * L.line) {
      box = union(box, s);
      lines++;
    }
  }
  return box;
}

/** How a figure or a table is named, for comparing: "Fig. 3", "Figure 3:" and "FIGURE 3" are one. */
function label(quote: string, target: Target): { kind: string; number: string } | null {
  const m = /(fig(?:ure)?|tab(?:le)?|algorithm|listing|scheme|chart|plate|eq(?:uation|n)?)?\.?\s*\(?\s*([0-9]+(?:\.[0-9]+)?[a-z]?|[ivxlc]+)\s*\)?/i.exec(quote.trim());
  if (!m) return null;
  const said = (m[1] ?? "").toLowerCase();
  const kind = said.startsWith("fig") ? "fig" : said.startsWith("tab") ? "tab" : said.startsWith("eq") ? "eq" : said || (target === "figure" ? "fig" : target === "table" ? "tab" : "eq");
  return { kind, number: m[2].toLowerCase() };
}

/** The segment that is the caption the words name: a line that starts with that label. */
function captionOf(L: Layout, quote: string, target: Target): Seg | null {
  const named = label(quote, target);
  if (!named || named.kind === "eq") return null;
  const starts = (s: Seg) => {
    const own = /^\s*([a-z]+)s?\.?\s*([0-9]+(?:\.[0-9]+)?[a-z]?|[ivxlc]+)(.?)/i.exec(s.text);
    if (!own || own[2].toLowerCase() !== named.number) return 0;
    const kind = own[1].toLowerCase();
    if (!(kind.startsWith(named.kind) || named.kind.startsWith(kind.slice(0, 3)))) return 0;
    // "Figure 3 shows" opens a sentence; "Figure 3:" and "Figure 3." open a caption.
    return /[:.|—–-]/.test(own[3]) || own[3] === "" ? 3 : s.body ? 1 : 2;
  };
  const q = bare(quote);
  let best: Seg | null = null;
  let score = 0;
  for (const s of L.segs) {
    const mine = starts(s) + (q.length > 12 && bare(s.text).startsWith(q.slice(0, Math.min(q.length, 40))) ? 1 : 0);
    if (starts(s) > 0 && mine > score) [best, score] = [s, mine];
  }
  return best;
}

const toRect = (L: Layout, b: Box): Rect => {
  const clamp = (v: number) => Math.min(1, Math.max(0, v));
  const [x, y] = [clamp(b.left / L.width), clamp(b.top / L.height)];
  return [x, y, clamp(b.right / L.width) - x, clamp(b.bottom / L.height) - y];
};

type Side = -1 | 1;

/** What could be the figure or the table of a caption that starts with `first`: what stands
 *  over it (-1) and what stands under it (1), each if there is such a thing. A figure is drawn;
 *  a table has cells, or at least rules. */
function beside(L: Layout, first: Seg, target: Target): { caption: Box; found: { side: Side; box: Box; away: number }[] } {
  const caption = captionBlock(L, first);
  const [x0, x1] = across(L, caption);
  const own = (s: Seg) => s.top >= caption.top - 1 && s.bottom <= caption.bottom + 1 && overlap(s, [caption.left, caption.right]) > 0;
  const sides: Side[] = [-1, 1];
  const found = sides.flatMap((side) => {
    const rows = reach(L, x0, x1, side < 0 ? caption.top - 1 : caption.bottom + 1, side, own);
    const there = rows && drawnIn(L, x0, x1, rows[0], rows[1]);
    if (!there || there.box.bottom - there.box.top < 1.5 * L.line) return [];
    const { box } = there;
    const cells = L.segs.filter((s) => s.top >= box.top - 1 && s.bottom <= box.bottom + 1 && overlap(s, [box.left, box.right]) > 0).length;
    if (target === "figure" ? there.drawn < 40 : cells < 2 && there.drawn < 40) return [];
    return [{ side, box, away: side < 0 ? caption.top - box.bottom : box.top - caption.bottom }];
  });
  return { caption, found };
}

const habits = new WeakMap<PdfDoc, Map<Target, Side | null>>();

/** On which side of their captions this document sets its figures, or its tables: told by
 *  the captions, on this page or the ones around it, that have something on one side only. */
async function habit(pdf: PdfDoc, n: number, target: Target): Promise<Side | null> {
  let known = habits.get(pdf);
  if (!known) habits.set(pdf, (known = new Map()));
  const before = known.get(target);
  if (before !== undefined) return before;
  const opens = target === "table" ? /^\s*tab/i : /^\s*fig/i;
  let side: Side | null = null;
  for (const p of [n, n - 1, n + 1, n - 2, n + 2].filter((p) => p >= 1 && p <= pdf.numPages)) {
    const text = await pageText(pdf, p);
    if (text.runs.length === 0) continue;
    const L = await layoutOf(pdf, p, text);
    let votes = 0;
    for (const s of L.segs) {
      if (!s.caption || !opens.test(s.text)) continue;
      const { found } = beside(L, s, target);
      if (found.length === 1) votes += found[0].side;
    }
    if (votes !== 0) {
      side = votes < 0 ? -1 : 1;
      break;
    }
  }
  known.set(target, side);
  return side;
}

/** The figure, table or equation on page `n` that `quote` names, with its caption: one box
 *  around it all. Null when this page has no such thing. */
export async function figureAt(pdf: PdfDoc, n: number, quote: string, target: Target): Promise<Passage | null> {
  const text = await pageText(pdf, n);
  if (text.runs.length === 0) return null;
  const L = await layoutOf(pdf, n, text);
  if (target === "equation") return equationAt(L, text, n, quote);

  const first = captionOf(L, quote, target);
  if (!first) return null;
  const { caption, found } = beside(L, first, target);
  if (found.length === 0) return null;
  let [{ box }] = found;
  if (found.length === 2) {
    // Something on both sides: the side this document puts them on; failing that the one the
    // caption stands closer to; failing that, a figure is over its caption and a table under it.
    const [over, under] = found;
    const usual = await habit(pdf, n, target);
    const near = Math.abs(over.away - under.away) > 0.25 * L.line ? (over.away < under.away ? -1 : 1) : null;
    box = (usual ?? near ?? (target === "table" ? 1 : -1)) < 0 ? over.box : under.box;
  }
  return { page: n, quote: first.text.trim(), prefix: "", suffix: "", rects: [toRect(L, union(box, caption))] };
}

/** A displayed equation by its number: the label "(4)" at the edge of its column, and what is
 *  set beside it between the lines of text above and below. */
function equationAt(L: Layout, text: PageText, n: number, quote: string): Passage | null {
  const named = label(quote, "equation");
  if (!named) return null;
  const wanted = new RegExp(`\\(\\s*${named.number.replace(".", "\\.")}\\s*\\)`, "gi");
  let best: { box: Box; score: number } | null = null;
  for (let m = wanted.exec(text.raw); m; m = wanted.exec(text.raw)) {
    const rects = rectsOf(text, m.index, m.index + m[0].length);
    if (rects.length !== 1) continue;
    const [x, y, w, h] = rects[0];
    const box: Box = { left: x * L.width, right: (x + w) * L.width, top: y * L.height, bottom: (y + h) * L.height };
    const [c0, c1] = across(L, box);
    const row = L.segs.filter((s) => Math.min(s.bottom, box.bottom) - Math.max(s.top, box.top) > 0.5 * (box.bottom - box.top) && overlap(s, [c0, c1]) > 0);
    // A number of an equation ends its line (or, in some styles, opens it) and is not in a sentence.
    const atEdge = row.every((s) => s.right <= box.right + L.line) || row.every((s) => s.left >= box.left - L.line);
    const inText = row.some((s) => s.body && overlap(box, [s.left, s.right]) > 0);
    const alone = text.raw[m.index + m[0].length] === "\n" || m.index + m[0].length >= text.raw.length;
    const score = (atEdge ? 2 : 0) + (alone ? 1 : 0) - (inText ? 2 : 0);
    if (score > (best?.score ?? 1)) best = { box, score };
  }
  if (!best) return null;
  const { box } = best;
  const [x0, x1] = across(L, box);
  const level = (s: Seg) => Math.min(s.bottom, box.bottom) - Math.max(s.top, box.top) > 0.3 * (s.bottom - s.top);
  const centre = (box.top + box.bottom) / 2;
  const up = reach(L, x0, x1, centre, -1, level);
  const down = reach(L, x0, x1, centre, 1, level);
  const found = drawnIn(L, x0, x1, up ? up[0] : box.top, down ? down[1] : box.bottom);
  if (!found) return null;
  return { page: n, quote: `Equation (${named.number})`, prefix: "", suffix: "", rects: [toRect(L, union(found.box, box))] };
}

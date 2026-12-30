// Diagrams the assistant draws on a page. Scout's backend turns the assistant's description
// into blocks and routed connectors (ai/diagram.rs) and checks them. Here the result is given a
// place on the page (free space, found by looking at the page), drawn, and turned into a
// picture for the model to look at once.
//
// What is drawn on screen and what goes into that picture come from the same outlines and the
// same lines of text, so the model sees what the reader sees.

import type { Drawing, Shape } from "../../lib/types";
import { pageInk } from "./layout";
import { inkCss, type PdfDoc, type Rect } from "./pdf";

/** Where a diagram goes on a page, in PDF points from its top left. */
export interface Spot {
  x: number;
  y: number;
  /** Points to one unit of the drawing: the height of its letters. */
  unit: number;
  /** False when the page has no room for it: it then lies over what is there. */
  free: boolean;
}

/** The size of a diagram's letters, in points: no smaller than can be read, no larger than a paper's own. */
const SMALLEST = 5.2;
const LARGEST = 8.5;
/** The side of the squares a page is looked at in, in points, and the room kept around things. */
const CELL = 6;
const EDGE = 12;

/** Finds room for a drawing on a page: the empty rectangle it fits in largest. `taken`: what
 *  the reader or the assistant has drawn there already, as fractions of the page. */
export async function findSpot(pdf: PdfDoc, n: number, drawing: Drawing, taken: Rect[]): Promise<Spot> {
  const { ink, w, h } = await pageInk(pdf, n);
  const cols = Math.floor(w / CELL);
  const rows = Math.floor(h / CELL);
  const edge = Math.ceil(EDGE / CELL);
  // A square is used when something is drawn in it or right beside it.
  const used = new Uint8Array(cols * rows);
  const mark = (c: number, r: number) => {
    for (let y = Math.max(0, r - 1); y <= Math.min(rows - 1, r + 1); y++) for (let x = Math.max(0, c - 1); x <= Math.min(cols - 1, c + 1); x++) used[y * cols + x] = 1;
  };
  for (let y = 0; y < rows * CELL; y++) for (let x = 0; x < cols * CELL; x++) if (ink[y * w + x]) mark(Math.floor(x / CELL), Math.floor(y / CELL));
  for (const [x, y, rw, rh] of taken) {
    for (let r = Math.floor((y * h) / CELL); r <= Math.min(rows - 1, Math.floor(((y + rh) * h) / CELL)); r++) {
      for (let c = Math.floor((x * w) / CELL); c <= Math.min(cols - 1, Math.floor(((x + rw) * w) / CELL)); c++) if (r >= 0 && c >= 0) mark(c, r);
    }
  }
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) if (r < edge || c < edge || r >= rows - edge || c >= cols - edge) used[r * cols + c] = 1;

  // Every largest empty rectangle (the tallest over each stretch of each row), and the one the
  // drawing comes out largest in.
  let best: { x: number; y: number; w: number; h: number; unit: number } | null = null;
  const tall = new Int32Array(cols);
  const consider = (c0: number, c1: number, bottom: number, height: number) => {
    const rw = (c1 - c0) * CELL;
    const rh = height * CELL;
    const unit = Math.min(rw / drawing.width, rh / drawing.height);
    if (!best || unit > best.unit + 1e-6) best = { x: c0 * CELL, y: (bottom + 1 - height) * CELL, w: rw, h: rh, unit };
  };
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) tall[c] = used[r * cols + c] ? 0 : tall[c] + 1;
    const stack: number[] = [];
    for (let c = 0; c <= cols; c++) {
      const now = c < cols ? tall[c] : 0;
      while (stack.length > 0 && tall[stack[stack.length - 1]] >= now) {
        const height = tall[stack.pop() as number];
        if (height > 0) consider(stack.length > 0 ? stack[stack.length - 1] + 1 : 0, c, r, height);
      }
      stack.push(c);
    }
  }
  const found = best as { x: number; y: number; w: number; h: number; unit: number } | null;
  if (found && found.unit >= SMALLEST) {
    const unit = Math.min(found.unit, LARGEST);
    // In the middle of its room across the page, and at the top of it.
    return { x: found.x + (found.w - drawing.width * unit) / 2, y: found.y + Math.min((found.h - drawing.height * unit) / 2, 2 * CELL), unit, free: true };
  }
  // No room: where the least is drawn, as small as can still be read (smaller only to stay on the page).
  const unit = Math.min(SMALLEST, (w - 2 * EDGE) / drawing.width, (h - 2 * EDGE) / drawing.height);
  const dw = Math.max(1, Math.ceil((drawing.width * unit) / CELL));
  const dh = Math.max(1, Math.ceil((drawing.height * unit) / CELL));
  const sums = new Int32Array((cols + 1) * (rows + 1));
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) sums[(r + 1) * (cols + 1) + c + 1] = used[r * cols + c] + sums[r * (cols + 1) + c + 1] + sums[(r + 1) * (cols + 1) + c] - sums[r * (cols + 1) + c];
  let least = Infinity;
  let at = { c: edge, r: edge };
  for (let r = edge; r + dh <= rows - edge; r++) {
    for (let c = edge; c + dw <= cols - edge; c++) {
      const covered = sums[(r + dh) * (cols + 1) + c + dw] - sums[r * (cols + 1) + c + dw] - sums[(r + dh) * (cols + 1) + c] + sums[r * (cols + 1) + c];
      if (covered < least) {
        least = covered;
        at = { c, r };
      }
    }
  }
  return { x: at.c * CELL, y: at.r * CELL, unit, free: false };
}

/** A drawing at its place on a page of `width` by `height` points: everything as fractions of
 *  the page, `size` (the height of a letter, and for a line the measure of its thickness) of
 *  its height. */
export function place(drawing: Drawing, spot: Spot, width: number, height: number): Shape[] {
  const fx = (v: number) => (spot.x + v * spot.unit) / width;
  const fy = (v: number) => (spot.y + v * spot.unit) / height;
  return drawing.shapes.map((s) => ({
    ...s,
    x: fx(s.x),
    y: fy(s.y),
    w: (s.w * spot.unit) / width,
    h: (s.h * spot.unit) / height,
    points: s.points.map((v, i) => (i % 2 === 0 ? fx(v) : fy(v))),
    size: ((s.size || 1) * spot.unit) / height,
  }));
}

// ---- what a shape looks like, for the page and for the picture alike

export const DIAGRAM_FONT = 'ui-sans-serif, system-ui, "Segoe UI", Helvetica, Arial, sans-serif';
const LINE_COLOR = "#334155";
const TEXT_COLOR = "#0f172a";
const TINTS: Record<string, string> = { yellow: "#fef9c3", green: "#dcfce7", blue: "#dbeafe", pink: "#fce7f3", purple: "#ede9fe" };

/** One thing to draw: an outline (an SVG path, in points of the page), how it is filled and
 *  stroked, and lines of text. */
export interface Drawn {
  key: string;
  path?: string;
  fill: string;
  stroke: string;
  width: number;
  dash?: string;
  /** Rounded ends and corners, for lines. */
  round?: boolean;
  text?: { lines: string[]; x: number; y: number; font: number; step: number; color: string; bold?: boolean };
}

let ruler: CanvasRenderingContext2D | null = null;
/** The width of words set in the diagram's font at a size, in the units of that size. */
function wide(text: string, font: number, bold: boolean): number {
  ruler ??= document.createElement("canvas").getContext("2d");
  if (!ruler) return text.length * font * 0.55;
  ruler.font = `${bold ? "600 " : ""}100px ${DIAGRAM_FONT}`;
  return (ruler.measureText(text).width * font) / 100;
}

const n2 = (v: number) => Math.round(v * 100) / 100;

/** A connector: straight stretches with their corners rounded. */
function bent(p: number[], radius: number): string {
  let d = `M${n2(p[0])} ${n2(p[1])}`;
  for (let i = 2; i < p.length - 2; i += 2) {
    const [ax, ay, bx, by, cx, cy] = [p[i - 2], p[i - 1], p[i], p[i + 1], p[i + 2], p[i + 3]];
    const before = Math.hypot(bx - ax, by - ay);
    const after = Math.hypot(cx - bx, cy - by);
    const r = Math.min(radius, before / 2, after / 2);
    if (r < 0.2) {
      d += ` L${n2(bx)} ${n2(by)}`;
      continue;
    }
    d += ` L${n2(bx - ((bx - ax) / before) * r)} ${n2(by - ((by - ay) / before) * r)} Q${n2(bx)} ${n2(by)} ${n2(bx + ((cx - bx) / after) * r)} ${n2(by + ((cy - by) / after) * r)}`;
  }
  return `${d} L${n2(p[p.length - 2])} ${n2(p[p.length - 1])}`;
}

/** A line drawn by hand, through the middle of each of its stretches, like the reader's own. */
function byHand(p: number[]): string {
  let d = `M${n2(p[0])} ${n2(p[1])}`;
  for (let i = 2; i < p.length - 2; i += 2) d += ` Q${n2(p[i])} ${n2(p[i + 1])} ${n2((p[i] + p[i + 2]) / 2)} ${n2((p[i + 1] + p[i + 3]) / 2)}`;
  return `${d} L${n2(p[p.length - 2])} ${n2(p[p.length - 1])}`;
}

/** The head of an arrow at (x, y), coming from (fromX, fromY). */
function head(x: number, y: number, fromX: number, fromY: number, long: number): string {
  const far = Math.hypot(x - fromX, y - fromY) || 1;
  const [ux, uy] = [(x - fromX) / far, (y - fromY) / far];
  const [bx, by] = [x - ux * long, y - uy * long];
  const half = long * 0.42;
  return `M${n2(x)} ${n2(y)} L${n2(bx - uy * half)} ${n2(by + ux * half)} L${n2(bx + uy * half)} ${n2(by - ux * half)} Z`;
}

function outline(kind: string, x: number, y: number, w: number, h: number, unit: number): string {
  const [r, b] = [x + w, y + h];
  switch (kind) {
    case "round": {
      const q = Math.min(h / 2, w / 2);
      return `M${n2(x + q)} ${n2(y)} H${n2(r - q)} A${n2(q)} ${n2(q)} 0 0 1 ${n2(r - q)} ${n2(b)} H${n2(x + q)} A${n2(q)} ${n2(q)} 0 0 1 ${n2(x + q)} ${n2(y)} Z`;
    }
    case "ellipse":
      return `M${n2(x)} ${n2(y + h / 2)} A${n2(w / 2)} ${n2(h / 2)} 0 1 1 ${n2(r)} ${n2(y + h / 2)} A${n2(w / 2)} ${n2(h / 2)} 0 1 1 ${n2(x)} ${n2(y + h / 2)} Z`;
    case "diamond":
      return `M${n2(x + w / 2)} ${n2(y)} L${n2(r)} ${n2(y + h / 2)} L${n2(x + w / 2)} ${n2(b)} L${n2(x)} ${n2(y + h / 2)} Z`;
    case "cylinder": {
      // The body, then the rim of its top.
      const cap = Math.min(unit * 0.7, h / 4);
      return `M${n2(x)} ${n2(y + cap)} A${n2(w / 2)} ${n2(cap)} 0 0 1 ${n2(r)} ${n2(y + cap)} V${n2(b - cap)} A${n2(w / 2)} ${n2(cap)} 0 0 1 ${n2(x)} ${n2(b - cap)} Z M${n2(x)} ${n2(y + cap)} A${n2(w / 2)} ${n2(cap)} 0 0 0 ${n2(r)} ${n2(y + cap)}`;
    }
    case "note": {
      const fold = Math.min(unit * 1.1, w / 3, h / 2);
      return `M${n2(x)} ${n2(y)} H${n2(r - fold)} L${n2(r)} ${n2(y + fold)} V${n2(b)} H${n2(x)} Z M${n2(r - fold)} ${n2(y)} V${n2(y + fold)} H${n2(r)}`;
    }
    default: {
      const q = Math.min(unit * 0.35, w / 4, h / 4);
      return `M${n2(x + q)} ${n2(y)} H${n2(r - q)} Q${n2(r)} ${n2(y)} ${n2(r)} ${n2(y + q)} V${n2(b - q)} Q${n2(r)} ${n2(b)} ${n2(r - q)} ${n2(b)} H${n2(x + q)} Q${n2(x)} ${n2(b)} ${n2(x)} ${n2(b - q)} V${n2(y + q)} Q${n2(x)} ${n2(y)} ${n2(x + q)} ${n2(y)} Z`;
    }
  }
}

/** The text of a shape in the middle of its box, made smaller when the words as set are wider than it. */
function words(s: Shape, x: number, y: number, w: number, h: number, unit: number, room: number, bold = false): Drawn["text"] {
  const lines = s.text.split("\n").filter(Boolean);
  if (lines.length === 0) return undefined;
  let font = unit;
  const widest = Math.max(...lines.map((l) => wide(l, font, bold)));
  if (widest > room && widest > 0) font = Math.max(font * 0.6, (font * room) / widest);
  const step = font * 1.3;
  return { lines, x: x + w / 2, y: y + h / 2 - ((lines.length - 1) * step) / 2 + font * 0.36, font, step, color: TEXT_COLOR, bold };
}

/** Everything to draw of a diagram, from the bottom up, on a page of `width` by `height` points. */
export function drawn(shapes: Shape[], width: number, height: number): Drawn[] {
  const out: Drawn[] = [];
  shapes.forEach((s, i) => {
    const unit = (s.size || 0.01) * height;
    const [x, y, w, h] = [s.x * width, s.y * height, s.w * width, s.h * height];
    const ink = s.color ? inkCss(s.color) : LINE_COLOR;
    const p = s.points.map((v, k) => (k % 2 === 0 ? v * width : v * height));
    const thick = Math.max(0.5, unit * 0.11);
    if (s.kind === "stroke" && p.length >= 4) {
      out.push({ key: `${i}`, path: byHand(p), fill: "none", stroke: s.color ? inkCss(s.color) : "#db2777", width: thick * 1.5, round: true });
    } else if (s.kind === "line" && p.length >= 4) {
      out.push({ key: `${i}`, path: bent(p, unit * 0.5), fill: "none", stroke: ink, width: thick, dash: s.dashed ? `${n2(unit * 0.55)} ${n2(unit * 0.4)}` : undefined, round: true });
      const last = p.length - 2;
      if (s.arrow) out.push({ key: `${i}e`, path: head(p[last], p[last + 1], p[last - 2], p[last - 1], unit * 0.85), fill: ink, stroke: ink, width: thick * 0.6 });
      if (s.arrow === "both") out.push({ key: `${i}s`, path: head(p[0], p[1], p[2], p[3], unit * 0.85), fill: ink, stroke: ink, width: thick * 0.6 });
    } else if (s.kind === "label") {
      out.push({ key: `${i}`, path: outline("box", x, y, w, h, unit), fill: "#ffffff", stroke: "none", width: 0, text: words(s, x, y, w, h, unit, w - unit * 0.3) });
    } else if (s.kind === "title") {
      out.push({ key: `${i}`, fill: "none", stroke: "none", width: 0, text: words(s, x, y, w, h, unit, w - unit, true) });
    } else if (s.kind === "text") {
      out.push({ key: `${i}`, fill: "none", stroke: "none", width: 0, text: words(s, x, y, w, h, unit, w) });
    } else {
      // A block. What its outline leaves for words depends on its shape.
      const room = s.kind === "diamond" ? w * 0.62 : s.kind === "ellipse" ? w * 0.74 : w - unit * 0.9;
      const cap = s.kind === "cylinder" ? Math.min(unit * 0.7, h / 4) : 0;
      out.push({ key: `${i}`, path: outline(s.kind, x, y, w, h, unit), fill: TINTS[s.color] ?? (s.kind === "note" ? TINTS.yellow : "#ffffff"), stroke: ink, width: thick, text: words(s, x, y + cap / 2, w, h, unit, room) });
    }
  });
  return out;
}

/** The box around a diagram on its page, in points, with a little room. */
export function frame(rect: Rect, width: number, height: number, pad = 5): { x: number; y: number; w: number; h: number } {
  return { x: rect[0] * width - pad, y: rect[1] * height - pad, w: rect[2] * width + 2 * pad, h: rect[3] * height + 2 * pad };
}

/** A picture of a diagram where it lies on its page, with some of the page around it: a PNG,
 *  for the model to look at. */
export async function picture(pdf: PdfDoc, n: number, shapes: Shape[], rect: Rect): Promise<Uint8Array> {
  const page = await pdf.getPage(n);
  const size = page.getViewport({ scale: 1 });
  const around = Math.max(36, 0.25 * Math.max(rect[2] * size.width, rect[3] * size.height));
  const left = Math.max(0, rect[0] * size.width - around);
  const top = Math.max(0, rect[1] * size.height - around);
  const right = Math.min(size.width, (rect[0] + rect[2]) * size.width + around);
  const bottom = Math.min(size.height, (rect[1] + rect[3]) * size.height + around);
  const scale = Math.max(1, Math.min(3, 1400 / (right - left), 1400 / (bottom - top)));
  const viewport = page.getViewport({ scale });
  const whole = document.createElement("canvas");
  whole.width = Math.ceil(viewport.width);
  whole.height = Math.ceil(viewport.height);
  const cut = document.createElement("canvas");
  try {
    await page.render({ canvas: whole, viewport }).promise;
    const ctx = whole.getContext("2d");
    if (!ctx) throw new Error("no canvas to draw the picture on");
    ctx.save();
    ctx.scale(scale, scale);
    paint(ctx, shapes, rect, size.width, size.height);
    ctx.restore();
    cut.width = Math.max(1, Math.round((right - left) * scale));
    cut.height = Math.max(1, Math.round((bottom - top) * scale));
    cut.getContext("2d")?.drawImage(whole, -Math.round(left * scale), -Math.round(top * scale));
    const blob = await new Promise<Blob | null>((done) => cut.toBlob(done, "image/png"));
    if (!blob) throw new Error("the picture could not be made");
    return new Uint8Array(await blob.arrayBuffer());
  } finally {
    whole.width = whole.height = cut.width = cut.height = 0;
  }
}

/** Draws a diagram on a canvas whose units are the points of its page: the same paper under
 *  it, outlines and words as on screen. */
function paint(ctx: CanvasRenderingContext2D, shapes: Shape[], rect: Rect, width: number, height: number) {
  const f = frame(rect, width, height);
  ctx.fillStyle = PAPER;
  ctx.strokeStyle = PAPER_EDGE;
  ctx.lineWidth = 0.75;
  ctx.beginPath();
  ctx.roundRect(f.x, f.y, f.w, f.h, 4);
  ctx.fill();
  ctx.stroke();
  for (const d of drawn(shapes, width, height)) {
    if (d.path) {
      const path = new Path2D(d.path);
      if (d.fill !== "none") {
        ctx.fillStyle = d.fill;
        ctx.fill(path);
      }
      if (d.stroke !== "none" && d.width > 0) {
        ctx.strokeStyle = d.stroke;
        ctx.lineWidth = d.width;
        ctx.lineCap = d.round ? "round" : "butt";
        ctx.lineJoin = "round";
        ctx.setLineDash(d.dash ? d.dash.split(" ").map(Number) : []);
        ctx.stroke(path);
      }
    }
    if (d.text) {
      ctx.fillStyle = d.text.color;
      ctx.font = `${d.text.bold ? "600 " : ""}${d.text.font}px ${DIAGRAM_FONT}`;
      ctx.textAlign = "center";
      d.text.lines.forEach((line, k) => ctx.fillText(line, d.text!.x, d.text!.y + k * d.text!.step));
    }
  }
}

/** The paper laid under a diagram, so that it reads whatever is beneath, and the line around it. */
export const PAPER = "#ffffff";
export const PAPER_EDGE = "#e2e8f0";

/** A diagram's shapes moved on its page by a part of the page each way, as far as the page goes. */
export function moved(shapes: Shape[], rect: Rect, dx: number, dy: number): Shape[] {
  const by = (d: number, at: number, long: number) => Math.min(1 - at - long, Math.max(-at, d));
  const [mx, my] = [by(dx, rect[0], rect[2]), by(dy, rect[1], rect[3])];
  return shapes.map((s) => ({ ...s, x: s.x + mx, y: s.y + my, points: s.points.map((v, i) => v + (i % 2 === 0 ? mx : my)) }));
}

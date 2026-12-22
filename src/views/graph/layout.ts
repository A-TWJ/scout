// Column layout of a citation graph: one column per level (what the seed cites on the left,
// what cites it on the right), papers ranked top to bottom by value, then citations.

import type { CitationGraph, GraphNode } from "../../lib/types";

export const NODE_W = 220;
export const NODE_H = 84;
const COL_STEP = 280;
const ROW_STEP = 100;
/** Space above the tallest column for its caption. */
const CAPTION_GAP = 44;

export interface Placed {
  node: GraphNode;
  x: number;
  y: number;
}

export interface Caption {
  level: number;
  label: string;
  x: number;
  y: number;
}

/** `count` is the number of papers in the column: the seed's column fills up from depth 2 on. */
export function columnLabel(level: number, count = 1): string {
  if (level === 0) return count === 1 ? "Seed" : "Same generation";
  const side = level < 0 ? "Cites" : "Cited by";
  return Math.abs(level) === 1 ? side : `${side} · ${Math.abs(level)} steps`;
}

/** Higher value first (unscored last), then more citations; the seed tops its column. */
function rank(seedId: string) {
  return (a: GraphNode, b: GraphNode) =>
    Number(b.id === seedId) - Number(a.id === seedId) ||
    (b.value ?? -1) - (a.value ?? -1) ||
    b.paper.citedByCount - a.paper.citedByCount ||
    a.paper.title.localeCompare(b.paper.title);
}

/** Positions of every paper (top-left corners) and of the column captions. */
export function layout(graph: CitationGraph): { placed: Placed[]; captions: Caption[] } {
  const columns = new Map<number, GraphNode[]>();
  for (const n of graph.nodes) {
    const col = columns.get(n.level) ?? [];
    col.push(n);
    columns.set(n.level, col);
  }
  const tallest = Math.max(1, ...[...columns.values()].map((c) => c.length));
  const top = -((tallest - 1) * ROW_STEP) / 2;
  const placed: Placed[] = [];
  const captions: Caption[] = [];
  for (const [level, col] of [...columns.entries()].sort((a, b) => a[0] - b[0])) {
    col.sort(rank(graph.seedId));
    const x = level * COL_STEP;
    const start = -((col.length - 1) * ROW_STEP) / 2;
    col.forEach((node, i) => placed.push({ node, x, y: start + i * ROW_STEP - NODE_H / 2 }));
    captions.push({ level, label: columnLabel(level, col.length), x, y: top - NODE_H / 2 - CAPTION_GAP });
  }
  return { placed, captions };
}

/** Whether double-clicking a paper can add the papers around it: it is on OpenAlex, or it is
 *  a PDF whose references were found there. */
export function canExpand(n: GraphNode): boolean {
  return !!n.paper.openalexId || n.paper.referencedWorks.length > 0;
}

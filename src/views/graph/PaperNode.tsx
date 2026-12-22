import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { Inbox } from "lucide-react";
import { memo } from "react";
import { ScorePill, Spinner, cx } from "../../components/ui";
import type { GraphNode } from "../../lib/types";
import { NODE_H, NODE_W } from "./layout";

export type PaperNodeData = {
  node: GraphNode;
  seed: boolean;
  /** Being scored right now. */
  busy: boolean;
  selected: boolean;
};

export type PaperFlowNode = Node<PaperNodeData, "paper">;

/** "Vaswani et al. · 2017 · 136,771 cit." */
export function paperMeta(n: GraphNode): string {
  const first = n.paper.authors.split(/\s*(?:,|;| and )\s*/).find(Boolean);
  const year = n.paper.year ?? n.paper.published?.slice(0, 4);
  const authors = first ? (n.paper.authors.includes(",") ? `${first} et al.` : first) : "";
  const cites = n.paper.citedByCount > 0 ? `${n.paper.citedByCount.toLocaleString()} cit.` : "";
  return [authors, year, cites].filter(Boolean).join(" · ");
}

// Edges run from the citing paper's left side to the cited paper's right side.
const handle = "!h-px !w-px !min-h-0 !min-w-0 !border-0 !bg-transparent";

/** One paper on the canvas: title, authors and year, and the same score pills as inbox rows. */
export const PaperNode = memo(function PaperNode({ data }: NodeProps<PaperFlowNode>) {
  const { node, seed, busy, selected } = data;
  const local = seed && !!node.paper.local && !node.paper.local.matched;
  const approx = node.scoresFrom !== "analysis";
  return (
    <div
      style={{ width: NODE_W, height: NODE_H }}
      title={node.paper.title}
      className={cx(
        "flex flex-col rounded-lg border bg-surface px-2.5 py-2 shadow-card transition-colors",
        seed ? "border-fg" : "border-border hover:border-border-strong",
        selected && "ring-2 ring-fg/25",
      )}
    >
      <Handle type="source" position={Position.Left} isConnectable={false} className={handle} />
      <Handle type="target" position={Position.Right} isConnectable={false} className={handle} />
      <div className={cx("line-clamp-2 text-[12px] leading-[15px] text-fg", seed ? "font-semibold" : "font-medium")}>{node.paper.title}</div>
      <div className="mt-0.5 truncate text-[11px] leading-4 text-muted">{paperMeta(node)}</div>
      <div className="mt-auto flex items-center gap-1.5 text-[11.5px] leading-4">
        {local && <span className="shrink-0 rounded-[4px] bg-fg px-1 py-px text-[10px] font-semibold leading-3 text-bg">This PDF</span>}
        {node.paper.inInbox.length > 0 && (
          <span title="In your inbox" className="shrink-0">
            <Inbox size={11} className="text-faint" aria-label="In your inbox" />
          </span>
        )}
        <div className="flex-1" />
        {busy && <Spinner className="h-2.5 w-2.5 shrink-0 text-muted" />}
        <span title="Value" className="shrink-0">
          <ScorePill kind="value" score={node.value} approx={approx} className="min-w-8 text-[11px]" />
        </span>
        <span title="Risk" className="shrink-0">
          <ScorePill kind="risk" score={node.risk} approx={approx} className="min-w-8 text-[11px]" />
        </span>
      </div>
    </div>
  );
});

export type CaptionFlowNode = Node<{ label: string }, "caption">;

/** Column caption above the papers: "Cites", "Seed", "Cited by". */
export function CaptionNode({ data }: NodeProps<CaptionFlowNode>) {
  return (
    <div style={{ width: NODE_W }} className="text-center text-[11px] font-semibold uppercase tracking-wider text-faint">
      {data.label}
    </div>
  );
}

// The citation graph around one paper: what it cites on the left, what cites it on the right,
// each paper scored for a topic with the same pills as the inbox.

import "@xyflow/react/dist/base.css";
import { Background, BackgroundVariant, Controls, MarkerType, MiniMap, ReactFlow, ReactFlowProvider, useReactFlow, type Edge } from "@xyflow/react";
import { RotateCw, Square } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { RadarSweep } from "../../components/forms/brand";
import { Segmented } from "../../components/forms/controls";
import { BackToInbox, Note } from "../../components/forms/layout";
import { usd } from "../../components/inbox/format";
import { exploreCitations } from "../../components/inbox/actions";
import { Button, NativeSelect, Tip } from "../../components/ui";
import { useAiReady } from "../../hooks/useAiReady";
import { api, errMsg, isRateLimited, onGraphScores } from "../../lib/api";
import { placeLabel, useApp, usePlaces, type GraphBack } from "../../lib/store";
import type { CitationGraph, GraphBasis, GraphNode, GraphScores, InboxRef, PaperRef, ProviderConfig, TopicId } from "../../lib/types";
import { canExpand, layout } from "./layout";
import { NodePanel } from "./NodePanel";
import { CaptionNode, PaperNode, type CaptionFlowNode, type PaperFlowNode } from "./PaperNode";

/** Rough tokens of one triage call, for the cost estimate. */
const TRIAGE_IN = 2_500;
const TRIAGE_OUT = 300;
/** The starting paper's details, sent along when papers are scored against it. */
const MAIN_PAPER_IN = 1_200;
/** A minimap helps from this many papers on. */
const MINIMAP_FROM = 25;

const nodeTypes = { paper: PaperNode, caption: CaptionNode };

/** Applies arriving scores to the graph's papers. */
function withScores(g: CitationGraph, s: GraphScores): CitationGraph {
  const byId = new Map(s.scores.filter((x) => !x.error).map((x) => [x.workId, x]));
  if (byId.size === 0) return g;
  return {
    ...g,
    nodes: g.nodes.map((n) => {
      const x = byId.get(n.id);
      return x ? { ...n, value: x.value, risk: x.risk, relevance: x.relevance, oneLiner: x.oneLiner, reason: x.reason, scoresFrom: "triage" } : n;
    }),
  };
}

export default function GraphView({
  topicId: routeTopic,
  seed,
  basis: routeBasis,
  back = [],
  pick,
}: {
  topicId: TopicId | null;
  seed: PaperRef;
  /** What the graph this one was opened from scored for. */
  basis?: GraphBasis;
  /** The graphs this one was opened from, oldest first. */
  back?: GraphBack[];
  /** The topic picked in the header of the graph this one was opened from. */
  pick?: TopicId | null;
}) {
  // Papers are scored for a topic, or against the paper the graph starts from: the reader's
  // choice in a topic, always so in My papers, which has no topic to score for.
  const topics = usePlaces();
  const selectedTopic = useApp((s) => s.selectedTopicId);
  const activeProvider = useApp((s) => s.settings?.activeProvider ?? null);
  const ai = useAiReady();
  const [topicId, setTopicId] = useState<TopicId | null>(
    () => routeTopic ?? pick ?? selectedTopic ?? (topics.find((t) => t.kind === "topic") ?? topics[0])?.id ?? null,
  );
  const topic = topics.find((t) => t.id === topicId) ?? null;
  const [depth, setDepth] = useState(1);
  const [basis, setBasis] = useState<GraphBasis>(routeBasis ?? "topic");
  const [graph, setGraph] = useState<CitationGraph | null>(null);
  const [loading, setLoading] = useState<string | null>("Asking OpenAlex…");
  const [error, setError] = useState<string | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [pending, setPending] = useState<Set<string>>(new Set());
  const [scoreTotal, setScoreTotal] = useState(0);
  /** Scoring runs being started: their answer says what is pending. */
  const [asking, setAsking] = useState(0);
  /** Why papers of the current scoring run could not be scored, by paper. */
  const [scoreErrors, setScoreErrors] = useState<Map<string, string>>(new Map());
  const [provider, setProvider] = useState<ProviderConfig | null>(null);
  const run = useRef(0);
  const load = useRef(0);
  const mounted = useRef(true);
  /** The topic now chosen, read after awaits so a change meanwhile wins. */
  const topicRef = useRef(topicId);
  topicRef.current = topicId;
  const basisRef = useRef(basis);
  basisRef.current = basis;
  /** Scores that arrived before their run was known (it can finish before scoreGraph answers). */
  const early = useRef<GraphScores[]>([]);

  const applyScores = (s: GraphScores) => {
    setGraph((g) => (g ? withScores(g, s) : g));
    const failed = s.scores.filter((x) => x.error);
    if (failed.length > 0) {
      setScoreErrors((m) => {
        const next = new Map(m);
        for (const x of failed) next.set(x.workId, x.error!);
        return next;
      });
    }
    if (s.done && s.errors > 0) {
      toast.warning(`Couldn't score ${s.errors} paper${s.errors === 1 ? "" : "s"}`, { description: "Select one to see why." });
    }
    setPending((p) => {
      if (s.done) return new Set();
      const next = new Set(p);
      for (const x of s.scores) next.delete(x.workId);
      return next;
    });
  };

  /** Fills in the scores known for the topic, or against the paper, and scores the rest in the background. */
  const score = async (g: CitationGraph, t: TopicId | null, b: GraphBasis = basisRef.current) => {
    if (t == null) return;
    setAsking((n) => n + 1);
    try {
      const res = await api.scoreGraph(t, g, b);
      // Left the graph meanwhile: nothing would stop this run.
      if (!mounted.current) {
        void api.stopGraphScores().catch(() => {});
        return;
      }
      run.current = res.run;
      setScoreErrors(new Map());
      setGraph(res.graph);
      setPending(new Set(res.pending));
      setScoreTotal(res.pending.length);
      const mine = early.current.filter((s) => s.run === res.run);
      early.current = [];
      mine.forEach(applyScores);
    } catch (e) {
      if (mounted.current) toast.error(errMsg(e));
    } finally {
      if (mounted.current) setAsking((n) => n - 1);
    }
  };

  const fetchGraph = async (d: number) => {
    const n = ++load.current;
    setLoading("Asking OpenAlex…");
    setError(null);
    try {
      const g = await api.citationGraph(topicId, seed, d, basisRef.current);
      if (n !== load.current) return;
      setGraph(g);
      setLoading(null);
      void score(g, topicRef.current);
    } catch (e) {
      if (n !== load.current) return;
      setError(errMsg(e));
      setLoading(null);
    }
  };

  useEffect(() => {
    void fetchGraph(depth);
  }, [depth]);

  // Scores arrive in batches; a later run (or Stop) makes earlier ones stale.
  useEffect(() => {
    mounted.current = true;
    const off = onGraphScores((s) => {
      if (s.run === run.current) applyScores(s);
      else if (s.run > run.current) early.current.push(s);
    });
    return () => {
      mounted.current = false;
      // A fetch or expand still running must not start scoring.
      load.current++;
      void off.then((f) => f());
      void api.stopGraphScores().catch(() => {});
    };
  }, []);

  useEffect(() => {
    let live = true;
    api
      .listProviders()
      .then((list) => live && setProvider(list.find((p) => p.id === activeProvider) ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [activeProvider]);

  // The topic was deleted while the graph was open.
  useEffect(() => {
    if (topicId != null && topics.length > 0 && !topic) {
      toast("This topic no longer exists");
      useApp.getState().navigate({ name: "inbox" });
    }
  }, [topicId, topic, topics.length]);

  const changeTopic = (t: TopicId) => {
    setTopicId(t);
    if (graph) void score(graph, t);
  };

  const changeBasis = (b: GraphBasis) => {
    setBasis(b);
    if (graph) void score(graph, topicRef.current, b);
  };

  const stop = () => {
    void api.stopGraphScores().catch(() => {});
    run.current = -1;
    setPending(new Set());
  };

  const expand = async (id: string) => {
    if (!graph || loading) return;
    const node = graph.nodes.find((n) => n.id === id);
    if (!node || !canExpand(node)) return;
    // A depth change meanwhile replaces the graph; this answer is then stale.
    const n = ++load.current;
    setLoading("Adding the papers around it…");
    try {
      const g = await api.expandGraph(graph, id);
      if (n !== load.current) return;
      const added = g.nodes.length - graph.nodes.length;
      setGraph(g);
      if (added === 0) toast("No more papers to add here", { description: g.truncated ? "The graph is as large as Scout shows." : undefined });
      void score(g, topicRef.current);
    } catch (e) {
      if (n === load.current) toast.error(errMsg(e));
    } finally {
      if (n === load.current) setLoading(null);
    }
  };

  const onAdded = (node: GraphNode, ref: InboxRef) => {
    setGraph((g) =>
      g && {
        ...g,
        nodes: g.nodes.map((n) => (n.id === node.id ? { ...n, itemId: ref.itemId, paper: { ...n.paper, inInbox: [...n.paper.inInbox, ref] } } : n)),
      },
    );
  };

  const seedNode = graph?.nodes.find((n) => n.id === graph.seedId) ?? null;
  const selectedNode = graph?.nodes.find((n) => n.id === selected) ?? null;
  const title = seedNode?.paper.title ?? (seed.kind === "paper" ? seed.paper.title : "Citations");
  const local = !!seedNode?.paper.local && !seedNode.paper.openalexId;
  const byPaper = topic?.kind === "library" || basis === "paper";
  const previous = back[back.length - 1];
  const anyScored = !!graph?.nodes.some((n) => n.value != null);
  // Papers a scoring run can still score: stopped, failed, or added since.
  const unscored = graph ? graph.nodes.filter((n) => n.scoresFrom == null && (byPaper || n.itemId == null)).length : 0;
  const rateLimited = isRateLimited(error);

  return (
    <div className="flex h-full flex-col bg-bg animate-fade-in">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-border px-4">
        {previous ? (
          <BackToInbox
            label="Back"
            onBack={() =>
              useApp.getState().navigate({ name: "graph", topicId: previous.topicId, pick: previous.pick, seed: previous.seed, basis, back: back.slice(0, -1) })
            }
          />
        ) : (
          <BackToInbox />
        )}
        <div className="h-4 w-px bg-border" />
        <div className="min-w-0 flex-1 truncate text-[13px] font-medium text-fg" title={title}>
          {title}
        </div>
        <span className="shrink-0 text-[12px] text-muted">Depth</span>
        <Segmented
          size="sm"
          value={depth}
          onChange={setDepth}
          options={[1, 2, 3].map((d) => ({ value: d, label: String(d) }))}
          className="shrink-0"
        />
        {topic?.kind === "topic" && (
          <>
            <Tip
              label={
                <span className="block max-w-[280px] whitespace-normal">
                  Topic: what each paper is worth for {topic.name}. Starting paper: what it is worth to someone working from the paper this graph
                  starts from. Switching scores the papers again.
                </span>
              }
            >
              <span className="shrink-0 cursor-default text-[12px] text-muted underline decoration-border-strong decoration-dotted underline-offset-4">
                Score for
              </span>
            </Tip>
            <Segmented
              size="sm"
              value={basis}
              onChange={changeBasis}
              options={[
                { value: "topic", label: "Topic" },
                { value: "paper", label: "Starting paper" },
              ]}
              className="shrink-0"
            />
          </>
        )}
        {routeTopic == null && topics.length > 1 && (
          <NativeSelect
            value={topicId == null ? "" : String(topicId)}
            onChange={(v) => changeTopic(Number(v))}
            options={topics.map((t) => ({ value: String(t.id), label: placeLabel(t) }))}
            className="!h-7 w-44 shrink-0 text-[12.5px]"
          />
        )}
      </header>

      <StatusLine
        graph={graph}
        local={local}
        pending={pending.size}
        total={scoreTotal}
        unscored={ai === "ready" && topic != null && !loading && asking === 0 ? unscored : 0}
        against={!anyScored && pending.size === 0 ? null : byPaper ? "against the starting paper" : topic ? `for ${topic.name}` : null}
        anyScored={anyScored}
        tokensIn={byPaper ? TRIAGE_IN + MAIN_PAPER_IN : TRIAGE_IN}
        aiReady={ai === "ready" || ai === "checking"}
        hasTopic={topic != null}
        provider={provider}
        onStop={stop}
        onScore={() => graph && void score(graph, topicRef.current)}
      />

      <div className="flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1 bg-surface">
          {graph && (
            <ReactFlowProvider>
              <Canvas graph={graph} pending={pending} selected={selected} onSelect={setSelected} onExpand={(id) => void expand(id)} />
            </ReactFlowProvider>
          )}
          {loading && (
            <div className="absolute inset-0 z-10 flex flex-col items-center justify-center bg-surface/80 text-center">
              <RadarSweep size={72} />
              <div className="mt-4 text-[12.5px] text-muted">{loading}</div>
            </div>
          )}
          {error && !loading && (
            <div className="absolute inset-0 flex items-center justify-center p-8">
              <Note tone="bad" className="max-w-md">
                <div className="selectable break-words">{error}</div>
                <div className="mt-2 flex gap-2">
                  <Button size="sm" variant="outline" onClick={() => void fetchGraph(depth)}>
                    Try again
                  </Button>
                  {rateLimited && (
                    <Button size="sm" variant="outline" onClick={() => useApp.getState().navigate({ name: "settings", tab: "general" })}>
                      Add an OpenAlex key
                    </Button>
                  )}
                </div>
              </Note>
            </div>
          )}
        </div>
        {selectedNode && (
          <NodePanel
            key={selectedNode.id}
            node={selectedNode}
            topic={topic}
            against={byPaper && selectedNode.id !== graph?.seedId ? (seedNode?.paper.title ?? null) : null}
            onExplore={(paper) =>
              exploreCitations({ kind: "paper", paper }, routeTopic, { basis, pick: topicId, back: [...back, { topicId: routeTopic, pick: topicId, seed, title }] })
            }
            scoring={pending.has(selectedNode.id)}
            scoreError={scoreErrors.get(selectedNode.id) ?? null}
            aiReady={ai === "ready"}
            onClose={() => setSelected(null)}
            onAdded={onAdded}
          />
        )}
      </div>
    </div>
  );
}

/** "21 papers · scoring 6/21 · ≈ $0.02 · Stop", or why nothing is scored. */
function StatusLine({
  graph,
  local,
  pending,
  total,
  unscored,
  against,
  anyScored,
  tokensIn,
  aiReady,
  hasTopic,
  provider,
  onStop,
  onScore,
}: {
  graph: CitationGraph | null;
  local: boolean;
  pending: number;
  total: number;
  /** Papers left without a score that a new run could score (after Stop or a failure). */
  unscored: number;
  /** What the scores are measured against ("for <topic>", "against the starting paper"), once there are any. */
  against: string | null;
  anyScored: boolean;
  /** Rough input tokens of one scoring call. */
  tokensIn: number;
  aiReady: boolean;
  hasTopic: boolean;
  provider: ProviderConfig | null;
  onStop: () => void;
  onScore: () => void;
}) {
  if (!graph) return null;
  const parts: string[] = [`${graph.nodes.length} paper${graph.nodes.length === 1 ? "" : "s"}`];
  if (local) {
    const found = graph.referenceCount - graph.unmatchedRefs;
    parts.push(
      graph.referenceCount > 0
        ? `Cites ${graph.referenceCount} references · ${found} found on OpenAlex · ${graph.unmatchedRefs} unmatched`
        : "No references found in this PDF",
    );
  }
  if (graph.truncated) parts.push("showing the most cited");
  if (against) parts.push(`scores ${against}`);
  if (pending > 0) {
    parts.push(`scoring ${total - pending}/${total}`);
    if (provider && (provider.triagePriceIn || provider.triagePriceOut)) {
      parts.push(`≈ ${usd((pending * (tokensIn * provider.triagePriceIn + TRIAGE_OUT * provider.triagePriceOut)) / 1_000_000)}`);
    }
  }
  return (
    <div className="flex h-8 shrink-0 items-center gap-3 border-b border-border bg-bg px-4 text-[12px] text-muted">
      <span className="min-w-0 truncate">{parts.join(" · ")}</span>
      {!aiReady && hasTopic && (
        <button className="shrink-0 underline underline-offset-2 hover:text-fg" onClick={() => useApp.getState().navigate({ name: "settings", tab: "ai" })}>
          Set up an AI provider to score these papers
        </button>
      )}
      <div className="flex-1" />
      {pending > 0 && (
        <Button size="sm" variant="ghost" icon={<Square size={9} fill="currentColor" />} onClick={onStop} className="h-6">
          Stop
        </Button>
      )}
      {pending === 0 && unscored > 0 && (
        <Button size="sm" variant="ghost" icon={<RotateCw size={11} />} onClick={onScore} className="h-6">
          {anyScored ? `Score the other ${unscored}` : unscored === 1 ? "Score this paper" : `Score these ${unscored} papers`}
        </Button>
      )}
    </div>
  );
}

function Canvas({
  graph,
  pending,
  selected,
  onSelect,
  onExpand,
}: {
  graph: CitationGraph;
  pending: Set<string>;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onExpand: (id: string) => void;
}) {
  const flow = useReactFlow();
  // Positions only change when papers come or go, or when scoring ends: not on every score.
  const settled = pending.size === 0;
  const shape = `${graph.nodes.map((n) => n.id).join(",")}|${settled}`;
  const { placed, captions } = useMemo(() => layout(graph), [shape]);

  const nodes = useMemo(() => {
    const byId = new Map(graph.nodes.map((n) => [n.id, n]));
    const papers: PaperFlowNode[] = placed.map((p) => ({
      id: p.node.id,
      type: "paper",
      position: { x: p.x, y: p.y },
      data: { node: byId.get(p.node.id) ?? p.node, seed: p.node.id === graph.seedId, busy: pending.has(p.node.id), selected: p.node.id === selected },
      draggable: false,
      ariaLabel: p.node.paper.title,
    }));
    const heads: CaptionFlowNode[] = captions.map((c) => ({
      id: `caption:${c.level}`,
      type: "caption",
      position: { x: c.x, y: c.y },
      data: { label: c.label },
      draggable: false,
      selectable: false,
      focusable: false,
    }));
    return [...heads, ...papers];
  }, [placed, captions, graph, pending, selected]);

  const edges = useMemo<Edge[]>(
    () =>
      graph.edges.map((e) => {
        const near = selected != null && (e.from === selected || e.to === selected);
        const color = near ? "var(--color-fg)" : "var(--color-border-strong)";
        return {
          id: `${e.from}>${e.to}`,
          source: e.from,
          target: e.to,
          focusable: false,
          zIndex: near ? 1 : 0,
          style: { stroke: color, strokeWidth: near ? 1.5 : 1 },
          markerEnd: { type: MarkerType.ArrowClosed, width: 14, height: 14, color },
        };
      }),
    [graph.edges, selected],
  );

  // Frame the graph whenever papers are added.
  const count = graph.nodes.length;
  useEffect(() => {
    const id = requestAnimationFrame(() => void flow.fitView({ padding: 0.12, duration: 250, maxZoom: 1.1 }));
    return () => cancelAnimationFrame(id);
  }, [count]);

  return (
    <ReactFlow
      className="scout-graph"
      nodes={nodes}
      edges={edges}
      nodeTypes={nodeTypes}
      nodesDraggable={false}
      nodesConnectable={false}
      elementsSelectable={false}
      zoomOnDoubleClick={false}
      minZoom={0.15}
      maxZoom={1.75}
      fitView
      fitViewOptions={{ padding: 0.12, maxZoom: 1.1 }}
      proOptions={{ hideAttribution: true }}
      onNodeClick={(_, n) => n.type === "paper" && onSelect(n.id === selected ? null : n.id)}
      onNodeDoubleClick={(_, n) => n.type === "paper" && onExpand(n.id)}
      onPaneClick={() => onSelect(null)}
    >
      <Background variant={BackgroundVariant.Dots} gap={20} size={1} />
      <Controls showInteractive={false} position="bottom-left" />
      {graph.nodes.length > MINIMAP_FROM && <MiniMap pannable zoomable position="bottom-right" />}
    </ReactFlow>
  );
}

import { ExternalLink, FilePlus2, Inbox, Network, Plus, Quote, X } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { AbstractDisclosure } from "../../components/inbox/reader/AnalysisBody";
import { addTo, addedTo, followSource, newTopicFromPaper, openLink, refreshItems, showItem } from "../../components/inbox/actions";
import { itemDate, longDate } from "../../components/inbox/format";
import { Button, ScorePill, Spinner } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { GraphNode, InboxRef, ItemId, Paper, Topic } from "../../lib/types";
import { canExpand } from "./layout";

/** Details and actions for the paper selected on the canvas. */
export function NodePanel({
  node,
  topic,
  against,
  onExplore,
  scoring,
  scoreError,
  aiReady,
  onClose,
  onAdded,
}: {
  node: GraphNode;
  topic: Topic | null;
  /** Title of the paper its scores are measured against, when that is not the topic. */
  against: string | null;
  /** Opens a new graph starting from a paper of this one. */
  onExplore: (paper: Paper) => void;
  /** The paper is being scored. */
  scoring: boolean;
  /** Why the paper could not be scored in the latest run. */
  scoreError: string | null;
  aiReady: boolean;
  onClose: () => void;
  /** The paper became an item of `topic`. */
  onAdded: (node: GraphNode, ref: InboxRef) => void;
}) {
  const [adding, setAdding] = useState(false);
  const hasTopics = useApp((s) => s.topics.length > 0);
  const p = node.paper;
  const date = itemDate(p.published);
  const when = date ? longDate(date) : p.year ? String(p.year) : "";
  const approx = node.scoresFrom !== "analysis";
  const inTopic = topic ? p.inInbox.find((r) => r.topicId === topic.id) : undefined;
  const inbox = inTopic ?? p.inInbox[0];
  const localPath = p.local?.path ?? null;

  const add = async () => {
    if (!topic) return;
    setAdding(true);
    try {
      const id: ItemId = await api.addPaper(topic.id, p, localPath);
      refreshItems();
      // Scores against a paper are not the item's own: it is triaged for its new place.
      onAdded(node, { topicId: topic.id, itemId: id, value: against ? null : node.value, risk: against ? null : node.risk });
      toast.success(addedTo(topic), {
        description: p.title,
        action: { label: "Open", onClick: () => showItem(topic.id, id) },
      });
    } catch (e) {
      toast.error(errMsg(e));
    } finally {
      setAdding(false);
    }
  };

  return (
    <aside className="flex h-full w-[320px] shrink-0 flex-col border-l border-border bg-surface animate-fade-in">
      <div className="flex h-10 shrink-0 items-center justify-between border-b border-border pl-4 pr-2">
        <span className="truncate text-[12px] text-muted">{[p.venue, when].filter(Boolean).join(" · ") || "Paper"}</span>
        <Button size="icon" variant="ghost" aria-label="Close" onClick={onClose} className="h-7 w-7">
          <X size={14} />
        </Button>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-4">
        <h2 className="selectable text-[15px] font-semibold leading-snug text-fg text-balance">{p.title}</h2>
        {p.authors && <p className="selectable mt-1.5 line-clamp-3 text-[12.5px] leading-5 text-muted">{p.authors}</p>}
        {p.citedByCount > 0 && <p className="mt-1 text-[12px] text-faint">{p.citedByCount.toLocaleString()} citations</p>}

        <div className="mt-3 flex items-center gap-3 text-[12px] text-muted">
          <span className="inline-flex items-center gap-1.5">
            Value <ScorePill kind="value" score={node.value} approx={approx} />
          </span>
          <span className="inline-flex items-center gap-1.5">
            Risk <ScorePill kind="risk" score={node.risk} approx={approx} />
          </span>
          {scoring && <Spinner className="h-3 w-3 text-muted" />}
        </div>
        {against && node.value != null && (
          <p className="mt-2 line-clamp-2 text-[12px] text-faint" title={against}>
            Scored against “{against}”
          </p>
        )}
        {node.value == null && !scoring && (
          <p className="selectable mt-2 break-words text-[12px] text-faint">
            {!topic
              ? hasTopics
                ? "Pick a topic to score this paper."
                : "Create a topic to score these papers."
              : scoreError
                ? `Couldn't score this paper: ${scoreError}`
                : aiReady
                  ? "Not scored yet."
                  : "Set up an AI provider to score this paper."}
          </p>
        )}

        {node.oneLiner && <p className="selectable mt-4 border-l-2 border-border-strong pl-3 text-[13.5px] leading-[1.55] text-fg text-pretty">{node.oneLiner}</p>}
        {node.reason && (
          <div className="mt-4">
            <h3 className="mb-1 text-[12.5px] font-semibold text-fg">Why it was scored this way</h3>
            <p className="selectable text-[12.5px] leading-[1.6] text-fg/85">{node.reason}</p>
          </div>
        )}

        <div className="mt-5 flex flex-col items-stretch gap-1.5">
          {p.url && (
            <Button size="sm" variant="outline" icon={<ExternalLink size={13} />} onClick={() => void openLink(p.url)}>
              Open link
            </Button>
          )}
          {inbox ? (
            <Button size="sm" variant="outline" icon={<Inbox size={13} />} onClick={() => showItem(inbox.topicId, inbox.itemId)}>
              Open in inbox
            </Button>
          ) : null}
          {topic && !inTopic && (
            <Button size="sm" variant="primary" icon={<Plus size={13} />} loading={adding} onClick={() => void add()}>
              <span className="truncate">{addTo(topic)}</span>
            </Button>
          )}
          {node.round > 0 && (
            <Button size="sm" variant="outline" icon={<Network size={13} />} onClick={() => onExplore(p)}>
              Explore from here
            </Button>
          )}
          {topic?.kind === "topic" && p.openalexId && (
            <Button size="sm" variant="outline" icon={<Quote size={13} />} onClick={() => void followSource(topic.id, "citations", p.openalexId!, p.title)}>
              Follow new citations
            </Button>
          )}
          <Button
            size="sm"
            variant="outline"
            icon={<FilePlus2 size={13} />}
            onClick={() => void newTopicFromPaper({ kind: "paper", paper: p }, localPath)}
          >
            New topic from this paper
          </Button>
        </div>
        {canExpand(node) && <p className="mt-2 text-[11.5px] text-faint">Double-click a paper to add the papers around it.</p>}

        <AbstractDisclosure abstract={p.abstract} />
      </div>
    </aside>
  );
}

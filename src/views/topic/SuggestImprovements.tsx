// "Suggest improvements": the AI proposes a better profile and keywords from the topic's
// liked and disliked items. The proposal is shown as a diff and only changes the draft when
// applied; the user then saves the topic as usual.

import { Minus, Plus, Sparkles } from "lucide-react";
import { useState } from "react";
import { toast } from "sonner";
import { Button, Dialog, Tip, cx } from "../../components/ui";
import { useAiReady } from "../../hooks/useAiReady";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Topic, TopicSuggestion } from "../../lib/types";
import type { TopicPatch } from "./topicMeta";

/** Matches MIN_FEEDBACK_FOR_SUGGESTIONS in core/topic_ops.rs. */
const MIN_REACTIONS = 5;

export function SuggestImprovementsButton({ topic, set }: { topic: Topic; set: TopicPatch }) {
  const ai = useAiReady();
  const stats = useApp((s) => s.stats.find((t) => t.topicId === topic.id));
  const [working, setWorking] = useState(false);
  const [proposal, setProposal] = useState<TopicSuggestion | null>(null);

  if (topic.id === 0) return null;
  const reactions = (stats?.liked ?? 0) + (stats?.disliked ?? 0);
  const enough = reactions >= MIN_REACTIONS;
  const hint = !enough
    ? `Rate at least ${MIN_REACTIONS} items of this topic with thumbs up or down first (${reactions} so far).`
    : ai !== "ready"
      ? "Set up an AI provider in Settings first."
      : `Learn from your ${stats?.liked ?? 0} liked and ${stats?.disliked ?? 0} disliked items. Uses one deep-model call.`;

  const suggest = async () => {
    setWorking(true);
    try {
      setProposal(await api.suggestTopicChanges(topic));
    } catch (e) {
      toast.error(`Couldn't suggest improvements: ${errMsg(e)}`);
    } finally {
      setWorking(false);
    }
  };

  const apply = () => {
    if (!proposal) return;
    set({ profile: proposal.profile, keywords: proposal.keywords, excludedKeywords: proposal.excludedKeywords });
    setProposal(null);
    toast.success("Suggestions applied", { description: "Review the profile and keywords, then save the topic." });
  };

  return (
    <>
      <Tip label={hint}>
        <span tabIndex={enough && ai === "ready" ? -1 : 0}>
          <Button size="sm" variant="outline" icon={<Sparkles size={13} />} loading={working} disabled={!enough || ai !== "ready"} onClick={() => void suggest()}>
            Suggest improvements
          </Button>
        </span>
      </Tip>
      <Dialog
        open={proposal != null}
        onOpenChange={(o) => !o && setProposal(null)}
        title="Suggested improvements"
        description={proposal ? `Based on ${proposal.liked} liked and ${proposal.disliked} disliked items. Nothing changes until you apply.` : undefined}
        width={640}
        footer={
          <>
            <Button variant="ghost" onClick={() => setProposal(null)}>
              Dismiss
            </Button>
            <Button variant="primary" onClick={apply} disabled={!proposal || !hasChanges(topic, proposal)}>
              Apply to topic
            </Button>
          </>
        }
      >
        {proposal && <SuggestionDiff topic={topic} proposal={proposal} />}
      </Dialog>
    </>
  );
}

function hasChanges(topic: Topic, p: TopicSuggestion) {
  const same = (a: string[], b: string[]) => a.length === b.length && a.every((x, i) => x === b[i]);
  return topic.profile.trim() !== p.profile.trim() || !same(topic.keywords, p.keywords) || !same(topic.excludedKeywords, p.excludedKeywords);
}

function SuggestionDiff({ topic, proposal }: { topic: Topic; proposal: TopicSuggestion }) {
  const profileChanged = topic.profile.trim() !== proposal.profile.trim();
  return (
    <div className="space-y-5">
      {proposal.rationale && <p className="selectable text-[13px] leading-relaxed text-muted">{proposal.rationale}</p>}
      {!hasChanges(topic, proposal) && <p className="text-[13px] text-fg">No changes suggested: your profile and keywords already match your reactions.</p>}

      <div>
        <DiffHeading>Profile</DiffHeading>
        {profileChanged ? (
          <div className="space-y-1.5">
            <div className="selectable whitespace-pre-wrap rounded-md border border-bad/20 bg-bad/5 px-3 py-2 text-[12.5px] leading-relaxed text-muted line-through decoration-bad/40">
              {topic.profile.trim() || "(empty)"}
            </div>
            <div className="selectable whitespace-pre-wrap rounded-md border border-good/20 bg-good/5 px-3 py-2 text-[12.5px] leading-relaxed text-fg">
              {proposal.profile.trim()}
            </div>
          </div>
        ) : (
          <p className="text-[12.5px] text-faint">Unchanged</p>
        )}
      </div>

      <ListDiff title="Keywords" before={topic.keywords} after={proposal.keywords} />
      <ListDiff title="Excluded keywords" before={topic.excludedKeywords} after={proposal.excludedKeywords} />
    </div>
  );
}

function DiffHeading({ children }: { children: string }) {
  return <h3 className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-faint">{children}</h3>;
}

function ListDiff({ title, before, after }: { title: string; before: string[]; after: string[] }) {
  const has = (list: string[], k: string) => list.some((x) => x.toLowerCase() === k.toLowerCase());
  const removed = before.filter((k) => !has(after, k));
  const chips = [
    ...after.map((k) => ({ k, kind: has(before, k) ? "kept" : "added" })),
    ...removed.map((k) => ({ k, kind: "removed" })),
  ];
  return (
    <div>
      <DiffHeading>{title}</DiffHeading>
      {chips.length === 0 ? (
        <p className="text-[12.5px] text-faint">None</p>
      ) : (
        <div className="flex flex-wrap gap-1">
          {chips.map(({ k, kind }) => (
            <span
              key={`${kind}:${k}`}
              className={cx(
                "inline-flex items-center gap-1 rounded border px-1.5 py-px text-[12px]",
                kind === "added" && "border-good/25 bg-good/10 text-good",
                kind === "removed" && "border-bad/25 bg-bad/10 text-bad line-through",
                kind === "kept" && "border-border bg-subtle text-muted",
              )}
            >
              {kind === "added" && <Plus size={11} />}
              {kind === "removed" && <Minus size={11} />}
              {k}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

import { Check, Sparkles } from "lucide-react";
import { useState, type ReactNode } from "react";
import { toast } from "sonner";
import { Badge } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { Topic } from "../../../lib/types";
import { TopicHero, type TopicSeed } from "../../topic/TopicHero";
import { fmtInterval } from "../../topic/topicMeta";
import { StepNav } from "./StepChrome";

export function TopicStep({
  created,
  onCreated,
  onNext,
  onBack,
  onConfigureAi,
}: {
  created: Topic | null;
  onCreated: (t: Topic) => void;
  onNext: () => void;
  onBack: () => void;
  onConfigureAi: () => void;
}) {
  const loadTopics = useApp((s) => s.loadTopics);
  const [draft, setDraft] = useState<Topic | null>(null);
  /** The paper the draft was built around; it becomes the topic's first item. */
  const [seed, setSeed] = useState<TopicSeed | null>(null);
  const [saving, setSaving] = useState(false);

  const create = async () => {
    if (!draft) return;
    setSaving(true);
    try {
      const saved = await api.saveTopic({ ...draft, id: 0 });
      if (seed) {
        await api.addPaper(saved.id, seed.paper, seed.localPath).catch((e) => {
          toast.warning(`Couldn't add “${seed.paper.title}” to the topic`, { description: errMsg(e) });
        });
      }
      await loadTopics().catch(() => undefined);
      onCreated(saved);
      toast.success(`${saved.name} created`);
      onNext();
    } catch (e) {
      toast.error(`Couldn't create the topic: ${errMsg(e)}`);
    } finally {
      setSaving(false);
    }
  };

  if (created) {
    return (
      <div>
        <TopicSummary topic={created} done />
        <StepNav onBack={onBack} onNext={onNext} />
      </div>
    );
  }

  if (!draft) {
    return (
      <div>
        <TopicHero
          title="What do you want to follow?"
          subtitle="One sentence is enough. Scout picks the sources, keywords and scoring for you."
          onGenerated={(t, description, from) => {
            setSeed(from ?? null);
            setDraft({ ...t, id: 0, description: t.description || description });
          }}
          onConfigureAi={onConfigureAi}
        />
        <p className="mt-6 text-[12.5px] leading-relaxed text-faint">
          Only here to read papers? Skip this step. You can look papers up and open PDFs without a topic, and Scout keeps them in My papers, in
          the sidebar.
        </p>
        <StepNav onBack={onBack} onSkip={onNext} skipLabel="Skip for now" />
      </div>
    );
  }

  return (
    <div>
      <TopicSummary topic={draft} />
      <p className="mt-3 text-[12px] text-faint">
        {draft.keywords.length === 0
          ? "This draft has no keywords yet, so its sources won't find anything. Add some from the topic's settings once it's created."
          : "You can fine-tune everything later from the topic's settings."}
      </p>
      <StepNav
        onBack={() => setDraft(null)}
        onSkip={() => setDraft(null)}
        skipLabel="Start over"
        onNext={create}
        nextLabel="Create topic"
        nextLoading={saving}
      />
    </div>
  );
}

function TopicSummary({ topic, done }: { topic: Topic; done?: boolean }) {
  const enabled = topic.sources.filter((s) => s.enabled);
  return (
    <div className="animate-fade-in">
      <div className="mb-5 flex items-center gap-2 text-[13px] text-muted">
        {done ? (
          <>
            <Check size={14} className="text-good" /> Topic created
          </>
        ) : (
          <>
            <Sparkles size={13} /> Here's the draft. Review it, then create the topic.
          </>
        )}
      </div>
      <div className="rounded-xl border border-border bg-surface shadow-card">
        <div className="flex items-start gap-3 border-b border-border p-4">
          <span
            className="flex h-11 w-11 shrink-0 items-center justify-center rounded-lg text-[22px]"
            style={{ background: `color-mix(in srgb, ${topic.color || "#71717a"} 16%, transparent)` }}
          >
            {topic.icon || "🔭"}
          </span>
          <div className="min-w-0">
            <div className="text-[16px] font-semibold tracking-[-0.01em] text-fg">{topic.name}</div>
            {topic.description && <div className="mt-0.5 text-[12.5px] leading-relaxed text-muted">{topic.description}</div>}
          </div>
        </div>
        <dl className="divide-y divide-border text-[12.5px]">
          <SummaryRow label="Sources">
            <div className="flex flex-wrap gap-1">
              {enabled.length ? enabled.map((s) => <Badge key={s.id}>{s.label || s.kind}</Badge>) : <span className="text-muted">None yet</span>}
            </div>
          </SummaryRow>
          <SummaryRow label="Keywords">
            <span className="text-fg">{topic.keywords.length ? topic.keywords.slice(0, 10).join(", ") + (topic.keywords.length > 10 ? "…" : "") : "None"}</span>
          </SummaryRow>
          <SummaryRow label="Profile">
            <span className="line-clamp-3 text-fg">{topic.profile || "Not set"}</span>
          </SummaryRow>
          <SummaryRow label="Scans">
            <span className="text-fg">Every {fmtInterval(topic.scanIntervalMinutes)}, {topic.scoring.kind} scoring</span>
          </SummaryRow>
        </dl>
      </div>
    </div>
  );
}

function SummaryRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[96px_1fr] gap-3 px-4 py-2.5">
      <dt className="text-muted">{label}</dt>
      <dd className="min-w-0">{children}</dd>
    </div>
  );
}

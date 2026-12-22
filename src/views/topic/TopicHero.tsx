// "What do you want to follow?" — describe a topic in one sentence and let the AI draft it.
// Used by the topic editor for new topics and by onboarding.

import { ArrowRight, FileText, PencilLine, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { RadarSweep } from "../../components/forms/brand";
import { pickPdf } from "../../components/inbox/actions";
import { Note } from "../../components/forms/layout";
import { Button, Kbd, Spinner, cx } from "../../components/ui";
import { useAiReady } from "../../hooks/useAiReady";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { Topic } from "../../lib/types";
import { EXAMPLE_TOPICS } from "./topicMeta";

const MOD_KEY = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl";

const STAGES = ["Reading your description…", "Choosing sources…", "Picking keywords…", "Writing your profile…", "Tuning the scoring…"];

export function TopicHero({
  onGenerated,
  onManual,
  onConfigureAi,
  title = "What do you want to follow?",
  subtitle = "Describe it like you would to a colleague. Scout drafts the sources, keywords and scoring, and you review everything before saving.",
}: {
  onGenerated: (topic: Topic, description: string) => void;
  onManual?: () => void;
  /** Where "set up a provider" leads. Defaults to Settings → AI providers. */
  onConfigureAi?: () => void;
  title?: string;
  subtitle?: string;
}) {
  const navigate = useApp((s) => s.navigate);
  const ai = useAiReady();
  const [text, setText] = useState("");
  const [working, setWorking] = useState(false);

  const canGenerate = ai === "ready" && text.trim().length >= 3 && !working;

  const generate = async () => {
    if (!canGenerate) return;
    setWorking(true);
    try {
      const topic = await api.generateTopic(text.trim());
      onGenerated(topic, text.trim());
    } catch (e) {
      toast.error(`Couldn't draft the topic: ${errMsg(e)}`);
    } finally {
      setWorking(false);
    }
  };

  if (working) return <Drafting description={text.trim()} />;

  return (
    <div className="mx-auto w-full max-w-[620px] animate-fade-in">
      <h1 className="text-[30px] font-semibold leading-tight tracking-[-0.025em] text-fg">{title}</h1>
      <p className="mt-2 max-w-[56ch] text-[13.5px] leading-relaxed text-muted">{subtitle}</p>

      <div className="mt-7 rounded-xl border border-border bg-surface shadow-card transition-colors focus-within:border-accent focus-within:ring-4 focus-within:ring-accent/10">
        <textarea
          autoFocus
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
              e.preventDefault();
              void generate();
            }
          }}
          rows={3}
          placeholder="e.g. New results on sodium-ion and solid-state batteries for grid storage, especially anything with real cycle-life data"
          className="block w-full resize-none rounded-t-xl bg-transparent px-4 pt-4 text-[16px] leading-relaxed text-fg placeholder:text-faint focus:outline-none"
        />
        <div className="flex items-center justify-between gap-3 px-3 pb-3 pt-1">
          <span className="pl-1 text-[11.5px] text-faint">
            <Kbd>{MOD_KEY}</Kbd> <Kbd>Enter</Kbd> to draft
          </span>
          <Button variant="primary" size="lg" icon={<Sparkles size={15} />} disabled={!canGenerate} onClick={generate}>
            Set up with AI
          </Button>
        </div>
      </div>

      <div className="mt-4 flex flex-wrap gap-1.5">
        {EXAMPLE_TOPICS.map((ex) => (
          <button
            key={ex}
            type="button"
            onClick={() => setText(ex)}
            className={cx(
              "rounded-full border px-3 py-1 text-[12.5px] transition-colors",
              text === ex ? "border-accent bg-accent text-accent-fg" : "border-border bg-surface text-muted hover:border-border-strong hover:text-fg",
            )}
          >
            {ex}
          </button>
        ))}
      </div>

      {ai === "checking" && (
        <div className="mt-6 flex items-center gap-2 text-[12.5px] text-faint">
          <Spinner className="h-3.5 w-3.5" /> Checking your AI provider…
        </div>
      )}
      {(ai === "no-provider" || ai === "no-key") && (
        <Note tone="warn" className="mt-6">
          <div className="font-medium">{ai === "no-key" ? "Your AI provider has no API key yet." : "No AI provider is set up yet."}</div>
          <div className="mt-0.5 text-muted">
            Drafting with AI uses your own provider.{" "}
            <button
              type="button"
              className="font-medium text-fg underline underline-offset-2"
              onClick={onConfigureAi ?? (() => navigate({ name: "settings", tab: "ai" }))}
            >
              Set one up
            </button>{" "}
            or build the topic by hand.
          </div>
        </Note>
      )}

      {onManual && (
        <div className="mt-8 border-t border-border pt-5">
          <button type="button" onClick={onManual} className="group inline-flex items-center gap-2 text-[13px] text-muted hover:text-fg">
            <PencilLine size={14} />
            Set up manually instead
            <ArrowRight size={13} className="transition-transform group-hover:translate-x-0.5" />
          </button>
          <button
            type="button"
            onClick={() => void pickPdf()}
            className="mt-2 flex items-center gap-2 pl-[22px] text-[12.5px] text-faint hover:text-fg"
          >
            <FileText size={13} />
            or start from a PDF
          </button>
        </div>
      )}
    </div>
  );
}

function Drafting({ description }: { description: string }) {
  const [stage, setStage] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setStage((s) => Math.min(s + 1, STAGES.length - 1)), 2200);
    return () => clearInterval(t);
  }, []);

  return (
    <div className="mx-auto flex w-full max-w-[520px] flex-col items-center py-10 text-center animate-fade-in" role="status" aria-live="polite">
      <RadarSweep size={132} />
      <div className="mt-8 h-6 text-[15px] font-medium text-fg">
        <span key={stage} className="inline-block animate-slide-up">
          {STAGES[stage]}
        </span>
      </div>
      <p className="mt-2 max-w-[44ch] text-[12.5px] leading-relaxed text-muted">“{description}”</p>
      <div className="mt-6 flex gap-1.5">
        {STAGES.map((_, i) => (
          <span key={i} className={cx("h-1 w-6 rounded-full transition-colors duration-500", i <= stage ? "bg-fg" : "bg-border")} />
        ))}
      </div>
    </div>
  );
}

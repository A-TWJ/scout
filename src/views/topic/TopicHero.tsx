// "What do you want to follow?" — describe a topic in one sentence and let the AI draft it,
// or start from a paper (a pasted DOI, arXiv id or link, a PDF, or "New topic from this paper").
// Used by the topic editor for new topics and by onboarding.

import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ArrowRight, FileText, PencilLine, Sparkles } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { RadarSweep } from "../../components/forms/brand";
import { Note } from "../../components/forms/layout";
import { Button, Kbd, Spinner, cx } from "../../components/ui";
import { useAiReady } from "../../hooks/useAiReady";
import { canLeaveEditor } from "../../components/inbox/actions";
import { api, errMsg, isRateLimited } from "../../lib/api";
import { useApp, type PaperStart } from "../../lib/store";
import type { Paper, PaperRef, Topic } from "../../lib/types";
import { EXAMPLE_TOPICS } from "./topicMeta";

const MOD_KEY = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘" : "Ctrl";

const STAGES = ["Reading your description…", "Choosing sources…", "Picking keywords…", "Writing your profile…", "Tuning the scoring…"];
const PAPER_STAGES = ["Looking up the paper…", "Reading the abstract…", "Choosing sources…", "Picking keywords…", "Writing your profile…"];

/** The paper a new topic was drafted from: it becomes the topic's first item. */
export interface TopicSeed {
  paper: Paper;
  /** A PDF from the user's computer to keep as the item's document. */
  localPath: string | null;
  /** Why OpenAlex could not be asked about the paper, when that failed. */
  lookupError?: string | null;
}

/** Whether the text is a paper reference rather than a description: an OpenAlex work id, an
 *  arXiv id, a DOI, or a link naming one (mirrors parse_work_ref in sources/follow.rs). */
export function looksLikePaper(text: string): boolean {
  const s = text.trim().replace(/^(arxiv|doi):\s+/i, "$1:");
  if (!s || /\s/.test(s)) return false;
  return (
    /^(openalex:|https?:\/\/(api\.)?openalex\.org\/(works\/)?)?W\d+\/?$/i.test(s) ||
    /^(arxiv:)?(\d{4}\.\d{4,5}|[a-z][a-z.-]*\/\d{7})(v\d+)?$/i.test(s) ||
    /^https?:\/\/(www\.|export\.)?arxiv\.org\/(abs|pdf|html)\//i.test(s) ||
    /^(doi:)?10\.\d{4,9}\/\S+$/i.test(s) ||
    /^https?:\/\/\S*10\.\d{4,9}\/\S+$/i.test(s)
  );
}

const fileName = (path: string) => path.split(/[\\/]/).pop() || path;

export function TopicHero({
  onGenerated,
  onManual,
  onConfigureAi,
  start,
  title = "What do you want to follow?",
  subtitle = "Describe it like you would to a colleague. Scout drafts the sources, keywords and scoring, and you review everything before saving.",
}: {
  /** `seed` is set when the topic was drafted from a paper. */
  onGenerated: (topic: Topic, description: string, seed?: TopicSeed) => void;
  onManual?: () => void;
  /** A paper to draft from right away ("New topic from this paper"). */
  start?: PaperStart | null;
  /** Where "set up a provider" leads. Defaults to Settings → AI providers. */
  onConfigureAi?: () => void;
  title?: string;
  subtitle?: string;
}) {
  const navigate = useApp((s) => s.navigate);
  const ai = useAiReady();
  const [text, setText] = useState("");
  /** What is being drafted from, shown while it runs. */
  const [working, setWorking] = useState<{ what: string; paper: boolean } | null>(null);
  const started = useRef<PaperStart | null>(null);

  const isPaper = looksLikePaper(text);
  // Starting from a paper works without AI (a simpler draft from its OpenAlex keywords).
  const canGenerate = (isPaper || ai === "ready") && text.trim().length >= 3 && !working;

  const fromPaper = async (ref: PaperRef, what: string, localPath: string | null = null) => {
    setWorking({ what, paper: true });
    try {
      const res = await api.generateTopicFromPaper(ref);
      if (res.aiError) toast.warning("Drafted without AI", { description: res.aiError });
      // Without keywords the topic's sources search for nothing.
      if (res.topic.keywords.length === 0) {
        const why = res.lookupError ? `Scout couldn't reach OpenAlex (${res.lookupError}), so it has no keywords for this paper.` : "Scout found no keywords for this paper.";
        // Onboarding has no keyword editor: keywords are added once the topic exists.
        const inEditor = useApp.getState().route.name === "topic-editor";
        const offerKey = isRateLimited(res.lookupError) && inEditor;
        toast.warning(inEditor ? "Add keywords before saving" : "Add keywords once the topic is created", {
          description: `${why} The topic's sources search for its keywords.`,
          duration: 10_000,
          action: offerKey
            ? {
                label: "Add an OpenAlex key",
                onClick: async () => {
                  if (await canLeaveEditor()) navigate({ name: "settings", tab: "general" });
                },
              }
            : undefined,
        });
      }
      onGenerated(res.topic, res.topic.description, {
        paper: res.paper,
        localPath: localPath ?? res.paper.local?.path ?? null,
        lookupError: res.lookupError,
      });
    } catch (e) {
      toast.error(`Couldn't set up the topic: ${errMsg(e)}`);
    } finally {
      setWorking(null);
    }
  };

  // "New topic from this paper" from elsewhere: draft right away, once.
  useEffect(() => {
    if (!start || started.current === start) return;
    started.current = start;
    useApp.getState().clearTopicFromPaper();
    const ref = start.ref;
    const what = ref.kind === "paper" ? ref.paper.title : ref.kind === "file" ? fileName(ref.path) : ref.kind === "ref" ? ref.input : "this paper";
    void fromPaper(ref, what, start.localPath);
  }, [start]);

  const generate = async () => {
    if (!canGenerate) return;
    const description = text.trim();
    if (isPaper) return fromPaper({ kind: "ref", input: description }, description);
    setWorking({ what: description, paper: false });
    try {
      const topic = await api.generateTopic(description);
      onGenerated(topic, description);
    } catch (e) {
      toast.error(`Couldn't draft the topic: ${errMsg(e)}`);
    } finally {
      setWorking(null);
    }
  };

  const startFromPdf = async () => {
    let path: string | string[] | null;
    try {
      path = await openDialog({ multiple: false, filters: [{ name: "PDF", extensions: ["pdf"] }] });
    } catch (e) {
      toast.error(errMsg(e));
      return;
    }
    if (typeof path === "string") void fromPaper({ kind: "file", path }, fileName(path), path);
  };

  if (working) return <Drafting description={working.what} stages={working.paper ? PAPER_STAGES : STAGES} />;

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
            {isPaper ? (
              "Looks like a paper. Scout reads it and builds the topic around it."
            ) : (
              <>
                <Kbd>{MOD_KEY}</Kbd> <Kbd>Enter</Kbd> to draft
              </>
            )}
          </span>
          <Button
            variant="primary"
            size="lg"
            icon={isPaper ? <FileText size={15} /> : <Sparkles size={15} />}
            disabled={!canGenerate}
            onClick={generate}
          >
            {isPaper ? "Set up from this paper" : "Set up with AI"}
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
            or build the topic by hand. Starting from a paper (a DOI, arXiv id or PDF) works without AI.
          </div>
        </Note>
      )}

      <div className="mt-8 border-t border-border pt-5">
        {onManual && (
          <button type="button" onClick={onManual} className="group mb-2 inline-flex items-center gap-2 text-[13px] text-muted hover:text-fg">
            <PencilLine size={14} />
            Set up manually instead
            <ArrowRight size={13} className="transition-transform group-hover:translate-x-0.5" />
          </button>
        )}
        <button
          type="button"
          onClick={() => void startFromPdf()}
          className={cx("flex items-center gap-2 text-[12.5px] text-faint hover:text-fg", onManual && "pl-[22px]")}
        >
          <FileText size={13} />
          {onManual ? "or start from a PDF" : "Or start from a PDF"}
        </button>
      </div>
    </div>
  );
}

function Drafting({ description, stages }: { description: string; stages: string[] }) {
  const [stage, setStage] = useState(0);
  useEffect(() => {
    const t = setInterval(() => setStage((s) => Math.min(s + 1, stages.length - 1)), 2200);
    return () => clearInterval(t);
  }, [stages]);

  return (
    <div className="mx-auto flex w-full max-w-[520px] flex-col items-center py-10 text-center animate-fade-in" role="status" aria-live="polite">
      <RadarSweep size={132} />
      <div className="mt-8 h-6 text-[15px] font-medium text-fg">
        <span key={stage} className="inline-block animate-slide-up">
          {stages[stage]}
        </span>
      </div>
      <p className="mt-2 max-w-[44ch] text-[12.5px] leading-relaxed text-muted">“{description}”</p>
      <div className="mt-6 flex gap-1.5">
        {stages.map((_, i) => (
          <span key={i} className={cx("h-1 w-6 rounded-full transition-colors duration-500", i <= stage ? "bg-fg" : "bg-border")} />
        ))}
      </div>
    </div>
  );
}

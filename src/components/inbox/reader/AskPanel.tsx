// "Ask about this": questions about one item, answered by the deep model from the item's
// full text. The conversation is stored per item and reloaded with it. The same conversation
// shows under an item's analysis and beside its document in the reader, where a question can
// be about the passage that is selected.
//
// An answer comes from the item alone unless the reader turns something on for it here: a
// lookup of related papers in OpenAlex, or the AI provider's web search. Both need their
// setting on first (Settings → AI providers), start off each time, and say what is sent.

import { ChevronRight, Globe, GraduationCap, MessageSquare, SendHorizontal, StickyNote, Trash2, X } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { toast } from "sonner";
import { useAiReady } from "../../../hooks/useAiReady";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { AskContext, ChatMessage, Item, LookupSource, ProviderConfig, ReaderView } from "../../../lib/types";
import { Button, Input, Spinner, Textarea, Tip, cx } from "../../ui";
import { openLink } from "../actions";
import { Markdown } from "./AnalysisBody";

/** Matches MAX_QUESTION_CHARS in core/ask.rs. */
const MAX_QUESTION = 4000;
/** Matches MAX_LOOKUPS in core/ask.rs. */
const MAX_LOOKUPS = 3;

const SOURCE_LABEL: Record<string, string> = {
  "full-document": "From the full document",
  "extracted-text": "From the document text",
  "recognised-text": "From the text Scout read in the scan",
  abstract: "From the abstract only: the full text was not available",
};

/** A question waiting for the reader to check the searches it would send. */
interface Plan {
  question: string;
  context: AskContext | null;
  queries: string[];
}

export function AskPanel({
  item,
  costHint,
  variant = "section",
  context = null,
  onClearContext,
  onPage,
  onSaveNote,
  onBusy,
  view = null,
  onAnswer,
  renderActions,
}: {
  item: Item;
  costHint: string | null;
  /** "section": a block that folds, under an item's analysis. "panel": fills the side of the reader. */
  variant?: "section" | "panel";
  /** The passage the next question is about. */
  context?: AskContext | null;
  onClearContext?: () => void;
  /** Goes to a page an answer cites. Without it, page references are plain text. */
  onPage?: (page: number) => void;
  /** Keeps an answer as a note on the document. */
  onSaveNote?: (message: ChatMessage, question: ChatMessage | null) => void;
  /** Told while a question is being answered, for a place that shows it when the panel is hidden. */
  onBusy?: (busy: boolean) => void;
  /** Where the reader is in the document open beside the panel. With it, an answer may act on
   *  the document: point at a place, make the marks the reader asked for. */
  view?: ReaderView | null;
  /** A new answer that acts on the document, for the place that has the document to do it. */
  onAnswer?: (message: ChatMessage) => void;
  /** What an answer did on the document, shown under it. */
  renderActions?: (message: ChatMessage) => ReactNode;
}) {
  const ai = useAiReady();
  const settings = useApp((s) => s.settings);
  const provider = useActiveProvider();
  const [open, setOpen] = useState(variant === "panel");
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [pending, setPending] = useState<{ question: string; context: AskContext | null; note: string } | null>(null);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [planning, setPlanning] = useState(false);
  // Online help is chosen here, for this conversation, and is off every time it opens.
  const [lookup, setLookup] = useState(false);
  const [web, setWeb] = useState(false);
  const endRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const follow = useRef(false);
  const latestContext = useRef(context);

  const mayLookup = !!settings?.assistantScholarLookup;
  const mayWeb = !!settings?.assistantWebSearch;
  const canWeb = provider?.kind === "anthropic";

  // Load the stored conversation; open the panel when there is one.
  useEffect(() => {
    let alive = true;
    setLookup(false);
    setWeb(false);
    setPlan(null);
    api
      .itemChat(item.id)
      .then((list) => {
        if (!alive) return;
        setMessages(list);
        if (list.length > 0) setOpen(true);
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [item.id]);

  // Keep the newest message in view after sending, not when the item opens.
  useEffect(() => {
    if (follow.current) void endRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [messages, pending, plan]);

  // A passage picked in the document is the start of a question about it.
  useEffect(() => {
    latestContext.current = context;
    if (context) {
      setOpen(true);
      inputRef.current?.focus();
    }
  }, [context]);

  const ready = ai === "ready";
  const busy = pending != null || planning;
  useEffect(() => {
    onBusy?.(busy);
  }, [busy, onBusy]);

  const answer = async (question: string, ctx: AskContext | null, lookups: string[]) => {
    follow.current = true;
    const note = lookups.length > 0 ? "Looking up related papers, then reading…" : web && mayWeb && canWeb ? "Reading, and searching the web if needed…" : "";
    setPending({ question, context: ctx, note });
    setPlan(null);
    try {
      const list = await api.askItem(item.id, question, { context: ctx, lookups, webSearch: web && mayWeb && canWeb, view });
      setMessages(list);
      // Not a passage picked while the answer was on its way: that one is for the next question.
      if (latestContext.current === ctx) onClearContext?.();
      const last = list[list.length - 1];
      if (last?.role === "assistant" && last.actions?.length) onAnswer?.(last);
    } catch (e) {
      toast.error(`Couldn't answer: ${errMsg(e)}`);
      setDraft((d) => d || question);
    } finally {
      setPending(null);
      inputRef.current?.focus();
    }
  };

  const send = async () => {
    const q = draft.trim();
    if (!q || busy || !ready) return;
    setDraft("");
    if (!(lookup && mayLookup)) return answer(q, context, []);
    // The searches are proposed first: nothing goes to OpenAlex until the reader has seen them.
    follow.current = true;
    setPlanning(true);
    try {
      const queries = await api.planLookup(item.id, q, context);
      setPlan({ question: q, context, queries: queries.length > 0 ? queries : [""] });
    } catch (e) {
      toast.error(`Couldn't prepare the lookup: ${errMsg(e)}`);
      setDraft((d) => d || q);
    } finally {
      setPlanning(false);
    }
  };

  const clear = async () => {
    try {
      await api.clearItemChat(item.id);
      setMessages([]);
      follow.current = false;
    } catch (e) {
      toast.error(`Couldn't clear the conversation: ${errMsg(e)}`);
    }
  };

  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      void send();
    }
  };

  const hasDoc = !!(item.pdfUrl || item.docPath);
  const placeholder = ready
    ? context
      ? "Ask about the selected passage…"
      : `Ask about this ${hasDoc ? "document" : "item"}, e.g. "Is the dataset public?"`
    : ai === "checking"
      ? ""
      : "Set up an AI provider in Settings → AI providers to ask questions.";
  const panel = variant === "panel";

  const thread = (
    <>
      {messages.length === 0 && pending == null && !plan && (
        <p className="mb-3 text-[12.5px] leading-relaxed text-muted">
          Ask a question and get an answer grounded in this item's {hasDoc ? "full text" : "abstract and metadata"}. The answer says when the {hasDoc ? "document" : "item"} doesn't
          cover it{panel ? ", and cites the pages it comes from" : ""}.
          {view && " You can also ask to be shown where something is (a passage, a figure, a table, an equation), or to have things highlighted, underlined, boxed, circled or noted for you, or a diagram drawn on the page."}
        </p>
      )}
      <div className="space-y-4">
        {messages.map((m, i) => (
          <Message
            key={m.id}
            message={m}
            onPage={onPage}
            onSaveNote={onSaveNote ? () => onSaveNote(m, messages[i - 1]?.role === "user" ? messages[i - 1] : null) : undefined}
            actions={m.role === "assistant" && m.actions?.length ? renderActions?.(m) : undefined}
          />
        ))}
        {(pending != null || planning) && (
          <>
            {pending && <Message message={{ id: -1, itemId: item.id, role: "user", content: pending.question, basedOn: null, context: pending.context, createdAt: 0 }} />}
            <div className="flex items-center gap-2 text-[12.5px] text-muted" aria-busy>
              <Spinner className="h-3.5 w-3.5" />
              {planning ? "Working out what to look up…" : pending?.note || `Reading the ${hasDoc ? "document" : "item"}…`}
            </div>
          </>
        )}
        {plan && <LookupPlan plan={plan} onChange={setPlan} onSearch={(queries) => void answer(plan.question, plan.context, queries)} onCancel={() => (setDraft(plan.question), setPlan(null))} />}
      </div>
      <div ref={endRef} />
    </>
  );

  const composer = (
    <div>
      {context && (
        <div className="mb-1.5 flex items-start gap-2 rounded-md border border-border bg-subtle px-2 py-1.5 text-[12px] text-muted">
          <span className="min-w-0 flex-1">
            <span className="font-medium text-fg">Selected{context.page ? ` on p. ${context.page}` : ""}: </span>
            <span className="selectable line-clamp-3">{context.quote}</span>
          </span>
          <button aria-label="Ask about the whole document instead" title="Ask about the whole document instead" className="shrink-0 rounded p-0.5 text-faint hover:text-fg" onClick={onClearContext}>
            <X size={12} />
          </button>
        </div>
      )}
      <div className="flex items-end gap-2">
        <Textarea
          ref={inputRef}
          rows={2}
          value={draft}
          maxLength={MAX_QUESTION}
          disabled={!ready || !!plan}
          placeholder={placeholder}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={onKey}
          className="min-h-0 resize-none"
        />
        <Tip label={ready ? "Send (Enter)" : "Set up an AI provider first"}>
          <span>
            <Button variant="primary" size="icon" aria-label="Send" loading={busy} disabled={!ready || !draft.trim() || !!plan} onClick={() => void send()} icon={<SendHorizontal size={14} />} />
          </span>
        </Tip>
      </div>
      {(mayLookup || mayWeb) && (
        <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
          {mayLookup && (
            <Toggle on={lookup} onChange={setLookup} icon={<GraduationCap size={12} />} label="Look up related papers" tip="Searches OpenAlex for this question. You see the search terms before they are sent." />
          )}
          {mayWeb && (
            <Toggle
              on={web && canWeb}
              onChange={setWeb}
              disabled={!canWeb}
              icon={<Globe size={12} />}
              label="Web search"
              tip={canWeb ? "Lets your AI provider search the web for the answer." : "Only Anthropic's own API can search the web from Scout."}
            />
          )}
        </div>
      )}
      {((lookup && mayLookup) || (web && mayWeb && canWeb)) && (
        <p className="mt-1 text-[11.5px] leading-snug text-warn">
          {lookup && mayLookup && "Before answering, Scout proposes search terms and sends the ones you approve to OpenAlex. "}
          {web && mayWeb && canWeb && `${provider?.name ?? "Your AI provider"} may search the web and writes the search terms itself; they can contain words from this document. About $0.01 a search. `}
          Off again when you leave this item.
        </p>
      )}
      <p className="mt-1.5 text-[11.5px] text-faint">
        Enter to send, Shift+Enter for a new line. Each question is one deep-model call.{costHint && ` ${costHint}.`}
      </p>
    </div>
  );

  if (panel) {
    return (
      <div className="flex h-full flex-col">
        <div className="min-h-0 flex-1 overflow-y-auto px-3.5 py-3">{thread}</div>
        <div className="shrink-0 border-t border-border px-3.5 py-2.5">
          {composer}
          {messages.length > 0 && (
            <button className="mt-1 text-[11.5px] text-faint underline decoration-border-strong underline-offset-2 hover:text-fg disabled:opacity-50" disabled={busy} onClick={() => void clear()}>
              Clear the conversation
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <section className="mt-7 rounded-lg border border-border">
      <div className="flex items-center gap-2 px-3.5 py-2.5">
        <button className="flex min-w-0 flex-1 cursor-default items-center gap-1.5 text-left text-[13px] font-medium text-fg" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
          <ChevronRight size={14} className={cx("text-faint transition-transform", open && "rotate-90")} />
          <MessageSquare size={13} className="text-muted" />
          Ask about this
          {messages.length > 0 && <span className="font-normal text-faint">· {messages.filter((m) => m.role === "user").length}</span>}
        </button>
        {open && messages.length > 0 && (
          <Button size="sm" variant="ghost" icon={<Trash2 size={13} />} disabled={busy} onClick={() => void clear()}>
            Clear conversation
          </Button>
        )}
      </div>
      {open && (
        <div className="border-t border-border px-4 py-3">
          {thread}
          <div className={cx((messages.length > 0 || busy || plan) && "mt-4")}>{composer}</div>
        </div>
      )}
    </section>
  );
}

/** The active AI provider, to know what it can do (web search is Anthropic's alone). */
function useActiveProvider(): ProviderConfig | null {
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const [provider, setProvider] = useState<ProviderConfig | null>(null);
  useEffect(() => {
    let live = true;
    api
      .listProviders()
      .then((list) => live && setProvider(list.find((p) => p.id === activeId) ?? null))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [activeId]);
  return provider;
}

function Toggle({ on, onChange, icon, label, tip, disabled }: { on: boolean; onChange: (v: boolean) => void; icon: React.ReactNode; label: string; tip: string; disabled?: boolean }) {
  return (
    <Tip label={tip} side="top">
      <button
        type="button"
        role="switch"
        aria-checked={on}
        disabled={disabled}
        onClick={() => onChange(!on)}
        className={cx(
          "flex h-6 items-center gap-1.5 rounded-full border px-2 text-[11.5px] transition-colors disabled:opacity-50",
          on ? "border-warn/40 bg-warn/10 font-medium text-fg" : "border-border text-muted hover:border-border-strong hover:text-fg",
        )}
      >
        {icon}
        {label}
        <span className="font-mono text-[10.5px]">{on ? "on" : "off"}</span>
      </button>
    </Tip>
  );
}

/** The searches a question would send to OpenAlex, for the reader to change, drop or approve. */
function LookupPlan({ plan, onChange, onSearch, onCancel }: { plan: Plan; onChange: (p: Plan) => void; onSearch: (queries: string[]) => void; onCancel: () => void }) {
  const queries = plan.queries.map((q) => q.trim()).filter(Boolean);
  const set = (i: number, v: string) => onChange({ ...plan, queries: plan.queries.map((q, j) => (j === i ? v : q)) });
  return (
    <div className="rounded-lg border border-warn/30 bg-warn/5 p-3">
      <div className="selectable text-[12.5px] text-fg">{plan.question}</div>
      <div className="mt-2 text-[12px] font-medium text-fg">Search OpenAlex for:</div>
      <p className="text-[11.5px] leading-snug text-muted">These words, and nothing else, are sent to openalex.org. Change or remove them first if you like.</p>
      <div className="mt-2 space-y-1.5">
        {plan.queries.map((q, i) => (
          <div key={i} className="flex items-center gap-1.5">
            <Input value={q} autoFocus={i === 0 && !q} placeholder="Search terms" maxLength={200} onChange={(e) => set(i, e.target.value)} className="h-7 text-[12.5px]" />
            <button aria-label="Remove this search" className="shrink-0 rounded p-1 text-faint hover:text-fg" onClick={() => onChange({ ...plan, queries: plan.queries.filter((_, j) => j !== i) })}>
              <X size={12} />
            </button>
          </div>
        ))}
        {plan.queries.length < MAX_LOOKUPS && (
          <button className="text-[11.5px] text-muted underline decoration-border-strong underline-offset-2 hover:text-fg" onClick={() => onChange({ ...plan, queries: [...plan.queries, ""] })}>
            Add a search
          </button>
        )}
      </div>
      <div className="mt-3 flex flex-wrap items-center gap-1.5">
        <Button size="sm" variant="primary" disabled={queries.length === 0} onClick={() => onSearch(queries)}>
          Search and answer
        </Button>
        <Button size="sm" variant="outline" onClick={() => onSearch([])}>
          Answer without searching
        </Button>
        <Button size="sm" variant="ghost" onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </div>
  );
}

/** "[p. 12]" and "[pp. 3-5]" in an answer become links to the page. */
const pageLinks = (text: string) => text.replace(/\[(pp?\.\s*(\d+)(?:\s*[-–,]\s*\d+)*)\](?!\()/g, (_all, label: string, first: string) => `[${label}](#page-${first})`);

function Message({ message: m, onPage, onSaveNote, actions }: { message: ChatMessage; onPage?: (page: number) => void; onSaveNote?: () => void; actions?: ReactNode }) {
  if (m.role === "user") {
    return (
      <div className="flex flex-col items-end gap-1">
        {m.context?.quote && (
          <p className="max-w-[85%] border-r-2 border-border-strong pr-2 text-right text-[11.5px] leading-snug text-muted">
            <span className="line-clamp-2">
              {m.context.page ? `p. ${m.context.page}: ` : ""}“{m.context.quote}”
            </span>
          </p>
        )}
        <p className="selectable max-w-[85%] whitespace-pre-wrap break-words rounded-lg bg-subtle px-3 py-2 text-[13.5px] leading-[1.55] text-fg">{m.content}</p>
      </div>
    );
  }
  const sources = m.sources ?? [];
  return (
    <div className="group/answer">
      <Markdown onPage={onPage}>{onPage ? pageLinks(m.content) : m.content}</Markdown>
      {actions}
      {sources.length > 0 && <Sources sources={sources} />}
      <div className="mt-1 flex items-center gap-2 text-[11.5px]">
        {m.basedOn && SOURCE_LABEL[m.basedOn] && <span className={m.basedOn === "abstract" ? "text-warn" : "text-faint"}>{SOURCE_LABEL[m.basedOn]}</span>}
        {onSaveNote && (
          <button className="flex items-center gap-1 text-faint opacity-0 transition-opacity hover:text-fg group-hover/answer:opacity-100 focus:opacity-100" onClick={onSaveNote}>
            <StickyNote size={11} /> Save as a note
          </button>
        )}
      </div>
    </div>
  );
}

/** What an answer was given from the network: which service, which search, which pages. */
function Sources({ sources }: { sources: LookupSource[] }) {
  const searches: { service: string; query: string; hits: LookupSource[] }[] = [];
  for (const s of sources) {
    let group = searches.find((g) => g.service === s.service && g.query === s.query);
    if (!group) searches.push((group = { service: s.service, query: s.query, hits: [] }));
    if (s.url || s.title) group.hits.push(s);
  }
  return (
    <div className="mt-2 rounded-md border border-warn/30 bg-warn/5 px-2.5 py-2 text-[11.5px] leading-snug">
      <div className="flex items-center gap-1.5 font-medium text-fg">
        <Globe size={11} className="text-warn" /> This answer used the network
      </div>
      {searches.map((g, i) => (
        <div key={i} className="mt-1.5 text-muted">
          <span className="text-fg">{g.service}</span>
          {g.query && (
            <>
              {" "}
              searched for <span className="selectable font-mono text-[11px] text-fg">{g.query}</span>
            </>
          )}
          {g.hits.length === 0 ? (
            <span>{g.query ? " and found nothing it used." : " was used; the answer names no page from it."}</span>
          ) : (
            <ul className="mt-0.5 space-y-0.5">
              {g.hits.map((h, j) => (
                <li key={j} className="truncate">
                  <button className="max-w-full truncate text-left underline decoration-border-strong underline-offset-2 hover:text-fg" title={h.url} disabled={!h.url} onClick={() => void openLink(h.url)}>
                    {h.title || h.url}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      ))}
    </div>
  );
}

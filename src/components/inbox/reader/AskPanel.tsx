// "Ask about this": questions about one item, answered by the deep model from the item's
// full text. The conversation is stored per item and reloaded with it.

import { ChevronRight, MessageSquare, SendHorizontal, Trash2 } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { toast } from "sonner";
import { useAiReady } from "../../../hooks/useAiReady";
import { api, errMsg } from "../../../lib/api";
import type { ChatMessage, Item } from "../../../lib/types";
import { Button, Spinner, Textarea, Tip, cx } from "../../ui";
import { Markdown } from "./AnalysisBody";

/** Matches MAX_QUESTION_CHARS in core/ask.rs. */
const MAX_QUESTION = 4000;

const SOURCE_LABEL: Record<string, string> = {
  "full-document": "From the full document",
  "extracted-text": "From the document text",
  abstract: "From the abstract only: the full text was not available",
};

export function AskPanel({ item, costHint }: { item: Item; costHint: string | null }) {
  const ai = useAiReady();
  const [open, setOpen] = useState(false);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [pending, setPending] = useState<string | null>(null);
  const endRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const follow = useRef(false);

  // Load the stored conversation; open the panel when there is one.
  useEffect(() => {
    let alive = true;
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
    if (follow.current) endRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" });
  }, [messages, pending]);

  const ready = ai === "ready";
  const send = async () => {
    const q = draft.trim();
    if (!q || pending != null || !ready) return;
    follow.current = true;
    setPending(q);
    setDraft("");
    try {
      setMessages(await api.askItem(item.id, q));
    } catch (e) {
      toast.error(`Couldn't answer: ${errMsg(e)}`);
      setDraft((d) => d || q);
    } finally {
      setPending(null);
      inputRef.current?.focus();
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
    ? `Ask about this ${hasDoc ? "document" : "item"}, e.g. "Is the dataset public?"`
    : ai === "checking"
      ? ""
      : "Set up an AI provider in Settings → AI providers to ask questions.";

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
          <Button size="sm" variant="ghost" icon={<Trash2 size={13} />} disabled={pending != null} onClick={() => void clear()}>
            Clear conversation
          </Button>
        )}
      </div>

      {open && (
        <div className="border-t border-border px-4 py-3">
          {messages.length === 0 && pending == null && (
            <p className="mb-3 text-[12.5px] leading-relaxed text-muted">
              Ask a question and get an answer grounded in this item's {hasDoc ? "full text" : "abstract and metadata"}. The answer says when the{" "}
              {hasDoc ? "document" : "item"} doesn't cover it.
            </p>
          )}

          <div className="space-y-4">
            {messages.map((m) => (
              <Message key={m.id} message={m} />
            ))}
            {pending != null && (
              <>
                <Message message={{ id: -1, itemId: item.id, role: "user", content: pending, basedOn: null, createdAt: 0 }} />
                <div className="flex items-center gap-2 text-[12.5px] text-muted" aria-busy>
                  <Spinner className="h-3.5 w-3.5" />
                  Reading the {hasDoc ? "document" : "item"}…
                </div>
              </>
            )}
          </div>
          <div ref={endRef} />

          <div className={cx("flex items-end gap-2", (messages.length > 0 || pending != null) && "mt-4")}>
            <Textarea
              ref={inputRef}
              rows={2}
              value={draft}
              maxLength={MAX_QUESTION}
              disabled={!ready}
              placeholder={placeholder}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={onKey}
              className="min-h-0 resize-none"
            />
            <Tip label={ready ? "Send (Enter)" : "Set up an AI provider first"}>
              <span>
                <Button variant="primary" size="icon" aria-label="Send" loading={pending != null} disabled={!ready || !draft.trim()} onClick={() => void send()} icon={<SendHorizontal size={14} />} />
              </span>
            </Tip>
          </div>
          <p className="mt-1.5 text-[11.5px] text-faint">
            Enter to send, Shift+Enter for a new line. Each question is one deep-model call.{costHint && ` ${costHint}.`}
          </p>
        </div>
      )}
    </section>
  );
}

function Message({ message: m }: { message: ChatMessage }) {
  if (m.role === "user") {
    return (
      <div className="flex justify-end">
        <p className="selectable max-w-[85%] whitespace-pre-wrap break-words rounded-lg bg-subtle px-3 py-2 text-[13.5px] leading-[1.55] text-fg">{m.content}</p>
      </div>
    );
  }
  return (
    <div>
      <Markdown>{m.content}</Markdown>
      {m.basedOn && SOURCE_LABEL[m.basedOn] && (
        <p className={cx("mt-1 text-[11.5px]", m.basedOn === "abstract" ? "text-warn" : "text-faint")}>{SOURCE_LABEL[m.basedOn]}</p>
      )}
    </div>
  );
}

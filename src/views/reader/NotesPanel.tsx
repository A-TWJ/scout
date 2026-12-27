// The highlights, notes and drawings on the open document, in reading order: the reader's own,
// and those the assistant made for them, which say so.

import { Circle, Highlighter, MessageSquarePlus, MoveRight, Pencil, Sparkles, Square, StickyNote, Strikethrough, Trash2, Underline } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, Textarea, Tip, cx } from "../../components/ui";
import type { Annotation, HighlightColor, MarkStyle } from "../../lib/types";
import { HIGHLIGHT_COLORS, colorCss } from "./pdf";

type Patch = { color?: HighlightColor; style?: MarkStyle; comment?: string };
const STYLES: { style: MarkStyle; label: string; icon: typeof Square }[] = [
  { style: "fill", label: "Highlight", icon: Highlighter },
  { style: "underline", label: "Underline", icon: Underline },
  { style: "strike", label: "Strike through", icon: Strikethrough },
  { style: "box", label: "Box", icon: Square },
  { style: "circle", label: "Circle", icon: Circle },
  { style: "arrow", label: "Arrow", icon: MoveRight },
];

export function NotesPanel({
  annotations,
  focus,
  page,
  onGo,
  onChange,
  onDelete,
  onAddNote,
  draft,
  onDraftDone,
  onAsk,
}: {
  annotations: Annotation[];
  /** The one to bring into view and open for writing. */
  focus: number | null;
  /** The page being read: a new note goes on it. */
  page: number;
  onGo: (a: Annotation) => void;
  onChange: (a: Annotation, patch: Patch) => void;
  onDelete: (a: Annotation) => void;
  onAddNote: (page: number | null) => void;
  /** A note being written, on a page or on the paper as a whole. */
  draft: { page: number | null } | null;
  /** The draft is done: kept when it has text. */
  onDraftDone: (text: string) => void;
  onAsk: (a: Annotation) => void;
}) {
  return (
    <div className="flex h-full flex-col">
      <div className="flex shrink-0 items-center gap-1.5 border-b border-border px-3 py-2">
        <Button size="sm" variant="outline" icon={<StickyNote size={12} />} onClick={() => onAddNote(page)}>
          Note on page {page}
        </Button>
        <Button size="sm" variant="ghost" onClick={() => onAddNote(null)}>
          Note on the paper
        </Button>
      </div>
      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto p-3">
        {draft && <Draft key={String(draft.page)} page={draft.page} onDone={onDraftDone} />}
        {annotations.length === 0 && !draft && (
          <p className="px-1 py-6 text-center text-[12.5px] leading-relaxed text-muted">
            Select text in the document to highlight it, write a note on it or ask about it, or draw on a page with the pencil. What you mark is kept with the item; highlights and notes go into its Markdown export.
          </p>
        )}
        {annotations.map((a) => (
          <Card key={a.id} a={a} focused={focus === a.id} onGo={onGo} onChange={onChange} onDelete={onDelete} onAsk={onAsk} />
        ))}
      </div>
    </div>
  );
}

function Draft({ page, onDone }: { page: number | null; onDone: (text: string) => void }) {
  const [text, setText] = useState("");
  return (
    <div className="rounded-lg border border-border-strong bg-surface p-2.5">
      <div className="text-[11.5px] font-medium text-fg">{page != null ? `Note on p. ${page}` : "Note on the paper"}</div>
      <Textarea
        autoFocus
        rows={3}
        value={text}
        placeholder="Write a note… It is saved when you click away."
        onChange={(e) => setText(e.target.value)}
        onBlur={() => onDone(text)}
        onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), onDone(""))}
        className="mt-1.5 resize-none text-[12.5px]"
      />
    </div>
  );
}

function Card({
  a,
  focused,
  onGo,
  onChange,
  onDelete,
  onAsk,
}: {
  a: Annotation;
  focused: boolean;
  onGo: (a: Annotation) => void;
  onChange: (a: Annotation, patch: Patch) => void;
  onDelete: (a: Annotation) => void;
  onAsk: (a: Annotation) => void;
}) {
  const [draft, setDraft] = useState(a.comment);
  const card = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => setDraft(a.comment), [a.comment]);
  useEffect(() => {
    if (!focused) return;
    card.current?.scrollIntoView({ block: "nearest" });
    input.current?.focus();
  }, [focused]);
  const save = () => {
    if (draft.trim() !== a.comment) onChange(a, { comment: draft.trim() });
  };
  const highlight = a.kind === "highlight";
  const drawing = a.kind === "drawing";

  return (
    <div ref={card} className={cx("group rounded-lg border bg-surface p-2.5 transition-colors", focused ? "border-border-strong" : "border-border")}>
      <div className="flex items-center gap-1.5 text-[11.5px] text-muted">
        {a.page != null ? (
          <button className="font-medium text-fg underline decoration-border-strong underline-offset-2 hover:decoration-fg" onClick={() => onGo(a)}>
            p. {a.page}
          </button>
        ) : (
          <span className="font-medium text-fg">On the paper</span>
        )}
        {drawing && (
          <span className="flex items-center gap-1">
            <Pencil size={11} /> Drawing
          </span>
        )}
        {(highlight || drawing) && (
          <span className="ml-1 flex items-center gap-1">
            {HIGHLIGHT_COLORS.map((c) => (
              <button
                key={c.color}
                aria-label={c.label}
                title={c.label}
                onClick={() => onChange(a, { color: c.color })}
                className={cx("h-3 w-3 rounded-full ring-offset-1 ring-offset-surface transition-opacity", a.color === c.color ? "ring-1 ring-fg" : "opacity-40 hover:opacity-100")}
                style={{ background: drawing ? c.ink : c.css }}
              />
            ))}
          </span>
        )}
        {highlight && (
          <span className="ml-1 flex items-center opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
            {STYLES.map((s) => (
              <button key={s.style} aria-label={s.label} title={s.label} aria-pressed={a.style === s.style} onClick={() => onChange(a, { style: s.style })} className={cx("rounded p-0.5", a.style === s.style ? "text-fg" : "text-faint hover:text-fg")}>
                <s.icon size={12} />
              </button>
            ))}
          </span>
        )}
        {a.author === "assistant" && (
          <Tip label="The assistant made this because you asked it to">
            <span data-by-assistant className="ml-1 flex items-center gap-1 text-faint">
              <Sparkles size={11} /> Assistant
            </span>
          </Tip>
        )}
        <span className="flex-1" />
        {a.quote && (
          <Tip label="Ask about this passage">
            <button aria-label="Ask about this passage" className="rounded p-0.5 text-faint opacity-0 transition-opacity hover:text-fg group-hover:opacity-100 focus:opacity-100" onClick={() => onAsk(a)}>
              <MessageSquarePlus size={13} />
            </button>
          </Tip>
        )}
        <Tip label="Delete">
          <button aria-label="Delete" className="rounded p-0.5 text-faint opacity-0 transition-opacity hover:text-bad group-hover:opacity-100 focus:opacity-100" onClick={() => onDelete(a)}>
            <Trash2 size={13} />
          </button>
        </Tip>
      </div>
      {a.quote && (
        <blockquote
          className="selectable mt-1.5 line-clamp-6 cursor-default border-l-2 pl-2 text-[12.5px] leading-snug text-fg/85"
          style={{ borderColor: highlight ? colorCss(a.color) : undefined }}
          onClick={() => a.page != null && onGo(a)}
        >
          {a.quote}
        </blockquote>
      )}
      <Textarea
        ref={input}
        rows={draft ? Math.min(8, draft.split("\n").length + 1) : 1}
        value={draft}
        placeholder={highlight || drawing ? "Add a comment…" : "Write a note…"}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={save}
        style={{ minHeight: 0 }}
        className="mt-2 resize-none border-transparent bg-transparent px-1 py-1 text-[12.5px] shadow-none hover:border-border focus:border-border-strong"
      />
    </div>
  );
}

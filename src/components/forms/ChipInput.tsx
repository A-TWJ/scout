import { X } from "lucide-react";
import { useRef, useState, type KeyboardEvent } from "react";
import { cx } from "../ui";

/** Editable list of short strings. Enter or comma adds, Backspace on empty removes the last chip. */
export function ChipInput({
  value,
  onChange,
  placeholder,
  tone = "neutral",
  className,
}: {
  value: string[];
  onChange: (v: string[]) => void;
  placeholder?: string;
  tone?: "neutral" | "bad";
  className?: string;
}) {
  const [draft, setDraft] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  const commit = (raw: string) => {
    const parts = raw
      .split(/[,\n]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!parts.length) return;
    const seen = new Set(value.map((v) => v.toLowerCase()));
    const fresh: string[] = [];
    for (const p of parts) {
      if (seen.has(p.toLowerCase())) continue;
      seen.add(p.toLowerCase());
      fresh.push(p);
    }
    if (fresh.length) onChange([...value, ...fresh]);
    setDraft("");
  };

  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" || e.key === ",") {
      e.preventDefault();
      commit(draft);
    } else if (e.key === "Backspace" && !draft && value.length) {
      onChange(value.slice(0, -1));
    }
  };

  return (
    <div
      onClick={() => inputRef.current?.focus()}
      className={cx(
        "flex min-h-8 w-full flex-wrap items-center gap-1 rounded-md border border-border bg-surface px-1.5 py-1",
        "transition-colors hover:border-border-strong focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/20",
        className,
      )}
    >
      {value.map((chip, i) => (
        <span
          key={chip + i}
          className={cx(
            "inline-flex h-6 items-center gap-1 rounded border pl-2 pr-1 text-[12.5px]",
            tone === "bad" ? "border-bad/20 bg-bad/10 text-bad" : "border-border bg-subtle text-fg",
          )}
        >
          {chip}
          <button
            type="button"
            aria-label={`Remove ${chip}`}
            onClick={(e) => {
              e.stopPropagation();
              onChange(value.filter((_, j) => j !== i));
            }}
            className="rounded p-0.5 opacity-60 hover:bg-hover hover:opacity-100"
          >
            <X size={11} />
          </button>
        </span>
      ))}
      <input
        ref={inputRef}
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        onKeyDown={onKey}
        onBlur={() => commit(draft)}
        onPaste={(e) => {
          const text = e.clipboardData.getData("text");
          if (/[,\n]/.test(text)) {
            e.preventDefault();
            commit(draft + text);
          }
        }}
        placeholder={value.length ? "" : placeholder}
        className="h-6 min-w-24 flex-1 bg-transparent px-1 text-[13px] text-fg placeholder:text-faint focus:outline-none"
      />
    </div>
  );
}

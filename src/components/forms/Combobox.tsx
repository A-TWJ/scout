import { Check } from "lucide-react";
import { useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Input, cx } from "../ui";

/** Free text input with a filtered suggestion list (e.g. model names). */
export function Combobox({
  value,
  onChange,
  options,
  placeholder,
  className,
}: {
  value: string;
  onChange: (v: string) => void;
  options: string[];
  placeholder?: string;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [query, setQuery] = useState<string | null>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const filtered = useMemo(() => {
    const q = (query ?? "").toLowerCase();
    const list = q ? options.filter((o) => o.toLowerCase().includes(q)) : options;
    return list.slice(0, 200);
  }, [options, query]);

  const pick = (v: string) => {
    onChange(v);
    setQuery(null);
    setOpen(false);
  };

  const onKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (!open || !filtered.length) {
      if (e.key === "ArrowDown" && options.length) setOpen(true);
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = (active + (e.key === "ArrowDown" ? 1 : -1) + filtered.length) % filtered.length;
      setActive(next);
      listRef.current?.children[next]?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(filtered[active]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      setOpen(false);
    }
  };

  return (
    <div className={cx("relative", className)}>
      <Input
        value={value}
        placeholder={placeholder}
        spellCheck={false}
        className="font-mono text-[12.5px]"
        onChange={(e) => {
          onChange(e.target.value);
          setQuery(e.target.value);
          setActive(0);
          setOpen(true);
        }}
        onFocus={() => options.length && setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 120)}
        onKeyDown={onKey}
        role="combobox"
        aria-expanded={open}
      />
      {open && filtered.length > 0 && (
        <div
          ref={listRef}
          role="listbox"
          className="absolute left-0 right-0 top-full z-30 mt-1 max-h-56 overflow-y-auto rounded-md border border-border bg-elevated p-1 shadow-pop animate-fade-in"
        >
          {filtered.map((o, i) => (
            <div
              key={o}
              role="option"
              aria-selected={o === value}
              onMouseDown={(e) => {
                e.preventDefault();
                pick(o);
              }}
              onMouseEnter={() => setActive(i)}
              className={cx(
                "flex items-center gap-2 truncate rounded px-2 py-1 font-mono text-[12px]",
                i === active ? "bg-hover text-fg" : "text-muted",
              )}
            >
              <Check size={12} className={o === value ? "opacity-100" : "opacity-0"} />
              <span className="truncate">{o}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

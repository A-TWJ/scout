// Small form controls shared by settings, topic editor and onboarding.
import { useEffect, useState, type ReactNode } from "react";
import { cx } from "../ui";

/** Segmented control for a handful of mutually exclusive options. */
export function Segmented<T extends string | number>({
  value,
  onChange,
  options,
  size = "md",
  className,
}: {
  value: T;
  onChange: (v: T) => void;
  options: { value: T; label: ReactNode; icon?: ReactNode }[];
  size?: "sm" | "md";
  className?: string;
}) {
  return (
    <div role="radiogroup" className={cx("inline-flex rounded-md border border-border bg-subtle p-0.5", className)}>
      {options.map((o) => {
        const active = o.value === value;
        return (
          <button
            key={String(o.value)}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(o.value)}
            className={cx(
              "inline-flex items-center justify-center gap-1.5 rounded-[5px] font-medium transition-colors",
              size === "sm" ? "h-6 px-2 text-[12px]" : "h-7 px-3 text-[12.5px]",
              active ? "bg-surface text-fg shadow-card" : "text-muted hover:text-fg",
            )}
          >
            {o.icon}
            {o.label}
          </button>
        );
      })}
    </div>
  );
}

/** Range slider with a live numeric readout. */
export function Slider({
  value,
  onChange,
  min = 0,
  max = 100,
  step = 1,
  format,
  className,
}: {
  value: number;
  onChange: (v: number) => void;
  min?: number;
  max?: number;
  step?: number;
  format?: (v: number) => ReactNode;
  className?: string;
}) {
  const pct = ((value - min) / (max - min || 1)) * 100;
  return (
    <div className={cx("flex items-center gap-3", className)}>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(Number(e.target.value))}
        style={{ ["--pct" as string]: `${pct}%` }}
        className={cx(
          "h-1.5 flex-1 cursor-default appearance-none rounded-full bg-border",
          "bg-[linear-gradient(var(--color-accent),var(--color-accent))] bg-no-repeat [background-size:var(--pct)_100%]",
          "[&::-webkit-slider-thumb]:h-3.5 [&::-webkit-slider-thumb]:w-3.5 [&::-webkit-slider-thumb]:appearance-none",
          "[&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border [&::-webkit-slider-thumb]:border-border-strong",
          "[&::-webkit-slider-thumb]:bg-white [&::-webkit-slider-thumb]:shadow",
          "[&::-moz-range-thumb]:h-3.5 [&::-moz-range-thumb]:w-3.5 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:bg-white",
        )}
      />
      <span className="w-10 text-right font-mono text-[12px] tabular-nums text-fg">{format ? format(value) : value}</span>
    </div>
  );
}

/** Number input that tolerates empty/partial typing and clamps on blur. */
export function NumberInput({
  value,
  onChange,
  min,
  max,
  step,
  suffix,
  className,
}: {
  value: number;
  onChange: (v: number) => void;
  min?: number;
  max?: number;
  step?: number;
  suffix?: ReactNode;
  className?: string;
}) {
  const clamp = (n: number) => Math.min(max ?? Infinity, Math.max(min ?? -Infinity, n));
  return (
    <div
      className={cx(
        "flex h-8 items-center rounded-md border border-border bg-surface transition-colors hover:border-border-strong",
        "focus-within:border-accent focus-within:ring-2 focus-within:ring-accent/20",
        className ?? "w-28",
      )}
    >
      <input
        type="number"
        value={Number.isFinite(value) ? value : ""}
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          const n = e.target.valueAsNumber;
          if (!Number.isNaN(n)) onChange(n);
        }}
        onBlur={() => onChange(clamp(Number.isFinite(value) ? value : (min ?? 0)))}
        className="h-full w-full min-w-0 bg-transparent px-2.5 text-[13px] tabular-nums text-fg focus:outline-none"
      />
      {suffix && <span className="pr-2.5 text-[12px] text-faint">{suffix}</span>}
    </div>
  );
}

/** NumberInput that reports once, on blur or Enter, instead of on every keystroke. */
export function CommitNumber({
  value,
  onCommit,
  min,
  max,
  step,
  suffix,
  className,
}: {
  value: number;
  onCommit: (v: number) => unknown;
  min?: number;
  max?: number;
  step?: number;
  suffix?: ReactNode;
  className?: string;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const commit = () => {
    const v = Math.min(max ?? Infinity, Math.max(min ?? -Infinity, Number.isFinite(draft) ? draft : value));
    setDraft(v);
    if (v !== value) void onCommit(v);
  };
  return (
    <div onBlur={commit} onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLElement).blur()}>
      <NumberInput value={draft} min={min} max={max} step={step} suffix={suffix} onChange={setDraft} className={className} />
    </div>
  );
}

/** A selectable card used in pickers (provider presets, channel kinds, source kinds). */
export function ChoiceCard({
  title,
  description,
  icon,
  selected,
  badge,
  onClick,
  className,
}: {
  title: ReactNode;
  description?: ReactNode;
  icon?: ReactNode;
  selected?: boolean;
  badge?: ReactNode;
  onClick: () => void;
  className?: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={selected}
      className={cx(
        "group flex w-full items-start gap-3 rounded-lg border p-3 text-left transition-colors",
        selected ? "border-accent bg-accent-soft ring-1 ring-accent" : "border-border bg-surface hover:border-border-strong hover:bg-hover/40",
        className,
      )}
    >
      {icon && (
        <span className="mt-px flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-border bg-subtle text-fg">
          {icon}
        </span>
      )}
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-2 text-[13px] font-semibold text-fg">
          {title}
          {badge}
        </span>
        {description && <span className="mt-0.5 block text-[12px] leading-snug text-muted">{description}</span>}
      </span>
    </button>
  );
}

/** Inline status line for test results etc. */
export function InlineResult({ result }: { result: { ok: boolean; text: string } | null }) {
  if (!result) return null;
  return (
    <div
      className={cx(
        "mt-2 rounded-md border px-2.5 py-1.5 text-[12.5px] animate-fade-in selectable",
        result.ok ? "border-good/25 bg-good/10 text-good" : "border-bad/25 bg-bad/10 text-bad",
      )}
    >
      {result.text}
    </div>
  );
}

// Shared UI primitives. Both the inbox and the settings UI build on these.
// Extend here (keep it small and consistent) instead of re-styling per view.

import * as RDialog from "@radix-ui/react-dialog";
import * as RSwitch from "@radix-ui/react-switch";
import * as RTooltip from "@radix-ui/react-tooltip";
import clsx from "clsx";
import { X } from "lucide-react";
import { forwardRef, type ButtonHTMLAttributes, type InputHTMLAttributes, type ReactNode, type TextareaHTMLAttributes } from "react";

export const cx = clsx;

// ---------------------------------------------------------------- Button
type Variant = "primary" | "secondary" | "ghost" | "danger" | "outline";
type Size = "sm" | "md" | "lg" | "icon";

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  loading?: boolean;
  icon?: ReactNode;
}

const variants: Record<Variant, string> = {
  primary: "bg-accent text-accent-fg hover:brightness-110 shadow-card",
  secondary: "bg-subtle text-fg hover:bg-hover border border-border",
  outline: "bg-transparent text-fg border border-border hover:bg-hover",
  ghost: "bg-transparent text-muted hover:text-fg hover:bg-hover",
  danger: "bg-bad text-white hover:brightness-110",
};
const sizes: Record<Size, string> = {
  sm: "h-7 px-2.5 text-[12.5px] gap-1.5",
  md: "h-8 px-3 text-[13px] gap-2",
  lg: "h-10 px-4 text-sm gap-2",
  icon: "h-8 w-8 justify-center",
};

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", loading, icon, className, children, disabled, ...rest },
  ref,
) {
  return (
    <button
      ref={ref}
      disabled={disabled || loading}
      className={cx(
        "inline-flex items-center rounded-md font-medium whitespace-nowrap transition-colors",
        "disabled:opacity-50 disabled:pointer-events-none cursor-default",
        variants[variant],
        sizes[size],
        className,
      )}
      {...rest}
    >
      {loading ? <Spinner className="h-3.5 w-3.5" /> : icon}
      {children}
    </button>
  );
});

export function Spinner({ className }: { className?: string }) {
  return (
    <svg className={cx("animate-spin", className ?? "h-4 w-4")} viewBox="0 0 24 24" fill="none">
      <circle cx="12" cy="12" r="9" stroke="currentColor" strokeOpacity="0.2" strokeWidth="3" />
      <path d="M21 12a9 9 0 0 0-9-9" stroke="currentColor" strokeWidth="3" strokeLinecap="round" />
    </svg>
  );
}

// ---------------------------------------------------------------- Inputs
const fieldBase =
  "w-full rounded-md border border-border bg-surface px-2.5 text-[13px] text-fg placeholder:text-faint " +
  "transition-colors hover:border-border-strong focus:border-accent focus:outline-none focus:ring-2 focus:ring-accent/20";

export const Input = forwardRef<HTMLInputElement, InputHTMLAttributes<HTMLInputElement>>(function Input(
  { className, ...rest },
  ref,
) {
  return <input ref={ref} className={cx(fieldBase, "h-8", className)} {...rest} />;
});

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaHTMLAttributes<HTMLTextAreaElement>>(
  function Textarea({ className, ...rest }, ref) {
    return <textarea ref={ref} className={cx(fieldBase, "py-2 leading-relaxed resize-y min-h-20", className)} {...rest} />;
  },
);

export function NativeSelect({
  value,
  onChange,
  options,
  className,
}: {
  value: string;
  onChange: (v: string) => void;
  options: { value: string; label: string; group?: string; disabled?: boolean }[];
  className?: string;
}) {
  const option = (o: (typeof options)[number]) => (
    <option key={o.value} value={o.value} disabled={o.disabled}>
      {o.label}
    </option>
  );
  // Consecutive options with the same group are shown under one heading.
  const runs: { group?: string; items: typeof options }[] = [];
  for (const o of options) {
    const last = runs[runs.length - 1];
    if (last && last.group === o.group) last.items.push(o);
    else runs.push({ group: o.group, items: [o] });
  }
  return (
    <select value={value} onChange={(e) => onChange(e.target.value)} className={cx(fieldBase, "h-8 pr-7", className)}>
      {runs.map((r, i) =>
        r.group ? (
          <optgroup key={`${r.group}-${i}`} label={r.group}>
            {r.items.map(option)}
          </optgroup>
        ) : (
          r.items.map(option)
        ),
      )}
    </select>
  );
}

export function Switch({
  checked,
  onChange,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <RSwitch.Root
      checked={checked}
      onCheckedChange={onChange}
      disabled={disabled}
      className="relative h-[18px] w-8 shrink-0 rounded-full bg-border-strong transition-colors data-[state=checked]:bg-accent disabled:opacity-50"
    >
      <RSwitch.Thumb className="block h-3.5 w-3.5 translate-x-0.5 rounded-full bg-white shadow transition-transform data-[state=checked]:translate-x-4" />
    </RSwitch.Root>
  );
}

/** Label + control + help text, laid out as a settings row. */
export function Field({
  label,
  help,
  children,
  inline,
  className,
}: {
  label: ReactNode;
  help?: ReactNode;
  children: ReactNode;
  inline?: boolean;
  className?: string;
}) {
  if (inline) {
    return (
      <div className={cx("flex items-center justify-between gap-6 py-2", className)}>
        <div className="min-w-0">
          <div className="text-[13px] font-medium text-fg">{label}</div>
          {help && <div className="mt-0.5 text-xs text-muted">{help}</div>}
        </div>
        <div className="shrink-0">{children}</div>
      </div>
    );
  }
  return (
    <label className={cx("block py-1.5", className)}>
      <div className="mb-1.5 text-[12.5px] font-medium text-fg">{label}</div>
      {children}
      {help && <div className="mt-1 text-xs text-muted">{help}</div>}
    </label>
  );
}

// ---------------------------------------------------------------- Surfaces
export function Card({ className, children }: { className?: string; children: ReactNode }) {
  return <div className={cx("rounded-lg border border-border bg-surface shadow-card", className)}>{children}</div>;
}

export function SectionTitle({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="mb-2 flex items-center justify-between">
      <h3 className="text-[11px] font-semibold uppercase tracking-wider text-faint">{children}</h3>
      {action}
    </div>
  );
}

export function Badge({
  children,
  tone = "neutral",
  className,
}: {
  children: ReactNode;
  tone?: "neutral" | "accent" | "good" | "warn" | "bad" | "info";
  className?: string;
}) {
  const tones = {
    neutral: "bg-subtle text-muted border-border",
    accent: "bg-accent-soft text-accent border-accent/20",
    good: "bg-good/10 text-good border-good/20",
    warn: "bg-warn/10 text-warn border-warn/20",
    bad: "bg-bad/10 text-bad border-bad/20",
    info: "bg-info/10 text-info border-info/20",
  };
  return (
    <span className={cx("inline-flex items-center gap-1 rounded border px-1.5 py-px text-[11px] font-medium", tones[tone], className)}>
      {children}
    </span>
  );
}

/** Color for a 0-100 score. Value: high is good. Risk: high is bad. */
export function scoreTone(score: number | null | undefined, kind: "value" | "risk"): "good" | "warn" | "bad" | "neutral" {
  if (score == null) return "neutral";
  const s = kind === "value" ? score : 100 - score;
  if (s >= 70) return "good";
  if (s >= 40) return "warn";
  return "bad";
}

export function ScorePill({
  score,
  kind,
  approx,
  className,
}: {
  score: number | null | undefined;
  kind: "value" | "risk";
  approx?: boolean;
  className?: string;
}) {
  const tone = scoreTone(score, kind);
  const color = { good: "text-good bg-good/10", warn: "text-warn bg-warn/10", bad: "text-bad bg-bad/10", neutral: "text-faint bg-subtle" }[tone];
  return (
    <span
      title={approx ? "Estimated from the abstract (triage)" : undefined}
      className={cx("inline-flex min-w-9 justify-center rounded px-1.5 py-px font-mono text-[11.5px] font-semibold tabular-nums", color, className)}
    >
      {score == null ? "–" : `${approx ? "~" : ""}${score}`}
    </span>
  );
}

export function EmptyState({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex h-full flex-col items-center justify-center px-8 text-center animate-fade-in">
      {icon && <div className="mb-3 text-faint">{icon}</div>}
      <div className="text-sm font-semibold text-fg">{title}</div>
      {children && <div className="mt-1 max-w-sm text-[13px] text-muted">{children}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

// ---------------------------------------------------------------- Dialog
export function Dialog({
  open,
  onOpenChange,
  title,
  description,
  children,
  footer,
  width = 560,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  width?: number;
}) {
  return (
    <RDialog.Root open={open} onOpenChange={onOpenChange}>
      <RDialog.Portal>
        <RDialog.Overlay className="fixed inset-0 z-40 bg-black/40 backdrop-blur-[2px] animate-fade-in" />
        <RDialog.Content
          style={{ width }}
          className="fixed left-1/2 top-1/2 z-50 flex max-h-[85vh] max-w-[calc(100vw-48px)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-xl border border-border bg-elevated shadow-pop animate-scale-in focus:outline-none"
        >
          <div className="flex items-start justify-between gap-4 border-b border-border px-5 py-4">
            <div>
              <RDialog.Title className="text-[15px] font-semibold text-fg">{title}</RDialog.Title>
              {description && <RDialog.Description className="mt-0.5 text-[13px] text-muted">{description}</RDialog.Description>}
            </div>
            <RDialog.Close asChild>
              <Button variant="ghost" size="icon" aria-label="Close">
                <X size={16} />
              </Button>
            </RDialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
          {footer && <div className="flex justify-end gap-2 border-t border-border px-5 py-3">{footer}</div>}
        </RDialog.Content>
      </RDialog.Portal>
    </RDialog.Root>
  );
}

// ---------------------------------------------------------------- Tooltip
export function Tip({ label, children, side = "bottom" }: { label: ReactNode; children: ReactNode; side?: "top" | "bottom" | "left" | "right" }) {
  return (
    <RTooltip.Root delayDuration={350}>
      <RTooltip.Trigger asChild>{children}</RTooltip.Trigger>
      <RTooltip.Portal>
        <RTooltip.Content
          side={side}
          sideOffset={6}
          className="z-50 rounded-md bg-fg px-2 py-1 text-[11.5px] font-medium text-bg shadow-pop animate-fade-in"
        >
          {label}
        </RTooltip.Content>
      </RTooltip.Portal>
    </RTooltip.Root>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="rounded border border-border bg-subtle px-1 font-mono text-[10.5px] text-muted">{children}</kbd>;
}

// Layout pieces for full-screen pages (settings, topic editor) and grouped settings rows.
import { ArrowLeft } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { useApp } from "../../lib/store";
import { Button, Kbd, cx } from "../ui";

/** "Back to inbox" control. Escape triggers it too unless a dialog or field has focus. */
export function BackToInbox({ onBack, label = "Inbox" }: { onBack?: () => void; label?: string }) {
  const navigate = useApp((s) => s.navigate);
  const go = onBack ?? (() => navigate({ name: "inbox" }));

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented) return;
      const t = e.target as HTMLElement | null;
      if (t?.closest("input, textarea, select, [role=dialog], [contenteditable]")) return;
      if (document.querySelector("[role=dialog]")) return;
      go();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <Button variant="ghost" size="sm" onClick={go} icon={<ArrowLeft size={14} />} className="-ml-1 text-muted">
      {label}
      <Kbd>Esc</Kbd>
    </Button>
  );
}

/** Title block at the top of a settings page. */
export function PageHeader({ title, description, action }: { title: ReactNode; description?: ReactNode; action?: ReactNode }) {
  return (
    <div className="mb-7 flex items-end justify-between gap-6">
      <div>
        <h1 className="text-[22px] font-semibold tracking-[-0.015em] text-fg">{title}</h1>
        {description && <p className="mt-1 max-w-[60ch] text-[13px] leading-relaxed text-muted">{description}</p>}
      </div>
      {action}
    </div>
  );
}

/** A titled group of settings rows separated by hairlines. */
export function Group({
  title,
  description,
  action,
  children,
  className,
}: {
  title?: ReactNode;
  description?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={cx("mb-8", className)}>
      {(title || action) && (
        <div className="mb-2.5 flex items-end justify-between gap-4 px-0.5">
          <div>
            {title && <h2 className="text-[13.5px] font-semibold text-fg">{title}</h2>}
            {description && <p className="mt-0.5 max-w-[68ch] text-[12.5px] leading-relaxed text-muted">{description}</p>}
          </div>
          {action}
        </div>
      )}
      <div className="divide-y divide-border rounded-lg border border-border bg-surface shadow-card">{children}</div>
    </section>
  );
}

/** One row in a Group: label and help on the left, control on the right (or below when stacked). */
export function Row({
  label,
  help,
  children,
  stacked,
  className,
}: {
  label: ReactNode;
  help?: ReactNode;
  children: ReactNode;
  stacked?: boolean;
  className?: string;
}) {
  if (stacked) {
    return (
      <div className={cx("px-4 py-3.5", className)}>
        <div className="text-[13px] font-medium text-fg">{label}</div>
        {help && <div className="mt-0.5 text-[12px] leading-relaxed text-muted">{help}</div>}
        <div className="mt-2.5">{children}</div>
      </div>
    );
  }
  return (
    <div className={cx("flex items-center justify-between gap-8 px-4 py-3", className)}>
      <div className="min-w-0">
        <div className="text-[13px] font-medium text-fg">{label}</div>
        {help && <div className="mt-0.5 text-[12px] leading-relaxed text-muted">{help}</div>}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}

/** Form label with an optional required marker. */
export function Label({ children, required, htmlFor }: { children: ReactNode; required?: boolean; htmlFor?: string }) {
  return (
    <label htmlFor={htmlFor} className="mb-1.5 flex items-center gap-1 text-[12.5px] font-medium text-fg">
      {children}
      {required && (
        <span className="text-bad" aria-label="required">
          *
        </span>
      )}
    </label>
  );
}

/** Quiet explanatory callout. Tone is only used for state (warn, bad). */
export function Note({ children, tone = "neutral", icon, className }: { children: ReactNode; tone?: "neutral" | "warn" | "bad" | "good"; icon?: ReactNode; className?: string }) {
  const tones = {
    neutral: "border-border bg-subtle text-muted",
    warn: "border-warn/25 bg-warn/10 text-fg",
    bad: "border-bad/25 bg-bad/10 text-fg",
    good: "border-good/25 bg-good/10 text-fg",
  };
  return (
    <div className={cx("flex gap-2.5 rounded-lg border px-3.5 py-3 text-[12.5px] leading-relaxed", tones[tone], className)}>
      {icon && <span className="mt-px shrink-0">{icon}</span>}
      <div className="min-w-0">{children}</div>
    </div>
  );
}

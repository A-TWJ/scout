import type { ReactNode } from "react";

/** A section of the topic editor. The id is the scroll target of the section nav. */
export function EditorSection({
  id,
  title,
  description,
  action,
  children,
}: {
  id: string;
  title: string;
  description?: ReactNode;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={`sec-${id}`} data-section={id} className="scroll-mt-6 border-b border-border py-8 first:pt-2 last:border-b-0">
      <div className="mb-4 flex items-end justify-between gap-4">
        <div>
          <h2 className="text-[15px] font-semibold tracking-[-0.01em] text-fg">{title}</h2>
          {description && <p className="mt-1 max-w-[64ch] text-[12.5px] leading-relaxed text-muted">{description}</p>}
        </div>
        {action}
      </div>
      {children}
    </section>
  );
}

/** Toggle row inside an editor section. */
export function ToggleRow({ label, help, children }: { label: ReactNode; help?: ReactNode; children: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-8 py-2.5">
      <div className="min-w-0">
        <div className="text-[13px] font-medium text-fg">{label}</div>
        {help && <div className="mt-0.5 text-[12px] leading-relaxed text-muted">{help}</div>}
      </div>
      <div className="shrink-0 pt-0.5">{children}</div>
    </div>
  );
}

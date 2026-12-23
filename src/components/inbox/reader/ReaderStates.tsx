import { AlertTriangle, RotateCw } from "lucide-react";
import { MOD } from "../../../hooks/useHotkeys";
import { useUi } from "../../../hooks/useUi";
import { Button, Kbd } from "../../ui";

function Bar({ w, h = "h-3", className = "" }: { w: string; h?: string; className?: string }) {
  return <div className={`${h} animate-pulse rounded bg-subtle ${className}`} style={{ width: w }} />;
}

/** Placeholder while an item loads, or while its analysis is running. */
export function ReaderSkeleton({ analyzing }: { analyzing?: boolean }) {
  if (analyzing) {
    return (
      <div className="mt-7 animate-fade-in" aria-busy>
        <div className="mb-4 flex items-center gap-2 text-[12.5px] text-muted">
          <span className="relative flex h-2 w-2">
            <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-fg/30" />
            <span className="relative inline-flex h-2 w-2 rounded-full bg-fg" />
          </span>
          Analyzing. The summary appears here when it's done.
        </div>
        <div className="space-y-2.5">
          <Bar w="92%" h="h-4" />
          <Bar w="78%" h="h-4" />
          <div className="h-3" />
          <Bar w="100%" />
          <Bar w="96%" />
          <Bar w="88%" />
          <Bar w="64%" />
        </div>
      </div>
    );
  }
  return (
    <div className="mx-auto max-w-[760px] px-8 py-7" aria-busy>
      <div className="flex gap-3">
        <Bar w="80px" h="h-2.5" />
        <Bar w="120px" h="h-2.5" />
      </div>
      <div className="mt-4 space-y-2">
        <Bar w="90%" h="h-5" />
        <Bar w="60%" h="h-5" />
      </div>
      <Bar w="45%" className="mt-3" />
      <div className="mt-5 flex gap-2">
        <Bar w="120px" h="h-7" />
        <Bar w="90px" h="h-7" />
        <Bar w="90px" h="h-7" />
      </div>
      <div className="mt-6 h-[150px] animate-pulse rounded-lg border border-border bg-subtle/50" />
      <div className="mt-7 space-y-2.5">
        <Bar w="100%" />
        <Bar w="94%" />
        <Bar w="70%" />
      </div>
    </div>
  );
}

export function ErrorBanner({ message, onRetry, retryLabel = "Retry" }: { message: string; onRetry: () => void; retryLabel?: string }) {
  return (
    <div className="mt-5 flex items-start gap-3 rounded-lg border border-bad/25 bg-bad/[0.06] px-3.5 py-3" role="alert">
      <AlertTriangle size={15} className="mt-0.5 shrink-0 text-bad" />
      <div className="min-w-0 flex-1">
        <div className="text-[13px] font-medium text-bad">The last AI run failed</div>
        <div className="selectable mt-0.5 break-words text-[12.5px] leading-snug text-fg/80">{message}</div>
      </div>
      <Button size="sm" variant="outline" icon={<RotateCw size={12} />} onClick={onRetry}>
        {retryLabel}
      </Button>
    </div>
  );
}

/** Nothing selected: a quiet radar sweep with the essential shortcuts. */
export function ReaderEmpty({ hasItems }: { hasItems: boolean }) {
  return (
    <div className="flex h-full flex-col items-center justify-center px-8 text-center">
      <div className="relative h-36 w-36" aria-hidden>
        {[0, 1, 2, 3].map((i) => (
          <span key={i} className="absolute rounded-full border border-border" style={{ inset: `${i * 18}px` }} />
        ))}
        <span className="absolute left-1/2 top-0 h-full w-px -translate-x-1/2 bg-border/70" />
        <span className="absolute left-0 top-1/2 h-px w-full -translate-y-1/2 bg-border/70" />
        <span
          className="absolute inset-0 animate-[spin_7s_linear_infinite] rounded-full motion-reduce:animate-none"
          style={{
            background: "conic-gradient(from 0deg, transparent 0deg 290deg, color-mix(in srgb, var(--color-fg) 14%, transparent) 360deg)",
          }}
        />
        <span className="absolute left-[64%] top-[30%] h-1.5 w-1.5 rounded-full bg-fg/70" />
        <span className="absolute left-[28%] top-[62%] h-1 w-1 rounded-full bg-fg/40" />
        <span className="absolute left-1/2 top-1/2 h-2 w-2 -translate-x-1/2 -translate-y-1/2 rounded-full bg-fg" />
      </div>
      <div className="mt-6 text-[14px] font-semibold text-fg">{hasItems ? "Select an item to read" : "Nothing to read yet"}</div>
      <div className="mt-1 max-w-[300px] text-[12.5px] leading-snug text-muted">
        {hasItems ? "Scores, the summary and red flags open here." : "Scan a topic or find a paper, and it shows up in the list."}
      </div>
      <div className="mt-6 grid grid-cols-[auto_auto] gap-x-4 gap-y-1.5 text-left text-[12px] text-muted">
        <span className="flex gap-1">
          <Kbd>J</Kbd>
          <Kbd>K</Kbd>
        </span>
        <span>Next and previous</span>
        <span>
          <Kbd>A</Kbd>
        </span>
        <span>Analyze</span>
        <span>
          <Kbd>S</Kbd>
        </span>
        <span>Star</span>
        <span>
          <Kbd>E</Kbd>
        </span>
        <span>Archive</span>
        <span className="flex gap-1">
          <Kbd>{MOD}</Kbd>
          <Kbd>K</Kbd>
        </span>
        <span>Commands</span>
        <span>
          <Kbd>?</Kbd>
        </span>
        <span>
          <button type="button" className="underline decoration-border-strong underline-offset-2 hover:text-fg" onClick={() => useUi.getState().setShortcutsOpen(true)}>
            All shortcuts
          </button>
        </span>
      </div>
    </div>
  );
}

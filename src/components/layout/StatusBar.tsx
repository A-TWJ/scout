import { AlertTriangle, Clock, Cpu, Square, SquareTerminal } from "lucide-react";
import { useMemo } from "react";
import { useNow } from "../../hooks/useNow";
import { useUi } from "../../hooks/useUi";
import { useApp } from "../../lib/store";
import { stopScan } from "../inbox/actions";
import { phaseLabel, toMs, untilLabel } from "../inbox/format";
import { Spinner, Tip, cx } from "../ui";

export function StatusBar() {
  const scan = useApp((s) => s.scan);
  const busy = useApp((s) => s.busyItems.length);
  const logOpen = useUi((s) => s.logOpen);
  const setLogOpen = useUi((s) => s.setLogOpen);
  const logs = useUi((s) => s.logs);
  const now = useNow(15_000);

  // Errors logged in the last 10 minutes are surfaced on the Activity toggle.
  const recentErrors = useMemo(() => logs.filter((l) => l.level === "error" && now - toMs(l.ts) < 10 * 60_000).length, [logs, now]);

  const running = !!scan?.running;
  const pct = scan && scan.total > 0 ? Math.min(100, Math.round((scan.done / scan.total) * 100)) : null;

  return (
    <footer className="flex h-7 shrink-0 items-center gap-3 border-t border-border bg-bg px-3 text-[11.5px] text-muted">
      {running && scan ? (
        <div className="flex min-w-0 items-center gap-2 animate-fade-in">
          <Spinner className="h-3 w-3 text-fg" />
          <span className="font-medium text-fg">{phaseLabel(scan.phase)}</span>
          {scan.topicName && <span className="max-w-[200px] truncate">{scan.topicName}</span>}
          {pct != null && (
            <>
              <div className="h-1 w-28 overflow-hidden rounded-full bg-subtle" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
                <div className="h-full rounded-full bg-fg transition-[width] duration-300" style={{ width: `${pct}%` }} />
              </div>
              <span className="font-mono tabular-nums text-faint">
                {scan.done}/{scan.total}
              </span>
            </>
          )}
          <button
            onClick={() => void stopScan()}
            className="ml-1 inline-flex h-5 items-center gap-1 rounded border border-border px-1.5 text-[11px] text-muted transition-colors hover:border-border-strong hover:text-fg"
          >
            <Square size={9} fill="currentColor" /> Stop
          </button>
        </div>
      ) : (
        <div className="flex items-center gap-1.5">
          <span className="h-1.5 w-1.5 rounded-full bg-faint/60" />
          <span>Idle</span>
          {scan?.nextScanAt != null && (
            <span className="flex items-center gap-1 text-faint">
              <Clock size={11} className="ml-2" /> Next scan {untilLabel(toMs(scan.nextScanAt), now)}
            </span>
          )}
        </div>
      )}

      <div className="flex-1" />

      {busy > 0 && (
        <Tip label="Items queued for AI triage or analysis" side="top">
          <span className="flex items-center gap-1.5">
            <Cpu size={12} />
            <span className="font-mono tabular-nums">{busy}</span> in AI queue
          </span>
        </Tip>
      )}

      <button
        onClick={() => setLogOpen(!logOpen)}
        className={cx(
          "flex h-5 items-center gap-1.5 rounded px-1.5 transition-colors hover:bg-hover hover:text-fg",
          logOpen && "bg-hover text-fg",
        )}
      >
        {recentErrors > 0 ? <AlertTriangle size={12} className="text-bad" /> : <SquareTerminal size={12} />}
        Activity
        {recentErrors > 0 && <span className="font-mono tabular-nums text-bad">{recentErrors}</span>}
      </button>
    </footer>
  );
}

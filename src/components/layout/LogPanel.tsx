import { Search, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import { useUi } from "../../hooks/useUi";
import { api, errMsg } from "../../lib/api";
import { useApp } from "../../lib/store";
import type { LogEntry } from "../../lib/types";
import { clockTime, toMs } from "../inbox/format";
import { cx } from "../ui";

type Level = "all" | LogEntry["level"];
const LEVELS: { id: Level; label: string }[] = [
  { id: "all", label: "All" },
  { id: "info", label: "Info" },
  { id: "warn", label: "Warnings" },
  { id: "error", label: "Errors" },
];
const levelColor: Record<LogEntry["level"], string> = { info: "text-faint", warn: "text-warn", error: "text-bad" };

/** Collapsible activity drawer above the status bar. */
export function LogPanel() {
  const open = useUi((s) => s.logOpen);
  const setOpen = useUi((s) => s.setLogOpen);
  const logs = useUi((s) => s.logs);
  const clearLocal = useUi((s) => s.clearLogs);
  const topics = useApp((s) => s.topics);
  const [level, setLevel] = useState<Level>("all");
  const [q, setQ] = useState("");
  const scroller = useRef<HTMLDivElement>(null);
  const stick = useRef(true);

  const topicName = useMemo(() => new Map(topics.map((t) => [t.id, t.name])), [topics]);
  const shown = useMemo(() => {
    const needle = q.trim().toLowerCase();
    return logs.filter((l) => (level === "all" || l.level === level) && (!needle || l.message.toLowerCase().includes(needle)));
  }, [logs, level, q]);

  useEffect(() => {
    const el = scroller.current;
    if (el && stick.current) el.scrollTop = el.scrollHeight;
  }, [shown, open]);

  if (!open) return null;

  const clear = async () => {
    try {
      await api.clearLogs();
      clearLocal();
    } catch (e) {
      toast.error(errMsg(e));
    }
  };

  return (
    <section className="flex h-[240px] shrink-0 flex-col border-t border-border bg-surface animate-slide-up" aria-label="Activity log">
      <div className="flex h-9 shrink-0 items-center gap-1 border-b border-border px-2">
        <span className="px-1.5 text-[12.5px] font-medium text-fg">Activity</span>
        <div className="ml-2 flex items-center gap-px rounded-md bg-subtle p-0.5">
          {LEVELS.map((l) => (
            <button
              key={l.id}
              onClick={() => setLevel(l.id)}
              className={cx(
                "h-5 rounded px-2 text-[11.5px] transition-colors",
                level === l.id ? "bg-surface text-fg shadow-card" : "text-muted hover:text-fg",
              )}
            >
              {l.label}
            </button>
          ))}
        </div>
        <div className="relative ml-2 w-56">
          <Search size={12} className="pointer-events-none absolute left-2 top-1/2 -translate-y-1/2 text-faint" />
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="Filter messages"
            className="h-6 w-full rounded-md border border-border bg-bg pl-6 pr-2 text-[12px] text-fg placeholder:text-faint focus:border-border-strong focus:outline-none"
          />
        </div>
        <div className="flex-1" />
        <button
          onClick={() => void clear()}
          className="flex h-6 items-center gap-1 rounded px-2 text-[11.5px] text-muted transition-colors hover:bg-hover hover:text-fg"
        >
          <Trash2 size={12} /> Clear
        </button>
        <button
          aria-label="Close activity"
          onClick={() => setOpen(false)}
          className="flex h-6 w-6 items-center justify-center rounded text-muted transition-colors hover:bg-hover hover:text-fg"
        >
          <X size={14} />
        </button>
      </div>
      <div
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget;
          stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 24;
        }}
        className="selectable min-h-0 flex-1 overflow-y-auto py-1 font-mono text-[11.5px] leading-[1.6]"
      >
        {shown.length === 0 ? (
          <div className="px-4 py-6 text-center font-sans text-[12.5px] text-faint">
            {logs.length === 0 ? "Nothing logged yet. Scans and AI calls report here." : "No messages match this filter."}
          </div>
        ) : (
          shown.map((l, i) => (
            <div key={`${l.ts}-${i}`} className={cx("flex gap-3 px-3 hover:bg-hover/50", l.level === "error" && "bg-bad/[0.04]")}>
              <span className="shrink-0 tabular-nums text-faint">{clockTime(toMs(l.ts))}</span>
              <span className={cx("w-10 shrink-0 uppercase", levelColor[l.level])}>{l.level}</span>
              {l.topicId != null && topicName.has(l.topicId) && (
                <span className="max-w-[140px] shrink-0 truncate text-muted">{topicName.get(l.topicId)}</span>
              )}
              <span className={cx("min-w-0 flex-1 whitespace-pre-wrap break-words", l.level === "info" ? "text-fg/85" : levelColor[l.level])}>
                {l.message}
              </span>
            </div>
          ))
        )}
      </div>
    </section>
  );
}

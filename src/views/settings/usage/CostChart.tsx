import { useEffect, useMemo, useRef, useState } from "react";
import type { UsageRow } from "../../../lib/types";
import { fmtTokens, fmtUsd } from "./format";

const H = 180;
const PAD_L = 44;
const PAD_B = 22;
const PAD_T = 8;

/** Daily cost bars for the last `days` days. Missing days are shown as zero. */
export function CostChart({ byDay, days }: { byDay: UsageRow[]; days: number }) {
  const [hover, setHover] = useState<number | null>(null);
  const [width, setWidth] = useState(680);
  const boxRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = boxRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setWidth(Math.max(240, el.clientWidth)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const series = useMemo(() => fillDays(byDay, days), [byDay, days]);
  const max = niceMax(Math.max(0, ...series.map((d) => d.costUsd)));
  const plotW = width - PAD_L;
  const plotH = H - PAD_B - PAD_T;
  const slot = plotW / series.length;
  const gap = Math.min(2, slot * 0.25);
  const barW = Math.max(1, slot - gap);
  const ticks = [0, max / 2, max];
  const labelEvery = Math.ceil(series.length / 8);
  const y = (v: number) => PAD_T + plotH - (max ? (v / max) * plotH : 0);

  const h = hover != null ? series[hover] : null;

  return (
    <div
      className="relative"
      ref={boxRef}
      onMouseLeave={() => setHover(null)}
    >
      <svg width={width} height={H} role="img" aria-label={`Daily AI cost over the last ${days} days`} className="block">
        {ticks.map((t) => (
          <g key={t}>
            <line x1={PAD_L} x2={width} y1={y(t)} y2={y(t)} stroke="var(--color-border)" strokeDasharray={t === 0 ? undefined : "2 4"} />
            <text x={PAD_L - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-faint text-[10.5px] tabular-nums">
              {fmtUsd(t, true)}
            </text>
          </g>
        ))}
        {series.map((d, i) => {
          const x = PAD_L + i * slot + gap / 2;
          const top = y(d.costUsd);
          const bh = Math.max(0, PAD_T + plotH - top);
          return (
            <g key={d.label} onMouseEnter={() => setHover(i)}>
              <rect x={PAD_L + i * slot} y={PAD_T} width={slot} height={plotH} fill="transparent" />
              {bh > 0 && (
                <path
                  d={roundedTop(x, top, barW, bh, Math.min(4, barW / 2, bh))}
                  fill="var(--color-fg)"
                  opacity={hover == null || hover === i ? 0.85 : 0.3}
                />
              )}
              {i % labelEvery === 0 && (
                <text x={x + barW / 2} y={H - 6} textAnchor="middle" className="fill-faint text-[10.5px]">
                  {shortDate(d.label)}
                </text>
              )}
            </g>
          );
        })}
      </svg>
      {h && hover != null && (
        <div
          className="pointer-events-none absolute top-0 z-10 rounded-md border border-border bg-elevated px-2.5 py-1.5 text-[12px] shadow-pop"
          style={{
            left: Math.min(width - 150, Math.max(0, PAD_L + hover * slot + slot / 2 - 75)),
            width: 150,
          }}
        >
          <div className="font-medium text-fg">{longDate(h.label)}</div>
          <div className="mt-0.5 flex justify-between text-muted">
            <span>Cost</span>
            <span className="tabular-nums text-fg">{fmtUsd(h.costUsd)}</span>
          </div>
          <div className="flex justify-between text-muted">
            <span>Tokens</span>
            <span className="tabular-nums text-fg">{fmtTokens(h.inputTokens + h.outputTokens)}</span>
          </div>
          <div className="flex justify-between text-muted">
            <span>Calls</span>
            <span className="tabular-nums text-fg">{h.calls}</span>
          </div>
        </div>
      )}
    </div>
  );
}

function roundedTop(x: number, y: number, w: number, h: number, r: number): string {
  return `M${x},${y + h} V${y + r} Q${x},${y} ${x + r},${y} H${x + w - r} Q${x + w},${y} ${x + w},${y + r} V${y + h} Z`;
}

function niceMax(v: number): number {
  if (v <= 0) return 1;
  const pow = 10 ** Math.floor(Math.log10(v));
  const n = v / pow;
  const step = n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10;
  return step * pow;
}

function isoDay(d: Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

function fillDays(rows: UsageRow[], days: number): UsageRow[] {
  const map = new Map(rows.map((r) => [r.label.slice(0, 10), r]));
  const out: UsageRow[] = [];
  const today = new Date();
  for (let i = days - 1; i >= 0; i--) {
    const d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - i);
    const key = isoDay(d);
    out.push(map.get(key) ?? { label: key, calls: 0, inputTokens: 0, outputTokens: 0, costUsd: 0 });
  }
  return out;
}

function parseDay(label: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(label);
  return m ? new Date(Number(m[1]), Number(m[2]) - 1, Number(m[3])) : null;
}

function shortDate(label: string): string {
  const d = parseDay(label);
  return d ? d.toLocaleDateString(undefined, { month: "short", day: "numeric" }) : label;
}

function longDate(label: string): string {
  const d = parseDay(label);
  return d ? d.toLocaleDateString(undefined, { weekday: "short", month: "short", day: "numeric" }) : label;
}

// Pure formatting helpers for dates, timestamps and scan state.

/** Backend timestamps may be unix seconds or milliseconds; normalize to ms. */
export function toMs(ts: number): number {
  return ts < 1e12 ? ts * 1000 : ts;
}

/** Parse an item date (ISO string or "YYYY-MM-DD"), falling back to a unix timestamp. */
export function itemDate(published: string | null | undefined, fallbackTs?: number | null): Date | null {
  if (published) {
    const d = new Date(published);
    if (!Number.isNaN(d.getTime())) return d;
  }
  if (fallbackTs != null && fallbackTs > 0) return new Date(toMs(fallbackTs));
  return null;
}

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

/** Compact relative time for list rows: "now", "5m", "3h", "2d", "Mar 4", "Mar 4, 2023". */
export function shortAgo(d: Date | null, now = Date.now()): string {
  if (!d) return "";
  const diff = now - d.getTime();
  if (diff < MIN) return "now";
  if (diff < HOUR) return `${Math.floor(diff / MIN)}m`;
  if (diff < DAY) return `${Math.floor(diff / HOUR)}h`;
  if (diff < 7 * DAY) return `${Math.floor(diff / DAY)}d`;
  const sameYear = new Date(now).getFullYear() === d.getFullYear();
  return d.toLocaleDateString(undefined, sameYear ? { month: "short", day: "numeric" } : { month: "short", day: "numeric", year: "numeric" });
}

export function longDate(d: Date | null): string {
  if (!d) return "";
  return d.toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });
}

/** "in 12 min", "in 3 h 5 min", "now" for a future timestamp. */
export function untilLabel(tsMs: number, now = Date.now()): string {
  const diff = tsMs - now;
  if (diff <= 30_000) return "now";
  const mins = Math.round(diff / MIN);
  if (mins < 60) return `in ${mins} min`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h < 24) return m ? `in ${h} h ${m} min` : `in ${h} h`;
  const days = Math.round(h / 24);
  return `in ${days} d`;
}

export function clockTime(tsMs: number): string {
  return new Date(tsMs).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

const PHASES: Record<string, string> = {
  collecting: "Collecting",
  triaging: "Triaging",
  downloading: "Downloading",
  analyzing: "Analyzing",
  notifying: "Notifying",
  idle: "Idle",
};
export function phaseLabel(phase: string): string {
  return PHASES[phase] ?? phase.charAt(0).toUpperCase() + phase.slice(1);
}

/** Shorten an author list to "A, B et al.". */
export function shortAuthors(authors: string, max = 3): string {
  const parts = authors
    .split(/\s*(?:,|;| and )\s*/)
    .map((s) => s.trim())
    .filter(Boolean);
  if (parts.length <= max) return parts.join(", ");
  return `${parts.slice(0, max).join(", ")} et al.`;
}

export function hostOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return "";
  }
}

export function usd(n: number): string {
  if (n === 0) return "$0";
  if (n < 0.01) return "<$0.01";
  return `$${n.toFixed(2)}`;
}

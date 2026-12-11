export function fmtUsd(v: number, compact = false): string {
  if (!Number.isFinite(v)) return "$0";
  if (compact) {
    if (v === 0) return "$0";
    if (v < 1) return `$${v.toFixed(2)}`;
    return `$${v >= 100 ? Math.round(v) : v.toFixed(v % 1 ? 1 : 0)}`;
  }
  if (v > 0 && v < 0.01) return "<$0.01";
  return v.toLocaleString(undefined, { style: "currency", currency: "USD", minimumFractionDigits: 2, maximumFractionDigits: 2 });
}

export function fmtTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(n >= 10_000_000 ? 0 : 1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(n >= 10_000 ? 0 : 1)}k`;
  return String(n);
}

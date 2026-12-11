import { useCallback, useState } from "react";

/** A number kept in localStorage and clamped to [min, max]. */
export function usePersistedNumber(key: string, initial: number, min: number, max: number) {
  const clamp = useCallback((n: number) => Math.min(max, Math.max(min, Math.round(n))), [min, max]);
  const [value, setValue] = useState(() => {
    try {
      const raw = localStorage.getItem(key);
      const n = raw == null ? NaN : Number(raw);
      return Number.isFinite(n) ? clamp(n) : initial;
    } catch {
      return initial;
    }
  });
  const set = useCallback(
    (n: number) => {
      const v = clamp(n);
      setValue(v);
      try {
        localStorage.setItem(key, String(v));
      } catch {
        // Storage can be unavailable (private mode); the width just won't persist.
      }
    },
    [key, clamp],
  );
  return [value, set] as const;
}

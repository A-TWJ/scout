import { useEffect, useState } from "react";
import { usd } from "../components/inbox/format";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import type { ProviderConfig } from "../lib/types";

// Rough token budgets for one deep analysis. Prices are USD per million tokens.
const FULL_DOC_IN = 25_000;
const ABSTRACT_IN = 2_500;
const OUT = 2_500;

/** A short "≈ $0.08 with model" hint for running a deep analysis on one item. */
export function useDeepCostHint(hasDocument: boolean): string | null {
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const [list, setList] = useState<ProviderConfig[]>([]);
  useEffect(() => {
    let alive = true;
    api
      .listProviders()
      .then((p) => alive && setList(Array.isArray(p) ? p : []))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [activeId]);

  const p = list.find((x) => x.id === activeId);
  if (!p) return null;
  const model = p.deepModel || p.name;
  if (!p.deepPriceIn && !p.deepPriceOut) return `Runs on ${model}`;
  const tokensIn = hasDocument ? FULL_DOC_IN : ABSTRACT_IN;
  const cost = (tokensIn * p.deepPriceIn + OUT * p.deepPriceOut) / 1_000_000;
  return `About ${usd(cost)} with ${model}`;
}

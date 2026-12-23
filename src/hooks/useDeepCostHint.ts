import { useEffect, useState } from "react";
import { usd } from "../components/inbox/format";
import { api } from "../lib/api";
import { useApp } from "../lib/store";
import type { ProviderConfig } from "../lib/types";

// Rough token budgets for one deep analysis. Prices are USD per million tokens.
const FULL_DOC_IN = 25_000;
const ABSTRACT_IN = 2_500;
const OUT = 2_500;

/** What `count` deep analyses cost on a provider: "About $0.08 with model", or "Runs on
 *  model" when no price is set for it. */
export function deepCostText(p: ProviderConfig, hasDocument: boolean, count = 1): string {
  const model = p.deepModel || p.name;
  if (!p.deepPriceIn && !p.deepPriceOut) return `Runs on ${model}`;
  const tokensIn = hasDocument ? FULL_DOC_IN : ABSTRACT_IN;
  const cost = (count * (tokensIn * p.deepPriceIn + OUT * p.deepPriceOut)) / 1_000_000;
  return `About ${usd(cost)} with ${model}`;
}

/** The same for the active provider, asked when needed (a confirmation). Null when unknown. */
export async function deepCostEstimate(count: number): Promise<string | null> {
  const activeId = useApp.getState().settings?.activeProvider ?? null;
  const list = await api.listProviders().catch(() => [] as ProviderConfig[]);
  const p = list.find((x) => x.id === activeId);
  return p ? deepCostText(p, true, count) : null;
}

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
  return p ? deepCostText(p, hasDocument) : null;
}

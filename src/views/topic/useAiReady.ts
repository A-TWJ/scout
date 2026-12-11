import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import { useApp } from "../../lib/store";

/** "checking" until known; "ready" when the active provider can make calls. */
export type AiReadiness = "checking" | "ready" | "no-provider" | "no-key";

export function useAiReady(): AiReadiness {
  const activeId = useApp((s) => s.settings?.activeProvider ?? null);
  const [state, setState] = useState<AiReadiness>("checking");

  useEffect(() => {
    let live = true;
    api
      .listProviders()
      .then((list) => {
        if (!live) return;
        const active = list.find((p) => p.id === activeId);
        if (!active) setState("no-provider");
        else setState(active.hasKey || active.keyOptional ? "ready" : "no-key");
      })
      .catch(() => live && setState("no-provider"));
    return () => {
      live = false;
    };
  }, [activeId]);

  return state;
}

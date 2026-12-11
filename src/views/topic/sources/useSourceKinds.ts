import { useEffect, useState } from "react";
import { toast } from "sonner";
import { api, errMsg } from "../../../lib/api";
import type { SourceInfo } from "../../../lib/types";

let cache: SourceInfo[] | null = null;

/** Source kinds from the backend registry, cached for the session. */
export function useSourceKinds(): SourceInfo[] | null {
  const [kinds, setKinds] = useState<SourceInfo[] | null>(cache);
  useEffect(() => {
    if (cache) return;
    api
      .listSourceKinds()
      .then((k) => {
        cache = k;
        setKinds(k);
      })
      .catch((e) => {
        toast.error(`Couldn't load source types: ${errMsg(e)}`);
        setKinds([]);
      });
  }, []);
  return kinds;
}

export const CATEGORY_LABELS: Record<string, string> = {
  research: "Research",
  news: "News",
  community: "Community",
  code: "Code",
  general: "General",
};

export const CATEGORY_ORDER = ["research", "news", "community", "code", "general"];

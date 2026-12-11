import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { api, errMsg } from "../lib/api";
import { useApp } from "../lib/store";
import type { ItemRow } from "../lib/types";

const LIMIT = 2000;

/**
 * Loads the item rows for the current topic and filter. Reloads on every
 * itemsVersion bump, but only shows the loading state when the query changes.
 */
export function useItemRows() {
  const filter = useApp((s) => s.filter);
  const topicId = useApp((s) => s.selectedTopicId);
  const version = useApp((s) => s.itemsVersion);
  const [rows, setRows] = useState<ItemRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const seq = useRef(0);
  const lastKey = useRef("");

  useEffect(() => {
    const key = JSON.stringify([filter, topicId]);
    const queryChanged = key !== lastKey.current;
    lastKey.current = key;
    if (queryChanged) setLoading(true);
    const my = ++seq.current;
    api
      .listItems({ ...filter, topicId, limit: LIMIT, offset: 0 })
      .then((r) => {
        if (my !== seq.current) return;
        setRows(Array.isArray(r) ? r : []);
        setError(null);
      })
      .catch((e) => {
        if (my !== seq.current) return;
        const msg = errMsg(e);
        setError(msg);
        if (!queryChanged) toast.error(msg);
      })
      .finally(() => my === seq.current && setLoading(false));
  }, [filter, topicId, version]);

  return { rows, loading, error, truncated: rows.length >= LIMIT };
}

import { useEffect } from "react";
import { api, onBusyItems, onItemsChanged, onLog, onNavigate, onScanStatus } from "../lib/api";
import { useApp } from "../lib/store";
import { useUi } from "./useUi";

/** Subscribes to every backend event and seeds the scan status and log buffer. */
export function useBackendEvents() {
  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const track = (p: Promise<() => void>) =>
      p
        .then((un) => (disposed ? un() : unlisteners.push(un)))
        .catch((e) => console.warn("Scout: event subscription failed", e));

    // Coalesce bursts of items-changed events into one reload per frame.
    let pending = false;
    const itemsChanged = () => {
      if (pending) return;
      pending = true;
      requestAnimationFrame(() => {
        pending = false;
        const s = useApp.getState();
        s.bumpItems();
        s.loadStats().catch(() => {});
      });
    };

    track(onItemsChanged(itemsChanged));
    track(onScanStatus((st) => useApp.getState().setScan(st)));
    track(onBusyItems((ids) => useApp.getState().setBusy(ids)));
    track(onLog((entry) => useUi.getState().pushLog(entry)));
    track(
      onNavigate(({ topicId, itemId }) => {
        const s = useApp.getState();
        if (topicId != null) s.selectTopic(topicId);
        else s.navigate({ name: "inbox" });
        if (itemId != null) {
          s.selectItem(itemId);
          useUi.getState().setSelection([itemId], itemId);
        }
      }),
    );

    api
      .scanStatus()
      .then((st) => !disposed && useApp.getState().setScan(st))
      .catch(() => {});
    api
      .getLogs(500)
      .then((logs) => !disposed && useUi.getState().setLogs(logs))
      .catch(() => {});

    return () => {
      disposed = true;
      unlisteners.forEach((un) => un());
    };
  }, []);
}

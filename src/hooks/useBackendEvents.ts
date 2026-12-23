import { useEffect } from "react";
import { toast } from "sonner";
import { toMs } from "../components/inbox/format";
import { api, onBusyItems, onItemsChanged, onLog, onNavigate, onScanStatus } from "../lib/api";
import { useApp } from "../lib/store";
import type { LogEntry } from "../lib/types";
import { useUi } from "./useUi";

/** A restore takes effect while Scout restarts, before there is a window to say so in: the
 *  backend leaves a line in the log, shown here once the window is up. */
function announceRestore(logs: LogEntry[]) {
  const recent = logs.filter((l) => Date.now() - toMs(l.ts) < 2 * 60_000);
  const done = recent.find((l) => l.message.startsWith("Backup restored."));
  const failed = recent.find((l) => l.message.startsWith("The backup could not be restored"));
  if (failed) toast.error("The backup was not restored", { description: failed.message, duration: 30_000 });
  else if (done) toast.success("Backup restored", { description: done.message.replace("Backup restored. ", ""), duration: 20_000 });
}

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
      .then((logs) => {
        if (disposed) return;
        useUi.getState().setLogs(logs);
        announceRestore(logs);
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisteners.forEach((un) => un());
    };
  }, []);
}

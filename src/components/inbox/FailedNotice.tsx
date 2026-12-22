import { AlertTriangle, RotateCw } from "lucide-react";
import { useState } from "react";
import { useApp } from "../../lib/store";
import type { TopicId } from "../../lib/types";
import { Button } from "../ui";
import { retryFailed } from "./actions";

/** How many items of a topic (or of every topic and My papers) have a failed triage or analysis. */
export const failedIn = (stats: { topicId: TopicId; failed: number }[], topicId: TopicId | null) =>
  stats.reduce((n, s) => (topicId == null || s.topicId === topicId ? n + s.failed : n), 0);

/** Above the item list while items of the shown topic have a failed triage or analysis:
 *  says how many, shows them, and runs them all again in one click. */
export function FailedNotice() {
  const topicId = useApp((s) => s.selectedTopicId);
  const failed = useApp((s) => failedIn(s.stats, topicId));
  const view = useApp((s) => s.filter.view);
  const setFilter = useApp((s) => s.setFilter);
  const [starting, setStarting] = useState(false);
  if (failed === 0) return null;

  const retry = async () => {
    setStarting(true);
    await retryFailed(topicId);
    setStarting(false);
  };

  return (
    <div className="flex animate-fade-in items-center gap-2 border-b border-border bg-bad/5 px-4 py-2 text-[12.5px] text-fg">
      <AlertTriangle size={13} className="shrink-0 text-bad" />
      <span className="min-w-0 flex-1 truncate">
        {failed === 1 ? "1 item couldn't be scored or analyzed" : `${failed} items couldn't be scored or analyzed`}
      </span>
      {view !== "failed" && (
        <Button size="sm" variant="ghost" className="h-6 shrink-0" onClick={() => setFilter({ view: "failed" })}>
          Show
        </Button>
      )}
      <Button size="sm" variant="outline" className="h-6 shrink-0" icon={<RotateCw size={11} />} loading={starting} onClick={() => void retry()}>
        {failed === 1 ? "Retry" : "Retry all"}
      </Button>
    </div>
  );
}

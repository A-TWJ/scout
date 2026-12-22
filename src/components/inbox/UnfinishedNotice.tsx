import { AlertTriangle, RotateCw, Settings } from "lucide-react";
import { useState } from "react";
import { useAiReady } from "../../hooks/useAiReady";
import { useApp } from "../../lib/store";
import type { TopicId, TopicStats } from "../../lib/types";
import { Button } from "../ui";
import { runUnfinished } from "./actions";

const inScope = (s: TopicStats, topicId: TopicId | null) => topicId == null || s.topicId === topicId;

/** Items of a topic (or My papers), or of everything, whose triage or analysis failed and can be run again. */
export const failedIn = (stats: TopicStats[], topicId: TopicId | null) =>
  stats.reduce((n, s) => (inScope(s, topicId) ? n + s.failed : n), 0);

/** Items never scored although their place scores what comes in. */
export const unscoredIn = (stats: TopicStats[], topicId: TopicId | null) =>
  stats.reduce((n, s) => (inScope(s, topicId) ? n + s.unscored : n), 0);

/** What went wrong most often, from the place with the most failures. */
const errorIn = (stats: TopicStats[], topicId: TopicId | null): string | null =>
  stats.filter((s) => inScope(s, topicId) && s.failed > 0).sort((a, b) => b.failed - a.failed)[0]?.failedError ?? null;

const items = (n: number) => (n === 1 ? "1 item" : `${n} items`);

/** Above the item list while items of the shown place are unfinished: their triage or analysis
 *  failed, or they were never scored. Says how many and why, shows them, and runs them all
 *  again in one click; without a working AI provider it leads to the settings instead. */
export function UnfinishedNotice() {
  const topicId = useApp((s) => s.selectedTopicId);
  const failed = useApp((s) => failedIn(s.stats, topicId));
  const unscoredNow = useApp((s) => unscoredIn(s.stats, topicId));
  const error = useApp((s) => errorIn(s.stats, topicId));
  // While a scan or other AI work runs, new items are unscored only because their turn hasn't come.
  const working = useApp((s) => !!s.scan?.running || s.busyItems.length > 0);
  const view = useApp((s) => s.filter.view);
  const setFilter = useApp((s) => s.setFilter);
  const navigate = useApp((s) => s.navigate);
  const ai = useAiReady();
  const [starting, setStarting] = useState(false);
  const unscored = working ? 0 : unscoredNow;
  if (failed + unscored === 0) return null;

  const run = async () => {
    setStarting(true);
    await runUnfinished(topicId);
    setStarting(false);
  };

  const what =
    failed === 0
      ? `${items(unscored)} ${unscored === 1 ? "isn't" : "aren't"} scored yet`
      : `${items(failed)} couldn't be scored or analyzed${unscored > 0 ? `, ${unscored} more ${unscored === 1 ? "isn't" : "aren't"} scored yet` : ""}`;
  const noAi = ai === "no-provider" || ai === "no-key";

  return (
    <div className="flex animate-fade-in items-center gap-2 border-b border-border bg-bad/5 px-4 py-2 text-[12.5px] text-fg">
      <AlertTriangle size={13} className="shrink-0 text-bad" />
      <div className="min-w-0 flex-1">
        <div className="truncate">{what}</div>
        {(noAi || (failed > 0 && error)) && (
          <div className="truncate text-[11.5px] text-muted" title={noAi ? undefined : (error ?? undefined)}>
            {noAi ? "No AI provider is ready to score them." : error}
          </div>
        )}
      </div>
      <Button size="sm" variant="ghost" className="h-6 shrink-0" onClick={() => setFilter({ view: view === "unfinished" ? "all" : "unfinished" })}>
        {view === "unfinished" ? "Show all" : "Show"}
      </Button>
      {noAi ? (
        <Button size="sm" variant="outline" className="h-6 shrink-0" icon={<Settings size={11} />} onClick={() => navigate({ name: "settings", tab: "ai" })}>
          Set up AI
        </Button>
      ) : (
        <Button size="sm" variant="outline" className="h-6 shrink-0" icon={<RotateCw size={11} />} loading={starting || working} onClick={() => void run()}>
          {working ? "Working…" : failed === 0 ? "Score them" : failed + unscored === 1 ? "Retry" : "Retry all"}
        </Button>
      )}
    </div>
  );
}

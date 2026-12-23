import { AlertTriangle, Gauge } from "lucide-react";
import { useEffect, useState } from "react";
import { Note } from "../../components/forms/layout";
import { itemDate, shortAgo, usd } from "../../components/inbox/format";
import { Button, Dialog, ScorePill, Spinner, cx } from "../../components/ui";
import { api, errMsg } from "../../lib/api";
import type { Topic, TopicTest, TriageSample } from "../../lib/types";

/** How many of the new items "Score a sample" triages (the backend takes no more). */
const SAMPLE = 5;

const count = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/**
 * "Test topic": what the topic, as it stands in the editor, would find if scanned now. Every
 * enabled source is asked with the topic's own look-back, limits and exclusions. Nothing is
 * stored and no AI is used, until the reader asks to score a few of the items.
 */
export function TopicTestDialog({ topic, open, onOpenChange }: { topic: Topic; open: boolean; onOpenChange: (o: boolean) => void }) {
  const [test, setTest] = useState<TopicTest | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [scores, setScores] = useState<TriageSample[] | null>(null);
  const [scoring, setScoring] = useState(false);
  const [scoreError, setScoreError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    let live = true;
    setTest(null);
    setError(null);
    setScores(null);
    setScoreError(null);
    api
      .testTopic(topic)
      .then((t) => live && setTest(t))
      .catch((e) => live && setError(errMsg(e)));
    return () => {
      live = false;
    };
    // The topic as it was when the dialog opened: edits behind it don't restart the test.
  }, [open]);

  const scoreSample = async () => {
    if (!test) return;
    setScoring(true);
    setScoreError(null);
    try {
      setScores(await api.testTopicTriage(topic, test.newItems.slice(0, SAMPLE)));
    } catch (e) {
      setScoreError(errMsg(e));
    } finally {
      setScoring(false);
    }
  };

  const failed = test?.sources.filter((s) => s.error) ?? [];
  // What the first scan spends on triage, from what a triage has cost lately.
  const triageCost = test && topic.automation.autoTriage && test.triageCostUsd != null ? test.newCount * test.triageCostUsd : null;

  return (
    <Dialog
      open={open}
      onOpenChange={onOpenChange}
      width={720}
      title={`Test ${topic.name.trim() || "this topic"}`}
      description="What a scan would find right now, with the topic as it stands here. Nothing is saved."
      footer={
        <Button variant="primary" onClick={() => onOpenChange(false)}>
          Done
        </Button>
      }
    >
      {error ? (
        <Note tone="bad">{error}</Note>
      ) : !test ? (
        <div className="flex flex-col items-center gap-3 py-14 text-muted">
          <Spinner />
          <span className="text-[12.5px]">Asking {count(topic.sources.filter((s) => s.enabled).length, "source")}…</span>
        </div>
      ) : (
        <div className="space-y-5">
          <div className="grid grid-cols-4 gap-2">
            <Tile label="Found" value={test.fetched} sub={`since ${test.since}`} />
            <Tile label="Dropped by exclusions" value={test.droppedCount} tone={test.droppedCount > 0 ? "warn" : undefined} />
            <Tile label={topic.id ? "Already in the topic" : "Found twice"} value={topic.id ? test.known : test.repeated} sub={topic.id && test.repeated > 0 ? `${test.repeated} found twice` : undefined} />
            <Tile label="A scan would add" value={test.newCount} strong />
          </div>

          {topic.automation.autoTriage && test.newCount > 0 && (
            <Note>
              A scan scores {test.newCount === 1 ? "the new item" : `each of the ${test.newCount} new items`} with the quick triage.
              {triageCost == null
                ? " Scout has no recent triage to estimate the cost from."
                : ` At what a triage has cost you lately, that is ${triageCost < 0.01 ? "less than a cent" : `about ${usd(triageCost)}`}.`}
              {topic.automation.autoAnalyze && ` Those scoring ${topic.automation.analyzeMinValue} or more in Value are then analyzed in depth, which costs far more per item.`}
            </Note>
          )}

          <section>
            <h3 className="mb-1.5 text-[12px] font-medium text-muted">Sources</h3>
            <ul className="divide-y divide-border rounded-lg border border-border">
              {test.sources.map((s, i) => (
                <li key={i} className="flex items-center gap-3 px-3 py-1.5 text-[12.5px]">
                  <span className="min-w-0 flex-1 truncate text-fg">{s.label}</span>
                  {s.error ? (
                    <span className="flex min-w-0 max-w-[60%] items-center gap-1.5 text-bad" title={s.error}>
                      <AlertTriangle size={12} className="shrink-0" />
                      <span className="truncate">{s.error}</span>
                    </span>
                  ) : (
                    <span className={cx("font-mono tabular-nums", s.found === 0 ? "text-warn" : "text-muted")}>{s.found === 0 ? "nothing found" : count(s.found, "item")}</span>
                  )}
                </li>
              ))}
            </ul>
            {failed.length > 0 && <p className="mt-1.5 text-[12px] text-muted">A source that fails here fails in a scan too: check its settings, or turn it off.</p>}
          </section>

          {test.droppedCount > 0 && (
            <section>
              <h3 className="mb-1.5 text-[12px] font-medium text-muted">Dropped by the excluded keywords</h3>
              <ul className="max-h-28 overflow-y-auto rounded-lg border border-border px-3 py-1.5 text-[12.5px] text-muted">
                {test.dropped.map((title, i) => (
                  <li key={i} className="truncate py-0.5">
                    {title}
                  </li>
                ))}
                {test.droppedCount > test.dropped.length && <li className="py-0.5 text-faint">and {test.droppedCount - test.dropped.length} more</li>}
              </ul>
            </section>
          )}

          <section>
            <div className="mb-1.5 flex items-center justify-between gap-3">
              <h3 className="text-[12px] font-medium text-muted">{test.newCount === 0 ? "Nothing new" : `What a scan would add${test.newCount > test.newItems.length ? ` (the newest ${test.newItems.length})` : ""}`}</h3>
              {test.newCount > 0 && (
                <Button size="sm" variant="outline" icon={<Gauge size={12} />} loading={scoring} onClick={() => void scoreSample()}>
                  {scores ? "Score again" : test.newItems.length === 1 ? "Score it" : `Score the first ${Math.min(SAMPLE, test.newItems.length)}`}
                </Button>
              )}
            </div>
            {scoreError && <Note tone="bad" className="mb-2">{scoreError}</Note>}
            {test.newCount === 0 ? (
              <Note>
                {test.fetched === 0
                  ? "The sources returned nothing for this look-back window. Try broader keywords, more days to look back, or other sources."
                  : "Everything found is already in the topic or was dropped."}
              </Note>
            ) : (
              <ul className="max-h-72 divide-y divide-border overflow-y-auto rounded-lg border border-border">
                {test.newItems.map((it) => {
                  const s = scores?.find((x) => x.externalId === it.externalId);
                  return (
                    <li key={it.externalId} className="px-3 py-2">
                      <div className="flex items-start gap-3">
                        <div className="min-w-0 flex-1">
                          <div className="selectable text-[12.5px] font-medium leading-snug text-fg">{it.title}</div>
                          <div className="mt-0.5 truncate text-[11.5px] text-muted">
                            {it.sourceLabel || it.sourceKind}
                            {it.published && ` · ${shortAgo(itemDate(it.published))}`}
                            {it.venue && ` · ${it.venue}`}
                          </div>
                        </div>
                        {s?.triage && (
                          <div className="flex shrink-0 gap-1">
                            <ScorePill kind="value" score={s.triage.value} />
                            <ScorePill kind="risk" score={s.triage.risk} />
                          </div>
                        )}
                      </div>
                      {s?.triage && <div className="selectable mt-1 text-[12px] leading-snug text-muted">{s.triage.reason || s.triage.oneLiner}</div>}
                      {s?.error && <div className="mt-1 text-[12px] text-bad">{s.error}</div>}
                    </li>
                  );
                })}
              </ul>
            )}
            {test.newCount > 0 && !scores && <p className="mt-1.5 text-[12px] text-muted">Scoring shows how the topic's profile and criteria judge what it finds, for the price of {count(Math.min(SAMPLE, test.newItems.length), "quick triage")}.</p>}
          </section>
        </div>
      )}
    </Dialog>
  );
}

function Tile({ label, value, sub, tone, strong }: { label: string; value: number; sub?: string; tone?: "warn"; strong?: boolean }) {
  return (
    <div className={cx("rounded-lg border px-3 py-2.5", strong ? "border-border-strong bg-surface" : "border-border bg-subtle/50")}>
      <div className="text-[11.5px] leading-tight text-muted">{label}</div>
      <div className={cx("mt-0.5 text-[19px] font-semibold tabular-nums tracking-[-0.02em]", tone === "warn" ? "text-warn" : "text-fg")}>{value}</div>
      {sub && <div className="text-[11px] text-faint">{sub}</div>}
    </div>
  );
}

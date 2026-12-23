import { AlertTriangle } from "lucide-react";
import { useEffect, useState } from "react";
import { CommitNumber, Segmented } from "../../../components/forms/controls";
import { Group, Note, PageHeader, Row } from "../../../components/forms/layout";
import { EmptyState, Spinner, Switch } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { UsageRow, UsageSummary } from "../../../lib/types";
import { useSettingsPatch } from "../useSettingsPatch";
import { CostChart } from "./CostChart";
import { fmtTokens, fmtUsd } from "./format";

type Range = 7 | 30 | 90;

export default function UsageTab() {
  const budget = useApp((s) => s.settings?.monthlyBudgetUsd ?? 0);
  const stops = useApp((s) => !!s.settings?.budgetStopsScans);
  // The month's spend as the backend counts it for the budget, kept current as work runs.
  const live = useApp((s) => s.scan?.monthCostUsd ?? null);
  const patch = useSettingsPatch();
  const [days, setDays] = useState<Range>(30);
  const [data, setData] = useState<UsageSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const monthSpend = live ?? data?.monthCostUsd ?? null;

  useEffect(() => {
    let live = true;
    setError(null);
    api
      .usageSummary(days)
      .then((d) => live && setData(d))
      .catch((e) => live && setError(errMsg(e)));
    return () => {
      live = false;
    };
  }, [days]);

  const over = budget > 0 && monthSpend != null && monthSpend >= budget;

  return (
    <>
      <PageHeader
        title="Usage"
        description="What AI calls cost, estimated from token counts and the prices set on each provider."
        action={
          <Segmented
            value={days}
            onChange={setDays}
            options={[
              { value: 7, label: "7 days" },
              { value: 30, label: "30 days" },
              { value: 90, label: "90 days" },
            ]}
          />
        }
      />

      {over && (
        <Note tone="warn" icon={<AlertTriangle size={14} className="text-warn" />} className="mb-6">
          <span className="font-medium">Budget reached.</span> You've spent {fmtUsd(monthSpend!)} this month, of a budget of {fmtUsd(budget)}.{" "}
          {stops ? "Scans have stopped scoring and analyzing on their own until next month; what you start yourself still runs." : "Scout keeps working: the budget only warns."}
        </Note>
      )}

      <Group title="Monthly budget">
        <Row
          label="Budget"
          help={`Scout tells you when this month's AI spend nears and reaches this amount, here, in the status bar and with a notification. 0 means no budget.${
            monthSpend != null && budget > 0 ? ` Spent so far this month: ${fmtUsd(monthSpend)}.` : ""
          }`}
        >
          <CommitNumber value={budget} min={0} suffix="USD" onCommit={(monthlyBudgetUsd) => patch({ monthlyBudgetUsd })} className="w-32" />
        </Row>
        <Row
          label="Stop automatic AI work when it is reached"
          help="Scans still collect new items, but stop scoring and analyzing them on their own until next month. Anything you start yourself still runs, and the items wait under Unfinished."
        >
          <Switch checked={stops} disabled={budget <= 0} onChange={(v) => void patch({ budgetStopsScans: v })} />
        </Row>
      </Group>

      {error ? (
        <Note tone="bad">Couldn't load usage: {error}</Note>
      ) : !data ? (
        <div className="flex justify-center py-20 text-muted">
          <Spinner />
        </div>
      ) : (
        <UsageBody data={data} days={days} budget={budget} monthSpend={monthSpend} />
      )}
    </>
  );
}

function UsageBody({ data, days, budget, monthSpend }: { data: UsageSummary; days: number; budget: number; monthSpend: number | null }) {
  const t = data.total;
  if (t.calls === 0) {
    return (
      <div className="rounded-lg border border-dashed border-border py-16">
        <EmptyState title="No AI calls in this period">Costs appear here once Scout scores or analyzes items.</EmptyState>
      </div>
    );
  }
  return (
    <>
      <div className="mb-8 grid grid-cols-3 gap-3">
        <StatTile label={`Cost, last ${days} days`} value={fmtUsd(t.costUsd)} sub={budget > 0 && monthSpend != null ? `${fmtUsd(monthSpend)} of ${fmtUsd(budget)} this month` : undefined} />
        <StatTile label="Tokens" value={fmtTokens(t.inputTokens + t.outputTokens)} sub={`${fmtTokens(t.inputTokens)} in, ${fmtTokens(t.outputTokens)} out`} />
        <StatTile label="AI calls" value={t.calls.toLocaleString()} sub={`${fmtUsd(t.calls ? t.costUsd / t.calls : 0)} per call on average`} />
      </div>

      <Group title="Daily cost">
        <div className="px-4 pb-3 pt-4">
          <CostChart byDay={data.byDay} days={days} />
        </div>
      </Group>

      <div className="grid grid-cols-1 gap-x-6 lg:grid-cols-2">
        <UsageTable title="By kind of work" rows={data.byKind ?? []} />
        <UsageTable title="By topic" rows={data.byTopic} />
        <UsageTable title="By model" rows={data.byModel} mono />
      </div>
      {data.byModel.some((r) => r.costUsd === 0 && r.calls > 0) && (
        <p className="-mt-4 text-[12px] text-muted">A model shown at $0 has no price set: add its prices under AI providers to count what it costs.</p>
      )}
    </>
  );
}

function StatTile({ label, value, sub }: { label: string; value: string; sub?: string }) {
  return (
    <div className="rounded-lg border border-border bg-surface px-4 py-3.5 shadow-card">
      <div className="text-[12px] text-muted">{label}</div>
      <div className="mt-1 text-[22px] font-semibold tracking-[-0.02em] tabular-nums text-fg">{value}</div>
      {sub && <div className="mt-0.5 text-[11.5px] text-faint">{sub}</div>}
    </div>
  );
}

function UsageTable({ title, rows, mono }: { title: string; rows: UsageRow[]; mono?: boolean }) {
  const sorted = [...rows].sort((a, b) => b.costUsd - a.costUsd);
  const maxCost = sorted[0]?.costUsd || 1;
  return (
    <Group title={title}>
      <table className="w-full text-[12.5px]">
        <thead>
          <tr className="text-left text-[11.5px] text-faint">
            <th className="px-4 py-2 font-medium">Name</th>
            <th className="px-2 py-2 text-right font-medium">Calls</th>
            <th className="px-2 py-2 text-right font-medium">Tokens</th>
            <th className="px-4 py-2 text-right font-medium">Cost</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-border border-t border-border">
          {sorted.length === 0 && (
            <tr>
              <td colSpan={4} className="px-4 py-4 text-center text-muted">
                No data
              </td>
            </tr>
          )}
          {sorted.map((r) => (
            <tr key={r.label}>
              <td className="max-w-0 px-4 py-2">
                <div className={mono ? "truncate font-mono text-[11.5px] text-fg" : "truncate text-fg"} title={r.label}>
                  {r.label || "Unknown"}
                </div>
                <div className="mt-1 h-[3px] rounded-full bg-subtle">
                  <div className="h-full rounded-full bg-fg/60" style={{ width: `${(r.costUsd / maxCost) * 100}%` }} />
                </div>
              </td>
              <td className="px-2 py-2 text-right tabular-nums text-muted">{r.calls.toLocaleString()}</td>
              <td className="px-2 py-2 text-right tabular-nums text-muted">{fmtTokens(r.inputTokens + r.outputTokens)}</td>
              <td className="px-4 py-2 text-right tabular-nums text-fg">{fmtUsd(r.costUsd)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Group>
  );
}

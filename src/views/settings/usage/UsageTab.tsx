import { AlertTriangle } from "lucide-react";
import { useEffect, useState } from "react";
import { Segmented } from "../../../components/forms/controls";
import { Group, Note, PageHeader } from "../../../components/forms/layout";
import { EmptyState, Spinner } from "../../../components/ui";
import { api, errMsg } from "../../../lib/api";
import { useApp } from "../../../lib/store";
import type { UsageRow, UsageSummary } from "../../../lib/types";
import { CostChart } from "./CostChart";
import { fmtTokens, fmtUsd } from "./format";

type Range = 7 | 30 | 90;

export default function UsageTab() {
  const budget = useApp((s) => s.settings?.monthlyBudgetUsd ?? 0);
  const navigate = useApp((s) => s.navigate);
  const [days, setDays] = useState<Range>(30);
  const [data, setData] = useState<UsageSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [monthSpend, setMonthSpend] = useState<number | null>(null);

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

  // Month-to-date spend for the budget check, independent of the chosen range.
  useEffect(() => {
    if (budget <= 0) return;
    api
      .usageSummary(new Date().getDate())
      .then((d) => setMonthSpend(d.total.costUsd))
      .catch(() => setMonthSpend(null));
  }, [budget]);

  const over = budget > 0 && monthSpend != null && monthSpend > budget;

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
          <span className="font-medium">Over budget.</span> You've spent {fmtUsd(monthSpend!)} this month, above your {fmtUsd(budget)} warning.{" "}
          <button type="button" className="underline underline-offset-2" onClick={() => navigate({ name: "settings", tab: "general" })}>
            Change the budget
          </button>
        </Note>
      )}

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
        <UsageTable title="By topic" rows={data.byTopic} />
        <UsageTable title="By model" rows={data.byModel} mono />
      </div>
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

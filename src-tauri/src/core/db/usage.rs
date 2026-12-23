//! AI usage and cost accounting.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::{TopicId, UsageRow, UsageSummary};

pub struct UsageRecord<'a> {
    pub ts: i64,
    pub topic_id: Option<TopicId>,
    pub provider: &'a str,
    pub model: &'a str,
    /// "triage" | "graph" | "analyze" | "ask" | "briefing" | "generate" | "suggest" | "test"
    pub kind: &'a str,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost: f64,
}

pub fn record(c: &Connection, u: &UsageRecord) -> Result<()> {
    c.execute(
        "INSERT INTO usage (ts, topic_id, provider, model, kind, input_tokens, output_tokens, cost)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![u.ts, u.topic_id, u.provider, u.model, u.kind, u.input_tokens as i64, u.output_tokens as i64, u.cost],
    )?;
    Ok(())
}

fn grouped(c: &Connection, key_sql: &str, since: i64) -> Result<Vec<(Option<String>, UsageRow)>> {
    let sql = format!(
        "SELECT {key_sql} AS k, COUNT(*), SUM(input_tokens), SUM(output_tokens), SUM(cost)
         FROM usage WHERE ts >= ?1 GROUP BY k ORDER BY SUM(cost) DESC, COUNT(*) DESC"
    );
    let mut st = c.prepare(&sql)?;
    let rows = st
        .query_map([since], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                UsageRow {
                    label: String::new(),
                    calls: r.get(1)?,
                    input_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                    output_tokens: r.get::<_, i64>(3)?.max(0) as u64,
                    cost_usd: r.get(4)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn summary(c: &Connection, days: u32, now: i64, topic_names: &HashMap<TopicId, String>) -> Result<UsageSummary> {
    let days = days.clamp(1, 3650);
    let since = now - days as i64 * 86_400;
    fn label_rows(rows: Vec<(Option<String>, UsageRow)>, f: &dyn Fn(Option<String>) -> String) -> Vec<UsageRow> {
        rows.into_iter()
            .map(|(k, mut row)| {
                row.label = f(k);
                row
            })
            .collect()
    }

    let mut total = UsageRow { label: "Total".into(), ..Default::default() };
    for (_, r) in grouped(c, "'all'", since)? {
        total = UsageRow { label: total.label, ..r };
    }

    let by_topic = label_rows(grouped(c, "CAST(topic_id AS TEXT)", since)?, &|k| {
        k.and_then(|s| s.parse::<TopicId>().ok())
            .map(|id| topic_names.get(&id).cloned().unwrap_or_else(|| format!("Deleted topic {id}")))
            .unwrap_or_else(|| "Other (setup, tests)".into())
    });
    let by_model = label_rows(grouped(c, "provider || ' · ' || model", since)?, &|k| k.unwrap_or_default());
    let mut by_day = label_rows(grouped(c, "date(ts, 'unixepoch', 'localtime')", since)?, &|k| k.unwrap_or_default());
    by_day.sort_by(|a, b| a.label.cmp(&b.label));
    let by_kind = label_rows(grouped(c, "kind", since)?, &|k| kind_label(&k.unwrap_or_default()));

    Ok(UsageSummary { days, total, by_topic, by_model, by_day, by_kind, month_cost_usd: month_cost(c)? })
}

/// What a kind of AI work is called in the usage table.
fn kind_label(kind: &str) -> String {
    match kind {
        "triage" => "Quick triage",
        "graph" => "Citation graph scoring",
        "analyze" => "Deep analysis",
        "ask" => "Questions",
        "briefing" => "Digest briefings",
        "generate" => "Topic drafts",
        "suggest" => "Topic suggestions",
        "test" => "Provider tests",
        other => other,
    }
    .to_string()
}

/// The average cost of one quick triage over the last 30 days, when any were paid for.
pub fn triage_cost(c: &Connection, now: i64) -> Result<Option<f64>> {
    let avg: Option<f64> = c.query_row(
        "SELECT AVG(cost) FROM usage WHERE kind = 'triage' AND cost > 0 AND ts >= ?1",
        [now - 30 * 86_400],
        |r| r.get(0),
    )?;
    Ok(avg)
}

/// Spend since the start of the current local month.
pub fn month_cost(c: &Connection) -> Result<f64> {
    Ok(c.query_row(
        "SELECT COALESCE(SUM(cost), 0) FROM usage
         WHERE date(ts, 'unixepoch', 'localtime') >= date('now', 'localtime', 'start of month')",
        [],
        |r| r.get(0),
    )?)
}

//! AI provider configs, their keychain keys, client construction and usage accounting.

use std::sync::Arc;

use anyhow::{anyhow, Context, Result};

use super::app::{now, Core};
use super::db::{config, usage};
use super::secrets::provider_key;
use crate::ai::{self, AiClient};
use crate::models::{ProviderConfig, ProviderKind, TopicId, Usage};

const META_SEEDED: &str = "providers_seeded";

/// First run: add the Anthropic preset (without a key) and make it active.
pub fn seed_defaults(core: &Core) -> Result<()> {
    if core.db.with(|c| config::get_meta(c, META_SEEDED))?.is_some() {
        return Ok(());
    }
    let presets = ai::default_providers();
    let Some(preset) = presets.iter().find(|p| p.kind == ProviderKind::Anthropic).or_else(|| presets.first()).cloned()
    else {
        return Ok(()); // nothing to seed yet; try again next start
    };
    let mut p = preset;
    if p.id.trim().is_empty() {
        p.id = "anthropic".into();
    }
    p.has_key = false;
    core.db.with(|c| {
        if config::list_providers(c)?.is_empty() {
            config::save_provider(c, &p)?;
        }
        config::set_meta(c, META_SEEDED, "1")
    })?;
    if core.settings().active_provider.is_none() {
        let mut s = core.settings();
        s.active_provider = Some(p.id);
        core.save_settings(s)?;
    }
    Ok(())
}

fn with_key_flag(core: &Core, mut p: ProviderConfig) -> ProviderConfig {
    p.has_key = core.secrets.has(&provider_key(&p.id)).unwrap_or(false);
    p
}

pub async fn list(core: &Arc<Core>) -> Result<Vec<ProviderConfig>> {
    let list = core.db.call(|c| config::list_providers(c)).await?;
    Ok(list.into_iter().map(|p| with_key_flag(core, p)).collect())
}

fn slug(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() {
        "provider".into()
    } else {
        s
    }
}

/// `api_key`: None keeps the stored key, Some("") deletes it.
pub async fn save(core: &Arc<Core>, mut p: ProviderConfig, api_key: Option<String>) -> Result<ProviderConfig> {
    p.name = p.name.trim().to_string();
    p.base_url = p.base_url.trim().trim_end_matches('/').to_string();
    p.triage_model = p.triage_model.trim().to_string();
    p.deep_model = p.deep_model.trim().to_string();
    if p.name.is_empty() {
        return Err(anyhow!("Give the provider a name."));
    }
    let existing = core.db.call(|c| config::list_providers(c)).await?;
    if p.id.trim().is_empty() {
        let base = slug(&p.name);
        let mut id = base.clone();
        let mut n = 2;
        while existing.iter().any(|e| e.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        p.id = id;
    }
    let to_save = p.clone();
    core.db.call(move |c| config::save_provider(c, &to_save)).await?;
    if let Some(key) = api_key {
        let core2 = core.clone();
        let k = provider_key(&p.id);
        tokio::task::spawn_blocking(move || core2.secrets.set(&k, key.trim())).await??;
    }
    if core.settings().active_provider.is_none() {
        let mut s = core.settings();
        s.active_provider = Some(p.id.clone());
        core.save_settings(s)?;
    }
    Ok(with_key_flag(core, p))
}

pub async fn delete(core: &Arc<Core>, id: &str) -> Result<()> {
    let id_owned = id.to_string();
    let remaining = core
        .db
        .call(move |c| {
            config::delete_provider(c, &id_owned)?;
            config::list_providers(c)
        })
        .await?;
    let core2 = core.clone();
    let key = provider_key(id);
    tokio::task::spawn_blocking(move || core2.secrets.delete(&key)).await??;
    let mut s = core.settings();
    let (was_active, was_triage) = (s.active_provider.as_deref() == Some(id), s.triage_provider.as_deref() == Some(id));
    if was_active || was_triage {
        if was_active {
            s.active_provider = remaining.first().map(|p| p.id.clone());
        }
        if was_triage {
            s.triage_provider = None;
        }
        core.save_settings(s)?;
    }
    Ok(())
}

pub async fn set_active(core: &Arc<Core>, id: &str) -> Result<()> {
    let id_owned = id.to_string();
    if core.db.call(move |c| config::get_provider(c, &id_owned)).await?.is_none() {
        return Err(anyhow!("That provider does not exist anymore."));
    }
    let mut s = core.settings();
    s.active_provider = Some(id.to_string());
    core.save_settings(s)?;
    Ok(())
}

pub async fn client_for(core: &Arc<Core>, id: &str) -> Result<AiClient> {
    let id_owned = id.to_string();
    let config = core
        .db
        .call(move |c| config::get_provider(c, &id_owned))
        .await?
        .ok_or_else(|| anyhow!("AI provider \"{id}\" not found."))?;
    let core2 = core.clone();
    let key_name = provider_key(id);
    let api_key = tokio::task::spawn_blocking(move || core2.secrets.get(&key_name))
        .await?
        .context("cannot read the API key")?
        .filter(|k| !k.trim().is_empty());
    if api_key.is_none() && !config.key_optional {
        return Err(anyhow!("No API key is set for {}. Add one in Settings → AI providers.", config.name));
    }
    Ok(AiClient { config: with_key_flag(core, config), api_key, http: core.http.clone() })
}

/// The two kinds of AI work a provider can be chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    /// Quick triage of items and of citation graph papers: many small calls.
    Triage,
    /// Everything else: deep analysis, questions, briefings, topic drafts.
    Deep,
}

/// The client for a kind of work, or an error explaining what to set up. Triage runs on
/// `Settings.triage_provider` when one is chosen, everything else on the active provider.
pub async fn client(core: &Arc<Core>, job: Job) -> Result<AiClient> {
    let s = core.settings();
    let own = match job {
        Job::Triage => s.triage_provider.filter(|id| !id.trim().is_empty()),
        Job::Deep => None,
    };
    let id = own
        .or(s.active_provider)
        .ok_or_else(|| anyhow!("No AI provider is selected. Choose one in Settings → AI providers."))?;
    client_for(core, &id).await
}

/// The client for the active provider, or an error explaining what to set up.
pub async fn active_client(core: &Arc<Core>) -> Result<AiClient> {
    client(core, Job::Deep).await
}

/// What Anthropic charges for cached input, as a share of the input price: reading from the
/// cache, and writing to it (the 5-minute cache Scout asks for).
const CACHE_READ_PRICE: f64 = 0.1;
const CACHE_WRITE_PRICE: f64 = 1.25;
/// What Anthropic charges for one web search, in USD ($10 per 1,000), on top of the tokens.
const WEB_SEARCH_PRICE: f64 = 0.01;

/// Spend since the start of the month, read again and passed on to the status bar.
pub async fn month_cost(core: &Arc<Core>) -> f64 {
    let month = core.db.call(|c| usage::month_cost(c)).await.unwrap_or(0.0);
    core.status.set_month_cost(month);
    month
}

/// Whether scans may still do AI work on their own: not once the monthly budget is used up,
/// when the reader asked for that.
pub async fn scans_may_spend(core: &Arc<Core>) -> Result<()> {
    let s = core.settings();
    let month = month_cost(core).await;
    if s.budget_stops_scans && s.monthly_budget_usd > 0.0 && month >= s.monthly_budget_usd {
        return Err(anyhow!(
            "this month's AI budget of ${:.2} is used up (${month:.2} spent). Raise it in Settings → Usage, or run the items yourself.",
            s.monthly_budget_usd
        ));
    }
    Ok(())
}

/// USD cost of a call. The tier is picked by matching the model name, else by `deep`.
pub fn cost(p: &ProviderConfig, usage: &Usage, deep: bool) -> f64 {
    let use_deep = if !usage.model.is_empty() && usage.model == p.triage_model {
        false
    } else if !usage.model.is_empty() && usage.model == p.deep_model {
        true
    } else {
        deep
    };
    let (pin, pout) =
        if use_deep { (p.deep_price_in, p.deep_price_out) } else { (p.triage_price_in, p.triage_price_out) };
    let (read, write) = (usage.cache_read_tokens, usage.cache_write_tokens);
    let plain = usage.input_tokens.saturating_sub(read + write);
    let input = plain as f64 + read as f64 * CACHE_READ_PRICE + write as f64 * CACHE_WRITE_PRICE;
    let c =
        (input * pin + usage.output_tokens as f64 * pout) / 1_000_000.0 + usage.web_searches as f64 * WEB_SEARCH_PRICE;
    if c.is_finite() && c > 0.0 {
        c
    } else {
        0.0
    }
}

/// Records a call. `kind`: "triage" | "graph" | "analyze" | "ask" | "briefing" | "generate" | "suggest".
/// The first two run on the provider's triage model.
pub async fn record_usage(
    core: &Arc<Core>,
    topic_id: Option<TopicId>,
    p: &ProviderConfig,
    kind: &'static str,
    u: &Usage,
) {
    if u.input_tokens == 0 && u.output_tokens == 0 && u.web_searches == 0 {
        return;
    }
    let quick = matches!(kind, "triage" | "graph");
    let cost = cost(p, u, !quick);
    let provider = if u.provider.is_empty() { p.name.clone() } else { u.provider.clone() };
    let model = if u.model.is_empty() {
        if quick {
            p.triage_model.clone()
        } else {
            p.deep_model.clone()
        }
    } else {
        u.model.clone()
    };
    let (input_tokens, output_tokens) = (u.input_tokens, u.output_tokens);
    let res = core
        .db
        .call(move |c| {
            usage::record(
                c,
                &usage::UsageRecord {
                    ts: now(),
                    topic_id,
                    provider: &provider,
                    model: &model,
                    kind,
                    input_tokens,
                    output_tokens,
                    cost,
                },
            )?;
            usage::month_cost(c)
        })
        .await;
    match res {
        Ok(month) => {
            core.status.set_month_cost(month);
            let s = core.settings();
            let budget = s.monthly_budget_usd;
            if budget > 0.0 && month >= budget && month - cost < budget {
                let msg = format!("AI spend this month (${month:.2}) reached your budget of ${budget:.2}.");
                let then = if s.budget_stops_scans {
                    " Scans stop scoring and analyzing on their own until next month."
                } else {
                    ""
                };
                core.sink.desktop_notify("Scout: AI budget reached", &format!("{msg}{then}"));
                core.warn(topic_id, format!("{msg}{then}"));
            }
        }
        Err(e) => core.warn(topic_id, format!("cannot record AI usage: {e:#}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_uses_matching_tier() {
        let p = ProviderConfig {
            triage_model: "small".into(),
            deep_model: "big".into(),
            triage_price_in: 1.0,
            triage_price_out: 5.0,
            deep_price_in: 3.0,
            deep_price_out: 15.0,
            ..Default::default()
        };
        let u =
            |m: &str| Usage { model: m.into(), input_tokens: 1_000_000, output_tokens: 100_000, ..Default::default() };
        assert!((cost(&p, &u("small"), true) - 1.5).abs() < 1e-9);
        assert!((cost(&p, &u("big"), false) - 4.5).abs() < 1e-9);
        assert!((cost(&p, &u("other"), true) - 4.5).abs() < 1e-9);
        // Cached input: reads at a tenth of the price, writes at a quarter more.
        let cached = Usage { cache_read_tokens: 800_000, cache_write_tokens: 100_000, ..u("big") };
        let input = 100_000.0 + 800_000.0 * 0.1 + 100_000.0 * 1.25;
        assert!((cost(&p, &cached, true) - (input * 3.0 + 100_000.0 * 15.0) / 1e6).abs() < 1e-9);
        assert_eq!(slug("My Ollama (local)"), "my-ollama-local");
    }
}

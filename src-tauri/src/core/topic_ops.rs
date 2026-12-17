//! Topic operations shared by the Tauri commands and the CLI.

use std::sync::Arc;

use anyhow::{anyhow, Result};

use super::app::{now, Core};
use super::db::{config, items, topics};
use super::{export, providers, scheduler};
use crate::models::{Topic, TopicId, TopicSuggestion};

/// Reactions needed before suggesting changes to a topic.
pub const MIN_FEEDBACK_FOR_SUGGESTIONS: usize = 5;
/// Most recent liked and disliked items (each) the suggestion is based on.
const SUGGEST_FEEDBACK_EXAMPLES: usize = 20;
use crate::{ai, sources};

fn dedupe_trimmed(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for s in list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(s)) {
            out.push(s.to_string());
        }
    }
    out
}

/// Cleans user input and gives new sources an id.
pub fn normalize(mut t: Topic) -> Result<Topic> {
    t.name = t.name.trim().to_string();
    if t.name.is_empty() {
        return Err(anyhow!("Give the topic a name."));
    }
    t.keywords = dedupe_trimmed(&t.keywords);
    t.excluded_keywords = dedupe_trimmed(&t.excluded_keywords);
    t.scan_interval_minutes = t.scan_interval_minutes.clamp(crate::models::MIN_SCAN_INTERVAL_MINUTES, 60 * 24 * 30);
    t.lookback_days = t.lookback_days.clamp(1, 3650);
    t.max_results_per_source = t.max_results_per_source.clamp(1, 1000);
    t.automation.analyze_min_value = t.automation.analyze_min_value.min(100);
    t.automation.download_min_relevance = t.automation.download_min_relevance.min(100);
    t.notify.min_value = t.notify.min_value.min(100);
    t.notify.max_risk = t.notify.max_risk.min(100);
    t.notify.digest_hour = t.notify.digest_hour.min(23);
    t.notify.digest_weekday = t.notify.digest_weekday.min(6);
    if t.color.trim().is_empty() {
        t.color = Topic::default().color;
    }
    for s in &mut t.sources {
        if s.id.trim().is_empty() {
            s.id = uuid::Uuid::new_v4().to_string();
        }
        if s.params.is_null() {
            s.params = serde_json::json!({});
        }
    }
    Ok(t)
}

pub async fn save(core: &Arc<Core>, topic: Topic) -> Result<Topic> {
    let t = normalize(topic)?;
    let is_new = t.id == 0;
    let saved =
        core.db.call(move |c| if t.id == 0 { topics::insert(c, &t, now()) } else { topics::update(c, &t) }).await?;
    if is_new {
        core.info(Some(saved.id), format!("Topic created: {}", saved.name));
    }
    scheduler::refresh_next(core).await;
    core.scheduler.wake();
    Ok(saved)
}

pub async fn delete(core: &Arc<Core>, id: TopicId) -> Result<()> {
    core.db.call(move |c| topics::delete(c, id)).await?;
    scheduler::refresh_next(core).await;
    core.sink.items_changed(None);
    core.info(None, "Topic deleted.");
    Ok(())
}

/// Defaults for the topic editor: desktop notifications on when such a channel exists.
pub async fn template(core: &Arc<Core>) -> Result<Topic> {
    let channels = core.db.call(|c| config::list_channels(c)).await?;
    let mut t = Topic::default();
    t.notify.channel_ids = channels.iter().filter(|c| c.enabled && c.kind == "desktop").map(|c| c.id.clone()).collect();
    Ok(t)
}

pub async fn generate(core: &Arc<Core>, description: &str) -> Result<Topic> {
    let description = description.trim();
    if description.is_empty() {
        return Err(anyhow!("Describe the topic in a sentence first."));
    }
    let client = providers::active_client(core).await?;
    // Following a paper or author needs real OpenAlex ids, which a model cannot know.
    let registry: Vec<_> =
        sources::registry().into_iter().filter(|s| !sources::FOLLOW_KINDS.contains(&s.kind.as_str())).collect();
    let (draft, usage) = ai::generate_topic(&client, description, &registry).await?;
    providers::record_usage(core, None, &client.config, "generate", &usage).await;
    let base = template(core).await?;
    let mut t = draft;
    t.id = 0;
    t.created_at = 0;
    t.last_scan = None;
    if t.notify.channel_ids.is_empty() {
        t.notify.channel_ids = base.notify.channel_ids;
    }
    if t.name.trim().is_empty() {
        t.name = description.chars().take(60).collect();
    }
    if t.description.trim().is_empty() {
        t.description = description.to_string();
    }
    // Drop sources of kinds this build does not know.
    t.sources.retain(|s| registry.iter().any(|r| r.kind == s.kind));
    for s in &mut t.sources {
        if s.id.trim().is_empty() {
            s.id = uuid::Uuid::new_v4().to_string();
        }
    }
    Ok(t)
}

/// Asks the AI for a better profile and keywords from the topic's liked and disliked items.
/// `topic` is the editor's current draft of a saved topic; nothing is saved here.
pub async fn suggest(core: &Arc<Core>, topic: Topic) -> Result<TopicSuggestion> {
    if topic.id == 0 {
        return Err(anyhow!("Save the topic and rate some of its items first."));
    }
    let tid = topic.id;
    let feedback = core.db.call(move |c| items::feedback_examples(c, tid, SUGGEST_FEEDBACK_EXAMPLES)).await?;
    if feedback.len() < MIN_FEEDBACK_FOR_SUGGESTIONS {
        return Err(anyhow!(
            "Rate at least {MIN_FEEDBACK_FOR_SUGGESTIONS} items of this topic (thumbs up or down) first; {} so far.",
            feedback.len()
        ));
    }
    let client = providers::active_client(core).await?;
    let (suggestion, usage) = ai::suggest_topic(&client, &topic, &feedback).await?;
    providers::record_usage(core, Some(tid), &client.config, "suggest", &usage).await;
    Ok(suggestion)
}

pub async fn export(core: &Arc<Core>, id: TopicId) -> Result<String> {
    let t = core.db.call(move |c| topics::require(c, id)).await?;
    export::topic_to_json(&t)
}

pub async fn import(core: &Arc<Core>, json: &str) -> Result<Topic> {
    let t = export::topic_from_json(json)?;
    save(core, t).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SourceConfig;

    #[test]
    fn normalize_fills_ids_and_cleans() {
        let t = Topic {
            name: "  CPUs ".into(),
            keywords: vec![" risc-v ".into(), "RISC-V".into(), "".into()],
            scan_interval_minutes: 0,
            sources: vec![SourceConfig { kind: "rss".into(), ..Default::default() }],
            ..Default::default()
        };
        let n = normalize(t).unwrap();
        assert_eq!(n.name, "CPUs");
        assert_eq!(n.keywords, vec!["risc-v".to_string()]);
        assert_eq!(n.scan_interval_minutes, crate::models::MIN_SCAN_INTERVAL_MINUTES);
        assert!(!n.sources[0].id.is_empty());
        assert!(normalize(Topic::default()).is_err());
    }
}

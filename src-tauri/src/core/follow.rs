//! Following a paper's citations or an author's new work: resolving them on OpenAlex and
//! adding the matching source to a topic.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};

use super::app::Core;
use super::db::{items, topics};
use super::topic_ops;
use crate::models::{FollowAuthor, FollowResult, FollowTargets, ItemId, Topic, TopicId};
use crate::sources::{self, FetchCtx, FOLLOW_KINDS};

const LOOKUP_TIMEOUT: Duration = Duration::from_secs(30);

/// A context for one-off OpenAlex lookups.
pub(super) async fn lookup_ctx(core: &Arc<Core>) -> FetchCtx {
    let settings = core.settings();
    FetchCtx {
        http: core.http.clone(),
        since: chrono::Local::now().date_naive(),
        max_results: 10,
        keywords: vec![],
        contact_email: Some(settings.contact_email).filter(|e| !e.is_empty()),
        api_keys: super::source_keys::load(core).await,
        log: core.log_fn(None),
    }
}

/// Gives up on a lookup after [`LOOKUP_TIMEOUT`].
pub(super) async fn timed<T>(work: impl std::future::Future<Output = Result<T>>) -> Result<T> {
    tokio::time::timeout(LOOKUP_TIMEOUT, work)
        .await
        .map_err(|_| anyhow!("OpenAlex did not answer within {} s.", LOOKUP_TIMEOUT.as_secs()))?
}

/// Marks the paper and authors the topic already follows.
pub fn mark_following(topic: &Topic, targets: &mut FollowTargets) {
    let followed = |kind: &str, id: &str| {
        let key = sources::followed_key(kind, &serde_json::json!({ "workId": id, "authorId": id }));
        key.is_some() && topic.sources.iter().any(|s| s.kind == kind && sources::followed_key(kind, &s.params) == key)
    };
    if let Some(p) = &mut targets.paper {
        p.following = followed("citations", &p.id);
    }
    for a in &mut targets.authors {
        a.following = followed("author", &a.id) || a.orcid.as_deref().is_some_and(|o| followed("author", o));
    }
}

/// The paper of an item and its authors on OpenAlex, marked when its topic follows them.
pub async fn item_targets(core: &Arc<Core>, item_id: ItemId) -> Result<FollowTargets> {
    let item = core.db.call(move |c| items::require(c, item_id)).await?;
    let tid = item.topic_id;
    let topic = core.db.call(move |c| topics::require(c, tid)).await?;
    let urls: Vec<&str> = [Some(item.url.as_str()), item.pdf_url.as_deref()].into_iter().flatten().collect();
    let work = sources::item_work_ref(&item.external_id, &urls, &item.title)
        .ok_or_else(|| anyhow!("This item has no DOI, arXiv id or title to look up."))?;
    let ctx = lookup_ctx(core).await;
    let mut targets = timed(sources::resolve_paper(&ctx, &work)).await?;
    mark_following(&topic, &mut targets);
    Ok(targets)
}

/// Looks up a pasted DOI, arXiv id, OpenAlex id or URL, or a title.
pub async fn resolve_paper(core: &Arc<Core>, input: &str) -> Result<FollowTargets> {
    let work = sources::parse_work_ref(input)
        .ok_or_else(|| anyhow!("Enter a DOI, arXiv id, OpenAlex id or the paper's title."))?;
    let ctx = lookup_ctx(core).await;
    timed(sources::resolve_paper(&ctx, &work)).await
}

pub async fn search_authors(core: &Arc<Core>, query: &str) -> Result<Vec<FollowAuthor>> {
    let ctx = lookup_ctx(core).await;
    timed(sources::search_authors(&ctx, query)).await
}

/// Adds a source following `id` to the topic unless one already does. Returns whether it
/// was added.
pub fn add_follow(topic: &mut Topic, kind: &str, id: &str, name: &str) -> Result<bool> {
    if !FOLLOW_KINDS.contains(&kind) {
        return Err(anyhow!("\"{kind}\" is not a follow source."));
    }
    let source = sources::follow_source(kind, id, name)?;
    let key = sources::followed_key(kind, &source.params);
    if topic.sources.iter().any(|s| s.kind == kind && sources::followed_key(kind, &s.params) == key) {
        return Ok(false);
    }
    topic.sources.push(source);
    Ok(true)
}

/// Follows a paper's citations or an author's new work in a topic and saves the topic, so
/// the new source is scanned on the topic's schedule.
pub async fn follow(core: &Arc<Core>, topic_id: TopicId, kind: &str, id: &str, name: &str) -> Result<FollowResult> {
    let mut topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    if !add_follow(&mut topic, kind, id, name)? {
        return Ok(FollowResult { topic, added: false });
    }
    let saved = topic_ops::save(core, topic).await?;
    let label = saved.sources.last().map(|s| s.label.clone()).unwrap_or_default();
    core.info(Some(topic_id), format!("Source added: {label}"));
    Ok(FollowResult { topic: saved, added: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FollowPaper, SourceConfig};

    #[test]
    fn follows_each_paper_and_author_once() {
        let mut t = Topic::default();
        assert!(add_follow(&mut t, "citations", "W2741809807", "Attention is all you need").unwrap());
        assert!(!add_follow(&mut t, "citations", "https://openalex.org/w2741809807", "Other name").unwrap());
        assert!(add_follow(&mut t, "citations", "arXiv:1706.03762", "Attention").unwrap());
        assert!(!add_follow(&mut t, "citations", "10.48550/arXiv.1706.03762", "Attention").unwrap());
        assert!(add_follow(&mut t, "author", "A5023888391", "Ashish Vaswani").unwrap());
        assert!(!add_follow(&mut t, "author", "a5023888391", "A. Vaswani").unwrap());
        assert_eq!(t.sources.len(), 3);
        assert!(add_follow(&mut t, "arxiv", "W1", "x").is_err());
        assert!(add_follow(&mut t, "author", "Ashish Vaswani", "x").is_err());
        assert_eq!(t.sources.len(), 3);
    }

    #[test]
    fn marks_what_the_topic_follows() {
        let t = Topic {
            sources: vec![
                SourceConfig {
                    kind: "citations".into(),
                    params: serde_json::json!({"workId": "w1"}),
                    ..Default::default()
                },
                SourceConfig {
                    kind: "author".into(),
                    params: serde_json::json!({"authorId": "0000-0002-1825-0097"}),
                    ..Default::default()
                },
                // The same id in a source of another kind does not count.
                SourceConfig {
                    kind: "openalex".into(),
                    params: serde_json::json!({"workId": "A2"}),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let author = |id: &str, orcid: Option<&str>| FollowAuthor {
            id: id.into(),
            orcid: orcid.map(str::to_string),
            ..Default::default()
        };
        let mut targets = FollowTargets {
            paper: Some(FollowPaper { id: "W1".into(), ..Default::default() }),
            authors: vec![author("A1", Some("0000-0002-1825-0097")), author("A2", None)],
        };
        mark_following(&t, &mut targets);
        assert!(targets.paper.unwrap().following);
        assert!(targets.authors[0].following);
        assert!(!targets.authors[1].following);
    }
}

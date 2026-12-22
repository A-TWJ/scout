//! "Find a paper": looking papers up on OpenAlex on demand and adding one to a topic.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, bail, Result};
use once_cell::sync::Lazy;
use regex::Regex;

use super::app::{now, Core};
use super::db::{items, topics};
use super::follow::{lookup_ctx, timed};
use super::jobs::{self, JobKind};
use crate::models::{ItemId, Paper, TopicId};
use crate::sources::{self, util, WorkRecord, WorkRef};

/// Results shown for a search by title words.
pub const SEARCH_RESULTS: usize = 10;
/// Source label of papers added from a search.
const FOUND_LABEL: &str = "Found by search";

static DOI_IN_URL_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"10\.\d{4,9}/[^\s?#]+").expect("valid regex"));

pub fn paper_of(w: WorkRecord) -> Paper {
    Paper {
        item: w.item,
        openalex_id: Some(w.openalex_id).filter(|id| !id.is_empty()),
        year: w.year,
        cited_by_count: w.cited_by_count,
        referenced_works: w.referenced_works,
        keywords: w.keywords,
        in_inbox: vec![],
    }
}

/// What to look up for the user's input: an id, or title words to search. A link to a
/// publisher's page counts when it carries the DOI (".../doi/10.1145/...").
fn query_ref(input: &str) -> Result<WorkRef> {
    let work = sources::parse_work_ref(input)
        .ok_or_else(|| anyhow!("Enter a DOI, arXiv id, link or words from the title."))?;
    match work {
        WorkRef::Title(t) if t.starts_with("http://") || t.starts_with("https://") => {
            match DOI_IN_URL_RE.find(&t).and_then(|m| util::normalize_doi(m.as_str())) {
                Some(doi) => Ok(WorkRef::Doi(doi)),
                None => bail!("This link names no DOI or arXiv id. Search by the paper's title instead."),
            }
        }
        w => Ok(w),
    }
}

/// Papers matching a DOI, arXiv id, OpenAlex id or link (at most one), or title words
/// (the most relevant ones), each marked with the items it already is.
pub async fn search(core: &Arc<Core>, query: &str) -> Result<Vec<Paper>> {
    let work = query_ref(query)?;
    let ctx = lookup_ctx(core).await;
    let found = match &work {
        WorkRef::Title(words) => timed(sources::search_works(&ctx, words, SEARCH_RESULTS)).await?,
        id => timed(sources::lookup_work(&ctx, id)).await?.into_iter().collect(),
    };
    let mut papers: Vec<Paper> = found.into_iter().map(paper_of).collect();
    let ids: Vec<String> = papers.iter().map(|p| p.item.external_id.clone()).collect();
    let stored = core.db.call(move |c| items::find_by_external_ids(c, &ids, None)).await?;
    for p in &mut papers {
        p.in_inbox = stored.iter().filter(|(ext, _)| *ext == p.item.external_id).map(|(_, r)| r.clone()).collect();
    }
    Ok(papers)
}

/// Adds a paper to a topic as a new item, triaged when the topic triages new items
/// automatically. Returns the item, or the existing one when the topic already has it.
/// `local_path` is a PDF on the user's computer to keep as the item's document.
pub async fn add_to_topic(
    core: &Arc<Core>,
    topic_id: TopicId,
    paper: Paper,
    local_path: Option<PathBuf>,
) -> Result<ItemId> {
    if local_path.is_some() {
        bail!("Adding a PDF from your computer is not supported yet.");
    }
    let topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    let mut item = paper.item;
    item.title = util::clean_text(&item.title);
    if item.title.is_empty() || item.external_id.trim().is_empty() {
        bail!("This paper has no title or id to add.");
    }
    if item.source_kind.is_empty() || item.source_kind == "openalex" {
        item.source_kind = "openalex".into();
        item.source_label = FOUND_LABEL.into();
    }
    let title = util::truncate_chars(&item.title, 80);
    let (id, added) = core
        .db
        .call(move |c| {
            let ins = items::insert_new(c, topic_id, std::slice::from_ref(&item), now())?;
            match ins.new.first() {
                Some(id) => Ok((Some(*id), true)),
                None => Ok((items::primary_of(c, topic_id, &item)?, false)),
            }
        })
        .await?;
    let id = id.ok_or_else(|| anyhow!("Scout could not add this paper to {}.", topic.name))?;
    if added {
        core.info(Some(topic_id), format!("Added “{title}” from a search."));
        // Without a usable AI provider the item waits for a manual triage, like after a scan.
        if topic.automation.auto_triage {
            let _ = jobs::enqueue(core, JobKind::Triage, vec![id]).await;
        }
        core.sink.items_changed(Some(topic_id));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_to_look_up() {
        let doi = |s: &str| WorkRef::Doi(s.into());
        assert_eq!(
            query_ref("https://dl.acm.org/doi/10.1145/3292500.3330701").unwrap(),
            doi("10.1145/3292500.3330701")
        );
        assert_eq!(
            query_ref("https://onlinelibrary.wiley.com/doi/full/10.1002/ABC.123?af=R").unwrap(),
            doi("10.1002/abc.123")
        );
        assert_eq!(query_ref("arXiv:1706.03762").unwrap(), doi("10.48550/arxiv.1706.03762"));
        assert_eq!(query_ref(" sparse attention ").unwrap(), WorkRef::Title("sparse attention".into()));
        assert!(query_ref("https://example.org/blog/post").is_err());
        assert!(query_ref("  ").is_err());
    }

    #[test]
    fn maps_a_work_record() {
        let p = paper_of(WorkRecord { openalex_id: "W1".into(), cited_by_count: 3, ..Default::default() });
        assert_eq!((p.openalex_id.as_deref(), p.cited_by_count), (Some("W1"), 3));
        assert_eq!(paper_of(WorkRecord::default()).openalex_id, None);
    }

    #[test]
    fn papers_are_flat_camel_case_json() {
        let mut p = paper_of(WorkRecord { openalex_id: "W1".into(), cited_by_count: 3, ..Default::default() });
        p.item.abstract_text = "Abs".into();
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(
            (v["abstract"].as_str(), v["citedByCount"].as_u64(), v["openalexId"].as_str()),
            (Some("Abs"), Some(3), Some("W1"))
        );
        let back: Paper =
            serde_json::from_value(serde_json::json!({"externalId": "doi:10.1/x", "title": "T", "inInbox": []}))
                .unwrap();
        assert_eq!((back.item.external_id.as_str(), back.cited_by_count), ("doi:10.1/x", 0));
    }
}

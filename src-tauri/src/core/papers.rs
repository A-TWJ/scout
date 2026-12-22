//! "Find a paper": looking papers up on OpenAlex on demand, reading a PDF from the user's
//! computer, and adding a paper to a topic.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, bail, Context, Result};
use sha2::{Digest, Sha256};

use super::app::{now, Core};
use super::db::{items, papers as paper_cache, topics};
use super::dispatch;
use super::follow::{lookup_ctx, timed};
use super::jobs::{self, JobKind};
use super::paths::sanitize;
use super::pdf_meta;
use crate::ai;
use crate::models::{ItemId, LocalPaper, NewItem, Paper, PaperRef, TopicId};
use crate::sources::{self, util, WorkRecord, WorkRef};

/// Results shown for a search by title words, per page.
pub const SEARCH_RESULTS: usize = 10;
/// Ids looked up when several are pasted together.
const MAX_IDS: usize = 10;
/// Source label of papers added from a search.
const FOUND_LABEL: &str = "Found by search";
/// Source kind and label of papers read from the user's PDFs ("openalex" kind when found there).
const LOCAL_KIND: &str = "local";
const LOCAL_LABEL: &str = "Your files";
/// Title search results compared with a PDF's title.
const TITLE_MATCHES: usize = 5;
/// Share of title words two titles must have in common to name the same paper.
const SAME_TITLE: f64 = 0.9;

pub fn paper_of(w: WorkRecord) -> Paper {
    Paper {
        item: w.item,
        openalex_id: Some(w.openalex_id).filter(|id| !id.is_empty()),
        year: w.year,
        cited_by_count: w.cited_by_count,
        referenced_works: w.referenced_works,
        keywords: w.keywords,
        in_inbox: vec![],
        local: None,
    }
}

/// What to look up for the user's input: an id, or title words to search. A link to a
/// publisher's page counts when it carries the DOI (".../doi/10.1145/...").
fn query_ref(input: &str) -> Result<WorkRef> {
    let work = sources::parse_work_ref(input)
        .ok_or_else(|| anyhow!("Enter a DOI, arXiv id, link or words from the title."))?;
    match work {
        WorkRef::Title(t) if t.starts_with("http://") || t.starts_with("https://") => match sources::doi_in_link(&t) {
            Some(doi) => Ok(WorkRef::Doi(doi)),
            None => bail!("This link names no DOI or arXiv id. Search by the paper's title instead."),
        },
        w => Ok(w),
    }
}

/// Several ids or links pasted together (separated by spaces, commas, semicolons or lines):
/// each one read on its own. None when any part is not an id, as in a title.
fn many_refs(input: &str) -> Option<Vec<WorkRef>> {
    let words = input.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')).filter(|p| !p.is_empty());
    // "doi: 10.1/x" and "PMID 123" are one id each.
    let mut parts: Vec<String> = vec![];
    let mut label: Option<&str> = None;
    for word in words {
        let lower = word.to_ascii_lowercase();
        if matches!(lower.as_str(), "doi:" | "arxiv:" | "pmid:" | "pubmed:" | "openalex:" | "pmid") && label.is_none() {
            label = Some(word);
        } else {
            let sep = if label.is_some_and(|l| !l.ends_with(':')) { ":" } else { "" };
            parts.push(format!("{}{sep}{word}", label.take().unwrap_or_default()));
        }
    }
    if parts.len() < 2 || label.is_some() {
        return None;
    }
    let refs: Option<Vec<WorkRef>> =
        parts.iter().map(|p| query_ref(p).ok().filter(|w| !matches!(w, WorkRef::Title(_)))).collect();
    refs.map(|mut refs| {
        refs.dedup();
        refs.truncate(MAX_IDS);
        refs
    })
}

/// Papers matching a DOI, arXiv id, PubMed id, OpenAlex id or link (one each, when several are
/// given), or title words (the most relevant ones, `page` by `page` from 1), each marked with
/// the items it already is.
pub async fn search(core: &Arc<Core>, query: &str, page: u32) -> Result<Vec<Paper>> {
    let ctx = lookup_ctx(core).await;
    let found = match many_refs(query) {
        Some(_) if page > 1 => vec![],
        Some(refs) => {
            let mut found: Vec<WorkRecord> = vec![];
            for work in &refs {
                let hit = timed(sources::lookup_work(&ctx, work)).await?;
                if let Some(w) = hit.filter(|w| !found.iter().any(|f| f.item.external_id == w.item.external_id)) {
                    found.push(w);
                }
            }
            found
        }
        None => match &query_ref(query)? {
            WorkRef::Title(words) => timed(sources::search_works(&ctx, words, SEARCH_RESULTS, page.max(1))).await?,
            _ if page > 1 => vec![],
            id => timed(sources::lookup_work(&ctx, id)).await?.into_iter().collect(),
        },
    };
    let mut papers: Vec<Paper> = found.into_iter().map(paper_of).collect();
    mark_in_inbox(core, &mut papers).await?;
    Ok(papers)
}

/// The ids a paper may be stored under: its own, and the DOI or arXiv id of its link.
pub(super) fn stored_ids(p: &Paper) -> Vec<String> {
    let mut ids = vec![p.item.external_id.clone()];
    ids.extend(sources::known_id_from_url(&p.item.url).filter(|id| *id != p.item.external_id));
    ids
}

/// Fills in the items each paper already is.
pub(super) async fn mark_in_inbox(core: &Arc<Core>, papers: &mut [Paper]) -> Result<()> {
    let ids: Vec<String> = papers.iter().flat_map(stored_ids).collect();
    let stored = core.db.call(move |c| items::find_by_external_ids(c, &ids, None)).await?;
    for p in papers {
        let ids = stored_ids(p);
        p.in_inbox = vec![];
        for (_, r) in stored.iter().filter(|(ext, _)| ids.contains(ext)) {
            if !p.in_inbox.iter().any(|x| x.topic_id == r.topic_id) {
                p.in_inbox.push(r.clone());
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ local PDFs

/// The bytes of a PDF on the user's computer, checked to be one and not too large.
pub(super) async fn read_pdf(path: &Path) -> Result<Vec<u8>> {
    let meta = tokio::fs::metadata(path).await.with_context(|| format!("Scout can't open {}", path.display()))?;
    if !meta.is_file() {
        bail!("{} is not a file.", path.display());
    }
    if meta.len() > sources::MAX_DOC_BYTES as u64 {
        bail!("This PDF is larger than {} MB.", sources::MAX_DOC_BYTES / (1024 * 1024));
    }
    let bytes = tokio::fs::read(path).await.with_context(|| format!("Scout can't read {}", path.display()))?;
    if !ai::is_pdf(&bytes) {
        bail!("This file is not a PDF.");
    }
    Ok(bytes)
}

/// "file:" and the first 16 hex digits of the file's SHA-256, so the same PDF read twice
/// is the same paper.
pub(super) fn file_id(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    format!("file:{}", hash.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}

/// The paper as the PDF itself describes it, without looking it up online. Without a
/// readable title the file name stands in. It is never searched for on OpenAlex or used to draft
/// a topic, but it is the title when the paper is triaged (in a graph or after it is added).
fn local_paper(path: &Path, id: String, text: &str) -> Paper {
    let meta = pdf_meta::parse(text);
    let stem = path.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ")).unwrap_or_default();
    let pdf_title = util::clean_text(&meta.title);
    let title = if pdf_title.is_empty() { stem.trim().to_string() } else { pdf_title.clone() };
    // The link carries the identifier, so the item groups with copies from arXiv or a journal.
    let url = match (&meta.arxiv_id, &meta.doi) {
        (Some(a), _) => format!("https://arxiv.org/abs/{a}"),
        (None, Some(d)) => format!("https://doi.org/{d}"),
        _ => String::new(),
    };
    Paper {
        item: NewItem {
            external_id: id.clone(),
            source_kind: LOCAL_KIND.into(),
            source_label: LOCAL_LABEL.into(),
            title,
            abstract_text: util::plain_text(&meta.abstract_text),
            url,
            ..Default::default()
        },
        year: meta.year,
        local: Some(LocalPaper {
            path: path.to_string_lossy().into(),
            file_id: id,
            matched: false,
            pdf_title,
            lookup_error: None,
            no_text: text.trim().is_empty(),
            references: meta.references,
        }),
        ..Default::default()
    }
}

/// Reads a PDF from the user's computer: its identifiers, title, abstract and references. A
/// PDF without a text layer (a scan) is still a paper, known by its file name alone: a model
/// that reads PDFs can analyze it.
pub async fn read_local(path: &Path) -> Result<Paper> {
    let bytes = read_pdf(path).await?;
    let id = file_id(&bytes);
    let text = ai::pdf_text(bytes).await.unwrap_or_default();
    Ok(local_paper(path, id, &text))
}

/// Normalized words of a title, each once.
fn title_words(t: &str) -> Vec<String> {
    let mut words: Vec<String> =
        t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    words.sort();
    words.dedup();
    words
}

/// Whether two titles name the same paper: the same words, or nearly (Jaccard ≥ 0.9).
fn same_title(a: &str, b: &str) -> bool {
    let (a, b) = (title_words(a), title_words(b));
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    let shared = a.iter().filter(|w| b.contains(w)).count();
    shared as f64 / (a.len() + b.len() - shared) as f64 >= SAME_TITLE
}

/// Looks a paper read from a PDF up on OpenAlex: by the DOI or arXiv id it prints, else (or
/// when OpenAlex doesn't know that id) by the title it prints. A found paper takes OpenAlex's
/// metadata; otherwise it stays as the PDF says.
pub async fn resolve_local(core: &Arc<Core>, paper: Paper) -> Result<Paper> {
    let ctx = lookup_ctx(core).await;
    let id = sources::known_id_from_url(&paper.item.url).and_then(|id| sources::parse_work_ref(&id));
    let mut found = match id {
        Some(work) => timed(sources::lookup_work(&ctx, &work)).await?,
        None => None,
    };
    let title = paper.local.as_ref().map(|l| l.pdf_title.as_str()).unwrap_or_default();
    if found.is_none() && title_words(title).len() >= 3 {
        let hits = timed(sources::search_works(&ctx, title, TITLE_MATCHES, 1)).await?;
        found = hits.into_iter().find(|w| same_title(&w.item.title, title));
    }
    let Some(work) = found else { return Ok(paper) };
    let mut resolved = paper_of(work);
    if resolved.item.abstract_text.is_empty() {
        resolved.item.abstract_text = paper.item.abstract_text;
    }
    resolved.year = resolved.year.or(paper.year);
    resolved.local = paper.local.map(|l| LocalPaper { matched: true, ..l });
    Ok(resolved)
}

/// Reads a PDF and, when `online`, looks it up on OpenAlex; marks where it already is.
/// When OpenAlex can't be reached the paper is described by the PDF alone, with the error.
pub async fn open_local(core: &Arc<Core>, path: &Path, online: bool) -> Result<Paper> {
    let paper = read_local(path).await?;
    let mut paper = if online {
        match resolve_local(core, paper.clone()).await {
            Ok(p) => p,
            Err(e) => {
                core.warn(None, format!("Couldn't look “{}” up on OpenAlex: {e:#}", paper.item.title));
                let mut paper = paper;
                if let Some(l) = &mut paper.local {
                    l.lookup_error = Some(format!("{e:#}"));
                }
                paper
            }
        }
    } else {
        paper
    };
    mark_in_inbox(core, std::slice::from_mut(&mut paper)).await?;
    Ok(paper)
}

/// The paper an item, a typed reference, a PDF or a found paper names, and why OpenAlex could
/// not be asked about it, if it couldn't. An item or PDF OpenAlex does not know (or can't be
/// asked about) stays as it is; a typed reference must be found. Callers that need OpenAlex's
/// answer (citation graphs) treat the returned error as their own.
pub async fn resolve(core: &Arc<Core>, source: PaperRef) -> Result<(Paper, Option<String>)> {
    match source {
        PaperRef::Paper { paper } => {
            // A PDF read earlier whose lookup failed: ask OpenAlex again, it may know it by now.
            match paper.local.as_ref().filter(|l| l.lookup_error.is_some() && !l.path.is_empty()) {
                Some(l) => {
                    let paper = open_local(core, Path::new(&l.path), true).await?;
                    let error = paper.local.as_ref().and_then(|l| l.lookup_error.clone());
                    Ok((paper, error))
                }
                None => Ok((*paper, None)),
            }
        }
        PaperRef::File { path } => {
            let paper = open_local(core, Path::new(&path), true).await?;
            let error = paper.local.as_ref().and_then(|l| l.lookup_error.clone());
            Ok((paper, error))
        }
        PaperRef::Ref { input } => {
            let work = query_ref(&input)?;
            let ctx = lookup_ctx(core).await;
            let found = timed(sources::lookup_work(&ctx, &work)).await?;
            let paper =
                found.map(paper_of).ok_or_else(|| anyhow!("OpenAlex has no paper matching “{}”.", input.trim()))?;
            Ok((paper, None))
        }
        PaperRef::Item { id } => {
            let item = core.db.call(move |c| items::require(c, id)).await?;
            // A PDF saved as it was, unknown to OpenAlex then: read its copy again (for its
            // references) and ask OpenAlex once more.
            let copy = item.doc_path.as_deref().map(Path::new).filter(|p| p.is_file());
            if let (true, Some(copy)) = (item.external_id.starts_with("file:"), copy) {
                let paper = open_local(core, copy, true).await?;
                let error = paper.local.as_ref().and_then(|l| l.lookup_error.clone());
                return Ok((paper, error));
            }
            let urls: Vec<&str> = [Some(item.url.as_str()), item.pdf_url.as_deref()].into_iter().flatten().collect();
            let mut error = None;
            let found = match sources::item_work_ref(&item.external_id, &urls, &item.title) {
                Some(work) => {
                    let ctx = lookup_ctx(core).await;
                    timed(sources::lookup_work(&ctx, &work)).await.unwrap_or_else(|e| {
                        core.warn(Some(item.topic_id), format!("Couldn't look “{}” up on OpenAlex: {e:#}", item.title));
                        error = Some(format!("{e:#}"));
                        None
                    })
                }
                None => None,
            };
            let mut paper = found.map(paper_of).unwrap_or_else(|| Paper {
                item: NewItem {
                    external_id: item.external_id.clone(),
                    source_kind: item.source_kind.clone(),
                    source_label: item.source_label.clone(),
                    title: item.title.clone(),
                    authors: item.authors.clone(),
                    venue: item.venue.clone(),
                    url: item.url.clone(),
                    pdf_url: item.pdf_url.clone(),
                    published: item.published.clone(),
                    ..Default::default()
                },
                ..Default::default()
            });
            if paper.item.abstract_text.is_empty() {
                paper.item.abstract_text = item.abstract_text;
            }
            paper.year = paper.year.or_else(|| item.published.as_deref().and_then(|p| p.get(..4)?.parse().ok()));
            Ok((paper, error))
        }
    }
}

/// Copies a PDF into the topic's documents folder as the item's document, unless the item
/// already has one and it is not to be replaced. The user's original is left alone.
async fn keep_document(core: &Arc<Core>, item_id: ItemId, bytes: Vec<u8>, replace: bool) -> Result<()> {
    let item = core.db.call(move |c| items::require(c, item_id)).await?;
    if !replace && item.doc_path.as_deref().is_some_and(|p| Path::new(p).is_file()) {
        return Ok(());
    }
    let topic_id = item.topic_id;
    let topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    let dir = core.topic_docs_dir(&topic);
    tokio::fs::create_dir_all(&dir).await.with_context(|| format!("cannot create the folder {}", dir.display()))?;
    let stem = sanitize(&item.external_id, 80);
    let dest = dir.join(format!("{stem}.pdf"));
    // Written aside and renamed, so a failed copy leaves no partial PDF behind.
    let tmp = dir.join(format!("{stem}.{}.part", uuid::Uuid::new_v4().simple()));
    let written = match tokio::fs::write(&tmp, bytes).await {
        Ok(()) => tokio::fs::rename(&tmp, &dest).await,
        Err(e) => Err(e),
    };
    if let Err(e) = written {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e).with_context(|| format!("cannot write {}", dest.display()));
    }
    let stored = dest.to_string_lossy().to_string();
    core.db.call(move |c| items::set_doc_path(c, item_id, Some(&stored))).await
}

/// Makes a PDF from the user's computer the item's document: for a paper whose PDF Scout could
/// not download (a site that only serves browsers, a paywall), or to replace the one it has.
pub async fn attach_document(core: &Arc<Core>, item_id: ItemId, path: &Path) -> Result<()> {
    let bytes = read_pdf(path).await?;
    keep_document(core, item_id, bytes, true).await?;
    let item = core.db.call(move |c| items::require(c, item_id)).await?;
    core.info(Some(item.topic_id), format!("Attached a PDF to “{}”.", util::truncate_chars(&item.title, 80)));
    core.sink.items_changed(Some(item.topic_id));
    Ok(())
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
    // Read first, so a bad file adds nothing.
    let pdf = match &local_path {
        Some(p) => Some(read_pdf(p).await?),
        None => None,
    };
    let topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    let work_id = super::graph::work_id(&paper);
    let mut item = paper.item;
    item.title = util::clean_text(&item.title);
    if item.title.is_empty() || item.external_id.trim().is_empty() {
        bail!("This paper has no title or id to add.");
    }
    if pdf.is_some() {
        let unknown = item.external_id.starts_with("file:");
        item.source_kind = if unknown { LOCAL_KIND } else { "openalex" }.into();
        item.source_label = LOCAL_LABEL.into();
    } else if item.source_kind.is_empty() || item.source_kind == "openalex" {
        item.source_kind = "openalex".into();
        item.source_label = FOUND_LABEL.into();
    }
    let title = util::truncate_chars(&item.title, 80);
    let (id, added) = core
        .db
        .call(move |c| {
            // Moved out of this topic before: the reader is putting it back.
            items::forget_moved(c, topic_id, &item)?;
            let ins = items::insert_new(c, topic_id, std::slice::from_ref(&item), now())?;
            match ins.new.first() {
                Some(id) => Ok((Some(*id), true)),
                None => Ok((items::primary_of(c, topic_id, &item)?, false)),
            }
        })
        .await?;
    let id = id.ok_or_else(|| anyhow!("Scout could not add this paper to {}.", topic.name))?;
    if let Some(bytes) = pdf {
        if let Err(e) = keep_document(core, id, bytes, false).await {
            core.warn(Some(topic_id), format!("Couldn't keep the PDF of “{title}”: {e:#}"));
        }
    }
    if added {
        let from = if local_path.is_some() { "your files" } else { "a search" };
        core.info(Some(topic_id), format!("Added “{title}” from {from}."));
        // A paper scored in a citation graph keeps that triage. Otherwise, without a usable AI
        // provider the item waits for a manual triage, like after a scan.
        let cached = match work_id {
            Some(w) => core.db.call(move |c| paper_cache::triage(c, topic_id, &w)).await.unwrap_or(None),
            None => None,
        };
        if let Some(t) = cached {
            core.db.call(move |c| items::save_triage(c, id, &t)).await?;
            dispatch::on_scored(core, topic_id, &[id]).await;
        } else if topic.is_library() && topic.automation.auto_analyze {
            // "Analyze papers when I save them": the analysis gives the scores too.
            let _ = jobs::enqueue(core, JobKind::Analyze, vec![id]).await;
        } else if topic.automation.auto_triage {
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
    fn reads_several_ids_pasted_together() {
        let refs = many_refs(
            "10.1145/abc.123, arXiv:1706.03762
PMID:38000002; 10.1145/ABC.123",
        )
        .unwrap();
        assert_eq!(refs.len(), 4);
        assert_eq!(refs[2], WorkRef::Pmid("38000002".into()));
        assert!(many_refs("attention is all you need").is_none());
        assert!(many_refs("10.1145/abc.123").is_none());
        assert!(many_refs("10.1145/abc.123 and more").is_none());
        let spaced = many_refs("doi: 10.1/a, DOI: 10.1/b; PMID 12, pmid: 13").unwrap();
        assert_eq!(spaced[1], WorkRef::Doi("10.1/b".into()));
        assert_eq!((spaced[2].clone(), spaced.len()), (WorkRef::Pmid("12".into()), 4));
        assert!(many_refs("PMID: 12").is_none() && many_refs("10.1/a doi:").is_none());
        let many: Vec<String> = (0..30).map(|i| format!("10.1/x{i}")).collect();
        assert_eq!(many_refs(&many.join(" ")).unwrap().len(), MAX_IDS);
    }

    #[test]
    fn a_pdf_without_text_goes_by_its_file_name() {
        let p = local_paper(Path::new("/papers/Old_scanned-paper.pdf"), "file:2".into(), "  ");
        assert_eq!(p.item.title, "Old scanned paper");
        assert!(p.local.unwrap().no_text);
        let p = local_paper(
            Path::new("/papers/x.pdf"),
            "file:3".into(),
            "A Title Here
Abstract
Text.",
        );
        assert!(!p.local.unwrap().no_text);
    }

    #[test]
    fn maps_a_work_record() {
        let p = paper_of(WorkRecord { openalex_id: "W1".into(), cited_by_count: 3, ..Default::default() });
        assert_eq!((p.openalex_id.as_deref(), p.cited_by_count), (Some("W1"), 3));
        assert_eq!(paper_of(WorkRecord::default()).openalex_id, None);
    }

    #[test]
    fn describes_a_pdf_by_its_text() {
        let text =
            "arXiv:2401.01234v1 [cs.LG] 3 Jan 2024\nSparse Attention for Long Documents\nAbstract\nWe study it.\n\
            1 Introduction\nReferences\n[1] A. Vaswani. Attention is all you need. arXiv:1706.03762, 2017.\n\
            [2] J. Doe. Another paper on attention. doi:10.1000/xyz, 2019.";
        let p = local_paper(Path::new("/papers/my_paper.pdf"), "file:0011223344556677".into(), text);
        assert_eq!((p.item.external_id.as_str(), p.item.source_kind.as_str()), ("file:0011223344556677", "local"));
        assert_eq!(p.item.title, "Sparse Attention for Long Documents");
        assert_eq!(p.item.abstract_text, "We study it.");
        assert_eq!(p.item.url, "https://arxiv.org/abs/2401.01234");
        assert_eq!(stored_ids(&p), vec!["file:0011223344556677".to_string(), "arxiv:2401.01234".into()]);
        assert_eq!(p.year, Some(2024));
        let local = p.local.unwrap();
        assert!(!local.matched);
        assert_eq!(local.references.len(), 2);
        assert_eq!(local.references[1].doi.as_deref(), Some("10.1000/xyz"));
        assert_eq!(local.pdf_title, "Sparse Attention for Long Documents");
        // Without a readable title, the file name stands in, and pdf_title stays empty.
        let p = local_paper(Path::new("/papers/my_paper-v2.pdf"), "file:1".into(), "12\n%%\n");
        assert_eq!((p.item.title.as_str(), p.item.url.as_str()), ("my paper v2", ""));
        assert_eq!(p.local.unwrap().pdf_title, "");
    }

    #[test]
    fn identifies_files_and_titles() {
        let id = file_id(b"%PDF-1.4 hello");
        assert!(id.starts_with("file:") && id.len() == 21 && id[5..].chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, file_id(b"%PDF-1.4 hello"));
        assert_ne!(id, file_id(b"%PDF-1.4 hello!"));
        assert!(same_title("Attention Is All You Need", "attention is all you need."));
        assert!(same_title(
            "Deep residual learning for image recognition in practice today and tomorrow",
            "Deep Residual Learning for Image Recognition in Practice: Today and Tomorrow!"
        ));
        assert!(!same_title("Attention Is All You Need", "Attention Is Not All You Need"));
        assert!(!same_title("Deep learning", "Deep learning"), "too short to tell");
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

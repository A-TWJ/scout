//! Citation graphs: the works a paper cites and the works citing it, a few levels deep,
//! fetched from OpenAlex in batched rounds and shown with a topic's scores.
//!
//! Each round expands the papers found in the previous one (the frontier) with two requests,
//! never one per paper: the works citing any of them (most cited first), and the works they
//! cite, ranked by how many of them cite each. A PDF OpenAlex does not know gives a
//! references-only graph: its parsed references are looked up by DOI.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use futures::stream::{self, StreamExt};

use super::app::{now, Core};
use super::db::{items, papers as cache, topics};
use super::follow::{lookup_ctx, timed};
use super::{jobs, papers, providers};
use crate::ai::{self, AiClient};
use crate::models::{
    CitationGraph, FeedbackExample, GraphEdge, GraphNode, GraphScore, GraphScores, GraphScoring, Item, Paper, PaperRef,
    Topic, TopicId, Triage,
};
use crate::sources::{self, FetchCtx, WorkRecord, IDS_PER_REQUEST};

/// Levels a graph can be expanded to from its seed.
pub const MAX_DEPTH: u8 = 3;
/// Works the seed cites, and works citing it, shown in the first round.
pub const SEED_REFS: usize = 10;
pub const SEED_CITERS: usize = 10;
/// New works added by each later round.
pub const PER_ROUND: usize = 25;
/// Papers in one graph.
pub const MAX_NODES: usize = 80;
/// Scores are sent to the UI at most this often.
const SCORES_EVERY: Duration = Duration::from_millis(800);

/// Where graph works come from: OpenAlex, or fixtures in tests.
trait Works {
    /// Works citing any of `ids`, most cited first, at most `n`.
    async fn citing(&self, ids: &[String], n: usize) -> Result<Vec<WorkRecord>>;
    /// Works by OpenAlex id.
    async fn by_ids(&self, ids: &[String]) -> Result<Vec<WorkRecord>>;
    /// Works by bare DOI.
    async fn by_dois(&self, dois: &[String]) -> Result<Vec<WorkRecord>>;
}

/// OpenAlex, behind its shared lock, each request given up after the lookup timeout.
struct OpenAlex(FetchCtx);

impl Works for OpenAlex {
    async fn citing(&self, ids: &[String], n: usize) -> Result<Vec<WorkRecord>> {
        timed(sources::citing_works(&self.0, ids, n)).await
    }
    async fn by_ids(&self, ids: &[String]) -> Result<Vec<WorkRecord>> {
        timed(sources::get_works(&self.0, ids)).await
    }
    async fn by_dois(&self, dois: &[String]) -> Result<Vec<WorkRecord>> {
        timed(sources::works_by_dois(&self.0, dois)).await
    }
}

/// The id a paper has in a graph: its OpenAlex id, else the id of its PDF.
pub fn work_id(p: &Paper) -> Option<String> {
    p.openalex_id.clone().or_else(|| p.local.as_ref().map(|l| l.file_id.clone())).filter(|id| !id.is_empty())
}

fn node(id: String, paper: Paper, level: i8, round: u8) -> GraphNode {
    GraphNode { id, paper, level, round, ..Default::default() }
}

/// A graph being built: its nodes, indexed by id.
struct Builder {
    nodes: Vec<GraphNode>,
    index: HashMap<String, usize>,
    truncated: bool,
}

impl Builder {
    fn new(nodes: Vec<GraphNode>) -> Self {
        let index = nodes.iter().enumerate().map(|(i, n)| (n.id.clone(), i)).collect();
        Builder { nodes, index, truncated: false }
    }

    fn has(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    fn room(&self) -> usize {
        MAX_NODES.saturating_sub(self.nodes.len())
    }

    fn add(&mut self, n: GraphNode) -> String {
        let id = n.id.clone();
        self.index.insert(id.clone(), self.nodes.len());
        self.nodes.push(n);
        id
    }

    fn get(&self, id: &str) -> Option<&GraphNode> {
        self.index.get(id).map(|&i| &self.nodes[i])
    }

    /// Edges "cites" among the loaded papers.
    fn edges(&self) -> Vec<GraphEdge> {
        let mut seen = HashSet::new();
        let mut out = vec![];
        for n in &self.nodes {
            for r in &n.paper.referenced_works {
                if *r != n.id && self.has(r) && seen.insert((n.id.as_str(), r.as_str())) {
                    out.push(GraphEdge { from: n.id.clone(), to: r.clone() });
                }
            }
        }
        out
    }
}

/// Works the frontier cites that the graph lacks, ranked by how many frontier papers cite
/// each (ties in the order first cited).
fn ranked_refs(frontier: &[&GraphNode], known: impl Fn(&str) -> bool) -> Vec<String> {
    let mut order: Vec<&str> = vec![];
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for n in frontier {
        let mut own = HashSet::new();
        for r in n.paper.referenced_works.iter().map(String::as_str) {
            if known(r) || !own.insert(r) {
                continue;
            }
            let count = counts.entry(r).or_insert(0);
            if *count == 0 {
                order.push(r);
            }
            *count += 1;
        }
    }
    // Stable: equal counts keep the order first cited.
    order.sort_by(|a, b| counts[b].cmp(&counts[a]));
    order.into_iter().map(String::from).collect()
}

/// Keeps the most cited of `found`, at most `cap`; marks the graph truncated when some are left.
fn most_cited(b: &mut Builder, mut found: Vec<(WorkRecord, i8)>, cap: usize) -> Vec<(WorkRecord, i8)> {
    found.sort_by_key(|a| std::cmp::Reverse(a.0.cited_by_count));
    let cap = cap.min(b.room());
    if found.len() > cap {
        b.truncated = true;
        found.truncate(cap);
    }
    found
}

/// One round: adds works citing and cited by the frontier. `seed_round` keeps the seed's
/// own caps for each side; later rounds share [`PER_ROUND`]. Returns the new frontier.
async fn expand_round<W: Works>(w: &W, b: &mut Builder, frontier: &[String], round: u8) -> Result<Vec<String>> {
    let front: Vec<&GraphNode> = frontier.iter().filter_map(|id| b.get(id)).collect();
    if front.is_empty() || b.room() == 0 {
        return Ok(vec![]);
    }
    let level_of = |id: &str| front.iter().find(|n| n.id == id).map(|n| n.level);
    let online: Vec<String> = front.iter().filter(|n| n.paper.openalex_id.is_some()).map(|n| n.id.clone()).collect();

    let mut citers: Vec<(WorkRecord, i8)> = vec![];
    if !online.is_empty() {
        let right = front.iter().map(|n| n.level).max().unwrap_or(0) + 1;
        for rec in w.citing(&online, IDS_PER_REQUEST).await? {
            if b.has(&rec.openalex_id) || citers.iter().any(|(c, _)| c.openalex_id == rec.openalex_id) {
                continue;
            }
            // Right of the rightmost paper it cites.
            let level = rec.referenced_works.iter().filter_map(|r| level_of(r.as_str())).max().map_or(right, |l| l + 1);
            citers.push((rec, level));
        }
    }

    let ranked = ranked_refs(&front, |r| b.has(r) || citers.iter().any(|(c, _)| c.openalex_id == r));
    let too_many_refs = ranked.len() > IDS_PER_REQUEST;
    let wanted: Vec<String> = ranked.into_iter().take(IDS_PER_REQUEST).collect();
    let mut cited: Vec<(WorkRecord, i8)> = vec![];
    if !wanted.is_empty() {
        let left = front.iter().map(|n| n.level).min().unwrap_or(0) - 1;
        for rec in w.by_ids(&wanted).await? {
            if b.has(&rec.openalex_id) || cited.iter().any(|(c, _)| c.openalex_id == rec.openalex_id) {
                continue;
            }
            // Left of the leftmost paper citing it.
            let level = front
                .iter()
                .filter(|n| n.paper.referenced_works.contains(&rec.openalex_id))
                .map(|n| n.level)
                .min()
                .map_or(left, |l| l - 1);
            cited.push((rec, level));
        }
    }

    b.truncated |= too_many_refs;
    let kept = if round == 1 {
        let mut kept = most_cited(b, cited, SEED_REFS);
        kept.extend(most_cited(b, citers, SEED_CITERS));
        kept
    } else {
        cited.extend(citers);
        most_cited(b, cited, PER_ROUND)
    };
    let mut next = vec![];
    for (rec, level) in kept {
        if b.room() == 0 || rec.openalex_id.is_empty() || b.has(&rec.openalex_id) {
            continue;
        }
        let id = rec.openalex_id.clone();
        next.push(b.add(node(id, papers::paper_of(rec), level, round)));
    }
    Ok(next)
}

/// The DOI a parsed reference names (arXiv ids as their DataCite DOI).
fn ref_doi(r: &crate::models::ParsedRef) -> Option<String> {
    r.doi.clone().or_else(|| r.arxiv_id.as_deref().map(sources::arxiv_doi)).map(|d| d.to_lowercase())
}

/// The bare DOI of a work, read from its doi.org link.
fn record_doi(rec: &WorkRecord) -> Option<String> {
    rec.item.url.strip_prefix("https://doi.org/").map(str::to_lowercase)
}

/// First round of a PDF OpenAlex does not know: its references found by DOI. Returns the new
/// frontier, the references counted and those not found.
async fn local_round<W: Works>(w: &W, b: &mut Builder) -> Result<(Vec<String>, u32, u32)> {
    let refs = b.nodes[0].paper.local.as_ref().map(|l| l.references.clone()).unwrap_or_default();
    let mut dois: Vec<String> = vec![];
    for d in refs.iter().filter_map(ref_doi) {
        if !dois.contains(&d) {
            dois.push(d);
        }
    }
    let found = if dois.is_empty() { vec![] } else { w.by_dois(&dois).await? };
    let found_dois: HashSet<String> = found.iter().filter_map(record_doi).collect();
    let matched = refs.iter().filter(|r| ref_doi(r).is_some_and(|d| found_dois.contains(&d))).count();
    // The seed "cites" what was found, so the edges are drawn like any other.
    let mut ids: Vec<String> = vec![];
    let mut cited: Vec<(WorkRecord, i8)> = vec![];
    for rec in found {
        if !rec.openalex_id.is_empty() && !ids.contains(&rec.openalex_id) {
            ids.push(rec.openalex_id.clone());
            cited.push((rec, -1));
        }
    }
    b.nodes[0].paper.referenced_works = ids;
    let mut next = vec![];
    for (rec, level) in most_cited(b, cited, SEED_REFS) {
        if !b.has(&rec.openalex_id) {
            next.push(b.add(node(rec.openalex_id.clone(), papers::paper_of(rec), level, 1)));
        }
    }
    Ok((next, refs.len() as u32, (refs.len() - matched) as u32))
}

async fn build_with<W: Works>(w: &W, seed: Paper, depth: u8) -> Result<CitationGraph> {
    let depth = depth.clamp(1, MAX_DEPTH);
    let seed_id = work_id(&seed).ok_or_else(|| {
        anyhow!("OpenAlex doesn't know “{}”, so Scout can't find the papers around it.", seed.item.title)
    })?;
    let local_only = seed.openalex_id.is_none();
    let mut b = Builder::new(vec![node(seed_id.clone(), seed, 0, 0)]);
    let (mut frontier, reference_count, unmatched_refs) = if local_only {
        local_round(w, &mut b).await?
    } else {
        (expand_round(w, &mut b, std::slice::from_ref(&seed_id), 1).await?, 0, 0)
    };
    for round in 2..=depth {
        if frontier.is_empty() || b.room() == 0 {
            break;
        }
        frontier = expand_round(w, &mut b, &frontier, round).await?;
    }
    if b.room() == 0 {
        b.truncated = true;
    }
    let edges = b.edges();
    Ok(CitationGraph {
        seed_id,
        topic_id: None,
        nodes: b.nodes,
        edges,
        depth,
        truncated: b.truncated,
        reference_count,
        unmatched_refs,
    })
}

async fn expand_with<W: Works>(w: &W, graph: CitationGraph, work_id: &str) -> Result<CitationGraph> {
    if !graph.nodes.iter().any(|n| n.id == work_id) {
        bail!("This paper is not in the graph.");
    }
    let round = graph.nodes.iter().map(|n| n.round).max().unwrap_or(0).saturating_add(1);
    let mut b = Builder::new(graph.nodes);
    b.truncated = graph.truncated;
    expand_round(w, &mut b, &[work_id.to_string()], round.max(2)).await?;
    let edges = b.edges();
    Ok(CitationGraph { nodes: b.nodes, edges, truncated: b.truncated, ..graph })
}

// ------------------------------------------------------------------ with the app

/// The paper a graph starts from. A PDF read for this topic before is taken from the cache,
/// so it is not parsed again.
async fn seed_paper(core: &Arc<Core>, topic_id: Option<TopicId>, seed: PaperRef) -> Result<Paper> {
    if let (Some(topic), PaperRef::File { path }) = (topic_id, &seed) {
        let id = papers::file_id(&papers::read_pdf(Path::new(path)).await?);
        let hit = core.db.call(move |c| cache::get(c, topic, &id)).await?;
        if let Some(hit) = hit.filter(|h| now() - h.fetched_at < cache::MAX_AGE_SECS) {
            let mut paper = hit.paper;
            if let Some(l) = &mut paper.local {
                l.path = path.clone();
            }
            return Ok(paper);
        }
    }
    // Without OpenAlex's answer the graph would wrongly say it doesn't know the paper.
    match papers::resolve(core, seed).await? {
        (_, Some(e)) => bail!("Couldn't reach OpenAlex: {e}"),
        (paper, None) => Ok(paper),
    }
}

/// The graph's papers marked where they are in the inbox, with the topic's scores: those of
/// its items (analysis over triage), else a cached triage. Caches the other papers.
pub async fn annotate(core: &Arc<Core>, topic_id: Option<TopicId>, graph: &mut CitationGraph) -> Result<()> {
    graph.topic_id = topic_id;
    let mut list: Vec<Paper> = graph.nodes.iter().map(|n| n.paper.clone()).collect();
    papers::mark_in_inbox(core, &mut list).await?;
    for (n, p) in graph.nodes.iter_mut().zip(list) {
        n.paper = p;
        n.item_id = None;
        (n.value, n.risk, n.relevance, n.scores_from) = (None, None, None, None);
        (n.one_liner, n.reason) = (String::new(), String::new());
    }
    let Some(topic) = topic_id else { return Ok(()) };
    core.db.call(move |c| topics::require(c, topic)).await?;
    for n in &mut graph.nodes {
        n.item_id = n.paper.in_inbox.iter().find(|r| r.topic_id == topic).map(|r| r.item_id);
    }
    let item_ids: Vec<_> = graph.nodes.iter().filter_map(|n| n.item_id).collect();
    let stored = core.db.call(move |c| items::get_many(c, &item_ids)).await?;
    for n in &mut graph.nodes {
        let Some(item) = n.item_id.and_then(|id| stored.iter().find(|i| i.id == id)) else { continue };
        if item.value.is_none() {
            continue;
        }
        (n.value, n.risk, n.relevance) = (item.value, item.risk, item.relevance);
        n.scores_from = Some(if item.analysis.is_some() { "analysis" } else { "triage" }.into());
        match (&item.triage, &item.analysis) {
            (Some(t), _) => (n.one_liner, n.reason) = (t.one_liner.clone(), t.reason.clone()),
            (None, Some(a)) => (n.one_liner, n.reason) = (a.tldr.clone(), a.why_it_matters.clone()),
            _ => {}
        }
    }
    let others: Vec<(String, Paper)> =
        graph.nodes.iter().filter(|n| n.item_id.is_none()).map(|n| (n.id.clone(), n.paper.clone())).collect();
    let ids: Vec<String> = others.iter().map(|(id, _)| id.clone()).collect();
    let cached = core
        .db
        .call(move |c| {
            cache::save(c, topic, &others, now())?;
            cache::get_many(c, topic, &ids)
        })
        .await?;
    for hit in cached {
        let (Some(t), Some(n)) = (hit.triage, graph.nodes.iter_mut().find(|n| n.id == hit.work_id)) else { continue };
        (n.value, n.risk, n.relevance) = (Some(t.value), Some(t.risk), Some(t.relevance));
        (n.one_liner, n.reason) = (t.one_liner, t.reason);
        n.scores_from = Some("triage".into());
    }
    Ok(())
}

/// The citation graph around a paper, `depth` levels deep (1 to [`MAX_DEPTH`]), with the
/// topic's scores when one is given.
pub async fn build(core: &Arc<Core>, topic_id: Option<TopicId>, seed: PaperRef, depth: u8) -> Result<CitationGraph> {
    let seed = seed_paper(core, topic_id, seed).await?;
    let works = OpenAlex(lookup_ctx(core).await);
    let mut graph = build_with(&works, seed, depth).await?;
    annotate(core, topic_id, &mut graph).await?;
    Ok(graph)
}

/// Adds the works citing and cited by one paper of the graph.
pub async fn expand(core: &Arc<Core>, graph: CitationGraph, work_id: &str) -> Result<CitationGraph> {
    let topic_id = graph.topic_id;
    let works = OpenAlex(lookup_ctx(core).await);
    let mut graph = expand_with(&works, graph, work_id).await?;
    annotate(core, topic_id, &mut graph).await?;
    Ok(graph)
}

// ------------------------------------------------------------------ scoring

/// The latest scoring run. Starting a run or pressing Stop ends the one before.
static RUN: AtomicU64 = AtomicU64::new(0);

/// Stops scoring graph papers (requests in flight finish and are kept).
pub fn stop_scores() {
    RUN.fetch_add(1, Ordering::SeqCst);
}

/// The item a graph paper would be, as triage reads it.
fn as_item(p: &Paper, topic_id: TopicId) -> Item {
    let n = &p.item;
    Item {
        topic_id,
        external_id: n.external_id.clone(),
        source_kind: n.source_kind.clone(),
        source_label: if n.source_label.is_empty() { "OpenAlex".into() } else { n.source_label.clone() },
        title: n.title.clone(),
        authors: n.authors.clone(),
        abstract_text: n.abstract_text.clone(),
        venue: n.venue.clone(),
        url: n.url.clone(),
        pdf_url: n.pdf_url.clone(),
        published: n.published.clone(),
        ..Default::default()
    }
}

/// The papers of a graph to score for a topic: not items of it, not scored yet.
fn unscored(graph: &CitationGraph) -> Vec<(String, Paper)> {
    graph
        .nodes
        .iter()
        .filter(|n| n.item_id.is_none() && n.scores_from.is_none())
        .take(MAX_NODES)
        .map(|n| (n.id.clone(), n.paper.clone()))
        .collect()
}

/// Scores waiting to be sent, flushed at most every [`SCORES_EVERY`].
struct Outbox {
    run: u64,
    topic_id: TopicId,
    scores: Vec<GraphScore>,
    last: Instant,
}

impl Outbox {
    fn push(&mut self, core: &Core, s: GraphScore) {
        self.scores.push(s);
        if self.last.elapsed() >= SCORES_EVERY {
            self.send(core, false, 0);
        }
    }

    /// Sends what is waiting; `errors` counts the papers of the run left unscored, when it is done.
    fn send(&mut self, core: &Core, done: bool, errors: u32) {
        let scores = std::mem::take(&mut self.scores);
        core.sink.graph_scores(&GraphScores { run: self.run, topic_id: self.topic_id, scores, done, errors });
        self.last = Instant::now();
    }
}

/// The graph with the topic's scores, and a background run scoring the other papers with the
/// triage model when an AI provider is set up. Each paper is scored once per topic (cached).
pub async fn score(core: &Arc<Core>, topic_id: TopicId, mut graph: CitationGraph) -> Result<GraphScoring> {
    annotate(core, Some(topic_id), &mut graph).await?;
    let run = RUN.fetch_add(1, Ordering::SeqCst) + 1;
    let todo = unscored(&graph);
    let client = match providers::active_client(core).await {
        Ok(c) if !todo.is_empty() => c,
        _ => return Ok(GraphScoring { graph, run, pending: vec![] }),
    };
    let topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    let pending = todo.iter().map(|(id, _)| id.clone()).collect();
    let core = core.clone();
    tokio::spawn(async move {
        let feedback = jobs::feedback_examples(&core, topic_id).await;
        run_scores(&core, &client, &topic, &feedback, todo, run).await;
    });
    Ok(GraphScoring { graph, run, pending })
}

fn score_of(work_id: String, t: Triage) -> GraphScore {
    GraphScore {
        work_id,
        value: Some(t.value),
        risk: Some(t.risk),
        relevance: Some(t.relevance),
        one_liner: t.one_liner,
        reason: t.reason,
        error: None,
    }
}

async fn run_scores(
    core: &Arc<Core>,
    client: &AiClient,
    topic: &Topic,
    feedback: &[FeedbackExample],
    todo: Vec<(String, Paper)>,
    run: u64,
) {
    let generation = core.jobs_generation();
    let live = || RUN.load(Ordering::SeqCst) == run && core.jobs_generation() == generation;
    let outbox = Mutex::new(Outbox { run, topic_id: topic.id, scores: vec![], last: Instant::now() });
    let concurrency = core.settings().ai_concurrency.max(1) as usize;
    let errors: Vec<String> = stream::iter(todo)
        .map(|(work_id, paper)| {
            let (outbox, live) = (&outbox, &live);
            async move {
                if !live() {
                    return None;
                }
                let item = as_item(&paper, topic.id);
                let _permit = core.ai_limit.acquire().await;
                if !live() {
                    return None;
                }
                // A run started before this one (and stopped) may have scored it meanwhile.
                let (tid, wid) = (topic.id, work_id.clone());
                if let Ok(Some(t)) = core.db.call(move |c| cache::triage(c, tid, &wid)).await {
                    outbox.lock().unwrap_or_else(|e| e.into_inner()).push(core, score_of(work_id, t));
                    return None;
                }
                let res = tokio::time::timeout(jobs::TRIAGE_TIMEOUT, ai::triage(client, topic, feedback, &item))
                    .await
                    .unwrap_or_else(|_| Err(anyhow!("no answer within {} s", jobs::TRIAGE_TIMEOUT.as_secs())));
                let (score, error) = match res {
                    Ok(t) => {
                        providers::record_usage(core, Some(topic.id), &client.config, "triage", &t.usage).await;
                        let (tid, wid, kept) = (topic.id, work_id.clone(), t.clone());
                        if let Err(e) = core.db.call(move |c| cache::save_triage(c, tid, &wid, &kept, now())).await {
                            core.warn(Some(topic.id), format!("cannot keep a graph paper's score: {e:#}"));
                        }
                        (score_of(work_id, t), None)
                    }
                    Err(e) => {
                        let msg = format!("{e:#}");
                        (GraphScore { work_id, error: Some(msg.clone()), ..Default::default() }, Some(msg))
                    }
                };
                outbox.lock().unwrap_or_else(|e| e.into_inner()).push(core, score);
                error
            }
        })
        .buffer_unordered(concurrency)
        .filter_map(|e| async move { e })
        .collect()
        .await;
    outbox.lock().unwrap_or_else(|e| e.into_inner()).send(core, true, errors.len() as u32);
    if let Some(first) = errors.first() {
        core.warn(Some(topic.id), format!("Couldn't score {} citation graph paper(s): {first}", errors.len()));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::models::{LocalPaper, NewItem, ParsedRef};

    /// A fixed set of works, answering like OpenAlex and counting requests.
    #[derive(Default)]
    struct Fixture {
        works: Vec<WorkRecord>,
        requests: Mutex<Vec<String>>,
    }

    impl Fixture {
        fn log(&self, what: String) {
            self.requests.lock().unwrap().push(what);
        }
        fn requests(&self) -> Vec<String> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Works for Fixture {
        async fn citing(&self, ids: &[String], n: usize) -> Result<Vec<WorkRecord>> {
            assert!(ids.len() <= IDS_PER_REQUEST);
            self.log(format!("cites:{}", ids.join("|")));
            let mut out: Vec<WorkRecord> =
                self.works.iter().filter(|w| w.referenced_works.iter().any(|r| ids.contains(r))).cloned().collect();
            out.sort_by_key(|a| std::cmp::Reverse(a.cited_by_count));
            out.truncate(n);
            Ok(out)
        }
        async fn by_ids(&self, ids: &[String]) -> Result<Vec<WorkRecord>> {
            assert!(ids.len() <= IDS_PER_REQUEST);
            self.log(format!("openalex:{}", ids.len()));
            Ok(self.works.iter().filter(|w| ids.contains(&w.openalex_id)).cloned().collect())
        }
        async fn by_dois(&self, dois: &[String]) -> Result<Vec<WorkRecord>> {
            self.log(format!("doi:{}", dois.len()));
            Ok(self.works.iter().filter(|w| record_doi(w).is_some_and(|d| dois.contains(&d))).cloned().collect())
        }
    }

    fn work(id: &str, cited: u32, refs: &[&str]) -> WorkRecord {
        WorkRecord {
            item: NewItem {
                external_id: format!("openalex:{id}"),
                title: format!("Paper {id}"),
                url: format!("https://openalex.org/{id}"),
                ..Default::default()
            },
            openalex_id: id.into(),
            cited_by_count: cited,
            referenced_works: refs.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        }
    }

    fn seed(fx: &Fixture, id: &str) -> Paper {
        papers::paper_of(fx.works.iter().find(|w| w.openalex_id == id).unwrap().clone())
    }

    fn levels(g: &CitationGraph) -> HashMap<&str, i8> {
        g.nodes.iter().map(|n| (n.id.as_str(), n.level)).collect()
    }

    /// S cites R0..R11; C0..C11 cite S. C0 also cites R0, R1 cites R0.
    fn star() -> Fixture {
        let refs: Vec<String> = (0..12).map(|i| format!("R{i}")).collect();
        let mut works = vec![work("S", 500, &refs.iter().map(String::as_str).collect::<Vec<_>>())];
        for i in 0..12u32 {
            let own: Vec<&str> = if i == 1 { vec!["R0"] } else { vec![] };
            works.push(work(&format!("R{i}"), 1000 - i, &own));
            let cites: Vec<&str> = if i == 0 { vec!["S", "R0"] } else { vec!["S"] };
            works.push(work(&format!("C{i}"), 100 - i, &cites));
        }
        Fixture { works, ..Default::default() }
    }

    #[tokio::test]
    async fn depth_one_keeps_the_most_cited_on_each_side() {
        let fx = star();
        let g = build_with(&fx, seed(&fx, "S"), 1).await.unwrap();
        assert_eq!(g.seed_id, "S");
        assert_eq!(g.nodes.len(), 1 + SEED_REFS + SEED_CITERS);
        let lv = levels(&g);
        assert_eq!(lv["S"], 0);
        assert!((0..10).all(|i| lv[format!("R{i}").as_str()] == -1 && lv[format!("C{i}").as_str()] == 1));
        assert!(!lv.contains_key("R11") && !lv.contains_key("C10"), "least cited left out");
        assert!(g.truncated);
        assert_eq!(fx.requests(), ["cites:S", "openalex:12"]);
        assert!(g.nodes.iter().all(|n| n.round == u8::from(n.id != "S")));
        // Edges among loaded papers, citing -> cited, not only to the seed.
        let has = |f: &str, t: &str| g.edges.contains(&GraphEdge { from: f.into(), to: t.into() });
        assert!(has("S", "R3") && has("C4", "S") && has("C0", "R0") && has("R1", "R0"));
        assert!(!has("S", "R11"));
        assert_eq!(g.edges.len(), SEED_REFS + SEED_CITERS + 2);
    }

    #[test]
    fn scores_only_papers_without_scores() {
        let mut g = CitationGraph {
            nodes: (0..3).map(|i| node(format!("W{i}"), Paper::default(), 0, 0)).collect(),
            ..Default::default()
        };
        g.nodes[0].item_id = Some(7);
        g.nodes[1].scores_from = Some("triage".into());
        g.nodes[2].paper.item = NewItem { title: "T".into(), abstract_text: "A".into(), ..Default::default() };
        let todo = unscored(&g);
        assert_eq!(todo.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["W2"]);
        let item = as_item(&todo[0].1, 3);
        assert_eq!((item.topic_id, item.title.as_str(), item.abstract_text.as_str()), (3, "T", "A"));
        assert_eq!(item.source_label, "OpenAlex");
    }

    #[test]
    fn ranks_references_by_co_citation() {
        let n = |id: &str, refs: &[&str]| node(id.into(), papers::paper_of(work(id, 0, refs)), 1, 1);
        let (a, b, c) = (n("A", &["X", "Y", "K"]), n("B", &["Z", "Y"]), n("C", &["Y", "Z", "Z"]));
        let ranked = ranked_refs(&[&a, &b, &c], |r| r == "K");
        assert_eq!(ranked, ["Y", "Z", "X"]);
    }

    #[tokio::test]
    async fn deeper_rounds_respect_the_caps() {
        // A dense web: 300 works, each citing the 15 works before it.
        let mut works = vec![];
        for i in 0..300usize {
            let refs: Vec<String> = (i.saturating_sub(15)..i).map(|j| format!("W{j}")).collect();
            works.push(work(
                &format!("W{i}"),
                (i * 7 % 97) as u32,
                &refs.iter().map(String::as_str).collect::<Vec<_>>(),
            ));
        }
        let fx = Fixture { works, ..Default::default() };
        let g = build_with(&fx, seed(&fx, "W150"), 9).await.unwrap();
        assert_eq!(g.depth, MAX_DEPTH);
        assert!(g.nodes.len() <= MAX_NODES);
        assert!(g.truncated);
        for round in 2..=MAX_DEPTH {
            assert!(g.nodes.iter().filter(|n| n.round == round).count() <= PER_ROUND);
        }
        // Two requests per round, never one per paper.
        assert!(fx.requests().len() <= 2 * MAX_DEPTH as usize, "{:?}", fx.requests());
        let ids: HashSet<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids.len(), g.nodes.len(), "no paper twice");
        assert!(g.edges.iter().all(|e| ids.contains(e.from.as_str()) && ids.contains(e.to.as_str())));
        // The seed's own neighbours: what cites it on the right, what it cites on the left.
        let lv = levels(&g);
        assert!(g.nodes.iter().all(|n| n.level.abs() <= MAX_DEPTH as i8));
        let first: HashSet<&str> = g.nodes.iter().filter(|n| n.round <= 1).map(|n| n.id.as_str()).collect();
        assert_eq!(first.len(), 1 + SEED_REFS + SEED_CITERS);
        for e in g.edges.iter().filter(|e| {
            (e.to == "W150" || e.from == "W150") && first.contains(e.from.as_str()) && first.contains(e.to.as_str())
        }) {
            assert!(lv[e.from.as_str()] > lv[e.to.as_str()], "{e:?}");
        }
    }

    #[tokio::test]
    async fn a_full_graph_stops_growing() {
        let mut works = vec![];
        for i in 0..400usize {
            let refs: Vec<String> = (i.saturating_sub(40)..i).map(|j| format!("W{j}")).collect();
            works.push(work(&format!("W{i}"), 10, &refs.iter().map(String::as_str).collect::<Vec<_>>()));
        }
        let fx = Fixture { works, ..Default::default() };
        let mut g = build_with(&fx, seed(&fx, "W200"), 3).await.unwrap();
        assert!(g.nodes.len() <= MAX_NODES);
        // Fill it up by expanding until nothing fits.
        for _ in 0..5 {
            let last = g.nodes.last().unwrap().id.clone();
            g = expand_with(&fx, g, &last).await.unwrap();
        }
        assert_eq!(g.nodes.len(), MAX_NODES);
        assert!(g.truncated);
        let before = fx.requests().len();
        let last = g.nodes.last().unwrap().id.clone();
        let g = expand_with(&fx, g, &last).await.unwrap();
        assert_eq!((g.nodes.len(), fx.requests().len()), (MAX_NODES, before), "a full graph asks nothing");
        assert!(expand_with(&fx, g, "W9999").await.is_err());
    }

    #[tokio::test]
    async fn expanding_a_node_adds_its_neighbours() {
        let fx = star();
        let g = build_with(&fx, seed(&fx, "S"), 1).await.unwrap();
        let n = g.nodes.len();
        // R1 cites R0 and is cited by S, both shown: nothing new, and no reference lookup.
        let g = expand_with(&fx, g, "R1").await.unwrap();
        assert_eq!(g.nodes.len(), n);
        assert_eq!(fx.requests().len(), 3);
        // The seed again: the citing papers left out the first time come in, one round on.
        let g = expand_with(&fx, g, "S").await.unwrap();
        let added: Vec<&GraphNode> = g.nodes[n..].iter().collect();
        assert_eq!(added.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["R10", "R11", "C10", "C11"]);
        assert!(added.iter().all(|a| a.round == 2 && a.level == if a.id.starts_with('R') { -1 } else { 1 }));
    }

    fn pref(doi: Option<&str>, arxiv: Option<&str>, title: Option<&str>) -> ParsedRef {
        ParsedRef {
            raw: "ref".into(),
            doi: doi.map(Into::into),
            arxiv_id: arxiv.map(Into::into),
            title: title.map(Into::into),
            year: None,
        }
    }

    fn doi_work(id: &str, doi: &str, cited: u32) -> WorkRecord {
        let mut w = work(id, cited, &[]);
        w.item.url = format!("https://doi.org/{doi}");
        w
    }

    #[tokio::test]
    async fn an_unknown_pdf_gives_a_references_only_graph() {
        let mut works = vec![
            doi_work("W1", "10.1/a", 5),
            doi_work("W2", "10.48550/arxiv.1706.03762", 50),
            doi_work("W3", "10.1/c", 1),
            work("C1", 3, &["W1"]),
        ];
        works[0].referenced_works = vec!["W3".into()];
        let fx = Fixture { works, ..Default::default() };
        let local = LocalPaper {
            path: "/p.pdf".into(),
            file_id: "file:0011223344556677".into(),
            matched: false,
            pdf_title: "A Local Paper".into(),
            lookup_error: None,
            references: vec![
                pref(Some("10.1/a"), None, None),
                pref(None, Some("1706.03762"), None),
                pref(Some("10.1/C"), None, None),
                pref(Some("10.1/missing"), None, None),
                pref(None, None, Some("A title only")),
                pref(Some("10.1/a"), None, None),
            ],
        };
        let paper = Paper {
            item: NewItem { external_id: local.file_id.clone(), title: "Mine".into(), ..Default::default() },
            local: Some(local),
            ..Default::default()
        };
        let g = build_with(&fx, paper, 1).await.unwrap();
        assert_eq!(g.seed_id, "file:0011223344556677");
        assert_eq!((g.reference_count, g.unmatched_refs), (6, 2));
        let lv = levels(&g);
        assert_eq!(lv.len(), 4);
        assert!(["W1", "W2", "W3"].iter().all(|id| lv[id] == -1));
        assert!(g.nodes.iter().all(|n| n.level <= 0), "no citing side");
        assert_eq!(fx.requests(), ["doi:4"], "one batched DOI lookup, title-only references skipped");
        let has = |f: &str, t: &str| g.edges.contains(&GraphEdge { from: f.into(), to: t.into() });
        assert!(has("file:0011223344556677", "W2") && has("W1", "W3"));
        // Deeper levels expand from the references found.
        let fx2 = Fixture { works: fx.works.clone(), ..Default::default() };
        let g = build_with(&fx2, g.nodes[0].paper.clone(), 2).await.unwrap();
        assert!(g.nodes.iter().any(|n| n.id == "C1" && n.level == 0));
        assert!(!fx2.requests()[1].contains("file:"), "{:?}", fx2.requests());
        // A paper without an OpenAlex id or a PDF has nothing to start from.
        assert!(build_with(&fx2, Paper::default(), 1).await.is_err());
    }
}

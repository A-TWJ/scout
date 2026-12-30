//! Shared data types. These are serialized to the UI as camelCase JSON and mirrored in
//! `src/lib/types.ts`. Change both files together.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub type TopicId = i64;
pub type ItemId = i64;

// ------------------------------------------------------------------ topics

/// Shortest time between two scans of a topic. Sources without a published limit
/// (Google News, YouTube) start refusing clients that poll more often.
pub const MIN_SCAN_INTERVAL_MINUTES: u32 = 15;

/// Name of the built-in place for papers saved without a topic.
pub const LIBRARY_NAME: &str = "My papers";

/// What a topic row is: a topic the user follows, or the built-in place for papers they
/// saved themselves ("My papers"), which has no sources, scans or notifications.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TopicKind {
    #[default]
    Topic,
    Library,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Topic {
    /// 0 for a topic that has not been saved yet.
    pub id: TopicId,
    pub kind: TopicKind,
    pub name: String,
    /// The "main topic" statement the user wrote, e.g. "Quantum computing hardware".
    pub description: String,
    /// Who the reader is and what is valuable to them. Scores are measured against this.
    pub profile: String,
    pub keywords: Vec<String>,
    /// Items whose title or abstract contains one of these are dropped before triage.
    pub excluded_keywords: Vec<String>,
    /// Accent color, hex like "#6366f1".
    pub color: String,
    /// A single emoji used as the topic icon.
    pub icon: String,
    pub enabled: bool,
    pub scan_interval_minutes: u32,
    pub lookback_days: u32,
    pub max_results_per_source: u32,
    pub sources: Vec<SourceConfig>,
    pub scoring: Scoring,
    pub automation: Automation,
    pub notify: NotifyRules,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the last finished scan.
    pub last_scan: Option<i64>,
}

impl Default for Topic {
    fn default() -> Self {
        Self {
            id: 0,
            kind: TopicKind::Topic,
            name: String::new(),
            description: String::new(),
            profile: String::new(),
            keywords: vec![],
            excluded_keywords: vec![],
            color: "#71717a".into(),
            icon: "🔭".into(),
            enabled: true,
            scan_interval_minutes: 360,
            lookback_days: 14,
            max_results_per_source: 50,
            sources: vec![],
            scoring: Scoring::default(),
            automation: Automation::default(),
            notify: NotifyRules::default(),
            created_at: 0,
            last_scan: None,
        }
    }
}

impl Topic {
    /// "My papers" as it is first stored: never scanned, nothing to notify about, and papers
    /// scored on their own merits (see the prompts) as there is no topic to match.
    pub fn library() -> Self {
        Self {
            kind: TopicKind::Library,
            name: LIBRARY_NAME.into(),
            icon: "📚".into(),
            enabled: false,
            scoring: Scoring { kind: "research".into(), ..Default::default() },
            automation: Automation { download_policy: DownloadPolicy::Manual, ..Default::default() },
            notify: NotifyRules { enabled: false, ..Default::default() },
            ..Default::default()
        }
    }

    pub fn is_library(&self) -> bool {
        self.kind == TopicKind::Library
    }

    /// Splits keyword entries that hold several keywords ("a, b; c") and drops blanks and duplicates.
    pub fn normalize(&mut self) {
        self.keywords = split_keywords(&self.keywords);
        self.excluded_keywords = split_keywords(&self.excluded_keywords);
    }
}

/// One keyword per entry: entries are split on commas, semicolons and line breaks,
/// trimmed, and deduplicated case-insensitively (first spelling wins).
pub fn split_keywords(entries: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in entries.iter().flat_map(|e| e.split([',', ';', '\n'])) {
        let k = part.split_whitespace().collect::<Vec<_>>().join(" ");
        if !k.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&k)) {
            out.push(k);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceConfig {
    /// Stable uuid within the topic.
    pub id: String,
    /// Registry kind, e.g. "arxiv", "rss", "reddit".
    pub kind: String,
    pub enabled: bool,
    /// User-facing label, e.g. "arXiv cs.AR".
    pub label: String,
    /// Kind-specific parameters, shaped by the kind's `FieldSpec`s.
    pub params: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scoring {
    /// "research" | "news" | "general". Picks the base rubric wording.
    pub kind: String,
    /// What makes an item valuable to this reader (extra guidance on top of the profile).
    pub value_criteria: String,
    /// What counts as credibility risk ("bullshit") for this topic.
    pub risk_criteria: String,
}

impl Default for Scoring {
    fn default() -> Self {
        Self { kind: "general".into(), value_criteria: String::new(), risk_criteria: String::new() }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DownloadPolicy {
    All,
    #[default]
    Relevant,
    Manual,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Automation {
    pub auto_triage: bool,
    pub auto_analyze: bool,
    /// Auto deep analysis only when triage value >= this.
    pub analyze_min_value: u8,
    pub download_policy: DownloadPolicy,
    /// Download documents when triage relevance >= this (policy "relevant").
    pub download_min_relevance: u8,
}

impl Default for Automation {
    fn default() -> Self {
        Self {
            auto_triage: true,
            auto_analyze: false,
            analyze_min_value: 75,
            download_policy: DownloadPolicy::Relevant,
            download_min_relevance: 50,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum NotifyMode {
    /// One message per qualifying item, as soon as it is scored.
    Instant,
    /// One message per scan listing all qualifying items.
    #[default]
    PerScan,
    Daily,
    Weekly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NotifyRules {
    pub enabled: bool,
    /// Ids of `Channel`s to send to.
    pub channel_ids: Vec<String>,
    pub min_value: u8,
    pub max_risk: u8,
    pub must_read_only: bool,
    pub mode: NotifyMode,
    /// Local hour (0-23) for daily/weekly digests.
    pub digest_hour: u8,
    /// 0 = Monday ... 6 = Sunday, for weekly digests.
    pub digest_weekday: u8,
    /// Open daily and weekly digests (and long per-scan messages) with a short AI-written briefing.
    pub briefing: bool,
}

impl Default for NotifyRules {
    fn default() -> Self {
        Self {
            enabled: true,
            channel_ids: vec![],
            min_value: 60,
            max_risk: 60,
            must_read_only: false,
            mode: NotifyMode::PerScan,
            digest_hour: 8,
            digest_weekday: 0,
            briefing: false,
        }
    }
}

// ------------------------------------------------------------------ items

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ItemStatus {
    #[default]
    New,
    Read,
    Archived,
}

impl ItemStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ItemStatus::New => "new",
            ItemStatus::Read => "read",
            ItemStatus::Archived => "archived",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "read" => ItemStatus::Read,
            "archived" => ItemStatus::Archived,
            _ => ItemStatus::New,
        }
    }
}

/// The reader's reaction to an item. Used to calibrate triage and to suggest topic changes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Feedback {
    /// Relevant and useful.
    Up,
    /// Not relevant.
    Down,
}

impl Feedback {
    pub fn as_str(&self) -> &'static str {
        match self {
            Feedback::Up => "up",
            Feedback::Down => "down",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "up" => Some(Feedback::Up),
            "down" => Some(Feedback::Down),
            _ => None,
        }
    }
}

/// What a source returns. Core dedupes by (topic, external_id) and links copies of the same
/// work or story to one primary item (see `core::grouping`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct NewItem {
    /// Globally stable id, prefixed by kind, e.g. "arxiv:2401.01234", "doi:10.1/x", "hn:123".
    pub external_id: String,
    pub source_kind: String,
    /// Human label, e.g. "arXiv", "r/hardware", "Chips and Cheese".
    pub source_label: String,
    pub title: String,
    pub authors: String,
    #[serde(rename = "abstract")]
    pub abstract_text: String,
    pub venue: String,
    pub url: String,
    pub pdf_url: Option<String>,
    /// "YYYY-MM-DD" when known.
    pub published: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    pub id: ItemId,
    pub topic_id: TopicId,
    pub external_id: String,
    pub source_kind: String,
    pub source_label: String,
    pub title: String,
    pub authors: String,
    #[serde(rename = "abstract")]
    pub abstract_text: String,
    pub venue: String,
    pub url: String,
    pub pdf_url: Option<String>,
    pub published: Option<String>,
    /// Unix seconds.
    pub fetched_at: i64,
    /// Local path of the downloaded document, if any.
    pub doc_path: Option<String>,
    pub status: ItemStatus,
    pub starred: bool,
    pub feedback: Option<Feedback>,
    pub triage: Option<Triage>,
    pub analysis: Option<Analysis>,
    /// Best available value score (analysis if present, else triage).
    pub value: Option<u8>,
    pub risk: Option<u8>,
    pub relevance: Option<u8>,
    /// "must-read" | "skim" | "skip" from the deep analysis.
    pub priority: Option<String>,
    pub analyzed_at: Option<i64>,
    pub error: Option<String>,
    /// Set on a copy: the primary item it was linked to. Copies are not listed, triaged or notified.
    pub duplicate_of: Option<ItemId>,
    /// The copies of this item reported by other sources, oldest first.
    pub also_on: Vec<ItemCopy>,
    /// Key of the Zotero item it was last sent as, if any.
    pub zotero_key: Option<String>,
}

/// What a topic would find if it were scanned now (nothing is stored).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicTest {
    /// One line per enabled source, in the topic's order.
    pub sources: Vec<SourceTest>,
    /// Everything the sources returned.
    pub fetched: u32,
    /// Titles dropped by the excluded keywords (the first of them) and how many there were.
    pub dropped: Vec<String>,
    pub dropped_count: u32,
    /// Returned more than once (several sources, same id or title).
    pub repeated: u32,
    /// Already in the topic, for a saved one.
    pub known: u32,
    /// What a scan would add, newest first (the first of them) and how many there are.
    pub new_items: Vec<NewItem>,
    pub new_count: u32,
    /// The earliest publication date asked for, "YYYY-MM-DD".
    pub since: String,
    /// What one quick triage has cost lately on the provider that does them, if known.
    pub triage_cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceTest {
    pub kind: String,
    pub label: String,
    pub found: u32,
    pub error: Option<String>,
}

/// One item of a topic test with the triage it would get.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TriageSample {
    pub external_id: String,
    pub triage: Option<Triage>,
    pub error: Option<String>,
}

/// Another source's report of the same work or story.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemCopy {
    pub id: ItemId,
    pub source_kind: String,
    pub source_label: String,
    pub title: String,
    /// Where to read this copy: the discussion page for forums, else the item's link.
    pub url: String,
    /// Short extra facts, e.g. "120 points · 45 comments" on Hacker News.
    pub note: String,
}

/// Lightweight row for the item list.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemRow {
    pub id: ItemId,
    pub topic_id: TopicId,
    pub title: String,
    pub authors: String,
    pub source_kind: String,
    pub source_label: String,
    pub venue: String,
    pub url: String,
    pub published: Option<String>,
    pub fetched_at: i64,
    pub status: ItemStatus,
    pub starred: bool,
    pub feedback: Option<Feedback>,
    pub value: Option<u8>,
    pub risk: Option<u8>,
    pub relevance: Option<u8>,
    /// True when value/risk come from triage only (show as approximate).
    pub scores_from_triage: bool,
    pub priority: Option<String>,
    pub one_liner: Option<String>,
    pub tags: Vec<String>,
    pub has_doc: bool,
    pub analyzed: bool,
    pub error: Option<String>,
    /// Source labels of this item's copies ("Hacker News", "r/hardware", ...).
    pub also_on: Vec<String>,
    /// Sent to Zotero before.
    pub in_zotero: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ItemFilter {
    pub topic_id: Option<TopicId>,
    /// "all" | "unread" | "starred" | "must-read" | "analyzed" | "not-analyzed" | "liked" | "disliked" |
    /// "unfinished" | "archived"
    pub view: String,
    pub min_value: Option<u8>,
    pub max_risk: Option<u8>,
    /// Space-separated words; all must match title/authors/venue/source/tags/summaries.
    pub search: Option<String>,
    /// "published" | "fetched" | "value" | "risk"
    pub sort: String,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicStats {
    pub topic_id: TopicId,
    pub total: u32,
    pub unread: u32,
    pub starred: u32,
    pub must_read: u32,
    pub liked: u32,
    pub disliked: u32,
    /// Items whose last triage or analysis failed and can be run again (archived ones aside).
    pub failed: u32,
    /// Items never scored although their topic scores new items (no AI provider at the time,
    /// a stopped scan, Scout closed mid-run).
    pub unscored: u32,
    /// The most common error among the failed items.
    pub failed_error: Option<String>,
}

/// What running the unfinished items again starts (or would start, on a dry run).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct UnfinishedRun {
    pub triage: u32,
    pub analyze: u32,
}

/// What moving items to another topic (or to My papers) did.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct MoveResult {
    pub moved: u32,
    /// Left where they were: the destination already has the same paper or story.
    pub already_there: u32,
}

/// A change to the few things that can be set for My papers. What is left out stays as it is.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct LibrarySettings {
    /// Who the reader is and what matters to them. Empty = an expert in each paper's own field.
    pub profile: Option<String>,
    /// Run the deep analysis as soon as a paper is saved.
    pub auto_analyze: Option<bool>,
}

/// A rated item shown to the model as an example of the reader's taste. Not sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackExample {
    pub feedback: Feedback,
    pub title: String,
    /// The triage one-liner, else the analysis tldr, else the start of the abstract.
    pub summary: String,
}

/// Proposed changes to a topic, learned from the reader's reactions. Nothing is saved
/// until the user applies it through the normal topic update.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicSuggestion {
    pub profile: String,
    pub keywords: Vec<String>,
    pub excluded_keywords: Vec<String>,
    /// Why, in a few sentences.
    pub rationale: String,
    /// How many liked and disliked items the proposal was based on.
    pub liked: u32,
    pub disliked: u32,
}

// ------------------------------------------------------------------ AI results

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Usage {
    pub provider: String,
    pub model: String,
    /// All input tokens, the cached ones included.
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// Input tokens read from the provider's prompt cache, billed at a fraction of the price.
    pub cache_read_tokens: u64,
    /// Input tokens written to the prompt cache, billed a little above the price.
    pub cache_write_tokens: u64,
    /// Web searches the provider ran for the call, billed apiece.
    pub web_searches: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Triage {
    pub relevance: u8,
    pub value: u8,
    pub risk: u8,
    pub one_liner: String,
    pub reason: String,
    pub tags: Vec<String>,
    pub usage: Usage,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RiskFactor {
    pub name: String,
    pub score: u8,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Analysis {
    pub value: u8,
    pub risk: u8,
    pub relevance: u8,
    pub novelty: Option<u8>,
    pub evidence_quality: Option<u8>,
    /// e.g. "idea", "simulation", "prototype", "production", "survey", "news", "opinion".
    pub maturity: Option<String>,
    /// "must-read" | "skim" | "skip"
    pub read_priority: String,
    pub tags: Vec<String>,
    pub tldr: String,
    pub why_it_matters: String,
    pub summary_markdown: String,
    pub key_points: Vec<String>,
    pub claims: Vec<String>,
    pub red_flags: Vec<String>,
    pub risk_breakdown: Vec<RiskFactor>,
    pub actionable_ideas: Vec<String>,
    pub questions_to_verify: Vec<String>,
    /// "full-document" | "extracted-text" | "abstract"
    pub based_on: String,
    /// Why there was no document to read, when the analysis is based on the abstract.
    pub doc_note: Option<String>,
    pub usage: Usage,
}

/// A highlight or note found by its words, with the item whose document it is on.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct NoteHit {
    pub annotation: Annotation,
    /// The item's title and where it is.
    pub title: String,
    pub topic_id: TopicId,
}

/// What opening an item's document in Scout comes to.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ReaderDoc {
    /// "pdf": Scout's reader shows it. "file": a document of another kind, for the system's
    /// viewer. "link": there is no document, only the item's page.
    pub kind: String,
    /// Size of the file.
    pub bytes: u64,
    /// With "link": the site gave the PDF only to a web browser, so a window of Scout's can
    /// fetch it the way one does.
    pub needs_browser: bool,
}

/// A highlight or note on an item's document: the reader's own, or one the assistant made
/// because the reader asked it to.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Annotation {
    /// 0 for one that has not been saved yet.
    pub id: i64,
    pub item_id: ItemId,
    /// "highlight" (a passage on a page) | "note" (free text, on a page or on the item) |
    /// "drawing" (lines drawn by hand on a page).
    pub kind: String,
    /// "yellow" | "green" | "blue" | "pink" | "purple"
    pub color: String,
    /// How a highlight is drawn: "fill" (colour over the text) | "underline" | "strike" (a line
    /// through it) | "box" (a frame around the passage) | "circle" | "arrow" (an arrow beside it).
    pub style: String,
    /// "reader" | "assistant"
    pub author: String,
    /// 1-based. None for a note on the item as a whole.
    pub page: Option<u32>,
    /// The highlighted text.
    pub quote: String,
    /// The text just before and after the passage.
    pub prefix: String,
    pub suffix: String,
    /// `[x, y, width, height]` as fractions of the page, one per line of the passage. For a
    /// drawing: the one box around it.
    pub rects: Vec<[f64; 4]>,
    /// A drawing's lines, each `[x, y, x, y, …]` as fractions of the page.
    pub strokes: Vec<Vec<f64>>,
    /// A diagram's blocks, connectors and words, as fractions of the page.
    pub shapes: Vec<Shape>,
    /// Markdown.
    pub comment: String,
    /// The answer it was saved from or, for the assistant's, the answer that made it.
    pub chat_id: Option<i64>,
    /// Unix seconds.
    pub created_at: i64,
    pub updated_at: i64,
}

/// The passage of the document a question is about: what the reader had selected.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AskContext {
    /// 1-based page of the passage, when known.
    pub page: Option<u32>,
    pub quote: String,
}

/// Something an answer was given from the network, with the search that found it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct LookupSource {
    /// "OpenAlex" | "Web search"
    pub service: String,
    /// The search terms that were sent.
    pub query: String,
    pub title: String,
    pub url: String,
}

/// Where the reader is in the document they have open beside the conversation.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ReaderView {
    /// The page on screen, 1-based.
    pub page: u32,
    /// Pages in the document.
    pub pages: u32,
}

/// A block of a diagram the assistant describes.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagramNode {
    /// The name connectors know it by.
    pub id: String,
    pub text: String,
    /// "box" | "round" | "ellipse" | "diamond" | "cylinder" | "note" | "text"
    pub shape: String,
    /// "" | "yellow" | "green" | "blue" | "pink" | "purple"
    pub color: String,
    /// Its cell in the diagram's grid, when the model placed it itself.
    pub col: Option<i32>,
    pub row: Option<i32>,
}

/// A connector between two blocks of a diagram.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagramEdge {
    pub from: String,
    pub to: String,
    pub label: String,
    pub dashed: bool,
    /// "end" | "both" | "none"
    pub arrow: String,
    pub color: String,
}

/// A line of a diagram drawn by hand: [x, y, x, y, …] in cells of the diagram's grid.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagramStroke {
    pub points: Vec<f64>,
    pub color: String,
}

/// A diagram as the assistant describes it. Scout places and draws it (`ai::diagram`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DiagramSpec {
    pub title: String,
    /// "down" | "right": the way blocks follow one another when Scout places them.
    pub flow: String,
    pub nodes: Vec<DiagramNode>,
    pub edges: Vec<DiagramEdge>,
    pub strokes: Vec<DiagramStroke>,
}

/// One thing drawn of a diagram. In a `Drawing`: in units of the height of its letters. On a
/// page (an annotation): as fractions of the page, `size` of its height.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Shape {
    /// A block ("box" | "round" | "ellipse" | "diamond" | "cylinder" | "note" | "text"), a
    /// connector ("line"), the words on one ("label"), a line drawn by hand ("stroke"), or the
    /// diagram's title ("title").
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// For "line" and "stroke": [x, y, x, y, …].
    pub points: Vec<f64>,
    /// Lines of text, one under the other.
    pub text: String,
    pub dashed: bool,
    /// For "line": "" | "end" | "both"
    pub arrow: String,
    pub color: String,
    /// The height of a letter.
    pub size: f64,
}

/// A diagram as Scout drew it from its description, with what its check found.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Drawing {
    pub width: f64,
    pub height: f64,
    pub shapes: Vec<Shape>,
    pub blocks: u32,
    pub connectors: u32,
    /// How many times connectors cross.
    pub crossings: u32,
    /// What is wrong with the description or the drawing, in words for the model.
    pub problems: Vec<String>,
    /// Whether the model saw a picture of it on the page: "" (not yet, or not at all) |
    /// "confirmed" | "corrected" (this is the corrected one) | "unclear" (it said neither yes
    /// nor how to correct it) | "unseen" (the provider could not take the picture)
    pub looked: String,
}

/// Something the assistant does on the open document with an answer: point at a place, mark
/// a passage or draw a diagram because the reader asked for it. Scout's reader finds a passage
/// by its words, and free space on the page for a diagram.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct DocAction {
    /// "show" (go there and point at it; marks nothing) | "highlight" | "underline" | "strike" |
    /// "box" | "circle" | "arrow" | "note" | "diagram"
    pub kind: String,
    /// 1-based.
    pub page: Option<u32>,
    /// The words of the passage, as the document has them. Empty: the page as a whole.
    pub quote: String,
    /// For a long passage of which `quote` is only the start: its last words.
    pub until: String,
    /// "" (the words themselves) | "figure" | "table" | "equation": the whole thing `quote`
    /// is the caption or the number of.
    pub target: String,
    /// For marks: "yellow" | "green" | "blue" | "pink" | "purple"
    pub color: String,
    /// A note kept with the mark.
    pub note: String,
    /// For "diagram": what the model described, and what Scout drew from it.
    pub diagram: Option<DiagramSpec>,
    pub drawing: Option<Drawing>,
}

/// What goes with a question beyond its text. Everything here is the reader's choice for this
/// one question: nothing is looked up online unless it says so.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AskOptions {
    pub context: Option<AskContext>,
    /// Set when the question is asked beside the open document: only then may the answer act
    /// on it.
    pub view: Option<ReaderView>,
    /// Search terms to look up in OpenAlex before answering (needs the setting to be on).
    pub lookups: Vec<String>,
    /// Let the AI provider search the web for this answer (needs the setting to be on).
    pub web_search: bool,
}

/// One message of the conversation about an item ("Ask about this").
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ChatMessage {
    pub id: i64,
    pub item_id: ItemId,
    /// "user" | "assistant"
    pub role: String,
    /// The question, or the answer as Markdown.
    pub content: String,
    /// On answers, what the model read: "full-document" | "extracted-text" | "abstract".
    pub based_on: Option<String>,
    /// On questions, the passage it was about.
    pub context: Option<AskContext>,
    /// On answers, what was looked up online for it. Empty for an answer from the item alone.
    pub sources: Vec<LookupSource>,
    /// On answers, what the assistant did on the open document with it.
    pub actions: Vec<DocAction>,
    /// Unix seconds.
    pub created_at: i64,
}

/// The latest briefing that opened a digest of a topic, shown at the top of its inbox.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicBriefing {
    pub topic_id: TopicId,
    /// Plain text; lines starting with "- " are bullets.
    pub text: String,
    /// Items in the digest it opened.
    pub item_count: u32,
    /// Unix seconds.
    pub created_at: i64,
}

/// A word Scout read on a scanned page, with its box as fractions of the page.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PageWord {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The text of one scanned page as Scout read it, line by line in reading order.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PageText {
    /// 1-based.
    pub page: u32,
    pub lines: Vec<Vec<PageWord>>,
}

/// Whether Scout can read scanned pages yet: it needs its text recognition files first.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrState {
    pub ready: bool,
    /// The size of the files to download, in bytes.
    pub download_bytes: u64,
}

/// The answer to one question about an item. Not sent to the UI as is.
#[derive(Debug, Clone, Default)]
pub struct ItemAnswer {
    /// Markdown.
    pub text: String,
    /// "full-document" | "extracted-text" | "recognised-text" | "abstract"
    pub based_on: String,
    pub usage: Usage,
    /// What the provider's web search read for the answer.
    pub web_sources: Vec<LookupSource>,
    /// What to do on the open document with the answer.
    pub actions: Vec<DocAction>,
}

// ------------------------------------------------------------------ AI providers

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    #[default]
    Anthropic,
    /// Any OpenAI-compatible Chat Completions endpoint: OpenAI, OpenRouter, Ollama, LM Studio, Groq...
    OpenaiCompatible,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    /// Empty = provider default.
    pub base_url: String,
    pub triage_model: String,
    pub deep_model: String,
    /// Send PDFs natively (Anthropic). Otherwise extracted text is sent.
    pub native_pdf: bool,
    /// USD per million tokens, used for the cost meter. 0 = unknown/free.
    pub triage_price_in: f64,
    pub triage_price_out: f64,
    pub deep_price_in: f64,
    pub deep_price_out: f64,
    /// Computed by the backend: an API key is stored for this provider.
    pub has_key: bool,
    /// Local providers like Ollama need no key.
    pub key_optional: bool,
}

// ------------------------------------------------------------------ dynamic forms

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    #[default]
    Text,
    Textarea,
    Password,
    Number,
    Bool,
    Select,
    /// List of strings, edited as one entry per line or as chips.
    List,
    Url,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FieldSpec {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    pub required: bool,
    pub default: Value,
    pub placeholder: String,
    pub help: String,
    pub options: Vec<SelectOption>,
    /// Stored in the OS keychain, never in the database or exports.
    pub secret: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceInfo {
    pub kind: String,
    pub name: String,
    pub description: String,
    /// "research" | "news" | "community" | "code" | "general"
    pub category: String,
    /// The source searches with the topic's keywords.
    pub uses_keywords: bool,
    pub fields: Vec<FieldSpec>,
    /// Set when the source accepts an optional API key (entered once in Settings) that
    /// raises its rate limit.
    pub api_key: Option<ApiKeyInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ApiKeyInfo {
    /// What the key changes and where to get one.
    pub help: String,
    /// Page where the user can create a key.
    pub url: String,
}

/// A paper found on OpenAlex by "Find a paper": the item it would become plus what
/// OpenAlex knows about it, and where it already is in the inbox.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Paper {
    #[serde(flatten)]
    pub item: NewItem,
    /// OpenAlex work id, e.g. "W2741809807".
    pub openalex_id: Option<String>,
    pub year: Option<i32>,
    pub cited_by_count: u32,
    /// OpenAlex ids of the works it cites.
    pub referenced_works: Vec<String>,
    /// OpenAlex keywords and topics.
    pub keywords: Vec<String>,
    /// The items it already is, one per topic.
    pub in_inbox: Vec<InboxRef>,
    /// Set when the paper was read from a PDF on the user's computer.
    pub local: Option<LocalPaper>,
}

/// A paper read from a PDF on the user's computer.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalPaper {
    /// The PDF, as the user picked it.
    pub path: String,
    /// "file:<first 16 hex of its SHA-256>": the paper's id when OpenAlex does not know it.
    pub file_id: String,
    /// Whether the paper was found on OpenAlex (its metadata then comes from there).
    pub matched: bool,
    /// The title the PDF itself prints; empty when none could be read. Kept when OpenAlex
    /// matches the paper, so a wrong match can be searched again by the PDF's own title.
    pub pdf_title: String,
    /// Why OpenAlex could not be asked about the paper (offline, rate limit, timeout).
    pub lookup_error: Option<String>,
    /// The PDF has no text Scout can read (a scan): only its file name is known.
    pub no_text: bool,
    /// The reference list as printed in the PDF.
    pub references: Vec<ParsedRef>,
}

/// One entry of a PDF's reference list, with what could be read from it.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedRef {
    pub raw: String,
    /// Bare lowercase DOI.
    pub doi: Option<String>,
    /// arXiv id without version.
    pub arxiv_id: Option<String>,
    /// A low-confidence title guess, only when there is no DOI or arXiv id.
    pub title: Option<String>,
    pub year: Option<i32>,
}

/// Where a paper already is in the inbox: a primary item and its best scores.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct InboxRef {
    pub topic_id: TopicId,
    pub item_id: ItemId,
    pub value: Option<u8>,
    pub risk: Option<u8>,
}

/// A paper to start from: an item, a typed reference (DOI, arXiv id, URL, title), a PDF, or
/// a paper already looked up (a "Find a paper" result, kept as the user confirmed it).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PaperRef {
    Item { id: ItemId },
    Ref { input: String },
    File { path: String },
    Paper { paper: Box<Paper> },
}

/// A topic drafted around one paper, not saved yet, and the paper it starts from (its first
/// item once the topic is created).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct TopicFromPaper {
    pub topic: Topic,
    pub paper: Paper,
    /// Why the AI could not refine the draft, when a provider is set up but failed.
    pub ai_error: Option<String>,
    /// Why OpenAlex could not be asked about the paper, when that failed.
    pub lookup_error: Option<String>,
}

/// What the papers of a citation graph are scored against.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum GraphBasis {
    /// The graph's topic: its description, reader profile and criteria, like items of its inbox.
    #[default]
    Topic,
    /// The paper the graph starts from: what each paper is worth to someone working from it.
    /// Always the case in "My papers", which has no topic to score for.
    Paper,
}

/// The papers around one paper: the works it cites and the works citing it, a few levels deep.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CitationGraph {
    /// Id of the paper it starts from (see [`GraphNode::id`]).
    pub seed_id: String,
    /// The topic whose scores and items it shows, if any.
    pub topic_id: Option<TopicId>,
    /// What its scores are measured against.
    pub basis: GraphBasis,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    /// Levels expanded from the seed.
    pub depth: u8,
    /// Some works were left out to keep the graph small.
    pub truncated: bool,
    /// For a PDF OpenAlex does not know: references in its list, and those not found online.
    pub reference_count: u32,
    pub unmatched_refs: u32,
}

/// One paper of a citation graph, with its scores for the graph's topic when known.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphNode {
    /// OpenAlex work id ("W…"), or "file:<hash>" for a PDF OpenAlex does not know.
    pub id: String,
    pub paper: Paper,
    /// Columns: negative = cited by the seed's side, 0 = the seed, positive = citing side.
    pub level: i8,
    /// The expansion round that found it (0 = the seed).
    pub round: u8,
    /// The item it is in the graph's topic.
    pub item_id: Option<ItemId>,
    pub value: Option<u8>,
    pub risk: Option<u8>,
    pub relevance: Option<u8>,
    pub one_liner: String,
    pub reason: String,
    /// "analysis" | "triage", or None while unscored.
    pub scores_from: Option<String>,
}

/// "from" cites "to".
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
}

/// Triage scores of graph papers, sent as they arrive (`scout://graph-scores`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphScores {
    /// The scoring run they belong to (see `score_graph`).
    pub run: u64,
    pub topic_id: TopicId,
    pub scores: Vec<GraphScore>,
    /// The run is over: finished, stopped or failed.
    pub done: bool,
    /// Papers of the run that could not be scored (set when `done`).
    pub errors: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphScore {
    pub work_id: String,
    pub value: Option<u8>,
    pub risk: Option<u8>,
    pub relevance: Option<u8>,
    pub one_liner: String,
    pub reason: String,
    /// Why this paper could not be scored.
    pub error: Option<String>,
}

/// A scoring run started by `score_graph`: the graph with what is already known, and the
/// papers being scored in the background.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphScoring {
    pub graph: CitationGraph,
    pub run: u64,
    pub pending: Vec<String>,
}

/// A paper that can be followed for new citations (OpenAlex work).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct FollowPaper {
    /// OpenAlex work id, e.g. "W2741809807".
    pub id: String,
    pub title: String,
    pub year: Option<i32>,
    /// The topic already has a source following it.
    pub following: bool,
}

/// An author who can be followed for new work (OpenAlex author).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct FollowAuthor {
    /// OpenAlex author id, e.g. "A5023888391".
    pub id: String,
    pub name: String,
    /// Bare ORCID, e.g. "0000-0002-1825-0097".
    pub orcid: Option<String>,
    /// Short context for telling namesakes apart: institution, number of works.
    pub detail: String,
    pub following: bool,
}

/// What an item's paper offers to follow: the paper itself and its first authors.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct FollowTargets {
    pub paper: Option<FollowPaper>,
    pub authors: Vec<FollowAuthor>,
}

/// Result of following a paper or author from the reader.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FollowResult {
    /// The topic as saved.
    pub topic: Topic,
    /// False when the topic already followed it (nothing changed).
    pub added: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ChannelInfo {
    pub kind: String,
    pub name: String,
    pub description: String,
    pub fields: Vec<FieldSpec>,
    /// Markdown shown in the UI explaining how to set the channel up.
    pub setup_help: String,
}

// ------------------------------------------------------------------ notification channels

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Channel {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub enabled: bool,
    /// Non-secret params only.
    pub params: Value,
    /// Computed by the backend: keys of secret fields that have a stored value.
    pub stored_secrets: Vec<String>,
}

// ------------------------------------------------------------------ settings

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct QuietHours {
    pub enabled: bool,
    /// "HH:MM" local time.
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageTemplate {
    /// Placeholders: {topic} {count} {title} {value} {risk} {priority} {tldr} {url} {source}
    pub title: String,
    pub item_line: String,
}

impl Default for MessageTemplate {
    fn default() -> Self {
        Self {
            title: "Scout · {topic}: {count} new".into(),
            item_line: "{title}\nValue {value} · Risk {risk} · {source}\n{tldr}\n{url}".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// "system" | "light" | "dark"
    pub theme: String,
    pub start_with_os: bool,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    /// Sent to arXiv/OpenAlex/Crossref as a polite contact. Optional.
    pub contact_email: String,
    /// Empty = <data dir>/documents.
    pub download_dir: String,
    pub active_provider: Option<String>,
    /// The provider for quick triage and citation graph scoring. None = the active one.
    pub triage_provider: Option<String>,
    /// Parallel AI requests.
    pub ai_concurrency: u8,
    pub quiet_hours: QuietHours,
    /// 0 = unlimited.
    pub max_notifications_per_hour: u32,
    pub template: MessageTemplate,
    pub check_updates: bool,
    /// Also offer beta versions (GitHub pre-releases).
    pub beta_updates: bool,
    /// Monthly AI spend warning in USD. 0 = off.
    pub monthly_budget_usd: f64,
    /// Once the budget is reached, scans stop scoring and analyzing on their own until next
    /// month. What the reader starts by hand still runs.
    pub budget_stops_scans: bool,
    /// Ask Unpaywall for an open-access PDF when an item with a DOI has none. Needs the contact email.
    pub open_access_lookup: bool,
    /// The reader may let the assistant look up related papers in OpenAlex, question by question.
    pub assistant_scholar_lookup: bool,
    /// The reader may let the AI provider search the web for an answer, question by question.
    pub assistant_web_search: bool,
    /// A diagram the assistant drew is shown to the model once, as a picture of the page it
    /// is on, to confirm or correct it (one more request for every diagram).
    pub assistant_diagram_look: bool,
    pub onboarding_done: bool,
    pub zotero: ZoteroSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            start_with_os: false,
            minimize_to_tray: true,
            start_minimized: false,
            contact_email: String::new(),
            download_dir: String::new(),
            active_provider: None,
            triage_provider: None,
            ai_concurrency: 3,
            quiet_hours: QuietHours { enabled: false, start: "22:00".into(), end: "07:00".into() },
            max_notifications_per_hour: 20,
            template: MessageTemplate::default(),
            check_updates: true,
            beta_updates: false,
            monthly_budget_usd: 0.0,
            budget_stops_scans: false,
            open_access_lookup: true,
            assistant_scholar_lookup: false,
            assistant_web_search: false,
            assistant_diagram_look: true,
            onboarding_done: false,
            zotero: ZoteroSettings::default(),
        }
    }
}

/// Where and how items are sent to Zotero. The API key itself is in the keychain.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoteroSettings {
    /// Zotero user id of the stored key. 0 = not set up.
    pub user_id: u64,
    pub username: String,
    /// Target collection key. Empty = library root.
    pub collection_key: String,
    pub collection_name: String,
    /// Add Scout's tags and the Value/Risk scores as Zotero tags.
    pub include_tags: bool,
    /// Attach the TL;DR as a child note.
    pub attach_note: bool,
}

impl Default for ZoteroSettings {
    fn default() -> Self {
        Self {
            user_id: 0,
            username: String::new(),
            collection_key: String::new(),
            collection_name: String::new(),
            include_tags: true,
            attach_note: true,
        }
    }
}

/// The Zotero account behind an API key.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoteroAccount {
    pub user_id: u64,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoteroCollection {
    pub key: String,
    /// Full path, e.g. "Reading / Hardware".
    pub name: String,
}

/// Outcome of sending items to Zotero.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoteroSendResult {
    pub sent: u32,
    /// Already in Zotero and not sent again.
    pub skipped: u32,
    pub failed: Vec<ZoteroFailure>,
    /// Child notes that could not be created (the items themselves were).
    pub notes_failed: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ZoteroFailure {
    pub item_id: ItemId,
    pub title: String,
    pub message: String,
}

// ------------------------------------------------------------------ status, logs, usage

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ScanStatus {
    pub running: bool,
    pub topic_id: Option<TopicId>,
    pub topic_name: String,
    /// "collecting" | "triaging" | "downloading" | "analyzing" | "notifying" | "idle"
    pub phase: String,
    pub done: u32,
    pub total: u32,
    /// Item ids with an AI request in flight.
    pub busy_items: Vec<ItemId>,
    /// Unix seconds of the next scheduled scan of any topic.
    pub next_scan_at: Option<i64>,
    /// Scheduled scans are paused.
    pub paused: bool,
    /// AI spend since the start of the month.
    pub month_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LogEntry {
    /// Unix milliseconds.
    pub ts: i64,
    /// "info" | "warn" | "error"
    pub level: String,
    pub topic_id: Option<TopicId>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageRow {
    pub label: String,
    pub calls: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageSummary {
    /// Days covered.
    pub days: u32,
    pub total: UsageRow,
    pub by_topic: Vec<UsageRow>,
    pub by_model: Vec<UsageRow>,
    /// label = "YYYY-MM-DD"
    pub by_day: Vec<UsageRow>,
    /// By kind of work: triage, deep analysis, questions...
    pub by_kind: Vec<UsageRow>,
    /// Spend since the start of the calendar month, whatever `days` is.
    pub month_cost_usd: f64,
}

/// A backup file: what it holds and when it was made.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupInfo {
    pub path: String,
    /// Unix seconds.
    pub created_at: i64,
    /// The Scout version that wrote it.
    pub app_version: String,
    pub topics: u32,
    pub items: u32,
    pub documents: u32,
    pub with_documents: bool,
    /// Size of the file.
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub url: String,
    pub notes: String,
    /// The in-app updater can install it (false on Linux .deb/.rpm installs).
    pub installable: bool,
    /// The release is a beta version.
    pub prerelease: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_joined_keywords() {
        let raw =
            vec!["RISC-V core, vector extension;  branch   predictor".to_string(), "risc-v core".into(), " ".into()];
        assert_eq!(split_keywords(&raw), vec!["RISC-V core", "vector extension", "branch predictor"]);
    }
}

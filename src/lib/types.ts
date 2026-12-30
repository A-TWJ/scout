// Mirrors src-tauri/src/models.rs. Change both files together.

export type TopicId = number;
export type ItemId = number;

export type DownloadPolicy = "all" | "relevant" | "manual";
export type NotifyMode = "instant" | "per-scan" | "daily" | "weekly";
export type ItemStatus = "new" | "read" | "archived";
/** The reader's reaction: "up" = relevant and useful, "down" = not relevant. */
export type Feedback = "up" | "down";
export type ProviderKind = "anthropic" | "openai-compatible";
export type FieldKind = "text" | "textarea" | "password" | "number" | "bool" | "select" | "list" | "url";
export type ItemView = "all" | "unread" | "starred" | "must-read" | "analyzed" | "not-analyzed" | "liked" | "disliked" | "unfinished" | "archived";
export type ItemSort = "published" | "fetched" | "value" | "risk";

export interface SourceConfig {
  id: string;
  kind: string;
  enabled: boolean;
  label: string;
  params: Record<string, unknown>;
}

export interface Scoring {
  kind: "research" | "news" | "general" | string;
  valueCriteria: string;
  riskCriteria: string;
}

export interface Automation {
  autoTriage: boolean;
  autoAnalyze: boolean;
  analyzeMinValue: number;
  downloadPolicy: DownloadPolicy;
  downloadMinRelevance: number;
}

export interface NotifyRules {
  enabled: boolean;
  channelIds: string[];
  minValue: number;
  maxRisk: number;
  mustReadOnly: boolean;
  mode: NotifyMode;
  digestHour: number;
  digestWeekday: number;
  /** Open daily and weekly digests (and long per-scan messages) with a short AI-written briefing. */
  briefing: boolean;
}

export interface Topic {
  id: TopicId;
  /** "library" is My papers: the built-in place for papers saved without a topic. */
  kind: "topic" | "library";
  name: string;
  description: string;
  profile: string;
  keywords: string[];
  excludedKeywords: string[];
  color: string;
  icon: string;
  enabled: boolean;
  scanIntervalMinutes: number;
  lookbackDays: number;
  maxResultsPerSource: number;
  sources: SourceConfig[];
  scoring: Scoring;
  automation: Automation;
  notify: NotifyRules;
  createdAt: number;
  lastScan: number | null;
}

export interface Usage {
  provider: string;
  model: string;
  /** All input tokens, the cached ones included. */
  inputTokens: number;
  outputTokens: number;
  cacheReadTokens?: number;
  cacheWriteTokens?: number;
}

export interface Triage {
  relevance: number;
  value: number;
  risk: number;
  oneLiner: string;
  reason: string;
  tags: string[];
  usage: Usage;
}

export interface RiskFactor {
  name: string;
  score: number;
  note: string;
}

export interface Analysis {
  value: number;
  risk: number;
  relevance: number;
  novelty: number | null;
  evidenceQuality: number | null;
  maturity: string | null;
  readPriority: "must-read" | "skim" | "skip" | string;
  tags: string[];
  tldr: string;
  whyItMatters: string;
  summaryMarkdown: string;
  keyPoints: string[];
  claims: string[];
  redFlags: string[];
  riskBreakdown: RiskFactor[];
  actionableIdeas: string[];
  questionsToVerify: string[];
  basedOn: "full-document" | "extracted-text" | "abstract" | string;
  /** Why there was no document to read, when the analysis is based on the abstract. */
  docNote: string | null;
  usage: Usage;
}

/** The latest briefing that opened a digest of a topic. */
export interface TopicBriefing {
  topicId: TopicId;
  /** Plain text; lines starting with "- " are bullets. */
  text: string;
  itemCount: number;
  createdAt: number;
}

/** One message of the conversation about an item ("Ask about this"). */
export type HighlightColor = "yellow" | "green" | "blue" | "pink" | "purple";

/** How a highlight is drawn: colour over the text, a line under or through it, a frame or a
 *  circle around it, or an arrow beside it. */
export type MarkStyle = "fill" | "underline" | "strike" | "box" | "circle" | "arrow";

/** A highlight, note or drawing on an item's document: the reader's own, or one the assistant
 *  made because the reader asked it to (models.rs Annotation). */
export interface Annotation {
  /** 0 for one that has not been saved yet. */
  id: number;
  itemId: ItemId;
  /** "highlight": a passage on a page. "note": free text, on a page or on the item.
   *  "drawing": lines drawn by hand on a page. */
  kind: "highlight" | "note" | "drawing" | "diagram";
  color: HighlightColor;
  style: MarkStyle;
  author: "reader" | "assistant";
  /** 1-based; null for a note on the item as a whole. */
  page: number | null;
  quote: string;
  prefix: string;
  suffix: string;
  /** [x, y, width, height] as fractions of the page, one per line of the passage. For a
   *  drawing: the one box around it. */
  rects: [number, number, number, number][];
  /** A drawing's lines, each [x, y, x, y, …] as fractions of the page. */
  strokes: number[][];
  /** A diagram's blocks, connectors and words, as fractions of the page. */
  shapes: Shape[];
  /** Markdown. */
  comment: string;
  /** The answer it was saved from or, for the assistant's, the answer that made it. */
  chatId: number | null;
  createdAt: number;
  updatedAt: number;
}

/** A highlight or note found by its words, with the item whose document it is on. */
export interface NoteHit {
  annotation: Annotation;
  title: string;
  topicId: TopicId;
}

/** The passage of the document a question is about: what the reader had selected. */
export interface AskContext {
  page: number | null;
  quote: string;
}

/** Something an answer was given from the network, with the search that found it. */
export interface LookupSource {
  /** "OpenAlex" | "Web search" */
  service: string;
  query: string;
  title: string;
  url: string;
}

/** Where the reader is in the document they have open beside the conversation. */
export interface ReaderView {
  page: number;
  pages: number;
}

/** One thing drawn of a diagram (models.rs Shape): a block, a connector ("line"), the words on
 *  one ("label"), a line drawn by hand ("stroke") or the title. In a `Drawing`, in units of the
 *  height of its letters; on a page, as fractions of the page. */
export interface Shape {
  kind: "box" | "round" | "ellipse" | "diamond" | "cylinder" | "note" | "text" | "line" | "label" | "stroke" | "title";
  x: number;
  y: number;
  w: number;
  h: number;
  /** For "line" and "stroke": [x, y, x, y, …]. */
  points: number[];
  /** Lines of text, one under the other. */
  text: string;
  dashed: boolean;
  arrow: "" | "end" | "both";
  color: HighlightColor | "";
  /** The height of a letter. */
  size: number;
}

/** A diagram as Scout drew it from the assistant's description, with what its check found. */
export interface Drawing {
  width: number;
  height: number;
  shapes: Shape[];
  blocks: number;
  connectors: number;
  /** How many times connectors cross. */
  crossings: number;
  /** What is wrong with it, in words written for the model. */
  problems: string[];
  /** Whether the model saw a picture of it on the page, and what it made of it. */
  looked: "" | "confirmed" | "corrected" | "unclear";
}

/** Something the assistant does on the open document with an answer (models.rs DocAction).
 *  The reader finds the passage by its words, and room on the page for a diagram. */
export interface DocAction {
  /** "show": go there and point at it, marking nothing. "diagram": draw one on the page. The
   *  others mark or note the passage. */
  kind: "show" | "highlight" | "underline" | "strike" | "box" | "circle" | "arrow" | "note" | "diagram";
  page: number | null;
  /** The words of the passage. Empty: the page as a whole. */
  quote: string;
  /** For a long passage of which `quote` is the start: its last words. */
  until: string;
  /** Set when `quote` is the caption or the number of one of these, meant as a whole. */
  target: "" | "figure" | "table" | "equation";
  /** For marks; "" for the usual yellow. */
  color: HighlightColor | "";
  note: string;
  /** For "diagram": what the assistant described (its title is all the reader needs of it),
   *  and what Scout drew from it. */
  diagram: { title: string } | null;
  drawing: Drawing | null;
}

/** A word Scout read on a scanned page, with its box as fractions of the page. */
export interface PageWord {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The text of one scanned page as Scout read it, line by line (models.rs PageText). */
export interface PageText {
  page: number;
  lines: PageWord[][];
}

/** Whether Scout can read scanned pages yet: it downloads what that takes once. */
export interface OcrState {
  ready: boolean;
  downloadBytes: number;
}

/** What goes with one question. Nothing is looked up online unless it says so. */
export interface AskOptions {
  context?: AskContext | null;
  /** Set when the question is asked beside the open document: only then may the answer act on it. */
  view?: ReaderView | null;
  /** Search terms to look up in OpenAlex first (needs the setting to be on). */
  lookups?: string[];
  /** Let the AI provider search the web for this answer (needs the setting to be on). */
  webSearch?: boolean;
}

/** What opening an item's document comes to: Scout's reader, the system's viewer, or the web page. */
export interface ReaderDoc {
  kind: "pdf" | "file" | "link";
  bytes: number;
  /** With "link": the site gave the PDF only to a web browser, so a window of Scout's can fetch it. */
  needsBrowser: boolean;
}

export interface ChatMessage {
  id: number;
  itemId: ItemId;
  role: "user" | "assistant" | string;
  /** The question, or the answer as Markdown. */
  content: string;
  /** On answers, what the model read. */
  basedOn: "full-document" | "extracted-text" | "recognised-text" | "abstract" | string | null;
  /** On questions, the passage it was about. */
  context?: AskContext | null;
  /** On answers, what was looked up online for it. */
  sources?: LookupSource[];
  /** On answers, what the assistant did on the open document with it. */
  actions?: DocAction[];
  createdAt: number;
}

export interface Item {
  id: ItemId;
  topicId: TopicId;
  externalId: string;
  sourceKind: string;
  sourceLabel: string;
  title: string;
  authors: string;
  abstract: string;
  venue: string;
  url: string;
  pdfUrl: string | null;
  published: string | null;
  fetchedAt: number;
  docPath: string | null;
  status: ItemStatus;
  starred: boolean;
  feedback: Feedback | null;
  triage: Triage | null;
  analysis: Analysis | null;
  value: number | null;
  risk: number | null;
  relevance: number | null;
  priority: string | null;
  analyzedAt: number | null;
  error: string | null;
  /** Set on a copy: the primary item it was linked to. */
  duplicateOf: ItemId | null;
  /** Copies of this item reported by other sources, oldest first. */
  alsoOn: ItemCopy[];
  /** Key of the Zotero item it was last sent as. */
  zoteroKey: string | null;
}

/** Another source's report of the same work or story. */
export interface ItemCopy {
  id: ItemId;
  sourceKind: string;
  sourceLabel: string;
  title: string;
  /** The discussion page for forums, else the item's link. */
  url: string;
  /** Short extra facts, e.g. "120 points · 45 comments". */
  note: string;
}

export interface ItemRow {
  id: ItemId;
  topicId: TopicId;
  title: string;
  authors: string;
  sourceKind: string;
  sourceLabel: string;
  venue: string;
  url: string;
  published: string | null;
  fetchedAt: number;
  status: ItemStatus;
  starred: boolean;
  feedback: Feedback | null;
  value: number | null;
  risk: number | null;
  relevance: number | null;
  scoresFromTriage: boolean;
  priority: string | null;
  oneLiner: string | null;
  tags: string[];
  hasDoc: boolean;
  analyzed: boolean;
  error: string | null;
  /** Source labels of this item's copies. */
  alsoOn: string[];
  /** Sent to Zotero before. */
  inZotero: boolean;
}

export interface ItemFilter {
  topicId?: TopicId | null;
  view: ItemView;
  minValue?: number | null;
  maxRisk?: number | null;
  search?: string | null;
  sort: ItemSort;
  limit?: number | null;
  offset?: number | null;
}

export interface TopicStats {
  topicId: TopicId;
  total: number;
  unread: number;
  starred: number;
  mustRead: number;
  liked: number;
  disliked: number;
  /** Items whose last triage or analysis failed and can be run again (archived ones aside). */
  failed: number;
  /** Items never scored although their topic scores what comes in. */
  unscored: number;
  /** The most common error among the failed items. */
  failedError: string | null;
}

/** What running the unfinished items again starts, or would start on a dry run. */
export interface UnfinishedRun {
  triage: number;
  analyze: number;
}

/** What moving items to another topic (or to My papers) did. */
export interface MoveResult {
  moved: number;
  /** Left where they were: the destination already has the same paper or story. */
  alreadyThere: number;
}

/** A change to the few things that can be set for My papers. What is left out stays as it is. */
export interface LibrarySettings {
  /** Who the reader is and what matters to them. Empty = an expert in each paper's own field. */
  profile?: string;
  /** Run the deep analysis as soon as a paper is saved. */
  autoAnalyze?: boolean;
}

/** Proposed profile and keywords learned from the reader's reactions (models.rs TopicSuggestion). */
export interface TopicSuggestion {
  profile: string;
  keywords: string[];
  excludedKeywords: string[];
  rationale: string;
  liked: number;
  disliked: number;
}

export interface ProviderConfig {
  id: string;
  kind: ProviderKind;
  name: string;
  baseUrl: string;
  triageModel: string;
  deepModel: string;
  nativePdf: boolean;
  triagePriceIn: number;
  triagePriceOut: number;
  deepPriceIn: number;
  deepPriceOut: number;
  hasKey: boolean;
  keyOptional: boolean;
}

export interface SelectOption {
  value: string;
  label: string;
}

export interface FieldSpec {
  key: string;
  label: string;
  kind: FieldKind;
  required: boolean;
  default: unknown;
  placeholder: string;
  help: string;
  options: SelectOption[];
  secret: boolean;
}

export interface SourceInfo {
  kind: string;
  name: string;
  description: string;
  category: "research" | "news" | "community" | "code" | "general" | string;
  usesKeywords: boolean;
  fields: FieldSpec[];
  /** Set when the source accepts an optional API key (entered once in Settings). */
  apiKey: ApiKeyInfo | null;
}

export interface ApiKeyInfo {
  /** What the key changes and where to get one. */
  help: string;
  /** Page where a key can be created. */
  url: string;
}

export interface ChannelInfo {
  kind: string;
  name: string;
  description: string;
  fields: FieldSpec[];
  setupHelp: string;
}

export interface Channel {
  id: string;
  kind: string;
  name: string;
  enabled: boolean;
  params: Record<string, unknown>;
  storedSecrets: string[];
}

export interface QuietHours {
  enabled: boolean;
  start: string;
  end: string;
}

export interface MessageTemplate {
  title: string;
  itemLine: string;
}

export interface Settings {
  theme: "system" | "light" | "dark";
  startWithOs: boolean;
  minimizeToTray: boolean;
  startMinimized: boolean;
  contactEmail: string;
  downloadDir: string;
  activeProvider: string | null;
  /** The provider for quick triage and citation graph scoring. null = the active one. */
  triageProvider: string | null;
  aiConcurrency: number;
  quietHours: QuietHours;
  maxNotificationsPerHour: number;
  template: MessageTemplate;
  checkUpdates: boolean;
  /** Also offer beta versions (GitHub pre-releases). */
  betaUpdates: boolean;
  monthlyBudgetUsd: number;
  /** Once the budget is reached, scans stop scoring and analyzing on their own until next month. */
  budgetStopsScans: boolean;
  /** Ask Unpaywall for an open-access PDF when an item with a DOI has none. Needs the contact email. */
  openAccessLookup: boolean;
  /** The reader may let the assistant look up related papers in OpenAlex, question by question. */
  assistantScholarLookup: boolean;
  /** The reader may let the AI provider search the web for an answer, question by question. */
  assistantWebSearch: boolean;
  /** A diagram the assistant drew is shown to the model once, as a picture, to confirm or correct it. */
  assistantDiagramLook: boolean;
  onboardingDone: boolean;
  zotero: ZoteroSettings;
}

/** Where and how items are sent to Zotero. The API key itself is in the keychain. */
export interface ZoteroSettings {
  /** Zotero user id of the stored key. 0 = not set up. */
  userId: number;
  username: string;
  /** Target collection key. Empty = library root. */
  collectionKey: string;
  collectionName: string;
  includeTags: boolean;
  attachNote: boolean;
}

export interface ZoteroAccount {
  userId: number;
  username: string;
}

export interface ZoteroCollection {
  key: string;
  /** Full path, e.g. "Reading / Hardware". */
  name: string;
}

export interface ZoteroSendResult {
  sent: number;
  /** Already in Zotero and not sent again. */
  skipped: number;
  failed: ZoteroFailure[];
  /** Child notes that could not be created. */
  notesFailed: number;
}

export interface ZoteroFailure {
  itemId: ItemId;
  title: string;
  message: string;
}

export interface ScanStatus {
  running: boolean;
  topicId: TopicId | null;
  topicName: string;
  phase: "collecting" | "triaging" | "downloading" | "analyzing" | "notifying" | "idle" | string;
  done: number;
  total: number;
  busyItems: ItemId[];
  nextScanAt: number | null;
  /** Scheduled scans are paused. */
  paused: boolean;
  /** AI spend since the start of the month. */
  monthCostUsd: number;
}

export interface LogEntry {
  ts: number;
  level: "info" | "warn" | "error";
  topicId: TopicId | null;
  message: string;
}

export interface UsageRow {
  label: string;
  calls: number;
  inputTokens: number;
  outputTokens: number;
  costUsd: number;
}

export interface UsageSummary {
  days: number;
  total: UsageRow;
  byTopic: UsageRow[];
  byModel: UsageRow[];
  byDay: UsageRow[];
  /** By kind of work: triage, deep analysis, questions... */
  byKind: UsageRow[];
  /** Spend since the start of the calendar month, whatever `days` is. */
  monthCostUsd: number;
}

/** What a topic would find if it were scanned now (models.rs TopicTest). Nothing is stored. */
export interface TopicTest {
  sources: SourceTest[];
  fetched: number;
  /** Titles dropped by the excluded keywords (the first of them) and how many there were. */
  dropped: string[];
  droppedCount: number;
  /** Returned more than once (several sources, same id or title). */
  repeated: number;
  /** Already in the topic, for a saved one. */
  known: number;
  /** What a scan would add, newest first (the first of them) and how many there are. */
  newItems: NewItemPreview[];
  newCount: number;
  /** The earliest publication date asked for, "YYYY-MM-DD". */
  since: string;
  /** What one quick triage has cost lately, if known. */
  triageCostUsd: number | null;
}

export interface SourceTest {
  kind: string;
  label: string;
  found: number;
  error: string | null;
}

/** One item of a topic test with the triage it would get. */
export interface TriageSample {
  externalId: string;
  triage: Triage | null;
  error: string | null;
}

/** A backup file: what it holds and when it was made. */
export interface BackupInfo {
  path: string;
  /** Unix seconds. */
  createdAt: number;
  appVersion: string;
  topics: number;
  items: number;
  documents: number;
  withDocuments: boolean;
  bytes: number;
}

export interface UpdateInfo {
  current: string;
  latest: string;
  available: boolean;
  url: string;
  notes: string;
  /** The in-app updater can install it (false on Linux .deb/.rpm installs). */
  installable: boolean;
  /** The release is a beta version. */
  prerelease: boolean;
}

export type ExportFormat = "markdown" | "bibtex" | "csv" | "json";

/** What a source returns (models.rs NewItem). Used for source previews. */
export interface NewItemPreview {
  externalId: string;
  sourceKind: string;
  sourceLabel: string;
  title: string;
  authors: string;
  abstract: string;
  venue: string;
  url: string;
  pdfUrl: string | null;
  published: string | null;
}

/** A paper found by "Find a paper" (models.rs Paper): the item it would become plus OpenAlex metadata. */
export interface Paper extends NewItemPreview {
  /** OpenAlex work id, e.g. "W2741809807". */
  openalexId: string | null;
  year: number | null;
  citedByCount: number;
  /** OpenAlex ids of the works it cites. */
  referencedWorks: string[];
  /** OpenAlex keywords and topics. */
  keywords: string[];
  /** The items it already is, one per topic. */
  inInbox: InboxRef[];
  /** Set when the paper was read from a PDF on the user's computer. */
  local: LocalPaper | null;
}

/** A paper read from a PDF on the user's computer (models.rs LocalPaper). */
export interface LocalPaper {
  /** The PDF, as the user picked it. */
  path: string;
  /** "file:<hash>": the paper's id when OpenAlex does not know it. */
  fileId: string;
  /** Whether the paper was found on OpenAlex. */
  matched: boolean;
  /** The title the PDF itself prints; empty when none could be read. */
  pdfTitle: string;
  /** Why OpenAlex could not be asked about the paper (offline, rate limit, timeout). */
  lookupError: string | null;
  /** The PDF has no text Scout can read (a scan): only its file name is known. */
  noText: boolean;
  /** The reference list as printed in the PDF. */
  references: ParsedRef[];
}

/** One entry of a PDF's reference list (models.rs ParsedRef). */
export interface ParsedRef {
  raw: string;
  doi: string | null;
  arxivId: string | null;
  /** A low-confidence title guess, only without DOI or arXiv id. */
  title: string | null;
  year: number | null;
}

/** Where a paper already is in the inbox (models.rs InboxRef). */
export interface InboxRef {
  topicId: TopicId;
  itemId: ItemId;
  value: number | null;
  risk: number | null;
}

/** A paper to start from: an item, a typed reference (DOI, arXiv id, URL, title), a PDF, or a
 *  paper already looked up (models.rs PaperRef). */
export type PaperRef =
  | { kind: "item"; id: ItemId }
  | { kind: "ref"; input: string }
  | { kind: "file"; path: string }
  | { kind: "paper"; paper: Paper };

/** A topic drafted around one paper, not saved yet (models.rs TopicFromPaper). */
export interface TopicFromPaper {
  topic: Topic;
  /** The paper it starts from; it becomes the topic's first item. */
  paper: Paper;
  /** Why the AI could not refine the draft, when a provider is set up but failed. */
  aiError: string | null;
  /** Why OpenAlex could not be asked about the paper, when that failed. */
  lookupError: string | null;
}

/** The papers around one paper, a few levels deep (models.rs CitationGraph). */
/** What a citation graph's papers are scored against: the graph's topic, or the paper it
 *  starts from (always the paper in My papers, which has no topic). */
export type GraphBasis = "topic" | "paper";

export interface CitationGraph {
  /** Id of the paper it starts from (see GraphNode.id). */
  seedId: string;
  /** The topic whose scores and items it shows, if any. */
  topicId: TopicId | null;
  /** What its scores are measured against. */
  basis: GraphBasis;
  nodes: GraphNode[];
  edges: GraphEdge[];
  /** Levels expanded from the seed. */
  depth: number;
  /** Some works were left out to keep the graph small. */
  truncated: boolean;
  /** For a PDF OpenAlex does not know: references in its list, and those not found online. */
  referenceCount: number;
  unmatchedRefs: number;
}

/** One paper of a citation graph, with its scores for the graph's topic (models.rs GraphNode). */
export interface GraphNode {
  /** OpenAlex work id ("W…"), or "file:<hash>" for a PDF OpenAlex does not know. */
  id: string;
  paper: Paper;
  /** Column: negative = cited side, 0 = the seed, positive = citing side. */
  level: number;
  /** The expansion round that found it (0 = the seed). */
  round: number;
  /** The item it is in the graph's topic. */
  itemId: ItemId | null;
  value: number | null;
  risk: number | null;
  relevance: number | null;
  oneLiner: string;
  reason: string;
  scoresFrom: "analysis" | "triage" | null;
}

/** "from" cites "to" (models.rs GraphEdge). */
export interface GraphEdge {
  from: string;
  to: string;
}

/** Triage scores of graph papers as they arrive, `scout://graph-scores` (models.rs GraphScores). */
export interface GraphScores {
  /** The scoring run they belong to (GraphScoring.run). */
  run: number;
  topicId: TopicId;
  scores: GraphScore[];
  /** The run is over: finished, stopped or failed. */
  done: boolean;
  /** Papers of the run that could not be scored (set when done). */
  errors: number;
}

export interface GraphScore {
  workId: string;
  value: number | null;
  risk: number | null;
  relevance: number | null;
  oneLiner: string;
  reason: string;
  /** Why this paper could not be scored. */
  error: string | null;
}

/** A scoring run: the graph with the scores already known, and the papers being scored (models.rs GraphScoring). */
export interface GraphScoring {
  graph: CitationGraph;
  run: number;
  pending: string[];
}

/** A paper that can be followed for new citations (models.rs FollowPaper). */
export interface FollowPaper {
  /** OpenAlex work id, e.g. "W2741809807". */
  id: string;
  title: string;
  year: number | null;
  /** The topic already has a source following it. */
  following: boolean;
}

/** An author who can be followed for new work (models.rs FollowAuthor). */
export interface FollowAuthor {
  /** OpenAlex author id, e.g. "A5023888391". */
  id: string;
  name: string;
  orcid: string | null;
  /** Institution and number of works, to tell namesakes apart. */
  detail: string;
  following: boolean;
}

export interface FollowTargets {
  paper: FollowPaper | null;
  authors: FollowAuthor[];
}

export interface FollowResult {
  topic: Topic;
  /** False when the topic already followed it. */
  added: boolean;
}

/** Source kinds that follow one paper ("citations") or one author ("author") on OpenAlex. */
export type FollowKind = "citations" | "author";

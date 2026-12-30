//! AI providers and prompts.
//!
//! Public API used by the rest of the app:
//!   default_providers() -> Vec<ProviderConfig>
//!   triage(&AiClient, &Topic, &[FeedbackExample], &Item) -> Result<Triage>
//!   analyze(&AiClient, &Topic, &Item, Option<&Path>) -> Result<Analysis>
//!   ask(&AiClient, &Topic, &Item, Option<&Path>, &[ChatMessage], question, &AskExtra) -> Result<ItemAnswer>
//!   lookup_queries(&AiClient, &Item, question, Option<&AskContext>) -> Result<(Vec<String>, Usage)>
//!   generate_topic(&AiClient, description, &[SourceInfo]) -> Result<(Topic, Usage)>
//!   suggest_topic(&AiClient, &Topic, &[FeedbackExample]) -> Result<(TopicSuggestion, Usage)>
//!   briefing(&AiClient, &Topic, &[Item]) -> Result<(String, Usage)>
//!   test(&AiClient) -> Result<String>
//!   list_models(&AiClient) -> Result<Vec<String>>
//!   is_pdf(&[u8]) -> bool, pdf_text(Vec<u8>) -> Option<String>   (text of a PDF, tidied)
//!
//! Errors are `AiError`s wrapped in `anyhow`, with user-facing messages
//! ("Invalid API key", "Model not found: x", "Rate limited: ...").

mod actions;
mod anthropic;
mod briefing;
mod call;
pub mod diagram;
mod error;
mod http;
mod openai;
mod parse;
mod pdf;
mod prompts;
mod providers;
mod schema;
mod suggest;
mod topic_gen;

use std::path::Path;
use std::time::Duration;

use anyhow::Result;

pub use error::AiError;
pub use pdf::{extract_text as pdf_text, is_pdf};
pub use prompts::digest_text;
pub use topic_gen::default_source;

use crate::models::{
    Analysis, AskContext, ChatMessage, DocAction, Drawing, FeedbackExample, Item, ItemAnswer, LookupSource, Paper,
    ProviderConfig, ProviderKind, ReaderView, SourceInfo, Topic, TopicSuggestion, Triage, Usage,
};
use call::{call_chat, call_tool, is_local, provider_name, ChatCall, ChatOutput, Effort, ToolCall, Turn};
use pdf::Document;
use prompts::DocBody;

/// A configured provider ready to make calls.
#[derive(Clone)]
pub struct AiClient {
    pub config: ProviderConfig,
    pub api_key: Option<String>,
    pub http: reqwest::Client,
}

impl AiClient {
    fn triage_model(&self) -> Result<&str, AiError> {
        pick_model(&self.config.triage_model, &self.config.deep_model)
            .ok_or_else(|| AiError::NoModel(provider_name(self)))
    }

    fn deep_model(&self) -> Result<&str, AiError> {
        pick_model(&self.config.deep_model, &self.config.triage_model)
            .ok_or_else(|| AiError::NoModel(provider_name(self)))
    }

    fn timeout(&self, cloud_secs: u64) -> Duration {
        // Local models are slower; give them more time.
        Duration::from_secs(if is_local(self) { cloud_secs * 3 / 2 } else { cloud_secs })
    }
}

fn pick_model<'a>(first: &'a str, second: &'a str) -> Option<&'a str> {
    [first.trim(), second.trim()].into_iter().find(|m| !m.is_empty())
}

pub fn default_providers() -> Vec<ProviderConfig> {
    providers::presets()
}

/// `feedback`: the topic's rated examples, used as calibration (may be empty).
pub async fn triage(c: &AiClient, topic: &Topic, feedback: &[FeedbackExample], item: &Item) -> Result<Triage> {
    run_triage(c, prompts::triage_system(topic, feedback), prompts::triage_user(item)).await
}

/// Triage of a paper in relation to another paper (`main`) instead of a topic: how much it
/// matters to someone working from that paper. `relation` says how the two are linked.
pub async fn triage_related(c: &AiClient, main: &Paper, item: &Item, relation: &str) -> Result<Triage> {
    run_triage(c, prompts::related_system(main), prompts::related_user(item, relation)).await
}

async fn run_triage(c: &AiClient, system: String, user: String) -> Result<Triage> {
    let tool = schema::triage_tool();
    let call = ToolCall {
        model: c.triage_model()?,
        system: &system,
        user,
        pdf: None,
        tool: &tool,
        max_tokens: 3000,
        effort: Effort::Low,
        timeout: c.timeout(120),
    };
    let out = call_tool(c, &call).await?;
    let mut triage = parse::triage(&out.input)?;
    triage.usage = out.usage(c);
    Ok(triage)
}

pub async fn analyze(c: &AiClient, topic: &Topic, item: &Item, doc: Option<&Path>) -> Result<Analysis> {
    let kind = schema::scoring_kind(&topic.scoring.kind);
    let tool = schema::analysis_tool(kind);
    let system = prompts::system_prompt(topic);
    let model = c.deep_model()?;
    let local = is_local(c);
    let base_call = |user: String| ToolCall {
        model,
        system: &system,
        user,
        pdf: None,
        tool: &tool,
        max_tokens: if local { 8000 } else { 16000 },
        effort: Effort::Medium,
        timeout: c.timeout(600),
    };

    let document = load_document(doc).await;

    // 1. Native PDF, when the provider reads PDFs itself.
    if let Some(bytes) = native_pdf(c, &document) {
        let call = ToolCall { pdf: Some(bytes), ..base_call(prompts::analysis_user(item, &DocBody::NativePdf)) };
        match call_tool(c, &call).await {
            Ok(out) => return finish(c, &out, kind, "full-document"),
            // The API rejected the PDF (encrypted, too many pages, too large...): use extracted text.
            Err(AiError::BadRequest(_) | AiError::TooLarge(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }

    // 2. Extracted text, else 3. the abstract alone.
    let (user, based_on) = match document_text(c, document).await {
        Some(t) => (prompts::analysis_user(item, &DocBody::Text(&t)), "extracted-text"),
        None => (prompts::analysis_user(item, &DocBody::AbstractOnly), "abstract"),
    };
    let out = call_tool(c, &base_call(user)).await?;
    finish(c, &out, kind, based_on)
}

async fn load_document(doc: Option<&Path>) -> Option<Document> {
    match doc {
        Some(p) => pdf::load(p).await,
        None => None,
    }
}

/// The PDF bytes to attach, when the provider reads PDFs itself and the file is small enough.
fn native_pdf<'a>(c: &AiClient, document: &'a Option<Document>) -> Option<&'a [u8]> {
    let native = c.config.native_pdf && c.config.kind == ProviderKind::Anthropic;
    match document {
        Some(Document::Pdf(bytes)) if native && (bytes.len() as u64) < pdf::MAX_NATIVE_PDF_BYTES => {
            Some(bytes.as_slice())
        }
        _ => None,
    }
}

/// The document's text for questions: a PDF page by page, so answers can cite pages, cut to
/// what the model's context comfortably holds.
async fn document_pages(c: &AiClient, document: Option<Document>) -> Option<String> {
    let limit = if is_local(c) { pdf::TEXT_LIMIT_LOCAL } else { pdf::TEXT_LIMIT_CLOUD };
    match document {
        Some(Document::Pdf(bytes)) => pdf::extract_pages(bytes).await.map(|pages| pdf::paged(&pages, limit)),
        Some(Document::Text(t)) => Some(pdf::truncate(&t, limit)),
        None => None,
    }
}

/// The document's text, cut to what the model's context comfortably holds.
async fn document_text(c: &AiClient, document: Option<Document>) -> Option<String> {
    let text = match document {
        Some(Document::Pdf(bytes)) => pdf::extract_text(bytes).await,
        Some(Document::Text(t)) => Some(t),
        None => None,
    };
    let limit = if is_local(c) { pdf::TEXT_LIMIT_LOCAL } else { pdf::TEXT_LIMIT_CLOUD };
    text.map(|t| pdf::truncate(&t, limit))
}

/// Earlier messages resent with each question (cloud, local) and the characters kept of each.
const ASK_HISTORY_CLOUD: (usize, usize) = (12, 6000);
const ASK_HISTORY_LOCAL: (usize, usize) = (4, 1500);

/// What goes with one question beyond its text.
#[derive(Default)]
pub struct AskExtra<'a> {
    /// The passage of the document the reader selected.
    pub context: Option<&'a AskContext>,
    /// Papers looked up for the question, by the search that found them.
    pub lookups: &'a [(String, Vec<Paper>)],
    /// Web searches the provider may run for the answer (0: none).
    pub web_search: u32,
    /// Where the reader is in the document, when they have it open beside the conversation:
    /// only then may the answer act on it.
    pub view: Option<ReaderView>,
    /// The pages of a scan as Scout read them, for a document that has no text of its own.
    pub recognised: &'a [String],
}

/// Web searches one answer may run.
pub const MAX_WEB_SEARCHES: u32 = 3;

/// Whether the provider can search the web for an answer: Anthropic's own API only.
pub fn can_web_search(c: &AiClient) -> bool {
    c.config.kind == ProviderKind::Anthropic
}

/// The searches of a scholarly database that would help answer a question about an item, as
/// the triage model writes them. Empty when nothing needs looking up.
pub async fn lookup_queries(
    c: &AiClient,
    item: &Item,
    question: &str,
    context: Option<&AskContext>,
) -> Result<(Vec<String>, Usage)> {
    let tool = schema::lookup_tool();
    let system = prompts::lookup_system();
    let call = ToolCall {
        model: c.triage_model()?,
        system: &system,
        user: prompts::lookup_user(item, question, context),
        pdf: None,
        tool: &tool,
        max_tokens: 500,
        effort: Effort::Low,
        timeout: c.timeout(60),
    };
    let out = call_tool(c, &call).await?;
    let queries = out
        .input
        .get("queries")
        .and_then(|q| q.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|q| q.as_str())
                .map(|q| q.trim().to_string())
                .filter(|q| !q.is_empty())
                .take(2)
                .collect()
        })
        .unwrap_or_default();
    Ok((queries, out.usage(c)))
}

/// Answers a question about one item from its document, read like `analyze` reads it.
/// `history`: the item's earlier messages, oldest first; only the most recent are resent.
pub async fn ask(
    c: &AiClient,
    topic: &Topic,
    item: &Item,
    doc: Option<&Path>,
    history: &[ChatMessage],
    question: &str,
    extra: &AskExtra<'_>,
) -> Result<ItemAnswer> {
    let system = prompts::ask_system(topic);
    let model = c.deep_model()?;
    let local = is_local(c);
    let (max_messages, max_chars) = if local { ASK_HISTORY_LOCAL } else { ASK_HISTORY_CLOUD };
    let history = prompts::ask_history(history, max_messages, max_chars);
    let analysis = item.analysis.as_ref();
    let base_call = |context: String| ChatCall {
        model,
        system: &system,
        context,
        pdf: None,
        image: None,
        history: history.clone(),
        question: prompts::ask_question(question, extra.context, extra.lookups, extra.view),
        max_tokens: if local { 2000 } else { 4000 },
        effort: Effort::Medium,
        timeout: c.timeout(300),
        web_search: if can_web_search(c) { extra.web_search.min(MAX_WEB_SEARCHES) } else { 0 },
    };

    let document = load_document(doc).await;
    if let Some(bytes) = native_pdf(c, &document) {
        let call =
            ChatCall { pdf: Some(bytes), ..base_call(prompts::ask_context(item, &DocBody::NativePdf, analysis)) };
        match call_chat(c, &call).await {
            Ok(out) => return Ok(mended(c, &call, out, "full-document", extra.view.is_some()).await),
            Err(AiError::BadRequest(_) | AiError::TooLarge(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let limit = if local { pdf::TEXT_LIMIT_LOCAL } else { pdf::TEXT_LIMIT_CLOUD };
    let read = extra.recognised.iter().map(|p| p.chars().count()).sum::<usize>() > 200;
    let (context, based_on) = match document_pages(c, document).await {
        Some(t) => (prompts::ask_context(item, &DocBody::Text(&t), analysis), "extracted-text"),
        None if read => {
            let t = pdf::paged(extra.recognised, limit);
            (prompts::ask_context(item, &DocBody::Text(&t), analysis), "recognised-text")
        }
        None => (prompts::ask_context(item, &DocBody::AbstractOnly, analysis), "abstract"),
    };
    let call = base_call(context);
    let out = call_chat(c, &call).await?;
    Ok(mended(c, &call, out, based_on, extra.view.is_some()).await)
}

/// What the faults of an answer's diagrams come to: any fault of the description outweighs
/// connectors that cross.
fn faults(a: &ItemAnswer) -> u32 {
    a.actions.iter().filter_map(|x| x.drawing.as_ref()).map(|d| d.problems.len() as u32 * 10 + d.crossings).sum()
}

/// The answer to a question. When it draws a diagram that does not pass Scout's check
/// (`diagram::report`), the model is told what the check found and answers once more; of the
/// two answers the one with the sounder diagram is kept. Both requests are counted.
async fn mended(c: &AiClient, call: &ChatCall<'_>, out: ChatOutput, based_on: &str, acts: bool) -> ItemAnswer {
    let said = out.text.clone();
    let first = answer(c, out, based_on, acts);
    let drawn: Vec<&Drawing> = first.actions.iter().filter_map(|a| a.drawing.as_ref()).collect();
    let Some(found) = diagram::report(&drawn) else { return first };
    let mut history = call.history.clone();
    history.push(Turn { assistant: false, text: call.question.clone() });
    history.push(Turn { assistant: true, text: said });
    let again = ChatCall {
        model: call.model,
        system: call.system,
        context: call.context.clone(),
        pdf: call.pdf,
        image: None,
        history,
        question: found,
        max_tokens: call.max_tokens,
        effort: call.effort,
        timeout: call.timeout,
        web_search: 0,
    };
    let Ok(out) = call_chat(c, &again).await else { return first };
    let second = answer(c, out, based_on, acts);
    let usage = Usage {
        input_tokens: first.usage.input_tokens + second.usage.input_tokens,
        output_tokens: first.usage.output_tokens + second.usage.output_tokens,
        cache_read_tokens: first.usage.cache_read_tokens + second.usage.cache_read_tokens,
        cache_write_tokens: first.usage.cache_write_tokens + second.usage.cache_write_tokens,
        ..first.usage.clone()
    };
    let better = second.actions.iter().any(|a| a.drawing.is_some()) && faults(&second) <= faults(&first);
    let kept = if better { ItemAnswer { web_sources: first.web_sources, ..second } } else { first };
    ItemAnswer { usage, ..kept }
}

/// What the model made of a picture of its diagram.
pub enum Looked {
    /// It is as it should be.
    Confirmed,
    /// It should be drawn from this description instead.
    Corrected(Box<DocAction>),
    /// It said neither.
    Unclear,
}

/// Shows the model a diagram it described as Scout drew it on the page (`png`), for it to
/// confirm or to describe again. One request, with the picture.
pub async fn review_diagram(c: &AiClient, action: &DocAction, png: &[u8]) -> Result<(Looked, Usage)> {
    let (Some(described), Some(drawn)) = (&action.diagram, &action.drawing) else {
        anyhow::bail!("That is no diagram.");
    };
    let mut written = serde_json::json!({ "do": "diagram" });
    diagram::spec_json(described, &mut written);
    let system = prompts::diagram_review_system();
    let call = ChatCall {
        model: c.deep_model()?,
        system: &system,
        context: prompts::diagram_review_context(&written.to_string(), drawn),
        pdf: None,
        image: Some(png),
        history: vec![],
        question: prompts::DIAGRAM_REVIEW_QUESTION.to_string(),
        max_tokens: if is_local(c) { 1500 } else { 3000 },
        effort: Effort::Low,
        timeout: c.timeout(120),
        web_search: 0,
    };
    let out = call_chat(c, &call).await?;
    let usage = out.usage(c);
    let said = out.text.trim();
    // A corrected description is a JSON object somewhere in the answer; "OK" alone confirms.
    let corrected = said.find('{').zip(said.rfind('}')).filter(|(a, b)| a < b).and_then(|(a, b)| {
        let v: serde_json::Value = serde_json::from_str(&said[a..=b]).ok()?;
        let described = diagram::spec(&v)?;
        let drawing = diagram::lay_out(&described);
        Some(DocAction { diagram: Some(described), drawing: Some(drawing), ..action.clone() })
    });
    let looked = match corrected {
        Some(a) if a.diagram != action.diagram => Looked::Corrected(Box::new(a)),
        Some(_) => Looked::Confirmed,
        None if said.len() <= 40 && said.to_ascii_lowercase().trim_start_matches(['"', '*', '`']).starts_with("ok") => {
            Looked::Confirmed
        }
        None => Looked::Unclear,
    };
    Ok((looked, usage))
}

/// `acts`: the document is open beside the conversation, so the answer may act on it. A block
/// of actions is taken out of the text either way.
fn answer(c: &AiClient, out: ChatOutput, based_on: &str, acts: bool) -> ItemAnswer {
    let usage = out.usage(c);
    let (said, mut actions) = actions::split(&out.text);
    if !acts {
        actions.clear();
    }
    // An answer that only acted still says so.
    let said = match (said.is_empty(), actions.iter().any(|a| a.kind != "show")) {
        (false, _) => said,
        (true, true) => "Marked on the document.".to_string(),
        (true, false) if !actions.is_empty() => "Here it is.".to_string(),
        (true, false) => "The answer was empty.".to_string(),
    };
    let web_sources = out
        .web
        .iter()
        .map(|w| LookupSource {
            service: "Web search".into(),
            query: w.query.clone(),
            title: w.title.clone(),
            url: w.url.clone(),
        })
        .collect();
    let text = if out.truncated {
        format!("{said}\n\n*[The answer was cut off at the length limit.]*")
    } else if out.paused {
        format!("{said}\n\n*[The provider stopped before the answer was finished.]*")
    } else {
        said
    };
    ItemAnswer { text, based_on: based_on.to_string(), usage, web_sources, actions }
}

fn finish(c: &AiClient, out: &call::ToolOutput, kind: &str, based_on: &str) -> Result<Analysis> {
    let mut a = parse::analysis(&out.input, kind)?;
    a.based_on = based_on.to_string();
    a.usage = out.usage(c);
    Ok(a)
}

pub async fn generate_topic(c: &AiClient, description: &str, sources: &[SourceInfo]) -> Result<(Topic, Usage)> {
    if description.trim().is_empty() {
        anyhow::bail!("Describe the topic in a sentence first.");
    }
    let tool = schema::topic_tool();
    let system = prompts::topic_system();
    let call = ToolCall {
        model: c.deep_model()?,
        system: &system,
        user: prompts::topic_user(description, &topic_gen::registry_json(sources)),
        pdf: None,
        tool: &tool,
        max_tokens: 8000,
        effort: Effort::Medium,
        timeout: c.timeout(300),
    };
    let out = call_tool(c, &call).await?;
    let topic = topic_gen::build_topic(&out.input, description, sources);
    if topic.profile.is_empty() && topic.keywords.is_empty() {
        return Err(AiError::NoStructuredOutput.into());
    }
    Ok((topic, out.usage(c)))
}

/// Drafts a topic around one paper, for a reader following its line of work. `description`
/// becomes the topic's description.
pub async fn generate_topic_from_paper(
    c: &AiClient,
    paper: &Paper,
    description: &str,
    sources: &[SourceInfo],
) -> Result<(Topic, Usage)> {
    let tool = schema::topic_tool();
    let system = prompts::topic_system();
    let call = ToolCall {
        model: c.deep_model()?,
        system: &system,
        user: prompts::topic_from_paper_user(paper, &topic_gen::registry_json(sources)),
        pdf: None,
        tool: &tool,
        max_tokens: 8000,
        effort: Effort::Medium,
        timeout: c.timeout(300),
    };
    let out = call_tool(c, &call).await?;
    let topic = topic_gen::build_topic(&out.input, description, sources);
    if topic.profile.is_empty() && topic.keywords.is_empty() {
        return Err(AiError::NoStructuredOutput.into());
    }
    Ok((topic, out.usage(c)))
}

pub async fn suggest_topic(
    c: &AiClient,
    topic: &Topic,
    feedback: &[FeedbackExample],
) -> Result<(TopicSuggestion, Usage)> {
    let tool = schema::suggest_tool();
    let system = prompts::suggest_system();
    let call = ToolCall {
        model: c.deep_model()?,
        system: &system,
        user: prompts::suggest_user(topic, feedback),
        pdf: None,
        tool: &tool,
        max_tokens: 4000,
        effort: Effort::Medium,
        timeout: c.timeout(300),
    };
    let out = call_tool(c, &call).await?;
    let suggestion = suggest::build(&out.input, topic, feedback)?;
    Ok((suggestion, out.usage(c)))
}

/// A short plain-text briefing on a digest's items (themes, the most important items, what
/// looks risky), written with the deep model. See `briefing::clean` for the output shape.
pub async fn briefing(c: &AiClient, topic: &Topic, items: &[Item]) -> Result<(String, Usage)> {
    let system = prompts::briefing_system(topic);
    let call = ChatCall {
        model: c.deep_model()?,
        system: &system,
        context: prompts::briefing_context(items),
        pdf: None,
        image: None,
        history: vec![],
        question: prompts::briefing_request(items.len()),
        max_tokens: 2000,
        effort: Effort::Low,
        timeout: c.timeout(90),
        web_search: 0,
    };
    let out = call_chat(c, &call).await?;
    let usage = out.usage(c);
    let text = briefing::clean(&out.text, out.truncated)
        .ok_or_else(|| AiError::BadResponse("the briefing was empty".into()))?;
    Ok((text, usage))
}

pub async fn test(c: &AiClient) -> Result<String> {
    let name = provider_name(c);
    match pick_model(&c.config.triage_model, &c.config.deep_model) {
        Some(model) => {
            let answered = match c.config.kind {
                ProviderKind::Anthropic => anthropic::ping(c, model).await?,
                ProviderKind::OpenaiCompatible => openai::ping(c, model).await?,
            };
            Ok(format!("Connected to {name} ({answered})"))
        }
        None => {
            let n = list_models(c).await?.len();
            Ok(format!("Connected to {name} ({n} models available). Pick a triage and a deep model."))
        }
    }
}

pub async fn list_models(c: &AiClient) -> Result<Vec<String>> {
    let models = match c.config.kind {
        ProviderKind::Anthropic => anthropic::list_models(c).await?,
        ProviderKind::OpenaiCompatible => openai::list_models(c).await?,
    };
    Ok(models)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(cfg: ProviderConfig) -> AiClient {
        AiClient { config: cfg, api_key: None, http: reqwest::Client::new() }
    }

    #[test]
    fn model_selection_falls_back() {
        let mut cfg = default_providers().remove(0);
        cfg.deep_model.clear();
        let c = client(cfg);
        assert_eq!(c.deep_model().unwrap(), "claude-haiku-5-5");
        let c = client(ProviderConfig { name: "X".into(), ..ProviderConfig::default() });
        assert_eq!(
            c.triage_model().unwrap_err().to_string(),
            "No model configured for X. Pick one in Settings → AI providers."
        );
    }

    #[tokio::test]
    async fn missing_key_is_reported_without_network() {
        let c = client(default_providers().remove(0));
        let err = triage(&c, &Topic::default(), &[], &Item::default()).await.unwrap_err();
        assert!(err.to_string().starts_with("Missing API key for Anthropic"));
        let err =
            ask(&c, &Topic::default(), &Item::default(), None, &[], "Why?", &AskExtra::default()).await.unwrap_err();
        assert!(err.to_string().starts_with("Missing API key for Anthropic"));
        let err = briefing(&c, &Topic::default(), &[Item::default()]).await.unwrap_err();
        assert!(err.to_string().starts_with("Missing API key for Anthropic"));
    }

    #[test]
    fn cut_off_answers_are_marked() {
        let c = client(default_providers().remove(0));
        let out = |truncated| ChatOutput {
            text: "Partly.".into(),
            model: "m".into(),
            input_tokens: 1,
            output_tokens: 2,
            cached: Default::default(),
            truncated,
            paused: false,
            web: vec![],
            web_searches: 0,
        };
        let a = answer(&c, out(false), "abstract", false);
        assert_eq!((a.text.as_str(), a.based_on.as_str(), a.usage.output_tokens), ("Partly.", "abstract", 2));
        assert!(answer(&c, out(true), "abstract", false).text.ends_with("cut off at the length limit.]*"));
    }

    #[test]
    fn an_answer_that_only_acts_still_says_something() {
        let c = client(default_providers().remove(0));
        let only = |block: &str, truncated| ChatOutput {
            text: format!("<document_actions>\n{block}\n</document_actions>"),
            truncated,
            ..call::chat_output("x".into(), None, "m".into(), 1, 2, Default::default()).unwrap()
        };
        let shown = answer(&c, only(r#"{"do":"show","page":3}"#, false), "full-document", true);
        assert_eq!((shown.text.as_str(), shown.actions.len()), ("Here it is.", 1));
        let marked = answer(&c, only(r#"{"do":"box","page":3,"quote":"Table 2"}"#, true), "full-document", true);
        assert!(marked.text.starts_with("Marked on the document.\n\n*[The answer was cut off"), "{}", marked.text);
        // With no document open, nothing is done and the block still never shows.
        let closed = answer(&c, only(r#"{"do":"show","page":3}"#, false), "abstract", false);
        assert_eq!((closed.text.as_str(), closed.actions.len()), ("The answer was empty.", 0));
    }

    #[test]
    fn local_detection() {
        let ollama = default_providers().into_iter().find(|p| p.id == "ollama").unwrap();
        assert!(is_local(&client(ollama)));
        let lan = ProviderConfig { base_url: "http://192.168.1.20:8080/v1".into(), ..ProviderConfig::default() };
        assert!(is_local(&client(lan)));
        assert!(!is_local(&client(default_providers().remove(0))));
    }
}

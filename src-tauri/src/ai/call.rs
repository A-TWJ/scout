//! Provider-neutral "call one tool and get structured JSON back" request.

use std::time::Duration;

use serde_json::Value;

use super::error::AiError;
use super::{anthropic, openai, AiClient};
use crate::models::{ProviderKind, Usage};

/// A tool whose single call carries the structured result.
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effort {
    Low,
    Medium,
}

impl Effort {
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
        }
    }
}

pub struct ToolCall<'a> {
    pub model: &'a str,
    pub system: &'a str,
    pub user: String,
    /// Raw PDF bytes, sent as a document block by providers that support it.
    pub pdf: Option<&'a [u8]>,
    pub tool: &'a ToolSpec,
    pub max_tokens: u32,
    pub effort: Effort,
    pub timeout: Duration,
}

/// The part of a call's input tokens that went through the provider's prompt cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cached {
    pub read: u64,
    pub write: u64,
}

#[derive(Debug)]
pub struct ToolOutput {
    pub input: Value,
    pub model: String,
    /// All input tokens, the cached ones included.
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached: Cached,
}

fn usage(c: &AiClient, model: &str, input_tokens: u64, output_tokens: u64, cached: Cached) -> Usage {
    Usage {
        provider: c.config.name.clone(),
        model: model.to_string(),
        input_tokens,
        output_tokens,
        cache_read_tokens: cached.read,
        cache_write_tokens: cached.write,
        web_searches: 0,
    }
}

/// A web page the provider's search read for an answer, with the search that found it. A
/// search none of whose pages are listed is one of these without a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebHit {
    pub query: String,
    pub title: String,
    pub url: String,
}

impl ToolOutput {
    pub fn usage(&self, c: &AiClient) -> Usage {
        usage(c, &self.model, self.input_tokens, self.output_tokens, self.cached)
    }
}

pub async fn call_tool(c: &AiClient, call: &ToolCall<'_>) -> Result<ToolOutput, AiError> {
    match c.config.kind {
        ProviderKind::Anthropic => anthropic::call_tool(c, call).await,
        ProviderKind::OpenaiCompatible => openai::call_tool(c, call).await,
    }
}

/// One earlier message of a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn {
    pub assistant: bool,
    pub text: String,
}

/// A conversation whose answer is free (Markdown) text rather than a tool call.
pub struct ChatCall<'a> {
    pub model: &'a str,
    pub system: &'a str,
    /// Sent once, at the start of the first user message: the item and its document.
    /// It does not change between questions, so providers can cache it.
    pub context: String,
    /// Raw PDF bytes, sent as a document block by providers that support it.
    pub pdf: Option<&'a [u8]>,
    /// A PNG picture that goes with the question (the last message).
    pub image: Option<&'a [u8]>,
    /// Earlier turns, oldest first: alternating, starting with the user and ending with the assistant.
    pub history: Vec<Turn>,
    pub question: String,
    pub max_tokens: u32,
    pub effort: Effort,
    pub timeout: Duration,
    /// How many web searches the provider may run for this answer. 0: none, the default; only
    /// a reader who turned web search on for the question gets more.
    pub web_search: u32,
}

impl ChatCall<'_> {
    /// The user and assistant messages in order: the history, then the question.
    pub fn turns(&self) -> Vec<Turn> {
        let mut t = self.history.clone();
        t.push(Turn { assistant: false, text: self.question.clone() });
        t
    }
}

#[derive(Debug)]
pub struct ChatOutput {
    pub text: String,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cached: Cached,
    /// The answer hit the token limit and is cut off.
    pub truncated: bool,
    /// The provider stopped in the middle of a turn that searched the web, and Scout did not
    /// take it further: the answer is what there was so far.
    pub paused: bool,
    /// Every web search the provider ran for the answer, with the pages it took from each.
    pub web: Vec<WebHit>,
    /// Searches the provider ran (and bills).
    pub web_searches: u32,
}

impl ChatOutput {
    pub fn usage(&self, c: &AiClient) -> Usage {
        Usage {
            web_searches: self.web_searches,
            ..usage(c, &self.model, self.input_tokens, self.output_tokens, self.cached)
        }
    }
}

pub async fn call_chat(c: &AiClient, call: &ChatCall<'_>) -> Result<ChatOutput, AiError> {
    match c.config.kind {
        ProviderKind::Anthropic => anthropic::call_chat(c, call).await,
        ProviderKind::OpenaiCompatible => openai::call_chat(c, call).await,
    }
}

/// The answer text, or the error for an empty one.
pub fn chat_output(
    text: String,
    stop: Option<&str>,
    model: String,
    input_tokens: u64,
    output_tokens: u64,
    cached: Cached,
) -> Result<ChatOutput, AiError> {
    let text = text.trim().to_string();
    let truncated = matches!(stop, Some("max_tokens" | "length"));
    if text.is_empty() {
        return Err(match stop {
            Some("max_tokens" | "length") => AiError::Truncated,
            Some("refusal" | "content_filter") => AiError::Refused,
            _ => AiError::BadResponse("the answer was empty".into()),
        });
    }
    Ok(ChatOutput {
        text,
        model,
        input_tokens,
        output_tokens,
        cached,
        truncated,
        paused: false,
        web: vec![],
        web_searches: 0,
    })
}

/// The key to send, or an error when the provider requires one.
pub fn api_key(c: &AiClient) -> Result<Option<&str>, AiError> {
    match c.api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => Ok(Some(k)),
        None if c.config.key_optional => Ok(None),
        None => Err(AiError::MissingKey(provider_name(c))),
    }
}

pub fn provider_name(c: &AiClient) -> String {
    if c.config.name.trim().is_empty() {
        "this provider".into()
    } else {
        c.config.name.clone()
    }
}

/// True for servers on this machine or the LAN (Ollama, LM Studio...), which
/// usually have small context windows.
pub fn is_local(c: &AiClient) -> bool {
    if c.config.key_optional {
        return true;
    }
    let Ok(url) = url::Url::parse(c.config.base_url.trim()) else { return false };
    match url.host() {
        Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".local"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_unspecified(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

/// Strip a trailing slash so paths can be appended.
pub fn trim_base(base: &str) -> &str {
    base.trim().trim_end_matches('/')
}

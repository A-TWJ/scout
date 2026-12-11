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

#[derive(Debug)]
pub struct ToolOutput {
    pub input: Value,
    pub model: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

impl ToolOutput {
    pub fn usage(&self, c: &AiClient) -> Usage {
        Usage {
            provider: c.config.name.clone(),
            model: self.model.clone(),
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
        }
    }
}

pub async fn call_tool(c: &AiClient, call: &ToolCall<'_>) -> Result<ToolOutput, AiError> {
    match c.config.kind {
        ProviderKind::Anthropic => anthropic::call_tool(c, call).await,
        ProviderKind::OpenaiCompatible => openai::call_tool(c, call).await,
    }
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

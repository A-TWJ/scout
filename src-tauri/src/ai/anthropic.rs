//! Anthropic Messages API.

use std::time::Duration;

use base64::Engine;
use reqwest::Method;
use serde_json::{json, Value};

use super::call::{api_key, chat_output, trim_base, Cached, ChatCall, ChatOutput, ToolCall, ToolOutput};
use super::error::AiError;
use super::http::JsonRequest;
use super::parse;
use super::AiClient;

const DEFAULT_BASE: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2023-06-01";

fn base(c: &AiClient) -> String {
    let b = trim_base(&c.config.base_url);
    let b = if b.is_empty() { DEFAULT_BASE } else { b };
    b.trim_end_matches("/v1").to_string()
}

fn headers(c: &AiClient) -> Result<Vec<(&'static str, String)>, AiError> {
    let key = api_key(c)?.unwrap_or_default().to_string();
    Ok(vec![("x-api-key", key), ("anthropic-version", API_VERSION.to_string())])
}

/// (family, major, minor) from ids like "claude-sonnet-5-5", "claude-haiku-4-5-20251001".
fn model_version(model: &str) -> Option<(&str, u32, u32)> {
    let mut parts = model.strip_prefix("claude-")?.split('-');
    let family = parts.next()?;
    let major: u32 = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|p| p.parse::<u32>().ok()).filter(|m| *m < 100).unwrap_or(0);
    Some((family, major, minor))
}

/// Newer models reject a forced `tool_choice`; they get `auto` plus an explicit instruction.
fn supports_forced_tool(model: &str) -> bool {
    match model_version(model) {
        Some(("haiku", _, _)) => true,
        Some(("fable" | "mythos", major, minor)) => major < 5 || (major == 5 && minor == 0),
        Some((_, major, minor)) => major < 5 || (major == 5 && minor < 5),
        None => true,
    }
}

/// `output_config.effort` exists on Opus 4.5+, Sonnet 4.6+ and every 5.x model.
fn supports_effort(model: &str) -> bool {
    match model_version(model) {
        Some((_, major, _)) if major >= 5 => true,
        Some(("opus", 4, minor)) => minor >= 5,
        Some(("sonnet", 4, minor)) => minor >= 6,
        _ => false,
    }
}

fn body(call: &ToolCall<'_>, forced: bool, with_pdf: bool) -> Value {
    let mut content = Vec::new();
    if let (true, Some(pdf)) = (with_pdf, call.pdf) {
        content.push(pdf_block(pdf));
    }
    content.push(json!({ "type": "text", "text": call.user }));

    let tool_choice =
        if forced { json!({ "type": "tool", "name": call.tool.name }) } else { json!({ "type": "auto" }) };
    let mut body = json!({
        "model": call.model,
        "max_tokens": call.max_tokens,
        "system": [{ "type": "text", "text": call.system, "cache_control": { "type": "ephemeral" } }],
        "tools": [{
            "name": call.tool.name,
            "description": call.tool.description,
            "input_schema": call.tool.schema,
        }],
        "tool_choice": tool_choice,
        "messages": [{ "role": "user", "content": content }],
    });
    if supports_effort(call.model) {
        body["output_config"] = json!({ "effort": call.effort.as_str() });
    }
    body
}

pub async fn call_tool(c: &AiClient, call: &ToolCall<'_>) -> Result<ToolOutput, AiError> {
    let mut forced = supports_forced_tool(call.model);
    let with_pdf = call.pdf.is_some();
    loop {
        match send(c, call, forced, with_pdf).await {
            Err(AiError::BadRequest(msg)) if forced && msg.to_lowercase().contains("tool_choice") => {
                forced = false;
            }
            other => return other,
        }
    }
}

async fn send(c: &AiClient, call: &ToolCall<'_>, forced: bool, with_pdf: bool) -> Result<ToolOutput, AiError> {
    let body = body(call, forced, with_pdf);
    let resp = JsonRequest {
        http: &c.http,
        method: Method::POST,
        url: format!("{}/v1/messages", base(c)),
        headers: headers(c)?,
        body: Some(&body),
        timeout: call.timeout,
        model: Some(call.model),
    }
    .send()
    .await?;
    parse_response(&resp, call.tool.name, call.model)
}

pub fn parse_response(resp: &Value, tool: &str, requested_model: &str) -> Result<ToolOutput, AiError> {
    let usage = resp.get("usage");
    let tok = |k: &str| usage.and_then(|u| u.get(k)).and_then(Value::as_u64).unwrap_or(0);
    let cached = Cached { read: tok("cache_read_input_tokens"), write: tok("cache_creation_input_tokens") };
    let input_tokens = tok("input_tokens") + cached.read + cached.write;
    let output_tokens = tok("output_tokens");
    let model = resp.get("model").and_then(Value::as_str).unwrap_or(requested_model).to_string();

    let blocks = resp.get("content").and_then(Value::as_array).cloned().unwrap_or_default();
    let block_type = |b: &Value| b.get("type").and_then(Value::as_str).unwrap_or("").to_string();
    let tool_input = blocks
        .iter()
        .filter(|b| block_type(b) == "tool_use")
        .find(|b| b.get("name").and_then(Value::as_str) == Some(tool))
        .or_else(|| blocks.iter().find(|b| block_type(b) == "tool_use"))
        .and_then(|b| b.get("input"))
        .and_then(parse::arguments_value);
    let input = tool_input.or_else(|| {
        let text: String = blocks
            .iter()
            .filter(|b| block_type(b) == "text")
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        parse::extract_json(&text)
    });

    match (input, resp.get("stop_reason").and_then(Value::as_str)) {
        (Some(input), _) => Ok(ToolOutput { input, model, input_tokens, output_tokens, cached }),
        (None, Some("max_tokens")) => Err(AiError::Truncated),
        (None, Some("refusal")) => Err(AiError::Refused),
        (None, _) => Err(AiError::NoStructuredOutput),
    }
}

fn pdf_block(pdf: &[u8]) -> Value {
    json!({
        "type": "document",
        "source": {
            "type": "base64",
            "media_type": "application/pdf",
            "data": base64::engine::general_purpose::STANDARD.encode(pdf),
        }
    })
}

/// The document and item context open the first user message and end in a cache breakpoint,
/// so follow-up questions about the same item read them from the prompt cache.
fn chat_body(call: &ChatCall<'_>, with_pdf: bool) -> Value {
    let mut messages = Vec::new();
    for (i, turn) in call.turns().into_iter().enumerate() {
        let content = if i == 0 {
            let mut blocks = Vec::new();
            if let (true, Some(pdf)) = (with_pdf, call.pdf) {
                blocks.push(pdf_block(pdf));
            }
            blocks.push(json!({ "type": "text", "text": call.context, "cache_control": { "type": "ephemeral" } }));
            blocks.push(json!({ "type": "text", "text": turn.text }));
            json!(blocks)
        } else {
            json!(turn.text)
        };
        messages.push(json!({ "role": if turn.assistant { "assistant" } else { "user" }, "content": content }));
    }
    let mut body = json!({
        "model": call.model,
        "max_tokens": call.max_tokens,
        "system": [{ "type": "text", "text": call.system, "cache_control": { "type": "ephemeral" } }],
        "messages": messages,
    });
    if supports_effort(call.model) {
        body["output_config"] = json!({ "effort": call.effort.as_str() });
    }
    body
}

pub async fn call_chat(c: &AiClient, call: &ChatCall<'_>) -> Result<ChatOutput, AiError> {
    let body = chat_body(call, call.pdf.is_some());
    let resp = JsonRequest {
        http: &c.http,
        method: Method::POST,
        url: format!("{}/v1/messages", base(c)),
        headers: headers(c)?,
        body: Some(&body),
        timeout: call.timeout,
        model: Some(call.model),
    }
    .send()
    .await?;
    parse_chat_response(&resp, call.model)
}

pub fn parse_chat_response(resp: &Value, requested_model: &str) -> Result<ChatOutput, AiError> {
    let usage = resp.get("usage");
    let tok = |k: &str| usage.and_then(|u| u.get(k)).and_then(Value::as_u64).unwrap_or(0);
    let cached = Cached { read: tok("cache_read_input_tokens"), write: tok("cache_creation_input_tokens") };
    let input_tokens = tok("input_tokens") + cached.read + cached.write;
    let model = resp.get("model").and_then(Value::as_str).unwrap_or(requested_model).to_string();
    let text = resp
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join(
                    "

",
                )
        })
        .unwrap_or_default();
    chat_output(
        text,
        resp.get("stop_reason").and_then(Value::as_str),
        model,
        input_tokens,
        tok("output_tokens"),
        cached,
    )
}

pub async fn list_models(c: &AiClient) -> Result<Vec<String>, AiError> {
    let resp = JsonRequest {
        http: &c.http,
        method: Method::GET,
        url: format!("{}/v1/models?limit=1000", base(c)),
        headers: headers(c)?,
        body: None,
        timeout: Duration::from_secs(30),
        model: None,
    }
    .send()
    .await?;
    Ok(model_ids(&resp))
}

pub fn model_ids(resp: &Value) -> Vec<String> {
    resp.get("data")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|m| m.get("id").and_then(Value::as_str)).map(str::to_string).collect())
        .unwrap_or_default()
}

/// A minimal request proving the key and model work. Returns the model that answered.
pub async fn ping(c: &AiClient, model: &str) -> Result<String, AiError> {
    let body = json!({
        "model": model,
        "max_tokens": 16,
        "messages": [{ "role": "user", "content": "Reply with: ok" }],
    });
    let resp = JsonRequest {
        http: &c.http,
        method: Method::POST,
        url: format!("{}/v1/messages", base(c)),
        headers: headers(c)?,
        body: Some(&body),
        timeout: Duration::from_secs(45),
        model: Some(model),
    }
    .send()
    .await?;
    Ok(resp.get("model").and_then(Value::as_str).unwrap_or(model).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::call::{Effort, ToolSpec, Turn};

    #[test]
    fn model_capabilities() {
        assert!(supports_forced_tool("claude-haiku-5-5"));
        assert!(supports_forced_tool("claude-haiku-4-5-20251001"));
        assert!(!supports_forced_tool("claude-sonnet-5-5"));
        assert!(!supports_forced_tool("claude-opus-5-5"));
        assert!(supports_forced_tool("claude-sonnet-5"));
        assert!(!supports_forced_tool("claude-fable-5-2"));
        assert!(supports_forced_tool("some-proxy-model"));

        assert!(supports_effort("claude-haiku-5-5"));
        assert!(supports_effort("claude-sonnet-4-6"));
        assert!(!supports_effort("claude-haiku-4-5"));
        assert!(!supports_effort("claude-sonnet-4-5-20250929"));
        assert!(supports_effort("claude-opus-4-5"));
    }

    #[test]
    fn body_shape() {
        let tool = ToolSpec { name: "t", description: "d", schema: json!({"type": "object"}) };
        let pdf = b"%PDF-1.4".to_vec();
        let call = ToolCall {
            model: "claude-haiku-5-5",
            system: "sys",
            user: "hi".into(),
            pdf: Some(&pdf),
            tool: &tool,
            max_tokens: 100,
            effort: Effort::Low,
            timeout: Duration::from_secs(1),
        };
        let b = body(&call, true, true);
        assert_eq!(b["tool_choice"], json!({"type": "tool", "name": "t"}));
        assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(b["messages"][0]["content"][0]["type"], "document");
        assert_eq!(b["messages"][0]["content"][1]["text"], "hi");
        assert_eq!(b["output_config"]["effort"], "low");
        let b = body(&call, false, false);
        assert_eq!(b["tool_choice"]["type"], "auto");
        assert_eq!(b["messages"][0]["content"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn parses_tool_use_response() {
        let resp = json!({
            "model": "claude-haiku-5-5",
            "stop_reason": "tool_use",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "tool_use", "name": "record_triage", "input": {"relevance": 5}}
            ],
            "usage": {"input_tokens": 100, "cache_read_input_tokens": 900, "output_tokens": 20}
        });
        let out = parse_response(&resp, "record_triage", "x").unwrap();
        assert_eq!(out.input["relevance"], 5);
        assert_eq!((out.input_tokens, out.output_tokens), (1000, 20));
        assert_eq!(out.cached, Cached { read: 900, write: 0 });
        assert_eq!(out.model, "claude-haiku-5-5");
    }

    fn chat(pdf: Option<&[u8]>, history: Vec<Turn>) -> ChatCall<'_> {
        ChatCall {
            model: "claude-sonnet-5-5",
            system: "sys",
            context: "<item>x</item>".into(),
            pdf,
            history,
            question: "Is the dataset public?".into(),
            max_tokens: 100,
            effort: Effort::Medium,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn chat_body_caches_the_document_and_keeps_turn_order() {
        let pdf = b"%PDF-1.4".to_vec();
        let b = chat_body(&chat(Some(&pdf), vec![]), true);
        assert!(b.get("tools").is_none());
        let first = &b["messages"][0]["content"];
        assert_eq!(first[0]["type"], "document");
        assert_eq!(first[1]["text"], "<item>x</item>");
        assert_eq!(first[1]["cache_control"]["type"], "ephemeral");
        assert_eq!(first[2]["text"], "Is the dataset public?");
        assert_eq!(b["output_config"]["effort"], "medium");

        let history = vec![Turn { assistant: false, text: "q1".into() }, Turn { assistant: true, text: "a1".into() }];
        let b = chat_body(&chat(Some(&pdf), history), false);
        let m = b["messages"].as_array().unwrap();
        assert_eq!(m.len(), 3);
        assert_eq!(m[0]["content"].as_array().unwrap().len(), 2);
        assert_eq!(m[0]["content"][1]["text"], "q1");
        assert_eq!((m[1]["role"].as_str(), m[1]["content"].as_str()), (Some("assistant"), Some("a1")));
        assert_eq!((m[2]["role"].as_str(), m[2]["content"].as_str()), (Some("user"), Some("Is the dataset public?")));
    }

    #[test]
    fn parses_chat_answers() {
        let resp = json!({
            "model": "claude-sonnet-5-5",
            "stop_reason": "end_turn",
            "content": [{"type": "text", "text": " Yes, see section 4. "}],
            "usage": {"input_tokens": 10, "cache_read_input_tokens": 5000, "output_tokens": 30}
        });
        let out = parse_chat_response(&resp, "m").unwrap();
        assert_eq!(out.text, "Yes, see section 4.");
        assert_eq!((out.input_tokens, out.output_tokens, out.truncated), (5010, 30, false));
        let resp = json!({"content": [{"type": "text", "text": "Partly"}], "stop_reason": "max_tokens"});
        assert!(parse_chat_response(&resp, "m").unwrap().truncated);
        let resp = json!({"content": [], "stop_reason": "max_tokens"});
        assert!(matches!(parse_chat_response(&resp, "m"), Err(AiError::Truncated)));
        let resp = json!({"content": [], "stop_reason": "refusal"});
        assert!(matches!(parse_chat_response(&resp, "m"), Err(AiError::Refused)));
        let resp = json!({"content": [{"type": "text", "text": "  "}], "stop_reason": "end_turn"});
        assert!(matches!(parse_chat_response(&resp, "m"), Err(AiError::BadResponse(_))));
    }

    #[test]
    fn falls_back_to_text_json_and_reports_truncation() {
        let resp = json!({"content": [{"type": "text", "text": "Here: {\"value\": 3}"}], "stop_reason": "end_turn"});
        assert_eq!(parse_response(&resp, "t", "m").unwrap().input["value"], 3);
        let resp = json!({"content": [{"type": "text", "text": "partial"}], "stop_reason": "max_tokens"});
        assert!(matches!(parse_response(&resp, "t", "m"), Err(AiError::Truncated)));
        let resp = json!({"content": [], "stop_reason": "refusal"});
        assert!(matches!(parse_response(&resp, "t", "m"), Err(AiError::Refused)));
    }
}

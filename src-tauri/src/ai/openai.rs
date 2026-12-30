//! OpenAI-compatible Chat Completions (OpenAI, OpenRouter, Ollama, LM Studio, Groq...).

use base64::Engine as _;
use std::time::Duration;

use reqwest::Method;
use serde_json::{json, Value};

use super::call::{api_key, chat_output, trim_base, Cached, ChatCall, ChatOutput, ToolCall, ToolOutput};
use super::error::AiError;
use super::http::JsonRequest;
use super::parse;
use super::AiClient;

const DEFAULT_BASE: &str = "https://api.openai.com/v1";

/// How the structured result is requested. Each step is a fallback for servers
/// that reject the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Tools,
    JsonObject,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenParam {
    MaxTokens,
    MaxCompletionTokens,
}

impl TokenParam {
    fn key(self) -> &'static str {
        match self {
            TokenParam::MaxTokens => "max_tokens",
            TokenParam::MaxCompletionTokens => "max_completion_tokens",
        }
    }
}

fn base(c: &AiClient) -> String {
    let b = trim_base(&c.config.base_url);
    if b.is_empty() { DEFAULT_BASE } else { b }.to_string()
}

fn headers(c: &AiClient) -> Result<Vec<(&'static str, String)>, AiError> {
    let mut h = Vec::new();
    if let Some(key) = api_key(c)? {
        h.push(("authorization", format!("Bearer {key}")));
    }
    if base(c).contains("openrouter.ai") {
        h.push(("http-referer", "https://github.com/A-TWJ/scout".to_string()));
        h.push(("x-title", "Scout".to_string()));
    }
    Ok(h)
}

fn schema_instruction(call: &ToolCall<'_>) -> String {
    format!(
        "\n\nRespond with ONLY a single JSON object (no prose, no code fences) that matches this JSON Schema:\n{}",
        call.tool.schema
    )
}

fn body(call: &ToolCall<'_>, mode: Mode, tokens: TokenParam) -> Value {
    let user = match mode {
        Mode::Tools => call.user.clone(),
        Mode::JsonObject | Mode::Plain => format!("{}{}", call.user, schema_instruction(call)),
    };
    let mut body = json!({
        "model": call.model,
        "messages": [
            { "role": "system", "content": call.system },
            { "role": "user", "content": user },
        ],
    });
    body[tokens.key()] = json!(call.max_tokens);
    match mode {
        Mode::Tools => {
            body["tools"] = json!([{
                "type": "function",
                "function": {
                    "name": call.tool.name,
                    "description": call.tool.description,
                    "parameters": call.tool.schema,
                }
            }]);
            body["tool_choice"] = json!({ "type": "function", "function": { "name": call.tool.name } });
        }
        Mode::JsonObject => body["response_format"] = json!({ "type": "json_object" }),
        Mode::Plain => {}
    }
    body
}

pub async fn call_tool(c: &AiClient, call: &ToolCall<'_>) -> Result<ToolOutput, AiError> {
    let mut mode = Mode::Tools;
    let mut tokens =
        if base(c).contains("api.openai.com") { TokenParam::MaxCompletionTokens } else { TokenParam::MaxTokens };
    // Each fallback can happen at most once, so this terminates.
    for _ in 0..6 {
        match send(c, call, mode, tokens).await {
            Err(AiError::BadRequest(msg)) => {
                let m = msg.to_lowercase();
                if m.contains("max_tokens") || m.contains("max_completion_tokens") {
                    let other = match tokens {
                        TokenParam::MaxTokens => TokenParam::MaxCompletionTokens,
                        TokenParam::MaxCompletionTokens => TokenParam::MaxTokens,
                    };
                    if m.contains(other.key()) || m.contains("unsupported parameter") {
                        tokens = other;
                        continue;
                    }
                }
                match next_mode(mode, &m) {
                    Some(next) => mode = next,
                    None => return Err(AiError::BadRequest(msg)),
                }
            }
            // The server accepted tools but the model answered without a usable call.
            Err(AiError::NoStructuredOutput) if mode == Mode::Tools => mode = Mode::JsonObject,
            other => return other,
        }
    }
    Err(AiError::NoStructuredOutput)
}

/// The next fallback mode for a 400 error message, if it looks like the server
/// rejected the current mode.
fn next_mode(mode: Mode, msg: &str) -> Option<Mode> {
    let mentions = |words: &[&str]| words.iter().any(|w| msg.contains(w));
    match mode {
        Mode::Tools if mentions(&["tool", "function"]) => Some(Mode::JsonObject),
        Mode::JsonObject if mentions(&["response_format", "json"]) => Some(Mode::Plain),
        _ => None,
    }
}

async fn send(c: &AiClient, call: &ToolCall<'_>, mode: Mode, tokens: TokenParam) -> Result<ToolOutput, AiError> {
    let body = body(call, mode, tokens);
    let resp = JsonRequest {
        http: &c.http,
        method: Method::POST,
        url: format!("{}/chat/completions", base(c)),
        headers: headers(c)?,
        body: Some(&body),
        timeout: call.timeout,
        model: Some(call.model),
    }
    .send()
    .await?;
    parse_response(&resp, call.model)
}

pub fn parse_response(resp: &Value, requested_model: &str) -> Result<ToolOutput, AiError> {
    // Some servers return 200 with an error object.
    if let Some(err) = resp.get("error").filter(|e| !e.is_null()) {
        let msg = err.get("message").and_then(Value::as_str).or(err.as_str()).unwrap_or("unknown error");
        return Err(AiError::BadResponse(msg.to_string()));
    }
    let usage = resp.get("usage");
    let tok = |k: &str| usage.and_then(|u| u.get(k)).and_then(Value::as_u64).unwrap_or(0);
    let model = resp.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or(requested_model);
    let choice = resp.pointer("/choices/0").ok_or_else(|| AiError::BadResponse("no choices".into()))?;
    let message = choice.get("message").unwrap_or(&Value::Null);

    let from_tool = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .and_then(|calls| calls.iter().find_map(|tc| tc.pointer("/function/arguments")))
        .or_else(|| message.pointer("/function_call/arguments"))
        .and_then(parse::arguments_value);
    let input =
        from_tool.or_else(|| message.get("content").and_then(content_text).and_then(|t| parse::extract_json(&t)));

    match (input, choice.get("finish_reason").and_then(Value::as_str)) {
        (Some(input), _) => Ok(ToolOutput {
            input,
            model: model.to_string(),
            input_tokens: tok("prompt_tokens"),
            output_tokens: tok("completion_tokens"),
            // What these servers charge for cached input differs from one to the next: priced in full.
            cached: Cached::default(),
        }),
        (None, Some("length")) => Err(AiError::Truncated),
        (None, Some("content_filter")) => Err(AiError::Refused),
        (None, _) => Err(AiError::NoStructuredOutput),
    }
}

/// The context opens the first user message. Servers with automatic prefix caching
/// (OpenAI and others) then reuse it for follow-up questions.
fn chat_body(call: &ChatCall<'_>, tokens: TokenParam) -> Value {
    let mut messages = vec![json!({ "role": "system", "content": call.system })];
    let turns = call.turns();
    let last = turns.len() - 1;
    for (i, turn) in turns.into_iter().enumerate() {
        let text = if i == 0 {
            format!(
                "{}

{}",
                call.context, turn.text
            )
        } else {
            turn.text
        };
        // The picture that goes with the question, as the servers that take pictures take them.
        let content = match call.image.filter(|_| i == last) {
            Some(png) => {
                let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png));
                json!([{ "type": "text", "text": text }, { "type": "image_url", "image_url": { "url": url } }])
            }
            None => json!(text),
        };
        messages.push(json!({ "role": if turn.assistant { "assistant" } else { "user" }, "content": content }));
    }
    let mut body = json!({ "model": call.model, "messages": messages });
    body[tokens.key()] = json!(call.max_tokens);
    body
}

pub async fn call_chat(c: &AiClient, call: &ChatCall<'_>) -> Result<ChatOutput, AiError> {
    let mut tokens =
        if base(c).contains("api.openai.com") { TokenParam::MaxCompletionTokens } else { TokenParam::MaxTokens };
    for _ in 0..2 {
        let body = chat_body(call, tokens);
        let result = JsonRequest {
            http: &c.http,
            method: Method::POST,
            url: format!("{}/chat/completions", base(c)),
            headers: headers(c)?,
            body: Some(&body),
            timeout: call.timeout,
            model: Some(call.model),
        }
        .send()
        .await;
        match result {
            Ok(resp) => return parse_chat_response(&resp, call.model),
            Err(AiError::BadRequest(m)) if m.contains("max_tokens") || m.contains("max_completion_tokens") => {
                tokens = match tokens {
                    TokenParam::MaxTokens => TokenParam::MaxCompletionTokens,
                    TokenParam::MaxCompletionTokens => TokenParam::MaxTokens,
                };
            }
            Err(e) => return Err(e),
        }
    }
    Err(AiError::BadRequest("the server rejected both max_tokens and max_completion_tokens".into()))
}

pub fn parse_chat_response(resp: &Value, requested_model: &str) -> Result<ChatOutput, AiError> {
    if let Some(err) = resp.get("error").filter(|e| !e.is_null()) {
        let msg = err.get("message").and_then(Value::as_str).or(err.as_str()).unwrap_or("unknown error");
        return Err(AiError::BadResponse(msg.to_string()));
    }
    let usage = resp.get("usage");
    let tok = |k: &str| usage.and_then(|u| u.get(k)).and_then(Value::as_u64).unwrap_or(0);
    let model = resp.get("model").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or(requested_model);
    let choice = resp.pointer("/choices/0").ok_or_else(|| AiError::BadResponse("no choices".into()))?;
    let text = choice.pointer("/message/content").and_then(content_text).unwrap_or_default();
    chat_output(
        text,
        choice.get("finish_reason").and_then(Value::as_str),
        model.to_string(),
        tok("prompt_tokens"),
        tok("completion_tokens"),
        Cached::default(),
    )
}

/// Message content is a string, or an array of parts with `text`.
fn content_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => {
            Some(parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"))
        }
        _ => None,
    }
}

pub async fn list_models(c: &AiClient) -> Result<Vec<String>, AiError> {
    let resp = JsonRequest {
        http: &c.http,
        method: Method::GET,
        url: format!("{}/models", base(c)),
        headers: headers(c)?,
        body: None,
        timeout: Duration::from_secs(30),
        model: None,
    }
    .send()
    .await?;
    Ok(model_ids(&resp))
}

/// `{"data":[{"id":..}]}` (OpenAI) or `{"models":[{"name":..}]}` (Ollama native).
pub fn model_ids(resp: &Value) -> Vec<String> {
    let list = resp.get("data").or_else(|| resp.get("models")).and_then(Value::as_array);
    let mut ids: Vec<String> = list
        .map(|a| {
            a.iter()
                .filter_map(|m| m.get("id").or_else(|| m.get("name")).and_then(Value::as_str))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids
}

/// A minimal chat request proving the key and model work. Returns the model that answered.
pub async fn ping(c: &AiClient, model: &str) -> Result<String, AiError> {
    let mut tokens =
        if base(c).contains("api.openai.com") { TokenParam::MaxCompletionTokens } else { TokenParam::MaxTokens };
    for _ in 0..2 {
        let mut body = json!({
            "model": model,
            "messages": [{ "role": "user", "content": "Reply with: ok" }],
        });
        body[tokens.key()] = json!(32);
        let result = JsonRequest {
            http: &c.http,
            method: Method::POST,
            url: format!("{}/chat/completions", base(c)),
            headers: headers(c)?,
            body: Some(&body),
            timeout: Duration::from_secs(60),
            model: Some(model),
        }
        .send()
        .await;
        match result {
            Ok(resp) => {
                return Ok(resp
                    .get("model")
                    .and_then(Value::as_str)
                    .filter(|m| !m.is_empty())
                    .unwrap_or(model)
                    .to_string())
            }
            Err(AiError::BadRequest(m)) if m.contains("max_tokens") || m.contains("max_completion_tokens") => {
                tokens = match tokens {
                    TokenParam::MaxTokens => TokenParam::MaxCompletionTokens,
                    TokenParam::MaxCompletionTokens => TokenParam::MaxTokens,
                };
            }
            Err(e) => return Err(e),
        }
    }
    Err(AiError::BadRequest("the server rejected both max_tokens and max_completion_tokens".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::call::{Effort, ToolSpec, Turn};

    fn call(tool: &ToolSpec) -> ToolCall<'_> {
        ToolCall {
            model: "m",
            system: "sys",
            user: "hi".into(),
            pdf: None,
            tool,
            max_tokens: 50,
            effort: Effort::Low,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn body_modes() {
        let tool = ToolSpec { name: "rec", description: "d", schema: json!({"type": "object"}) };
        let c = call(&tool);
        let b = body(&c, Mode::Tools, TokenParam::MaxTokens);
        assert_eq!(b["tool_choice"]["function"]["name"], "rec");
        assert_eq!(b["max_tokens"], 50);
        assert_eq!(b["messages"][1]["content"], "hi");
        let b = body(&c, Mode::JsonObject, TokenParam::MaxCompletionTokens);
        assert!(b.get("tools").is_none());
        assert_eq!(b["response_format"]["type"], "json_object");
        assert_eq!(b["max_completion_tokens"], 50);
        assert!(b["messages"][1]["content"].as_str().unwrap().contains("JSON Schema"));
        let b = body(&c, Mode::Plain, TokenParam::MaxTokens);
        assert!(b.get("response_format").is_none());
    }

    #[test]
    fn fallback_order() {
        assert_eq!(next_mode(Mode::Tools, "this model does not support tools"), Some(Mode::JsonObject));
        assert_eq!(next_mode(Mode::JsonObject, "response_format not supported"), Some(Mode::Plain));
        assert_eq!(next_mode(Mode::Plain, "anything"), None);
        assert_eq!(next_mode(Mode::Tools, "context too long"), None);
    }

    #[test]
    fn parses_tool_calls_and_content() {
        let resp = json!({
            "model": "gpt-x",
            "choices": [{"finish_reason": "stop", "message": {"tool_calls": [
                {"type": "function", "function": {"name": "rec", "arguments": "{\"value\": \"7\"}"}}
            ]}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 3}
        });
        let out = parse_response(&resp, "m").unwrap();
        assert_eq!(out.input["value"], "7");
        assert_eq!((out.input_tokens, out.output_tokens, out.model.as_str()), (12, 3, "gpt-x"));

        let resp = json!({"choices": [{"message": {"content": "```json\n{\"a\": 1}\n```"}}]});
        let out = parse_response(&resp, "m").unwrap();
        assert_eq!(out.input["a"], 1);
        assert_eq!(out.model, "m");

        let resp = json!({"choices": [{"finish_reason": "length", "message": {"content": "{\"a\": "}}]});
        assert!(matches!(parse_response(&resp, "m"), Err(AiError::Truncated)));
        let resp = json!({"choices": [{"message": {"content": "I can't."}}]});
        assert!(matches!(parse_response(&resp, "m"), Err(AiError::NoStructuredOutput)));
        let resp = json!({"error": {"message": "nope"}});
        assert!(matches!(parse_response(&resp, "m"), Err(AiError::BadResponse(_))));
    }

    #[test]
    fn chat_body_puts_context_first() {
        let call = ChatCall {
            model: "m",
            system: "sys",
            context: "<item>x</item>".into(),
            pdf: None,
            image: None,
            history: vec![Turn { assistant: false, text: "q1".into() }, Turn { assistant: true, text: "a1".into() }],
            question: "q2".into(),
            max_tokens: 50,
            effort: Effort::Medium,
            timeout: Duration::from_secs(1),
            web_search: 0,
        };
        let b = chat_body(&call, TokenParam::MaxCompletionTokens);
        let m = b["messages"].as_array().unwrap();
        assert_eq!(m.len(), 4);
        assert_eq!(m[0]["content"], "sys");
        assert_eq!(
            m[1]["content"],
            "<item>x</item>

q1"
        );
        assert_eq!((m[2]["role"].as_str(), m[3]["content"].as_str()), (Some("assistant"), Some("q2")));
        assert_eq!(b["max_completion_tokens"], 50);
        assert!(b.get("tools").is_none());
    }

    #[test]
    fn parses_chat_answers() {
        let resp = json!({
            "model": "gpt-x",
            "choices": [{"finish_reason": "stop", "message": {"content": "It is **public**."}}],
            "usage": {"prompt_tokens": 12, "completion_tokens": 3}
        });
        let out = parse_chat_response(&resp, "m").unwrap();
        assert_eq!((out.text.as_str(), out.model.as_str(), out.truncated), ("It is **public**.", "gpt-x", false));
        assert_eq!((out.input_tokens, out.output_tokens), (12, 3));
        let resp = json!({"choices": [{"finish_reason": "length", "message": {"content": [{"text": "Part"}]}}]});
        assert!(parse_chat_response(&resp, "m").unwrap().truncated);
        let resp = json!({"choices": [{"finish_reason": "content_filter", "message": {"content": null}}]});
        assert!(matches!(parse_chat_response(&resp, "m"), Err(AiError::Refused)));
        let resp = json!({"error": {"message": "nope"}});
        assert!(matches!(parse_chat_response(&resp, "m"), Err(AiError::BadResponse(_))));
    }

    #[test]
    fn lists_models_from_either_shape() {
        assert_eq!(model_ids(&json!({"data": [{"id": "b"}, {"id": "a"}]})), vec!["a", "b"]);
        assert_eq!(model_ids(&json!({"models": [{"name": "llama3"}]})), vec!["llama3"]);
        assert!(model_ids(&json!({})).is_empty());
    }
}

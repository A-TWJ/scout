//! Shared HTTP plumbing: timeouts, User-Agent and readable errors.

use std::time::Duration;

use anyhow::{anyhow, Result};
use reqwest::RequestBuilder;
use serde_json::Value;

pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_ERROR_CHARS: usize = 300;

pub(crate) fn user_agent() -> String {
    format!("Scout/{} (+https://github.com/scout-app/scout)", env!("CARGO_PKG_VERSION"))
}

/// Sends the request with a timeout and returns the response body. Non-2xx responses become
/// an error that carries the service's own error text.
pub(crate) async fn send(service: &str, req: RequestBuilder) -> Result<String> {
    let resp = req
        .timeout(TIMEOUT)
        .header(reqwest::header::USER_AGENT, user_agent())
        .send()
        .await
        .map_err(|e| network_error(service, e))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if status.is_success() {
        return Ok(body);
    }
    let reason = status.canonical_reason().unwrap_or("error");
    match error_detail(&body) {
        Some(detail) => Err(anyhow!("{service} rejected the message (HTTP {} {reason}): {detail}", status.as_u16())),
        None => Err(anyhow!("{service} rejected the message (HTTP {} {reason})", status.as_u16())),
    }
}

/// Builds a readable error. The URL is dropped because it can contain tokens (Telegram).
fn network_error(service: &str, e: reqwest::Error) -> anyhow::Error {
    let e = e.without_url();
    if e.is_timeout() {
        anyhow!("{service} did not answer within {} seconds", TIMEOUT.as_secs())
    } else if e.is_connect() {
        anyhow!("Could not connect to {service}: {}", root_cause(&e))
    } else if e.is_builder() {
        anyhow!("Invalid {service} address: {}", root_cause(&e))
    } else {
        anyhow!("Request to {service} failed: {}", root_cause(&e))
    }
}

fn root_cause(e: &(dyn std::error::Error + 'static)) -> String {
    let mut cur = e;
    while let Some(next) = cur.source() {
        cur = next;
    }
    cur.to_string()
}

/// Pulls a human-readable error out of a response body. Understands the shapes used by
/// Telegram (`description`), Discord/Gotify/Matrix (`message`, `error`, `error_description`),
/// Pushover (`errors: [..]`) and plain-text bodies.
pub(crate) fn error_detail(body: &str) -> Option<String> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    if let Ok(json) = serde_json::from_str::<Value>(body) {
        if let Some(s) = json_error(&json) {
            return Some(super::escape::truncate(&s, MAX_ERROR_CHARS));
        }
    }
    if body.starts_with('<') {
        // An HTML error page carries no useful detail.
        return None;
    }
    Some(super::escape::truncate(&super::escape::collapse_ws(body), MAX_ERROR_CHARS))
}

fn json_error(json: &Value) -> Option<String> {
    let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from);
    for key in ["description", "errorDescription", "error_description", "message", "error"] {
        match json.get(key) {
            Some(v @ Value::String(_)) => {
                if let Some(s) = text(v) {
                    return Some(s);
                }
            }
            Some(obj @ Value::Object(_)) => {
                if let Some(s) = json_error(obj) {
                    return Some(s);
                }
            }
            _ => {}
        }
    }
    if let Some(errors) = json.get("errors").and_then(Value::as_array) {
        let parts: Vec<String> = errors.iter().filter_map(|e| text(e).or_else(|| json_error(e))).collect();
        if !parts.is_empty() {
            return Some(parts.join("; "));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_service_errors() {
        assert_eq!(
            error_detail(r#"{"ok":false,"error_code":400,"description":"Bad Request: chat not found"}"#).as_deref(),
            Some("Bad Request: chat not found")
        );
        assert_eq!(error_detail(r#"{"message":"Unknown Webhook","code":10015}"#).as_deref(), Some("Unknown Webhook"));
        assert_eq!(error_detail(r#"{"errcode":"M_FORBIDDEN","error":"Not in room"}"#).as_deref(), Some("Not in room"));
        assert_eq!(
            error_detail(r#"{"status":0,"errors":["user key is invalid","token is invalid"]}"#).as_deref(),
            Some("user key is invalid; token is invalid")
        );
        assert_eq!(error_detail(r#"{"error":{"code":"x","message":"nested"}}"#).as_deref(), Some("nested"));
        assert_eq!(
            error_detail(r#"{"error":"Unauthorized","errorCode":401,"errorDescription":"invalid token"}"#).as_deref(),
            Some("invalid token")
        );
        assert_eq!(error_detail("invalid_payload").as_deref(), Some("invalid_payload"));
        assert_eq!(error_detail("<html>oops</html>"), None);
        assert_eq!(error_detail("  "), None);
    }
}

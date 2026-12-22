//! User-facing AI errors and HTTP status classification.

use reqwest::StatusCode;
use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum AiError {
    #[error("Missing API key for {0}. Add it in Settings → AI providers.")]
    MissingKey(String),
    #[error("No model configured for {0}. Pick one in Settings → AI providers.")]
    NoModel(String),
    #[error("Invalid API key")]
    InvalidKey,
    #[error("Access denied: {0}")]
    Forbidden(String),
    #[error("Model not found: {0}")]
    ModelNotFound(String),
    #[error("Endpoint not found ({0}). Check the provider's base URL.")]
    EndpointNotFound(String),
    #[error("Rate limited: {0}")]
    RateLimited(String),
    #[error("Quota or credits exhausted: {0}")]
    Quota(String),
    #[error("The provider is overloaded. Try again later.")]
    Overloaded,
    #[error("Request too large: {0}")]
    TooLarge(String),
    #[error("Request rejected: {0}")]
    BadRequest(String),
    #[error("Provider error (HTTP {0}): {1}")]
    Server(u16, String),
    #[error("Request timed out after {0}s")]
    Timeout(u64),
    #[error("Could not connect to {0}. Is the server running and the base URL correct?")]
    Connect(String),
    #[error("Network error: {0}")]
    Network(String),
    #[error("Unexpected response from the provider: {0}")]
    BadResponse(String),
    #[error("The model did not return a structured result")]
    NoStructuredOutput,
    #[error("The response was cut off (max tokens reached)")]
    Truncated,
    #[error("The model declined to process this item")]
    Refused,
}

impl AiError {
    pub fn is_retryable(&self) -> bool {
        matches!(self, AiError::RateLimited(_) | AiError::Overloaded | AiError::Server(..) | AiError::Network(_))
    }

    /// What a failure kept on an item means for running it again: 0 = it may pass on a retry
    /// (overload, network, a bad answer), 1 = the user has to fix a setting first (key, model,
    /// credit, address), 2 = this item can't be processed (too large, declined).
    pub fn failure_kind(&self) -> u8 {
        match self {
            AiError::TooLarge(_) | AiError::Refused => 2,
            AiError::MissingKey(_)
            | AiError::NoModel(_)
            | AiError::InvalidKey
            | AiError::Forbidden(_)
            | AiError::ModelNotFound(_)
            | AiError::EndpointNotFound(_)
            | AiError::Quota(_)
            | AiError::BadRequest(_)
            | AiError::Connect(_) => 1,
            _ => 0,
        }
    }

    /// Classify a non-success HTTP response. `model` is the model the request named, if any.
    pub fn from_status(status: StatusCode, body: &str, model: Option<&str>) -> Self {
        let msg = error_message(body);
        let lower = msg.to_lowercase();
        match status.as_u16() {
            401 => AiError::InvalidKey,
            402 => AiError::Quota(msg),
            403 => AiError::Forbidden(msg),
            404 => match model {
                Some(m) if lower.contains("model") || lower.contains(&m.to_lowercase()) => {
                    AiError::ModelNotFound(m.to_string())
                }
                _ => AiError::EndpointNotFound(msg),
            },
            408 => AiError::Network(msg),
            413 => AiError::TooLarge(msg),
            429 if lower.contains("quota") || lower.contains("billing") || lower.contains("credit") => {
                AiError::Quota(msg)
            }
            429 => AiError::RateLimited(msg),
            529 => AiError::Overloaded,
            400 | 422 => {
                if let Some(m) = model {
                    let not_found = lower.contains("not found")
                        || lower.contains("does not exist")
                        || lower.contains("invalid model")
                        || lower.contains("unknown model");
                    if not_found && lower.contains("model") {
                        return AiError::ModelNotFound(m.to_string());
                    }
                }
                if lower.contains("credit balance") {
                    return AiError::Quota(msg);
                }
                if lower.contains("too long")
                    || lower.contains("too large")
                    || lower.contains("context length")
                    || lower.contains("maximum context")
                {
                    return AiError::TooLarge(msg);
                }
                AiError::BadRequest(msg)
            }
            s if s >= 500 => AiError::Server(s, msg),
            s => AiError::BadRequest(format!("HTTP {s}: {msg}")),
        }
    }

    pub fn from_reqwest(e: reqwest::Error, url: &str, timeout_secs: u64) -> Self {
        if e.is_timeout() {
            AiError::Timeout(timeout_secs)
        } else if e.is_connect() {
            AiError::Connect(host_of(url))
        } else if e.is_decode() {
            AiError::BadResponse(e.to_string())
        } else {
            AiError::Network(e.without_url().to_string())
        }
    }
}

/// Pull a readable message out of an error body. Handles Anthropic/OpenAI
/// (`{"error":{"message":..}}`), Ollama (`{"error":".."}`) and plain text.
pub fn error_message(body: &str) -> String {
    let fallback = || {
        let t = body.trim();
        if t.is_empty() {
            "no details".to_string()
        } else if t.starts_with('<') {
            "the server returned an HTML page".to_string()
        } else {
            truncate(t, 300)
        }
    };
    let Ok(v) = serde_json::from_str::<Value>(body) else { return fallback() };
    let candidates =
        [v.pointer("/error/message"), v.get("error").filter(|e| e.is_string()), v.get("message"), v.get("detail")];
    let found = candidates
        .into_iter()
        .flatten()
        .find_map(|m| m.as_str().map(|s| truncate(s.trim(), 300)))
        .filter(|s| !s.is_empty());
    found.unwrap_or_else(fallback)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max).collect();
        format!("{cut}…")
    }
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .map(|u| match (u.host_str(), u.port()) {
            (Some(h), Some(p)) => format!("{h}:{p}"),
            (Some(h), None) => h.to_string(),
            _ => url.to_string(),
        })
        .unwrap_or_else(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_statuses() {
        let e = AiError::from_status(StatusCode::UNAUTHORIZED, "{}", None);
        assert_eq!(e.to_string(), "Invalid API key");

        let body = r#"{"type":"error","error":{"type":"not_found_error","message":"model: claude-x"}}"#;
        let e = AiError::from_status(StatusCode::NOT_FOUND, body, Some("claude-x"));
        assert_eq!(e.to_string(), "Model not found: claude-x");

        let e = AiError::from_status(StatusCode::NOT_FOUND, "404 page not found", Some("m"));
        assert!(matches!(e, AiError::EndpointNotFound(_)));

        let e = AiError::from_status(StatusCode::TOO_MANY_REQUESTS, r#"{"error":{"message":"slow down"}}"#, None);
        assert!(e.to_string().starts_with("Rate limited"));
        assert!(e.is_retryable());

        let body = r#"{"error":{"message":"You exceeded your current quota"}}"#;
        let e = AiError::from_status(StatusCode::TOO_MANY_REQUESTS, body, None);
        assert!(matches!(e, AiError::Quota(_)));
        assert!(!e.is_retryable());

        let e = AiError::from_status(StatusCode::from_u16(529).unwrap(), "", None);
        assert!(matches!(e, AiError::Overloaded));
        assert_eq!((e.failure_kind(), AiError::InvalidKey.failure_kind(), AiError::Refused.failure_kind()), (0, 1, 2));

        let e =
            AiError::from_status(StatusCode::BAD_REQUEST, r#"{"error":"model 'llama9' not found"}"#, Some("llama9"));
        assert!(matches!(e, AiError::ModelNotFound(_)));
    }

    #[test]
    fn extracts_messages() {
        assert_eq!(error_message(r#"{"error":"boom"}"#), "boom");
        assert_eq!(error_message("<html>bad</html>"), "the server returned an HTML page");
        assert_eq!(error_message(""), "no details");
    }
}

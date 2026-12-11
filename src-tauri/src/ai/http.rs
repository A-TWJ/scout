//! JSON HTTP calls with retry, backoff and user-facing error mapping.

use std::time::Duration;

use reqwest::header::{HeaderMap, RETRY_AFTER};
use reqwest::{Method, RequestBuilder};
use serde_json::Value;

use super::error::AiError;

pub const USER_AGENT: &str = concat!("Scout/", env!("CARGO_PKG_VERSION"), " (+https://github.com/scout-app/scout)");

const MAX_ATTEMPTS: u32 = 4;
const MAX_RETRY_WAIT: Duration = Duration::from_secs(60);

pub struct JsonRequest<'a> {
    pub http: &'a reqwest::Client,
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<&'a Value>,
    pub timeout: Duration,
    /// The model named by the request, for "Model not found" errors.
    pub model: Option<&'a str>,
}

impl JsonRequest<'_> {
    fn build(&self) -> RequestBuilder {
        let mut rb = self
            .http
            .request(self.method.clone(), &self.url)
            .timeout(self.timeout)
            .header(reqwest::header::USER_AGENT, USER_AGENT);
        for (k, v) in &self.headers {
            rb = rb.header(*k, v);
        }
        if let Some(body) = self.body {
            rb = rb.json(body);
        }
        rb
    }

    /// Send the request, retrying 429/5xx/529 and transient network errors.
    pub async fn send(&self) -> Result<Value, AiError> {
        let mut attempt = 0;
        loop {
            attempt += 1;
            match self.send_once().await {
                Ok(v) => return Ok(v),
                Err((err, retry_after)) => {
                    if !err.is_retryable() || attempt >= MAX_ATTEMPTS {
                        return Err(err);
                    }
                    tokio::time::sleep(retry_after.unwrap_or_else(|| backoff(attempt))).await;
                }
            }
        }
    }

    async fn send_once(&self) -> Result<Value, (AiError, Option<Duration>)> {
        let secs = self.timeout.as_secs();
        let resp = self.build().send().await.map_err(|e| (AiError::from_reqwest(e, &self.url, secs), None))?;
        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let text = resp.text().await.map_err(|e| (AiError::from_reqwest(e, &self.url, secs), None))?;
        if !status.is_success() {
            return Err((AiError::from_status(status, &text, self.model), retry_after));
        }
        serde_json::from_str(&text).map_err(|_| {
            let snippet: String = text.chars().take(200).collect();
            (AiError::BadResponse(format!("not JSON: {snippet}")), None)
        })
    }
}

/// Exponential backoff with a little jitter: ~2s, 4s, 8s.
fn backoff(attempt: u32) -> Duration {
    let base = 1000u64 << attempt.min(5);
    let jitter = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::from(d.subsec_millis()) % 500)
        .unwrap_or(0);
    Duration::from_millis(base + jitter)
}

fn parse_retry_after(headers: &HeaderMap) -> Option<Duration> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    let secs: f64 = raw.parse().ok()?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    Some(Duration::from_secs_f64(secs).min(MAX_RETRY_WAIT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::HeaderValue;

    #[test]
    fn retry_after_is_parsed_and_capped() {
        let mut h = HeaderMap::new();
        h.insert(RETRY_AFTER, HeaderValue::from_static("3"));
        assert_eq!(parse_retry_after(&h), Some(Duration::from_secs(3)));
        h.insert(RETRY_AFTER, HeaderValue::from_static("9999"));
        assert_eq!(parse_retry_after(&h), Some(MAX_RETRY_WAIT));
        h.insert(RETRY_AFTER, HeaderValue::from_static("Wed, 21 Oct 2015 07:28:00 GMT"));
        assert_eq!(parse_retry_after(&h), None);
    }

    #[test]
    fn backoff_grows() {
        assert!(backoff(1) < backoff(2));
        assert!(backoff(3) <= Duration::from_millis(8500));
    }
}

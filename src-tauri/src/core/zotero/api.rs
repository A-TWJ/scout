//! A small client for the Zotero Web API v3: key info, collections and item creation.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use reqwest::header::{HeaderMap, CONTENT_TYPE};
use reqwest::RequestBuilder;
use serde_json::Value;

use super::map::{self, WriteResult};
use crate::models::{ZoteroAccount, ZoteroCollection};
use crate::sources::util::{self, Pacer};

pub const API_BASE: &str = "https://api.zotero.org";
/// Most objects Zotero accepts in one write request.
pub const MAX_BATCH: usize = 50;
/// Longest pause requested with a `Backoff` header that we wait out before giving up.
const MAX_BACKOFF_WAIT: Duration = Duration::from_secs(30);
const WHAT: &str = "Zotero";

/// Pacing shared by every request to one Zotero server.
pub struct Limits {
    pacer: Pacer,
    /// Set from a `Backoff` header: no request before this time.
    backoff_until: Mutex<Option<Instant>>,
}

impl Limits {
    pub const fn new() -> Self {
        Self { pacer: Pacer::new(Duration::from_millis(250)), backoff_until: Mutex::new(None) }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::new()
    }
}

pub static LIMITS: Limits = Limits::new();

pub struct Api<'a> {
    pub http: &'a reqwest::Client,
    pub base: &'a str,
    pub key: &'a str,
    pub limits: &'static Limits,
}

impl Api<'_> {
    fn auth(&self, req: RequestBuilder) -> RequestBuilder {
        req.header("Zotero-API-Key", self.key).header("Zotero-API-Version", "3").timeout(util::DEFAULT_TIMEOUT)
    }

    async fn wait_for_backoff(&self) -> Result<()> {
        let until = *self.limits.backoff_until.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wait) = until.and_then(|t| t.checked_duration_since(Instant::now())) {
            if wait > MAX_BACKOFF_WAIT {
                bail!("Zotero asked Scout to pause, try again in {} s", wait.as_secs() + 1);
            }
            tokio::time::sleep(wait).await;
        }
        Ok(())
    }

    fn note_backoff(&self, headers: &HeaderMap) {
        let secs = headers.get("Backoff").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse::<u64>().ok());
        if let Some(secs) = secs {
            *self.limits.backoff_until.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(Instant::now() + Duration::from_secs(secs));
        }
    }

    /// Sends one request politely: paced, after any requested backoff, with 429/503
    /// answers retried by `send_with_headers`.
    async fn send(&self, req: RequestBuilder) -> Result<Value> {
        self.wait_for_backoff().await?;
        let (headers, body) = self.limits.pacer.run(util::send_with_headers(WHAT, self.auth(req))).await?;
        self.note_backoff(&headers);
        util::parse_json(WHAT, &body)
    }

    /// The account behind the key; fails when it cannot write to the personal library.
    pub async fn account(&self) -> Result<ZoteroAccount> {
        let v = self.send(self.http.get(format!("{}/keys/current", self.base))).await?;
        map::parse_key_info(&v)
    }

    /// The user's collections (the first 100), with full paths.
    pub async fn collections(&self, user_id: u64) -> Result<Vec<ZoteroCollection>> {
        let url = format!("{}/users/{user_id}/collections?limit=100", self.base);
        let v = self.send(self.http.get(url)).await?;
        Ok(map::parse_collections(&v))
    }

    /// Creates up to [`MAX_BATCH`] objects in one request. The write token makes a retry
    /// of the same request create nothing twice.
    pub async fn create(&self, user_id: u64, objects: &[Value]) -> Result<WriteResult> {
        if objects.len() > MAX_BATCH {
            bail!("Zotero accepts at most {MAX_BATCH} items per request");
        }
        let token = uuid::Uuid::new_v4().simple().to_string();
        let req = self
            .http
            .post(format!("{}/users/{user_id}/items", self.base))
            .header(CONTENT_TYPE, "application/json")
            .header("Zotero-Write-Token", token)
            .body(serde_json::to_vec(objects)?);
        let v = self.send(req).await?;
        Ok(map::parse_write_response(&v, objects.len()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// Serves one canned response per connection and records each full request.
    pub async fn serve(responses: Vec<String>) -> (String, Arc<std::sync::Mutex<Vec<String>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let seen = Arc::new(std::sync::Mutex::new(vec![]));
        let log = seen.clone();
        tokio::spawn(async move {
            for resp in responses {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let mut buf = vec![];
                let mut chunk = [0u8; 8192];
                // Read the headers, then as much body as Content-Length announces.
                loop {
                    let n = sock.read(&mut chunk).await.expect("read");
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_string())
                            })
                            .and_then(|v| v.parse::<usize>().ok())
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        break;
                    }
                }
                log.lock().expect("lock").push(String::from_utf8_lossy(&buf).to_string());
                sock.write_all(resp.as_bytes()).await.expect("write");
                sock.shutdown().await.ok();
            }
        });
        (base, seen)
    }

    pub fn ok_json(body: &Value, extra_headers: &str) -> String {
        let body = body.to_string();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    #[tokio::test]
    async fn checks_key_lists_collections_and_creates() {
        static TEST_LIMITS: Limits = Limits::new();
        let (base, seen) = serve(vec![
            ok_json(&json!({"userID": 9, "username": "ada", "access": {"user": {"library": true, "write": true}}}), ""),
            ok_json(&json!([{"key": "A", "data": {"key": "A", "name": "Reading", "parentCollection": false}}]), ""),
            ok_json(&json!({"successful": {"0": {"key": "NEW00001"}}, "failed": {}}), ""),
        ])
        .await;
        let http = reqwest::Client::new();
        let api = Api { http: &http, base: &base, key: "secret-key", limits: &TEST_LIMITS };
        assert_eq!(api.account().await.unwrap(), ZoteroAccount { user_id: 9, username: "ada".into() });
        assert_eq!(api.collections(9).await.unwrap()[0].name, "Reading");
        let r = api.create(9, &[json!({"itemType": "webpage", "title": "T"})]).await.unwrap();
        assert_eq!(r.created, vec![(0, "NEW00001".to_string())]);

        let seen = seen.lock().unwrap();
        assert!(seen[0].starts_with("GET /keys/current "), "{}", seen[0]);
        assert!(seen[1].starts_with("GET /users/9/collections?limit=100 "));
        let post = &seen[2];
        let lower = post.to_lowercase();
        assert!(post.starts_with("POST /users/9/items "));
        assert!(lower.contains("zotero-api-key: secret-key"));
        assert!(lower.contains("zotero-api-version: 3"));
        assert!(lower.contains("content-type: application/json"));
        let token = lower.lines().find_map(|l| l.strip_prefix("zotero-write-token: ")).unwrap().trim();
        assert!(token.len() == 32 && token.chars().all(|c| c.is_ascii_hexdigit()), "{token}");
        assert!(post.ends_with(r#"[{"itemType":"webpage","title":"T"}]"#), "{post}");
    }

    #[tokio::test]
    async fn rejects_oversized_batches_and_respects_backoff() {
        static TEST_LIMITS: Limits = Limits::new();
        let (base, seen) = serve(vec![ok_json(&json!({"success": {"0": "K"}}), "Backoff: 3600\r\n")]).await;
        let http = reqwest::Client::new();
        let api = Api { http: &http, base: &base, key: "k", limits: &TEST_LIMITS };
        let too_many = vec![json!({}); MAX_BATCH + 1];
        assert!(api.create(1, &too_many).await.is_err());
        api.create(1, &[json!({})]).await.unwrap();
        let err = api.create(1, &[json!({})]).await.unwrap_err().to_string();
        assert!(err.contains("pause"), "{err}");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn reports_http_errors() {
        static TEST_LIMITS: Limits = Limits::new();
        let (base, _) =
            serve(
                vec!["HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden".to_string()],
            )
            .await;
        let http = reqwest::Client::new();
        let api = Api { http: &http, base: &base, key: "bad", limits: &TEST_LIMITS };
        let err = api.account().await.unwrap_err().to_string();
        assert!(err.contains("HTTP 403"), "{err}");
    }
}

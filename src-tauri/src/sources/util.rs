//! Shared helpers for sources: HTTP, text cleanup, dates, ids, params and form fields.

use std::collections::HashSet;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, NaiveDate, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::header::USER_AGENT;
use reqwest::RequestBuilder;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::FetchCtx;
use crate::models::{FieldKind, FieldSpec, NewItem, SelectOption};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Responses larger than this are rejected (feeds and API pages are far smaller).
const MAX_BODY_BYTES: usize = 25 * 1024 * 1024;
const MAX_ABSTRACT_CHARS: usize = 6000;

// ------------------------------------------------------------------ HTTP

pub fn user_agent(contact: Option<&str>) -> String {
    let contact = contact.map(|c| format!("; mailto:{c}")).unwrap_or_default();
    format!("Scout/{} (+https://github.com/scout-app/scout{contact})", env!("CARGO_PKG_VERSION"))
}

/// The configured contact email, if it looks like one.
pub fn contact(ctx: &FetchCtx) -> Option<&str> {
    ctx.contact_email.as_deref().map(str::trim).filter(|c| !c.is_empty() && c.contains('@'))
}

/// A GET request with Scout's User-Agent and the default timeout.
pub fn get(ctx: &FetchCtx, url: &str) -> RequestBuilder {
    get_with(&ctx.http, url, contact(ctx))
}

pub fn get_with(http: &reqwest::Client, url: &str, contact: Option<&str>) -> RequestBuilder {
    http.get(url).header(USER_AGENT, user_agent(contact)).timeout(DEFAULT_TIMEOUT)
}

fn describe_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "the request timed out".into()
    } else if e.is_connect() {
        format!("could not connect ({e})")
    } else {
        e.to_string()
    }
}

/// Attempts for a request that is rate limited (429) or temporarily unavailable (503).
const MAX_ATTEMPTS: u32 = 3;
/// Longest wait we accept from a Retry-After header before giving up on the retry.
const MAX_RETRY_WAIT: Duration = Duration::from_secs(30);

/// How long to wait before retrying, from Retry-After (seconds) or an increasing backoff.
fn retry_wait(resp: &reqwest::Response, attempt: u32) -> Option<Duration> {
    let header = resp
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    let wait = header.unwrap_or(Duration::from_secs(4 * u64::from(attempt) * u64::from(attempt)));
    (wait <= MAX_RETRY_WAIT).then_some(wait)
}

/// Sends `req` and returns the response body. `what` names the source in errors.
/// Rate-limited and temporarily unavailable responses are retried with backoff.
pub async fn send_bytes(what: &str, req: RequestBuilder) -> Result<Vec<u8>> {
    let mut attempt = 1;
    let mut pending = req;
    let resp = loop {
        let retry = pending.try_clone();
        let resp = pending.send().await.map_err(|e| anyhow!("{what}: {}", describe_error(&e)))?;
        let code = resp.status().as_u16();
        match (code, retry) {
            (429 | 503, Some(next)) if attempt < MAX_ATTEMPTS => match retry_wait(&resp, attempt) {
                Some(wait) => {
                    tokio::time::sleep(wait).await;
                    attempt += 1;
                    pending = next;
                }
                None => break resp,
            },
            _ => break resp,
        }
    };
    let status = resp.status();
    if !status.is_success() {
        let body = read_capped(resp, 64 * 1024).await.unwrap_or_default();
        let snippet = truncate_chars(&clean_text(&String::from_utf8_lossy(&body)), 200);
        let reason = match status.as_u16() {
            429 => "rate limited by the server, try again later".to_string(),
            404 => "not found".to_string(),
            _ => status.canonical_reason().unwrap_or("request failed").to_string(),
        };
        let detail = if snippet.is_empty() { String::new() } else { format!(": {snippet}") };
        bail!("{what}: HTTP {} ({reason}){detail}", status.as_u16());
    }
    read_capped(resp, MAX_BODY_BYTES).await.map_err(|e| anyhow!("{what}: {e}"))
}

pub async fn send_text(what: &str, req: RequestBuilder) -> Result<String> {
    let bytes = send_bytes(what, req).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub async fn send_json<T: DeserializeOwned>(what: &str, req: RequestBuilder) -> Result<T> {
    let bytes = send_bytes(what, req).await?;
    parse_json(what, &bytes)
}

pub fn parse_json<T: DeserializeOwned>(what: &str, bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|e| anyhow!("{what}: unexpected response format ({e})"))
}

async fn read_capped(mut resp: reqwest::Response, cap: usize) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    while let Some(chunk) =
        resp.chunk().await.map_err(|e| anyhow!("reading the response failed: {}", describe_error(&e)))?
    {
        if buf.len() + chunk.len() > cap {
            bail!("the response is larger than {} MB", cap / (1024 * 1024));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

// ------------------------------------------------------------------ text

static SCRIPT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<script\b.*?</script\s*>|<style\b.*?</style\s*>|<!--.*?-->").expect("valid regex"));
static BLOCK_TAG_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)</?(?:p|br|div|li|ul|ol|h[1-6]|tr|td|th|table|blockquote|section|article|hr|img|pre|jats:p|jats:sec|jats:title|jats:list-item|jats:list)\b[^<>]*>",
    )
    .expect("valid regex")
});
static TAG_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"</?[A-Za-z][A-Za-z0-9:_-]*(?:\s[^<>]*)?/?>").expect("valid regex"));
static WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s+").expect("valid regex"));

/// Strips HTML/XML tags, decodes entities and collapses whitespace.
pub fn clean_text(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let s = SCRIPT_RE.replace_all(s, " ");
    let s = BLOCK_TAG_RE.replace_all(&s, " ");
    let s = TAG_RE.replace_all(&s, "");
    let s = html_escape::decode_html_entities(&s);
    WS_RE.replace_all(&s, " ").trim().to_string()
}

/// Cleans an abstract or description and caps its length.
pub fn clean_abstract(s: &str) -> String {
    truncate_chars(&clean_text(s), MAX_ABSTRACT_CHARS)
}

/// Collapses whitespace in text that is already plain (no HTML), capping its length.
pub fn plain_text(s: &str) -> String {
    truncate_chars(WS_RE.replace_all(s, " ").trim(), MAX_ABSTRACT_CHARS)
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((idx, _)) => format!("{}…", s[..idx].trim_end()),
        None => s.to_string(),
    }
}

pub fn join_authors<I: IntoIterator<Item = String>>(names: I, max: usize) -> String {
    let names: Vec<String> = names.into_iter().map(|n| clean_text(&n)).filter(|n| !n.is_empty()).collect();
    let mut out = names.iter().take(max).cloned().collect::<Vec<_>>().join(", ");
    if names.len() > max {
        out.push_str(", et al.");
    }
    out
}

// ------------------------------------------------------------------ dates

pub fn ymd(d: &DateTime<Utc>) -> String {
    d.format("%Y-%m-%d").to_string()
}

pub fn date_from_parts(y: i32, m: u32, d: u32) -> Option<String> {
    NaiveDate::from_ymd_opt(y, m.max(1), d.max(1)).map(|d| d.format("%Y-%m-%d").to_string())
}

pub fn date_from_unix(ts: i64) -> Option<String> {
    DateTime::<Utc>::from_timestamp(ts, 0).map(|d| ymd(&d))
}

/// Parses common date formats (RFC 3339, RFC 2822, YYYY-MM-DD, YYYY/MM/DD, YYYY-MM, YYYY)
/// into "YYYY-MM-DD".
pub fn parse_date(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(ymd(&d.with_timezone(&Utc)));
    }
    if let Ok(d) = DateTime::parse_from_rfc2822(s) {
        return Some(ymd(&d.with_timezone(&Utc)));
    }
    let head: String = s.chars().take(10).collect();
    for fmt in ["%Y-%m-%d", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(&head, fmt) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    let parts: Vec<&str> = s.split(['-', '/']).collect();
    let year = parts.first().filter(|p| p.len() == 4).and_then(|p| p.parse::<i32>().ok())?;
    let month = parts.get(1).and_then(|p| p.parse::<u32>().ok()).unwrap_or(1);
    date_from_parts(year, month, 1)
}

pub fn is_on_or_after(published: Option<&str>, since: NaiveDate) -> bool {
    match published.and_then(|p| NaiveDate::parse_from_str(p, "%Y-%m-%d").ok()) {
        Some(d) => d >= since,
        None => true,
    }
}

// ------------------------------------------------------------------ ids

/// Normalizes a DOI or DOI URL to its lowercase bare form ("10.1234/abc").
pub fn normalize_doi(raw: &str) -> Option<String> {
    let s = raw.trim();
    let lower = s.to_ascii_lowercase();
    let start = lower.find("10.")?;
    let prefix = &lower[..start];
    let allowed_prefix = prefix.is_empty() || prefix.ends_with("doi.org/") || prefix == "doi:" || prefix == "doi: ";
    if !allowed_prefix {
        return None;
    }
    let doi = lower[start..].trim().trim_end_matches(['.', ',', ';']).to_string();
    (doi.contains('/') && doi.len() > 4).then_some(doi)
}

/// Strips the version suffix from an arXiv id ("2401.01234v2" -> "2401.01234").
pub fn strip_arxiv_version(id: &str) -> &str {
    let id = id.trim();
    if let Some(pos) = id.rfind('v') {
        let tail = &id[pos + 1..];
        if pos > 0 && !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
            return &id[..pos];
        }
    }
    id
}

/// The arXiv id in an arXiv abs/pdf URL.
pub fn arxiv_id_from_url(url: &str) -> Option<String> {
    let lower = url.to_ascii_lowercase();
    if !lower.contains("arxiv.org/") {
        return None;
    }
    let idx = ["/abs/", "/pdf/"].iter().find_map(|m| lower.find(m).map(|i| i + m.len()))?;
    let rest = url[idx..].split(['?', '#']).next()?.trim_end_matches('/').trim_end_matches(".pdf");
    let id = strip_arxiv_version(rest);
    (!id.is_empty()).then(|| id.to_string())
}

/// The stable id of a paper with a DOI. arXiv DOIs (10.48550/arxiv.X) map to "arxiv:X"
/// so they dedupe with items from the arXiv source.
pub fn doi_external_id(doi: &str) -> String {
    match doi.strip_prefix("10.48550/arxiv.") {
        Some(arxiv) => format!("arxiv:{}", strip_arxiv_version(arxiv)),
        None => format!("doi:{doi}"),
    }
}

/// A shared id for well-known paper URLs (doi.org, arXiv), so feeds dedupe with APIs.
pub fn known_id_from_url(url: &str) -> Option<String> {
    if let Some(id) = arxiv_id_from_url(url) {
        return Some(format!("arxiv:{id}"));
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("doi.org/10.") {
        return normalize_doi(url).map(|d| doi_external_id(&d));
    }
    None
}

// ------------------------------------------------------------------ params

pub fn p_str(params: &Value, key: &str) -> String {
    match params.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn p_bool(params: &Value, key: &str, default: bool) -> bool {
    match params.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "on"),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|n| n != 0.0),
        _ => default,
    }
}

pub fn p_u32(params: &Value, key: &str, default: u32) -> u32 {
    match params.get(key) {
        Some(Value::Number(n)) => n.as_f64().map(|f| f.clamp(0.0, u32::MAX as f64) as u32).unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(default),
        _ => default,
    }
}

/// A list param: a JSON array of strings, or one string split by lines or commas.
pub fn p_list(params: &Value, key: &str) -> Vec<String> {
    let raw: Vec<String> = match params.get(key) {
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        Some(Value::String(s)) => s.split(['\n', ',']).map(str::to_string).collect(),
        _ => vec![],
    };
    dedupe_strings(raw)
}

fn dedupe_strings(raw: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    raw.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && seen.insert(s.to_lowercase())).collect()
}

// ------------------------------------------------------------------ keywords

/// The topic keywords, trimmed, unquoted and deduplicated.
pub fn keywords(ctx: &FetchCtx) -> Vec<String> {
    dedupe_strings(ctx.keywords.iter().map(|k| k.trim().trim_matches('"').to_string()).collect())
}

/// `"a" OR "b"` (each keyword quoted as a phrase).
pub fn quoted_or(keywords: &[String]) -> String {
    keywords.iter().map(|k| format!("\"{}\"", k.replace('"', ""))).collect::<Vec<_>>().join(" OR ")
}

/// The source's own query param if set, else a query built from the topic keywords.
pub fn query_or_keywords(
    params: &Value,
    key: &str,
    ctx: &FetchCtx,
    build: impl Fn(&[String]) -> String,
) -> Result<String> {
    let own = p_str(params, key);
    if !own.is_empty() {
        return Ok(own);
    }
    let kws = keywords(ctx);
    if kws.is_empty() {
        bail!("no search terms: add keywords to the topic or set a query for this source");
    }
    Ok(build(&kws))
}

/// Case-insensitive: does `text` contain any of the keywords?
pub fn matches_any(text: &str, keywords: &[String]) -> bool {
    let text = text.to_lowercase();
    keywords.iter().any(|k| text.contains(&k.to_lowercase()))
}

// ------------------------------------------------------------------ results

/// Drops invalid and old items, dedupes by id, sorts newest first and caps the count.
pub fn finalize(kind: &str, items: Vec<NewItem>, since: NaiveDate, max: u32) -> Vec<NewItem> {
    let mut seen = HashSet::new();
    let mut out: Vec<NewItem> = items
        .into_iter()
        .filter(|i| !i.title.is_empty() && !i.external_id.is_empty())
        .filter(|i| is_on_or_after(i.published.as_deref(), since))
        .filter(|i| seen.insert(i.external_id.clone()))
        .map(|mut i| {
            if i.source_kind.is_empty() {
                i.source_kind = kind.to_string();
            }
            i
        })
        .collect();
    out.sort_by(|a, b| match (&a.published, &b.published) {
        (Some(x), Some(y)) => y.cmp(x),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    out.truncate(max.max(1) as usize);
    out
}

// ------------------------------------------------------------------ form fields

pub fn field(key: &str, label: &str, kind: FieldKind) -> FieldSpec {
    FieldSpec { key: key.into(), label: label.into(), kind, ..Default::default() }
}

pub trait FieldExt: Sized {
    fn help(self, help: &str) -> Self;
    fn placeholder(self, placeholder: &str) -> Self;
    fn default_value(self, value: Value) -> Self;
    fn required(self) -> Self;
    fn options(self, options: &[(&str, &str)]) -> Self;
}

impl FieldExt for FieldSpec {
    fn help(mut self, help: &str) -> Self {
        self.help = help.into();
        self
    }
    fn placeholder(mut self, placeholder: &str) -> Self {
        self.placeholder = placeholder.into();
        self
    }
    fn default_value(mut self, value: Value) -> Self {
        self.default = value;
        self
    }
    fn required(mut self) -> Self {
        self.required = true;
        self
    }
    fn options(mut self, options: &[(&str, &str)]) -> Self {
        self.options = options
            .iter()
            .map(|(value, label)| SelectOption { value: (*value).into(), label: (*label).into() })
            .collect();
        self
    }
}

/// The common "query override" field.
pub fn query_field(placeholder: &str, help: &str) -> FieldSpec {
    field("query", "Search query (optional)", FieldKind::Text).placeholder(placeholder).help(help)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn cleans_html() {
        assert_eq!(clean_text("<p>Hello&nbsp;<b>wor</b>ld</p>\n\n<p>Next &amp; more</p>"), "Hello world Next & more");
        assert_eq!(clean_text("a < b and c > d"), "a < b and c > d");
        assert_eq!(clean_text("<script>x()</script>Text"), "Text");
        assert_eq!(
            clean_text("<jats:title>Abstract</jats:title><jats:p>Body <jats:italic>x</jats:italic>.</jats:p>"),
            "Abstract Body x."
        );
    }

    #[test]
    fn parses_dates() {
        assert_eq!(parse_date("2024-03-05T10:00:00Z").as_deref(), Some("2024-03-05"));
        assert_eq!(parse_date("Tue, 05 Mar 2024 10:00:00 GMT").as_deref(), Some("2024-03-05"));
        assert_eq!(parse_date("2024/03/05").as_deref(), Some("2024-03-05"));
        assert_eq!(parse_date("2024-03").as_deref(), Some("2024-03-01"));
        assert_eq!(parse_date("2024").as_deref(), Some("2024-01-01"));
        assert_eq!(parse_date("garbage"), None);
    }

    #[test]
    fn normalizes_ids() {
        assert_eq!(normalize_doi("https://doi.org/10.1145/ABC.123").as_deref(), Some("10.1145/abc.123"));
        assert_eq!(normalize_doi("doi:10.1/x").as_deref(), Some("10.1/x"));
        assert_eq!(normalize_doi("not a doi"), None);
        assert_eq!(doi_external_id("10.48550/arxiv.2401.01234"), "arxiv:2401.01234");
        assert_eq!(strip_arxiv_version("2401.01234v12"), "2401.01234");
        assert_eq!(strip_arxiv_version("hep-th/9901001v1"), "hep-th/9901001");
        assert_eq!(arxiv_id_from_url("https://arxiv.org/pdf/2401.01234v2.pdf").as_deref(), Some("2401.01234"));
        assert_eq!(known_id_from_url("https://doi.org/10.1000/XYZ").as_deref(), Some("doi:10.1000/xyz"));
    }

    #[test]
    fn reads_params() {
        let p = json!({"a": "x\n y ,x", "b": ["1", " ", "2"], "n": "7", "t": "true"});
        assert_eq!(p_list(&p, "a"), vec!["x", "y"]);
        assert_eq!(p_list(&p, "b"), vec!["1", "2"]);
        assert_eq!(p_u32(&p, "n", 0), 7);
        assert!(p_bool(&p, "t", false));
        assert!(p_bool(&p, "missing", true));
    }

    #[test]
    fn finalizes() {
        let since = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
        let mk = |id: &str, d: Option<&str>| NewItem {
            external_id: id.into(),
            title: "t".into(),
            published: d.map(str::to_string),
            ..Default::default()
        };
        let items = vec![
            mk("a", Some("2024-01-02")),
            mk("b", Some("2023-12-31")),
            mk("a", None),
            mk("c", None),
            mk("d", Some("2024-02-01")),
        ];
        let out = finalize("x", items, since, 10);
        let ids: Vec<_> = out.iter().map(|i| i.external_id.as_str()).collect();
        assert_eq!(ids, vec!["d", "a", "c"]);
        assert!(out.iter().all(|i| i.source_kind == "x"));
    }

    #[test]
    fn truncates_on_char_boundary() {
        assert_eq!(truncate_chars("héllo", 2), "hé…");
        assert_eq!(truncate_chars("hi", 5), "hi");
    }
}

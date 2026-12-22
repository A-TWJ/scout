//! Shared helpers for sources: HTTP, text cleanup, dates, ids, params and form fields.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, NaiveDate, Utc};
use once_cell::sync::Lazy;
use regex::Regex;
use reqwest::header::{ETAG, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED, USER_AGENT};
use reqwest::RequestBuilder;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::FetchCtx;
use crate::models::{ApiKeyInfo, FieldKind, FieldSpec, NewItem, SelectOption};

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
/// Responses larger than this are rejected (feeds and API pages are far smaller).
const MAX_BODY_BYTES: usize = 25 * 1024 * 1024;
const MAX_ABSTRACT_CHARS: usize = 6000;

// ------------------------------------------------------------------ HTTP

pub fn user_agent(contact: Option<&str>) -> String {
    let contact = contact.map(|c| format!("; mailto:{c}")).unwrap_or_default();
    format!("Scout/{} (+https://github.com/A-TWJ/scout{contact})", env!("CARGO_PKG_VERSION"))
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

/// Sends `req` and returns the successful response, retrying rate-limited (429) and
/// temporarily unavailable (503) answers with backoff. `what` names the source in errors.
async fn send_checked(what: &str, req: RequestBuilder) -> Result<reqwest::Response> {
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
    if !status.is_success() && status != reqwest::StatusCode::NOT_MODIFIED {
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
    Ok(resp)
}

/// Sends `req` and returns the response body. `what` names the source in errors.
/// Rate-limited and temporarily unavailable responses are retried with backoff.
pub async fn send_bytes(what: &str, req: RequestBuilder) -> Result<Vec<u8>> {
    let resp = send_checked(what, req).await?;
    read_capped(resp, MAX_BODY_BYTES).await.map_err(|e| anyhow!("{what}: {e}"))
}

/// Like [`send_bytes`], but also returns the response headers (for services that send
/// pacing hints such as `Backoff` with successful answers).
pub async fn send_with_headers(what: &str, req: RequestBuilder) -> Result<(reqwest::header::HeaderMap, Vec<u8>)> {
    let resp = send_checked(what, req).await?;
    let headers = resp.headers().clone();
    let body = read_capped(resp, MAX_BODY_BYTES).await.map_err(|e| anyhow!("{what}: {e}"))?;
    Ok((headers, body))
}

/// A body kept with the validators the server sent for it.
struct Cached {
    etag: Option<String>,
    last_modified: Option<String>,
    body: Arc<Vec<u8>>,
}

/// Feed bodies by URL, so unchanged feeds are not downloaded again.
static CONDITIONAL_CACHE: Lazy<Mutex<HashMap<String, Cached>>> = Lazy::new(|| Mutex::new(HashMap::new()));
/// Bodies larger than this are not kept.
const CACHE_MAX_BODY: usize = 4 * 1024 * 1024;
/// Most feeds remembered; the cache is cleared when it grows past this.
const CACHE_MAX_ENTRIES: usize = 300;

/// Like [`send_bytes`] for a plain GET of `url`, but asks the server whether the content
/// changed since the last fetch (If-None-Match / If-Modified-Since). When it has not, the
/// server answers 304 without a body and the previously downloaded body is returned.
pub async fn send_if_changed(what: &str, ctx: &FetchCtx, url: &str) -> Result<Arc<Vec<u8>>> {
    let mut req = get(ctx, url);
    let known = {
        let cache = CONDITIONAL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        cache.get(url).map(|c| (c.etag.clone(), c.last_modified.clone(), c.body.clone()))
    };
    if let Some((etag, modified, _)) = &known {
        if let Some(v) = etag {
            req = req.header(IF_NONE_MATCH, v);
        }
        if let Some(v) = modified {
            req = req.header(IF_MODIFIED_SINCE, v);
        }
    }
    let resp = send_checked(what, req).await?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return match known {
            Some((_, _, body)) => Ok(body),
            None => bail!("{what}: HTTP 304 for a request that was not conditional"),
        };
    }
    let header = |name| resp.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
    let (etag, last_modified) = (header(ETAG), header(LAST_MODIFIED));
    let body = Arc::new(read_capped(resp, MAX_BODY_BYTES).await.map_err(|e| anyhow!("{what}: {e}"))?);
    let mut cache = CONDITIONAL_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if (etag.is_some() || last_modified.is_some()) && body.len() <= CACHE_MAX_BODY {
        if cache.len() >= CACHE_MAX_ENTRIES && !cache.contains_key(url) {
            cache.clear();
        }
        cache.insert(url.to_string(), Cached { etag, last_modified, body: body.clone() });
    } else {
        cache.remove(url);
    }
    Ok(body)
}

/// Runs requests to one service one at a time, with at least `gap` between the end of
/// one and the start of the next. Shared by every topic, so parallel work stays polite.
pub struct Pacer {
    gap: Duration,
    last: tokio::sync::Mutex<Option<Instant>>,
}

impl Pacer {
    pub const fn new(gap: Duration) -> Self {
        Self { gap, last: tokio::sync::Mutex::const_new(None) }
    }

    pub async fn run<F: Future>(&self, work: F) -> F::Output {
        let mut last = self.last.lock().await;
        if let Some(t) = *last {
            let elapsed = t.elapsed();
            if elapsed < self.gap {
                tokio::time::sleep(self.gap - elapsed).await;
            }
        }
        let out = work.await;
        *last = Some(Instant::now());
        out
    }
}

/// The API key the user stored for this source kind, if any.
pub fn api_key<'a>(ctx: &'a FetchCtx, kind: &str) -> Option<&'a str> {
    ctx.api_keys.get(kind).map(|k| k.trim()).filter(|k| !k.is_empty())
}

/// Describes the optional API key a source accepts.
pub fn key_info(help: &str, url: &str) -> Option<ApiKeyInfo> {
    Some(ApiKeyInfo { help: help.into(), url: url.into() })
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

/// The PDF of a paper whose page is at `url`, on sites where the two addresses go together
/// (arXiv, IACR ePrint, bioRxiv and medRxiv, OpenReview, the ACL Anthology). For items stored
/// without a PDF link.
pub fn pdf_url_for(url: &str) -> Option<String> {
    let url = url.trim().split('#').next().unwrap_or_default();
    if let Some(id) = arxiv_id_from_url(url) {
        return Some(format!("https://arxiv.org/pdf/{id}"));
    }
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"))?;
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let (host, path) = rest.split_once('/')?;
    let path = path.trim_end_matches('/');
    let all = |s: &str, ok: fn(char) -> bool| !s.is_empty() && s.chars().all(ok);
    match host {
        "eprint.iacr.org" => {
            let (year, number) = path.split_once('/')?;
            (year.len() == 4 && all(year, |c| c.is_ascii_digit()) && all(number, |c| c.is_ascii_digit()))
                .then(|| format!("https://eprint.iacr.org/{year}/{number}.pdf"))
        }
        "biorxiv.org" | "medrxiv.org" => {
            let doi = path.strip_prefix("content/")?.split('?').next()?;
            let doi = doi.trim_end_matches(".full").trim_end_matches(".abstract");
            // "10.1101/<digits and dots>", with the version the page shows.
            let id = strip_arxiv_version(doi.strip_prefix("10.1101/")?);
            all(id, |c| c.is_ascii_digit() || c == '.').then(|| format!("https://www.{host}/content/{doi}.full.pdf"))
        }
        "openreview.net" => {
            let id = url.split_once("forum?id=")?.1.split('&').next()?;
            all(id, |c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                .then(|| format!("https://openreview.net/pdf?id={id}"))
        }
        "aclanthology.org" => {
            // Older ids are upper case ("P19-1001"), and the site wants them so.
            let id = &url[url.len() - url.to_ascii_lowercase().rsplit_once("aclanthology.org/")?.1.len()..];
            let id = id.split('?').next()?.trim_end_matches('/');
            (all(id, |c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
                && id.contains(|c: char| c.is_ascii_digit())
                && !id.to_ascii_lowercase().ends_with(".pdf"))
            .then(|| format!("https://aclanthology.org/{id}.pdf"))
        }
        _ => None,
    }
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

    fn test_ctx() -> FetchCtx {
        FetchCtx {
            http: reqwest::Client::new(),
            since: NaiveDate::from_ymd_opt(2024, 1, 1).expect("valid date"),
            max_results: 10,
            keywords: vec![],
            contact_email: None,
            api_keys: HashMap::from([
                ("github".to_string(), " tok ".to_string()),
                ("pubmed".to_string(), " ".to_string()),
            ]),
            log: Arc::new(|_| {}),
        }
    }

    #[test]
    fn api_keys_are_trimmed_and_blank_ones_ignored() {
        let ctx = test_ctx();
        assert_eq!(api_key(&ctx, "github"), Some("tok"));
        assert_eq!(api_key(&ctx, "pubmed"), None);
        assert_eq!(api_key(&ctx, "openalex"), None);
    }

    #[tokio::test]
    async fn pacer_runs_one_at_a_time_with_a_gap() {
        static PACER: Pacer = Pacer::new(Duration::from_millis(150));
        let start = Instant::now();
        let running = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let task = |r: Arc<std::sync::atomic::AtomicUsize>| async move {
            use std::sync::atomic::Ordering::SeqCst;
            assert_eq!(r.fetch_add(1, SeqCst), 0, "two calls overlapped");
            tokio::time::sleep(Duration::from_millis(20)).await;
            r.fetch_sub(1, SeqCst);
        };
        tokio::join!(
            PACER.run(task(running.clone())),
            PACER.run(task(running.clone())),
            PACER.run(task(running.clone()))
        );
        assert!(start.elapsed() >= Duration::from_millis(300 + 60), "{:?}", start.elapsed());
    }

    /// Serves one canned response per connection and records each request.
    async fn serve(responses: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}/feed.xml", listener.local_addr().expect("addr"));
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        tokio::spawn(async move {
            for resp in responses {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.expect("read");
                log.lock().expect("lock").push(String::from_utf8_lossy(&buf[..n]).to_lowercase());
                sock.write_all(resp.as_bytes()).await.expect("write");
                sock.shutdown().await.ok();
            }
        });
        (url, seen)
    }

    #[tokio::test]
    async fn unchanged_feeds_are_not_downloaded_again() {
        let (url, seen) = serve(vec![
            "HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
            "HTTP/1.1 304 Not Modified\r\nETag: \"v1\"\r\nConnection: close\r\n\r\n",
        ])
        .await;
        let ctx = test_ctx();
        assert_eq!(send_if_changed("test", &ctx, &url).await.expect("first").as_slice(), b"hello");
        assert_eq!(send_if_changed("test", &ctx, &url).await.expect("second").as_slice(), b"hello");
        let seen = seen.lock().expect("lock");
        assert!(!seen[0].contains("if-none-match"));
        assert!(seen[1].contains("if-none-match: \"v1\""), "{}", seen[1]);
    }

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
    #[test]
    fn finds_the_pdf_of_a_page() {
        let pdf = |u: &str| pdf_url_for(u);
        assert_eq!(pdf("https://arxiv.org/abs/2401.01234v2").as_deref(), Some("https://arxiv.org/pdf/2401.01234"));
        assert_eq!(pdf("https://eprint.iacr.org/2024/1234").as_deref(), Some("https://eprint.iacr.org/2024/1234.pdf"));
        assert_eq!(pdf("https://eprint.iacr.org/2024/1234.pdf"), None);
        assert_eq!(
            pdf("https://www.biorxiv.org/content/10.1101/2023.01.01.523456v2").as_deref(),
            Some("https://www.biorxiv.org/content/10.1101/2023.01.01.523456v2.full.pdf")
        );
        assert_eq!(
            pdf("https://openreview.net/forum?id=AbC_d-1&noteId=x").as_deref(),
            Some("https://openreview.net/pdf?id=AbC_d-1")
        );
        assert_eq!(
            pdf("https://aclanthology.org/2023.acl-long.1/").as_deref(),
            Some("https://aclanthology.org/2023.acl-long.1.pdf")
        );
        assert_eq!(pdf("https://aclanthology.org/P19-1001/").as_deref(), Some("https://aclanthology.org/P19-1001.pdf"));
        assert_eq!(pdf("https://www.biorxiv.org/content/10.1101/2023.01.01.523456v2.supplementary-material"), None);
        assert_eq!(pdf("https://aclanthology.org/events/acl-2023/"), None);
        assert_eq!(pdf("https://example.org/paper"), None);
    }
}

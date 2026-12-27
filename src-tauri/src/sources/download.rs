//! Document (PDF) downloads.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use tokio::io::AsyncWriteExt;

use super::util;
use crate::events::LogFn;

/// Larger documents are not downloaded or read.
pub const MAX_DOC_BYTES: usize = 60 * 1024 * 1024;
/// Files at least this large are considered complete and reused.
const REUSE_MIN_BYTES: u64 = 1024;
const SNIFF_BYTES: usize = 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// arXiv documents are fetched one at a time, a few seconds apart, as arXiv asks of automated clients.
static ARXIV_PACER: util::Pacer = util::Pacer::new(Duration::from_secs(3));

fn is_arxiv(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h == "arxiv.org" || h.ends_with(".arxiv.org")))
        .unwrap_or(false)
}

/// The site answers only a web browser: it runs a check that a plain request cannot pass, or
/// refuses the request outright. Scout's window can then fetch the file the way a browser does.
#[derive(Debug)]
pub struct NeedsBrowser {
    pub url: String,
}

impl std::fmt::Display for NeedsBrowser {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let host = url::Url::parse(&self.url).ok().and_then(|u| u.host_str().map(str::to_string));
        let site = host.unwrap_or_else(|| self.url.clone());
        write!(f, "{site} gives its PDF only to a web browser: Open document gets it through one")
    }
}

impl std::error::Error for NeedsBrowser {}

/// Where an item's downloaded PDF is kept.
pub fn document_path(dest_dir: &Path, file_stem: &str) -> PathBuf {
    dest_dir.join(format!("{}.pdf", sanitize_stem(file_stem)))
}

/// A safe file name stem: ASCII letters, digits, '.', '-' and '_', at most 150 chars.
pub fn sanitize_stem(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    for c in stem.chars() {
        let keep = c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        let c = if keep { c } else { '_' };
        if !(c == '_' && out.ends_with('_')) {
            out.push(c);
        }
    }
    let out: String = out.trim_matches(['.', '_', ' ']).chars().take(150).collect();
    let out = out.trim_end_matches('.').to_string();
    if out.is_empty() {
        "document".into()
    } else {
        out
    }
}

/// True when the first bytes of a body are a PDF header (allowing a little leading junk).
pub fn looks_like_pdf(head: &[u8]) -> bool {
    let window = &head[..head.len().min(SNIFF_BYTES)];
    match window.windows(4).position(|w| w == b"%PDF") {
        Some(pos) => !window[..pos].contains(&b'<'),
        None => false,
    }
}

pub async fn download_document(
    http: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
    file_stem: &str,
    log: &LogFn,
) -> Result<Option<PathBuf>> {
    let url = url.trim();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        bail!("Not a downloadable URL: {url}");
    }
    let stem = sanitize_stem(file_stem);
    tokio::fs::create_dir_all(dest_dir)
        .await
        .with_context(|| format!("Could not create the download folder {}", dest_dir.display()))?;
    let path = document_path(dest_dir, file_stem);
    if let Ok(meta) = tokio::fs::metadata(&path).await {
        if meta.is_file() && meta.len() > REUSE_MIN_BYTES {
            return Ok(Some(path));
        }
    }
    if is_arxiv(url) {
        ARXIV_PACER.run(download_new(http, url, dest_dir, &stem, path, log)).await
    } else {
        download_new(http, url, dest_dir, &stem, path, log).await
    }
}

async fn download_new(
    http: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
    stem: &str,
    path: PathBuf,
    log: &LogFn,
) -> Result<Option<PathBuf>> {
    let mut resp = util::get_with(http, url, None)
        .timeout(DOWNLOAD_TIMEOUT)
        .header(ACCEPT, "application/pdf,*/*;q=0.8")
        .send()
        .await
        .map_err(|e| {
            anyhow!("Download failed for {url}: {}", if e.is_timeout() { "timed out".into() } else { e.to_string() })
        })?;
    let status = resp.status();
    if !status.is_success() {
        // The site only serves the file to a browser that passes its check (e.g. IACR ePrint),
        // or turns away what is not one.
        let check = resp.headers().get("cf-mitigated").is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"challenge"));
        if check || status == reqwest::StatusCode::FORBIDDEN {
            return Err(NeedsBrowser { url: url.to_string() }.into());
        }
        bail!("Download failed for {url}: HTTP {}", status.as_u16());
    }
    if resp.content_length().is_some_and(|len| len as usize > MAX_DOC_BYTES) {
        log(format!("Document larger than {} MB, skipped: {url}", MAX_DOC_BYTES / (1024 * 1024)));
        return Ok(None);
    }
    let content_type =
        resp.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
    if content_type.contains("text/html") {
        log(format!("Not a PDF (probably a landing page): {url}"));
        return Ok(None);
    }

    let mut head = Vec::new();
    while head.len() < SNIFF_BYTES {
        match resp.chunk().await.map_err(|e| anyhow!("Download failed for {url}: {e}"))? {
            Some(chunk) => head.extend_from_slice(&chunk),
            None => break,
        }
    }
    if !looks_like_pdf(&head) {
        log(format!("Not a PDF (probably a landing page): {url}"));
        return Ok(None);
    }

    let tmp = dest_dir.join(format!("{stem}.{}.part", uuid::Uuid::new_v4().simple()));
    match write_body(resp, head, &tmp).await {
        Ok(Some(size)) => {
            if let Err(e) = tokio::fs::rename(&tmp, &path).await {
                let _ = tokio::fs::remove_file(&tmp).await;
                return Err(anyhow!("Could not save {}: {e}", path.display()));
            }
            log(format!("Downloaded {} ({} KB)", path.file_name().unwrap_or_default().to_string_lossy(), size / 1024));
            Ok(Some(path))
        }
        Ok(None) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            log(format!("Document larger than {} MB, skipped: {url}", MAX_DOC_BYTES / (1024 * 1024)));
            Ok(None)
        }
        Err(e) => {
            let _ = tokio::fs::remove_file(&tmp).await;
            Err(e.context(format!("Download failed for {url}")))
        }
    }
}

/// Streams the body to `tmp`. Returns the size, or None when the size cap was exceeded.
async fn write_body(mut resp: reqwest::Response, head: Vec<u8>, tmp: &Path) -> Result<Option<usize>> {
    let mut file = tokio::fs::File::create(tmp).await.with_context(|| format!("could not create {}", tmp.display()))?;
    let mut size = head.len();
    file.write_all(&head).await?;
    while let Some(chunk) = resp.chunk().await? {
        size += chunk.len();
        if size > MAX_DOC_BYTES {
            return Ok(None);
        }
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    file.sync_all().await?;
    Ok(Some(size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_stems() {
        assert_eq!(sanitize_stem("arxiv:2401.01234"), "arxiv_2401.01234");
        assert_eq!(sanitize_stem("doi:10.1145/3600/x y"), "doi_10.1145_3600_x_y");
        assert_eq!(sanitize_stem("../../etc/passwd"), "etc_passwd");
        assert_eq!(sanitize_stem("***"), "document");
        assert_eq!(sanitize_stem(&"a".repeat(300)).len(), 150);
    }

    #[test]
    fn a_site_that_wants_a_browser_is_named() {
        let e = anyhow::Error::from(NeedsBrowser { url: "https://papers.example.org/2024/17.pdf".into() });
        assert!(e.downcast_ref::<NeedsBrowser>().is_some());
        assert_eq!(
            e.to_string(),
            "papers.example.org gives its PDF only to a web browser: Open document gets it through one"
        );
        assert_eq!(document_path(Path::new("docs"), "doi:10.1/x y"), Path::new("docs").join("doi_10.1_x_y.pdf"));
    }

    #[test]
    fn sniffs_pdf() {
        assert!(looks_like_pdf(b"%PDF-1.7\n..."));
        assert!(looks_like_pdf(b"\xEF\xBB\xBF\n%PDF-1.4"));
        assert!(!looks_like_pdf(b"<!DOCTYPE html><html>%PDF</html>"));
        assert!(!looks_like_pdf(b""));
    }
}

//! Reading downloaded documents: raw PDF bytes for native providers, text otherwise.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;

use once_cell::sync::Lazy;
use regex::Regex;

/// Anthropic accepts up to 32 MB per request; keep headroom for base64 and the prompt.
pub const MAX_NATIVE_PDF_BYTES: u64 = 30 * 1024 * 1024;
/// Cloud models have large contexts: ~40k tokens of text.
pub const TEXT_LIMIT_CLOUD: usize = 160_000;
/// Local models often run with 8-32k token contexts.
pub const TEXT_LIMIT_LOCAL: usize = 24_000;
/// Refuse to parse absurdly large files.
const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;

pub enum Document {
    Pdf(Vec<u8>),
    /// A non-PDF document (HTML or plain text), already reduced to text.
    Text(String),
}

/// Load a downloaded document. Returns None when it is missing, empty or unreadable.
pub async fn load(path: &Path) -> Option<Document> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = tokio::fs::read(path).await.ok()?;
    if is_pdf(&bytes) {
        return Some(Document::Pdf(bytes));
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = if looks_like_html(&text) { html_to_text(&text) } else { text.into_owned() };
    let text = tidy(&text);
    (text.chars().count() > 200).then_some(Document::Text(text))
}

pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.len() > 4 && bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// Extract text from PDF bytes off the async runtime. `pdf-extract` can panic on
/// malformed files, so the panic is caught and treated as "no text".
pub async fn extract_text(bytes: Vec<u8>) -> Option<String> {
    let result = tokio::task::spawn_blocking(move || {
        catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem(&bytes)))
    })
    .await;
    match result {
        Ok(Ok(Ok(text))) => {
            let t = tidy(&text);
            (t.chars().count() > 200).then_some(t)
        }
        _ => None,
    }
}

/// The text of each page of a PDF, in order, read like [`extract_text`]. None when the file
/// has no text to speak of (a scan) or cannot be read.
pub async fn extract_pages(bytes: Vec<u8>) -> Option<Vec<String>> {
    let result = tokio::task::spawn_blocking(move || {
        catch_unwind(AssertUnwindSafe(|| pdf_extract::extract_text_from_mem_by_pages(&bytes)))
    })
    .await;
    match result {
        Ok(Ok(Ok(pages))) => {
            let pages: Vec<String> = pages.iter().map(|p| tidy(p)).collect();
            (pages.iter().map(|p| p.chars().count()).sum::<usize>() > 200).then_some(pages)
        }
        _ => None,
    }
}

/// The pages as a model reads them: each inside `<page n="…">`, so an answer can say where it
/// comes from. Whole pages up to about `max` characters, then a line saying where it stops.
pub fn paged(pages: &[String], max: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for (i, page) in pages.iter().enumerate() {
        let len = page.chars().count();
        if i > 0 && used + len > max {
            out.push_str(&format!("\n[… document truncated after page {i} of {} …]", pages.len()));
            return out;
        }
        if i > 0 {
            out.push('\n');
        }
        // One page longer than everything allowed (rare) is cut like any long text.
        let body = if len > max { truncate(page, max) } else { page.clone() };
        out.push_str(&format!("<page n=\"{}\">\n{body}\n</page>", i + 1));
        used += len;
    }
    out
}

/// Cut text to `max` chars at a paragraph or line boundary when possible.
pub fn truncate(text: &str, max: usize) -> String {
    let Some((cut, _)) = text.char_indices().nth(max) else { return text.to_string() };
    let head = &text[..cut];
    let boundary = head.rfind("\n\n").or_else(|| head.rfind('\n')).filter(|&i| i > cut * 3 / 4).unwrap_or(cut);
    format!("{}\n\n[… document truncated …]", head[..boundary].trim_end())
}

static TAGS: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?is)<(script|style|noscript|svg)[^>]*>.*?</(script|style|noscript|svg)>|<[^>]+>").unwrap()
});
static BLOCK_END: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)</(p|div|h[1-6]|li|tr|section|article|br)>|<br\s*/?>").unwrap());

fn looks_like_html(s: &str) -> bool {
    let head: String = s.chars().take(2000).collect::<String>().to_lowercase();
    head.contains("<html") || head.contains("<!doctype html") || head.contains("<body")
}

fn html_to_text(html: &str) -> String {
    let with_breaks = BLOCK_END.replace_all(html, "\n");
    let stripped = TAGS.replace_all(&with_breaks, " ");
    html_escape::decode_html_entities(&stripped).into_owned()
}

/// Normalize whitespace: trim lines, collapse runs of spaces and blank lines.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(&line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pdf() {
        assert!(is_pdf(b"%PDF-1.7\n..."));
        assert!(!is_pdf(b"<html>"));
    }

    #[test]
    fn html_becomes_text() {
        let t = tidy(&html_to_text("<html><style>x{}</style><p>Hello&amp;bye</p><p>Two   words</p></html>"));
        assert_eq!(t, "Hello&bye\nTwo words");
    }

    #[test]
    fn truncation_prefers_boundaries() {
        let text = format!("{}\n\n{}", "a".repeat(90), "b".repeat(50));
        let t = truncate(&text, 100);
        assert!(t.starts_with(&"a".repeat(90)));
        assert!(!t.contains('b'));
        assert!(t.ends_with("truncated …]"));
        assert_eq!(truncate("short", 100), "short");
    }

    #[test]
    fn pages_are_marked_and_whole() {
        let pages = vec!["One.".to_string(), "x".repeat(50), "Three.".to_string()];
        let all = paged(&pages, 1000);
        assert!(all.starts_with("<page n=\"1\">\nOne.\n</page>\n<page n=\"2\">"));
        assert!(all.ends_with("<page n=\"3\">\nThree.\n</page>"));
        let cut = paged(&pages, 30);
        assert!(cut.contains("<page n=\"1\">") && !cut.contains("<page n=\"2\">"));
        assert!(cut.ends_with("[… document truncated after page 1 of 3 …]"));
    }

    #[tokio::test]
    async fn garbage_pdf_does_not_panic() {
        assert!(extract_text(b"%PDF-1.4 garbage".to_vec()).await.is_none());
    }
}

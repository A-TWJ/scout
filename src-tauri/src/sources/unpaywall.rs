//! Unpaywall (unpaywall.org): where a paper with a DOI can be read for free.

use anyhow::Result;
use serde::Deserialize;

use super::util;

const API: &str = "https://api.unpaywall.org/v2";
/// Links worth trying for one paper.
const MAX_LINKS: usize = 3;

#[derive(Deserialize, Default)]
#[serde(default)]
struct Work {
    best_oa_location: Option<Location>,
    oa_locations: Vec<Location>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Location {
    url_for_pdf: Option<String>,
}

/// Direct links to open-access PDFs of the paper, the best one first. Empty when Unpaywall
/// knows no free copy or does not know the DOI. `email` is required by the service.
pub async fn pdf_links(http: &reqwest::Client, doi: &str, email: &str) -> Result<Vec<String>> {
    let url = format!("{API}/{}", urlencoding::encode(doi).replace("%2F", "/"));
    let resp = util::get_with(http, &url, Some(email)).query(&[("email", email)]).send().await?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(vec![]);
    }
    let body = resp.error_for_status()?.bytes().await?;
    parse(&body)
}

fn parse(body: &[u8]) -> Result<Vec<String>> {
    let work: Work = util::parse_json("Unpaywall", body)?;
    let mut links: Vec<String> = vec![];
    for loc in work.best_oa_location.into_iter().chain(work.oa_locations) {
        let Some(link) = loc.url_for_pdf.map(|u| u.trim().to_string()) else { continue };
        if (link.starts_with("https://") || link.starts_with("http://")) && !links.contains(&link) {
            links.push(link);
        }
    }
    links.truncate(MAX_LINKS);
    Ok(links)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_pdf_links_best_first() {
        let body = serde_json::json!({
            "doi": "10.1/x", "is_oa": true,
            "best_oa_location": {"url_for_pdf": "https://repo.example.org/a.pdf", "host_type": "repository"},
            "oa_locations": [
                {"url_for_pdf": "https://repo.example.org/a.pdf"},
                {"url_for_pdf": null, "url": "https://example.org/landing"},
                {"url_for_pdf": " https://other.example.org/b.pdf "},
                {"url_for_pdf": "ftp://old.example.org/c.pdf"},
                {"url_for_pdf": "https://third.example.org/d.pdf"},
                {"url_for_pdf": "https://fourth.example.org/e.pdf"}
            ]
        });
        let links = parse(body.to_string().as_bytes()).unwrap();
        assert_eq!(
            links,
            ["https://repo.example.org/a.pdf", "https://other.example.org/b.pdf", "https://third.example.org/d.pdf"]
        );
        let closed = serde_json::json!({"doi": "10.1/y", "is_oa": false, "best_oa_location": null, "oa_locations": []});
        assert!(parse(closed.to_string().as_bytes()).unwrap().is_empty());
    }
}

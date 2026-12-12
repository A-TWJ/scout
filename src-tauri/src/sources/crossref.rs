//! Crossref works search (api.crossref.org).

use anyhow::Result;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://api.crossref.org/works";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "crossref".into(),
        name: "Crossref".into(),
        description: "Metadata for 150M+ DOIs registered by publishers: journal articles, proceedings, \
                      books and reports. Abstracts are included when the publisher deposits them."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            util::query_field(
                "solid-state battery electrolyte",
                "Leave empty to search for the topic keywords. Crossref ranks by relevance to all words; results are then sorted by date.",
            ),
            field("workType", "Work type", FieldKind::Select)
                .help("Restrict results to one kind of work.")
                .default_value(json!(""))
                .options(&[
                    ("", "Any"),
                    ("journal-article", "Journal articles"),
                    ("proceedings-article", "Conference papers"),
                    ("posted-content", "Preprints"),
                    ("book-chapter", "Book chapters"),
                    ("report", "Reports"),
                ]),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    // Crossref's free-text query has no boolean operators: all keywords go in as one bag of words.
    let query = util::query_or_keywords(params, "query", ctx, |kws| kws.join(" "))?;
    let mut filter = format!("from-pub-date:{}", ctx.since.format("%Y-%m-%d"));
    let work_type = p_str(params, "workType");
    if !work_type.is_empty() {
        filter.push_str(&format!(",type:{work_type}"));
    }
    let mut q = vec![
        ("query", query),
        ("filter", filter),
        ("sort", "published".to_string()),
        ("order", "desc".to_string()),
        ("rows", ctx.max_results.clamp(1, 1000).to_string()),
    ];
    if let Some(mail) = util::contact(ctx) {
        q.push(("mailto", mail.to_string()));
    }
    let body = util::send_bytes("Crossref", util::get(ctx, API).query(&q)).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("Crossref: {} results", items.len()));
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Response {
    message: Message,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Message {
    items: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Work {
    #[serde(rename = "DOI")]
    doi: String,
    #[serde(rename = "URL")]
    url: Option<String>,
    title: Vec<String>,
    author: Vec<Author>,
    #[serde(rename = "abstract")]
    abstract_text: Option<String>,
    #[serde(rename = "container-title")]
    container_title: Vec<String>,
    publisher: Option<String>,
    published: Option<DateField>,
    #[serde(rename = "published-online")]
    published_online: Option<DateField>,
    #[serde(rename = "published-print")]
    published_print: Option<DateField>,
    issued: Option<DateField>,
    created: Option<DateField>,
    link: Vec<Link>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Author {
    given: Option<String>,
    family: Option<String>,
    name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DateField {
    #[serde(rename = "date-parts")]
    date_parts: Vec<Vec<Option<i64>>>,
}

impl DateField {
    fn to_ymd(&self) -> Option<String> {
        let parts = self.date_parts.first()?;
        let y = (*parts.first()?)?;
        let m = parts.get(1).copied().flatten().unwrap_or(1);
        let d = parts.get(2).copied().flatten().unwrap_or(1);
        util::date_from_parts(i32::try_from(y).ok()?, u32::try_from(m).ok()?, u32::try_from(d).ok()?)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Link {
    #[serde(rename = "URL")]
    url: String,
    #[serde(rename = "content-type")]
    content_type: String,
}

static JATS_TITLE_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?is)<jats:title\b[^>]*>.*?</jats:title\s*>").expect("valid regex"));

/// Strips JATS markup (and the redundant leading "Abstract" heading) from a Crossref abstract.
fn strip_jats(s: &str) -> String {
    let s = JATS_TITLE_RE.replace_all(s, " ");
    let text = clean_abstract(&s);
    match text.strip_prefix("Abstract ") {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let resp: Response = util::parse_json("Crossref", body)?;
    let items = resp
        .message
        .items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Work>(v).ok())
        .filter_map(|w| {
            let doi = normalize_doi(&w.doi)?;
            let title = clean_text(w.title.first().map(String::as_str).unwrap_or_default());
            if title.is_empty() {
                return None;
            }
            let authors = w.author.into_iter().filter_map(|a| {
                a.name.or_else(|| {
                    let full = format!("{} {}", a.given.unwrap_or_default(), a.family.unwrap_or_default());
                    let full = full.trim();
                    (!full.is_empty()).then(|| full.to_string())
                })
            });
            let published = [&w.published, &w.published_online, &w.published_print, &w.issued, &w.created]
                .into_iter()
                .find_map(|d| d.as_ref().and_then(DateField::to_ymd));
            let pdf_url = w
                .link
                .iter()
                .find(|l| l.content_type.eq_ignore_ascii_case("application/pdf") && !l.url.is_empty())
                .map(|l| l.url.clone());
            let venue = w.container_title.first().cloned().or(w.publisher).map(|v| clean_text(&v)).unwrap_or_default();
            Some(NewItem {
                external_id: util::doi_external_id(&doi),
                source_kind: "crossref".into(),
                source_label: "Crossref".into(),
                title,
                authors: join_authors(authors, 20),
                abstract_text: w.abstract_text.as_deref().map(strip_jats).unwrap_or_default(),
                venue,
                url: w.url.filter(|u| !u.is_empty()).unwrap_or_else(|| format!("https://doi.org/{doi}")),
                pdf_url,
                published,
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"status":"ok","message-type":"work-list","message":{"total-results":2,"items":[
      {"DOI":"10.1109/TC.2024.12345","URL":"https://doi.org/10.1109/tc.2024.12345","title":["A  <i>RISC-V</i> core"],
       "author":[{"given":"Linus","family":"Torvalds"},{"name":"OpenHW Group"}],
       "abstract":"<jats:title>Abstract</jats:title><jats:p>We build a <jats:italic>core</jats:italic>.</jats:p>",
       "container-title":["IEEE Transactions on Computers"],
       "published":{"date-parts":[[2024,7]]},"issued":{"date-parts":[[2024,7,3]]},
       "link":[{"URL":"https://ieeexplore.ieee.org/x.pdf","content-type":"application/pdf"}]},
      {"DOI":"10.5555/no-title","title":[]},
      {"DOI":"10.5555/ok","title":["Second"],"publisher":"ACME","created":{"date-parts":[[2024,6,30]]}}
    ]}}"#;

    #[test]
    fn parses_works() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 2);
        let a = &items[0];
        assert_eq!(a.external_id, "doi:10.1109/tc.2024.12345");
        assert_eq!(a.title, "A RISC-V core");
        assert_eq!(a.authors, "Linus Torvalds, OpenHW Group");
        assert_eq!(a.abstract_text, "We build a core.");
        assert_eq!(a.venue, "IEEE Transactions on Computers");
        assert_eq!(a.published.as_deref(), Some("2024-07-01"));
        assert_eq!(a.pdf_url.as_deref(), Some("https://ieeexplore.ieee.org/x.pdf"));
        let b = &items[1];
        assert_eq!(b.venue, "ACME");
        assert_eq!(b.url, "https://doi.org/10.5555/ok");
        assert_eq!(b.published.as_deref(), Some("2024-06-30"));
    }

    #[test]
    fn strips_jats_without_title() {
        assert_eq!(strip_jats("<jats:p>Plain text.</jats:p>"), "Plain text.");
    }
}

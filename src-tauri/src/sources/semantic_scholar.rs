//! Semantic Scholar Academic Graph paper search.

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_bool, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://api.semanticscholar.org/graph/v1/paper/search";
const FIELDS: &str = "paperId,externalIds,url,title,abstract,venue,publicationDate,year,authors,openAccessPdf";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "semantic_scholar".into(),
        name: "Semantic Scholar".into(),
        description: "AI2's scholarly graph of 200M+ papers across all fields, with links to open-access PDFs. \
                      Without an API key it is often busy and may refuse requests."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: util::key_info(
            "Optional but recommended. Without a key Scout shares one public pool with every other keyless app and \
             is refused whenever it is busy. A free key gives you your own allowance of 1 request per second.",
            "https://www.semanticscholar.org/product/api#api-key-form",
        ),
        fields: vec![
            util::query_field(
                "\"solid-state battery\" + electrolyte",
                "Leave empty to search for any of the topic keywords. Bulk mode supports \"phrases\", + (and), | (or) and - (not).",
            ),
            field("mode", "Search mode", FieldKind::Select)
                .help("Bulk returns the newest matching papers first. Relevance ranks by match quality but only supports plain-text queries.")
                .default_value(json!("bulk"))
                .options(&[("bulk", "Newest first (bulk)"), ("relevance", "Most relevant")]),
            field("openAccessOnly", "Open access only", FieldKind::Bool)
                .help("Only papers with a freely downloadable PDF.")
                .default_value(json!(false)),
            field("fieldsOfStudy", "Fields of study (optional)", FieldKind::Text)
                .placeholder("Computer Science,Engineering")
                .help("Comma-separated Semantic Scholar fields of study to restrict the search to."),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let bulk = p_str(params, "mode") != "relevance";
    let search = util::query_or_keywords(params, "query", ctx, |kws| {
        if bulk {
            kws.iter().map(|k| format!("\"{}\"", k.replace('"', ""))).collect::<Vec<_>>().join(" | ")
        } else {
            kws.join(" ")
        }
    })?;
    let url = if bulk { format!("{API}/bulk") } else { API.to_string() };
    let mut query = vec![
        ("query", search),
        ("fields", FIELDS.to_string()),
        ("publicationDateOrYear", format!("{}:", ctx.since.format("%Y-%m-%d"))),
    ];
    if bulk {
        query.push(("sort", "publicationDate:desc".into()));
    } else {
        query.push(("limit", ctx.max_results.clamp(1, 100).to_string()));
    }
    let fos = p_str(params, "fieldsOfStudy");
    if !fos.is_empty() {
        query.push(("fieldsOfStudy", fos));
    }
    if p_bool(params, "openAccessOnly", false) {
        query.push(("openAccessPdf", String::new()));
    }
    let mut req = util::get(ctx, &url).query(&query);
    if let Some(key) = util::api_key(ctx, "semantic_scholar") {
        req = req.header("x-api-key", key);
    }
    let body = util::send_bytes("Semantic Scholar", req).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("Semantic Scholar: {} results", items.len()));
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Response {
    data: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Paper {
    paper_id: String,
    external_ids: Option<ExternalIds>,
    url: Option<String>,
    title: Option<String>,
    #[serde(rename = "abstract")]
    abstract_text: Option<String>,
    venue: Option<String>,
    publication_date: Option<String>,
    year: Option<i32>,
    authors: Option<Vec<Author>>,
    open_access_pdf: Option<OpenAccessPdf>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ExternalIds {
    #[serde(rename = "DOI")]
    doi: Option<String>,
    #[serde(rename = "ArXiv")]
    arxiv: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Author {
    name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OpenAccessPdf {
    url: Option<String>,
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let resp: Response = util::parse_json("Semantic Scholar", body)?;
    let items = resp
        .data
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Paper>(v).ok())
        .filter_map(|p| {
            let title = clean_text(p.title.as_deref().unwrap_or_default());
            if title.is_empty() || p.paper_id.is_empty() {
                return None;
            }
            let ids = p.external_ids.unwrap_or_default();
            let doi = ids.doi.as_deref().and_then(normalize_doi);
            let arxiv = ids.arxiv.as_deref().map(util::strip_arxiv_version).filter(|a| !a.is_empty());
            let external_id = match (&doi, arxiv) {
                (Some(d), _) => util::doi_external_id(d),
                (None, Some(a)) => format!("arxiv:{a}"),
                (None, None) => format!("s2:{}", p.paper_id),
            };
            let url = p
                .url
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| format!("https://www.semanticscholar.org/paper/{}", p.paper_id));
            let published = p
                .publication_date
                .as_deref()
                .and_then(util::parse_date)
                .or_else(|| p.year.and_then(|y| util::date_from_parts(y, 1, 1)));
            Some(NewItem {
                external_id,
                source_kind: "semantic_scholar".into(),
                source_label: "Semantic Scholar".into(),
                title,
                authors: join_authors(p.authors.unwrap_or_default().into_iter().filter_map(|a| a.name), 20),
                abstract_text: clean_abstract(p.abstract_text.as_deref().unwrap_or_default()),
                venue: clean_text(p.venue.as_deref().unwrap_or_default()),
                url,
                pdf_url: p.open_access_pdf.and_then(|o| o.url).filter(|u| !u.trim().is_empty()),
                published,
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"total":3,"token":"abc","data":[
      {"paperId":"p1","externalIds":{"DOI":"10.1145/3600.X","ArXiv":"2401.00001"},"url":"https://www.semanticscholar.org/paper/p1",
       "title":"Paper One","abstract":"An <b>abstract</b>.","venue":"ISCA","publicationDate":"2024-06-01","year":2024,
       "authors":[{"authorId":"1","name":"A. Author"}],"openAccessPdf":{"url":"https://x.org/1.pdf","status":"GREEN"}},
      {"paperId":"p2","externalIds":{"ArXiv":"2402.00002"},"url":null,"title":"Paper Two","abstract":null,
       "venue":"","publicationDate":null,"year":2024,"authors":[],"openAccessPdf":{"url":"","status":null}},
      {"paperId":"p3","externalIds":null,"title":"Paper Three","authors":null,"openAccessPdf":null}
    ]}"#;

    #[test]
    fn parses_papers() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].external_id, "doi:10.1145/3600.x");
        assert_eq!(items[0].abstract_text, "An abstract.");
        assert_eq!(items[0].pdf_url.as_deref(), Some("https://x.org/1.pdf"));
        assert_eq!(items[0].venue, "ISCA");
        assert_eq!(items[1].external_id, "arxiv:2402.00002");
        assert_eq!(items[1].url, "https://www.semanticscholar.org/paper/p2");
        assert_eq!(items[1].published.as_deref(), Some("2024-01-01"));
        assert_eq!(items[1].pdf_url, None);
        assert_eq!(items[2].external_id, "s2:p3");
    }
}

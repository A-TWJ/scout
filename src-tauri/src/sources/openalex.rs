//! OpenAlex works search (api.openalex.org).

use std::collections::BTreeMap;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_bool, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://api.openalex.org/works";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "openalex".into(),
        name: "OpenAlex".into(),
        description: "Over 250 million scholarly works (journals, conferences, preprints, books) \
                      searched by title, abstract and full text."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: util::key_info(
            "Optional. Without a key OpenAlex allows about 100 searches a day from your network; a free key raises              that to about 1,000 and the speed limit from 10 to 30 requests per second. Create one under Settings →              API key on openalex.org.",
            "https://help.openalex.org/api/authentication/",
        ),
        fields: vec![
            util::query_field(
                "\"solid-state battery\" AND (electrolyte OR anode)",
                "Leave empty to search for any of the topic keywords. Supports AND, OR, NOT and \"quoted phrases\".",
            ),
            field("openAccessOnly", "Open access only", FieldKind::Bool)
                .help("Only works with a free full text, so they can be downloaded and analyzed in depth.")
                .default_value(json!(false)),
            field("workType", "Work type", FieldKind::Select)
                .help("Restrict results to one kind of work.")
                .default_value(json!(""))
                .options(&[
                    ("", "Any"),
                    ("article", "Articles"),
                    ("preprint", "Preprints"),
                    ("review", "Reviews"),
                    ("book-chapter", "Book chapters"),
                    ("dissertation", "Dissertations"),
                    ("dataset", "Datasets"),
                ]),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let search = util::query_or_keywords(params, "query", ctx, util::quoted_or)?;
    let mut filter = format!("from_publication_date:{}", ctx.since.format("%Y-%m-%d"));
    if p_bool(params, "openAccessOnly", false) {
        filter.push_str(",is_oa:true");
    }
    let work_type = p_str(params, "workType");
    if !work_type.is_empty() {
        filter.push_str(&format!(",type:{work_type}"));
    }
    let per_page = ctx.max_results.clamp(1, 200).to_string();
    let mut query = vec![
        ("search", search),
        ("filter", filter),
        ("sort", "publication_date:desc".to_string()),
        ("per-page", per_page),
    ];
    if let Some(key) = util::api_key(ctx, "openalex") {
        query.push(("api_key", key.to_string()));
    }
    let body = util::send_bytes("OpenAlex", util::get(ctx, API).query(&query)).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("OpenAlex: {} results", items.len()));
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Response {
    /// Kept as raw values so one malformed work does not fail the whole page.
    results: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Work {
    id: String,
    doi: Option<String>,
    title: Option<String>,
    display_name: Option<String>,
    publication_date: Option<String>,
    authorships: Vec<Authorship>,
    abstract_inverted_index: Option<BTreeMap<String, Vec<usize>>>,
    primary_location: Option<Location>,
    best_oa_location: Option<Location>,
    open_access: Option<OpenAccess>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Authorship {
    author: Author,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Author {
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Location {
    landing_page_url: Option<String>,
    pdf_url: Option<String>,
    source: Option<Source>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Source {
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OpenAccess {
    oa_url: Option<String>,
}

/// Rebuilds the plain abstract from OpenAlex's inverted index (word -> positions).
fn abstract_from_index(index: &BTreeMap<String, Vec<usize>>) -> String {
    let mut words: Vec<(usize, &str)> =
        index.iter().flat_map(|(w, positions)| positions.iter().map(move |&p| (p, w.as_str()))).collect();
    words.sort_unstable_by_key(|(p, _)| *p);
    words.into_iter().map(|(_, w)| w).collect::<Vec<_>>().join(" ")
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let resp: Response = util::parse_json("OpenAlex", body)?;
    let items = resp
        .results
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Work>(v).ok())
        .filter_map(|w| {
            let title = clean_text(w.title.as_deref().or(w.display_name.as_deref()).unwrap_or_default());
            if title.is_empty() {
                return None;
            }
            let doi = w.doi.as_deref().and_then(normalize_doi);
            let openalex_id = w.id.rsplit('/').next().unwrap_or_default().to_string();
            let external_id = match &doi {
                Some(d) => util::doi_external_id(d),
                None if !openalex_id.is_empty() => format!("openalex:{openalex_id}"),
                None => return None,
            };
            let best = w.best_oa_location.unwrap_or_default();
            let primary = w.primary_location.unwrap_or_default();
            let url = doi
                .as_ref()
                .map(|d| format!("https://doi.org/{d}"))
                .or_else(|| best.landing_page_url.clone())
                .or_else(|| primary.landing_page_url.clone())
                .unwrap_or_else(|| w.id.clone());
            let pdf_url =
                best.pdf_url.clone().or_else(|| w.open_access.and_then(|o| o.oa_url)).filter(|u| !u.is_empty());
            let venue = primary.source.and_then(|s| s.display_name).map(|v| clean_text(&v)).unwrap_or_default();
            Some(NewItem {
                external_id,
                source_kind: "openalex".into(),
                source_label: "OpenAlex".into(),
                title,
                authors: join_authors(w.authorships.into_iter().filter_map(|a| a.author.display_name), 20),
                abstract_text: w
                    .abstract_inverted_index
                    .as_ref()
                    .map(abstract_from_index)
                    .map(|a| clean_abstract(&a))
                    .unwrap_or_default(),
                venue,
                url,
                pdf_url,
                published: w.publication_date.as_deref().and_then(util::parse_date),
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"meta":{"count":2},"results":[
      {"id":"https://openalex.org/W123","doi":"https://doi.org/10.1109/MICRO.2024.ABC",
       "title":"Vector <i>units</i>  revisited","publication_date":"2024-05-02",
       "authorships":[{"author":{"display_name":"Grace Hopper"}},{"author":{"display_name":"Ada"}}],
       "abstract_inverted_index":{"We":[0],"study":[1],"vectors.":[3],"wide":[2]},
       "primary_location":{"landing_page_url":"https://ieeexplore.ieee.org/x","source":{"display_name":"MICRO"}},
       "best_oa_location":{"pdf_url":"https://example.org/p.pdf","landing_page_url":"https://example.org/p"}},
      {"id":"https://openalex.org/W456","doi":null,"title":null,"display_name":"No DOI work",
       "publication_date":"2024-05-01","authorships":[],"abstract_inverted_index":null,
       "primary_location":null,"best_oa_location":null,"open_access":{"oa_url":null}},
      {"id":"https://openalex.org/W789","doi":"https://doi.org/10.48550/arxiv.2405.00001","title":"Preprint"}
    ]}"#;

    #[test]
    fn parses_works() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 3);
        let a = &items[0];
        assert_eq!(a.external_id, "doi:10.1109/micro.2024.abc");
        assert_eq!(a.title, "Vector units revisited");
        assert_eq!(a.abstract_text, "We study wide vectors.");
        assert_eq!(a.authors, "Grace Hopper, Ada");
        assert_eq!(a.venue, "MICRO");
        assert_eq!(a.url, "https://doi.org/10.1109/micro.2024.abc");
        assert_eq!(a.pdf_url.as_deref(), Some("https://example.org/p.pdf"));
        assert_eq!(a.published.as_deref(), Some("2024-05-02"));
        let b = &items[1];
        assert_eq!(b.external_id, "openalex:W456");
        assert_eq!(b.title, "No DOI work");
        assert_eq!(b.url, "https://openalex.org/W456");
        assert_eq!(b.pdf_url, None);
        assert_eq!(items[2].external_id, "arxiv:2405.00001");
    }
}

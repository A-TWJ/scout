//! Europe PMC search (europepmc.org): PubMed, PubMed Central and preprints from many servers.

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_bool, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://www.ebi.ac.uk/europepmc/webservices/rest/search";
/// The most results the search gives in one page.
const MAX_PAGE: u32 = 1000;

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "europepmc".into(),
        name: "Europe PMC".into(),
        description: "Life-science and medical literature: PubMed and PubMed Central records together with \
                      preprints from bioRxiv, medRxiv, Research Square and other servers, with links to \
                      free full text when available."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            util::query_field(
                "(\"gene therapy\" OR crispr) AND TITLE:delivery",
                "Leave empty to search for any of the topic keywords. Accepts Europe PMC's query syntax.",
            ),
            field("include", "Include", FieldKind::Select)
                .help("Preprints are papers posted before peer review.")
                .default_value(json!(""))
                .options(&[("", "Everything"), ("preprints", "Preprints only"), ("published", "No preprints")]),
            field("openAccessOnly", "Open access only", FieldKind::Bool)
                .help("Only records whose full text is free to read and reuse.")
                .default_value(json!(false)),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let terms = util::query_or_keywords(params, "query", ctx, util::quoted_or)?;
    // New here means listed by Europe PMC within the window, and not an old paper that only
    // now arrived. Journals date issues ahead: going by the publication date alone would put
    // next quarter's cover dates first and miss what came out online last week.
    let since = ctx.since.format("%Y-%m-%d");
    let mut query =
        format!("({terms}) AND FIRST_IDATE:[{since} TO 2100-01-01] AND FIRST_PDATE:[{since} TO 2100-01-01]");
    match p_str(params, "include").as_str() {
        "preprints" => query.push_str(" AND SRC:PPR"),
        "published" => query.push_str(" NOT SRC:PPR"),
        _ => {}
    }
    if p_bool(params, "openAccessOnly", false) {
        query.push_str(" AND OPEN_ACCESS:y");
    }
    let mut q = vec![
        ("query", query),
        ("format", "json".to_string()),
        ("resultType", "core".to_string()),
        ("sort", "FIRST_IDATE_D desc".to_string()),
        ("pageSize", ctx.max_results.clamp(1, MAX_PAGE).to_string()),
    ];
    if let Some(mail) = util::contact(ctx) {
        q.push(("email", mail.to_string()));
    }
    let body = util::send_bytes("Europe PMC", util::get(ctx, API).query(&q)).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("Europe PMC: {} results", items.len()));
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Response {
    result_list: ResultList,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ResultList {
    result: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    id: String,
    /// "MED" (PubMed), "PMC", "PPR" (preprints) and others.
    source: String,
    pmid: Option<String>,
    pmcid: Option<String>,
    doi: Option<String>,
    title: String,
    author_string: Option<String>,
    author_list: AuthorList,
    abstract_text: Option<String>,
    first_publication_date: Option<String>,
    /// When Europe PMC first listed the record.
    first_index_date: Option<String>,
    journal_info: Option<JournalInfo>,
    book_or_report_details: Option<Publisher>,
    full_text_url_list: UrlList,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AuthorList {
    author: Vec<Author>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Author {
    full_name: Option<String>,
    collective_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct JournalInfo {
    journal: Journal,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Journal {
    title: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Publisher {
    publisher: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct UrlList {
    full_text_url: Vec<FullText>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct FullText {
    /// "pdf", "html" or "doi".
    document_style: String,
    /// "Free", "Open access", "Subscription required".
    availability: String,
    site: String,
    url: String,
}

impl Record {
    fn into_item(self) -> Option<NewItem> {
        let title = clean_text(&self.title);
        let title = title.trim_end_matches('.').to_string();
        let some = |s: Option<String>| s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        let (doi, pmid, pmcid) = (self.doi.as_deref().and_then(normalize_doi), some(self.pmid), some(self.pmcid));
        // The ids the PubMed and Crossref sources give the same record, so copies are grouped.
        let external_id = match (&doi, &pmid, &pmcid) {
            (Some(doi), _, _) => util::doi_external_id(doi),
            (None, Some(pmid), _) => format!("pubmed:{pmid}"),
            (None, None, Some(pmc)) => format!("pmc:{pmc}"),
            (None, None, None) if !self.id.trim().is_empty() => {
                format!("europepmc:{}:{}", self.source.trim(), self.id.trim())
            }
            _ => return None,
        };
        let url = match (&doi, &pmid, &pmcid) {
            (Some(doi), _, _) => format!("https://doi.org/{doi}"),
            (None, Some(pmid), _) => format!("https://pubmed.ncbi.nlm.nih.gov/{pmid}/"),
            (None, None, Some(pmc)) => format!("https://pmc.ncbi.nlm.nih.gov/articles/{pmc}/"),
            (None, None, None) => format!("https://europepmc.org/article/{}/{}", self.source.trim(), self.id.trim()),
        };
        // A PDF anyone may download, from Europe PMC's own renderer when it has one.
        let free = |u: &&FullText| {
            u.document_style.eq_ignore_ascii_case("pdf")
                && !u.url.trim().is_empty()
                && !u.availability.to_ascii_lowercase().contains("subscription")
        };
        let pdfs: Vec<&FullText> = self.full_text_url_list.full_text_url.iter().filter(free).collect();
        let pdf_url = pdfs.iter().find(|u| u.site == "Europe_PMC").or(pdfs.first()).map(|u| u.url.trim().to_string());
        let names: Vec<String> =
            self.author_list.author.into_iter().filter_map(|a| some(a.full_name).or(some(a.collective_name))).collect();
        let authors = match names.is_empty() {
            true => clean_text(self.author_string.as_deref().unwrap_or_default().trim_end_matches('.')),
            false => join_authors(names, 20),
        };
        let venue =
            self.journal_info.and_then(|j| j.journal.title).or(self.book_or_report_details.and_then(|b| b.publisher));
        // An issue dated months ahead is out the day the record is listed.
        let date = |d: &Option<String>| d.as_deref().and_then(util::parse_date);
        let published = match (date(&self.first_publication_date), date(&self.first_index_date)) {
            (Some(issue), Some(listed)) => Some(issue.min(listed)),
            (issue, listed) => issue.or(listed),
        };
        Some(NewItem {
            external_id,
            source_kind: "europepmc".into(),
            source_label: "Europe PMC".into(),
            title,
            authors,
            abstract_text: self.abstract_text.as_deref().map(clean_abstract).unwrap_or_default(),
            venue: venue.map(|v| clean_text(&v)).unwrap_or_default(),
            url,
            pdf_url,
            published,
        })
    }
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let resp: Response = util::parse_json("Europe PMC", body)?;
    let records = resp.result_list.result.into_iter().filter_map(|v| serde_json::from_value::<Record>(v).ok());
    Ok(records.filter_map(Record::into_item).filter(|i| !i.title.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_records_of_each_kind() {
        let body = json!({"hitCount": 3, "resultList": {"result": [
            {
                "id": "43229739", "source": "MED", "pmid": "43229739", "doi": "10.1021/ACS.6c00749",
                "title": "A sensitive <i>biosensor</i> for detection.",
                "authorString": "Xie W, Huang J.",
                "authorList": {"author": [{"fullName": "Xie W"}, {"collectiveName": "The Sensor Group"}]},
                "journalInfo": {"journal": {"title": "ACS infectious diseases"}},
                "abstractText": "<h4>Background</h4>Something. <h4>Results</h4>It worked.",
                "firstPublicationDate": "2026-12-23",
                "fullTextUrlList": {"fullTextUrl": [
                    {"documentStyle": "doi", "availability": "Subscription required", "site": "DOI", "url": "https://doi.org/10.1021/acs.6c00749"},
                    {"documentStyle": "pdf", "availability": "Subscription required", "site": "DOI", "url": "https://example.org/paywalled.pdf"}
                ]}
            },
            {
                "id": "PMC13895750", "source": "PMC", "pmcid": "PMC13895750",
                "title": "A review of regulatory networks",
                "authorString": "Liang K, Zhou L.",
                "journalInfo": {"journal": {"title": "Frontiers in genetics"}},
                "firstPublicationDate": "2027-02-01", "firstIndexDate": "2026-12-22",
                "fullTextUrlList": {"fullTextUrl": [
                    {"documentStyle": "pdf", "availability": "Free", "site": "PubMedCentral", "url": "https://www.ncbi.nlm.nih.gov/pmc/articles/PMC13895750/pdf/?tool=EBI"},
                    {"documentStyle": "pdf", "availability": "Free", "site": "Europe_PMC", "url": "https://europepmc.org/articles/PMC13895750?pdf=render"}
                ]}
            },
            {
                "id": "PPR1400093", "source": "PPR", "doi": "10.64898/2026.12.13.773636",
                "title": "Calibrated single-cell proteomics",
                "bookOrReportDetails": {"publisher": "bioRxiv", "yearOfPublication": 2026},
                "firstPublicationDate": "2026-12-21"
            },
            {"id": "", "source": "MED", "title": "No id at all"},
            {"id": "X1", "source": "AGR", "title": ""}
        ]}});
        let items = parse(body.to_string().as_bytes()).unwrap();
        assert_eq!(items.len(), 3);

        let a = &items[0];
        assert_eq!(a.external_id, "doi:10.1021/acs.6c00749");
        assert_eq!(a.title, "A sensitive biosensor for detection");
        assert_eq!(a.authors, "Xie W, The Sensor Group");
        assert_eq!(a.venue, "ACS infectious diseases");
        assert_eq!(a.abstract_text, "Background Something. Results It worked.");
        assert_eq!(a.url, "https://doi.org/10.1021/acs.6c00749");
        assert_eq!(a.pdf_url, None, "a PDF behind a subscription is no document");
        assert_eq!(a.published.as_deref(), Some("2026-12-23"));
        assert_eq!((a.source_kind.as_str(), a.source_label.as_str()), ("europepmc", "Europe PMC"));

        let b = &items[1];
        assert_eq!(b.external_id, "pmc:PMC13895750");
        assert_eq!(b.url, "https://pmc.ncbi.nlm.nih.gov/articles/PMC13895750/");
        assert_eq!(b.pdf_url.as_deref(), Some("https://europepmc.org/articles/PMC13895750?pdf=render"));
        assert_eq!(b.authors, "Liang K, Zhou L");
        assert_eq!(b.published.as_deref(), Some("2026-12-22"), "an issue dated ahead is out when it is listed");

        let c = &items[2];
        assert_eq!(c.external_id, "doi:10.64898/2026.12.13.773636");
        assert_eq!(c.venue, "bioRxiv");
    }

    #[test]
    fn unexpected_answers_are_errors() {
        assert!(parse(b"<html>busy</html>").is_err());
        assert!(parse(b"{}").unwrap().is_empty());
    }
}

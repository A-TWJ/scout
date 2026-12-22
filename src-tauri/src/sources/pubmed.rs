//! PubMed via NCBI E-utilities: esearch for ids, then efetch (XML) for records.

use anyhow::{anyhow, bail, Result};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_bool, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const ESEARCH: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esearch.fcgi";
const EFETCH: &str = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/efetch.fcgi";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "pubmed".into(),
        name: "PubMed".into(),
        description: "Biomedical and life-science literature from MEDLINE and PubMed Central, \
                      with abstracts and links to free full text when available."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: util::key_info(
            "Optional. Raises NCBI's limit from 3 to 10 requests per second. Create one on ncbi.nlm.nih.gov under \
             Account settings → API Key Management.",
            "https://account.ncbi.nlm.nih.gov/settings/",
        ),
        fields: vec![
            util::query_field(
                "crispr[tiab] AND (therapy OR clinical trial[pt])",
                "Leave empty to search titles and abstracts for any of the topic keywords. Accepts full PubMed query syntax.",
            ),
            field("dateType", "Date to filter on", FieldKind::Select)
                .help("Entrez date is when the record was added to PubMed, which catches new records reliably.")
                .default_value(json!("edat"))
                .options(&[("edat", "Added to PubMed"), ("pdat", "Publication date")]),
            field("freeFullTextOnly", "Free full text only", FieldKind::Bool)
                .help("Only records with a free full text (e.g. in PubMed Central).")
                .default_value(json!(false)),
        ],
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SearchResponse {
    esearchresult: SearchResult,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SearchResult {
    idlist: Vec<String>,
    #[serde(rename = "ERROR")]
    error: Option<String>,
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let mut term = util::query_or_keywords(params, "query", ctx, |kws| {
        kws.iter().map(|k| format!("\"{}\"[tiab]", k.replace('"', ""))).collect::<Vec<_>>().join(" OR ")
    })?;
    if p_bool(params, "freeFullTextOnly", false) {
        term = format!("({term}) AND free full text[sb]");
    }
    let date_type = if p_str(params, "dateType") == "pdat" { "pdat" } else { "edat" };
    let mut common = vec![("db", "pubmed".to_string()), ("tool", "scout".to_string())];
    if let Some(mail) = util::contact(ctx) {
        common.push(("email", mail.to_string()));
    }
    if let Some(key) = util::api_key(ctx, "pubmed") {
        common.push(("api_key", key.to_string()));
    }

    let mut search = common.clone();
    search.extend([
        ("term", term),
        ("retmode", "json".into()),
        ("retmax", ctx.max_results.clamp(1, 500).to_string()),
        ("sort", "pub_date".into()),
        ("datetype", date_type.into()),
        ("mindate", ctx.since.format("%Y/%m/%d").to_string()),
        ("maxdate", "3000".into()),
    ]);
    let found: SearchResponse = util::send_json("PubMed search", util::get(ctx, ESEARCH).query(&search)).await?;
    if let Some(err) = found.esearchresult.error.filter(|e| !e.is_empty()) {
        bail!("PubMed rejected the query: {err}");
    }
    let ids = found.esearchresult.idlist;
    if ids.is_empty() {
        (ctx.log)("PubMed: no matching records".into());
        return Ok(vec![]);
    }

    let mut fetch = common;
    fetch.extend([("id", ids.join(",")), ("retmode", "xml".into())]);
    let body = util::send_bytes("PubMed fetch", util::get(ctx, EFETCH).query(&fetch)).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("PubMed: {} records", items.len()));
    Ok(items)
}

#[derive(Default)]
struct DateParts {
    year: String,
    month: String,
    day: String,
    medline: String,
}

impl DateParts {
    fn to_ymd(&self) -> Option<String> {
        let (year, month) = if !self.year.is_empty() {
            (self.year.as_str(), self.month.as_str())
        } else {
            // MedlineDate like "2024 Mar-Apr" or "2023 Winter".
            let mut it = self.medline.split_whitespace();
            (it.next()?, it.next().unwrap_or_default())
        };
        let y: i32 = year.trim().parse().ok()?;
        let m = month_number(month).unwrap_or(1);
        let d = self.day.trim().parse().unwrap_or(1);
        util::date_from_parts(y, m, d).or_else(|| util::date_from_parts(y, m, 1))
    }
}

fn month_number(s: &str) -> Option<u32> {
    let s = s.trim();
    if let Ok(n) = s.parse::<u32>() {
        return (1..=12).contains(&n).then_some(n);
    }
    let prefix: String = s.chars().take(3).collect::<String>().to_ascii_lowercase();
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
        .iter()
        .position(|m| *m == prefix)
        .map(|i| i as u32 + 1)
}

#[derive(Default)]
struct Article {
    pmid: String,
    title: String,
    abstract_parts: Vec<String>,
    authors: Vec<String>,
    author_last: String,
    author_fore: String,
    author_collective: String,
    journal: String,
    pub_date: DateParts,
    article_date: DateParts,
    doi: Option<String>,
    pmc: Option<String>,
}

impl Article {
    fn into_item(self) -> Option<NewItem> {
        let title = clean_text(&self.title);
        if self.pmid.is_empty() || title.is_empty() {
            return None;
        }
        let doi = self.doi.as_deref().and_then(normalize_doi);
        let external_id = doi.as_deref().map(util::doi_external_id).unwrap_or_else(|| format!("pubmed:{}", self.pmid));
        let (url, pdf_url) = match &self.pmc {
            Some(pmc) => (
                format!("https://pmc.ncbi.nlm.nih.gov/articles/{pmc}/"),
                Some(format!("https://europepmc.org/articles/{pmc}?pdf=render")),
            ),
            None => (format!("https://pubmed.ncbi.nlm.nih.gov/{}/", self.pmid), None),
        };
        Some(NewItem {
            external_id,
            source_kind: "pubmed".into(),
            source_label: "PubMed".into(),
            title,
            authors: join_authors(self.authors, 20),
            abstract_text: clean_abstract(&self.abstract_parts.join(" ")),
            venue: clean_text(&self.journal),
            url,
            pdf_url,
            published: self.article_date.to_ymd().or_else(|| self.pub_date.to_ymd()),
        })
    }
}

fn attr(e: &BytesStart, name: &str) -> String {
    e.try_get_attribute(name)
        .ok()
        .flatten()
        .and_then(|a| a.normalized_value(XmlVersion::Implicit1_0).ok().map(|v| v.into_owned()))
        .unwrap_or_default()
}

/// Elements whose text we capture. Inline markup inside them (<i>, <sup>...) is kept as text.
const CAPTURED: &[&str] = &[
    "PMID",
    "ArticleTitle",
    "AbstractText",
    "LastName",
    "ForeName",
    "CollectiveName",
    "Title",
    "Year",
    "Month",
    "Day",
    "MedlineDate",
    "ArticleId",
];

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let mut reader = Reader::from_reader(body);
    let mut buf = Vec::new();
    let mut stack: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut cur: Option<Article> = None;
    let mut label = String::new();
    let mut id_type = String::new();
    let mut out = Vec::new();

    loop {
        let event = reader.read_event_into(&mut buf).map_err(|e| anyhow!("PubMed: invalid XML response ({e})"))?;
        match event {
            Event::Eof => break,
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "PubmedArticle" => cur = Some(Article::default()),
                    "AbstractText" => label = attr(&e, "Label"),
                    "ArticleId" => id_type = attr(&e, "IdType"),
                    _ => {}
                }
                if CAPTURED.contains(&name.as_str()) {
                    text.clear();
                }
                stack.push(name);
            }
            Event::Text(t) => text.push_str(&t.xml_content(XmlVersion::Implicit1_0)),
            Event::CData(c) => text.push_str(&c.xml_content(XmlVersion::Implicit1_0)),
            // Entity references such as &amp; and &#956; arrive as separate events.
            Event::GeneralRef(r) => {
                if let Ok(Some(ch)) = r.resolve_char_ref() {
                    text.push(ch);
                } else if let Some(s) = resolve_predefined_entity(r.as_ref()) {
                    text.push_str(s);
                } else {
                    // Unknown named entity: keep it as written.
                    text.push('&');
                    text.push_str(r.as_ref());
                    text.push(';');
                }
            }
            Event::End(_) => {
                let Some(name) = stack.pop() else { continue };
                let parent = stack.last().map(String::as_str).unwrap_or_default();
                if name == "PubmedArticle" {
                    if let Some(item) = cur.take().and_then(Article::into_item) {
                        out.push(item);
                    }
                    continue;
                }
                let Some(a) = cur.as_mut() else { continue };
                let value = text.trim().to_string();
                match (name.as_str(), parent) {
                    ("PMID", "MedlineCitation") => a.pmid = value,
                    ("ArticleTitle", _) => a.title = value,
                    ("AbstractText", _) => {
                        let part = if label.is_empty() { value } else { format!("{label}: {value}") };
                        a.abstract_parts.push(part);
                    }
                    ("LastName", "Author") => a.author_last = value,
                    ("ForeName", "Author") => a.author_fore = value,
                    ("CollectiveName", "Author") => a.author_collective = value,
                    ("Author", _) => {
                        let name = if !a.author_collective.is_empty() {
                            std::mem::take(&mut a.author_collective)
                        } else {
                            format!("{} {}", std::mem::take(&mut a.author_fore), std::mem::take(&mut a.author_last))
                        };
                        a.authors.push(name.trim().to_string());
                    }
                    ("Title", "Journal") => a.journal = value,
                    (field @ ("Year" | "Month" | "Day" | "MedlineDate"), "PubDate" | "ArticleDate") => {
                        let date = if parent == "PubDate" { &mut a.pub_date } else { &mut a.article_date };
                        match field {
                            "Year" => date.year = value,
                            "Month" => date.month = value,
                            "Day" => date.day = value,
                            _ => date.medline = value,
                        }
                    }
                    ("ArticleId", "ArticleIdList") if stack.len() >= 2 && stack[stack.len() - 2] == "PubmedData" => {
                        match id_type.as_str() {
                            "doi" => a.doi = Some(value),
                            "pmc" if value.starts_with("PMC") => a.pmc = Some(value),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        buf.clear();
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" ?>
<!DOCTYPE PubmedArticleSet PUBLIC "-//NLM//DTD PubMedArticle, 1st January 2024//EN" "https://dtd.nlm.nih.gov/ncbi/pubmed/out/pubmed_240101.dtd">
<PubmedArticleSet>
<PubmedArticle>
  <MedlineCitation Status="PubMed-not-MEDLINE" Owner="NLM">
    <PMID Version="1">38000001</PMID>
    <Article PubModel="Electronic">
      <Journal>
        <JournalIssue CitedMedium="Internet"><PubDate><Year>2024</Year><Month>Mar</Month></PubDate></JournalIssue>
        <Title>Nature &amp; Medicine</Title>
      </Journal>
      <ArticleTitle>Gene editing of <i>CCR5</i> in vivo.</ArticleTitle>
      <Abstract>
        <AbstractText Label="BACKGROUND">Something H<sub>2</sub>O.</AbstractText>
        <AbstractText Label="RESULTS">It worked.</AbstractText>
      </Abstract>
      <AuthorList>
        <Author><LastName>Curie</LastName><ForeName>Marie</ForeName></Author>
        <Author><CollectiveName>The CRISPR Consortium</CollectiveName></Author>
      </AuthorList>
      <ArticleDate DateType="Electronic"><Year>2024</Year><Month>02</Month><Day>28</Day></ArticleDate>
    </Article>
  </MedlineCitation>
  <PubmedData>
    <ArticleIdList>
      <ArticleId IdType="pubmed">38000001</ArticleId>
      <ArticleId IdType="doi">10.1038/S41591-024-0001</ArticleId>
      <ArticleId IdType="pmc">PMC1234567</ArticleId>
    </ArticleIdList>
    <ReferenceList><Reference><ArticleIdList><ArticleId IdType="doi">10.9/other</ArticleId></ArticleIdList></Reference></ReferenceList>
  </PubmedData>
</PubmedArticle>
<PubmedArticle>
  <MedlineCitation><PMID Version="1">38000002</PMID>
    <Article><Journal><JournalIssue><PubDate><MedlineDate>2023 Nov-Dec</MedlineDate></PubDate></JournalIssue><Title>J Test</Title></Journal>
      <ArticleTitle>No abstract here</ArticleTitle></Article>
  </MedlineCitation>
  <PubmedData><ArticleIdList><ArticleId IdType="pubmed">38000002</ArticleId></ArticleIdList></PubmedData>
</PubmedArticle>
</PubmedArticleSet>"#;

    #[test]
    fn parses_efetch_xml() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 2);
        let a = &items[0];
        assert_eq!(a.external_id, "doi:10.1038/s41591-024-0001");
        assert_eq!(a.title, "Gene editing of CCR5 in vivo.");
        assert_eq!(a.abstract_text, "BACKGROUND: Something H2O. RESULTS: It worked.");
        assert_eq!(a.authors, "Marie Curie, The CRISPR Consortium");
        assert_eq!(a.venue, "Nature & Medicine");
        assert_eq!(a.url, "https://pmc.ncbi.nlm.nih.gov/articles/PMC1234567/");
        assert_eq!(a.pdf_url.as_deref(), Some("https://europepmc.org/articles/PMC1234567?pdf=render"));
        assert_eq!(a.published.as_deref(), Some("2024-02-28"));
        let b = &items[1];
        assert_eq!(b.external_id, "pubmed:38000002");
        assert_eq!(b.url, "https://pubmed.ncbi.nlm.nih.gov/38000002/");
        assert_eq!(b.published.as_deref(), Some("2023-11-01"));
        assert_eq!(b.pdf_url, None);
    }

    #[test]
    fn resolves_character_and_entity_references() {
        let xml =
            FIXTURE.replace("Gene editing of <i>CCR5</i> in vivo.", "Dosing at 5&#956;M &#x3B1;-chains (p &lt; 0.05).");
        let items = parse(xml.as_bytes()).unwrap();
        assert_eq!(items[0].title, "Dosing at 5μM α-chains (p < 0.05).");
    }

    #[test]
    fn parses_esearch_json() {
        let r: SearchResponse =
            serde_json::from_str(r#"{"header":{},"esearchresult":{"count":"2","idlist":["1","2"]}}"#).unwrap();
        assert_eq!(r.esearchresult.idlist, vec!["1", "2"]);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"<PubmedArticleSet><PubmedArticle></Oops>").is_err());
    }
}

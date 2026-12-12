//! arXiv via the export.arxiv.org Atom API.

use std::time::Duration;

use anyhow::{bail, Result};
use serde_json::{json, Value};

use super::feed::{entry_authors, entry_date, entry_text, entry_title, parse_feed};
use super::util::{self, field, p_bool, p_list, strip_arxiv_version, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://export.arxiv.org/api/query";
/// arXiv asks for one request every 3 seconds over a single connection, from all of a
/// user's machines together.
static API_PACER: util::Pacer = util::Pacer::new(Duration::from_millis(3100));

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "arxiv".into(),
        name: "arXiv".into(),
        description: "Preprints from arXiv.org. Follow whole categories (e.g. cs.AR) and/or search \
                      titles and abstracts for the topic keywords."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            field("categories", "Categories", FieldKind::List)
                .placeholder("cs.AR")
                .help("arXiv category codes, one per line (e.g. cs.AR, cs.LG, q-bio.NC). See arxiv.org/category_taxonomy.")
                .default_value(json!([])),
            field("includeAllInCategories", "Include all new papers in these categories", FieldKind::Bool)
                .help("On: every new paper in the categories is collected. Off: only papers in the categories that match the topic keywords.")
                .default_value(json!(false)),
            field("searchAllArxiv", "Search keywords across all of arXiv", FieldKind::Bool)
                .help("Also search titles and abstracts in every category for the topic keywords.")
                .default_value(json!(true)),
        ],
    }
}

/// The arXiv search queries to run for these params.
fn build_queries(categories: &[String], include_all: bool, search_all: bool, keywords: &[String]) -> Vec<String> {
    let cats = categories.iter().map(|c| format!("cat:{c}")).collect::<Vec<_>>().join(" OR ");
    let kw = keywords
        .iter()
        .map(|k| {
            let k = k.replace('"', "");
            format!("ti:\"{k}\" OR abs:\"{k}\"")
        })
        .collect::<Vec<_>>()
        .join(" OR ");
    let mut queries = vec![];
    if !cats.is_empty() {
        if include_all {
            queries.push(format!("({cats})"));
        } else if !kw.is_empty() {
            queries.push(format!("({cats}) AND ({kw})"));
        }
    }
    if search_all && !kw.is_empty() {
        queries.push(format!("({kw})"));
    }
    queries
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let categories = p_list(params, "categories");
    let include_all = p_bool(params, "includeAllInCategories", false);
    let search_all = p_bool(params, "searchAllArxiv", true);
    let keywords = util::keywords(ctx);
    let queries = build_queries(&categories, include_all, search_all, &keywords);
    if queries.is_empty() {
        bail!("arXiv: nothing to search. Add categories, or topic keywords with a keyword search enabled");
    }
    let date_range = format!("submittedDate:[{}0000 TO 299912312359]", ctx.since.format("%Y%m%d"));

    let mut items = vec![];
    let mut errors = vec![];
    for q in &queries {
        let search = format!("({q}) AND {date_range}");
        match query(ctx, &search).await {
            Ok(got) => {
                (ctx.log)(format!("arXiv: {} results for {}", got.len(), util::truncate_chars(q, 80)));
                items.extend(got);
            }
            Err(e) => {
                (ctx.log)(format!("{e}"));
                let throttled = e.to_string().contains("HTTP 429");
                errors.push(e);
                if throttled {
                    // arXiv throttles a whole network at once; more searches now only extend the block.
                    (ctx.log)(
                        "arXiv is rate limiting this network; the remaining searches wait for the next scan".into(),
                    );
                    break;
                }
            }
        }
    }
    if items.is_empty() {
        if let Some(e) = errors.into_iter().next() {
            return Err(e);
        }
    }
    Ok(items)
}

async fn query(ctx: &FetchCtx, search: &str) -> Result<Vec<NewItem>> {
    let max = ctx.max_results.clamp(1, 2000).to_string();
    let req = util::get(ctx, API).timeout(Duration::from_secs(60)).query(&[
        ("search_query", search),
        ("sortBy", "submittedDate"),
        ("sortOrder", "descending"),
        ("max_results", max.as_str()),
    ]);
    let body = API_PACER.run(util::send_bytes("arXiv", req)).await?;
    parse(&body)
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let feed = parse_feed("arXiv", body)?;
    let mut out = vec![];
    for entry in &feed.entries {
        if entry.id.contains("/api/errors") {
            bail!("arXiv rejected the query: {}", entry_text(entry));
        }
        let Some(raw_id) = entry.id.rsplit("/abs/").next().filter(|_| entry.id.contains("/abs/")) else {
            continue;
        };
        let id = strip_arxiv_version(raw_id);
        if id.is_empty() {
            continue;
        }
        let cats: Vec<&str> = entry.categories.iter().map(|c| c.term.as_str()).take(3).collect();
        out.push(NewItem {
            external_id: format!("arxiv:{id}"),
            source_kind: "arxiv".into(),
            source_label: "arXiv".into(),
            title: entry_title(entry),
            authors: entry_authors(entry),
            abstract_text: entry_text(entry),
            venue: if cats.is_empty() { "arXiv".into() } else { format!("arXiv {}", cats.join(" ")) },
            url: format!("https://arxiv.org/abs/{id}"),
            pdf_url: Some(format!("https://arxiv.org/pdf/{id}")),
            published: entry_date(entry),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <title type="html">ArXiv Query</title>
  <id>http://arxiv.org/api/abc</id>
  <updated>2024-03-06T00:00:00-05:00</updated>
  <entry>
    <id>http://arxiv.org/abs/2403.01234v2</id>
    <updated>2024-03-05T18:00:00Z</updated>
    <published>2024-03-04T18:00:00Z</published>
    <title>A Fast
      Vector   Unit</title>
    <summary>  We present a &lt;b&gt;vector&lt;/b&gt; unit.
    </summary>
    <author><name>Ada Lovelace</name></author>
    <author><name>Alan Turing</name></author>
    <link href="http://arxiv.org/abs/2403.01234v2" rel="alternate" type="text/html"/>
    <link title="pdf" href="http://arxiv.org/pdf/2403.01234v2" rel="related" type="application/pdf"/>
    <arxiv:primary_category term="cs.AR" scheme="http://arxiv.org/schemas/atom"/>
    <category term="cs.AR" scheme="http://arxiv.org/schemas/atom"/>
    <category term="cs.PF" scheme="http://arxiv.org/schemas/atom"/>
  </entry>
</feed>"#;

    #[test]
    fn parses_atom() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.external_id, "arxiv:2403.01234");
        assert_eq!(it.title, "A Fast Vector Unit");
        assert_eq!(it.abstract_text, "We present a vector unit.");
        assert_eq!(it.authors, "Ada Lovelace, Alan Turing");
        assert_eq!(it.venue, "arXiv cs.AR cs.PF");
        assert_eq!(it.pdf_url.as_deref(), Some("https://arxiv.org/pdf/2403.01234"));
        assert_eq!(it.published.as_deref(), Some("2024-03-04"));
    }

    #[test]
    fn reports_api_errors() {
        let err = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><title>x</title><id>x</id>
          <entry><id>http://arxiv.org/api/errors#incorrect_id_format</id><title>Error</title>
          <summary>incorrect id format</summary><updated>2024-01-01T00:00:00Z</updated></entry></feed>"#;
        let e = parse(err.as_bytes()).unwrap_err().to_string();
        assert!(e.contains("incorrect id format"), "{e}");
    }

    #[test]
    fn builds_queries() {
        let cats = vec!["cs.AR".to_string()];
        let kws = vec!["RISC-V".to_string()];
        assert_eq!(build_queries(&cats, true, false, &kws), vec!["(cat:cs.AR)"]);
        assert_eq!(
            build_queries(&cats, false, true, &kws),
            vec!["(cat:cs.AR) AND (ti:\"RISC-V\" OR abs:\"RISC-V\")", "(ti:\"RISC-V\" OR abs:\"RISC-V\")"]
        );
        assert!(build_queries(&[], false, true, &[]).is_empty());
    }
}

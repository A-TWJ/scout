//! What a paper's own text says about it: its DOI or arXiv id, title, abstract, year and
//! references. Deliberately shallow heuristics; OpenAlex metadata wins when the paper is found.

use once_cell::sync::Lazy;
use regex::Regex;

use crate::models::ParsedRef;
use crate::sources::util;

/// Chars of the first pages searched for the title, abstract and identifiers.
const HEAD_CHARS: usize = 8_000;
const MAX_TITLE_CHARS: usize = 300;
const MAX_ABSTRACT_CHARS: usize = 6_000;
/// References kept per paper, and chars kept per reference.
pub const MAX_REFS: usize = 200;
const MAX_REF_CHARS: usize = 500;

static DOI_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"10\.\d{4,9}/[^\s"<>]+"#).expect("valid regex"));
/// The stamp arXiv prints in the margin of page 1: "arXiv:2401.01234v1 [cs.LG] 3 Jan 2024".
static ARXIV_STAMP_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)arxiv:\s*(\d{4}\.\d{4,5}|[a-z][a-z.-]*/\d{7})(?:v\d+)?\s*\[[a-z][a-z.-]*\](?:\s*\d{1,2}\s+[a-z]{3}\s+((?:19|20)\d\d))?")
        .expect("valid regex")
});
/// An arXiv id cited in a reference: "arXiv:2401.01234", "arXiv preprint arXiv:…", "arxiv.org/abs/…".
static ARXIV_REF_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(?:arxiv:\s*|arxiv\.org/(?:abs|pdf)/)(\d{4}\.\d{4,5}|[a-z][a-z.-]*/\d{7})").expect("valid regex")
});
/// A new-style arXiv id without prefix, whose first digits look like a year.
static BARE_ARXIV_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b\d{4}\.\d{4,5}\b").expect("valid regex"));
static YEAR_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\b(?:19|20)\d\d\b").expect("valid regex"));
static ABSTRACT_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^a\s?b\s?s\s?t\s?r\s?a\s?c\s?t\b[\s.:—–-]*").expect("valid regex"));
static ABSTRACT_END_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:(?:\d+|[IVX]+)\.?\s*)?(?:introduction|keywords|key\s?words|index terms|ccs concepts)\b")
        .expect("valid regex")
});
static REFS_HEADING_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:(?:\d+|[IVX]+)\.?\s*)?(?:references|bibliography|works cited|literature cited)$")
        .expect("valid regex")
});
static BRACKET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\[(\d{1,3})\]\s*").expect("valid regex"));
static NUMBERED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^(\d{1,3})\.\s+").expect("valid regex"));
/// "Smith, J." or "Smith, John" opening an author-year reference.
static AUTHOR_START_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^\p{Lu}[\p{L}'’-]+,\s*(?:\p{Lu}\.|\p{Lu}\p{Ll}+)").expect("valid regex"));
static QUOTED_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"[“"]([^”"]{10,300})[”"]"#).expect("valid regex"));
static AFTER_YEAR_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"\((?:19|20)\d\d[a-z]?\)\.?\s+([^.?!]{10,300}[.?!]?)").expect("valid regex"));
/// Lines of a first page that are not the title: journal and copyright lines, links, emails.
static NOT_TITLE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)https?://|www\.|@|©|copyright|permission|\bvol\.|\bpp\.|proceedings|journal|preprint|conference|accepted|published|received|licen[cs]e|arxiv:|doi\b|issn")
        .expect("valid regex")
});

/// Words a title line does not end on unless the title goes on.
const CONTINUING_WORDS: &[&str] =
    &["a", "an", "and", "as", "at", "by", "for", "from", "in", "into", "of", "on", "or", "the", "to", "via", "with"];

/// What the text of a PDF says about the paper.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PdfMeta {
    pub doi: Option<String>,
    /// Bare arXiv id without version, e.g. "2401.01234".
    pub arxiv_id: Option<String>,
    pub title: String,
    pub abstract_text: String,
    pub year: Option<i32>,
    pub references: Vec<ParsedRef>,
}

/// Reads the text of a PDF (lines as `pdf::extract_text` tidies them).
pub fn parse(text: &str) -> PdfMeta {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let refs_at = lines.iter().rposition(|l| REFS_HEADING_RE.is_match(l));
    let body_lines = &lines[..refs_at.unwrap_or(lines.len())];
    let body = body_lines.join("\n");
    let head: String = body.chars().take(HEAD_CHARS).collect();
    let refs = refs_at.map(|i| lines[i + 1..].join("\n")).unwrap_or_default();
    let doi = own_doi(&body, &refs, &head);
    let references = refs_at.map(|i| parse_references(&lines[i + 1..], doi.as_deref())).unwrap_or_default();
    let stamp = ARXIV_STAMP_RE.captures(&head);
    PdfMeta {
        arxiv_id: stamp.as_ref().map(|c| util::strip_arxiv_version(&c[1]).to_string()),
        // The stamp's date is the version's; still closer than the first year in the text.
        year: stamp.and_then(|c| c.get(2)?.as_str().parse().ok()).or_else(|| year_in(&head)),
        doi,
        title: title(&head),
        abstract_text: abstract_text(&head),
        references,
    }
}

/// The first year in text, ignoring the digits of DOIs and arXiv ids.
fn year_in(text: &str) -> Option<i32> {
    let text = DOI_RE.replace_all(text, " ");
    let text = ARXIV_REF_RE.replace_all(&text, " ");
    let text = BARE_ARXIV_RE.replace_all(&text, " ");
    YEAR_RE.find(&text).and_then(|m| m.as_str().parse().ok())
}

/// A DOI found in text, without the punctuation that follows it in a sentence.
fn clean_doi(raw: &str) -> Option<String> {
    let mut s = raw.trim_end_matches(['.', ',', ';', ':', ']', '}', '”', '’', '\'']);
    // Keep the parentheses of DOIs such as 10.1016/S0140-6736(20)30183-5.
    while s.ends_with(')') && s.matches('(').count() < s.matches(')').count() {
        s = s[..s.len() - 1].trim_end_matches(['.', ',', ';']);
    }
    util::normalize_doi(s)
}

/// The paper's own DOI: one printed several times before the references (publishers put it
/// in every header or footer, while a cited DOI appears once there), else the first one on
/// the first pages that the reference list does not cite.
fn own_doi(body: &str, refs: &str, head: &str) -> Option<String> {
    let mut counts: Vec<(String, usize)> = vec![];
    for m in DOI_RE.find_iter(body) {
        let Some(d) = clean_doi(m.as_str()) else { continue };
        match counts.iter_mut().find(|(x, _)| *x == d) {
            Some((_, n)) => *n += 1,
            None => counts.push((d, 1)),
        }
    }
    let top = counts.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let repeated: Vec<&String> = counts.iter().filter(|(_, n)| *n == top && top >= 2).map(|(d, _)| d).collect();
    if let [only] = repeated.as_slice() {
        return Some((*only).clone());
    }
    let cited: Vec<String> = DOI_RE.find_iter(refs).filter_map(|m| clean_doi(m.as_str())).collect();
    DOI_RE.find_iter(head).filter_map(|m| clean_doi(m.as_str())).find(|d| !cited.contains(d))
}

/// The first lines of the first page that read like a title, before the abstract.
fn title(head: &str) -> String {
    let lines: Vec<&str> = head.lines().collect();
    let end = lines.iter().position(|l| ABSTRACT_RE.is_match(l)).unwrap_or(lines.len().min(15));
    let plain = |l: &str| l.chars().filter(|c| c.is_alphabetic()).count() >= 3 && !NOT_TITLE_RE.is_match(l);
    let candidate = |l: &str| {
        let words = l.split_whitespace().count();
        // A section label in capitals ("RESEARCH ARTICLE") is not a title.
        let label = words <= 3 && !l.chars().any(char::is_lowercase);
        plain(l) && words >= 2 && !label && !l.starts_with(char::is_lowercase)
    };
    let Some(start) = lines[..end].iter().position(|l| candidate(l)) else { return String::new() };
    let mut title = lines[start].to_string();
    // A title broken over two lines: the line ends mid-phrase or the next one continues it.
    if let Some(next) = lines[start + 1..end].iter().find(|l| !l.is_empty()).filter(|l| plain(l)) {
        let last = title.rsplit(' ').next().unwrap_or_default().to_lowercase();
        let continues = next.starts_with(char::is_lowercase)
            || title.ends_with([':', '-', '–'])
            || CONTINUING_WORDS.contains(&last.as_str());
        if continues {
            title = if title.ends_with('-') { format!("{title}{next}") } else { format!("{title} {next}") };
        }
    }
    util::truncate_chars(title.trim(), MAX_TITLE_CHARS)
}

/// The text between "Abstract" and the introduction or keywords.
fn abstract_text(head: &str) -> String {
    let lines: Vec<&str> = head.lines().collect();
    let Some(start) = lines.iter().position(|l| ABSTRACT_RE.is_match(l)) else { return String::new() };
    let first = ABSTRACT_RE.replace(lines[start], "").to_string();
    let mut parts = vec![first];
    for l in &lines[start + 1..] {
        if ABSTRACT_END_RE.is_match(l) {
            break;
        }
        parts.push(l.to_string());
    }
    util::truncate_chars(&join_lines(&parts), MAX_ABSTRACT_CHARS)
}

/// Joins wrapped lines, mending words hyphenated at a line break.
fn join_lines<S: AsRef<str>>(lines: &[S]) -> String {
    let mut out = String::new();
    for l in lines.iter().map(|l| l.as_ref().trim()).filter(|l| !l.is_empty()) {
        if out.ends_with('-') && l.chars().next().is_some_and(char::is_lowercase) {
            out.pop();
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(l);
    }
    out
}

/// Splits a reference list on "[n]" or "n." markers counting up from 1, else on blank
/// lines, else on lines opening with "Surname, I." after a line ending a sentence.
/// `own_doi` (the paper's, repeated in page footers) is never taken for a cited one.
fn parse_references(lines: &[&str], own_doi: Option<&str>) -> Vec<ParsedRef> {
    let entries = split_numbered(lines, &BRACKET_RE)
        .or_else(|| split_numbered(lines, &NUMBERED_RE))
        .or_else(|| split_paragraphs(lines))
        .unwrap_or_else(|| split_author_year(lines));
    entries
        .iter()
        .map(|e| join_lines(e))
        .filter(|e| e.len() >= 20)
        .take(MAX_REFS)
        .map(|e| parsed_ref(&e, own_doi))
        .collect()
}

/// Entries opened by markers 1, 2, 3, … (the marker removed). None with fewer than two.
fn split_numbered<'a>(lines: &[&'a str], marker: &Regex) -> Option<Vec<Vec<&'a str>>> {
    let mut entries: Vec<Vec<&str>> = vec![];
    for l in lines.iter().filter(|l| !l.is_empty()) {
        let next = entries.len() + 1;
        match marker.captures(l) {
            Some(c) if c[1].parse::<usize>() == Ok(next) => entries.push(vec![&l[c[0].len()..]]),
            _ => {
                if let Some(e) = entries.last_mut() {
                    e.push(l);
                }
            }
        }
    }
    (entries.len() >= 2).then_some(entries)
}

fn split_paragraphs<'a>(lines: &[&'a str]) -> Option<Vec<Vec<&'a str>>> {
    let entries: Vec<Vec<&str>> =
        lines.split(|l| l.is_empty()).filter(|p| !p.is_empty()).map(<[&str]>::to_vec).collect();
    (entries.len() >= 3).then_some(entries)
}

fn split_author_year<'a>(lines: &[&'a str]) -> Vec<Vec<&'a str>> {
    let mut entries: Vec<Vec<&str>> = vec![];
    for l in lines.iter().filter(|l| !l.is_empty()) {
        let ends_sentence = entries.last().and_then(|e| e.last()).is_some_and(|p| p.ends_with('.'));
        match entries.last_mut() {
            Some(e) if !(ends_sentence && AUTHOR_START_RE.is_match(l)) => e.push(l),
            _ => entries.push(vec![l]),
        }
    }
    entries
}

fn parsed_ref(raw: &str, own_doi: Option<&str>) -> ParsedRef {
    let doi = DOI_RE.find_iter(raw).filter_map(|m| clean_doi(m.as_str())).find(|d| Some(d.as_str()) != own_doi);
    let arxiv_id = ARXIV_REF_RE.captures(raw).map(|c| util::strip_arxiv_version(&c[1]).to_string());
    let title = if doi.is_some() || arxiv_id.is_some() { None } else { guess_title(raw) };
    ParsedRef { raw: util::truncate_chars(raw, MAX_REF_CHARS), doi, arxiv_id, title, year: year_in(raw) }
}

/// A low-confidence title: quoted text, else the sentence after "(2020).", else the first
/// sentence of several words after the author list.
fn guess_title(raw: &str) -> Option<String> {
    let found =
        QUOTED_RE.captures(raw).or_else(|| AFTER_YEAR_RE.captures(raw)).map(|c| c[1].to_string()).or_else(|| {
            raw.split(". ")
                .skip(1)
                .find(|s| {
                    let words: Vec<&str> = s.split_whitespace().collect();
                    words.len() >= 4
                        && words.iter().filter(|w| w.trim_end_matches([',', '.']).len() <= 2).count() * 2 < words.len()
                })
                .map(str::to_string)
        })?;
    let t = found.trim().trim_end_matches(['.', ',']).trim();
    (t.split_whitespace().count() >= 2).then(|| util::truncate_chars(t, MAX_TITLE_CHARS))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARXIV_PAPER: &str = "\
arXiv:2401.01234v2 [cs.LG] 3 Jan 2024
Sparse Attention for Long Documents
Ada Lovelace, Alan Turing
University of Somewhere
ada@example.org
Abstract
We study sparse atten-
tion for long inputs.
It is fast.
1 Introduction
Transformers are everywhere. See arXiv:1706.03762 for the original.
References
[1] A. Vaswani et al. Attention is all you need. arXiv preprint arXiv:1706.03762v5, 2017.
[2] J. Devlin, M. Chang, K. Lee, and K. Toutanova, “BERT: Pre-training of deep bidirectional
transformers for language understanding,” in NAACL, 2019.
[3] T. Brown et al. Language models are few-shot learners. NeurIPS, 2020. doi:10.5555/3495724.3495883.";

    #[test]
    fn reads_an_arxiv_preprint() {
        let m = parse(ARXIV_PAPER);
        assert_eq!(m.arxiv_id.as_deref(), Some("2401.01234"));
        assert_eq!(m.doi, None, "a cited DOI in the references is not the paper's own");
        assert_eq!(m.title, "Sparse Attention for Long Documents");
        assert_eq!(m.abstract_text, "We study sparse attention for long inputs. It is fast.");
        assert_eq!(m.year, Some(2024));
        let r = &m.references;
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].arxiv_id.as_deref(), Some("1706.03762"));
        assert_eq!(r[0].year, Some(2017));
        assert!(r[0].raw.starts_with("A. Vaswani"));
        assert_eq!(
            r[1].title.as_deref(),
            Some("BERT: Pre-training of deep bidirectional transformers for language understanding")
        );
        assert_eq!(r[2].doi.as_deref(), Some("10.5555/3495724.3495883"));
        assert_eq!(r[2].title, None);
    }

    #[test]
    fn prefers_the_doi_repeated_in_footers() {
        let page = |n: u32| {
            format!("Page text {n}.\nJournal of Things 12 (2021) 1–9. https://doi.org/10.1016/j.things.2021.100{n}\n")
        };
        let footer = "https://doi.org/10.1016/j.jth.2021.04.007";
        let text = format!(
            "Cited first: Smith (doi:10.1000/cited.one).\nA Study of Things\n{footer}\n\nAbstract\nThings.\n{}\n{footer}\nMore text.\n{footer}\nReferences\n1. Smith, J. A cited work. doi:10.1000/cited.one.\n2. Doe, A. Another cited work about things. https://doi.org/10.1000/(cited)two).",
            page(1)
        );
        let text = format!("{text}\nPage footer {footer}\n3. Roe, B. A third cited work, with no DOI. 2020.");
        let m = parse(&text);
        assert_eq!(m.doi.as_deref(), Some("10.1016/j.jth.2021.04.007"));
        assert_eq!(m.title, "A Study of Things");
        assert_eq!(m.references.len(), 3);
        assert_eq!(m.references[2].doi, None, "the footer is not a cited DOI");
        assert_eq!(m.references[0].doi.as_deref(), Some("10.1000/cited.one"));
        assert_eq!(m.references[1].doi.as_deref(), Some("10.1000/(cited)two"));
        // Without repeats, the first DOI before the references.
        let once = "Title Words Here\nhttps://doi.org/10.1145/3292500.3330701.\nAbstract\nText.";
        assert_eq!(parse(once).doi.as_deref(), Some("10.1145/3292500.3330701"));
    }

    #[test]
    fn a_doi_cited_in_the_body_and_the_references_is_not_the_papers_own() {
        let text = "A Study of Things\nAbstract\nAs shown by Smith (doi:10.1000/cited.one), things matter.\n\
            1 Introduction\nMore text.\nReferences\n1. Smith, J. A cited work about things. doi:10.1000/cited.one.\n\
            2. Doe, A. Another cited work about things, 2019.";
        let m = parse(text);
        assert_eq!(m.doi, None);
        assert_eq!(m.references[0].doi.as_deref(), Some("10.1000/cited.one"), "still a cited DOI");
    }

    #[test]
    fn splits_numbered_and_author_year_lists() {
        let numbered = "Body.\nREFERENCES\n1. Smith, J. (2020). Learning to rank papers. Journal of X, 3, 1-10.\n\
            2. Doe, A. and Roe, B. (2018). Graphs of citations at scale. In Proc. Y.\n\
            continued over 3 lines.\n3. Short.";
        let refs = parse(numbered).references;
        assert_eq!(refs.len(), 2, "too-short entries are dropped");
        assert_eq!(refs[0].title.as_deref(), Some("Learning to rank papers"));
        assert_eq!(refs[1].year, Some(2018));
        assert!(refs[1].raw.ends_with("continued over 3 lines."));

        let author_year = "Body.\nBibliography\nSmith, J., and Doe, A. 2020. Learning to rank papers\n\
            for readers. In Proc. X.\nZhou, Y. 2019. A survey of citation graphs in practice. Journal Z.";
        let refs = parse(author_year).references;
        assert_eq!(refs.len(), 2);
        assert!(refs[0].raw.contains("for readers"));
        assert_eq!(refs[1].year, Some(2019));

        // The last heading wins and numbers must count up: "12." inside an entry is no marker.
        let bracketed = "See the references section.\nReferences\nnot a list\n2 Method\nReferences\n[1] Kim, H. Deep nets for things at scale, pp.\n12. 2021.\n[2] Lee, S. Another long reference entry, 2022.";
        let refs = parse(bracketed).references;
        assert_eq!(refs.len(), 2);
        assert!(refs[0].raw.ends_with("pp. 12. 2021."));
    }

    #[test]
    fn joins_a_title_broken_over_two_lines() {
        let m = parse("Learning to Rank Papers for\nBusy Readers\nAda Lovelace\nAbstract\nText.");
        assert_eq!(m.title, "Learning to Rank Papers for Busy Readers");
        let m = parse("Systematics of bats of the genus Rhynchonycteris (Chiroptera:\n\nEmballonuridae)\nAbstract\nX.");
        assert_eq!(m.title, "Systematics of bats of the genus Rhynchonycteris (Chiroptera: Emballonuridae)");
        assert_eq!(parse("Learning to Rank Papers\nAda Lovelace\nAbstract\nText.").title, "Learning to Rank Papers");
        // An arXiv id is not a year; the stamp's date is.
        let m = parse("Intro cites 2012.\narXiv:2001.01234v1 [cs.CL] 5 Jan 2020\nSome Title Here\nAbstract\nX.");
        assert_eq!(m.year, Some(2020));
        assert_eq!(parse("Plain 2001.01234 text 2019\nSome Title Here").year, Some(2019));
        // Licence notes, section labels and their wrapped lines are skipped.
        let m = parse(
            "RESEARCH ARTICLE\nGoogle hereby grants permission to reproduce the tables in journalistic or\n\
             scholarly works.\nAttention Is All You Need\nAbstract\nX.",
        );
        assert_eq!(m.title, "Attention Is All You Need");
    }

    #[test]
    fn handles_text_without_structure() {
        let m = parse("Just some words without any headings at all, nothing else here.");
        assert_eq!((m.doi, m.arxiv_id, m.references.len()), (None, None, 0));
        assert_eq!(m.abstract_text, "");
        assert_eq!(m.title, "Just some words without any headings at all, nothing else here.");
    }
}

//! Renders items into a [`Message`] in plain text, Markdown and Telegram-style HTML.
//!
//! The user's `MessageTemplate.item_line` drives the layout. With the stock template, digests
//! (more than one item) use a compact numbered layout with score badges instead.

use crate::models::{Item, MessageTemplate};

use super::escape;
use super::rules::scores;
use super::Message;

/// Longest abstract excerpt used as a fallback TL;DR.
const ABSTRACT_TLDR_CHARS: usize = 280;
/// Shown in place of a missing score.
const NO_SCORE: &str = "–";

/// Structured data about one item, for channels with rich layouts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageItem {
    pub title: String,
    pub url: String,
    pub source: String,
    pub value: Option<u8>,
    pub risk: Option<u8>,
    /// "must-read" | "skim" | "skip", or empty.
    pub priority: String,
    pub tldr: String,
    pub published: Option<String>,
}

impl MessageItem {
    pub fn from_item(item: &Item) -> Self {
        let (value, risk) = match scores(item) {
            Some((v, r)) => (Some(v), Some(r)),
            None => (item.value, item.risk),
        };
        let priority = item
            .analysis
            .as_ref()
            .map(|a| a.read_priority.clone())
            .filter(|p| !p.is_empty())
            .or_else(|| item.priority.clone())
            .unwrap_or_default();
        let source =
            if item.source_label.trim().is_empty() { item.source_kind.clone() } else { item.source_label.clone() };
        let title = escape::collapse_ws(&item.title);
        Self {
            title: if title.is_empty() { "(untitled)".into() } else { title },
            url: item.url.trim().to_string(),
            source: source.trim().to_string(),
            value,
            risk,
            priority,
            tldr: tldr(item),
            published: item.published.clone(),
        }
    }

    /// Compact score badge, e.g. "V 82 · R 15".
    pub fn badge(&self) -> String {
        format!("V {} · R {}", score(self.value), score(self.risk))
    }
}

fn score(s: Option<u8>) -> String {
    s.map(|v| v.to_string()).unwrap_or_else(|| NO_SCORE.into())
}

/// analysis.tldr, else triage.one_liner, else the truncated abstract.
fn tldr(item: &Item) -> String {
    let analysis = item.analysis.as_ref().map(|a| a.tldr.trim()).filter(|s| !s.is_empty());
    let triage = item.triage.as_ref().map(|t| t.one_liner.trim()).filter(|s| !s.is_empty());
    match analysis.or(triage) {
        Some(s) => escape::collapse_ws(s),
        None => escape::truncate(&escape::collapse_ws(&item.abstract_text), ABSTRACT_TLDR_CHARS),
    }
}

// ------------------------------------------------------------------ templates

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Var {
    Topic,
    Count,
    Title,
    Value,
    Risk,
    Priority,
    Tldr,
    Url,
    Source,
    Badge,
}

impl Var {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "topic" => Var::Topic,
            "count" => Var::Count,
            "title" => Var::Title,
            "value" => Var::Value,
            "risk" => Var::Risk,
            "priority" => Var::Priority,
            "tldr" => Var::Tldr,
            "url" => Var::Url,
            "source" => Var::Source,
            "badge" => Var::Badge,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Seg<'a> {
    Lit(&'a str),
    Var(Var),
}

/// Splits one template line into literal text and known placeholders. Unknown `{...}`
/// sequences stay literal.
fn parse_line(line: &str) -> Vec<Seg<'_>> {
    let mut segs = Vec::new();
    let mut rest = line;
    let mut lit_start = 0usize;
    let mut offset = 0usize;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let var = after.find('}').and_then(|close| Var::parse(&after[..close]).map(|v| (v, close)));
        match var {
            Some((v, close)) => {
                let abs_open = offset + open;
                if abs_open > lit_start {
                    segs.push(Seg::Lit(&line[lit_start..abs_open]));
                }
                segs.push(Seg::Var(v));
                let consumed = open + 1 + close + 1;
                offset += consumed;
                lit_start = offset;
                rest = &rest[consumed..];
            }
            None => {
                offset += open + 1;
                rest = &rest[open + 1..];
            }
        }
    }
    if lit_start < line.len() {
        segs.push(Seg::Lit(&line[lit_start..]));
    }
    segs
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Text,
    Markdown,
    Html,
}

impl Format {
    fn lit(self, s: &str) -> String {
        match self {
            Format::Html => escape::html(s),
            // Literal template text may carry the user's own Markdown.
            Format::Text | Format::Markdown => s.to_string(),
        }
    }

    fn value(self, s: &str) -> String {
        match self {
            Format::Text => s.to_string(),
            Format::Markdown => escape::markdown(s),
            Format::Html => escape::html(s),
        }
    }

    fn title(self, title: &str, url: &str) -> String {
        match (self, url.is_empty()) {
            (Format::Text, _) => title.to_string(),
            (Format::Markdown, true) => format!("**{}**", escape::markdown(title)),
            (Format::Markdown, false) => {
                format!("**[{}]({})**", escape::markdown(title), escape::markdown_url(url))
            }
            (Format::Html, true) => format!("<b>{}</b>", escape::html(title)),
            (Format::Html, false) => {
                format!("<b><a href=\"{}\">{}</a></b>", escape::html(url), escape::html(title))
            }
        }
    }

    fn url(self, url: &str) -> String {
        if url.is_empty() {
            return String::new();
        }
        match self {
            Format::Text => url.to_string(),
            Format::Markdown if url.contains(|c: char| c.is_whitespace() || c == '<' || c == '>') => {
                escape::markdown(url)
            }
            Format::Markdown => format!("<{url}>"),
            Format::Html => format!("<a href=\"{0}\">{0}</a>", escape::html(url)),
        }
    }

    fn code(self, s: &str) -> String {
        match self {
            Format::Text => s.to_string(),
            Format::Markdown => format!("`{s}`"),
            Format::Html => format!("<code>{}</code>", escape::html(s)),
        }
    }

    fn number(self, n: usize) -> String {
        match self {
            Format::Html => format!("<b>{n}.</b> "),
            Format::Text | Format::Markdown => format!("{n}. "),
        }
    }

    /// Joins lines of one block. Markdown needs explicit hard breaks.
    fn line_break(self) -> &'static str {
        match self {
            Format::Markdown => "  \n",
            Format::Text | Format::Html => "\n",
        }
    }
}

struct Vars<'a> {
    topic: &'a str,
    count: usize,
    item: Option<&'a MessageItem>,
}

fn render_var(var: Var, fmt: Format, vars: &Vars) -> String {
    let item = vars.item;
    match var {
        Var::Topic => fmt.value(vars.topic),
        Var::Count => vars.count.to_string(),
        Var::Title => item.map(|i| fmt.title(&i.title, &i.url)).unwrap_or_default(),
        Var::Value => item.map(|i| score(i.value)).unwrap_or_default(),
        Var::Risk => item.map(|i| score(i.risk)).unwrap_or_default(),
        Var::Priority => item.map(|i| fmt.value(&i.priority)).unwrap_or_default(),
        Var::Tldr => item.map(|i| fmt.value(&i.tldr)).unwrap_or_default(),
        Var::Url => item.map(|i| fmt.url(&i.url)).unwrap_or_default(),
        Var::Source => item.map(|i| fmt.value(&i.source)).unwrap_or_default(),
        Var::Badge => item.map(|i| fmt.code(&i.badge())).unwrap_or_default(),
    }
}

/// Renders a multi-line template. Lines left empty because their placeholders had no value
/// are dropped, and " · " separators around empty values are tidied up.
fn render_lines(template: &str, fmt: Format, vars: &Vars) -> Vec<String> {
    let mut out = Vec::new();
    for line in template.lines() {
        let segs = parse_line(line);
        let has_var = segs.iter().any(|s| matches!(s, Seg::Var(_)));
        let rendered: String = segs
            .iter()
            .map(|s| match s {
                Seg::Lit(l) => fmt.lit(l),
                Seg::Var(v) => render_var(*v, fmt, vars),
            })
            .collect();
        let rendered = if has_var { tidy_separators(&rendered) } else { rendered };
        if has_var && rendered.trim().is_empty() {
            continue;
        }
        out.push(rendered.trim_end().to_string());
    }
    out
}

fn tidy_separators(line: &str) -> String {
    if !line.contains(" · ") && !line.trim_end().ends_with(" ·") {
        return line.to_string();
    }
    line.split(" · ").map(|p| p.trim_end_matches(" ·")).filter(|p| !p.trim().is_empty()).collect::<Vec<_>>().join(" · ")
}

/// Stock digest layouts, used when the user kept the default item line.
fn digest_template(fmt: Format) -> &'static str {
    match fmt {
        Format::Text => "{title}\n{badge} · {source} · {priority}\n{tldr}\n{url}",
        Format::Markdown | Format::Html => "{title}\n{badge} · {source} · {priority}\n{tldr}",
    }
}

fn render_body(template: &MessageTemplate, fmt: Format, topic: &str, items: &[MessageItem]) -> String {
    let count = items.len();
    if count == 1 {
        let vars = Vars { topic, count, item: Some(&items[0]) };
        return render_lines(&template.item_line, fmt, &vars).join(fmt.line_break());
    }
    let stock = template.item_line == MessageTemplate::default().item_line;
    let line_tpl = if stock { digest_template(fmt) } else { template.item_line.as_str() };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let vars = Vars { topic, count, item: Some(item) };
            let lines = render_lines(line_tpl, fmt, &vars);
            lines
                .iter()
                .enumerate()
                .map(|(n, l)| if n == 0 { format!("{}{l}", fmt.number(i + 1)) } else { format!("   {l}") })
                .collect::<Vec<_>>()
                .join(fmt.line_break())
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn render_title(template: &MessageTemplate, topic: &str, items: &[MessageItem]) -> String {
    let vars = Vars { topic, count: items.len(), item: if items.len() == 1 { items.first() } else { None } };
    let title = render_lines(&template.title, Format::Text, &vars).join(" ");
    let title = escape::collapse_ws(&title);
    if title.is_empty() {
        format!("Scout · {topic}")
    } else {
        title
    }
}

pub(crate) fn build_message(template: &MessageTemplate, topic_name: &str, items: &[Item]) -> Message {
    let items: Vec<MessageItem> = items.iter().map(MessageItem::from_item).collect();
    build_from_items(template, topic_name, items)
}

fn build_from_items(template: &MessageTemplate, topic: &str, items: Vec<MessageItem>) -> Message {
    let url = match items.as_slice() {
        [only] if !only.url.is_empty() => Some(only.url.clone()),
        _ => None,
    };
    Message {
        title: render_title(template, topic, &items),
        text: render_body(template, Format::Text, topic, &items),
        markdown: render_body(template, Format::Markdown, topic, &items),
        html: render_body(template, Format::Html, topic, &items),
        url,
        item_count: items.len(),
        topic: topic.to_string(),
        items,
    }
}

pub(crate) fn test_message() -> Message {
    let item = MessageItem {
        title: "Scout test notification".into(),
        url: "https://github.com/scout-app/scout".into(),
        source: "Scout".into(),
        value: Some(82),
        risk: Some(15),
        priority: "must-read".into(),
        tldr: "If you can read this, the channel is set up correctly.".into(),
        published: None,
    };
    let mut msg = build_from_items(&MessageTemplate::default(), "Test", vec![item]);
    msg.title = "Scout · test notification".into();
    msg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Analysis, Triage};

    fn item(title: &str, value: u8, risk: u8, tldr: &str, url: &str) -> Item {
        Item {
            title: title.into(),
            url: url.into(),
            source_label: "arXiv".into(),
            triage: Some(Triage { value, risk, one_liner: tldr.into(), ..Default::default() }),
            ..Default::default()
        }
    }

    #[test]
    fn parses_known_and_unknown_placeholders() {
        let segs = parse_line("a {title} {nope} {url}}");
        assert_eq!(
            segs,
            vec![Seg::Lit("a "), Seg::Var(Var::Title), Seg::Lit(" {nope} "), Seg::Var(Var::Url), Seg::Lit("}")]
        );
        assert_eq!(parse_line("{{count}"), vec![Seg::Lit("{"), Seg::Var(Var::Count)]);
    }

    #[test]
    fn tldr_prefers_analysis_then_triage_then_abstract() {
        let mut it = Item { abstract_text: "word ".repeat(200), ..Default::default() };
        let t = tldr(&it);
        assert!(t.ends_with('…') && t.chars().count() <= ABSTRACT_TLDR_CHARS);
        it.triage = Some(Triage { one_liner: "triage line".into(), ..Default::default() });
        assert_eq!(tldr(&it), "triage line");
        it.analysis = Some(Analysis { tldr: "analysis tldr".into(), ..Default::default() });
        assert_eq!(tldr(&it), "analysis tldr");
    }

    #[test]
    fn single_item_uses_template() {
        let msg = build_message(
            &MessageTemplate::default(),
            "RISC-V",
            &[item("Fast <cores> & *caches*", 82, 15, "A tldr", "https://x.org/a")],
        );
        assert_eq!(msg.title, "Scout · RISC-V: 1 new");
        assert_eq!(msg.url.as_deref(), Some("https://x.org/a"));
        assert_eq!(msg.item_count, 1);
        assert_eq!(msg.text, "Fast <cores> & *caches*\nValue 82 · Risk 15 · arXiv\nA tldr\nhttps://x.org/a");
        assert!(msg
            .html
            .starts_with("<b><a href=\"https://x.org/a\">Fast &lt;cores&gt; &amp; *caches*</a></b>\nValue 82"));
        assert!(msg.markdown.starts_with(r"**[Fast \<cores\> & \*caches\*](https://x.org/a)**  "));
        assert!(msg.markdown.ends_with("<https://x.org/a>"));
    }

    #[test]
    fn empty_placeholders_drop_lines() {
        let msg = build_message(&MessageTemplate::default(), "T", &[item("Title", 70, 20, "", "")]);
        assert_eq!(msg.text, "Title\nValue 70 · Risk 20 · arXiv");
        assert_eq!(msg.url, None);
    }

    #[test]
    fn digest_uses_numbered_badged_layout() {
        let items = [item("One", 82, 15, "First", "https://a"), item("Two", 61, 40, "Second", "")];
        let msg = build_message(&MessageTemplate::default(), "T", &items);
        assert_eq!(msg.title, "Scout · T: 2 new");
        assert_eq!(msg.url, None);
        assert_eq!(
            msg.text,
            "1. One\n   V 82 · R 15 · arXiv\n   First\n   https://a\n\n2. Two\n   V 61 · R 40 · arXiv\n   Second"
        );
        assert!(msg
            .html
            .contains("<b>1.</b> <b><a href=\"https://a\">One</a></b>\n   <code>V 82 · R 15</code> · arXiv"));
        assert!(msg.markdown.contains("2. **Two**  \n   `V 61 · R 40` · arXiv  \n   Second"));
        assert_eq!(msg.items.len(), 2);
    }

    #[test]
    fn custom_template_applies_to_digests() {
        let tpl = MessageTemplate { title: "{count} for {topic}".into(), item_line: "{title} ({value}/{risk})".into() };
        let items = [item("A", 1, 2, "", ""), item("B", 3, 4, "", "")];
        let msg = build_message(&tpl, "News", &items);
        assert_eq!(msg.title, "2 for News");
        assert_eq!(msg.text, "1. A (1/2)\n\n2. B (3/4)");
    }

    #[test]
    fn single_item_title_can_use_item_placeholders() {
        let tpl = MessageTemplate { title: "{topic}: {title}".into(), ..Default::default() };
        let msg = build_message(&tpl, "T", &[item("Paper", 1, 2, "", "")]);
        assert_eq!(msg.title, "T: Paper");
    }

    #[test]
    fn missing_scores_render_dash() {
        let msg = build_message(&MessageTemplate::default(), "T", &[Item { title: "X".into(), ..Default::default() }]);
        assert!(msg.text.contains("Value – · Risk –"));
    }
}

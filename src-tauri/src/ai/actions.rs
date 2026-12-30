//! What an answer does on the document the reader has open beside it: the block the model may
//! end its answer with (see `prompts::ask_system`), taken out of the text and checked. Scout's
//! reader then finds each passage by its words; nothing here touches the document.

use serde_json::{json, Value};

use super::diagram;
use crate::models::DocAction;

const OPEN: &str = "<document_actions>";
const CLOSE: &str = "</document_actions>";
/// Actions kept of one answer.
pub const MAX_ACTIONS: usize = 12;
const MAX_QUOTE_CHARS: usize = 1500;
const MAX_UNTIL_CHARS: usize = 300;
const MAX_NOTE_CHARS: usize = 600;

/// An answer as the reader sees it, and what it does on the document. A block that is cut off
/// (the answer hit its length limit) gives the actions that were complete.
pub fn split(answer: &str) -> (String, Vec<DocAction>) {
    let mut text = String::new();
    let mut actions: Vec<DocAction> = vec![];
    let mut rest = answer;
    while let Some(at) = find(rest, OPEN) {
        text.push_str(without_fence_end(&rest[..at]));
        let body = &rest[at + OPEN.len()..];
        let (body, after) = match find(body, CLOSE) {
            Some(end) => (&body[..end], &body[end + CLOSE.len()..]),
            None => (body, ""),
        };
        for a in parse(body) {
            if actions.len() < MAX_ACTIONS && !actions.contains(&a) {
                actions.push(a);
            }
        }
        rest = without_fence_start(after);
    }
    text.push_str(rest);
    (text.trim().to_string(), actions)
}

/// The block as the model wrote it, to show it its own earlier turns.
pub fn block(actions: &[DocAction]) -> String {
    let mut s = String::from(OPEN);
    for a in actions {
        let mut o = json!({ "do": a.kind });
        if let Some(p) = a.page {
            o["page"] = json!(p);
        }
        let said =
            [("quote", &a.quote), ("until", &a.until), ("target", &a.target), ("color", &a.color), ("note", &a.note)];
        for (key, v) in said {
            if !v.is_empty() {
                o[key] = json!(v);
            }
        }
        if let Some(d) = &a.diagram {
            diagram::spec_json(d, &mut o);
        }
        s.push('\n');
        s.push_str(&o.to_string());
    }
    s.push('\n');
    s.push_str(CLOSE);
    s
}

/// Where a tag starts, whatever its case.
fn find(s: &str, tag: &str) -> Option<usize> {
    s.to_ascii_lowercase().find(tag)
}

/// A model may put the block in a code fence: the fence is not part of the answer.
fn without_fence_end(s: &str) -> &str {
    let t = s.trim_end();
    let last = t.rfind('\n').map_or(t, |i| &t[i + 1..]);
    match last.trim().strip_prefix("```") {
        Some(language) if language.chars().all(|c| c.is_ascii_alphanumeric()) => &t[..t.len() - last.len()],
        _ => s,
    }
}

fn without_fence_start(s: &str) -> &str {
    let t = s.trim_start();
    t.strip_prefix("```").unwrap_or(s)
}

/// The actions of a block: an object on each line, or one array of them. An object may also
/// run over several lines (a diagram is long); what follows one that is cut off or miswritten
/// is still read line by line.
fn parse(body: &str) -> Vec<DocAction> {
    if let Ok(Value::Array(list)) = serde_json::from_str::<Value>(body.trim()) {
        return list.iter().filter_map(action).collect();
    }
    let mut values = vec![];
    let mut stream = serde_json::Deserializer::from_str(body).into_iter::<Value>();
    let mut read = 0;
    while let Some(Ok(v)) = stream.next() {
        values.push(v);
        read = stream.byte_offset();
    }
    let rest = body[read..].lines().map(|l| l.trim().trim_end_matches(','));
    values.extend(rest.filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    values.iter().filter_map(action).collect()
}

fn one_line(v: Option<&Value>, max: usize) -> String {
    let s = v.and_then(Value::as_str).unwrap_or_default();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// One action, or None for one that names nothing Scout can do.
fn action(v: &Value) -> Option<DocAction> {
    let kind = v.get("do").or(v.get("action")).and_then(Value::as_str)?.trim().to_ascii_lowercase();
    let kind = match kind.as_str() {
        "show" | "point" | "goto" | "go" => "show",
        "highlight" => "highlight",
        "underline" => "underline",
        "strike" | "strikethrough" | "strikeout" | "cross" => "strike",
        "box" | "frame" => "box",
        "circle" | "ellipse" | "encircle" => "circle",
        "arrow" => "arrow",
        "note" | "comment" => "note",
        "diagram" | "draw" | "sketch" | "drawing" | "chart" => "diagram",
        _ => return None,
    };
    // A diagram is drawn at once, so that what is wrong with it is known with the answer.
    let described = if kind == "diagram" { diagram::spec(v) } else { None };
    let drawing = described.as_ref().map(diagram::lay_out);
    let target = match one_line(v.get("target"), 20).to_ascii_lowercase().as_str() {
        "figure" | "fig" | "image" | "chart" | "plot" | "diagram" => "figure",
        "table" => "table",
        "equation" | "formula" => "equation",
        _ => "",
    };
    let page = v
        .get("page")
        .and_then(|p| p.as_u64().or_else(|| p.as_str().and_then(|s| s.trim().parse().ok())))
        .and_then(|p| u32::try_from(p).ok())
        .filter(|p| *p > 0);
    let color = one_line(v.get("color").or(v.get("colour")), 20).to_ascii_lowercase();
    let a = DocAction {
        kind: kind.into(),
        page,
        quote: one_line(v.get("quote"), MAX_QUOTE_CHARS),
        until: one_line(v.get("until"), MAX_UNTIL_CHARS),
        target: target.into(),
        color: if matches!(color.as_str(), "yellow" | "green" | "blue" | "pink" | "purple") {
            color
        } else {
            String::new()
        },
        note: v.get("note").and_then(Value::as_str).unwrap_or_default().trim().chars().take(MAX_NOTE_CHARS).collect(),
        diagram: described,
        drawing,
    };
    let ok = match kind {
        "show" => a.page.is_some() || !a.quote.is_empty(),
        "note" => !a.note.is_empty(),
        "diagram" => a.diagram.is_some(),
        _ => !a.quote.is_empty(),
    };
    ok.then_some(a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn act(kind: &str, page: u32, quote: &str) -> DocAction {
        DocAction { kind: kind.into(), page: Some(page), quote: quote.into(), ..Default::default() }
    }

    #[test]
    fn the_block_is_taken_out_of_the_answer() {
        let (text, actions) = split(
            "The result is in the fourth section [p. 4].\n\n<document_actions>\n\
             {\"do\":\"show\",\"page\":4,\"quote\":\"the  effect holds\\nin all three conditions\"}\n\
             {\"do\":\"highlight\",\"page\":\"2\",\"quote\":\"We measure one thing\",\"until\":\"a commercial reference.\",\"color\":\"Green\",\"note\":\" The method. \"}\n\
             </document_actions>",
        );
        assert_eq!(text, "The result is in the fourth section [p. 4].");
        assert_eq!(actions[0], act("show", 4, "the effect holds in all three conditions"));
        assert_eq!(
            actions[1],
            DocAction {
                until: "a commercial reference.".into(),
                color: "green".into(),
                note: "The method.".into(),
                ..act("highlight", 2, "We measure one thing")
            }
        );
        assert_eq!(actions.len(), 2);
        // An answer without a block is left as it is.
        assert_eq!(split("  Nothing to do. "), ("Nothing to do.".to_string(), vec![]));
    }

    #[test]
    fn a_block_is_read_however_it_was_written() {
        // In a code fence, as one array, with text after it, with words Scout also takes.
        let (text, actions) = split(
            "Here.\n```json\n<DOCUMENT_ACTIONS>\n[{\"action\":\"point\",\"page\":7},\n {\"do\":\"frame\",\"page\":7,\"quote\":\"Table 2\",\"colour\":\"blue\"}]\n</document_actions>\n```\nAnything else?",
        );
        assert_eq!(text, "Here.\n\nAnything else?");
        assert_eq!(actions[0], DocAction { kind: "show".into(), page: Some(7), ..Default::default() });
        assert_eq!(actions[1], DocAction { color: "blue".into(), ..act("box", 7, "Table 2") });

        // Cut off by the length limit: the lines that were whole count.
        let (text, actions) = split(
            "Marked.\n<document_actions>\n{\"do\":\"underline\",\"page\":1,\"quote\":\"first\"},\n{\"do\":\"underline\",\"page\":1,\"quo",
        );
        assert_eq!((text.as_str(), actions), ("Marked.", vec![act("underline", 1, "first")]));
    }

    #[test]
    fn what_makes_no_sense_is_dropped() {
        let line = |v: &str| split(&format!("x\n<document_actions>\n{v}\n</document_actions>")).1;
        assert!(line(r#"{"do":"erase","page":1,"quote":"everything"}"#).is_empty(), "nothing Scout does");
        assert!(line(r#"{"do":"highlight","page":1}"#).is_empty(), "a mark on nothing");
        assert!(line(r#"{"do":"show"}"#).is_empty(), "nowhere to go");
        assert!(line(r#"{"do":"note","page":2}"#).is_empty(), "an empty note");
        assert!(line("not json").is_empty());
        let kept = line(r#"{"do":"note","page":0,"note":"Check the units.","color":"red"}"#);
        assert_eq!(kept, [DocAction { kind: "note".into(), note: "Check the units.".into(), ..Default::default() }]);
        // The same action twice counts once, and there is a limit to how many.
        let many: String =
            (0..40).map(|i| format!("{{\"do\":\"highlight\",\"page\":1,\"quote\":\"passage {}\"}}\n", i / 2)).collect();
        assert_eq!(line(&many).len(), MAX_ACTIONS);
        assert_eq!(line(&many)[1].quote, "passage 1");
        let long = line(&format!(r#"{{"do":"box","page":1,"quote":"{}"}}"#, "é".repeat(4000)));
        assert_eq!(long[0].quote.chars().count(), MAX_QUOTE_CHARS);
    }

    #[test]
    fn a_figure_a_table_or_an_equation_can_be_meant_as_a_whole() {
        let line = |v: &str| split(&format!("x\n<document_actions>\n{v}\n</document_actions>")).1;
        let fig = line(r#"{"do":"circle","page":3,"quote":"Figure 2","target":"Figure"}"#);
        assert_eq!(fig, [DocAction { target: "figure".into(), ..act("circle", 3, "Figure 2") }]);
        let eq = line(r#"{"do":"arrow","page":5,"quote":"(4)","target":"formula"}"#);
        assert_eq!(eq, [DocAction { target: "equation".into(), ..act("arrow", 5, "(4)") }]);
        let words = line(r#"{"do":"strikethrough","page":5,"quote":"an old claim","target":"paragraph"}"#);
        assert_eq!(words, [act("strike", 5, "an old claim")]);
        assert!(block(&fig).contains(r#""target":"figure""#));
        assert_eq!(split(&format!("Done.\n{}", block(&eq))).1, eq);
    }

    #[test]
    fn a_diagram_is_described_in_the_block_and_drawn_at_once() {
        // Written over several lines, as a model may, between two actions on one line each.
        let (text, actions) = split(
            "Here is how the parts connect.\n<document_actions>\n{\"do\":\"show\",\"page\":3}\n{\"do\": \"diagram\", \"page\": 3,\n \"title\": \"The parts\",\n \"nodes\": [{\"id\": \"a\", \"text\": \"Encoder\"},\n  {\"id\": \"b\", \"text\": \"Decoder\", \"shape\": \"round\"}],\n \"edges\": [{\"from\": \"a\", \"to\": \"b\", \"label\": \"memory\"}]}\n{\"do\":\"note\",\"page\":3,\"note\":\"See the diagram.\"}\n</document_actions>",
        );
        assert_eq!(text, "Here is how the parts connect.");
        assert_eq!(actions.iter().map(|a| a.kind.as_str()).collect::<Vec<_>>(), ["show", "diagram", "note"]);
        let d = &actions[1];
        let (described, drawn) = (d.diagram.as_ref().unwrap(), d.drawing.as_ref().unwrap());
        assert_eq!(
            (d.page, described.title.as_str(), described.nodes.len(), described.edges.len()),
            (Some(3), "The parts", 2, 1)
        );
        assert_eq!((drawn.blocks, drawn.connectors, drawn.problems.len()), (2, 1, 0));
        assert!(drawn.shapes.iter().any(|s| s.kind == "round" && s.text == "Decoder"));
        // The model sees its own description again, not Scout's drawing of it.
        let written = block(&actions);
        assert!(
            written.contains("\"nodes\":[{") && written.contains("\"do\":\"diagram\"") && !written.contains("shapes")
        );
        assert_eq!(split(&format!("x\n{written}")).1, actions);
        // A diagram of nothing is no action; one that names missing blocks is drawn and says so.
        let line = |v: &str| split(&format!("x\n<document_actions>\n{v}\n</document_actions>")).1;
        assert!(line(r#"{"do":"diagram","page":1,"title":"Nothing"}"#).is_empty());
        let odd = line(r#"{"do":"draw","nodes":[{"id":"a","text":"Alone"}],"edges":[{"from":"a","to":"b"}]}"#);
        assert_eq!(odd[0].drawing.as_ref().unwrap().problems.len(), 1);
    }

    #[test]
    fn the_block_reads_back_as_written() {
        let actions = vec![
            act("show", 4, "the \"main\" result"),
            DocAction { kind: "note".into(), note: "Check.".into(), ..Default::default() },
        ];
        let written = block(&actions);
        assert!(written.starts_with("<document_actions>\n{\"do\":\"show\""), "{written}");
        assert!(!written.contains("until") && !written.contains("color"));
        assert_eq!(split(&format!("Done.\n\n{written}")), ("Done.".to_string(), actions));
    }
}

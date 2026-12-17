//! Tidies the briefing that opens a digest into short plain-text lines.

/// Lines and characters kept of a briefing.
pub const MAX_LINES: usize = 8;
pub const MAX_CHARS: usize = 1200;

/// Plain text with one sentence group or bullet per line ("- " bullets), or None when nothing
/// is left. Markdown emphasis, heading marks and a "Briefing" title line are dropped. When the
/// answer was cut off at the token limit, its unfinished last line is dropped.
pub fn clean(text: &str, truncated: bool) -> Option<String> {
    let mut lines: Vec<String> = text.lines().filter_map(clean_line).collect();
    if truncated && lines.len() > 1 {
        lines.pop();
    }
    lines.truncate(MAX_LINES);
    let joined = lines.join("\n");
    let joined = cut(&joined, MAX_CHARS);
    (!joined.is_empty()).then_some(joined)
}

fn clean_line(line: &str) -> Option<String> {
    let line = line.replace("**", "").replace("__", "").replace('`', "");
    let line = line.trim().trim_start_matches('#').trim();
    let line = match line.strip_prefix(['*', '•', '–', '-']) {
        Some(rest) if rest.starts_with(char::is_whitespace) => format!("- {}", rest.trim()),
        _ => line.to_string(),
    };
    let flat = line.split_whitespace().collect::<Vec<_>>().join(" ");
    // The renderers add their own heading.
    let heading = flat.trim_end_matches(':').eq_ignore_ascii_case("briefing");
    (!flat.is_empty() && flat != "-" && !heading).then_some(flat)
}

/// Cuts at a word boundary and ends with an ellipsis when longer than `max` characters.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    if let Some(pos) = out.rfind(char::is_whitespace) {
        out.truncate(pos);
    }
    format!("{}…", out.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_markdown_and_normalizes_bullets() {
        let raw = "## Briefing\n\n**Two themes** this week: caches and `TAGE`.\n* First point\n•  Second   point\n- \n1. Kept as is";
        assert_eq!(
            clean(raw, false).unwrap(),
            "Two themes this week: caches and TAGE.\n- First point\n- Second point\n1. Kept as is"
        );
        assert_eq!(clean(" \n\n ", false), None);
        assert_eq!(clean("-5% is not a bullet", false).unwrap(), "-5% is not a bullet");
    }

    #[test]
    fn bounded_and_cut_off_lines_dropped() {
        let many: String = (0..20).map(|i| format!("Line {i}\n")).collect();
        assert_eq!(clean(&many, false).unwrap().lines().count(), MAX_LINES);
        assert_eq!(clean("Whole sentence.\nHalf a sen", true).unwrap(), "Whole sentence.");
        assert_eq!(clean("Only a partial line", true).unwrap(), "Only a partial line");
        let long = "word ".repeat(1000);
        let c = clean(&long, false).unwrap();
        assert!(c.chars().count() <= MAX_CHARS && c.ends_with("word…"));
    }
}

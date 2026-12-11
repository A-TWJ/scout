//! Escaping and truncation helpers shared by the renderers and channels.

/// Escapes text for HTML element content and attribute values. Uses only the entities
/// Telegram understands.
pub(crate) fn html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Backslash-escapes characters with meaning in CommonMark (and Discord) inline text.
pub(crate) fn markdown(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '(' | ')' | '<' | '>' | '#' | '|' | '~') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Makes a URL safe as a Markdown link destination.
pub(crate) fn markdown_url(url: &str) -> String {
    url.replace(' ', "%20").replace('(', "%28").replace(')', "%29").replace('<', "%3C").replace('>', "%3E")
}

/// Escapes text for Slack mrkdwn (only `&`, `<` and `>` are control characters).
pub(crate) fn slack(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Shortens `s` to at most `max` characters, ending with an ellipsis when cut.
pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    // Prefer cutting at a word boundary when one is reasonably close.
    if let Some(pos) = out.rfind(char::is_whitespace) {
        if out[..pos].chars().count() * 5 >= keep * 4 {
            out.truncate(pos);
        }
    }
    let trimmed_len = out.trim_end().len();
    out.truncate(trimmed_len);
    out.push('…');
    out
}

/// Collapses runs of whitespace (including newlines) into single spaces.
pub(crate) fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Turns Telegram-style HTML (with `\n` line breaks) into HTML for full renderers.
pub(crate) fn html_breaks(s: &str) -> String {
    s.replace('\n', "<br>\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_escapes_specials() {
        assert_eq!(html(r#"a<b> & "c""#), "a&lt;b&gt; &amp; &quot;c&quot;");
    }

    #[test]
    fn markdown_escapes_specials() {
        assert_eq!(markdown("*x* [y](z) _a_ `b`"), r"\*x\* \[y\]\(z\) \_a\_ \`b\`");
        assert_eq!(markdown("plain text 1.5"), "plain text 1.5");
    }

    #[test]
    fn slack_escapes_controls() {
        assert_eq!(slack("<a> & b"), "&lt;a&gt; &amp; b");
    }

    #[test]
    fn truncate_respects_chars_and_words() {
        assert_eq!(truncate("short", 10), "short");
        assert_eq!(truncate("hello wonderful world", 18), "hello wonderful…");
        assert_eq!(truncate("hello wonderful world", 12), "hello wonde…");
        assert_eq!(truncate("ééééééééé", 5), "éééé…");
        assert_eq!(truncate("abcdefghij", 5).chars().count(), 5);
    }

    #[test]
    fn markdown_url_encodes_parens() {
        assert_eq!(markdown_url("https://x/a (b)"), "https://x/a%20%28b%29");
    }
}

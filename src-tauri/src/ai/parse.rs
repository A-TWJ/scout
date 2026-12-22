//! Lenient parsing of model output into Scout's result types. Never panics.

use serde_json::Value;

use super::error::AiError;
use super::schema::risk_factors;
use crate::models::{Analysis, RiskFactor, Triage};

// ------------------------------------------------------------------ JSON extraction

/// Find a JSON object in free-form model text: handles code fences, prose around
/// the object, `<think>` blocks and trailing commas.
pub fn extract_json(text: &str) -> Option<Value> {
    let cleaned = strip_think(text);
    let t = cleaned.trim();
    if let Some(v) = parse_object(t) {
        return Some(v);
    }
    // Every balanced {...} candidate, in order; first that parses wins.
    let bytes = t.as_bytes();
    for (start, _) in t.match_indices('{') {
        if let Some(end) = balanced_end(bytes, start) {
            if let Some(v) = parse_object(&t[start..=end]) {
                return Some(v);
            }
        }
    }
    None
}

fn parse_object(s: &str) -> Option<Value> {
    let try_parse = |s: &str| serde_json::from_str::<Value>(s).ok().filter(Value::is_object);
    try_parse(s).or_else(|| try_parse(&remove_trailing_commas(s)))
}

fn strip_think(text: &str) -> String {
    let mut out = text.to_string();
    while let Some(start) = out.find("<think>") {
        match out[start..].find("</think>") {
            Some(rel) => out.replace_range(start..start + rel + "</think>".len(), ""),
            None => {
                out.truncate(start);
                break;
            }
        }
    }
    out
}

/// Index of the `}` closing the object that starts at `start`, skipping strings.
fn balanced_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut in_str = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate().skip(start) {
        if in_str {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

fn remove_trailing_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let mut in_str = false;
    let mut escaped = false;
    for (i, &c) in chars.iter().enumerate() {
        if in_str {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        if c == '"' {
            in_str = true;
        }
        if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if matches!(next, Some('}') | Some(']')) {
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// Tool arguments may arrive as an object or as a JSON string (OpenAI style).
pub fn arguments_value(v: &Value) -> Option<Value> {
    match v {
        Value::Object(_) => Some(v.clone()),
        Value::String(s) => extract_json(s),
        _ => None,
    }
}

// ------------------------------------------------------------------ lenient field access

/// Look a key up, also trying its camelCase spelling.
pub fn field<'a>(obj: &'a Value, key: &str) -> Option<&'a Value> {
    let map = obj.as_object()?;
    map.get(key).or_else(|| map.get(&camel(key))).filter(|v| !v.is_null())
}

fn camel(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut up = false;
    for c in key.chars() {
        if c == '_' {
            up = true;
        } else if up {
            out.extend(c.to_uppercase());
            up = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// A 0-100 score from a number or a string like "85", "85%", "85/100". Fractions in (0, 1) are scaled.
pub fn as_score(v: &Value) -> Option<u8> {
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => {
            let s = s.trim();
            let head: String = s
                .chars()
                .skip_while(|c| !c.is_ascii_digit() && *c != '-' && *c != '.')
                .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            let n: f64 = head.parse().ok()?;
            if s.contains("/10") && !s.contains("/100") {
                n * 10.0
            } else {
                n
            }
        }
        Value::Object(_) => return field(v, "score").and_then(as_score),
        _ => return None,
    };
    if !n.is_finite() {
        return None;
    }
    let n = if n > 0.0 && n < 1.0 { n * 100.0 } else { n };
    Some(n.round().clamp(0.0, 100.0) as u8)
}

pub fn score(obj: &Value, key: &str) -> Option<u8> {
    field(obj, key).and_then(as_score)
}

pub fn text(obj: &Value, key: &str) -> String {
    match field(obj, key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Array(a)) => a.iter().filter_map(item_text).collect::<Vec<_>>().join("\n"),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn item_text(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Object(m) => ["text", "name", "title", "value", "claim", "point", "description"]
            .iter()
            .find_map(|k| m.get(*k).and_then(Value::as_str))
            .map(|s| s.trim().to_string())
            .or_else(|| m.values().find_map(Value::as_str).map(|s| s.trim().to_string()))?,
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

/// A list of strings from an array, or from a single string split on lines or bullets.
pub fn list(obj: &Value, key: &str) -> Vec<String> {
    match field(obj, key) {
        Some(Value::Array(a)) => a.iter().filter_map(item_text).collect(),
        Some(Value::String(s)) => s
            .lines()
            .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim())
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect(),
        _ => vec![],
    }
}

fn tags(obj: &Value, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in list(obj, "tags").iter().flat_map(|t| t.split(',')) {
        let t = t.trim().trim_start_matches('#').to_lowercase();
        if !t.is_empty() && t.chars().count() <= 40 && !out.contains(&t) {
            out.push(t);
        }
    }
    out.truncate(max);
    out
}

/// Small models sometimes wrap the result (`{"input": {...}}`, `{"properties": {...}}`).
fn unwrap_result<'a>(v: &'a Value, expected: &[&str]) -> &'a Value {
    let has_expected = |v: &Value| expected.iter().any(|k| field(v, k).is_some());
    if has_expected(v) {
        return v;
    }
    if let Some(map) = v.as_object() {
        for inner in map.values() {
            if inner.is_object() && has_expected(inner) {
                return inner;
            }
        }
    }
    v
}

// ------------------------------------------------------------------ results

pub fn triage(raw: &Value) -> Result<Triage, AiError> {
    let v = unwrap_result(raw, &["relevance", "value", "risk"]);
    let (rel, val, risk) = (score(v, "relevance"), score(v, "value"), score(v, "risk"));
    if rel.is_none() && val.is_none() && risk.is_none() {
        return Err(AiError::NoStructuredOutput);
    }
    let relevance = rel.or(val).unwrap_or(0);
    Ok(Triage {
        relevance,
        value: val.unwrap_or(relevance),
        risk: risk.unwrap_or(50),
        one_liner: text(v, "one_liner"),
        reason: text(v, "reason"),
        tags: tags(v, 6),
        usage: Default::default(),
    })
}

pub fn analysis(raw: &Value, kind: &str) -> Result<Analysis, AiError> {
    let v = unwrap_result(raw, &["value", "risk", "tldr", "summary_markdown"]);
    let (val, risk) = (score(v, "value"), score(v, "risk"));
    if val.is_none() && risk.is_none() && field(v, "tldr").is_none() {
        return Err(AiError::NoStructuredOutput);
    }
    let value = val.unwrap_or(0);
    let relevance = score(v, "relevance").unwrap_or(value);
    let risk_breakdown = risk_breakdown(field(v, "risk_breakdown"), kind);
    let risk = risk.unwrap_or_else(|| {
        if risk_breakdown.is_empty() {
            50
        } else {
            let sum: u32 = risk_breakdown.iter().map(|f| u32::from(f.score)).sum();
            (sum / risk_breakdown.len() as u32) as u8
        }
    });
    let maturity = Some(text(v, "maturity").to_lowercase()).filter(|m| !m.is_empty());
    Ok(Analysis {
        value,
        risk,
        relevance,
        novelty: score(v, "novelty"),
        evidence_quality: score(v, "evidence_quality"),
        maturity,
        read_priority: read_priority(&text(v, "read_priority"), value, risk),
        tags: tags(v, 8),
        tldr: text(v, "tldr"),
        why_it_matters: text(v, "why_it_matters"),
        summary_markdown: text(v, "summary_markdown"),
        key_points: list(v, "key_points"),
        claims: list(v, "claims"),
        red_flags: list(v, "red_flags"),
        risk_breakdown,
        actionable_ideas: list(v, "actionable_ideas"),
        questions_to_verify: list(v, "questions_to_verify"),
        based_on: String::new(),
        doc_note: None,
        usage: Default::default(),
    })
}

pub fn read_priority(raw: &str, value: u8, risk: u8) -> String {
    let norm: String = raw.to_lowercase().chars().filter(|c| c.is_ascii_alphabetic()).collect();
    let p = match norm.as_str() {
        "mustread" | "must" | "high" | "read" => "must-read",
        "skim" | "medium" | "maybe" => "skim",
        "skip" | "low" | "ignore" => "skip",
        _ if value >= 75 && risk < 60 => "must-read",
        _ if value >= 45 => "skim",
        _ => "skip",
    };
    p.to_string()
}

/// Map the breakdown (object keyed by factor, or an array of {name, score, note}) to RiskFactors
/// with display names, in the rubric's order.
fn risk_breakdown(v: Option<&Value>, kind: &str) -> Vec<RiskFactor> {
    let specs = risk_factors(kind);
    let display = |key: &str| -> String {
        let norm = |s: &str| s.to_lowercase().replace([' ', '-'], "_");
        specs
            .iter()
            .find(|f| norm(f.key) == norm(key) || norm(f.name) == norm(key))
            .map(|f| f.name.to_string())
            .unwrap_or_else(|| humanize(key))
    };
    let factor = |name: &str, val: &Value| -> Option<RiskFactor> {
        let score = as_score(val)?;
        let note = if val.is_object() { text(val, "note") } else { String::new() };
        Some(RiskFactor { name: display(name), score, note })
    };
    let mut out = match v {
        Some(Value::Object(m)) => m.iter().filter_map(|(k, val)| factor(k, val)).collect::<Vec<_>>(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|e| {
                let name = text(e, "name");
                (!name.is_empty()).then(|| factor(&name, e)).flatten()
            })
            .collect(),
        _ => vec![],
    };
    let rank = |name: &str| specs.iter().position(|f| f.name == name).unwrap_or(usize::MAX);
    out.sort_by_key(|f| rank(&f.name));
    out
}

fn humanize(key: &str) -> String {
    let s = key.replace(['_', '-'], " ");
    let mut c = s.trim().chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_json_from_noise() {
        let t = "Sure! Here it is:\n```json\n{\"a\": 1, \"b\": \"x}\"}\n```\nThanks";
        assert_eq!(extract_json(t).unwrap(), json!({"a": 1, "b": "x}"}));
        let t = "<think>{not json}</think>{\"a\": [1, 2,],}";
        assert_eq!(extract_json(t).unwrap(), json!({"a": [1, 2]}));
        assert_eq!(extract_json("{\"s\": \"a, }\"}").unwrap(), json!({"s": "a, }"}));
        assert!(extract_json("no json here").is_none());
        assert!(extract_json("{broken").is_none());
        assert!(extract_json("[1,2]").is_none());
        assert_eq!(arguments_value(&json!("{\"x\":1}")).unwrap(), json!({"x": 1}));
    }

    #[test]
    fn scores_are_lenient_and_clamped() {
        assert_eq!(as_score(&json!(85)), Some(85));
        assert_eq!(as_score(&json!("72")), Some(72));
        assert_eq!(as_score(&json!("90%")), Some(90));
        assert_eq!(as_score(&json!("7/10")), Some(70));
        assert_eq!(as_score(&json!(150)), Some(100));
        assert_eq!(as_score(&json!(-3)), Some(0));
        assert_eq!(as_score(&json!(0.42)), Some(42));
        assert_eq!(as_score(&json!(66.6)), Some(67));
        assert_eq!(as_score(&json!({"score": "12"})), Some(12));
        assert_eq!(as_score(&json!("high")), None);
        assert_eq!(as_score(&json!(null)), None);
    }

    #[test]
    fn parses_triage_leniently() {
        let raw = json!({
            "relevance": "80", "value": 65.4, "risk": 30,
            "oneLiner": "Does a thing.", "reason": "Because.", "tags": "RISC-V, #Cache, risc-v"
        });
        let t = triage(&raw).unwrap();
        assert_eq!((t.relevance, t.value, t.risk), (80, 65, 30));
        assert_eq!(t.one_liner, "Does a thing.");
        assert_eq!(t.tags, vec!["risc-v", "cache"]);

        let wrapped = json!({"input": {"relevance": 10}});
        let t = triage(&wrapped).unwrap();
        assert_eq!((t.relevance, t.value, t.risk), (10, 10, 50));
        assert!(t.tags.is_empty());

        assert!(matches!(triage(&json!({"foo": 1})), Err(AiError::NoStructuredOutput)));
    }

    #[test]
    fn parses_analysis_leniently() {
        let raw = json!({
            "value": 82, "risk": "35", "novelty": 70,
            "maturity": "Simulation", "read_priority": "Must Read",
            "tldr": "Short.", "summary_markdown": "## Hi",
            "key_points": ["a", {"text": "b"}],
            "claims": "- 2x faster\n- 10% less power",
            "risk_breakdown": {
                "weak_evaluation": {"score": 60, "note": "Old baselines."},
                "unrealistic_assumptions": 20,
                "something_else": {"score": "5"}
            }
        });
        let a = analysis(&raw, "research").unwrap();
        assert_eq!((a.value, a.risk, a.relevance), (82, 35, 82));
        assert_eq!(a.novelty, Some(70));
        assert_eq!(a.evidence_quality, None);
        assert_eq!(a.maturity.as_deref(), Some("simulation"));
        assert_eq!(a.read_priority, "must-read");
        assert_eq!(a.key_points, vec!["a", "b"]);
        assert_eq!(a.claims, vec!["2x faster", "10% less power"]);
        assert!(a.red_flags.is_empty());
        let names: Vec<&str> = a.risk_breakdown.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["Unrealistic assumptions", "Weak baselines or evaluation", "Something else"]);
        assert_eq!(a.risk_breakdown[1].note, "Old baselines.");
    }

    #[test]
    fn analysis_breakdown_as_array_and_derived_risk() {
        let raw = json!({
            "value": 40, "tldr": "x",
            "risk_breakdown": [{"name": "Weak sourcing", "score": 80}, {"name": "clickbait", "score": 40}]
        });
        let a = analysis(&raw, "news").unwrap();
        assert_eq!(a.risk, 60);
        assert_eq!(a.read_priority, "skip");
        assert_eq!(a.risk_breakdown[0].name, "Weak sourcing");
        assert_eq!(a.risk_breakdown[1].name, "Clickbait");
    }

    #[test]
    fn read_priority_fallbacks() {
        assert_eq!(read_priority("MUST_READ", 0, 0), "must-read");
        assert_eq!(read_priority("", 80, 20), "must-read");
        assert_eq!(read_priority("", 80, 80), "skim");
        assert_eq!(read_priority("??", 10, 0), "skip");
    }
}

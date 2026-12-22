//! Drafting a complete `Topic` from one sentence, and validating what the model returns.

use serde_json::{json, Map, Value};

use super::parse::{field, list, text};
use super::schema::scoring_kind;
use crate::models::{FieldKind, FieldSpec, Scoring, SourceConfig, SourceInfo, Topic};

const MAX_SOURCES: usize = 8;
pub(super) const MAX_KEYWORDS: usize = 20;
pub(super) const MAX_EXCLUDED: usize = 15;
const PALETTE: &[&str] = &["#6366f1", "#0ea5e9", "#10b981", "#f59e0b", "#ef4444", "#8b5cf6", "#ec4899", "#14b8a6"];

/// The registry as compact JSON for the prompt. Secret fields are left out: the
/// model must never be asked to fill credentials.
pub fn registry_json(sources: &[SourceInfo]) -> String {
    let kinds: Vec<Value> = sources
        .iter()
        .map(|s| {
            let fields: Vec<Value> = s
                .fields
                .iter()
                .filter(|f| !f.secret)
                .map(|f| {
                    let mut o = json!({ "key": f.key, "label": f.label, "kind": f.kind, "required": f.required });
                    if !f.default.is_null() {
                        o["default"] = f.default.clone();
                    }
                    if !f.placeholder.is_empty() {
                        o["placeholder"] = json!(f.placeholder);
                    }
                    if !f.help.is_empty() {
                        o["help"] = json!(f.help);
                    }
                    if !f.options.is_empty() {
                        o["options"] = json!(f.options.iter().map(|o| &o.value).collect::<Vec<_>>());
                    }
                    o
                })
                .collect();
            json!({
                "kind": s.kind,
                "name": s.name,
                "description": s.description,
                "category": s.category,
                "usesKeywords": s.uses_keywords,
                "fields": fields,
            })
        })
        .collect();
    serde_json::to_string_pretty(&kinds).unwrap_or_else(|_| "[]".into())
}

/// Turn the model's draft into a valid `Topic` with id 0 and default automation/notify rules.
pub fn build_topic(raw: &Value, description: &str, registry: &[SourceInfo]) -> Topic {
    let description = description.trim();
    let scoring_raw = field(raw, "scoring").cloned().unwrap_or(Value::Null);
    let kind_raw = match text(&scoring_raw, "kind") {
        k if k.is_empty() => text(raw, "scoring_kind"),
        k => k,
    };

    let mut name = clean_line(&text(raw, "name"), 60);
    if name.is_empty() {
        name = clean_line(description, 40);
    }

    Topic {
        id: 0,
        icon: icon(&text(raw, "icon")),
        color: color(&text(raw, "color"), &name),
        name,
        description: description.to_string(),
        profile: text(raw, "profile"),
        keywords: dedupe(crate::models::split_keywords(&list(raw, "keywords")), MAX_KEYWORDS),
        excluded_keywords: dedupe(crate::models::split_keywords(&list(raw, "excluded_keywords")), MAX_EXCLUDED),
        scoring: Scoring {
            kind: scoring_kind(&kind_raw).to_string(),
            value_criteria: text(&scoring_raw, "value_criteria"),
            risk_criteria: text(&scoring_raw, "risk_criteria"),
        },
        sources: sources(field(raw, "sources"), registry),
        ..Topic::default()
    }
}

fn clean_line(s: &str, max: usize) -> String {
    let one_line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    one_line.chars().take(max).collect::<String>().trim().to_string()
}

fn icon(raw: &str) -> String {
    let t = raw.trim();
    // An emoji is short and has no ASCII letters; anything else (e.g. "telescope") is rejected.
    if t.is_empty() || t.chars().count() > 8 || t.chars().any(|c| c.is_ascii_alphanumeric()) {
        Topic::default().icon
    } else {
        t.to_string()
    }
}

fn color(raw: &str, name: &str) -> String {
    let t = raw.trim().to_lowercase();
    let hex = t.strip_prefix('#').unwrap_or(&t);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{hex}");
    }
    if hex.len() == 3 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>());
    }
    let idx = name.bytes().fold(0usize, |acc, b| acc.wrapping_mul(31).wrapping_add(b as usize));
    PALETTE[idx % PALETTE.len()].to_string()
}

pub(super) fn dedupe(items: Vec<String>, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let t = clean_line(&item, 80);
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    out.truncate(max);
    out
}

/// A source of `kind` with its default params, labelled with the kind's name.
pub fn default_source(kind: &str, registry: &[SourceInfo]) -> Option<SourceConfig> {
    source(&json!({ "kind": kind }), registry)
}

fn sources(raw: Option<&Value>, registry: &[SourceInfo]) -> Vec<SourceConfig> {
    let Some(arr) = raw.and_then(Value::as_array) else { return vec![] };
    arr.iter().filter_map(|s| source(s, registry)).take(MAX_SOURCES).collect()
}

fn source(raw: &Value, registry: &[SourceInfo]) -> Option<SourceConfig> {
    let kind = text(raw, "kind").to_lowercase();
    let info = registry.iter().find(|i| i.kind.eq_ignore_ascii_case(&kind))?;
    let given = field(raw, "params").and_then(Value::as_object).cloned().unwrap_or_default();

    let mut params = Map::new();
    for spec in info.fields.iter().filter(|f| !f.secret) {
        let value = given.get(&spec.key).and_then(|v| coerce(spec, v));
        match value {
            Some(v) => {
                params.insert(spec.key.clone(), v);
            }
            None if spec.required && spec.default.is_null() => return None,
            None if !spec.default.is_null() => {
                params.insert(spec.key.clone(), spec.default.clone());
            }
            None => {}
        }
    }

    let mut label = clean_line(&text(raw, "label"), 60);
    if label.is_empty() {
        label = info.name.clone();
    }
    Some(SourceConfig {
        id: uuid::Uuid::new_v4().to_string(),
        kind: info.kind.clone(),
        enabled: true,
        label,
        params: Value::Object(params),
    })
}

/// Coerce a model-provided value to the field's kind. None = unusable.
fn coerce(spec: &FieldSpec, v: &Value) -> Option<Value> {
    let as_str = |v: &Value| match v {
        Value::String(s) => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    };
    match spec.kind {
        FieldKind::List => {
            let items: Vec<String> = match v {
                Value::Array(a) => a.iter().filter_map(as_str).collect(),
                Value::String(s) => s.split(['\n', ',']).map(|p| p.trim().to_string()).collect(),
                _ => return None,
            };
            let items: Vec<String> = items.into_iter().filter(|s| !s.is_empty()).collect();
            (!items.is_empty()).then(|| json!(items))
        }
        FieldKind::Number => {
            let n = match v {
                Value::Number(n) => n.as_f64(),
                Value::String(s) => s.trim().parse::<f64>().ok(),
                _ => None,
            }?;
            if !n.is_finite() {
                return None;
            }
            Some(if n.fract() == 0.0 { json!(n as i64) } else { json!(n) })
        }
        FieldKind::Bool => match v {
            Value::Bool(b) => Some(json!(b)),
            Value::String(s) => match s.trim().to_lowercase().as_str() {
                "true" | "yes" | "1" => Some(json!(true)),
                "false" | "no" | "0" => Some(json!(false)),
                _ => None,
            },
            Value::Number(n) => Some(json!(n.as_f64() != Some(0.0))),
            _ => None,
        },
        FieldKind::Select => {
            let s = as_str(v)?;
            spec.options
                .iter()
                .find(|o| o.value.eq_ignore_ascii_case(&s) || o.label.eq_ignore_ascii_case(&s))
                .map(|o| json!(o.value))
        }
        FieldKind::Url => {
            let s = as_str(v)?;
            let ok = url::Url::parse(&s).map(|u| matches!(u.scheme(), "http" | "https")).unwrap_or(false);
            ok.then(|| json!(s))
        }
        FieldKind::Text | FieldKind::Textarea | FieldKind::Password => {
            let s = match v {
                Value::Array(a) => a.iter().filter_map(as_str).collect::<Vec<_>>().join(", "),
                other => as_str(other)?,
            };
            (!s.is_empty()).then(|| json!(s))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SelectOption;

    fn spec(key: &str, kind: FieldKind, required: bool) -> FieldSpec {
        FieldSpec { key: key.into(), label: key.into(), kind, required, ..FieldSpec::default() }
    }

    fn registry() -> Vec<SourceInfo> {
        vec![
            SourceInfo {
                kind: "arxiv".into(),
                name: "arXiv".into(),
                uses_keywords: true,
                fields: vec![
                    spec("categories", FieldKind::List, true),
                    FieldSpec { default: json!(true), ..spec("onlyNew", FieldKind::Bool, false) },
                ],
                ..SourceInfo::default()
            },
            SourceInfo {
                kind: "rss".into(),
                name: "RSS feed".into(),
                fields: vec![
                    spec("url", FieldKind::Url, true),
                    spec("max", FieldKind::Number, false),
                    FieldSpec {
                        options: vec![SelectOption { value: "new".into(), label: "Newest".into() }],
                        ..spec("sort", FieldKind::Select, false)
                    },
                    FieldSpec { secret: true, ..spec("token", FieldKind::Password, false) },
                ],
                ..SourceInfo::default()
            },
        ]
    }

    #[test]
    fn validates_generated_topic() {
        let raw = json!({
            "name": "RISC-V µarch",
            "icon": "🧠",
            "color": "#ABC",
            "profile": "You are a CPU architect.",
            "keywords": ["RISC-V", "risc-v", "  branch   prediction ", ""],
            "excludedKeywords": "biology\nfinance",
            "scoring": {"kind": "Research", "value_criteria": "Mechanisms.", "risk_criteria": "Sim-only."},
            "sources": [
                {"kind": "arxiv", "label": "arXiv cs.AR", "params": {"categories": "cs.AR, cs.PF", "bogus": 1}},
                {"kind": "rss", "label": "Chips and Cheese", "params": {"url": "https://chipsandcheese.com/feed", "max": "20", "sort": "Newest", "token": "x"}},
                {"kind": "rss", "label": "Bad", "params": {"url": "not a url"}},
                {"kind": "telepathy", "label": "Nope", "params": {}},
                {"kind": "arxiv", "label": "", "params": {}}
            ]
        });
        let t = build_topic(&raw, "  RISC-V CPU microarchitecture ", &registry());
        assert_eq!(t.id, 0);
        assert_eq!(t.name, "RISC-V µarch");
        assert_eq!(t.description, "RISC-V CPU microarchitecture");
        assert_eq!(t.icon, "🧠");
        assert_eq!(t.color, "#aabbcc");
        assert_eq!(t.keywords, vec!["RISC-V", "branch prediction"]);
        assert_eq!(t.excluded_keywords, vec!["biology", "finance"]);
        assert_eq!(t.scoring.kind, "research");
        assert_eq!(t.scoring.value_criteria, "Mechanisms.");
        assert!(t.notify.enabled && t.automation.auto_triage);

        assert_eq!(t.sources.len(), 2);
        let a = &t.sources[0];
        assert_eq!(a.kind, "arxiv");
        assert!(a.enabled);
        assert_eq!(a.id.len(), 36);
        assert_eq!(a.params, json!({"categories": ["cs.AR", "cs.PF"], "onlyNew": true}));
        let r = &t.sources[1];
        assert_eq!(r.params, json!({"url": "https://chipsandcheese.com/feed", "max": 20, "sort": "new"}));
        assert_ne!(a.id, r.id);
    }

    #[test]
    fn fills_fallbacks() {
        let t = build_topic(&json!({"icon": "telescope", "color": "blue"}), "EU AI regulation news", &[]);
        assert_eq!(t.name, "EU AI regulation news");
        assert_eq!(t.icon, Topic::default().icon);
        assert!(t.color.starts_with('#') && t.color.len() == 7);
        assert_eq!(t.scoring.kind, "general");
        assert!(t.sources.is_empty());
    }

    #[test]
    fn registry_json_hides_secrets() {
        let j = registry_json(&registry());
        assert!(j.contains("\"categories\""));
        assert!(!j.contains("\"token\""));
        assert!(j.contains("\"usesKeywords\": true"));
    }
}

//! Tool schemas for structured output, and the per-scoring-kind vocabularies.

use serde_json::{json, Map, Value};

use super::call::ToolSpec;

pub const TRIAGE_TOOL: &str = "record_triage";
pub const ANALYSIS_TOOL: &str = "record_analysis";
pub const TOPIC_TOOL: &str = "record_topic";
pub const SUGGEST_TOOL: &str = "record_suggestion";
pub const LOOKUP_TOOL: &str = "record_searches";

/// Normalized scoring kind: "research" | "news" | "general".
pub fn scoring_kind(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "research" | "academic" | "science" | "paper" | "papers" => "research",
        "news" | "journalism" | "media" => "news",
        _ => "general",
    }
}

/// A named component of the risk score: (schema key, display name, what it measures).
pub struct RiskSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
}

const fn rs(key: &'static str, name: &'static str, help: &'static str) -> RiskSpec {
    RiskSpec { key, name, help }
}

pub fn risk_factors(kind: &str) -> &'static [RiskSpec] {
    const RESEARCH: &[RiskSpec] = &[
        rs("unrealistic_assumptions", "Unrealistic assumptions", "Idealized conditions that would not hold in practice."),
        rs("weak_evaluation", "Weak baselines or evaluation", "Outdated or weak baselines, toy or cherry-picked benchmarks, small samples, missing ablations or statistics."),
        rs("missing_costs", "Missing costs", "Ignored costs: compute, memory, energy, area, latency, money, complexity or side effects."),
        rs("irreproducibility", "Irreproducibility", "No code, data or enough detail to reproduce the results."),
        rs("hype_vs_substance", "Hype vs substance", "Headline claims larger than the evidence; trivial novelty dressed up; padded text."),
    ];
    const NEWS: &[RiskSpec] = &[
        rs("weak_sourcing", "Weak sourcing", "Single, anonymous or unverifiable sources; no primary documents."),
        rs("pr_spin", "PR spin", "Repackaged press release or marketing; conflicts of interest not disclosed."),
        rs("clickbait", "Clickbait", "Headline or framing not supported by the body."),
        rs(
            "speculation_as_fact",
            "Speculation as fact",
            "Rumors, predictions or opinions presented as established fact.",
        ),
        rs("missing_context", "Missing context", "Missing numbers, history, counterpoints or the other side."),
    ];
    const GENERAL: &[RiskSpec] = &[
        rs("weak_evidence", "Weak evidence", "Claims without data, rigorous evaluation or primary sources."),
        rs(
            "unrealistic_claims",
            "Unrealistic claims",
            "Idealized assumptions or results unlikely to hold in practice.",
        ),
        rs("hype_or_spin", "Hype or spin", "Marketing, PR framing, clickbait or overclaiming."),
        rs("poor_sourcing", "Poor sourcing", "Single, anonymous or conflicted sources; nothing to verify."),
        rs("missing_context", "Missing context or costs", "Ignored costs, limitations, counterpoints or prior work."),
    ];
    match scoring_kind(kind) {
        "research" => RESEARCH,
        "news" => NEWS,
        _ => GENERAL,
    }
}

pub fn maturity_levels(kind: &str) -> &'static [&'static str] {
    match scoring_kind(kind) {
        "research" => &["idea", "theory", "simulation", "prototype", "production", "survey", "replication", "other"],
        "news" => &["rumor", "announcement", "report", "investigation", "analysis", "opinion", "other"],
        _ => &["idea", "research", "prototype", "production", "news", "opinion", "survey", "tutorial", "other"],
    }
}

fn score(desc: &str) -> Value {
    json!({ "type": "integer", "minimum": 0, "maximum": 100, "description": desc })
}

fn strings(desc: &str, max: usize) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "maxItems": max, "description": desc })
}

pub fn triage_tool() -> ToolSpec {
    ToolSpec {
        name: TRIAGE_TOOL,
        description: "Record a quick triage judgment made from the title and abstract only.",
        schema: json!({
            "type": "object",
            "properties": {
                "relevance": score("How on-topic the item is for this reader's topic."),
                "value": score("Expected value of reading it in full for THIS reader."),
                "risk": score("Prior estimate of credibility risk from the abstract alone."),
                "one_liner": { "type": "string", "description": "What the item is or does, at most 25 words." },
                "reason": { "type": "string", "description": "One or two sentences justifying the scores." },
                "tags": strings("Up to 6 short lowercase topic tags.", 6),
            },
            "required": ["relevance", "value", "risk", "one_liner", "reason", "tags"],
        }),
    }
}

pub fn analysis_tool(kind: &str) -> ToolSpec {
    let mut breakdown = Map::new();
    for f in risk_factors(kind) {
        breakdown.insert(
            f.key.into(),
            json!({
                "type": "object",
                "description": f.help,
                "properties": {
                    "score": score("0 = no concern, 100 = severe."),
                    "note": { "type": "string", "description": "One specific sentence about this item." },
                },
                "required": ["score", "note"],
            }),
        );
    }
    let keys: Vec<&str> = risk_factors(kind).iter().map(|f| f.key).collect();
    ToolSpec {
        name: ANALYSIS_TOOL,
        description: "Record the full assessment of the item.",
        schema: json!({
            "type": "object",
            "properties": {
                "value": score("Value of this item to THIS reader."),
                "risk": score("Overall credibility risk (see the rubric). 0 = rigorous and honest, 100 = worthless."),
                "relevance": score("Topical relevance to the reader's topic."),
                "novelty": score("How new the contribution or information is."),
                "evidence_quality": score("Rigor and strength of the supporting evidence."),
                "maturity": { "type": "string", "enum": maturity_levels(kind) },
                "read_priority": { "type": "string", "enum": ["must-read", "skim", "skip"] },
                "tags": strings("Up to 8 short lowercase topic tags.", 8),
                "tldr": { "type": "string", "description": "Two or three plain sentences." },
                "why_it_matters": { "type": "string", "description": "Why this matters (or not) to this specific reader." },
                "summary_markdown": {
                    "type": "string",
                    "description": "Compact Markdown summary for an expert: the problem, the key idea or news, how it works or what happened, the evidence (setup, data, sources), headline numbers, costs and limitations."
                },
                "key_points": strings("The main contributions or facts.", 8),
                "claims": strings("The headline claims, with numbers when given.", 8),
                "red_flags": strings("Concrete problems, each specific to this item. Empty if none.", 10),
                "risk_breakdown": {
                    "type": "object",
                    "description": "Each component of the risk score.",
                    "properties": breakdown,
                    "required": keys,
                },
                "actionable_ideas": strings("Things this reader could try, use or follow up on.", 6),
                "questions_to_verify": strings("Open questions to check before trusting the claims.", 6),
            },
            "required": [
                "value", "risk", "relevance", "novelty", "evidence_quality", "maturity", "read_priority",
                "tags", "tldr", "why_it_matters", "summary_markdown", "key_points", "claims", "red_flags",
                "risk_breakdown", "actionable_ideas", "questions_to_verify"
            ],
        }),
    }
}

pub fn topic_tool() -> ToolSpec {
    ToolSpec {
        name: TOPIC_TOOL,
        description: "Record the complete monitoring topic configuration.",
        schema: json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Short display name, 1-4 words." },
                "icon": { "type": "string", "description": "A single emoji." },
                "color": { "type": "string", "description": "Accent color as #rrggbb." },
                "profile": {
                    "type": "string",
                    "description": "3-6 sentences in the second person (\"You are...\") describing the reader: expertise, what they work on, what is valuable to them, what they find useless."
                },
                "keywords": strings("8-20 search keywords and phrases, specific to the field.", 20),
                "excluded_keywords": strings("Words or phrases that mark off-topic items (homonyms, other fields).", 15),
                "scoring": {
                    "type": "object",
                    "properties": {
                        "kind": { "type": "string", "enum": ["research", "news", "general"] },
                        "value_criteria": { "type": "string", "description": "What makes an item valuable to this reader, 2-4 sentences." },
                        "risk_criteria": { "type": "string", "description": "What counts as low-credibility or hype in this field, 2-4 sentences." },
                    },
                    "required": ["kind", "value_criteria", "risk_criteria"],
                },
                "sources": {
                    "type": "array",
                    "minItems": 3,
                    "maxItems": 8,
                    "items": {
                        "type": "object",
                        "properties": {
                            "kind": { "type": "string", "description": "A kind from the source registry." },
                            "label": { "type": "string", "description": "Short label, e.g. \"arXiv cs.AR\" or \"r/hardware\"." },
                            "params": { "type": "object", "description": "Parameters keyed by the kind's field keys." },
                        },
                        "required": ["kind", "label", "params"],
                    },
                },
            },
            "required": ["name", "icon", "color", "profile", "keywords", "excluded_keywords", "scoring", "sources"],
        }),
    }
}

pub fn suggest_tool() -> ToolSpec {
    ToolSpec {
        name: SUGGEST_TOOL,
        description: "Record the proposed reader profile and keywords for the topic.",
        schema: json!({
            "type": "object",
            "properties": {
                "profile": {
                    "type": "string",
                    "description": "The full improved reader profile, 3-6 sentences in the second person."
                },
                "keywords": strings("The full proposed keyword list, specific to the field.", 20),
                "excluded_keywords": strings("The full proposed excluded keyword list (may be empty).", 15),
                "rationale": { "type": "string", "description": "Two to four sentences on what the reactions showed and what changed." },
            },
            "required": ["profile", "keywords", "excluded_keywords", "rationale"],
        }),
    }
}

pub fn lookup_tool() -> ToolSpec {
    ToolSpec {
        name: LOOKUP_TOOL,
        description: "Record the searches of a scholarly database that would help answer the question.",
        schema: json!({
            "type": "object",
            "properties": {
                "queries": strings(
                    "Up to two short searches (3-8 words each: a method, finding or work by name), most useful first. \
                     Empty when the question is about the item itself and nothing needs looking up.",
                    2
                ),
            },
            "required": ["queries"],
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analysis_schema_matches_kind() {
        let t = analysis_tool("news");
        let props = &t.schema["properties"]["risk_breakdown"]["properties"];
        assert!(props.get("weak_sourcing").is_some());
        assert!(props.get("irreproducibility").is_none());
        assert_eq!(t.schema["properties"]["maturity"]["enum"][0], "rumor");
        assert_eq!(scoring_kind(" Research "), "research");
        assert_eq!(scoring_kind("whatever"), "general");
    }
}

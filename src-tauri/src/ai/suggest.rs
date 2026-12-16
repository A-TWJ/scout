//! Suggesting changes to a topic from the reader's reactions, and validating what the model returns.

use serde_json::Value;

use super::error::AiError;
use super::parse::{field, list, text};
use super::topic_gen::{dedupe, MAX_EXCLUDED, MAX_KEYWORDS};
use crate::models::{split_keywords, Feedback, FeedbackExample, Topic, TopicSuggestion};

/// Turn the model's proposal into a `TopicSuggestion`. Missing fields keep the current values,
/// and excluded keywords that would drop a liked item are removed.
pub fn build(raw: &Value, current: &Topic, feedback: &[FeedbackExample]) -> Result<TopicSuggestion, AiError> {
    let has = |k: &str| field(raw, k).is_some();
    if !has("profile") && !has("keywords") && !has("excluded_keywords") {
        return Err(AiError::NoStructuredOutput);
    }

    let profile = match text(raw, "profile") {
        p if p.is_empty() => current.profile.clone(),
        p => p,
    };
    let keywords = match dedupe(split_keywords(&list(raw, "keywords")), MAX_KEYWORDS) {
        k if k.is_empty() => current.keywords.clone(),
        k => k,
    };
    // An empty excluded list is a valid proposal; only a missing field keeps the current one.
    let excluded = if has("excluded_keywords") {
        dedupe(split_keywords(&list(raw, "excluded_keywords")), MAX_EXCLUDED)
    } else {
        current.excluded_keywords.clone()
    };
    let liked_text: Vec<String> = feedback
        .iter()
        .filter(|e| e.feedback == Feedback::Up)
        .map(|e| format!("{}\n{}", e.title, e.summary).to_lowercase())
        .collect();
    let excluded_keywords =
        excluded.into_iter().filter(|w| !liked_text.iter().any(|t| t.contains(&w.to_lowercase()))).collect();

    let count = |kind: Feedback| feedback.iter().filter(|e| e.feedback == kind).count() as u32;
    Ok(TopicSuggestion {
        profile,
        keywords,
        excluded_keywords,
        rationale: text(raw, "rationale"),
        liked: count(Feedback::Up),
        disliked: count(Feedback::Down),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn current() -> Topic {
        Topic {
            profile: "You design CPUs.".into(),
            keywords: vec!["risc-v".into()],
            excluded_keywords: vec!["stock".into()],
            ..Topic::default()
        }
    }

    fn ex(feedback: Feedback, title: &str) -> FeedbackExample {
        FeedbackExample { feedback, title: title.into(), summary: String::new() }
    }

    #[test]
    fn parses_suggestion_leniently() {
        let raw = json!({
            "profile": " You design out-of-order RISC-V cores. ",
            "keywords": ["RISC-V", "risc-v", " branch   prediction ", "cache, prefetching"],
            "excludedKeywords": "stock\ncrypto\ngem5",
            "rationale": "You liked simulator work."
        });
        let fb = [
            ex(Feedback::Up, "Load-value prediction in gem5"),
            ex(Feedback::Down, "Crypto chips"),
            ex(Feedback::Down, "x"),
        ];
        let s = build(&raw, &current(), &fb).unwrap();
        assert_eq!(s.profile, "You design out-of-order RISC-V cores.");
        assert_eq!(s.keywords, vec!["RISC-V", "branch prediction", "cache", "prefetching"]);
        // "gem5" would drop a liked item, so it is not proposed
        assert_eq!(s.excluded_keywords, vec!["stock", "crypto"]);
        assert_eq!(s.rationale, "You liked simulator work.");
        assert_eq!((s.liked, s.disliked), (1, 2));
    }

    #[test]
    fn missing_fields_keep_current_values() {
        let s = build(&json!({"profile": "", "keywords": []}), &current(), &[]).unwrap();
        assert_eq!(s.profile, "You design CPUs.");
        assert_eq!(s.keywords, vec!["risc-v"]);
        assert_eq!(s.excluded_keywords, vec!["stock"]);

        let cleared = build(&json!({"excluded_keywords": []}), &current(), &[]).unwrap();
        assert!(cleared.excluded_keywords.is_empty());

        assert!(matches!(build(&json!({"foo": 1}), &current(), &[]), Err(AiError::NoStructuredOutput)));
    }
}

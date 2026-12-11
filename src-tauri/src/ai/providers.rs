//! Provider presets shown in "Add provider".

use crate::models::{ProviderConfig, ProviderKind};

pub fn presets() -> Vec<ProviderConfig> {
    let openai_compatible = |id: &str, name: &str, base_url: &str, key_optional: bool| ProviderConfig {
        id: id.into(),
        kind: ProviderKind::OpenaiCompatible,
        name: name.into(),
        base_url: base_url.into(),
        key_optional,
        ..ProviderConfig::default()
    };
    vec![
        ProviderConfig {
            id: "anthropic".into(),
            kind: ProviderKind::Anthropic,
            name: "Anthropic".into(),
            base_url: String::new(),
            triage_model: "claude-haiku-5-5".into(),
            deep_model: "claude-sonnet-5-5".into(),
            native_pdf: true,
            triage_price_in: 0.10,
            triage_price_out: 0.50,
            deep_price_in: 2.0,
            deep_price_out: 10.0,
            has_key: false,
            key_optional: false,
        },
        ProviderConfig {
            triage_model: "gpt-5-mini".into(),
            deep_model: "gpt-5".into(),
            triage_price_in: 0.25,
            triage_price_out: 2.0,
            deep_price_in: 1.25,
            deep_price_out: 10.0,
            ..openai_compatible("openai", "OpenAI", "", false)
        },
        openai_compatible("openrouter", "OpenRouter", "https://openrouter.ai/api/v1", false),
        openai_compatible("ollama", "Ollama", "http://localhost:11434/v1", true),
        openai_compatible("lmstudio", "LM Studio", "http://localhost:1234/v1", true),
        openai_compatible("custom", "Custom (OpenAI-compatible)", "", true),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_unique_ids() {
        let p = presets();
        let mut ids: Vec<&str> = p.iter().map(|p| p.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), p.len());
        assert!(p.iter().filter(|p| p.native_pdf).all(|p| p.kind == ProviderKind::Anthropic));
        assert!(p.iter().find(|p| p.id == "ollama").unwrap().key_optional);
    }
}

//! Channel parameter access and form-field builders.

use std::collections::HashMap;

use anyhow::{bail, Result};
use serde_json::Value;

use crate::models::{FieldKind, FieldSpec, SelectOption};

/// Read-only view over a channel's params and secrets. Secrets are looked up in the secret
/// store first and fall back to params (handy for the CLI and imports).
pub(crate) struct Params<'a> {
    params: &'a Value,
    secrets: &'a HashMap<String, String>,
}

impl<'a> Params<'a> {
    pub(crate) fn new(params: &'a Value, secrets: &'a HashMap<String, String>) -> Self {
        Self { params, secrets }
    }

    /// A trimmed, non-empty string. Numbers and booleans are accepted too.
    pub(crate) fn str(&self, key: &str) -> Option<String> {
        let s = match self.params.get(key)? {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            _ => return None,
        };
        (!s.is_empty()).then_some(s)
    }

    pub(crate) fn str_or(&self, key: &str, default: &str) -> String {
        self.str(key).unwrap_or_else(|| default.to_string())
    }

    pub(crate) fn required(&self, key: &str, label: &str) -> Result<String> {
        match self.str(key) {
            Some(s) => Ok(s),
            None => bail!("{label} is not set"),
        }
    }

    pub(crate) fn bool(&self, key: &str, default: bool) -> bool {
        match self.params.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => true,
                "false" | "0" | "no" | "off" => false,
                _ => default,
            },
            Some(Value::Number(n)) => n.as_i64().map(|v| v != 0).unwrap_or(default),
            _ => default,
        }
    }

    pub(crate) fn int(&self, key: &str) -> Result<Option<i64>> {
        match self.params.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::Number(n)) => match n.as_i64() {
                Some(v) => Ok(Some(v)),
                None => bail!("{key} must be a whole number"),
            },
            Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
            Some(Value::String(s)) => match s.trim().parse::<i64>() {
                Ok(v) => Ok(Some(v)),
                Err(_) => bail!("{key} must be a whole number, got \"{}\"", s.trim()),
            },
            Some(_) => bail!("{key} must be a whole number"),
        }
    }

    /// A list given as a JSON array or as text with one entry per line (or comma separated).
    pub(crate) fn list(&self, key: &str) -> Vec<String> {
        let raw: Vec<String> = match self.params.get(key) {
            Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            Some(Value::String(s)) => s.split(['\n', ',']).map(String::from).collect(),
            _ => vec![],
        };
        raw.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }

    /// A list where each entry is one line (commas are kept), e.g. HTTP headers.
    pub(crate) fn lines(&self, key: &str) -> Vec<String> {
        let raw: Vec<String> = match self.params.get(key) {
            Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(String::from)).collect(),
            Some(Value::String(s)) => s.lines().map(String::from).collect(),
            _ => vec![],
        };
        raw.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
    }

    pub(crate) fn secret(&self, key: &str) -> Option<String> {
        self.secrets.get(key).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).or_else(|| self.str(key))
    }

    pub(crate) fn required_secret(&self, key: &str, label: &str) -> Result<String> {
        match self.secret(key) {
            Some(s) => Ok(s),
            None => bail!("{label} is not set. Enter it in the channel settings."),
        }
    }
}

/// Builder for `FieldSpec`s that keeps channel definitions short.
pub(crate) struct Field(FieldSpec);

pub(crate) fn field(key: &str, label: &str, kind: FieldKind) -> Field {
    Field(FieldSpec { key: key.into(), label: label.into(), kind, ..Default::default() })
}

impl Field {
    pub(crate) fn required(mut self) -> Self {
        self.0.required = true;
        self
    }
    pub(crate) fn secret(mut self) -> Self {
        self.0.secret = true;
        self
    }
    pub(crate) fn default(mut self, v: impl Into<Value>) -> Self {
        self.0.default = v.into();
        self
    }
    pub(crate) fn placeholder(mut self, s: &str) -> Self {
        self.0.placeholder = s.into();
        self
    }
    pub(crate) fn help(mut self, s: &str) -> Self {
        self.0.help = s.into();
        self
    }
    pub(crate) fn options(mut self, opts: &[(&str, &str)]) -> Self {
        self.0.options = opts.iter().map(|(v, l)| SelectOption { value: (*v).into(), label: (*l).into() }).collect();
        self
    }
    pub(crate) fn build(self) -> FieldSpec {
        self.0
    }
}

/// Validates a user-entered http(s) URL, returned as entered (trimmed).
pub(crate) fn http_url(raw: &str, label: &str) -> Result<String> {
    let trimmed = raw.trim();
    match url::Url::parse(trimmed) {
        Ok(u) if matches!(u.scheme(), "http" | "https") && u.host_str().is_some() => Ok(trimmed.to_string()),
        _ => bail!("{label} must be a full http(s) URL, got \"{trimmed}\""),
    }
}

/// Validates a server base URL and strips trailing slashes so paths can be appended.
pub(crate) fn base_url(raw: &str, label: &str) -> Result<String> {
    http_url(raw, label).map(|u| u.trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_params_and_secrets() {
        let params = json!({"a": " x ", "n": "42", "b": "yes", "l": "one\ntwo, three", "h": ["K: a,b"], "tok": "p"});
        let mut secrets = HashMap::new();
        secrets.insert("tok".to_string(), "s".to_string());
        let p = Params::new(&params, &secrets);
        assert_eq!(p.str("a").as_deref(), Some("x"));
        assert_eq!(p.int("n").unwrap(), Some(42));
        assert!(p.int("a").is_err());
        assert!(p.bool("b", false));
        assert_eq!(p.list("l"), vec!["one", "two", "three"]);
        assert_eq!(p.lines("h"), vec!["K: a,b"]);
        assert_eq!(p.secret("tok").as_deref(), Some("s"));
        assert!(p.required("missing", "Missing").is_err());
    }

    #[test]
    fn validates_base_urls() {
        assert_eq!(base_url("https://ntfy.sh/", "Server").unwrap(), "https://ntfy.sh");
        assert!(base_url("ntfy.sh", "Server").is_err());
        assert!(base_url("ftp://x", "Server").is_err());
    }
}

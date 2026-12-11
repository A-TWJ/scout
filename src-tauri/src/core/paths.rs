//! Where Scout keeps its data.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::models::Settings;

#[derive(Debug, Clone)]
pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    /// `SCOUT_HOME` if set, else `<OS data dir>/Scout`.
    pub fn resolve() -> Result<Paths> {
        let data = match std::env::var_os("SCOUT_HOME").filter(|v| !v.is_empty()) {
            Some(home) => PathBuf::from(home),
            None => dirs::data_dir().context("cannot find the user data directory; set SCOUT_HOME")?.join("Scout"),
        };
        std::fs::create_dir_all(&data)
            .with_context(|| format!("cannot create the data directory {}", data.display()))?;
        Ok(Paths { data })
    }

    pub fn at(dir: &Path) -> Paths {
        Paths { data: dir.to_path_buf() }
    }

    pub fn db_file(&self) -> PathBuf {
        self.data.join("scout.db")
    }

    pub fn documents(&self, settings: &Settings) -> PathBuf {
        let custom = settings.download_dir.trim();
        if custom.is_empty() {
            self.data.join("documents")
        } else {
            PathBuf::from(custom)
        }
    }
}

/// Safe file or folder name from arbitrary text.
pub fn sanitize(name: &str, max_len: usize) -> String {
    let mut out: String =
        name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    let out = out.trim_matches(|c| c == '_' || c == '.').chars().take(max_len).collect::<String>();
    if out.is_empty() {
        "item".into()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sanitizes_names() {
        assert_eq!(super::sanitize("arxiv:2401.01234v2", 80), "arxiv_2401.01234v2");
        assert_eq!(super::sanitize("../..", 80), "item");
        assert_eq!(super::sanitize("RISC-V / CPUs", 80), "RISC-V_CPUs");
    }
}

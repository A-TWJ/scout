//! "Is there a newer release?" via the GitHub releases API. Installing it is
//! done by the signed Tauri updater from the UI; `installable` tells the UI
//! whether this copy can update itself or must link to the release page.

use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::Deserialize;

use crate::models::UpdateInfo;

/// The one place the GitHub repository is named for update checks.
pub const REPO_SLUG: &str = "A-TWJ/scout";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
}

/// Numeric parts of "v1.2.3-beta" -> [1, 2, 3]; pre-release suffix flag.
fn parse_version(v: &str) -> (Vec<u64>, bool) {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match v.find(['-', '+']) {
        Some(i) => (&v[..i], v[i..].starts_with('-')),
        None => (v, false),
    };
    (core.split('.').map(|p| p.trim().parse().unwrap_or(0)).collect(), pre)
}

/// Is `latest` newer than `current`? A release equal to current but without a
/// pre-release suffix is newer than the pre-release.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, a_pre) = parse_version(latest);
    let (mut b, b_pre) = parse_version(current);
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    match a.cmp(&b) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => b_pre && !a_pre,
    }
}

/// Can the in-app updater replace this copy? It handles the Windows installers,
/// the macOS app and, on Linux, only the AppImage (the `APPIMAGE` variable is
/// set by the AppImage runtime). .deb and .rpm installs update by hand.
pub fn installable() -> bool {
    supports_in_app(std::env::consts::OS, std::env::var_os("APPIMAGE").is_some())
}

fn supports_in_app(os: &str, appimage: bool) -> bool {
    match os {
        "windows" | "macos" => true,
        "linux" => appimage,
        _ => false,
    }
}

pub async fn check(http: &reqwest::Client) -> Result<UpdateInfo> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let url = format!("https://api.github.com/repos/{REPO_SLUG}/releases/latest");
    let resp = http
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| anyhow!("Could not reach GitHub: {e}"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInfo {
            latest: current.clone(),
            current,
            available: false,
            url: format!("https://github.com/{REPO_SLUG}/releases"),
            notes: String::new(),
            installable: false,
        });
    }
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub answered {} while checking for updates.", resp.status()));
    }
    let rel: Release = resp.json().await.map_err(|e| anyhow!("Unexpected answer from GitHub: {e}"))?;
    let latest = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
    Ok(UpdateInfo {
        available: is_newer(&latest, &current),
        current,
        latest,
        url: if rel.html_url.is_empty() {
            format!("https://github.com/{REPO_SLUG}/releases/latest")
        } else {
            rel.html_url
        },
        notes: rel.body.unwrap_or_default(),
        installable: installable(),
    })
}

#[cfg(test)]
mod tests {
    use super::{is_newer, supports_in_app};

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1", "0.1.0"));
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer("1.0.0-beta.2", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
    }

    #[test]
    fn in_app_install_on_supported_bundles_only() {
        assert!(supports_in_app("windows", false));
        assert!(supports_in_app("macos", false));
        assert!(supports_in_app("linux", true));
        assert!(!supports_in_app("linux", false));
        assert!(!supports_in_app("freebsd", true));
    }
}

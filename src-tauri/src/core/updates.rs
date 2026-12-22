//! "Is there a newer release?" via the GitHub releases API. Installing it is
//! done by the signed Tauri updater, from the update manifest of the release
//! `latest_release` finds. `installable` tells the UI whether this copy can
//! update itself or must link to the release page.
//!
//! Beta versions are GitHub pre-releases. Without beta updates only the latest
//! regular release counts; with them, the newest release of either kind.

use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::Deserialize;

use crate::models::UpdateInfo;

/// The one place the GitHub repository is named for update checks.
pub const REPO_SLUG: &str = "A-TWJ/scout";

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

impl Release {
    fn version(&self) -> &str {
        self.tag_name.trim_start_matches(['v', 'V'])
    }

    /// The signed update manifest the release workflow attaches to every release.
    pub fn manifest_url(&self) -> String {
        format!("https://github.com/{REPO_SLUG}/releases/download/{}/latest.json", self.tag_name)
    }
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
/// pre-release suffix is newer than the pre-release, and pre-releases of one
/// version compare as semver does (beta.2 is newer than beta.1).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let semver = |v: &str| semver::Version::parse(v.trim().trim_start_matches(['v', 'V']));
    if let (Ok(a), Ok(b)) = (semver(latest), semver(current)) {
        return a > b;
    }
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

/// The newest published release, counting pre-releases only with `beta`.
fn pick(releases: Vec<Release>, beta: bool) -> Option<Release> {
    releases.into_iter().filter(|r| !r.draft && (beta || !r.prerelease)).fold(None, |best, r| match best {
        Some(b) if !is_newer(r.version(), b.version()) => Some(b),
        _ => Some(r),
    })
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

/// The release an update would come from: the latest regular release, or with
/// `beta` the newest of the recent releases. None when there is none yet.
pub async fn latest_release(http: &reqwest::Client, beta: bool) -> Result<Option<Release>> {
    // /releases/latest skips pre-releases; the list holds both, newest first.
    let url = if beta {
        format!("https://api.github.com/repos/{REPO_SLUG}/releases?per_page=20")
    } else {
        format!("https://api.github.com/repos/{REPO_SLUG}/releases/latest")
    };
    let resp = http
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| anyhow!("Could not reach GitHub: {e}"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(anyhow!("GitHub answered {} while checking for updates.", resp.status()));
    }
    let err = |e: reqwest::Error| anyhow!("Unexpected answer from GitHub: {e}");
    if beta {
        Ok(pick(resp.json().await.map_err(err)?, true))
    } else {
        Ok(Some(resp.json().await.map_err(err)?))
    }
}

pub async fn check(http: &reqwest::Client, beta: bool) -> Result<UpdateInfo> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let Some(rel) = latest_release(http, beta).await? else {
        return Ok(UpdateInfo {
            latest: current.clone(),
            current,
            available: false,
            url: format!("https://github.com/{REPO_SLUG}/releases"),
            notes: String::new(),
            installable: false,
            prerelease: false,
        });
    };
    let latest = rel.version().to_string();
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
        prerelease: rel.prerelease,
    })
}

#[cfg(test)]
mod tests {
    use super::{is_newer, pick, supports_in_app, Release};

    fn release(tag: &str, prerelease: bool, draft: bool) -> Release {
        Release { tag_name: tag.into(), html_url: String::new(), body: None, draft, prerelease }
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.2.0", "0.1.9"));
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("v0.1", "0.1.0"));
        assert!(is_newer("1.0.0", "1.0.0-beta.1"));
        assert!(!is_newer("1.0.0-beta.2", "1.0.0"));
        assert!(!is_newer("0.9.9", "1.0.0"));
        assert!(is_newer("v1.0.0-beta.2", "1.0.0-beta.1"));
        assert!(is_newer("1.0.0-beta.10", "1.0.0-beta.9"));
        assert!(is_newer("1.1.0-beta.1", "1.0.0"));
    }

    #[test]
    fn picks_the_release_for_the_channel() {
        let all = || {
            vec![
                release("v0.6.0-beta.1", true, true),
                release("v0.5.0-beta.2", true, false),
                release("v0.4.1", false, false),
                release("v0.5.0-beta.1", true, false),
            ]
        };
        assert_eq!(pick(all(), true).unwrap().tag_name, "v0.5.0-beta.2");
        assert_eq!(pick(all(), false).unwrap().tag_name, "v0.4.1");
        let mut with_final = all();
        with_final.push(release("v0.5.0", false, false));
        assert_eq!(pick(with_final, true).unwrap().tag_name, "v0.5.0");
        assert!(pick(vec![release("v0.5.0-beta.1", true, false)], false).is_none());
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

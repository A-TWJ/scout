# Building Scout from source

Scout is a [Tauri 2](https://v2.tauri.app) app: a Rust backend in `src-tauri/` and a React + TypeScript + Tailwind UI in `src/`, bundled by Vite.

## Prerequisites

All platforms need:

- **Rust** stable, 1.80 or newer, installed with [rustup](https://rustup.rs).
- **Node.js** 20 or newer (22 LTS recommended) with npm.

Then the platform-specific bits:

### Windows

- **Microsoft C++ Build Tools**: install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the "Desktop development with C++" workload.
- **WebView2**: preinstalled on Windows 10 (1803+) and 11. If missing, install the [Evergreen runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
- Use the MSVC Rust toolchain (the rustup default), not GNU.

### macOS

- **Xcode Command Line Tools**: `xcode-select --install`.
- To build for the other architecture too: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

### Linux

Debian / Ubuntu (22.04 or newer):

```sh
sudo apt update
sudo apt install build-essential curl wget file pkg-config \
  libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev \
  patchelf libdbus-1-dev libssl-dev
```

Fedora:

```sh
sudo dnf install @development-tools curl wget file pkgconf-pkg-config \
  webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel \
  patchelf dbus-devel openssl-devel
```

Arch Linux:

```sh
sudo pacman -S --needed base-devel curl wget file pkgconf \
  webkit2gtk-4.1 libappindicator-gtk3 librsvg patchelf dbus openssl
```

What they are for: WebKitGTK renders the UI, libappindicator provides the tray icon, librsvg renders icons, patchelf is used when bundling the AppImage, and D-Bus is how Scout talks to the Secret Service keychain. At runtime Scout also needs a Secret Service provider (GNOME Keyring or KWallet) to store keys.

## Run in development

```sh
npm install
npm run tauri dev
```

This starts Vite on `http://localhost:1420` with hot reload and launches the app. Rust changes trigger a rebuild and restart.

Useful extras:

```sh
npx tsc -b                     # type-check the UI
cd src-tauri && cargo test     # backend unit tests (offline)
cd src-tauri && cargo run -- topics   # run the CLI against your dev data
```

## Build installers

```sh
npm run tauri build
```

The installers end up in `src-tauri/target/release/bundle/`:

| OS | Output |
| -- | ------ |
| Windows | `msi/Scout_<version>_x64_en-US.msi`, `nsis/Scout_<version>_x64-setup.exe` |
| macOS | `dmg/Scout_<version>_<arch>.dmg`, `macos/Scout.app` |
| Linux | `appimage/Scout_<version>_amd64.AppImage`, `deb/Scout_<version>_amd64.deb`, `rpm/Scout-<version>-1.x86_64.rpm` |

Because `bundle.createUpdaterArtifacts` is on, the build also writes signed update bundles (`.sig` files, and `macos/Scout.app.tar.gz` on macOS), which needs the release signing key in `TAURI_SIGNING_PRIVATE_KEY` (and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`). Without it, skip them:

```sh
npm run tauri build -- --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Build one format only with `--bundles`, for example `npm run tauri build -- --bundles deb`. For a specific macOS architecture use `npm run tauri build -- --target aarch64-apple-darwin` (or `x86_64-apple-darwin`); the output is then under `src-tauri/target/<target>/release/bundle/`.

## Continuous integration

[`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs on every push to `main` and every pull request:

- **frontend**: `npm ci`, `npx tsc -b`, `npx vite build`.
- **rust** on Ubuntu 22.04, Windows and macOS: `cargo test`. On Ubuntu it also runs `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`, and both must pass.

The Rust job creates a placeholder `dist/` folder because Tauri embeds the frontend at compile time.

## Releasing

1. Bump the version in **all three** files: `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (then run `cargo check` in `src-tauri` so `Cargo.lock` follows).
2. In `CHANGELOG.md`, move the entries from **Unreleased** to a new `## [x.y.z] - YYYY-MM-DD` section and update the links at the bottom.
3. Commit, then tag and push:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

4. [`.github/workflows/release.yml`](../.github/workflows/release.yml) checks that the tag matches the three version numbers, builds on macOS (Apple Silicon and Intel), Linux and Windows, and attaches the installers to a **draft** release named "Scout vX.Y.Z", with what changed (the version's section of `CHANGELOG.md`) and their SHA-256 checksums in the notes. It also attaches the signed update bundles and `latest.json`, the manifest the in-app updater reads.
5. Review the draft on GitHub and publish it. Its notes open with the changelog section, which is what the update window shows. Installed copies see the update only once the release is published: they find it through the GitHub releases API, which doesn't show drafts, and install from its `latest.json`.

### Beta versions

A version with a pre-release part, such as `0.5.0-beta.1`, is released the same way and becomes a GitHub **pre-release**. Only copies with **Settings → General → Get beta versions** turned on offer it; everyone else is offered the latest regular release only. Beta users are offered whichever is newer, so `0.5.0` replaces `0.5.0-beta.3` for them too.

The pre-release part must end in a number (`-beta.1`, `-rc.2`): the `.msi` needs a numeric version, so the workflow builds `0.5.0-beta.2` as MSI version `0.5.0.2`. Leave the changelog's **Unreleased** section as it is for a beta, and date it at the regular release: a beta's release notes carry the **Unreleased** section, so testers see what is new to try.

Beta updates reach copies from 0.5.0 on, the first version with the setting.

### Update signing

In-app updates are verified with a [minisign](https://jedisct1.github.io/minisign/) key pair. The public key is `plugins.updater.pubkey` in `src-tauri/tauri.conf.json`; the private key and its password are the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. A tag build fails right away if the key secret is missing; a manual run without it builds without the update bundles.

The update bundles per platform, and their keys in `latest.json`:

| Key | File |
| --- | ---- |
| `windows-x86_64` | `Scout_<version>_x64-setup.exe` (NSIS) |
| `windows-x86_64-msi` | `Scout_<version>_x64_en-US.msi`, for copies installed from the `.msi` |
| `darwin-aarch64`, `darwin-x86_64` | `Scout_<version>_aarch64.app.tar.gz`, `Scout_<version>_x64.app.tar.gz` (renamed from `Scout.app.tar.gz`) |
| `linux-x86_64` | `Scout_<version>_amd64.AppImage` |

Keep the private key safe: if it is lost, installed copies can't accept updates signed with a new key and every user has to install the next version by hand.

You can also start the release workflow by hand from the Actions tab ("Run workflow"). That builds every platform and keeps the installers as downloadable workflow artifacts for 14 days, without creating a release. It's a good way to test a build before tagging.

### How the release workflow is secured

- The build jobs run third-party code (npm and Cargo build scripts), so they get a read-only token, start from a clean machine and use no shared caches.
- Only the final publish job can write to the repository. It runs no third-party code: it downloads the built installers, writes `latest.json` with `jq` and creates the draft release with the GitHub CLI.
- The update signing key is passed only to the build step, which needs it to sign the update bundles.
- Every action in both workflows is pinned to a full commit SHA, and Dependabot keeps those pins up to date. The repository also requires SHA pinning.
- `main` and release tags (`v*`) are protected against force-pushes and deletion, so a published release can't be silently replaced.

### Code signing (optional)

Release builds are unsigned by default. The release workflow has commented-out hooks for signing:

- **macOS**: add the `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD` and `APPLE_TEAM_ID` secrets and uncomment the matching `env` lines on the "Build installers" step. The Tauri CLI then signs and notarizes the app. You need a paid Apple Developer account.
- **Windows**: either import a `.pfx` certificate (the commented "Import Windows certificate" step, with `WINDOWS_CERTIFICATE` as base64 and `WINDOWS_CERTIFICATE_PASSWORD`) and set `bundle.windows.certificateThumbprint`, `digestAlgorithm` and `timestampUrl` in `src-tauri/tauri.conf.json`, or set `bundle.windows.signCommand` to a signing tool such as Azure Trusted Signing. See the [Tauri signing guides](https://v2.tauri.app/distribute/sign/windows/).

Once signing is in place, remove the "unsigned builds" notes from the README.

## Forking

The repository slug `A-TWJ/scout` appears in these places. Change them all when you fork or move the repository:

| File | What |
| ---- | ---- |
| `README.md` | badge URLs and the releases link |
| `CHANGELOG.md` | compare and release links at the bottom |
| `SECURITY.md` | private vulnerability reporting link |
| `.github/ISSUE_TEMPLATE/config.yml` | security advisory and Discussions links |
| `src-tauri/Cargo.toml` | `repository` |
| `src-tauri/src/core/app.rs` | `REPO_URL`, used in links and the User-Agent |
| `src-tauri/src/core/updates.rs` | `REPO_SLUG`, used by the update check |
| `src-tauri/tauri.conf.json` | `plugins.updater.endpoints`; also replace `plugins.updater.pubkey` with your own key (`npx tauri signer generate`) |
| `src-tauri/src/sources/util.rs`, `src-tauri/src/notify/http.rs`, `src-tauri/src/ai/http.rs` | the HTTP User-Agent `Scout/<version> (+https://github.com/A-TWJ/scout)` |
| `src-tauri/src/ai/openai.rs` | the `HTTP-Referer` header sent to OpenRouter |
| `src-tauri/src/notify/render.rs` | the link in test notifications |
| `src/views/settings/AboutTab.tsx` | `REPO_URL` for the About tab |

Search for any others with `git grep -n "A-TWJ/scout"`.

The workflows use `${{ github.repository }}` and need no changes. Also consider:

- the bundle identifier `app.scout.desktop` in `src-tauri/tauri.conf.json` if you ship a separate app, and the keychain service name in `src-tauri/src/core/secrets.rs`, which uses the same value (changing it means existing keys are not found),
- the placeholder contact address in `CODE_OF_CONDUCT.md`,
- the product name and icons (`src-tauri/icons/`, `assets/`).

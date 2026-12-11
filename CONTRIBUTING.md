# Contributing to Scout

Thanks for your interest in Scout! Bug reports, new sources, new notification channels, documentation fixes and translations of your favourite topic setups are all welcome.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Ways to help

- **Report a bug** with the [bug report form](../../issues/new?template=bug_report.yml). Include your Scout version, OS and the relevant log lines. Never paste keys or tokens.
- **Suggest a feature, source or channel** with the [feature request form](../../issues/new?template=feature_request.yml). For a new source or channel, link the service's API documentation.
- **Improve the docs** in [`docs/`](docs/). Small fixes can go straight to a pull request.
- **Send code.** For anything bigger than a small fix, please open an issue first so we can agree on the approach.

Security problems go through [private reporting](SECURITY.md), not public issues.

## Development setup

See [docs/building.md](docs/building.md) for the prerequisites on each OS. In short:

```sh
npm install
npm run tauri dev
```

[docs/architecture.md](docs/architecture.md) explains how the code is organised and how data flows from a source to a notification.

## Before you open a pull request

Run the same checks as CI:

```sh
# Frontend (repo root)
npx tsc -b
npx vite build

# Backend
cd src-tauri
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Guidelines

### General

- Keep pull requests focused: one fix or feature per PR.
- Add an entry under **Unreleased** in [CHANGELOG.md](CHANGELOG.md) for anything users will notice.
- Update the docs in `docs/` when you change behaviour, add a source or add a channel.

### Rust (`src-tauri/`)

- Format with `cargo fmt` (settings in `src-tauri/rustfmt.toml`) and keep clippy clean.
- No `unwrap()`, `expect()` or panics on data that comes from the network, files or the user. Return an error with a message a user can act on.
- Every HTTP request uses the shared `reqwest::Client`, has a timeout and sends Scout's User-Agent.
- Test parsing and other pure logic offline with fixture strings. Tests must not touch the network.
- Secrets (fields with `secret: true`, API keys) go to the OS keychain only. They must never reach the database, logs, exports or error messages.
- Shared data types live in `src-tauri/src/models.rs` and are mirrored in `src/lib/types.ts`. Change both together.

### TypeScript / React (`src/`)

- `npx tsc -b` must pass with no errors.
- Call the backend only through the typed wrappers in `src/lib/api.ts`. Every Tauri command has exactly one wrapper there.
- Reuse the primitives in `src/components/ui.tsx` and the design tokens in `src/styles/index.css` so light and dark themes stay consistent.

### Adding a source

1. Add a module under `src-tauri/src/sources/` that turns the service's response into `NewItem`s. Give each item a globally stable `externalId` prefixed with the source kind (for example `hn:123`).
2. Register it in the sources registry with a `SourceInfo`: kind, name, description, category, whether it uses the topic keywords, and the `FieldSpec`s of its parameters. The UI builds the settings form from these.
3. Respect the topic's look-back window (`since`) and `maxResultsPerSource`.
4. Add offline tests with a saved sample response.
5. Document it and its parameters in [docs/sources.md](docs/sources.md).

### Adding a notification channel

1. Add a module under `src-tauri/src/notify/` and register a `ChannelInfo` with its fields and Markdown `setupHelp`. Mark tokens, passwords and secret URLs with `secret: true`.
2. Pick the message format the service supports best (plain text, Markdown or HTML) and respect its length limits.
3. Add offline tests for payload building.
4. Document the step-by-step setup in [docs/notifications.md](docs/notifications.md).

## Commit messages

Use short, imperative subject lines, optionally with a scope: `sources: add bioRxiv`, `notify(matrix): retry on 429`, `docs: clarify Ollama setup`.

## License

Scout is licensed under the [Apache License 2.0](LICENSE). By submitting a contribution you agree that it is licensed under the same terms, as described in section 5 of the license.

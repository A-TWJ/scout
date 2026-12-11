## Summary

<!-- What does this change and why? Link the issue it closes, e.g. "Closes #123". -->

## Type of change

- [ ] Bug fix
- [ ] New feature (source, channel, UI, CLI...)
- [ ] Refactor / internal
- [ ] Documentation
- [ ] Build / CI / packaging

## How was it tested?

<!-- Commands you ran, platforms you tried, screenshots for UI changes. -->

## Checklist

- [ ] `npx tsc -b` passes
- [ ] `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test` pass in `src-tauri`
- [ ] New parsing or pure logic has offline unit tests (fixture strings, no network)
- [ ] No secrets end up in the database, logs, exports or error messages
- [ ] User-facing changes are documented in `docs/` and listed under "Unreleased" in `CHANGELOG.md`
- [ ] If this changes a shared type, `models.rs` and `src/lib/types.ts` are updated together

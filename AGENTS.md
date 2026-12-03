# AGENTS.md

tauri-plugin-otel: OpenTelemetry for Tauri v2. One Rust crate at the root and
the webview package in `guest-js/`, released together under one `vX.Y.Z` tag
by release-please. `CLAUDE.md` is a link to this file.

## Commands

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
npm ci && npm run typecheck && npm test && npm run build
node ci/docs-check.mjs                       # page length and this file's budget
cd docs && pnpm install && pnpm build        # the docs site; a dead link fails it
```

## Rules

- No Markdown page over 2,400 words. The README keeps install, use and links,
  500 words at most.
- The architecture is the arc42 in `docs/architecture/`. Update the section a
  change alters in the same pull request.
- Update `skills/tauri-otel/SKILL.md` in the same pull request as a change to
  the behaviour it describes.
- Keep the `x-release-please-version` markers: release PRs move the pins with them.
- Conventional Commits; CI checks the pull request title.

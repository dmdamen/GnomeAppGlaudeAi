# Glaude.AI

Rust GTK 4 / libadwaita / WebKitGTK window around claude.ai. App ID `io.github.dmdamen.GlaudeAi`.

- All tooling runs in podman through `./dev.sh`; install nothing on the host. No Flatpak.
- TDD: failing test first for every feature and fix. Tests use a local server, never claude.ai.
- `./dev.sh check` before every commit: fmt, clippy, tests, ≥95% line coverage, `cargo mutants --in-diff`.
  A surviving mutant needs a test; exclusions in `.cargo/mutants.toml` only with a reason.
- Decisions belong in `crates/glaude-ai-core`; `crates/glaude-ai` only wires widgets to them.
- Site-specific styling lives only in `theme.rs`, as CSS variables, so a site change cannot break the app.
- Never change the user agent to pose as another browser, and never use the site's private APIs.
- License GPL-2.0-only. No personal email addresses anywhere.

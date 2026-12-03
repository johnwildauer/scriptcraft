# scriptcraft

Desktop screenplay editor, Rust workspace. Early development. No CI/CD.

## Crates
- `apps/scriptcraft` — desktop app (UI, chrome, views, platform adapters)
- `crates/scriptcraft-model` — document model, formatted text, preservation
- `crates/scriptcraft-session` — editing session, completion, structure
- `crates/scriptcraft-commands` — command contract
- `crates/scriptcraft-layout` — layout + pagination
- `crates/scriptcraft-fdx` — FDX import/export + preservation
- `crates/scriptcraft-export` — PDF / text export

Workspace lints: `unsafe_code` forbid; clippy `panic`, `unwrap_used`, `expect_used` deny.

## Hard rules
- **No tests.** No `#[test]`, `#[cfg(test)]`, `mod tests`, `tests/`, `benches/`, test helpers.
- **No new doc comments** (`///`, `//!`). No narrative comments. Code explains itself. Leave existing doc comments unless the task says to remove them.
- **No new `Cargo.toml` dependencies** unless the task explicitly says so.
- Do minimal change that satisfies the task. No speculative abstractions, no unrelated cleanup.

## Rust conciseness
- **Minimal abstractions:** No custom traits for single types, no builder patterns, no micro-modules (<400 lines stays in one file).
- **Compact error handling:** Propagate with `?` and `anyhow::Result` (or existing crate error types). No new error enums unless asked.
- **Idiomatic control flow:** Prefer `let-else`, `if let`, `?`, short iterator chains over verbose `match` and manual `mut` loops.
- **Borrow over clone:** Default `&T` / `&str`; `.clone()` only when ownership strictly required.

## Commands
Allowed: `cargo check --workspace`, `cargo build --workspace`, `cargo clippy --workspace`, `cargo fmt --all`, read-only git.
Not allowed unless user asks: launching the app, `cargo test`, destructive git.

## Docs
- @.forge/project-manifest.md
- `.forge/` — durable truth = **current state of master** (`project-manifest.md`, `requirements/`, `blueprints/`). Initiative/WO-agnostic. Edited only by a docs-sync WO, after code lands.
- `.plan/` — initiative plans + Work Orders = **target state**. During an initiative, WO + plan README win over `.forge/`. Local only.
- `.reference/` — user scratch files. Ignore unless linked.

## Style
Be extremely concise in all output. Sacrifice grammar for brevity.

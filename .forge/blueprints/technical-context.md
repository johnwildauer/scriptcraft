# Technical Context

## Workspace
Cargo workspace (`Cargo.toml`): six libraries and one desktop app.

| Crate | Responsibility | Blueprint |
|---|---|---|
| `crates/scriptcraft-model` | Canonical project/paragraph values, formatted text, source-preservation state, validation | [document-model](components/document-model.md) |
| `crates/scriptcraft-session` | Editing session, history, transactions; native FDX storage under `src/storage/` | [editing-session](components/editing-session.md), [fdx-preservation-and-storage](components/fdx-preservation-and-storage.md) |
| `crates/scriptcraft-commands` | Typed command vocabulary, headless executor | [command-contract](components/command-contract.md) |
| `crates/scriptcraft-layout` | Backend-neutral geometry, pagination, interaction queries, disposable caches | [layout-and-pagination](components/layout-and-pagination.md) |
| `crates/scriptcraft-fdx` | Bounded FDX read/write, reconcile, verify, diagnostics | [fdx-preservation-and-storage](components/fdx-preservation-and-storage.md) |
| `crates/scriptcraft-export` | Plain-text and PDF output from model + Print layout | [exports-and-print](features/exports-and-print.md) |
| `apps/scriptcraft` | Desktop state, presentation, host dispatch, documents, platform adapters, startup | [scriptcraft-desktop](containers/scriptcraft-desktop.md), [desktop-adapters](components/desktop-adapters.md), [user-settings](components/user-settings.md) |

Internal dependency direction (production edges, acyclic):

| Crate | Depends on |
|---|---|
| `scriptcraft-model` | none |
| `scriptcraft-fdx` | model |
| `scriptcraft-session` | model, fdx |
| `scriptcraft-layout` | model, session |
| `scriptcraft-export` | model, layout |
| `scriptcraft-commands` | model, session, fdx |
| `apps/scriptcraft` | all six libraries |

- Preservation state lives in model; fdx interprets and emits it.
- Session's fdx edge serves definition replacement, built-in Apply, and native storage; pure text-editing modules stay independent of fdx and the filesystem.
- Commands' fdx edge serves typed built-in template conversions.
- Features that span crates are described in `features/*.md`; see Signposts.

## Data flow
- Open: FDX bytes → `crates/scriptcraft-fdx/src/reader.rs` → `Project` plus retained preservation state.
- `EditingSession` applies edits to detached candidates and publishes them atomically together with history.
- Typed commands are shared by the desktop dispatcher, the headless executor, and the session.
- Layout derives geometry from a session snapshot plus `LayoutEnvironment`; it holds no durable state.
- Desktop paints from layout and adapts platform input into typed commands or session edits.
- Save: detached candidate → write → reread → compare → publish or rebase.
- Export and print consume Print layout plus a resolved font payload built in `apps/scriptcraft/src/documents/output.rs`, not by `ScriptCraftApp`.
- Global settings are a separate store outside Project, session, FDX, layout, and export state.
- Writing statistics are a separate SQLite store owned by one worker thread (`apps/scriptcraft/src/stats/store.rs`), outside Project, session, FDX, layout, export, and settings.

## Cross-cutting rules
- Dependency graph is acyclic; no reverse edges.
- Workspace lints (root `Cargo.toml`): `unsafe_code` forbid; clippy `panic`, `unwrap_used`, `expect_used` deny.
- Durable document state (model, FDX-persisted view state) is split from transient UI state (selection, caches, popups, scroll).
- Unknown FDX content is preserved on round trip and bounded on read.
- Diagnostics carry no document values.
- Host APIs live only under `apps/scriptcraft/src/platform/`; native storage host calls live under `crates/scriptcraft-session/src/storage/platform/`.
- No permanent tests or test-only fixtures in the workspace.
- Dependencies are pinned exactly (e.g. `ttf-parser =0.25.1` in `crates/scriptcraft-export/Cargo.toml`).
- Compile-time FDX template resources live in `crates/scriptcraft-fdx/resources/`; fonts in `fonts/`; packaging inputs in `packaging/`.

## Signposts
- Add a command → `crates/scriptcraft-commands/src/command.rs`, `apps/scriptcraft/src/commands/dispatch.rs`, `apps/scriptcraft/src/chrome/menu_items.rs`.
- Change FDX output → `crates/scriptcraft-fdx/src/reconcile.rs`; Save diagnostics → `crates/scriptcraft-fdx/src/diagnostics.rs`.
- Change pagination → `crates/scriptcraft-layout/src/paginate.rs`, `crates/scriptcraft-layout/src/speech_pagination.rs`.
- Change editing or history → `crates/scriptcraft-session/src/editing/`; native storage → `crates/scriptcraft-session/src/storage/`.
- Settings → `apps/scriptcraft/src/settings.rs`.
- Platform work → `apps/scriptcraft/src/platform/`.
- Change a chrome colour, scale or typeface → `apps/scriptcraft/src/chrome/tokens.rs`; add a chrome control → `apps/scriptcraft/src/chrome/kit.rs`, shown in `apps/scriptcraft/src/chrome/gallery.rs`.
- Alt dialogue, dual dialogue → [alt-dialogue](features/alt-dialogue.md), [dual-dialogue](features/dual-dialogue.md).
- Beat board, story map → [beat-board](features/beat-board.md), [story-map](features/story-map.md).
- Script notes, spelling → [script-notes](features/script-notes.md), [spelling](features/spelling.md).
- Writing stats → [writing-stats](features/writing-stats.md).
- Editing, page layout, title page → [screenplay-editing](features/screenplay-editing.md), [page-layout](features/page-layout.md), [title-page-editing](features/title-page-editing.md).
- Workspace chrome, document lifecycle, export/print → [desktop-workspace](features/desktop-workspace.md), [native-document-lifecycle](features/native-document-lifecycle.md), [exports-and-print](features/exports-and-print.md).

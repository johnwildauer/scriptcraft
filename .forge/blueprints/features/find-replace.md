# Feature Blueprint: Find and Replace

Requirements: [features/find-replace.md](../../requirements/features/find-replace.md)

## Composition
- [Editing session](../components/editing-session.md) — search over Body text; replace as one transaction
- [Command contract](../components/command-contract.md) — `EditFindOpen` (toggles the bar), `EditorFindReplace`, `EditorSelectionSet`
- [Desktop adapters](../components/desktop-adapters.md) — dispatch, availability, accelerator ownership
- [Chrome design system](../components/chrome-design-system.md) — kit controls for the bar
- `crates/scriptcraft-session/src/editing/find.rs::find_body_matches` — pure scan, document order, non-overlapping
- `crates/scriptcraft-session/src/editing/find.rs::EditingSession::replace_body_matches` — one validated candidate, one history snapshot
- `apps/scriptcraft/src/chrome/find_bar.rs` — bar state, search refresh, actions

## Flow

### Search (REQ-FIND-006–010)
1. The bar re-runs `find_body_matches` when document identity, session revision, query, or options change.
2. A change of query or option selects the first match at or after the origin through `Command::EditorSelectionSet`; a document change only refreshes the list.
3. Next and Previous dispatch `EditorSelectionSet` for the neighbouring match and move the origin.

### Replace (REQ-FIND-011–014)
1. The bar dispatches `Command::EditorFindReplace` with the chosen ranges and the Replace text.
2. The executor converts the ranges and calls `replace_body_matches`, which applies them last to first inside one mutation.
3. The revision change triggers a fresh search; after a single Replace the next match is selected.

## Feature rules
- The session holds no search state; matches are recomputed, never patched.
- Ranges handed to `replace_body_matches` are ascending, non-overlapping, and each within one paragraph; anything else rejects the whole call.
- While a find field has focus, `AppCommandAvailability::find_field_focused` disables the Edit clipboard and history commands, and the in-window accelerator pass leaves their keys for the field.
- The bar never mutates the session directly.
- `EditorSelectionSet` returns egui focus to the editor at dispatch. The bar re-requests focus for its own field in the same frame after each dispatch, so the editor never observes focus.

## Decisions
- Recompute instead of an index — a linear scan on change is cheaper than keeping an index valid through every edit path.
- Replace All as one transaction — one undo step, and complete validation rejects it atomically.

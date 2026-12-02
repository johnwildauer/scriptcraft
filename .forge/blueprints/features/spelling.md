# Feature Blueprint: Spelling

Requirements: [features/spelling.md](../../requirements/features/spelling.md)

## Composition
- [Document model](../components/document-model.md) — Project-owned ignored-word list
- [Editing session](../components/editing-session.md) — Add, Delete, and Ignore All as guarded, undoable transactions
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — list import and Save reconciliation on a detached candidate
- [Desktop adapters](../components/desktop-adapters.md) — host-API confinement under `apps/scriptcraft/src/platform/`, input ownership
- [User settings](../components/user-settings.md) — application-wide enable preference
- `crates/scriptcraft-model/src/spelling.rs::IgnoredWords` — bounded list, caseless `IgnoredWordIdentity`, availability, `spelling_token_ranges` tokenizer
- `crates/scriptcraft-fdx/src/ignored_words.rs::reconcile_ignored_words` — import, source-aware reconcile, generated output
- `crates/scriptcraft-session/src/editing/ignored_words.rs` — `add_ignored_word` / `delete_ignored_word` against an `IgnoredWordsBaseline`
- `apps/scriptcraft/src/app/spelling.rs` — `SpellingProvider` seam, `SpellingRuntime`: owners, verdict memo, two-priority queue (cite symbols only)
- `apps/scriptcraft/src/commands/spelling.rs` — open window, window intents, staleness checks
- `apps/scriptcraft/src/presentation/spelling_wave.rs::paint_source_ranges` — source ranges to display geometry, wave paint
- `apps/scriptcraft/src/widgets/spelling_window.rs` — Tools › Spelling window
- `apps/scriptcraft/src/platform/macos/macos_spelling.rs::MacOsSpellingProvider` — app-thread Cocoa provider
- `apps/scriptcraft/src/platform/windows/windows_spelling.rs::WindowsSpellingProvider` — worker-owned COM provider

## Flow

### Detection and waves
1. Each checked surface registers its editable text as a source owner in `SpellingRuntime` (REQ-SPELL-003, REQ-SPELL-004).
2. Space, Tab, Enter, or the caret leaving a word completes it; `SpellingRuntime` re-tokenizes a changed owner and queues every unchecked token except the word at the caret (REQ-SPELL-005).
3. The platform provider returns per-language verdicts; the runtime memoizes them by exact token and subtracts ignored words (REQ-SPELL-001).
4. Editor-purpose paint reads cached ranges and draws waves on canonical geometry (REQ-SPELL-002, REQ-SPELL-006).

### Ignored words
1. Ignore All captures the word under the selection, rechecks it is still current, then dispatches `DocumentIgnoredWordAdd` through the shared command path (REQ-SPELL-007).
2. The Tools › Spelling window issues Add and Delete as `DocumentIgnoredWordAdd` / `DocumentIgnoredWordDelete` (REQ-SPELL-008).
3. Each is a Session transaction: undoable, dirty-making, written only by a normal FDX Save (REQ-SPELL-009).
4. After a change the runtime re-evaluates cached verdicts against the new list.

### Enable setting
The window sends `SpellCheckingEnabledSet`; the host updates the global preference and runtime without touching the Session (REQ-SPELL-011, REQ-SPELL-012).

## Feature rules
- Engine, memo, queues, and freshness are provider-neutral; providers own only platform resources and bounded transport.
- macOS checks stay on the app thread; Apple completion blocks copy bounded ranges into a fixed-capacity channel and never touch app or Session state.
- Windows COM objects live and die on a dedicated worker; only owned requests, bounded channels, and atomics cross.
- Other platforms use `UnsupportedPlatformProvider`; nothing is marked (REQ-SPELL-001).
- Provider results whose request is no longer in flight, or whose notification revision changed, are dropped; in-flight requests are cleared on every tenure or generation change.
- Work is bounded by eight in-flight requests, a per-update submission cap, a token-length cap, and an entry-count memo cap; expired requests retry with backoff.
- IME preedit is never checked.
- Only explicit ignored words persist; verdicts, tokens, queues, and wave geometry are transient.
- FDX reads only the direct root spelling block; legacy ranges, nested payloads, and lookalikes stay retained and inert. Ambiguous or over-bound source stays retained and unavailable for mutation, never replaced with an empty list.
- Waves are editor-only; Print-purpose layouts, PDF, and text output never see them (REQ-SPELL-006).
- The OS dictionary is never modified (REQ-SPELL-010).

## Decisions
- One caseless ignore list per document — one Ignore All covers every surface and survives sessions in the FDX.
- Enable flag is global, not document state — toggling must not dirty or alter history (REQ-SPELL-012).
- Provider seam at the app layer, not a crate — host APIs stay confined to `apps/scriptcraft/src/platform/`.

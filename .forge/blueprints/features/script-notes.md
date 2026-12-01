# Feature Blueprint: ScriptNotes

Requirements: [features/script-notes.md](../../requirements/features/script-notes.md)

## Composition
- [Document model](../components/document-model.md) — Project owns ordered notes; `crates/scriptcraft-model/src/script_notes.rs` holds range and rebase rules, validation, equality.
- `crates/scriptcraft-model/src/body_offsets.rs` — shared UTF-16 Body coordinate authority for notes and FDX TextState.
- [Editing session](../components/editing-session.md) — `crates/scriptcraft-session/src/editing/script_notes.rs` (detached candidates, selection, properties, text, deletion) and `script_note_rebase.rs` (range maintenance).
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — `crates/scriptcraft-fdx/src/script_notes.rs` (import), `script_notes_candidate.rs` (finalization), `script_notes_output.rs` (output).
- [Command contract](../components/command-contract.md) — typed note commands; present/dismiss are host-only effects.
- `crates/scriptcraft-layout/src/script_note.rs` — fixed-card metrics, rich Title/Body layout.
- `apps/scriptcraft/src/views/script/note_overlay.rs` — Body markers, open-note range highlight, pointer targets, Previous/Next order.
- `apps/scriptcraft/src/widgets/script_note/` — native card viewport, paint, input adapters, scroll, property menus, New Type dialog.
- `apps/scriptcraft/src/platform/windows/windows_script_note_viewports.rs` — Windows HWND transition adapter.

## Flow
- Create (REQ-NOTE-001–004): range from the Body selection; generated identities and command-boundary timestamps; one candidate publication.
- Anchor maintenance (REQ-NOTE-006–010): each Body mutation rebases note ranges in mutation order; Alt Dialogue edits then relocate (REQ-NOTE-012).
- Navigate (REQ-NOTE-018–019): order is range start, range end, creation order; caret reveal as usual; temporary offscreen dismissal suppressed until the marker is visible.
- Edit properties (REQ-NOTE-028–034): Color and Type updates run after immediate viewport composition; New Type dispatches after its child callback.
- Save and open (REQ-NOTE-035–038): detached candidate finalization, source-backed reconciliation, reread verification before publication.

## Feature rules
- Body offsets map between paragraph-local UTF-8 boundaries and flattened UTF-16 units; one virtual separator between paragraphs; surrogate-interior and out-of-document positions do not map.
- Rebase deletes (clips) before inserting; a fully covered note collapses to a point and is never deleted.
- Only the card's Trash command deletes a note; screenplay edits and collapsed ranges never do.
- Range movement, rebase, and save do not change DateModified. Selection-only changes create no history.
- Note selection is independent of Body, Title, and Beat selection; failed candidates discard Body and note changes together.
- Distinct notes may share a range; identity and order are separate values.
- Color is raw model data with three states: theme-default (absent/empty or sentinel `#RRRRGGGGBBBB`), explicit palette (including Black), unsupported (preserved, shown as Black). Theme-default resolves from the active page palette.
- Property updates: missing Color preserves, ThemeDefault writes the sentinel, palette variants are explicit. Type-only updates preserve the exact raw Color.
- The command executor never reads the clock; timestamps come from the caller.
- FDX import manages only direct same-namespace ScriptNote children of the first root-namespace ScriptNotes container with a mappable single Range and unambiguous identity; everything else stays opaque.
- Output removes only explicitly deleted managed notes; new notes append in creation order, surviving notes keep source order; preservation-free output always emits the container.
- Generated note run defaults apply before paragraph normalization so storage candidate and writer reread agree; verification still compares full note values and identities.
- Cards and Color/Type menus are separate off-root native viewports with transparent builders and app-painted rounded frames; the root stays opaque.
- Cards do not scale with screenplay zoom; Body layout uses the full fixed Body width without rewriting persisted indents.
- Property-menu native size reconciles once to the popup response's outer rectangle; no repeated no-op resize.
- On Windows each note-family viewport (card, menus, New Type dialog) is created hidden, positioned, then revealed once after best-effort DWM treatment; the adapter accepts only an exact-title HWND owned by the current process.
- Painting waits for the prepared note fonts; root content geometry is acquired after the root input closure ends.
- Notes never enter pagination, PDF, print, plain text, or Fountain output (REQ-NOTE-039); the overlay does not alter canonical wrapping or pagination.

## Decisions
- Off-root native viewports rather than root-composited cards — the card may extend beyond the root window (REQ-NOTE-027).
- Single shared coordinate authority in the model — notes and FDX TextState cannot disagree on offsets.

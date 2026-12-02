# Feature Blueprint: Alt Dialogue

Requirements: [features/alt-dialogue.md](../../requirements/features/alt-dialogue.md)

## Composition
- [Document model](../components/document-model.md) — owner-local alternates on each screenplay element
- `crates/scriptcraft-model/src/dialogue_alts.rs::DialogueAlternatives` — Current ID, inactive `DialogueAlternative` values, `DialogueAltId`, `DialogueAltDirection`; Add, wrapping navigation, ordinal, Delete promotion
- `crates/scriptcraft-model/src/preservation/dialogue_alts.rs` — retained inline Alt source helper for managed owners
- [Editing session](../components/editing-session.md) — transactions and history
- `crates/scriptcraft-session/src/editing/dialogue_alts.rs` — Add/Previous/Next/Delete candidates, ID allocation, note relocation, source normalization
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — codec and publication gates
- `crates/scriptcraft-fdx/src/dialogue_alts.rs` — import: supported owners projected before Project validation
- `crates/scriptcraft-fdx/src/dialogue_alts_output.rs` — source-backed and preservation-free output
- [Command contract](../components/command-contract.md) — `editor.dialogue-alt.*` commands (`crates/scriptcraft-commands/src/command.rs`)
- `apps/scriptcraft/src/views/script/alt_dialogue_overlay.rs` — overlay geometry, paint, pointer branch ([Desktop adapters](../components/desktop-adapters.md))
- [Script notes](script-notes.md) — note relocation on Alt actions

## Flow
- Add/Previous/Next/Delete (REQ-ALT-001..007): overlay click dispatches a typed command; session rechecks collapsed caret, exact Dialogue capability, supported inline source. One candidate publishes text, runs, Alt state, caret, history together.
- Eligibility and overlay (REQ-ALT-009..016): overlay derives one frame-local geometry set from first-line layout of visible pages and the caret page. Only Body editor presentation gets it.
- Pointer (REQ-ALT-013..015): overlay is hit-tested before ScriptNotes and ordinary placement. One primary click gives one action regardless of click count; secondary and drag are inert; availability rechecked at dispatch.
- Import (REQ-ALT-022): the first direct root AltCollection is resolved by numeric Alt ID plus exact owner paragraph ID. Unsupported, malformed, unresolved, or ambiguous shapes stay opaque source.
- Output (REQ-ALT-023, 024, 026): source-backed output reconciles supported inline Alts and the first root collection. Alt Text carries Dialogue defaults plus sparse overrides, never screenplay direct formatting. Inactive variants never reach layout or exports.

## Feature rules
- Inactive variants are owner-local text/runs, never nested paragraphs; they stay out of selection, layout, pagination, and output.
- Alt IDs are allocated from the whole-document maximum (semantic and retained source) with checked arithmetic; no counter is persisted.
- Repeated Current values across different owners are valid; IDs are unique within one owner.
- Navigation order is numeric. Delete promotes the greatest lower ID, else the least greater.
- Add leaves the caret at zero; Previous, Next, Delete leave it at the active text end.
- The edit replaces exactly the selected owner's old current text, then applies ordinary Body replacement maintenance once, then Alt-specific note relocation.
- Notes relocate to the owner paragraph start when an endpoint qualifies; with two qualifying paragraphs the start-side one wins. Distinct notes stay distinct; undo restores exact snapshots (REQ-ALT-021).
- Split is left-biased; the new right owner has no Alt state. Join and whole-owner removal discard the removed owner's state (REQ-ALT-018, 019).
- Type changes keep Alt state dormant; editing requires current exact Dialogue capability (REQ-ALT-017).
- Inline preflight accepts one unqualified `Current` attribute and same-namespace `AltId` children with decimal content; anything else fails the command atomically before mutation.
- Alt-state change rebuilds the managed owner's Text projection from normalized runs; opaque/nested Text, unsafe topology, or ambiguous anchors are bounded failures.
- Only explicit variant operations on a surviving owner remove its managed Alt entries; unrelated entries and whole-owner orphans are retained (REQ-ALT-023).
- AltCollection paragraph copies stay outside foreign identity registration.
- FDX comparison and output budgets include Current, inactive IDs, text, runs, and attributes; preservation-free output reuses the Content paragraph-ID mapping.
- Dual members behave as ordinary Dialogue owners (REQ-ALT-020); see [dual-dialogue.md](dual-dialogue.md).

## Decisions
- Alternates are owner-local values, not nested screenplay content — keeps selection, layout, and output unchanged.
- No persisted ID counter — IDs derive from document state so foreign files cannot collide.
- Overlay hit testing precedes ScriptNotes — Alt controls win over note markers and ordinary placement (REQ-ALT-014).

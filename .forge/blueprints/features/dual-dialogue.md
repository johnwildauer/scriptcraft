# Feature Blueprint: Dual Dialogue

Requirements: [features/dual-dialogue.md](../../requirements/features/dual-dialogue.md)

## Composition
- [Document model](../components/document-model.md) — group values over ordinary Body owners
- `crates/scriptcraft-model/src/dual_dialogue.rs` — ordered membership, wrapper provenance, derived active sides
- `crates/scriptcraft-model/src/preservation/dual_dialogue.rs` — retained wrapper and member source
- [Editing session](../components/editing-session.md) — transactions and history
- `crates/scriptcraft-session/src/editing/dual_dialogue.rs` — toggle, structural edits, Enter exit
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — wrapper mapping to flat semantic model
- [Layout and pagination](../components/layout-and-pagination.md) — two-column geometry and sequential fallback
- `crates/scriptcraft-layout/src/dual_dialogue.rs` — dual layout entry
- [Command contract](../components/command-contract.md) — parameterless Body-only toggle
- [Desktop adapters](../components/desktop-adapters.md) — active-group presentation, pointer and navigation
- [Exports and print](exports-and-print.md) — Print composition consumers
- [Alt dialogue](alt-dialogue.md) — Alt state on dual members

## Flow
- Enable (REQ-DUAL-003, 004): collapsed Body caret on an ungrouped Character is the left cue; next Character after the optional left run is the right cue. Only overlap with an existing group rejects.
- Disable (REQ-DUAL-005): caret on any member unwraps via the same toggle.
- Edit (REQ-DUAL-008..012): retained group or removal of affected grouping plus the ordinary edit is one history operation. Final-right Enter uses the member's exact resolved Return rule and stages the paragraph outside the group.
- Navigate (REQ-DUAL-014..016): pointer or navigation activates one group transiently; selection maps to underlying ordinary elements; leaving clears the choice.
- Layout (REQ-DUAL-018..023): active projection gets two columns; otherwise members flow sequentially once each.
- Save/open (REQ-DUAL-024..031): supported wrapper maps to flat members plus provenance; unsupported wrappers stay opaque.

## Feature rules
- Ordered member IDs and wrapper provenance are authoritative; active left/right sides derive from them and are never persisted.
- Active needs exactly two Character-capability cues and Dialogue or Parenthetical capability on all others (REQ-DUAL-001, 002, 025).
- `PaginateAs`, arbitrary keys, and neighboring flat patterns never create group membership.
- A type change or definition remap can deactivate a group but never unwraps it; only explicit Disable unwraps (REQ-DUAL-011).
- Enable candidate is a half-open flat Body span anchored at the caret; a following third Character does not end the pair.
- Active-group choice is project-bound, transient, and affects only Body editor composition; Print ignores it.
- The toggle payload carries no presentation state.
- Inactive Alt variants never affect dual membership, selection, layout, or output.
- Owner-bound source follows its owner; wrapper source is removed with the wrapper and never moved to members (REQ-DUAL-029).
- Unsupported or ambiguous wrappers fail closed.
- PDF and text consume Print structure and do not expose group boundaries or alternate copies (REQ-DUAL-032).

## Decisions
- Dual dialogue is a bounded grouping over ordinary elements — avoids a nested-story editor.
- Membership and provenance are authoritative; sides derive from current types — a valid inactive group survives Type changes and remaps.
- Active-group navigation state is transient — keeps Print and persistence independent of editor focus.

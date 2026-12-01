# Requirements: Alt Dialogue

## Purpose
Writers keep multiple text-and-run versions of a Dialogue paragraph on its existing screenplay owner and switch the active wording while editing. Inactive variants are never screenplay paragraphs. This area covers Alt Dialogue on ordinary Body Dialogue and on dual-dialogue members.

## Requirements

### Variants and history
- **REQ-ALT-001:** The system lets the writer Add an alternate to a Dialogue paragraph. The former active text and runs become an inactive variant, the active text starts empty, and the caret goes to its start.
- **REQ-ALT-002:** The active variant is the owner's current text. Inactive variants are distinct by numeric ID even when empty, and belong to the same owner paragraph.
- **REQ-ALT-003:** Previous selects the next lower ID and wraps to the greatest; Next selects the next higher ID and wraps to the least. Order is numeric, not source order.
- **REQ-ALT-004:** The displayed ordinal and total come from the numerically sorted variants of that owner.
- **REQ-ALT-005:** Previous, Next, and Delete leave a collapsed caret at the end of the newly active text.
- **REQ-ALT-006:** Delete promotes the next lower inactive variant, else the next higher. It is unavailable with a single variant.
  - *Accept:* Given the last inactive variant is deleted, when the owner is still focused, then Add is available again before Save, reopen, or another edit.
- **REQ-ALT-007:** Each successful Add, Previous, Next, or Delete is one undoable and redoable operation. A failed or ineligible action changes nothing.
- **REQ-ALT-008:** Inactive variants never enter Body text offsets, layout, selection, pagination, or output.

### Eligibility and controls
- **REQ-ALT-009:** Controls appear only for a collapsed caret in a Body paragraph with exact Dialogue capability and supported Alt data. Unsupported inline Alts stay noneditable without controls.
- **REQ-ALT-010:** On the right, Add precedes Delete, and Delete shows only with multiple variants. On the left, multiple variants show Previous, the ordinal/total, and Next.
- **REQ-ALT-011:** Controls align to the paragraph's first line and scale with zoom. Hover darkens and enlarges them.
- **REQ-ALT-012:** An inactive paragraph with multiple variants shows only a total-count box. Controls and count box never show together.
- **REQ-ALT-013:** Clicking a count box focuses that owner with a caret at its text end and changes no variant.
- **REQ-ALT-014:** Alt hit testing takes precedence over ScriptNote markers and ordinary pointer placement. Each completed primary click dispatches exactly one Alt action, regardless of click count, after rechecking availability.
- **REQ-ALT-015:** Secondary clicks and drags on Alt controls do nothing, and non-Alt pointer behavior is unchanged.
- **REQ-ALT-016:** The overlay appears only in the Body editor, is clipped to the page and editor, and never changes layout.

### Owner lifecycle
- **REQ-ALT-017:** Alt data stays on its owner through text, run, and Type edits. It is editable only while the owner has exact Dialogue capability; on other Types it is dormant with no controls and returns if Dialogue capability is restored.
- **REQ-ALT-018:** Split keeps Alt data on the left owner only; the new right owner has none.
- **REQ-ALT-019:** Join and whole-owner removal discard that owner's Alt state. Retained alternate copies remain opaque orphans and are not deleted.
- **REQ-ALT-020:** Alt Dialogue on supported dual members behaves exactly as on ordinary Dialogue. Dual membership and wrapper ownership are otherwise unchanged; see [dual-dialogue.md](dual-dialogue.md).
- **REQ-ALT-021:** Alt Add, Previous, Next, and Delete relocate ScriptNotes as specified in [script-notes.md](script-notes.md).

### Persistence and output
- **REQ-ALT-022:** The system saves and reloads supported Alt data through native FDX, matched to its owner by alt ID and the owner's paragraph identity. Malformed, ambiguous, unsupported, foreign, unresolved, or orphaned data stays opaque and never becomes an editable variant.
- **REQ-ALT-023:** Output preserves unsupported source, unrelated entries, and orphaned alternate copies. Only explicit variant operations on a surviving owner remove that owner's managed inactive entries.
- **REQ-ALT-024:** Alternate paragraph defaults and run defaults never become screenplay direct formatting. Run differences from the Dialogue definition are kept.
- **REQ-ALT-025:** Native save and rebase keep the document's destination protection, verification, and failure-safety guarantees. See [native-document-lifecycle.md](native-document-lifecycle.md).
- **REQ-ALT-026:** Only the active text enters pagination, PDF, print, plain-text, and Fountain output. Inactive variants and orphans never do.

## Non-goals
- Universal Final Draft compatibility for Alt data.

Blueprint: [features/alt-dialogue.md](../../blueprints/features/alt-dialogue.md)

# Feature Blueprint: Beat Board

Requirements: [features/beat-board.md](../../requirements/features/beat-board.md)

## Composition
- [Document Model](../components/document-model.md) — semantic board, cards, paragraphs, runs, stable and durable identities.
- [Editing Session](../components/editing-session.md) — detached-candidate transactions, selection, history.
- [FDX Preservation and Storage](../components/fdx-preservation-and-storage.md) — save-time reconciliation, preservation, verification.
- [Layout and Pagination](../components/layout-and-pagination.md) — shared measured wrapping reused for card text.
- [Command Contract](../components/command-contract.md) — typed Beat commands (`crates/scriptcraft-commands/src/command.rs`, `BeatBoard*`).
- [Desktop Adapters](../components/desktop-adapters.md) — dispatch bridge, input ownership, clipboard, fonts.
- `crates/scriptcraft-model/src/beat_board.rs` — board, card, paragraph types, size bounds, `BOARD_SNAP_INCREMENT`.
- `crates/scriptcraft-session/src/editing/beat_board.rs::BeatSelection` — selection, text, formatting, delete transactions.
- `crates/scriptcraft-session/src/editing/beat_transfer.rs` — Send to Beat Board, Send to Script.
- `crates/scriptcraft-session/src/editing/body_fragment.rs` — typed body fragments.
- `crates/scriptcraft-fdx/src/beat_board.rs` — winning-board import and view state.
- `crates/scriptcraft-fdx/src/beat_board_candidate.rs`, `crates/scriptcraft-fdx/src/beat_board_output.rs` — detached candidate checks, source reconciliation.
- `crates/scriptcraft-layout/src/beat_board.rs` — card-local title/body layouts.
- `apps/scriptcraft/src/views/beat_board/` — geometry, paint, pointer, scrollbars, text adapter.
- `apps/scriptcraft/src/views/beat_drag.rs` — drag previews.
- `apps/scriptcraft/src/commands/clipboard.rs` — card clipboard held in `ScriptCraftApp::beat_card_clipboard`.

## Flow
- Open: FDX import projects the winning board and view state; unusable geometry falls back to bounds (REQ-BEAT-006, REQ-BEAT-026).
- Pan/zoom: wheel, pinch, controls and scrollbar drags write disposable view state, clamped to the board (REQ-BEAT-003, REQ-BEAT-004, REQ-BEAT-005).
- Create: double-click or Insert › New Beat issues a create command; the session allocates card, paragraph and durable IDs (REQ-BEAT-008, REQ-BEAT-012).
- Move/resize: pointer drag shows a disposable preview; release commits one snapped rectangle through a geometry command (REQ-BEAT-009, REQ-BEAT-010, REQ-BEAT-017).
- Text: pointer and keyboard map through card layout to selection commands; edits, paste and IME commits go through text-edit commands (REQ-BEAT-013–REQ-BEAT-016).
- Format: shared Format menu and toolbar dispatch adapt to Beat style/run commands only for a focused Body selection (REQ-BEAT-018–REQ-BEAT-020).
- Delete: Backspace/Delete on a Card selection emits shared EditDelete once; the dispatcher routes it to the card-delete command (REQ-BEAT-021, REQ-BEAT-022).
- Color: the card menu issues a color command; the session stores the FDX color spelling on the card (REQ-BEAT-028).
- Card clipboard: shared Edit Cut/Copy/Paste route to the card path when the Beat root has no text focus; Copy holds the card in app state and writes its plain text to the system clipboard; Paste issues a paste command with the held card and a computed rectangle (REQ-BEAT-015, REQ-BEAT-029).
- Menu: secondary-click resolves the spatial hit; any hit other than the selected card's text region activates the card and opens the kit context menu (REQ-BEAT-027).
- Round trip: Send to Beat Board builds the card and registers its graph, then deletes the Script range, inside one structural body transaction; Send to Script removes the card, then inserts typed elements at the Script focus (REQ-BEAT-030–REQ-BEAT-032).
- Element apply: shared Change Element To is rerouted to the Beat paragraph command while Beat body text has focus (REQ-BEAT-033).
- Save: writer reconciles managed XML, removes deleted cards and their board Items, then verifies before publishing (REQ-BEAT-023–REQ-BEAT-025).

## Feature rules
- The live semantic board is authoritative; retained XML is reconciled only at save and never mirrors typing.
- Session candidates publish board, identities, selection and history atomically; failure or no-op changes nothing.
- Selection changes advance the mutation token only, never history, revision or dirty state.
- Zoom, scroll, previews, resolved fonts, layouts, scrollbar visibility and IME preedit are disposable, never Project content.
- Screen/board mapping is `screen = viewport_origin + (board - scroll_origin) * z`; each scroll axis clamps to `0..max(0, board - viewport / z)`.
- A drop commits one clamped rectangle snapped to 20 px, half-up. Escape, focus loss and pointer loss cancel the preview.
- Selection, save rebase, undo/redo and document or view changes invalidate incompatible previews.
- Hit testing runs in reverse stacking order; scrollbars take first refusal, then selected edges/corners, text regions, margins.
- Selected title/body is text behavior; any interior of an unselected card moves; an unselected release selects and raises without a caret.
- Item order is back-to-front stacking; ListItem order is creation order, tracked separately.
- Positions are UTF-8 byte offsets; Title is paragraph zero only. Session has no layout dependency; visual-line navigation resolves in the desktop.
- Card text is not screenplay pagination: Arial 12 base, title bold single-line, body paragraphs laid out from their direct settings with inline runs overriding.
- In a transaction that changes board and body, the board is replaced first — `replace_beat_board` validates the whole project.
- Element recognition is `formatted_text::match_element_definition`: share of text carrying the definition's font attributes, then fewest paragraph mismatches excluding right indent, then registry order; attribute-less runs are not evidence.
- Final Draft rewrites Beat `RightIndent` and adjusts `SpaceBefore`; neither alone becomes direct formatting.
- Save sets `OutlineLevel` and `CanHide` on generated Beat paragraphs from the recognised element, and normalises their run attributes (alphabetical, `Style` present) on the save candidate.
- Sent cards are created off-grid at 635 px; every pointer move or resize snaps.
- Placeholders and ellipsis are presentation-only, with no source range or caret target.
- Body wheel scroll wins over board pan only while the focused body can scroll.
- First Beat DisplayBoard wins; later Beat duplicates stay inert on Open and are removed only on transactional Save or Save As. Unrelated boards and opaque data stay.
- Card deletion removes the whole ListItem, including `SubordinateTo` and Content, plus direct DisplayBoard Item references on other boards; lanes and other Items stay.
- Deleting the last card keeps the board. Undo restores the card and prior Card selection.
- A surviving required reference to a deleted card, other than board Item edges, fails the save.
- Paragraph identity registers only along the winning referenced path; ambiguous durable mappings are never resolved by vector position.
- A Beat paragraph id shared with any other `Paragraph` element is not registered and imports as id-less (`crates/scriptcraft-fdx/src/beat_board.rs::colliding_paragraph_ids`); Save strips the unowned source id before ordinal binding, so set-based identity accounting never sees a shared id.
- One collision-checked allocator reserves Body, Title and dual IDs before assigning card and paragraph stable IDs.
- Beat content is excluded from screenplay layout, PDF, text export and print.
- Highlight Background paints behind body spans before the selection underlay; it has no output support.
- Card color is the raw `ListItem` `Color` spelling; absent means no color. Save sets or removes only that attribute.
- A pasted card allocates card and paragraph identities from one allocator, registers its graph like a created card, appends to creation order, and fills all direct paragraph settings — generated paragraphs must be complete to save.
- The card menu and the spelling menu share the viewport response and never open together: spelling owns the selected card's text region.
- `apps/scriptcraft/src/views/beat_board/paint.rs::beat_card_colors` resolves a card color to its fill and contrast ink (black above WCAG luminance 0.179, else white); cards apply it through a per-card `PagePalette`, Story Map blocks through the same function.
- The Goal indicator is presentation-only: `crates/scriptcraft-layout/src/beat_board.rs::BeatCardLayout` builds `goal` from `BeatCard.story_map_placement`, narrows `title_rect` by its width, and top-aligns both runs on `ResolvedFaceMetrics::cap_height`; the desktop only paints it.
- Multi-click is counted on press in `BeatTextState::note_press` (0.5 s, 6 px), independent of selection; a multi-click press sets no drag anchor.

## Decisions
- Overlay scrollbars live in the cancellable `BeatInteraction` and write only view state — keeps pan off the command path and out of history.
- Beat zoom clamps to 5–300%, wider than Script/Title Page, because the board is large.
- Duplicate-board removal waits for a transactional save — Open never dirties the document.

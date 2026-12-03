# Requirements: Beat Board

## Purpose
The Beat Board is a separate root view: a finite spatial workspace of independent cards. Writers plan on it without changing the screenplay or its title page.

In scope: board view, card create/move/resize/edit/format, card color, card clipboard, card context menu, card deletion and its persistence on Save, Send to Script, Send to Beat Board, element application on Beat paragraphs. Story Map placement is in [story-map.md](story-map.md). Toolbar, menu and status chrome are in [desktop-workspace.md](desktop-workspace.md).

## Requirements

### Board and view
- **REQ-BEAT-001:** The system presents the Beat Board as a root view independent of the screenplay Body and Title Page. Beat content is excluded from pagination, PDF, plain-text and print output.
- **REQ-BEAT-002:** The system shows a finite board anchored top-left with a grid whose first lines sit at half a cell from the top and left, painting only what is visible.
- **REQ-BEAT-003:** The writer can pan the board with wheel, trackpad and Shift-to-horizontal, and zoom with controls or pinch, without overscroll. Zoom anchors at the viewport center for controls and at the pointer for pinch.
- **REQ-BEAT-004:** The system shows overlay scrollbars per axis only when that axis can scroll. They appear after pointer movement over the board or a scroll/zoom change, hide after one second, and never intercept input while hidden.
  - *Accept:* Given a hidden bar, when the writer only clicks or types, then the bar stays hidden.
- **REQ-BEAT-005:** Pan, zoom, selection, caret, hover and gesture previews are disposable view state. They never dirty the document or create history; zoom and scroll are saved with the file and restored on open.
- **REQ-BEAT-006:** The first valid Beat board in a file is the one presented. Later duplicate Beat boards stay inert on Open and are removed on the next Save or Save As; other boards and their items are preserved. Open alone never dirties the document.

### Cards
- **REQ-BEAT-007:** Each card has a plain single-line title, a rectangle, an optional color and a body of one or more rich-text paragraphs. Body paragraphs carry their own alignment, indents and space-before. An empty title or body shows a placeholder that is never saved content.
- **REQ-BEAT-008:** The writer can create a card by double-clicking the board or with Insert › New Beat. A new card has a default size and snaps to the 20-pixel grid.
- **REQ-BEAT-009:** The writer can move a card by dragging it, and resize it from edges and corners. Results snap to 20 pixels, stay within minimum and maximum card sizes, and stay inside the board.
  - *Accept:* Given a drag in progress, when the writer presses Escape, then the card returns to its prior geometry with no edit.
- **REQ-BEAT-010:** The first click on an unselected card selects and raises it without placing a caret. On the selected card, title and body enter text selection, margins move, and edges and corners resize. Unselected cards can be dragged immediately.
- **REQ-BEAT-011:** Cards stack in a persistent order; selecting a card raises it. Card creation order is independent of stacking.
- **REQ-BEAT-012:** Each card keeps its identity across text edits, moves, resizes and Save As.
- **REQ-BEAT-036:** A card with a Story Map placement shows an italic `Goal: <start> - <end>` indicator in its top-right corner. The values are the ruler page labels at the block's start and end, in exact eighths with fraction glyphs. The indicator is not editable, is never saved content, and shortens the title's width. A card without a placement shows none.

### Text editing
- **REQ-BEAT-013:** The title is single-line: Enter moves to the body, and pasted line breaks become spaces.
- **REQ-BEAT-014:** The body supports multiple paragraphs, split and join, cross-paragraph selection, double-click selects a word and triple-click selects the whole title or the whole body, and visual-line keyboard navigation. Tab and control characters are not inserted.
- **REQ-BEAT-015:** Copy, Cut, Paste, Delete and Select All act on Beat text while Beat text has focus. With a card selected and no text focus, Copy and Cut take the whole card and Paste adds a copy of the last copied card. Cut changes the document only after the clipboard write succeeds. IME composition is shown without being saved until committed.
- **REQ-BEAT-016:** Long titles scroll horizontally with the caret. Overflowing bodies scroll vertically with the wheel before the board pans, and caret movement reveals the caret.
- **REQ-BEAT-017:** Every committed text or geometry change is one undoable edit. Undo and redo restore text, selection and geometry together; no-op and failed edits change nothing.

### Formatting
- **REQ-BEAT-018:** The writer can apply Style, Font, Size, Color and Highlight to a focused body selection through the shared formatting controls. Title, card-only and empty selections disable them; screenplay-only formatting is unavailable. Change Element To and element shortcuts apply to the body paragraphs touched by the selection or caret.
- **REQ-BEAT-019:** Style toggles use all-on/all-off over the selected range. At a collapsed caret, a format change applies to following typing and is not a document edit.
- **REQ-BEAT-020:** Highlight paints as a solid rectangle of its exact color behind card body text. It is not part of any output.

### Deletion
- **REQ-BEAT-021:** The writer can delete the selected card with Backspace or Delete, or Edit › Delete. This works for imported cards and cards created and deleted before first save, and the last card may be deleted.
  - *Accept:* Given a text selection or collapsed caret, when the writer presses Backspace, then only text is edited.
- **REQ-BEAT-022:** Deletion is one undoable edit that clears selection. Undo restores the card, its position and the prior selection; redo deletes it again. No neighboring card is auto-selected.
- **REQ-BEAT-023:** On Save and Save As, a deleted card disappears from the file with its body, its entries on other boards (including Story Map placement), and its managed identities. Other cards, boards, lanes and unrelated content are preserved.
- **REQ-BEAT-024:** If a deleted card cannot be removed safely because surviving content still requires it, the save fails. The destination and the live document are unchanged.

### Persistence
- **REQ-BEAT-025:** Save and Save As write the board, card titles, geometry, ordered paragraphs, formatting, color and view state. Cards reopen with their text, formatting, geometry and stacking. Generated Beat paragraphs are written with the recognised element's outline level and hide flag.
- **REQ-BEAT-026:** Missing or unusable board size, card geometry and view state fall back to defaults and bounds on Open without rewriting the source.
- **REQ-BEAT-035:** A Beat paragraph whose identifier is also carried by another paragraph in the file opens normally. The other paragraph keeps the identifier; on Save the Beat paragraph receives its own. Open alone changes nothing.

### Color and card menu
- **REQ-BEAT-027:** Secondary-click on an unselected card, or on a non-text area of the selected card, selects the card and opens a menu: Send to Script, a separator, Cut, Copy, Paste, a separator, then color circles — None followed by the twelve palette colors. The current color is marked.
- **REQ-BEAT-028:** Choosing a color fills the whole card with that exact color as one undoable edit; None removes it. Title and body text without its own color paints black on a bright card color and white on a dark one, as do placeholders and the caret; text with its own color is unchanged. A color outside the palette read from a file is kept and painted.
- **REQ-BEAT-029:** Paste adds a new card with the copied title, body, formatting, size and color, offset one grid step down-right from the copied card and kept inside the board, on top and selected, as one undoable edit. The copy has no Story Map placement. Paste is refused when the system clipboard no longer holds the copied card's text.

### Script round trip
- **REQ-BEAT-030:** Send to Beat Board (Script context menu, Insert menu) cuts the selected Script text, partial paragraphs included, into a new untitled card. Each card paragraph carries its paragraph's effective paragraph attributes — the element definition overlaid with any direct formatting — and the element's text attributes. Dialogue alternates are not carried. It is one undoable edit.
- **REQ-BEAT-031:** The new card is 635 px wide and as tall as its estimated content, up to the maximum card height, placed 20 px down-right of the lowest card (right-most on ties), or at 20, 20 on an empty board. Moving or resizing it snaps it to the grid.
- **REQ-BEAT-032:** Send to Script (card menu, Insert menu) inserts the selected card at the Script caret and removes the card, as one undoable edit. A non-empty title becomes an Outline 1 paragraph. A body paragraph is recognised as the element whose text attributes most of its text carries, or failing that whose paragraph attributes it matches; right indent is never compared. Differences in alignment, indents, leading, spacing or page break return as direct paragraph formatting. Empty paragraphs are kept. Unrecognised paragraphs become Summary; missing Outline 1 or Summary definitions fall back to General.
- **REQ-BEAT-033:** Change Element To on Beat body text overwrites the paragraph attributes and all text attributes of each touched paragraph with the chosen element's definition. Return and Tab element behavior does not apply on cards.
- **REQ-BEAT-034:** Card body paragraphs draw their alignment, first-line indent and space-before. A left indent draws 48 px less than its value from the card's left border, never inside the padding. Text wraps at the card's right padding; right indent is not drawn.

## Non-goals
- Editing non-Beat items, other outlining views, and board export.
- Custom colors, multi-card selection, Align.

## Constraints
- Beat editing is independent of page layout and of Return/Tab element behavior.
- Spelling on cards: [spelling.md](spelling.md).

Blueprint: [features/beat-board.md](../../blueprints/features/beat-board.md)

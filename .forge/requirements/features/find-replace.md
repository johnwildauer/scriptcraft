# Requirements: Find and Replace

## Purpose
Locate text in the screenplay body and replace it, one occurrence or all, without leaving the Script view. Replacements are ordinary undoable edits.

## Requirements

### Find bar
- **REQ-FIND-001:** Edit → Find (primary+F) toggles the find bar. Closed, it opens above the Script view with focus in the Find field, and a non-empty selection within one paragraph seeds the field. Open, it closes the bar wherever focus is. The menu row reads Close Find while the bar is open. It is available only for the Body in the Script root.
- **REQ-FIND-002:** Escape in a find field, the close button, or the Find toggle closes the bar and returns focus to the editor, leaving the current match selected. Switching to the Beat Board closes it.
- **REQ-FIND-003:** The bar is not modal. Clicking the script returns focus to the editor and keeps the bar open; the match count follows later edits without moving the caret. A match selected from the bar (typing, option change, Next, Previous, Replace, or opening with a remembered query) leaves focus in the Replace field if it holds it, otherwise in the Find field.
- **REQ-FIND-004:** While a find field has focus, typing never reaches the script, and cut, copy, paste, select all, delete, undo, and redo act on the field.
- **REQ-FIND-005:** Query, replacement text, and options last for the window session and are never saved.

### Searching
- **REQ-FIND-006:** Search covers Body paragraph text in document order. A match lies within one paragraph. Title Page, ScriptNotes, beat cards, and hidden alternate dialogue are not searched.
- **REQ-FIND-007:** Matching ignores case unless Match case is on. Whole word requires that the characters on both sides of a match are not letters or digits.
- **REQ-FIND-008:** When the query or an option changes, the first match at or after the search origin is selected and scrolled into view. The origin is the caret when the bar opened, then the last match visited.
- **REQ-FIND-009:** Next (button, Enter) and Previous (button, Shift+Enter) move through the matches and wrap. The bar shows the current position and total, or "No results".
- **REQ-FIND-010:** The current match is shown as the Body selection. Selecting a match changes no content, history, or dirty state.

### Replacing
- **REQ-FIND-011:** Replace substitutes the Replace text for the current match and selects the next match. An empty Replace text deletes the match.
- **REQ-FIND-012:** Replace All substitutes every match and reports how many were replaced.
- **REQ-FIND-013:** Each Replace and each Replace All is exactly one undo step and dirties the document like any edit. A replacement the document rules reject changes nothing.
- **REQ-FIND-014:** Replacement text takes the character formatting of the first character it replaces. Element types and paragraph boundaries never change; a line break in the Replace text becomes a space.

## Non-goals
- Regular expressions, find in selection, case-preserving replace.
- Highlighting matches other than the current one.
- Find Next, Find Selection, or Go To menu rows.

Blueprint: [features/find-replace.md](../../blueprints/features/find-replace.md)

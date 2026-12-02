# Requirements: Navigator

## Purpose
A docked scene list beside the Script view for seeing the script's shape and jumping between scenes. It is navigation only and never edits the screenplay.

## Requirements

### Panel
- **REQ-NAV-001:** The Navigator toolbar item, Tools → Navigator, and the panel's close button show or hide a panel docked at the left of the main window. Its visibility is a global preference ([User Settings](user-settings.md)).
- **REQ-NAV-002:** The panel appears only in the Script root. Switching to the Beat Board hides it without changing the preference.
- **REQ-NAV-003:** The writer can drag the panel's edge to resize it between fixed limits. Width is not persisted.
- **REQ-NAV-004:** Showing, hiding, or resizing the panel never changes zoom, page size, or pagination; the page stays centred in the remaining width.

### Scene list
- **REQ-NAV-005:** The panel lists every scene boundary in Body order with its heading text and the page it starts on. An empty heading reads "Untitled scene". Long headings clip; rows never wrap.
- **REQ-NAV-006:** The scene containing the caret is highlighted, and the list scrolls to keep it visible when it changes.
- **REQ-NAV-007:** The list follows edits after a short pause in typing, whether or not the Outline Editor is visible.
- **REQ-NAV-008:** Choosing a scene places the caret at the start of its heading, scrolls it into view, and returns focus to the editor. It changes no content, history, or dirty state.
- **REQ-NAV-009:** Rows have accessible names and selected state and can be activated by keyboard.

## Non-goals
- Reordering, renaming, or deleting scenes from the panel.
- Scene numbers, filters, or search.
- An inspector for the selection; a Navigator in the Title Page window or Beat Board.

## Constraints
- Navigator state other than visibility is transient per window.

Code: `apps/scriptcraft/src/chrome/navigator.rs::show`

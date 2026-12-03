# Requirements: Story Map

## Purpose
The Story Map is a resizable Outline Editor strip above the Script and Beat Board views. It shows the screenplay timeline, outline lanes, placed Beat cards and a read-only view of script scenes. It is not a screenplay editing surface.

Cards are owned by [beat-board.md](beat-board.md). The visibility preference is persisted per [user-settings.md](user-settings.md).

## Requirements

### Strip
- **REQ-MAP-001:** The system hides the strip by default. When visible, it sits below the toolbar and above the active view in both Script and Beat Board, without altering text, layout or the view selector.
- **REQ-MAP-002:** The writer can resize the strip from its bottom edge within a minimum height and the available height. Resizing is view state only. At minimum height, text is clipped rather than layout changing.
- **REQ-MAP-003:** The strip shows a label column, dynamic lane rows in file order above the Page Ruler, then a Script row with scene blocks and the caret marker.

### Lanes and target
- **REQ-MAP-004:** Each lane keeps its identity, label, level and type exactly. File order sets presentation order. Level is metadata, not a position or key. Without lanes, the strip shows Outline 1 and Outline 2.
- **REQ-MAP-005:** The target script length is a whole page count from 1 to 10,000. Absent or unusable data falls back to 120 pages without rewriting the source.
- **REQ-MAP-006:** The writer can change the target from the ruler action or the strip context menu, which share one dialog prefilled with the current value. A valid change is one undoable edit; the same value is a no-op; invalid input or cancel changes nothing.
- **REQ-MAP-007:** A target reduction that would cut off any placed Beat is rejected whole. The dialog may report the minimum page count; Beats are never moved, shortened or removed to fit.

### Placement
- **REQ-MAP-008:** A Beat card has at most one placement: a lane, a start and a positive length in exact eighth-page units, ending within the target. Gestures snap to eighths; stored values are never rounded.
- **REQ-MAP-009:** A placement belongs to the existing Beat card. The strip never copies card text, creates another Beat, or keeps separate selection or history.
- **REQ-MAP-010:** The writer can place an unplaced Beat by dragging it from the board, starting one page long. The writer can move a placed Beat across lanes and resize its tail.
- **REQ-MAP-011:** A move carries overlapping Beats in lower lanes by the same distance. Resizing does not pull lower lanes. Same-lane collisions resolve rightward, keeping the dragged Beat where requested. A lower-lane move never pulls an upper-lane Beat.
- **REQ-MAP-012:** If a result cannot fit within the target, the whole operation is rejected with no placement changed. A successful result is one undoable edit.
- **REQ-MAP-013:** Escape, focus loss or pointer loss cancels a drag with no edit.
- **REQ-MAP-014:** Deleting a card removes its placement and keeps lanes and unrelated content.
- **REQ-MAP-026:** A placed Beat block is filled with its card's color when the card has one, with its title in black on a bright color and white on a dark one; otherwise it uses the theme fill and title color.

### Timeline and ruler
- **REQ-MAP-015:** Placed Beats, scene blocks and the ruler share one timeline transform. The timeline can extend past the target when the script runs longer, but placements stay bounded by the target.
- **REQ-MAP-016:** The writer can zoom from a fit-to-width minimum up to a fixed maximum scale, and scroll horizontally with the wheel or trackpad. Zoom keeps the center page fixed, and scroll and zoom clamp immediately.
- **REQ-MAP-017:** The scrollbar shows after pointer movement or a scroll or zoom change, hides after one second, and does not intercept input while hidden.
- **REQ-MAP-018:** The Page Ruler ticks every eighth page, with taller whole-page ticks. Labels thin out as zoom decreases. Ticks and labels at or past the target use an overflow color.

### Scenes and preview
- **REQ-MAP-019:** Scene blocks come from Scene Headings in the paginated Body. Each runs from its heading to the next scene, or to the end of the Body for the last. The caret marker follows the Body caret. Scenes without a known location are omitted.
- **REQ-MAP-020:** The scene projection refreshes after a short quiet period following text or selection activity. Until then the last valid projection stays; a failed refresh keeps it, and another document never reuses it. Zoom, scroll, resize and Beat changes do not trigger it.
- **REQ-MAP-021:** A scene block shows its heading cut at whole words to fit, without an ellipsis. The full heading stays unchanged.
- **REQ-MAP-022:** The writer can click a scene block to open a read-only preview with the full heading and the next Body paragraph. It has no caret, selection or editing. Outside click, Escape or document change closes it; clicking another scene moves it.

### Persistence
- **REQ-MAP-023:** The first Story Map board in a file is the one presented. Later Story Map boards stay inert and are preserved on Save. Unsupported or malformed source is preserved and not normalized by Open.
- **REQ-MAP-024:** Lanes, target and placements are document edits that participate in undo and dirty state. Strip height, scroll, zoom, visibility, hover, gestures and previews are not.
- **REQ-MAP-025:** A failed edit, activation, save or verification leaves the destination and the live document unchanged. Save and Save As are the only points where Story Map data is written to the file.

## Non-goals
- Editing screenplay text from the strip.
- A second paginator or screenplay layout mode.

Blueprint: [features/story-map.md](../../blueprints/features/story-map.md)

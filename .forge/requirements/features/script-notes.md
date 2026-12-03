# Requirements: ScriptNotes

## Purpose
ScriptNotes are annotations anchored to ranges or points in the screenplay Body. They support a writer's own drafting and revision workflow without becoming screenplay text, changing pagination, or entering screenplay output.

## Requirements

### Creation and anchoring
- **REQ-NOTE-001:** The system lets the writer create a ScriptNote from the current Body selection or caret via Insert → ScriptNote, the Body context menu, or the keyboard shortcut.
  - *Accept:* Given a secondary click inside an existing selection, when creating, then the selection is kept; otherwise the click position becomes the caret first.
- **REQ-NOTE-002:** A collapsed selection creates a point note.
- **REQ-NOTE-003:** Creation is unavailable on the Title Page and Beat Board, and while a modal, replacement, migration, native output, or other higher-priority input owner controls editing.
- **REQ-NOTE-004:** A new note starts with empty title, body, and writer fields, creation and modification times set to the same local time, and the session's current Color/Type defaults. It opens with Body focus and leaves the source selection intact.
- **REQ-NOTE-005:** Editing or deleting anchored screenplay text never deletes a note. Only the card's Trash action deletes a note.

### Range maintenance
- **REQ-NOTE-006:** Note ranges are measured in the flattened Body, with one separator between adjacent paragraphs, independent of storage encoding. Positions never fall inside a surrogate pair.
- **REQ-NOTE-007:** Insertion at or before a range start shifts the whole range; strictly inside grows it; at the end or later leaves it unchanged. A point note moves with insertion at its position only.
- **REQ-NOTE-008:** Deletion before a range leaves it unchanged and after it shifts it left. Overlap clips the affected edge, and full coverage collapses the range to the deletion point. A point at the deletion start stays; a point inside or at the end collapses to the start.
- **REQ-NOTE-009:** Replacement is deletion followed by insertion at the deletion start. A fully replaced range remains as a point and is not deleted.
- **REQ-NOTE-010:** Paragraph split, join, removal, paste replacement, structural edits, and derived Body corrections adjust ranges by the same rules, counting one separator per paragraph boundary.
- **REQ-NOTE-011:** Automatic range shifts, save, and save rebase do not change a note's creation or modification time. Undo and Redo restore notes with the Body.
- **REQ-NOTE-012:** An Alt Dialogue Add, Previous, Next, or Delete first applies ordinary replacement maintenance to the active text. Notes with either endpoint in an eligible Alt Dialogue paragraph then collapse to that paragraph's start; when endpoints fall in two such paragraphs, the earlier wins.
  - *Accept:* Given a note only crossing an Alt paragraph with no endpoint in it, when an Alt action runs, then it receives ordinary maintenance only.
- **REQ-NOTE-013:** Alt relocation keeps every note's identity, fields, and timestamps, including when several notes collapse to one point.

### Markers, highlight, and navigation
- **REQ-NOTE-014:** The system shows a margin marker beside the first line of the paragraph containing each note's start, even when the start is on a later wrapped line or page. Notes sharing that line share one marker.
- **REQ-NOTE-015:** A grouped marker shows its note count; a single note shows none. The marker takes the first note's color. Markers do not change screenplay layout or ordinary selection.
- **REQ-NOTE-016:** Colors are Black plus the twelve-color palette, or theme-default, which follows the active page text color. Unsupported stored colors display as Black and are preserved.
- **REQ-NOTE-017:** The open note's range gets a translucent highlight beneath glyphs and selection, using the same color as its marker. Point ranges and paragraph separators paint no highlight, and Body selection is unchanged.
- **REQ-NOTE-018:** Previous and Next move through notes ordered by range start, range end, then creation order, without wrapping. Navigation selects the target range start with ordinary caret reveal; same-line targets do not force scrolling.
- **REQ-NOTE-019:** The open card stays open while the destination marker is offscreen during a successful Previous/Next reveal. Other dismissal rules still apply.

### Note card
- **REQ-NOTE-020:** The system shows one fixed-size, nonresizable native card for the open note, independent of screenplay zoom. It opens to the right of the marker when it fits on the monitor, else to the left, else wherever there is more room.
- **REQ-NOTE-021:** The card's top bar shows WriterName and the modified time as MM/DD/YYYY HH:MM AM/PM. Empty fields show subdued placeholders that never enter document data.
- **REQ-NOTE-022:** Title is plain single-line text. Body is rich text with clipboard, IME, independent selection, and a scrollbar when content overflows.
- **REQ-NOTE-040:** Highlight on note body text paints as a solid rectangle of its exact color behind the text.
- **REQ-NOTE-023:** A focused card owns its input. Screenplay shortcuts and IME routing do not consume it, and shared Undo/Redo applies to note content.
- **REQ-NOTE-024:** The Trash icon is the only way to delete a note and turns full red on hover or press. Backspace and Delete never delete a note.
- **REQ-NOTE-025:** The card follows its marker through scrolling and zoom while the marker's line is visible. It closes on outside click, application focus loss, a hidden anchor line, note deletion, document activation, or higher-priority Title, Beat, modal, replacement, migration, or native-output ownership.
- **REQ-NOTE-026:** The card, its Color/Type menus, and the New Type dialog count as one application focus family.
- **REQ-NOTE-027:** The card and its menus are separate native windows with app-painted rounded frames, so the card may extend beyond the root window.

### Color, Type, and defaults
- **REQ-NOTE-028:** The Color menu offers None, Black, then Pink, Red, Orange, Yellow, Olive, Green, Mint, Blue, Violet, Purple, Brown, Gray. None means theme-default; explicit palette colors, including Black, stay fixed.
- **REQ-NOTE-029:** Appearance changes alter theme-default presentation without rewriting note data. Opening a note or changing only its Type does not rewrite its stored color.
- **REQ-NOTE-030:** The Type menu lists None, each distinct nonempty Type in first-use order, and New Type. Exact strings are deduplicated and no separate Type registry is stored.
- **REQ-NOTE-031:** New Type is a separate fixed-size dialog with Enter Type, Cancel, and OK. Escape and Cancel change nothing, Enter submits, and success returns focus to Body.
- **REQ-NOTE-032:** Empty input and exactly "None" clear the Type. Other values keep exact characters, case, and whitespace.
- **REQ-NOTE-033:** A real Color or Type change updates the modified time once. Same-value selection adds no history and no timestamp change. Color/Type changes never alter writer, creation time, title, body, or range.
- **REQ-NOTE-034:** Every Color or Type selection sets the session's creation default to the resulting Color/Type pair. Defaults start as theme-default/None on each document activation, are not saved in settings or the document, and are not rolled back by Undo/Redo.

### Persistence and output
- **REQ-NOTE-035:** The system saves and reloads supported ScriptNotes through native FDX with content, rich runs, properties, identities, and ranges intact. Distinct notes may share equal ranges.
- **REQ-NOTE-036:** Unsupported or malformed ranges, ancestry, foreign-namespace lookalikes, extra containers, non-note children, and legacy inline notes stay opaque and are never clamped or rewritten.
- **REQ-NOTE-037:** Save and Save As verify notes before publication. Failure preserves the prior valid file and the live session.
- **REQ-NOTE-038:** Absent or empty FDX Color and the default sentinel `#RRRRGGGGBBBB` mean theme-default; explicit Black stays Black. New None-color notes write the sentinel.
- **REQ-NOTE-039:** ScriptNotes never appear in pagination, PDF, print, plain-text, or Fountain output.

## Non-goals
- Interoperability of ScriptNotes with other applications beyond bounded FDX preservation.

Blueprint: [features/script-notes.md](../../blueprints/features/script-notes.md)

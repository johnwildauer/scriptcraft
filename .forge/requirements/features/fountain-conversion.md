# Requirements: Fountain Conversion

## Purpose
Fountain export produces a separate, lossy, text-based copy of the screenplay for interchange. Native FDX stays the saved source of truth. Fountain import is not offered.

## Requirements

### Export lifecycle
- **REQ-FOUNTAIN-001:** The writer can export the screenplay as Fountain text from File › Export without changing the native path, clean/dirty state, history, selection, or views.
- **REQ-FOUNTAIN-002:** The system writes nothing when the writer cancels the save dialog.
- **REQ-FOUNTAIN-003:** The system suggests a `.fountain` filename derived from the active document name, or `Untitled Screenplay.fountain` when none is usable.
- **REQ-FOUNTAIN-004:** The system reports export failures without echoing document content. Serialization and size-limit failures write nothing. A write failure states the screenplay is unchanged and the output may be incomplete.

### Output format
- **REQ-FOUNTAIN-005:** The system serializes from the semantic document, independent of page layout and fonts. Output is UTF-8 with LF line endings and one trailing newline when nonempty.
- **REQ-FOUNTAIN-006:** The system maps elements to Fountain syntax: scene headings (forced with a leading period unless naturally recognized), character, dialogue, parenthetical, transition, lyrics, note, summary, and outline levels 1–3. Unmapped types export as Action.
- **REQ-FOUNTAIN-007:** The system keeps dialogue and parentheticals contiguous after their cue and marks the right-hand dual-dialogue cue. Orphaned dialogue exports as Action.
- **REQ-FOUNTAIN-008:** The system preserves page breaks, centered action, manual line breaks, and intentional empty dialogue lines where Fountain can represent them. Beat Board content is excluded.
- **REQ-FOUNTAIN-009:** The system represents Bold, Italic, Underline, and All Caps. Other formatting (strikethrough, font, size, color) is omitted without dropping visible text.
- **REQ-FOUNTAIN-010:** The system exports the title page as Fountain title keys (Title, Credit, Author, Source, Draft date, Contact, custom keys). Untyped paragraphs are classified heuristically by alignment and wording, for export presentation only.

## Non-goals
- Fountain import.
- Round-trip fidelity; Fountain output is lossy.

Code: `crates/scriptcraft-export/src/fountain.rs::export_fountain`

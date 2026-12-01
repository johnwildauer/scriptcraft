# Requirements: Title Page Editing

## Purpose
Writers edit title-page content on a dedicated surface while keeping a single screenplay document, shared history, and the same safe native save/reopen behavior as the body.

## Requirements

### Content and surface
- **REQ-TITLE-001:** The system provides Title Page editing in a separate native window within the same application and document session. Opening it starts no new process and creates no new document.
- **REQ-TITLE-002:** The main Script View shows body content only. The Title Page window shows title-page content only.
- **REQ-TITLE-003:** Reopening the Title Page editor focuses the existing window. Closing it closes only that view; closing the main window closes the Title Page window. No embedded panel replaces an unavailable window.
- **REQ-TITLE-004:** A new document from a built-in template keeps that template's complete ordered title-page paragraphs and literal placeholders. Stageplay and Dramatists Guild Musical keep their own sequences, not Screenplay boilerplate.
- **REQ-TITLE-005:** Script Title defaults to Underline and All Caps in the Screenplay template.
- **REQ-TITLE-006:** An imported title page keeps its ordered paragraphs, blank lines, alignment, styles, and header/footer. Metadata is not inferred from paragraph positions.
- **REQ-TITLE-007:** Only paragraphs inside TitlePage Content are editable titles. They may be type-less or carry any exact nonempty type key, resolved against the same document definitions as body paragraphs.
  - Headers, footers, dynamic labels, wrappers, and other title structures stay opaque and preserved; they are never typed, remapped, or given synthesized definitions.
- **REQ-TITLE-008:** Unsupported or ambiguous source mappings are rejected or left untouched rather than guessed.

### Viewing
- **REQ-TITLE-009:** Title Page zoom starts at 100% independent of body zoom. Title selection and zoom are transient and not restored from the document.
- **REQ-TITLE-010:** The Title Page status area shows page count, Timer, Appearance, zoom slider, and percentage, with no Body center guidance or Focus Mode. Appearance and the sprint timer are shared with the main window.
- **REQ-TITLE-011:** Managed TitlePage Content uses the same page layout, vertical policy, and text-decoration rendering as Body and Print. Non-Content title structures stay outside layout.
- **REQ-TITLE-012:** A focused collapsed selection on the Title Page shows a caret like Body. Range selections and unfocused surfaces show none.

### Invisibles
- **REQ-TITLE-013:** Body and Title Page invisibles visibility are independent per-document view flags. Toggling the flag from the View menu, shortcut, or toolbar Show/Hide affects the active editor surface only, including while the Title Page window is open.
- **REQ-TITLE-014:** The Title Page flag stays with the document while its window is closed.
- **REQ-TITLE-015:** Title invisibles use the same editor-only overlay as Body. They do not change content, selection, caret, pointer, IME, history, dirty state, layout, or output.

### Formatting and history
- **REQ-TITLE-016:** Title text supports Bold, Italics, Underline, All Caps, and Strikeout, and paragraph alignment Left, Center, Right, and Justified. Direct alignment overrides role defaults.
  - A style shows as selected when any intersecting run has it; alignment only when all selected paragraphs share it.
  - Unsupported source structures reject the edit without mutation.
- **REQ-TITLE-017:** Title edits share one undo/redo timeline with the body.
- **REQ-TITLE-018:** A TitlePage Content paragraph can change to another defined type key, or to no type. The change keeps text, runs, identity, formatting, opaque source, and selection.
- **REQ-TITLE-019:** Typed paragraph Leading and Spacing values apply to managed TitlePage Content when present, with no Title Page formatting menu, inline-typing patch, or context menu.
- **REQ-TITLE-020:** Managed TitlePage Content uses the same inline run normalization as Body, defined in [screenplay-editing.md](screenplay-editing.md). Very Tight leading is defined in [page-layout.md](page-layout.md).
- **REQ-TITLE-021:** Apply Template leaves title text, runs, order, and formatting unchanged and never copies template title content. Rules are in [native-document-lifecycle.md](native-document-lifecycle.md).

### Persistence
- **REQ-TITLE-022:** Save and Save As persist title text, run styles, alignment, and current definitions while preserving supported source structure. Save keeps the same session and both surface selections.
- **REQ-TITLE-023:** A failed edit, save, conflict, serialization, reread, or publication leaves prior live and destination state intact.
- **REQ-TITLE-024:** Opaque children and unknown attributes, including Bookmark, stay attached to their title paragraph through text, style, alignment, and type edits.
  - Split keeps them on the left paragraph only; join keeps only the survivor's own.
  - Whole-paragraph deletion removes them; undo restores the exact prior state.
- **REQ-TITLE-025:** The system does not promise byte-identical XML or universal Final Draft compatibility.

## Non-goals
- Bookmark is not a navigation, editing, or semantic feature.
- No Title Page formatting menu or context menu.

Blueprint: [features/title-page-editing.md](../../blueprints/features/title-page-editing.md)

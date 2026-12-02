# Requirements: Exports and Print

## Purpose
Writers create review copies without confusing them with the editable native screenplay. PDF, plain text, and native printing use the fixed Print layout and state their supported losses and options.

## Requirements

### Shared output
- **REQ-EXPORT-001:** The system provides a reviewable PDF and a plainly lossy text copy, neither confused with the native source.
- **REQ-EXPORT-002:** PDF, plain text, and native Print use the canonical Print composition, independent of viewport zoom. No output adds its own wrapping, repagination, or rescaling.
- **REQ-EXPORT-003:** Export and Print do not change project content, native path, saved baseline, dirty state, history, selection, zoom, or open views. Neither export marks the project clean.
- **REQ-EXPORT-004:** Editor invisibles, Beat Board cards, and Beat viewport state do not appear in any output.
- **REQ-EXPORT-005:** PDF and supported native Print include automatic cue suffixes and page-marker rows from the Print layout. Plain text and native FDX do not emit them; authored suffix text stays. Marker rules are in [page-layout.md](page-layout.md).

### PDF
- **REQ-EXPORT-006:** PDF places each line at its canonical baseline and each character at its canonical position.
- **REQ-EXPORT-007:** PDF embeds the used packaged Courier Prime faces unmodified. Eligible host faces embed whole, within licensing, format, and size bounds: TrueType or OpenType-CFF outlines, standalone or one face of a collection.
  - A collection face embeds as a single-face program built from that face's unchanged tables.
  - Variable, WOFF, and licence-restricted faces do not embed.
  - A host face that does not embed is drawn with a built-in Courier, Times, or Helvetica chosen from the face's pitch and serif class; characters outside Windows-1252 become `?`.
  - Missing glyphs are reported. Host-only fallbacks are reported separately.
  - Packaged-font failures are errors, not silent fallback.
- **REQ-EXPORT-008:** Underline and strikethrough are drawn from the resolved font's metrics. A mismatch is an output error, not a substituted ratio.
- **REQ-EXPORT-009:** Absent color is black and supported explicit RGB is literal. The fallback report lists categories and counts, never text or paths.
- **REQ-EXPORT-010:** Save As PDF on macOS and Windows shows one native save dialog, defaulting to the active FDX name with a `.pdf` extension, or `Untitled Screenplay.pdf` when none exists. Other platforms return an unsupported result.
  - Cancelling generates and writes nothing.
- **REQ-EXPORT-011:** Each PDF request starts with Include Title Page enabled and returns the choice with the destination. Title pages precede body pages; excluding them exports body pages only. The choice is not stored in the project.
- **REQ-EXPORT-012:** PDF font embedding does not promise visual parity with the editor or Final Draft. Native FDX remains canonical.

### Plain text
- **REQ-EXPORT-013:** Plain-text export states that element types, identities, and page layout are not preserved.
- **REQ-EXPORT-014:** Plain text emits display text from each Print-layout line, including All Caps presentation and Unicode uppercase expansion. Other elements keep canonical casing. Wrapping and HiddenText omission follow the Print layout.

### Native Print
- **REQ-EXPORT-015:** On macOS, File > Print and Command+P open one native Print panel with standard settings and a fresh Include Title Page choice, enabled by default.
  - Initial paper size is the document's paper size, application margins are zero, and scaling starts at 100%.
  - Accepted paper, orientation, and scaling choices are kept. Zero margins do not promise borderless output.
- **REQ-EXPORT-016:** Cancelling the Print panel creates no PDF or print operation. On acceptance, printing uses one immutable snapshot and submits one native operation without another panel or an external viewer.
- **REQ-EXPORT-017:** Print reports an unsuccessful operation as cancelled or failed. Reported success does not claim spooling or physical delivery.
- **REQ-EXPORT-018:** On Windows, File > Print and Control+P open the native Print UI with standard options and a fresh Title page Include/Omit choice. Preview and final pages share one captured request and the canonical Print composition.
  - A privacy-safe report lists font substitution, unverified face identity, coverage, and color fallback.
  - Cancellation, submission, completion, and failure are distinguished.
- **REQ-EXPORT-019:** Windows underline and strikethrough use the same canonical geometry as PDF, with no synthetic thickness.
- **REQ-EXPORT-020:** Windows Print does not promise visual parity, universal glyph coverage, or physical delivery.

### Dual dialogue
- **REQ-EXPORT-021:** Output uses canonical Print composition regardless of the active dual-dialogue group, with no editor-only group boundaries.
  - An active two-sided group uses two columns. An inactive group is laid out sequentially and emits every member once.
- **REQ-EXPORT-022:** Plain text emits all left-side lines before all right-side lines for each active group, including groups spanning pages.
- **REQ-EXPORT-023:** Inline alternate dialogue copies and orphaned alternate data do not appear in output. Deleting an owner does not expose alternate payload.

## Non-goals
- PDF and plain-text files do not replace the native project.
- No separate wrapping or pagination authority for any output.

Blueprint: [features/exports-and-print.md](../../blueprints/features/exports-and-print.md)

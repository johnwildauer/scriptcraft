# Feature Blueprint: Exports and Print

Requirements: [features/exports-and-print.md](../../requirements/features/exports-and-print.md)

## Composition
- [Layout and pagination](../components/layout-and-pagination.md) — canonical Print composition and document-point geometry
- [Editing session](../components/editing-session.md) — immutable project snapshot for output
- [Desktop adapters](../components/desktop-adapters.md) — native save and print panels, operation lifetimes, coordinator
- `crates/scriptcraft-export/src/lib.rs` — reusable bounded encoders; depends on model and layout only
- `crates/scriptcraft-export/src/pdf.rs`, `pdf_document.rs`, `pdf_font.rs`, `pdf_font_payload.rs`, `pdf_font_policy.rs` — PDF construction, complete-face font embedding, fallback reporting
- `crates/scriptcraft-export/src/text.rs` — plain-text output and loss reporting
- `crates/scriptcraft-export/src/fountain.rs::export_fountain` — Fountain serialization of semantic Project values
- `apps/scriptcraft/src/documents/output.rs` — output request assembly
- `apps/scriptcraft/src/platform/macos/macos_print_dialog.rs` — macOS save and Print panels, PDFKit operation
- `apps/scriptcraft/src/platform/windows/windows_print.rs`, `windows_print_document.rs` — Windows Print UI and vector drawing

## Flow
### PDF and text
1. Save As PDF enters the typed host-effect path; the native panel returns an accepted destination and, for PDF, the Include Title Page choice (REQ-EXPORT-010, REQ-EXPORT-011).
2. Only after acceptance does the adapter request Print composition from an immutable snapshot (REQ-EXPORT-002).
3. PDF takes one resolved-font environment plus exact face bytes and places lines and characters at canonical positions (REQ-EXPORT-006, REQ-EXPORT-007).
4. Plain text emits display text from Print lines and states its loss (REQ-EXPORT-013, REQ-EXPORT-014).
5. Bytes are written only to the accepted destination; session state is untouched (REQ-EXPORT-003).

### Native Print
1. Print opens the native panel asynchronously on the owner window (REQ-EXPORT-015, REQ-EXPORT-018).
2. Cancel ends before any composition, PDF or operation (REQ-EXPORT-016).
3. Acceptance binds panel settings to the pre-panel snapshot; then Print composition runs and one native operation is submitted.
4. macOS builds PDF bytes from the same snapshot as PDF export and submits through PDFKit; accepted paper, orientation and scaling pass through unchanged.
5. Windows draws immutable vector packages; preview and final share one package and drawing path.
6. The adapter reports cancel, failure or success only as far as the host API supports (REQ-EXPORT-017, REQ-EXPORT-020).

## Feature rules
- Panel acceptance precedes Print composition; cancel does no layout, construction or write.
- PDF, text and Print consume canonical Print layout; no output wraps, repaginates or rescales.
- macOS Print reuses the PDF bytes path and immutable environment-plus-payload snapshot.
- Output never mutates session state: dirty, baseline, history, selection, zoom, views.
- Cue suffixes and marker rows come from Print layout visual geometry; consumers derive no relationships of their own (REQ-EXPORT-005).
- Plain text follows authored source-line order and excludes generated geometry.
- Fountain and FDX serialize semantic values, so authored continuation text stays and generated text does not.
- Underline and strikethrough geometry is shared by PDF, macOS Print and Windows drawing; metric mismatch with the parsed payload face is an error (REQ-EXPORT-008, REQ-EXPORT-019).
- Packaged Courier Prime embeds complete and unmodified; packaged payload failures are errors.
- Host faces embed whole: glyf outlines as `CIDFontType2`, CFF outlines as `CIDFontType0` whose CIDs are the font's own (`pdf_font.rs::encode_complete_face`). A collection face is rebuilt as a single-face program (`pdf_font.rs::extract_collection_face`). Eligibility is `pdf_font_policy.rs::assess_host_face`.
- Base-14 and `?` substitution are host-only fallbacks; the Base-14 family follows the face (`pdf.rs::base14_family`).
- Missing embedded glyphs use GID 0 and are reported by category and count (REQ-EXPORT-009).
- Editor invisibles, Beat cards and alternate dialogue payloads never enter output (REQ-EXPORT-004, REQ-EXPORT-021, REQ-EXPORT-023).
- Print never goes through viewport painting, a temporary export file, or a second settings panel.
- The export crate owns no session mutation, destination picker, print panel or platform adapter.

## Decisions
- One canonical Print layout shared across PDF, text and native printing — no viewport geometry or output-side reflow.
- Native panels and operation lifetimes stay in desktop adapters; export stays read-only over document and session state.
- macOS panels are asynchronous document-modal sheets, not nested modal loops.

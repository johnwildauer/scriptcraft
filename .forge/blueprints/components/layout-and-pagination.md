# Component Blueprint: Layout and Pagination

## Responsibility
- Derives deterministic, backend-neutral page geometry in document points from semantic content and a resolved `LayoutEnvironment` (REQ-LAYOUT-001).
- Owns wrapping, pagination, speech fragmentation, source/display maps, interaction indexes, and the disposable layout caches.
- Consumers: Script View and Title Page editing, Print/PDF/plain-text output ([exports-and-print](../features/exports-and-print.md)), Beat and Script Note card text, Story Map scene projection.

## Code
- `crates/scriptcraft-layout/src/inputs.rs` — `LayoutEnvironment`, `LayoutPurpose`, `ContinuationLayoutInput`, `resolve_effective_paragraph`, `resolve_effective_text_style`
- `crates/scriptcraft-layout/src/geometry.rs` — `ScreenplayLayout`, `LayoutPage`, `LayoutLine`, `LayoutError`
- `crates/scriptcraft-layout/src/paginate.rs` — `ScreenplayLayout::build_with_composition_and_environment`, page placement
- `crates/scriptcraft-layout/src/wrap.rs` — per-scalar wrapping, source/display remapping, atomic expansion boundaries
- `crates/scriptcraft-layout/src/spans.rs` — positioned styled spans and decorations
- `crates/scriptcraft-layout/src/speech_pagination.rs` — `place_speech`
- `crates/scriptcraft-layout/src/generated.rs` — `prepare_generated_text`: measured MORE/CONT'D rows and suffixes
- `crates/scriptcraft-layout/src/title_page.rs`, `crates/scriptcraft-layout/src/dual_dialogue.rs` — Title Page and active dual-column composition
- `crates/scriptcraft-layout/src/interaction.rs` — source-mapped queries: hit test, caret, Up/Down, `first_line_for_element`
- `crates/scriptcraft-layout/src/cache/` — `LayoutCache`; wrap and prepared-Body entries
- Feature projections hosted here, rules in the feature blueprints: `crates/scriptcraft-layout/src/beat_board.rs`, `crates/scriptcraft-layout/src/script_note.rs`, `crates/scriptcraft-layout/src/story_map.rs`, `crates/scriptcraft-layout/src/generated.rs`
- Inputs come from `crates/scriptcraft-model/src/typography.rs` (`DocumentFontEnvironment`, `EffectiveTextStyle`) and `crates/scriptcraft-model/src/layout_inputs.rs` ([document-model](document-model.md))

## Contracts
- **Invariants:**
  - One source-mapped layout is authoritative for pagination, hit testing, caret, selection, navigation, and Print; same effective inputs give the same layout (REQ-LAYOUT-001).
  - `LayoutEnvironment` carries page-only inputs, the prepared resolved-font environment, and the neutral title style; every build and cache lookup requires it. It is transient, never Project or FDX state.
  - Layout values resolve from the exact current open definition, then only the direct override keyed to the same stable identity. A missing definition is an invalid input; there is no guessed fallback.
  - `PaginateAs` is pagination policy only: keep-with-next for Scene Heading, Character, Parenthetical; it never creates structural identity.
  - Only editable TitlePage Content enters layout; every other title structure is opaque.
  - Purposes are Body editor, Title Page editor, and Print with/without title page. Print ignores zoom, palette, host advances, and transient active dual grouping. HiddenText is subdued in editors and omitted in Print.
  - Wrapping, alignment, justification, and display-boundary offsets use resolved per-scalar advances. All Caps is display-only; its display/source map keeps UTF-8 boundaries across expansions.
  - Each line carries canonical UTF-8 source ranges and a display-to-source map. Body hit testing excludes title pages; ties break by document order.
  - Geometry is 72-points-per-inch with fixed-point hundredths. TopMargin is the first line-box top; baseline is line top plus retained per-line ascent; the next line top advances by full effective leading.
  - Page fit compares each candidate's final natural bottom (baseline minus natural descent) with paper height minus BottomMargin. Ink never controls leading, wrapping, or clipping.
  - Leading derives from effective style size: Courier 1.0x, Proportional 1.2x, per exact resolved face. Each line takes the maximum over the base style and styles present on that line, then Spacing, then DocumentLeading and paragraph Leading point adjustments. Formulas live in code.
  - SpaceBefore is whole units of the element's base size times effective base leading; it applies only between same-page paragraphs.
  - Decoration geometry derives from the resolved face; it never affects advances, wrapping, leading, or pagination.
  - Spans split wherever `EffectiveTextStyle` differs, including `background`; highlight never changes advances or line breaks.
  - A definition's highlight is the base `background`; a run's own Background replaces it. All Lowercase displays lowercase unless All Caps is in effect.
  - Pagination is complete on every layout build; oversized content spills with bounded forward progress, no infinite loops, no unbounded blank pages.
  - Speech pagination (`speech_pagination.rs::place_speech`): keep a speech whole when it fits; otherwise try legal fragments in remaining space first. Fragments split only at structural boundaries, keep the cue, suffix, and leading Parenthetical chain with Dialogue, and prefer two Dialogue lines per side.
  - Among viable fragments, prefer the latest sentence end, else the latest wrapped line. Relax to one line only for progress; authored page starts stay authoritative (REQ-LAYOUT-030 to REQ-LAYOUT-034).
  - Marker rows are measured before a break commits; impossible geometry drops only the rows needed to progress and never makes a marker-only page. Active dual oversized spill is marker-free (REQ-LAYOUT-037, REQ-LAYOUT-038).
  - Generated rows and inline fragments are not document content and sit outside source interaction traversal (`LayoutPage::generated_visual_order`; REQ-LAYOUT-039).
  - Active dual projection comes from the source group's ordered members and exact capabilities; otherwise every member lays out once, sequentially (REQ-LAYOUT-012). A fitting active group places atomically. See [dual-dialogue](../features/dual-dialogue.md).
  - Caches are discardable. A hit equals a fresh build. Fingerprints only select candidates; reuse requires full equality of content, runs, definitions, direct values, resolved faces, metrics, and limits.
  - Complete layouts reuse by session revision plus effective inputs and presentation. Prepared Body and wrap entries are keyed by shared owner pointer, revision, and environment; both are bounded by entries and bytes.
  - Replacing definitions invalidates through revision and definition identity; no template-specific cache path (REQ-LAYOUT-011).
- **Interfaces:**
  - `LayoutCache::get_or_build_*` lookups for Body and Title Page.
  - Positioned spans always carry a resolved style and scalar boundary offsets; PDF, plain text, and Windows print consume Print layout without rewrapping.
  - Per-element line index serves the ruler (`ScreenplayLayout::first_line_for_element`); the ruler is a display projection, not a second geometry resolver.
  - Source/display remapping in `wrap.rs` is monotonic and linear.
- **Rules:** Beat card body paragraphs resolve their own `EffectiveParagraph` from direct settings: left = left indent − 48 pt from the card border, floored at the padding; right = card padding.
- **Must not:** depend on export or app crates; call XML, filesystem, painting, PDF, or plain-text code; own host font discovery or zoom; include viewport, palette, native scale, or galley data in any cache identity.

## Decisions
- Document-point geometry with explicit resolved-font metrics is authoritative; desktop rasterization supplies glyph images only and cannot change glyph count, order, advances, wrapping, alignment, or page geometry ([desktop-adapters](desktop-adapters.md)).
- No incremental pagination; only complete-layout reuse and owner-local prepared reuse — keeps reuse provably equal to fresh layout.
- Card text (Beat, Script Note) reuses wrapping without screenplay pagination and stays out of Print ([beat-board](../features/beat-board.md), [script-notes](../features/script-notes.md)).

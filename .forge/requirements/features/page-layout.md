# Requirements: Page Layout

## Purpose
Writers edit continuously yet see the predictable fixed-page result the screenplay will print. Page geometry, source mapping, interaction, and zoom stay coherent as the document is edited and viewed.
In: pagination, Body view modes, leading, ruler, page indicator and zoom, appearance, MORE/CONT'D and dialogue page fragmentation. Out: Print/PDF composition ([Exports and Print](exports-and-print.md)), typing flow ([Screenplay Editing](screenplay-editing.md)).

## Requirements

### Deterministic layout
- **REQ-LAYOUT-001:** The system produces the same pages and source mapping for the same screenplay, element definitions, direct formatting, page layout, and resolved fonts, regardless of zoom, palette, or viewport.
  - Repeated layout of unchanged content equals a fresh layout.
- **REQ-LAYOUT-002:** Layout applies the complete current element definition plus only its matching direct overrides. Canonical text is never padded with spaces or tabs to simulate indentation.
- **REQ-LAYOUT-003:** Wrapping honors paragraph bounds, first-line indent, and per-glyph advances in the editor and in print output alike, with no separate text-width limit.
- **REQ-LAYOUT-004:** Long text and oversized elements wrap or split safely and always make progress: no infinite loop, no unbounded blank pages.
- **REQ-LAYOUT-005:** Alignment, first-line indent, left/right indents, spacing, leading, PaginateAs, and explicit page starts each affect only their own behavior.
  - Invalid indent pairs fall back to the definition pair, then to page margins; first-line indent falls back to the definition, then zero.
- **REQ-LAYOUT-006:** PaginateAs grants keep-with-next only for Scene Heading, Character, and Parenthetical. Other values grant no capability.
- **REQ-LAYOUT-007:** Font family, size, weight, italic, underline, strikeout, capitalization, hidden text, and color from definitions and direct runs affect presentation. A definition can also set all lowercase and a highlight; a run's own highlight replaces the definition's, and all caps wins over all lowercase. Fallbacks are bounded and never rewrite source settings.
- **REQ-LAYOUT-008:** All Caps changes display only; canonical text and source positions stay valid. Hidden-text elements stay visible, subdued, and editable in the editor and are omitted from print, PDF, and plain text.
- **REQ-LAYOUT-009:** Underline and strikethrough follow the resolved face's metrics at the run's size and never change advances, wrapping, line height, or pagination.
- **REQ-LAYOUT-010:** Direct paragraph formatting overrides only its matching definition setting; invalid values stay preserved and fall back independently.
  - Splitting a paragraph does not copy direct formatting. Joining that would lose direct formatting is rejected without changing the document.
- **REQ-LAYOUT-011:** Replacing definitions (Apply Template) invalidates all derived layout; reused output equals fresh layout. Apply does not correct content to make layout fit.
- **REQ-LAYOUT-012:** A retained dual-dialogue container whose members do not form an active two-sided projection stays valid and lays out its members once each, in sequential body order.
- **REQ-LAYOUT-013:** An edit that cannot be shown to preserve the document and its imported source content is checked fully or rejected. A rejected edit leaves document, selection, history, save state, and layout unchanged.
- **REQ-LAYOUT-046:** Text is positioned one character at a time from the resolved font's advance widths, in the editor and in every output. There is no kerning, no ligature substitution, and no bidirectional reordering; right-to-left characters render unjoined in logical order and never disappear.

### Leading, spacing, and inline size
- **REQ-LAYOUT-014:** Document Leading offers Normal, Loose, Tight, and Very Tight. Paragraph Leading offers Very Tight, Tight, Regular, and Loose; Very Tight is written to FDX as `Very Tight`.
  - Tight is −1 point and Very Tight −2; document and paragraph adjustments add. Definition-owned `Single` equals Regular.
- **REQ-LAYOUT-015:** A line's height follows the tallest style present on that visual line, multiplied by Spacing (Single, 1.5, Double); leading adjustments are added after, not multiplied. Result is always positive.
- **REQ-LAYOUT-016:** Space Before is 0, 1, 2, or 3 times the element's base font size, scaled by its effective leading. It applies only between paragraphs on the same page, never at the top of a fresh page.
- **REQ-LAYOUT-017:** A direct paragraph-format edit starts from the current element's complete paragraph settings, overlays existing direct values, and overwrites only the chosen field. Unrecognized imported values stay source-owned with no numeric meaning.
- **REQ-LAYOUT-018:** Inline run Size accepts 1–1000 points with hundredth-point precision. Invalid, zero, negative, or over-limit values stay source-owned and use the bounded fallback.

### Interaction geometry
- **REQ-LAYOUT-019:** Caret placement, pointer hit testing, and vertical movement use canonical text boundaries and the real, variable-height line boxes, breaking ties by document order. Title Page content is excluded from Body hit testing and navigation.
- **REQ-LAYOUT-020:** Scrolling and viewport changes never alter page dimensions, source mapping, page count, or interaction ownership. Off-screen pages may skip painting but stay reachable.
- **REQ-LAYOUT-021:** Glyph baselines, selection, IME text, decorations, and caret reveal share one line-box model. The caret is drawn slightly lower than its line box as a presentation offset only. Glyphs are never clipped vertically.
- **REQ-LAYOUT-022:** Page-edge breathing room scrolls with the pages, with separate space before the first and after the last page. Scrollbars appear only on overflow, change no page geometry, and never block text selection outside their strips.

### Script View modes
- **REQ-LAYOUT-023:** Body Script View offers Page View, Normal View, and Speed View over the same pages. Pagination, page count, source mapping, zoom, and the centered paper-width column are identical in all three.
  - Page View shows backdrop with per-page paper and border.
  - Normal View paints the paper color across the backdrop with no per-page border and a thin rule between pages, none after the last.
  - Speed View crops each page to its printable area, removing only top and bottom margins, with no gaps; it never reflows or joins pages.
- **REQ-LAYOUT-024:** Pointer, caret, selection, navigation, IME, dual-dialogue boundaries, and page-status all use the presented-page coordinates of the active mode.
- **REQ-LAYOUT-025:** The mode is per-window and defaults to Page View. It is restored from the document's saved view state on Open and written on Save. It never changes content, revision, dirty state, undo history, zoom, or output.
- **REQ-LAYOUT-026:** The Title Page viewport is always in Page View, whatever the Body mode.

### Ruler
- **REQ-LAYOUT-027:** With the global ruler preference on, Body Script View shows one pinned ruler between toolbar and viewport in every mode. Title Page and Beat Board never show one.
- **REQ-LAYOUT-028:** The ruler bar matches the first presented page's left edge and width. Ticks mark eighth, half, and whole inches of the paper width from zero; whole-inch labels start at 1 and appear only for full inches inside the page.
- **REQ-LAYOUT-029:** Three markers show the focused paragraph's first-line indent, left bound, and right bound, including direct overrides and dual-column geometry. They are display-only and never change layout or editing.

### Dialogue continuation and fragmentation
- **REQ-LAYOUT-030:** A speech that fits the current page stays whole, unless an authored page start falls inside it. Otherwise layout tries legal fragments in the remaining space before moving it, even if the remainder would fit a fresh page.
- **REQ-LAYOUT-031:** Fragments are legal only at structural boundaries. The first fragment keeps the cue, cue suffix, and leading Parenthetical chain with spoken Dialogue; later Parenthetical chains stay with the Dialogue they introduce.
- **REQ-LAYOUT-032:** Each side of a break keeps at least two Dialogue lines where structure and geometry allow.
- **REQ-LAYOUT-033:** Among viable breaks, layout picks the latest sentence end, or else the latest wrapped line. On an occupied page it never relaxes the outgoing minimum; after moving, it retries the whole remainder and preferred fragments.
- **REQ-LAYOUT-034:** Layout relaxes to one line per side only when needed to make progress. Authored page starts stay authoritative.
- **REQ-LAYOUT-035:** A speech broken across pages ends the page with a bottom marker, `(MORE)` by default, and resumes with a top marker, `(MORE) (CONT'D)` by default: both literal parts on one row, no character name.
- **REQ-LAYOUT-036:** The cue gets the configured top suffix, `(CONT'D)` by default, only for a repeated speaker within one headed scene. A new scene resets the relationship. The suffix uses the cue's typography.
- **REQ-LAYOUT-037:** Marker rows are measured before a break commits. If marker geometry cannot fit, only the rows needed for progress are dropped; no marker-only pages, no loops, source order intact.
- **REQ-LAYOUT-038:** Active two-column dialogue never gets page markers and keeps its bounded oversized fallback.
- **REQ-LAYOUT-039:** Generated suffixes and marker rows are not document content. Caret, selection, navigation, clipboard, and semantic exports ignore them; clicking one lands at the nearest authored boundary.
- **REQ-LAYOUT-040:** Document → Mores and Continueds opens one settings window for automatic continueds, bottom of page, top of next page, and their two marker strings.
  - Editing the bottom string also changes the first part of the top row; each toggle controls only its own row. The imported marker font is kept and not editable.
  - OK applies one atomic change; Cancel, Escape, and close discard the draft. No-op or invalid edits change nothing.
- **REQ-LAYOUT-041:** Markers and suffixes appear in PDF and native Print from a fresh canonical Print layout with no output-side repagination. Plain text, Fountain, and FDX omit them.

### Page indicator, zoom, and appearance
- **REQ-LAYOUT-042:** The page indicator shows the one-based sheet most overlapping the viewport (earlier on ties, nearest when none overlap) of the total, including any title page. It tracks scroll, resize, zoom, and reflow, not the caret.
  - Stale or missing geometry keeps the last value; startup and a replaced document show unavailable until geometry exists.
- **REQ-LAYOUT-043:** Page zoom runs 75–300% by whole percent through a slider and a menu of 75, 90, 100, 125, 150, 175, 200, 250, and 300%, sharing one value. At 100% the page matches paper width; wider content scrolls horizontally.
- **REQ-LAYOUT-044:** Zoom is presentation only: it never changes pagination, source mapping, output, content, or history. It is restored on Open and saved with the document. Native pinch adjusts the same zoom within limits.
- **REQ-LAYOUT-045:** Appearance offers System, Day, Night, and Midnight, chosen globally and applied before first render. System resolves to Day or Night only; Midnight is explicit and darker than Night.
  - Text, IME text, selection, and caret keep readable contrast. Appearance never affects content, layout, zoom, or output. Persistence rules: [User Settings](user-settings.md).

## Non-goals
- Matching other screenplay applications' pagination for imported FDX, or Final Draft pixel parity.

## Constraints
- The document owns its page layout; absent, it defaults to 612×792 points, 72-point top and bottom margins, Normal leading. Malformed values fall back field by field, and source bytes stay unchanged.
- Layout geometry is OS-independent document points; zoom, palette, and native scale never enter it.

Blueprint: [features/page-layout.md](../../blueprints/features/page-layout.md)

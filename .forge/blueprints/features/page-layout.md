# Feature Blueprint: Page Layout

Requirements: [features/page-layout.md](../../requirements/features/page-layout.md)

## Composition
- [Layout and pagination](../components/layout-and-pagination.md) — document-point geometry, wrapping, pagination, speech fragmentation algorithm, leading, caches, source maps
- [Document model](../components/document-model.md) — effective PageLayout, element definitions, Project-owned dialogue continuation settings
- [FDX preservation and storage](../components/fdx-preservation-and-storage.md) — reads/writes `MoresAndContinueds`, view state (Body mode, zoom)
- [Editing session](../components/editing-session.md) — validated live content, atomic settings transactions
- [Desktop adapters](../components/desktop-adapters.md) — page geometry, painting, pointer, font environment
- `crates/scriptcraft-model/src/dialogue_continuation.rs` — settings value, speech relationships, generated suffix/marker text
- `crates/scriptcraft-model/src/cue_heading_parser.rs` — cue/scene-heading parsing used for same-scene repeated-speaker detection
- `crates/scriptcraft-fdx/src/mores_and_continueds.rs` — FDX import/reconcile of the five owned settings
- `crates/scriptcraft-fdx/src/dialogue_continuation_output.rs` — Print-facing continuation output
- `crates/scriptcraft-session/src/editing/dialogue_continuation_settings.rs` — settings candidate and transaction
- `crates/scriptcraft-layout/src/speech_pagination.rs::place_speech` — whole/fragment placement with marker reservation
- `apps/scriptcraft/src/commands/dialogue_continuation.rs` — typed settings command handler
- `apps/scriptcraft/src/widgets/dialogue_continuation_settings.rs` — Mores and Continueds window
- `apps/scriptcraft/src/views/script/ruler.rs` — ruler geometry, cache, paint

## Flow

### MORE/CONT'D and dialogue fragmentation
1. FDX `MoresAndContinueds` populates Project settings; the first direct root element wins, later duplicates stay retained and inert (REQ-LAYOUT-040).
2. Session supplies current content plus effective settings to layout; speech relationships are derived fresh per layout, never stored (REQ-LAYOUT-036).
3. `place_speech` keeps a fitting speech whole, else tries legal fragments in remaining space before moving it (REQ-LAYOUT-030..034).
4. Marker rows for each actual break are measured and reserved with the fragment; if they cannot fit, only rows needed for progress drop (REQ-LAYOUT-035, REQ-LAYOUT-037).
5. Active dual dialogue skips markers and keeps its oversized fallback (REQ-LAYOUT-038).
6. Editor and Print consume the same layout; generated rows are geometry, not content (REQ-LAYOUT-039, REQ-LAYOUT-041).
7. Mores and Continueds window edits a draft; OK submits one session transaction, Cancel discards (REQ-LAYOUT-040).

### Script View modes
1. One complete layout stays authoritative in Page, Normal, Speed (REQ-LAYOUT-023).
2. Desktop derives presented-page rectangles and one document-Y offset per page from the Body mode; Speed offsets by each page's content top with no gaps.
3. Pointer, caret, selection, IME, dual-dialogue bounds, and page status use presented-page coordinates (REQ-LAYOUT-024, REQ-LAYOUT-042).
4. Body mode is per-window, initialized from FDX `SplitState/ScriptPanel` on Open and captured on Save (REQ-LAYOUT-025). Title Page always resolves Page (REQ-LAYOUT-026).

### Ruler
1. Root Body projects the global ruler preference above the scroll area, outside layout content (REQ-LAYOUT-027).
2. After scroll composition, the bar takes the first presented page's left and width at that frame's scale (REQ-LAYOUT-028).
3. Markers come from the indexed first-line layout query for the focused paragraph, honoring direct overrides and dual columns (REQ-LAYOUT-029).
4. Menu and toolbar entries live in [desktop-workspace](desktop-workspace.md).

### Geometry and interaction
1. Layout resolves definitions, direct overrides, and resolved fonts into source-mapped geometry (REQ-LAYOUT-001..003).
2. Interaction uses canonical boundaries and real line boxes; viewport size and scroll never change pagination (REQ-LAYOUT-019..020).
3. Leading, Spacing, Space Before, and inline Size follow layout-and-pagination (REQ-LAYOUT-014..018).

## Feature rules
- Zoom, palette, scroll, and Body mode are presentation offsets; none enter layout input or cache identity.
- Generated suffix and marker rows never alter canonical source positions, scene ownership, semantic exports, or history.
- Ruler paint never responds to input or alters layout, Project, or FDX state; one ruler exists, for root Body only.
- Ruler tick plan and labels cache by effective paper width only; focus markers recompute each frame.
- Caret reveal uses the visually translated rectangle; IME stays on the canonical line rectangle (REQ-LAYOUT-021).
- Underline/strikethrough geometry comes from resolved face metrics and never affects advances or pagination (REQ-LAYOUT-009).
- Dialogue continuation settings do not edit marker font or Scene Breaks; those stay retained FDX data.
- PDF and Print consume the complete Print layout without output-side wrapping or repagination.

## Decisions
- Fragmentation is decided in layout, not in export or desktop — one pass keeps editor and Print identical.
- Speech relationships are derived, not persisted — avoids stale state and keeps FDX free of generated rows.
- Ruler lives outside layout content — it is chrome and must not influence pagination or page geometry.

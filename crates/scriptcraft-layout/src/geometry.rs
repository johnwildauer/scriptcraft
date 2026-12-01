use super::{
    inputs::{EditorGroupBoundary, LayoutComposition, LayoutPurpose},
    interaction::{BodyLineIndexEntry, LineLocation},
};
use crate::inputs::LayoutEnvironment;
use scriptcraft_model::{
    formatting::{FixedPoint, ParagraphAlignment, SourceLayoutSettings},
    typography::ScaledDecorationGeometry,
    ElementTypeKey, LayoutInputs, ModelError, StableId,
};
use std::sync::Arc;

pub const POINTS_PER_INCH: u32 = 72;
pub(super) const DUAL_DIALOGUE_COLUMN_GAP_POINTS: i64 = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Precise signed rectangle in hundredths of a point. Layout and output
/// consumers use this representation and its single conversion rule; `Rect`
/// is the rounded integer-point projection exposed for page-level geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedRect {
    pub x: FixedPoint,
    pub y: FixedPoint,
    pub width: FixedPoint,
    pub height: FixedPoint,
}

impl FixedRect {
    pub fn bottom(self) -> FixedPoint {
        FixedPoint::from_raw(self.y.raw().saturating_add(self.height.raw()))
    }
}

/// The selected leading advance/line-box height, canonical baseline offset,
/// and natural font-table extents. Leading advances line tops; the baseline is
/// the line-box top plus its resolved offset, and the natural bottom is used
/// only for pagination fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineVerticalMetrics {
    pub leading: FixedPoint,
    pub natural_ascent: FixedPoint,
    pub natural_descent: FixedPoint,
    pub baseline_offset: FixedPoint,
}

/// Return the metric-based bottom extent for a candidate line at `line_box_top`.
/// Signed descent is subtracted from the canonical baseline; for the usual
/// negative descent this extends the fit boundary below the baseline.
pub(super) fn natural_bottom(line_box_top: FixedPoint, metrics: LineVerticalMetrics) -> FixedPoint {
    FixedPoint::from_raw(
        line_box_top
            .raw()
            .saturating_add(metrics.baseline_offset.raw())
            .saturating_sub(metrics.natural_descent.raw()),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceRange {
    pub element: usize,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutLine {
    pub page: usize,
    pub element_type: Option<ElementTypeKey>,
    pub element: usize,
    pub source: SourceRange,
    pub text: Arc<str>,
    /// Display-only text; canonical `text` and source byte ranges are untouched.
    pub display_text: Arc<str>,
    /// Source-character to display-character spans, relative to this line's
    /// display text and absolute within the canonical element text.
    pub display_source_map: Arc<[DisplaySourceSegment]>,
    /// Per-run display and canonical geometry derived from resolved typography.
    pub spans: Arc<[PositionedStyledSpan]>,
    /// Source-less generated inline fragments. Authored interaction continues
    /// to use only this line's canonical source maps and spans.
    pub generated_inline_fragments: Arc<[GeneratedInlineFragment]>,
    /// Effective paragraph alignment before alignment shifts the line geometry.
    pub alignment: ParagraphAlignment,
    /// Left anchor before alignment shifts the line; includes a first-visual-line indent.
    pub unaligned_line_left: FixedPoint,
    /// Text extent after first-line indent and alignment. The rectangle shares
    /// paragraph/span y and leading-sized height; baseline is top + offset.
    pub geometry: FixedRect,
    /// Full paragraph bounds, retained separately for hit testing and measure.
    /// It shares the line's y and leading-sized height.
    pub paragraph_bounds: FixedRect,
    /// Per-visual-line selected leading and natural metric extent.
    pub vertical_metrics: LineVerticalMetrics,
    /// Rounded integer-point projection of the canonical fixed-point geometry.
    pub rect: Rect,
    pub keep_with_next: bool,
    pub oversized: bool,
}

impl LayoutLine {
    /// The canonical baseline uses this line's resolved vertical offset from
    /// its line-box top; subsequent line tops still advance by full leading.
    pub fn baseline_y(&self) -> FixedPoint {
        FixedPoint::from_raw(
            self.geometry
                .y
                .raw()
                .saturating_add(self.vertical_metrics.baseline_offset.raw()),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionedStyledSpan {
    pub display_text: Arc<str>,
    pub source: SourceRange,
    pub display_source_map: Arc<[DisplaySourceSegment]>,
    /// The resolved style used for face selection and color policy.
    pub resolved_text_style: scriptcraft_model::typography::EffectiveTextStyle,
    pub geometry: FixedRect,
    /// Canonical x offsets for every display-character boundary in this span.
    /// The vector starts at zero and ends at the span's laid-out width.
    pub display_boundary_offsets: Arc<[FixedPoint]>,
    pub underline: bool,
    pub strikethrough: bool,
    pub underline_geometry: Option<ScaledDecorationGeometry>,
    pub strikethrough_geometry: Option<ScaledDecorationGeometry>,
}

/// The existing canonical source paragraph associated with generated geometry
/// for invalidation. This references an authored ID; it is not generated or a
/// canonical owner for the generated text itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GeneratedSourceOwner {
    pub id: StableId,
}

/// Generated content categories supported by dialogue pagination consumers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GeneratedContentKind {
    AutomaticCharacterContinuation,
    DialogueBottomMarker,
    DialogueTopMarker,
}

/// Deterministic tie-breaker among generated objects on one page/line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GeneratedVisualOrder(pub u32);

/// A measured styled span with no semantic source range or source map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasuredStyledSpan {
    pub display_text: Arc<str>,
    pub resolved_text_style: scriptcraft_model::typography::EffectiveTextStyle,
    pub geometry: FixedRect,
    /// One fixed-point x offset for every displayed-character boundary.
    pub display_boundary_offsets: Arc<[FixedPoint]>,
    pub underline: bool,
    pub strikethrough: bool,
    pub underline_geometry: Option<ScaledDecorationGeometry>,
    pub strikethrough_geometry: Option<ScaledDecorationGeometry>,
}

/// One measured visual line, common to source-less generated geometry only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasuredTextLine {
    pub display_text: Arc<str>,
    pub spans: Arc<[MeasuredStyledSpan]>,
    pub alignment: ParagraphAlignment,
    pub geometry: FixedRect,
    pub paragraph_bounds: FixedRect,
    pub vertical_metrics: LineVerticalMetrics,
}

impl MeasuredTextLine {
    pub fn baseline_y(&self) -> FixedPoint {
        FixedPoint::from_raw(
            self.geometry
                .y
                .raw()
                .saturating_add(self.vertical_metrics.baseline_offset.raw()),
        )
    }

    /// Translate measured text vertically without inventing source geometry.
    pub fn translated_y(&self, delta: FixedPoint) -> Self {
        let mut line = self.clone();
        line.geometry.y = FixedPoint::from_raw(line.geometry.y.raw().saturating_add(delta.raw()));
        line.paragraph_bounds.y =
            FixedPoint::from_raw(line.paragraph_bounds.y.raw().saturating_add(delta.raw()));
        let mut spans = line.spans.to_vec();
        for span in &mut spans {
            span.geometry.y =
                FixedPoint::from_raw(span.geometry.y.raw().saturating_add(delta.raw()));
        }
        line.spans = spans.into();
        line
    }
}

/// Complete measured generated paragraph. Empty/Unicode-whitespace-only input
/// is represented by `None` from preparation and therefore occupies no row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasuredGeneratedText {
    pub text: Arc<str>,
    pub lines: Arc<[MeasuredTextLine]>,
    pub bounds: FixedRect,
}

/// Generated inline fragment tied to an associated source owner for
/// invalidation, but deliberately carrying no editable source range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedInlineFragment {
    pub kind: GeneratedContentKind,
    pub source_owner: GeneratedSourceOwner,
    pub visual_order: GeneratedVisualOrder,
    pub line: MeasuredTextLine,
}

impl GeneratedInlineFragment {
    pub fn translated(&self, delta_x: FixedPoint, delta_y: FixedPoint) -> Self {
        let mut fragment = self.clone();
        fragment.line = fragment.line.translated_y(delta_y);
        fragment.line.geometry.x =
            FixedPoint::from_raw(fragment.line.geometry.x.raw().saturating_add(delta_x.raw()));
        let mut spans = fragment.line.spans.to_vec();
        for span in &mut spans {
            span.geometry.x =
                FixedPoint::from_raw(span.geometry.x.raw().saturating_add(delta_x.raw()));
        }
        fragment.line.spans = spans.into();
        fragment
    }
}

/// A source-less generated paragraph row; a wrapped row may contain several
/// measured visual lines but never creates empty authored source lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedRow {
    pub kind: GeneratedContentKind,
    pub source_owner: GeneratedSourceOwner,
    pub visual_order: GeneratedVisualOrder,
    pub measured: MeasuredGeneratedText,
}

impl GeneratedRow {
    pub fn translated_y(&self, delta: FixedPoint) -> Self {
        let mut row = self.clone();
        let mut lines = row.measured.lines.to_vec();
        for line in &mut lines {
            *line = line.translated_y(delta);
        }
        row.measured.lines = lines.into();
        row.measured.bounds.y =
            FixedPoint::from_raw(row.measured.bounds.y.raw().saturating_add(delta.raw()));
        row
    }
}

/// Borrowed generated visual item. This traversal is intentionally distinct
/// from authored line/caret/selection traversal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedVisualItemRef<'a> {
    Inline(&'a GeneratedInlineFragment),
    Row(&'a GeneratedRow),
}

impl GeneratedVisualItemRef<'_> {
    fn key(self) -> (i64, GeneratedVisualOrder, u8) {
        match self {
            Self::Inline(fragment) => (fragment.line.geometry.y.raw(), fragment.visual_order, 0),
            Self::Row(row) => (row.measured.bounds.y.raw(), row.visual_order, 1),
        }
    }
}

/// A borrowed core line selected by an immutable location query.
///
/// The page index is the line's owning page in `ScreenplayLayout::pages`; no
/// internal line-index representation is exposed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocatedLayoutLine<'a> {
    pub page_index: usize,
    pub line: &'a LayoutLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySourceSegment {
    pub display_start: usize,
    pub display_end: usize,
    pub source_start: usize,
    pub source_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutPage {
    pub number: usize,
    pub title_page: bool,
    pub bounds: Rect,
    pub content_bounds: Rect,
    pub lines: Vec<LayoutLine>,
    /// Generated page rows, kept outside authored source lines and indexes.
    pub generated_rows: Vec<GeneratedRow>,
    pub occupied_lines: u32,
    /// The top of the next line box. On a fresh page this is TopMargin; after
    /// placement it advances by the preceding line's effective leading.
    pub(super) next_line_top: FixedPoint,
}

impl LayoutPage {
    /// Deterministic page visual order, separate from authored interaction order.
    pub fn generated_visual_order(&self) -> Vec<GeneratedVisualItemRef<'_>> {
        let mut items = self
            .lines
            .iter()
            .flat_map(|line| {
                line.generated_inline_fragments
                    .iter()
                    .map(GeneratedVisualItemRef::Inline)
            })
            .chain(self.generated_rows.iter().map(GeneratedVisualItemRef::Row))
            .collect::<Vec<_>>();
        items.sort_by_key(|item| item.key());
        items
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenplayLayout {
    pub inputs: LayoutInputs,
    pub(super) layout_environment: Arc<LayoutEnvironment>,
    pub source_settings: SourceLayoutSettings,
    pub purpose: LayoutPurpose,
    pub composition: LayoutComposition,
    /// The identity resolved against this project's current group records.
    /// Print and stale Body identities always expose `None`.
    pub active_group_id: Option<StableId>,
    /// Editor-only boundary metadata; always empty for Print and inactive Body.
    pub editor_group_boundaries: Vec<EditorGroupBoundary>,
    pub pages: Vec<LayoutPage>,
    pub(super) element_line_index: Vec<Vec<LineLocation>>,
    pub(super) body_line_index: Vec<BodyLineIndexEntry>,
    pub(super) body_line_y_order: Vec<usize>,
    pub(super) body_lines_by_element: Vec<Vec<usize>>,
    pub(super) title_line_index: Vec<BodyLineIndexEntry>,
    pub(super) title_lines_by_element: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caret {
    pub element: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutError {
    pub kind: LayoutErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutErrorKind {
    Model(ModelError),
    InvalidProfile,
    InvalidPosition,
    NoGeometry,
    UnsupportedDocumentLeading,
    InvalidEffectiveLeading,
    InvalidSpaceBefore,
    InvalidGeneratedText,
    GeneratedLineLimitExceeded,
}

impl From<ModelError> for LayoutError {
    fn from(error: ModelError) -> Self {
        Self {
            kind: LayoutErrorKind::Model(error),
        }
    }
}

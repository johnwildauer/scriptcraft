//! Non-paginated, card-local Beat text layout. Board pixels are logical points.

use crate::{
    geometry::{Caret, FixedRect, LayoutError, LayoutLine, LocatedLayoutLine, ScreenplayLayout},
    inputs::{EffectiveParagraph, LayoutEnvironment, PaginationPolicy},
    wrap::{self, ResolvedWrappedLine},
};
use scriptcraft_model::{
    beat_board::{BeatCard, BoardFixed},
    formatting::{FixedPoint, ParagraphAlignment, ParagraphLeading, ParagraphSpacing},
    layout_inputs::DocumentLeading,
    story_map::STORY_MAP_EIGHTHS_PER_PAGE,
    typography::{EffectiveTextStyle, FaceStyle},
};

pub const BEAT_TITLE_PLACEHOLDER: &str = "Beat Title";
pub const BEAT_BODY_PLACEHOLDER: &str = "Body";
const GOAL_LABEL: &str = "Goal:";
const GOAL_LABEL_POINTS: i64 = 7;
const GOAL_RANGE_POINTS: i64 = 11;
const GOAL_LABEL_GAP: i64 = 300;
const GOAL_TITLE_GAP: i64 = 800;
const EIGHTH_GLYPHS: [&str; 8] = ["", "⅛", "¼", "⅜", "½", "⅝", "¾", "⅞"];

/// Card-local dimensions, in unscaled logical points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BeatCardMetrics {
    pub padding: FixedPoint,
    pub title_height: FixedPoint,
    pub title_body_gap: FixedPoint,
}

impl Default for BeatCardMetrics {
    fn default() -> Self {
        Self {
            padding: FixedPoint::from_points(12),
            title_height: FixedPoint::from_points(20),
            title_body_gap: FixedPoint::from_points(8),
        }
    }
}

/// A display-only glyph: unlike a positioned text span it has no source range
/// or caret boundaries. The consumer clips it to the title content rectangle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatDisplayOnlySpan {
    pub text: &'static str,
    pub resolved_text_style: EffectiveTextStyle,
    pub geometry: FixedRect,
}

/// Ordinary truncated presentation; interaction always uses the full title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatTitleProjection {
    pub prefix: LayoutLine,
    pub ellipsis: BeatDisplayOnlySpan,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatGoalIndicator {
    pub label: LayoutLine,
    pub range: LayoutLine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatCardLayout {
    pub title_rect: FixedRect,
    pub body_rect: FixedRect,
    pub goal: Option<BeatGoalIndicator>,
    pub title: LayoutLine,
    pub truncated_title: Option<BeatTitleProjection>,
    pub body_lines: Vec<LayoutLine>,
    pub body_content_height: FixedPoint,
    pub body_is_empty: bool,
}

impl BeatCardLayout {
    /// Build without host font discovery, screenplay settings, or pagination.
    /// The supplied environment must contain the needed Arial and run faces.
    pub fn new(
        card: &BeatCard,
        environment: &LayoutEnvironment,
        metrics: BeatCardMetrics,
    ) -> Result<Self, LayoutError> {
        // Layout's hundredths cannot represent every board milli-pixel. Whole
        // pixels (and hundredths) are exact; other values round to nearest, ties
        // away from zero. The durable board geometry is never changed or snapped.
        let width = board_dimension(card.rect.width);
        let height = board_dimension(card.rect.height);
        let padding = metrics.padding.raw().max(0);
        let left = padding.min(width);
        let right = width.saturating_sub(padding).max(left);
        let top = padding.min(height);
        let bottom = height.saturating_sub(padding).max(top);
        let title_bottom = top
            .saturating_add(metrics.title_height.raw().max(0))
            .min(bottom);
        let body_top = title_bottom
            .saturating_add(metrics.title_body_gap.raw().max(0))
            .min(bottom);
        let rect = |y: i64, h: i64| FixedRect {
            x: FixedPoint::from_raw(left),
            y: FixedPoint::from_raw(y),
            width: FixedPoint::from_raw(right - left),
            height: FixedPoint::from_raw(h),
        };
        let mut title_rect = rect(top, title_bottom - top);
        let body_rect = rect(body_top, bottom - body_top);

        // Card leading is independent of the screenplay's DocumentLeading.
        let mut card_environment = environment.clone();
        card_environment.page.document_leading = DocumentLeading::Normal;
        let title_style = base_style(&card_environment, true, false, 12)?;
        let body_style = base_style(&card_environment, false, false, 12)?;
        let paragraph = EffectiveParagraph {
            left: title_rect.x,
            right: FixedPoint::from_raw(right),
            first_indent: FixedPoint::default(),
            alignment: ParagraphAlignment::Left,
            space_before: FixedPoint::default(),
            space_before_units: 0,
            base_leading: FixedPoint::from_points(12),
            leading: ParagraphLeading::Regular,
            spacing: ParagraphSpacing::Single,
            starts_new_page: false,
            pagination: PaginationPolicy::Ordinary,
        };

        let (goal, reserved) = match card
            .story_map_placement
            .as_ref()
            .and_then(|placement| Some((placement, placement.checked_end_eighths()?)))
        {
            Some((placement, end)) => {
                let text = format!(
                    "{} - {}",
                    goal_position(placement.start_eighths),
                    goal_position(end)
                );
                let (range, range_width) = goal_line(
                    &text,
                    GOAL_RANGE_POINTS,
                    right,
                    top,
                    paragraph,
                    &card_environment,
                )?;
                let (label, label_width) = goal_line(
                    GOAL_LABEL,
                    GOAL_LABEL_POINTS,
                    right
                        .saturating_sub(range_width)
                        .saturating_sub(GOAL_LABEL_GAP),
                    top,
                    paragraph,
                    &card_environment,
                )?;
                let reserved = label_width
                    .saturating_add(GOAL_LABEL_GAP)
                    .saturating_add(range_width)
                    .saturating_add(GOAL_TITLE_GAP);
                (Some(BeatGoalIndicator { label, range }), reserved)
            }
            None => (None, 0),
        };
        title_rect.width = FixedPoint::from_raw((right - left).saturating_sub(reserved).max(0));

        let mut title_scalars = wrap::project_resolved_display_scalars(
            &card.title,
            0..card.title.len(),
            &[],
            &title_style,
            &card_environment.fonts,
        )?;
        // Imported line breaks remain canonical source scalars, but a fixed
        // single-line title displays each as a measured space.
        let face = card_environment
            .fonts
            .require_face(&title_style.resolved_font_id)?;
        for scalar in &mut title_scalars {
            if matches!(scalar.character, '\r' | '\n') {
                scalar.character = ' ';
                scalar.advance = face.metrics.scale_advance(' ', title_style.size)?;
            }
        }
        let title_line = |count: usize, end: usize| -> Result<LayoutLine, LayoutError> {
            let wrapped = wrap::make_resolved_wrapped_line(
                &card.title,
                0,
                None,
                paragraph,
                &title_style,
                &card_environment,
                &[],
                &title_scalars,
                ResolvedWrappedLine {
                    scalar_range: 0..count,
                    source_range: 0..end,
                    first_visual_line: true,
                    final_visual_line: true,
                    oversized: false,
                },
            )?;
            Ok(ScreenplayLayout::make_line(0, wrapped, true, title_rect.y))
        };
        let title = title_line(title_scalars.len(), card.title.len())?;
        let truncated_title = if title.geometry.width > title_rect.width {
            let ellipsis_width = face.metrics.scale_advance('…', title_style.size)?;
            let available = title_rect
                .width
                .raw()
                .saturating_sub(ellipsis_width.raw().max(0))
                .max(0);
            let mut count = 0;
            let mut width = 0i64;
            while count < title_scalars.len() {
                let source = &title_scalars[count].source_range;
                let mut end = count + 1;
                while end < title_scalars.len() && title_scalars[end].source_range == *source {
                    end += 1;
                }
                let unit = title_scalars[count..end].iter().fold(0i64, |sum, scalar| {
                    sum.saturating_add(scalar.advance.raw().max(0))
                });
                if width.saturating_add(unit) > available {
                    break;
                }
                width = width.saturating_add(unit);
                count = end;
            }
            let end = title_scalars
                .get(count.wrapping_sub(1))
                .map_or(0, |scalar| scalar.source_range.end);
            let prefix = title_line(count, end)?;
            let ellipsis = BeatDisplayOnlySpan {
                text: "…",
                resolved_text_style: title_style.clone(),
                geometry: FixedRect {
                    x: FixedPoint::from_raw(left.saturating_add(width)),
                    y: title_rect.y,
                    width: ellipsis_width,
                    height: prefix.geometry.height,
                },
            };
            Some(BeatTitleProjection { prefix, ellipsis })
        } else {
            None
        };

        let mut body_lines = Vec::new();
        let mut y = body_top;
        const MIN_WIDTH: i64 = 3600;
        const INDENT_ORIGIN: i64 = 4_800;
        for (index, source) in card.paragraphs.iter().enumerate() {
            let spec = &source.direct_settings.paragraph;
            let left_in = spec.left_indent.map_or(0, |v| v.raw());
            let para_right = right;
            let mut para_left = left_in.saturating_sub(INDENT_ORIGIN).max(left);
            if para_left > right.saturating_sub(MIN_WIDTH) {
                para_left = right.saturating_sub(MIN_WIDTH).max(left);
            }
            if index > 0 {
                y = y.saturating_add(spec.space_before.map_or(0, |v| v.raw().max(0)));
            }
            let body_paragraph = EffectiveParagraph {
                left: FixedPoint::from_raw(para_left),
                right: FixedPoint::from_raw(para_right),
                first_indent: spec.first_indent.unwrap_or_default(),
                alignment: spec.alignment.unwrap_or(ParagraphAlignment::Left),
                ..paragraph
            };
            let wrapped = wrap::wrap_resolved_for_card(
                &source.text,
                index,
                body_paragraph,
                &body_style,
                &card_environment,
                &source.runs,
            )?;
            for line in wrapped {
                let line = ScreenplayLayout::make_line(0, line, false, FixedPoint::from_raw(y));
                y = y.saturating_add(line.vertical_metrics.leading.raw());
                body_lines.push(line);
            }
        }
        Ok(Self {
            title_rect,
            body_rect,
            goal,
            title,
            truncated_title,
            body_lines,
            body_content_height: FixedPoint::from_raw(y.saturating_sub(body_top)),
            body_is_empty: card
                .paragraphs
                .iter()
                .all(|paragraph| paragraph.text.is_empty()),
        })
    }

    /// Map x on the full title, never on its display-only ellipsis.
    pub fn title_caret_for_x(&self, x: FixedPoint) -> Caret {
        located(&self.title).fixed_caret_for_x(x)
    }

    pub fn title_caret_geometry(&self, offset: usize) -> Result<FixedRect, LayoutError> {
        located(&self.title).fixed_caret_geometry(&Caret { element: 0, offset })
    }

    /// Map on a previously chosen body line; no selection or scrolling policy is implied.
    pub fn body_caret_for_x(&self, line_index: usize, x: FixedPoint) -> Option<Caret> {
        self.body_lines
            .get(line_index)
            .map(|line| located(line).fixed_caret_for_x(x))
    }

    pub fn body_caret_geometry(
        &self,
        line_index: usize,
        caret: &Caret,
    ) -> Result<FixedRect, LayoutError> {
        let line = self.body_lines.get(line_index).ok_or(LayoutError {
            kind: crate::geometry::LayoutErrorKind::InvalidPosition,
        })?;
        located(line).fixed_caret_geometry(caret)
    }
}

fn located(line: &LayoutLine) -> LocatedLayoutLine<'_> {
    LocatedLayoutLine {
        page_index: 0,
        line,
    }
}

fn board_dimension(value: BoardFixed) -> i64 {
    let raw = value.raw().max(0);
    // Divide before rounding to avoid overflowing at the edge of i64.
    raw / 10 + if raw % 10 >= 5 { 1 } else { 0 }
}

fn goal_position(eighths: u64) -> String {
    let shown = eighths.saturating_add(STORY_MAP_EIGHTHS_PER_PAGE);
    format!(
        "{}{}",
        shown / STORY_MAP_EIGHTHS_PER_PAGE,
        EIGHTH_GLYPHS[(shown % STORY_MAP_EIGHTHS_PER_PAGE) as usize]
    )
}

fn goal_line(
    text: &str,
    points: i64,
    right_edge: i64,
    top: i64,
    paragraph: EffectiveParagraph,
    environment: &LayoutEnvironment,
) -> Result<(LayoutLine, i64), LayoutError> {
    let style = base_style(environment, false, true, points)?;
    let scalars = wrap::project_resolved_display_scalars(
        text,
        0..text.len(),
        &[],
        &style,
        &environment.fonts,
    )?;
    let width = scalars.iter().fold(0i64, |sum, scalar| {
        sum.saturating_add(scalar.advance.raw().max(0))
    });
    let cap = environment
        .fonts
        .require_face(&style.resolved_font_id)?
        .metrics
        .scale_cap_height(style.size)?;
    let wrapped = wrap::make_resolved_wrapped_line(
        text,
        0,
        None,
        EffectiveParagraph {
            left: FixedPoint::from_raw(right_edge.saturating_sub(width)),
            right: FixedPoint::from_raw(right_edge),
            ..paragraph
        },
        &style,
        environment,
        &[],
        &scalars,
        ResolvedWrappedLine {
            scalar_range: 0..scalars.len(),
            source_range: 0..text.len(),
            first_visual_line: true,
            final_visual_line: true,
            oversized: false,
        },
    )?;
    let y = top
        .saturating_sub(wrapped.vertical_metrics.baseline_offset.raw())
        .saturating_add(cap.raw());
    Ok((
        ScreenplayLayout::make_line(0, wrapped, true, FixedPoint::from_raw(y)),
        width,
    ))
}

fn base_style(
    environment: &LayoutEnvironment,
    bold: bool,
    italic: bool,
    points: i64,
) -> Result<EffectiveTextStyle, LayoutError> {
    let face = environment
        .fonts
        .resolve_face_id("Arial", FaceStyle::from_flags(bold, italic), None)?
        .clone();
    Ok(EffectiveTextStyle::new(
        "Arial",
        None,
        face,
        FixedPoint::from_points(points),
        bold,
        italic,
        false,
        false,
        false,
    )?)
}

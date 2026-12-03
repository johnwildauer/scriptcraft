use crate::{
    geometry::{
        FixedRect, LayoutError, LayoutErrorKind, MeasuredGeneratedText, MeasuredStyledSpan,
        MeasuredTextLine,
    },
    inputs::{self, EffectiveParagraph, LayoutEnvironment},
};
use scriptcraft_model::{
    formatting::{FixedPoint, ParagraphAlignment},
    typography::{EffectiveTextStyle, ScaledDecorationGeometry},
};
use std::sync::Arc;

const MAX_GENERATED_TEXT_BYTES: usize = 4_096;
const MAX_GENERATED_VISUAL_LINES: usize = 1_024;

#[derive(Debug, Clone)]
struct GeneratedScalar {
    character: char,
    unit: usize,
    style: EffectiveTextStyle,
    advance: FixedPoint,
    underline_geometry: Option<ScaledDecorationGeometry>,
}

/// Resolve and measure source-less generated text with the same supplied font
/// environment and fixed-point metrics used by canonical layout. Empty or
/// Unicode-whitespace-only text returns `Ok(None)` and occupies no geometry.
pub fn prepare_generated_text(
    text: &str,
    paragraph: EffectiveParagraph,
    base_style: &EffectiveTextStyle,
    environment: &LayoutEnvironment,
) -> Result<Option<MeasuredGeneratedText>, LayoutError> {
    if text.len() > MAX_GENERATED_TEXT_BYTES || text.chars().any(char::is_control) {
        return Err(LayoutError {
            kind: LayoutErrorKind::InvalidGeneratedText,
        });
    }
    if text.chars().all(char::is_whitespace) {
        return Ok(None);
    }

    let mut scalars = Vec::new();
    for (unit, source_character) in text.chars().enumerate() {
        let displayed = if base_style.all_caps {
            source_character.to_uppercase().collect::<String>()
        } else if base_style.all_lowercase {
            source_character.to_lowercase().collect::<String>()
        } else {
            source_character.to_string()
        };
        let face = environment
            .fonts
            .require_face(&base_style.resolved_font_id)?;
        let underline_geometry = if base_style.underline {
            Some(face.metrics.scale_underline(base_style.size)?)
        } else {
            None
        };
        for character in displayed.chars() {
            scalars.push(GeneratedScalar {
                character,
                unit,
                style: base_style.clone(),
                advance: face.metrics.scale_advance(character, base_style.size)?,
                underline_geometry,
            });
        }
    }

    let ranges = wrap_generated_scalars(&scalars, paragraph)?;
    let mut lines = Vec::with_capacity(ranges.len());
    let mut y = FixedPoint::default();
    for range in ranges {
        let selected = &scalars[range];
        let metrics = inputs::resolve_line_vertical_metrics_for_styles(
            base_style,
            selected.iter().map(|scalar| &scalar.style),
            environment,
            paragraph,
        )?;
        let display_text = selected
            .iter()
            .map(|scalar| scalar.character)
            .collect::<String>();
        let text_width = selected
            .iter()
            .map(|scalar| scalar.advance.raw().max(0))
            .fold(0_i64, i64::saturating_add);
        let first = lines.is_empty();
        let left = paragraph.left.raw().saturating_add(if first {
            paragraph.first_indent.raw()
        } else {
            0
        });
        let x = aligned_text_origin(left, paragraph.right.raw(), paragraph.alignment, text_width);
        let line_geometry = FixedRect {
            x: FixedPoint::from_raw(x),
            y,
            width: FixedPoint::from_raw(text_width),
            height: metrics.leading,
        };
        let paragraph_bounds = FixedRect {
            x: paragraph.left,
            y,
            width: FixedPoint::from_raw(paragraph.right.raw().saturating_sub(paragraph.left.raw())),
            height: metrics.leading,
        };
        let spans = measured_spans(selected, line_geometry);
        lines.push(MeasuredTextLine {
            display_text: Arc::from(display_text),
            spans: spans.into(),
            alignment: paragraph.alignment,
            geometry: line_geometry,
            paragraph_bounds,
            vertical_metrics: metrics,
        });
        y = FixedPoint::from_raw(y.raw().saturating_add(metrics.leading.raw()));
    }
    let bounds = FixedRect {
        x: paragraph.left,
        y: FixedPoint::default(),
        width: FixedPoint::from_raw(paragraph.right.raw().saturating_sub(paragraph.left.raw())),
        height: y,
    };
    Ok(Some(MeasuredGeneratedText {
        text: Arc::from(text),
        lines: lines.into(),
        bounds,
    }))
}

/// Horizontal origin for a complete mixed authored/generated line. Callers
/// pass the total rendered width, not just the generated suffix width.
pub fn aligned_text_origin(
    paragraph_left: i64,
    paragraph_right: i64,
    alignment: ParagraphAlignment,
    complete_rendered_width: i64,
) -> i64 {
    let width = complete_rendered_width.max(0);
    let spare = paragraph_right
        .saturating_sub(paragraph_left)
        .saturating_sub(width)
        .max(0);
    match alignment {
        ParagraphAlignment::Left | ParagraphAlignment::Justified => paragraph_left,
        ParagraphAlignment::Right => paragraph_right.saturating_sub(width),
        ParagraphAlignment::Center => paragraph_left.saturating_add(spare / 2),
    }
}

fn wrap_generated_scalars(
    scalars: &[GeneratedScalar],
    paragraph: EffectiveParagraph,
) -> Result<Vec<std::ops::Range<usize>>, LayoutError> {
    let mut ranges = Vec::new();
    let first_width = paragraph
        .right
        .raw()
        .saturating_sub(
            paragraph
                .left
                .raw()
                .saturating_add(paragraph.first_indent.raw()),
        )
        .max(1);
    let rest_width = paragraph
        .right
        .raw()
        .saturating_sub(paragraph.left.raw())
        .max(1);
    let mut start = 0usize;
    while start < scalars.len() {
        if ranges.len() >= MAX_GENERATED_VISUAL_LINES {
            return Err(LayoutError {
                kind: LayoutErrorKind::GeneratedLineLimitExceeded,
            });
        }
        let limit = if ranges.is_empty() {
            first_width
        } else {
            rest_width
        };
        let mut end = start;
        let mut width = 0_i64;
        let mut whitespace_end = None;
        while end < scalars.len() {
            let unit = scalars[end].unit;
            let mut unit_end = end.saturating_add(1);
            while unit_end < scalars.len() && scalars[unit_end].unit == unit {
                unit_end = unit_end.saturating_add(1);
            }
            let unit_width = scalars[end..unit_end]
                .iter()
                .map(|scalar| scalar.advance.raw().max(0))
                .fold(0_i64, i64::saturating_add);
            if end > start && width.saturating_add(unit_width) > limit {
                break;
            }
            width = width.saturating_add(unit_width);
            if scalars[end..unit_end]
                .iter()
                .any(|scalar| scalar.character.is_whitespace())
            {
                whitespace_end = Some(unit_end);
            }
            end = unit_end;
        }
        if end < scalars.len() {
            if let Some(boundary) = whitespace_end.filter(|boundary| *boundary > start) {
                end = boundary;
            }
        }
        if end <= start {
            end = start.saturating_add(1).min(scalars.len());
            while end < scalars.len() && scalars[end].unit == scalars[start].unit {
                end = end.saturating_add(1);
            }
        }
        ranges.push(start..end);
        start = end;
    }
    if ranges.is_empty() {
        return Err(LayoutError {
            kind: LayoutErrorKind::InvalidGeneratedText,
        });
    }
    Ok(ranges)
}

fn measured_spans(scalars: &[GeneratedScalar], line: FixedRect) -> Vec<MeasuredStyledSpan> {
    let mut spans: Vec<MeasuredStyledSpan> = Vec::new();
    let mut x = line.x.raw();
    for scalar in scalars {
        let can_coalesce = spans.last().is_some_and(|span| {
            span.resolved_text_style == scalar.style
                && span.underline_geometry == scalar.underline_geometry
        });
        let advance = scalar.advance.raw().max(0);
        if can_coalesce {
            if let Some(span) = spans.last_mut() {
                let mut text = span.display_text.to_string();
                text.push(scalar.character);
                span.display_text = Arc::from(text);
                let mut offsets = span.display_boundary_offsets.to_vec();
                offsets.push(FixedPoint::from_raw(
                    offsets
                        .last()
                        .map_or(0, |offset| offset.raw())
                        .saturating_add(advance),
                ));
                span.display_boundary_offsets = offsets.into();
                span.geometry.width =
                    FixedPoint::from_raw(span.geometry.width.raw().saturating_add(advance));
            }
        } else {
            spans.push(MeasuredStyledSpan {
                display_text: Arc::from(scalar.character.to_string()),
                resolved_text_style: scalar.style.clone(),
                geometry: FixedRect {
                    x: FixedPoint::from_raw(x),
                    y: line.y,
                    width: FixedPoint::from_raw(advance),
                    height: line.height,
                },
                display_boundary_offsets: Arc::from([
                    FixedPoint::default(),
                    FixedPoint::from_raw(advance),
                ]),
                underline: scalar.style.underline,
                strikethrough: false,
                underline_geometry: scalar.underline_geometry,
                strikethrough_geometry: None,
            });
        }
        x = x.saturating_add(advance);
    }
    spans
}

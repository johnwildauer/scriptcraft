//! Shared editor-only spelling range projection and wave painting.

use eframe::egui::{self, Color32, Painter, Stroke};
use scriptcraft_layout::DisplaySourceSegment;
use std::ops::Range;

use crate::app::spelling::MAX_LANGUAGE_ID_BYTES;

const MAX_PROJECTED_DISPLAY_RANGES: usize = 4_096;
const MAX_WAVE_SEGMENTS: usize = 512;
const WAVE_AMPLITUDE: f32 = 0.9;
const WAVE_PERIOD: f32 = 4.0;

/// Maps canonical UTF-8 source ranges through one styled span's canonical
/// source/display map. Any displayed expansion of an intersecting source scalar
/// is included as a whole; adjacent display cells are coalesced.
pub(crate) fn display_ranges_for_source_ranges(
    source_ranges: &[Range<usize>],
    display_source_map: &[DisplaySourceSegment],
    display_char_count: usize,
) -> Vec<Range<usize>> {
    let mut projected: std::vec::Vec<std::ops::Range<usize>> = std::vec::Vec::new();
    for segment in display_source_map {
        if segment.display_start >= segment.display_end
            || segment.display_end > display_char_count
            || segment.source_start >= segment.source_end
        {
            continue;
        }
        if source_ranges.iter().any(|range| {
            range.start < range.end
                && range.start < segment.source_end
                && range.end > segment.source_start
        }) {
            let next = segment.display_start..segment.display_end;
            if let Some(previous) = projected.last_mut() {
                if previous.end >= next.start {
                    previous.end = previous.end.max(next.end);
                    continue;
                }
            }
            if projected.len() >= MAX_PROJECTED_DISPLAY_RANGES {
                break;
            }
            projected.push(next);
        }
    }
    projected
}

/// Paints a source-range set using the already projected canonical boundary
/// offsets for one styled run. Boundary offsets remain run-local; the caller
/// supplies the screen-space run origin and applies the surface/page clip.
pub(crate) fn paint_source_ranges(
    painter: &Painter,
    source_ranges: &[Range<usize>],
    display_source_map: &[DisplaySourceSegment],
    display_boundary_offsets: &[f32],
    span_origin_x: f32,
    wave_y: f32,
    color: Color32,
) {
    let display_char_count = display_boundary_offsets.len().saturating_sub(1);
    if display_boundary_offsets.len() < 2
        || !span_origin_x.is_finite()
        || !wave_y.is_finite()
        || !display_boundary_offsets
            .windows(2)
            .all(|pair| pair[0].is_finite() && pair[0] <= pair[1])
    {
        return;
    }
    for range in
        display_ranges_for_source_ranges(source_ranges, display_source_map, display_char_count)
    {
        let (Some(start), Some(end)) = (
            display_boundary_offsets.get(range.start),
            display_boundary_offsets.get(range.end),
        ) else {
            continue;
        };
        let start_x = span_origin_x + start;
        let end_x = span_origin_x + end;
        if start_x.is_finite() && end_x.is_finite() && end_x > start_x {
            paint_wave(painter, start_x, end_x, wave_y, color);
        }
    }
}

#[cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]
pub(crate) fn canonical_language_id(language: &str) -> Option<String> {
    if language.is_empty() || language.len() > MAX_LANGUAGE_ID_BYTES {
        return None;
    }
    let mut subtags = language.split('-');
    let primary = subtags.next()?;
    if !(2..=8).contains(&primary.len()) || !primary.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return None;
    }
    let mut canonical = primary.to_ascii_lowercase();
    for subtag in subtags {
        if subtag.is_empty()
            || subtag.len() > 8
            || !subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
        canonical.push('-');
        if subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            let mut chars = subtag.chars();
            if let Some(first) = chars.next() {
                canonical.push(first.to_ascii_uppercase());
                canonical.extend(chars.map(|character| character.to_ascii_lowercase()));
            }
        } else if (subtag.len() == 2 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()))
            || (subtag.len() == 3 && subtag.bytes().all(|byte| byte.is_ascii_digit()))
        {
            canonical.push_str(&subtag.to_ascii_uppercase());
        } else {
            canonical.push_str(&subtag.to_ascii_lowercase());
        }
    }
    Some(canonical)
}

/// Paints a bounded, clipped wave over a canonical horizontal interval.
pub(crate) fn paint_wave(
    painter: &Painter,
    start_x: f32,
    end_x: f32,
    center_y: f32,
    color: Color32,
) {
    if !start_x.is_finite() || !end_x.is_finite() || !center_y.is_finite() || end_x <= start_x {
        return;
    }
    let width = end_x - start_x;
    let segments = ((width / WAVE_PERIOD).ceil() as usize)
        .saturating_mul(2)
        .clamp(2, MAX_WAVE_SEGMENTS);
    let stroke = Stroke::new(
        1.0 / painter.ctx().pixels_per_point().max(f32::MIN_POSITIVE),
        color,
    );
    let mut previous = egui::pos2(start_x, center_y);
    for index in 1..=segments {
        let fraction = index as f32 / segments as f32;
        let x = if index == segments {
            end_x
        } else {
            start_x + width * fraction
        };
        let phase = fraction * width * std::f32::consts::TAU / WAVE_PERIOD;
        let y = center_y + phase.sin() * WAVE_AMPLITUDE;
        let next = egui::pos2(x, y);
        painter.line_segment([previous, next], stroke);
        previous = next;
    }
}

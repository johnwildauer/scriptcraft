//! Canonical note selection, caret, and transient IME preedit painting.

use super::state::ScriptNoteWorkspaceState;
use crate::chrome::theme::PagePalette;
use crate::{
    app::spelling::{
        source_owner_key, SpellingField as RuntimeField, SpellingRuntime, SpellingSurface,
    },
    presentation::{geometry as presentation_geometry, spelling_wave},
};
use eframe::egui::{self, Pos2, Rect};
use scriptcraft_layout::{Caret, ScriptNoteLayout};
use scriptcraft_session::editing::{ScriptNoteField, ScriptNoteSelection, ScriptNoteTextPosition};

pub(crate) fn paint_spelling(
    painter: &egui::Painter,
    regions: super::geometry::CardRegions,
    note: &scriptcraft_model::ScriptNote,
    layout: &ScriptNoteLayout,
    state: &ScriptNoteWorkspaceState,
    spelling: &SpellingRuntime,
) {
    let title_active = state.focused && state.field == Some(ScriptNoteField::Title);
    if !note.title.is_empty() {
        let key = source_owner_key(
            SpellingSurface::ScriptNote,
            note.id.as_str(),
            RuntimeField::Title,
        );
        let ranges = spelling.cached_ranges(key, 0..note.title.len());
        let line = if title_active {
            &layout.title
        } else {
            layout
                .truncated_title
                .as_ref()
                .map_or(&layout.title, |truncated| &truncated.prefix)
        };
        paint_spelling_line(
            painter,
            regions.title,
            line,
            &ranges,
            -if title_active {
                state.title_offset
            } else {
                0.0
            },
            0.0,
        );
    }

    if layout.body_is_empty {
        return;
    }
    for line in &layout.body_lines {
        let Some(paragraph) = note.paragraphs.get(line.element) else {
            continue;
        };
        if paragraph.text.is_empty() {
            continue;
        }
        let key = source_owner_key(
            SpellingSurface::ScriptNote,
            paragraph.id.as_str(),
            RuntimeField::Body,
        );
        let ranges = spelling.cached_ranges(key, line.source.start..line.source.end);
        paint_spelling_line(
            painter,
            regions.body,
            line,
            &ranges,
            0.0,
            if state.focused && state.field == Some(ScriptNoteField::Body) {
                state.body_offset
            } else {
                0.0
            },
        );
    }
}

fn paint_spelling_line(
    painter: &egui::Painter,
    clip: Rect,
    line: &scriptcraft_layout::LayoutLine,
    ranges: &[std::ops::Range<usize>],
    horizontal_offset: f32,
    vertical_offset: f32,
) {
    if ranges.is_empty() {
        return;
    }
    let Ok(projected) = presentation_geometry::project_line(line, 1.0) else {
        return;
    };
    let field_painter = painter.with_clip_rect(clip);
    let wave_y = projected.baseline_y - line.vertical_metrics.natural_descent.to_points_f32() + 1.0
        - vertical_offset;
    for span in projected.spans {
        spelling_wave::paint_source_ranges(
            &field_painter,
            ranges,
            &span.core.display_source_map,
            &span.display_boundary_offsets,
            span.origin_x + horizontal_offset,
            wave_y,
            egui::Color32::from_rgb(220, 45, 55),
        );
    }
}
use std::time::Duration;

pub(crate) fn paint_selection(
    painter: &egui::Painter,
    regions: super::geometry::CardRegions,
    layout: &ScriptNoteLayout,
    note_id: &scriptcraft_model::StableId,
    selection: &ScriptNoteSelection,
    state: &ScriptNoteWorkspaceState,
    palette: PagePalette,
) {
    let ScriptNoteSelection::Text {
        note,
        field,
        anchor,
        focus,
    } = selection
    else {
        return;
    };
    if note != note_id {
        return;
    }
    let (start, end) = if anchor <= focus {
        (*anchor, *focus)
    } else {
        (*focus, *anchor)
    };
    let field_rect = match field {
        ScriptNoteField::Title => regions.title,
        ScriptNoteField::Body => regions.body,
    };
    let field_painter = painter.with_clip_rect(field_rect);
    if start != end {
        match field {
            ScriptNoteField::Title => {
                let a = layout.title_caret_geometry(start.offset).ok();
                let b = layout.title_caret_geometry(end.offset).ok();
                if let (Some(a), Some(b)) = (a, b) {
                    let r = Rect::from_min_max(
                        Pos2::new(
                            a.x.to_points_f32().min(b.x.to_points_f32()) - state.title_offset,
                            regions.title.top(),
                        ),
                        Pos2::new(
                            a.x.to_points_f32()
                                .max(b.x.to_points_f32())
                                .max(a.x.to_points_f32() + 1.0)
                                - state.title_offset,
                            regions.title.bottom(),
                        ),
                    )
                    .intersect(regions.title);
                    field_painter.rect_filled(r, 0.0, palette.selection);
                }
            }
            ScriptNoteField::Body => {
                for (index, line) in layout.body_lines.iter().enumerate() {
                    if line.element < start.paragraph || line.element > end.paragraph {
                        continue;
                    }
                    let from = if line.element == start.paragraph {
                        start.offset.max(line.source.start)
                    } else {
                        line.source.start
                    };
                    let to = if line.element == end.paragraph {
                        end.offset.min(line.source.end)
                    } else {
                        line.source.end
                    };
                    if from >= to {
                        continue;
                    }
                    let (Some(a), Some(b)) = (
                        layout
                            .body_caret_geometry(
                                index,
                                &Caret {
                                    element: line.element,
                                    offset: from,
                                },
                            )
                            .ok(),
                        layout
                            .body_caret_geometry(
                                index,
                                &Caret {
                                    element: line.element,
                                    offset: to,
                                },
                            )
                            .ok(),
                    ) else {
                        continue;
                    };
                    let min_x = a.x.to_points_f32();
                    let max_x = b.x.to_points_f32();
                    let y = a.y.to_points_f32() - state.body_offset;
                    let r = Rect::from_min_max(
                        Pos2::new(min_x.min(max_x), y),
                        Pos2::new(
                            min_x.max(max_x).max(min_x + 1.0),
                            y + line.geometry.height.to_points_f32(),
                        ),
                    )
                    .intersect(regions.body);
                    if r.is_positive() {
                        field_painter.rect_filled(r, 0.0, palette.selection);
                    }
                }
            }
        }
    }
}

pub(crate) fn paint_caret(
    painter: &egui::Painter,
    regions: super::geometry::CardRegions,
    layout: &ScriptNoteLayout,
    note_id: &scriptcraft_model::StableId,
    selection: &ScriptNoteSelection,
    state: &ScriptNoteWorkspaceState,
    palette: PagePalette,
) {
    let ScriptNoteSelection::Text {
        note,
        field,
        anchor,
        focus,
    } = selection
    else {
        return;
    };
    if note != note_id || !state.focused || state.field != Some(*field) {
        return;
    }
    let field_rect = match field {
        ScriptNoteField::Title => regions.title,
        ScriptNoteField::Body => regions.body,
    };
    let field_painter = painter.with_clip_rect(field_rect);
    let caret = match field {
        ScriptNoteField::Title => layout.title_caret_geometry(focus.offset).ok(),
        ScriptNoteField::Body => layout
            .body_lines
            .iter()
            .position(|line| {
                line.element == focus.paragraph
                    && line.source.start <= focus.offset
                    && focus.offset <= line.source.end
            })
            .and_then(|index| {
                layout
                    .body_caret_geometry(
                        index,
                        &Caret {
                            element: focus.paragraph,
                            offset: focus.offset,
                        },
                    )
                    .ok()
            }),
    };
    let Some(caret) = caret else { return };
    let caret_rect = Rect::from_min_size(
        Pos2::new(
            caret.x.to_points_f32()
                - if *field == ScriptNoteField::Title {
                    state.title_offset
                } else {
                    0.0
                },
            caret.y.to_points_f32()
                - if *field == ScriptNoteField::Body {
                    state.body_offset
                } else {
                    0.0
                },
        ),
        egui::vec2(1.2, caret.height.to_points_f32().max(1.0)),
    );
    let ctx = painter.ctx();
    let to_global = ctx
        .layer_transform_to_global(painter.layer_id())
        .unwrap_or_default();
    ctx.output_mut(|output| {
        if output.ime.is_none() {
            output.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect: to_global * field_rect,
                cursor_rect: to_global * caret_rect,
                should_interrupt_composition: false,
            });
        }
    });
    if anchor != focus {
        return;
    }
    let now = painter.ctx().input(|input| input.time.max(0.0));
    let phase = ((now - state.caret_reset_time).max(0.0) / 0.5).floor() as u64;
    painter
        .ctx()
        .request_repaint_after(Duration::from_millis(500));
    if phase.is_multiple_of(2) {
        field_painter.rect_filled(caret_rect.intersect(field_rect), 0.0, palette.caret);
    }
    if !state.ime_preedit.is_empty() {
        let galley = field_painter.layout_no_wrap(
            state.ime_preedit.clone(),
            egui::FontId::proportional(12.0),
            palette.ime_text,
        );
        field_painter.galley(caret_rect.left_top(), galley, palette.ime_text);
    }
    let _ = ScriptNoteTextPosition {
        paragraph: focus.paragraph,
        offset: focus.offset,
    };
}

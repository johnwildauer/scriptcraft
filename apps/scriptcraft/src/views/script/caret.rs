//! Script View caret geometry, projection lookup, and blink presentation.

use super::{zoom_scroll::page_local_screen_origin, ScriptCraftApp};
use crate::{
    presentation::geometry as presentation_geometry, views::script::zoom_scroll::PresentedPage,
};
use eframe::egui;
use scriptcraft_commands::EditorSurface;
use scriptcraft_layout::{Caret, ScreenplayLayout};
use scriptcraft_session::editing::Selection;
use std::time::Duration;

pub(super) const CARET_WIDTH: f32 = 1.0;
const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub(super) enum CaretPresentation {
    Projected(presentation_geometry::ProjectedCaretRect),
}

#[derive(Clone, Copy)]
pub(super) struct ViewportCaretGeometry {
    pub visual_rect: egui::Rect,
    pub canonical_line_rect: egui::Rect,
    pub clip: Option<egui::Rect>,
}

pub(super) fn viewport_caret_rect(
    presentation: CaretPresentation,
    page: PresentedPage,
    scale: f32,
) -> ViewportCaretGeometry {
    match presentation {
        CaretPresentation::Projected(projected) => {
            let page_origin = page_local_screen_origin(page, scale);
            let viewport_rect = projected.rect.translate(page_origin.to_vec2());
            let canonical_line_rect = projected
                .canonical_line_rect
                .translate(page_origin.to_vec2());
            let viewport_clip = egui::Rect::from_min_max(
                egui::pos2(
                    page_origin.x + projected.horizontal_clip_x[0],
                    page.rect.top(),
                ),
                egui::pos2(
                    page_origin.x + projected.horizontal_clip_x[1],
                    page.rect.bottom(),
                ),
            )
            .intersect(page.rect);
            ViewportCaretGeometry {
                visual_rect: viewport_rect,
                canonical_line_rect,
                clip: Some(viewport_clip),
            }
        }
    }
}

pub(super) fn caret_blink_id(
    editor_id: egui::Id,
    revision: u64,
    caret: Caret,
    focus_generation: u64,
) -> egui::Id {
    editor_id.with((
        "caret-blink",
        revision,
        caret.element,
        caret.offset,
        focus_generation,
    ))
}

pub(super) fn caret_blink_visible(
    ctx: &egui::Context,
    blink_id: egui::Id,
    focused: bool,
    collapsed: bool,
    reset_time: f64,
) -> bool {
    if !focused || !collapsed {
        return false;
    }

    // egui owns both the clock and animation entry. A zero-duration animation
    // makes each 500 ms phase switch discrete rather than introducing a fade.
    // The caller's identity includes revision and caret position, so changes
    // begin a distinct transient entry without model or thread state.
    let time = ctx.input(|input| input.time.max(0.0));
    let elapsed = (time - reset_time).max(0.0);
    let interval = CARET_BLINK_INTERVAL.as_secs_f64();
    let phase = (elapsed / interval).floor() as u64;
    let target_visible = phase.is_multiple_of(2);
    let phase_value = ctx.animate_bool_with_time(blink_id, target_visible, 0.0);
    ctx.request_repaint_after(caret_blink_repaint_delay(elapsed));
    phase_value > 0.5
}

fn caret_blink_repaint_delay(time: f64) -> Duration {
    let interval = CARET_BLINK_INTERVAL.as_secs_f64();
    let phase = (time.max(0.0) / interval).floor() as u64;
    Duration::from_secs_f64(((phase + 1) as f64 * interval - time.max(0.0)).max(0.001))
}

impl ScriptCraftApp {
    pub(super) fn update_caret_blink_focus(&mut self, ctx: &egui::Context, surface_focused: bool) {
        self.view.caret_blink_focus_generation =
            self.view.caret_blink_focus_generation.wrapping_add(1);
        if surface_focused {
            self.view.caret_blink_reset_time = ctx.input(|input| input.time.max(0.0));
        }
    }

    pub(super) fn caret_page_index(
        &mut self,
        layout: &ScreenplayLayout,
        surface: EditorSurface,
        selection: Selection,
        reveal_intent: RevealIntent,
        paint_range: Option<(usize, usize)>,
    ) -> Option<usize> {
        if reveal_intent == RevealIntent::Conditional {
            match surface {
                EditorSurface::Body => layout.page_for_position_in_range(
                    selection.focus.element,
                    selection.focus.offset,
                    None,
                ),
                EditorSurface::TitlePage => {
                    layout.title_page_for_position(selection.focus.element, selection.focus.offset)
                }
            }
        } else if selection.anchor == selection.focus {
            paint_range.and_then(|(first, last)| match surface {
                EditorSurface::Body => layout.page_for_position_in_range(
                    selection.focus.element,
                    selection.focus.offset,
                    Some((first, last)),
                ),
                EditorSurface::TitlePage => layout
                    .title_page_for_position(selection.focus.element, selection.focus.offset)
                    .filter(|page| *page >= first && *page <= last),
            })
        } else {
            None
        }
    }

    pub(super) fn resolve_caret_geometry(
        &mut self,
        layout: &ScreenplayLayout,
        selection: Selection,
        reveal_intent: RevealIntent,
        caret_page_index: Option<usize>,
        frame_projections: &[Option<Vec<Option<presentation_geometry::PresentationLine<'_>>>>],
        scale: f32,
    ) -> Option<CaretPresentation> {
        let resolve_caret = caret_page_index.is_some_and(|page_index| {
            reveal_intent == RevealIntent::Conditional || selection.anchor == selection.focus
        });
        if !resolve_caret {
            return None;
        }

        let caret = Caret {
            element: selection.focus.element,
            offset: selection.focus.offset,
        };
        let located = layout.line_for_caret(&caret);
        located.ok().and_then(|located| {
            let projection = frame_projections
                .get(located.page_index)
                .and_then(Option::as_ref)
                .and_then(|projections| {
                    layout.pages[located.page_index]
                        .lines
                        .iter()
                        .position(|line| std::ptr::eq(line, located.line))
                        .and_then(|index| projections.get(index))
                        .and_then(Option::as_ref)
                });
            let fallback_projection = projection
                .is_none()
                .then(|| presentation_geometry::project_line(located.line, scale).ok());
            let projection =
                projection.or_else(|| fallback_projection.as_ref().and_then(Option::as_ref));
            projection
                .and_then(|projection| {
                    presentation_geometry::projected_caret_rect(
                        projection,
                        caret.offset,
                        scale,
                        CARET_WIDTH,
                    )
                })
                .map(CaretPresentation::Projected)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RevealIntent {
    None,
    Conditional,
}

pub(super) fn reveal_caret_if_needed(
    ui: &mut egui::Ui,
    reveal_intent: RevealIntent,
    zoom_compensation_queued: bool,
    caret_on_page: Option<(usize, CaretPresentation)>,
    presented_pages: &[PresentedPage],
    scale: f32,
    editor_clip: egui::Rect,
) {
    if reveal_intent == RevealIntent::Conditional && !zoom_compensation_queued {
        if let Some((page_index, caret)) = caret_on_page {
            let presented_page = presented_pages[page_index];
            let geometry = viewport_caret_rect(caret, presented_page, scale);
            let caret_is_clipped_out = geometry
                .clip
                .is_some_and(|clip| !clip.intersects(geometry.visual_rect));
            if !caret_is_clipped_out && !editor_clip.contains_rect(geometry.visual_rect) {
                // `None` asks egui for nearest/minimal scrolling;
                // centering would override the writer's viewport.
                ui.scroll_to_rect(geometry.visual_rect, None);
            }
        }
    }
}

impl ScriptCraftApp {
    pub(super) fn reveal_intent_after_frame(&mut self, zoom_compensation_queued: bool) {
        if !zoom_compensation_queued {
            self.view.reveal_intent = RevealIntent::None;
        }
    }
}

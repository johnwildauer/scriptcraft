use crate::{
    app::{update::finite_positive_rect, ScriptCraftApp},
    chrome::theme,
    presentation::{auto_scroll, geometry as presentation_geometry, geometry::finite_pos},
    views::script::zoom_scroll::PresentedPage,
};
use eframe::egui::{self, Pos2, Rect, Sense, Vec2};
use scriptcraft_commands::{EditorSurface, ScriptViewMode};
use scriptcraft_layout::ScreenplayLayout;
use scriptcraft_session::editing::Selection;
use std::sync::Arc;
use std::time::Instant;

use super::alt_dialogue_overlay::{
    hovered_control as hovered_alt_control_at, project_visible_controls as project_alt_controls,
    AltOverlayAction, AltOverlayGeometry,
};
use super::caret::{self, viewport_caret_rect, RevealIntent};
use super::note_overlay::{
    hovered_marker, marker_at, project_visible_markers, NoteLineKey, NoteMarkerGeometry,
};
use super::ruler::{paint_ruler, RULER_ALLOCATED_HEIGHT};
use super::smart_type_popup::popup_pointer_owns;
use super::zoom_scroll::{
    page_scroll_geometry, prepaint_zoom_scroll_offset, presentation_metrics_at_zoom,
    presented_page_policy, resolve_presentation_mode, viewport_paint_page_range,
    SCRIPT_VIEW_BOTTOM_PAGE_EDGE_PADDING, SCRIPT_VIEW_TOP_PAGE_EDGE_PADDING,
};

const EDITOR_SURFACE_ID: &str = "page-editor-surface";
const EDITOR_SCROLLBAR_TRACK_WIDTH: f32 = 14.0;
const EDITOR_SCROLLBAR_HANDLE_THICKNESS: f32 = 8.0;
const EDITOR_SCROLLBAR_HANDLE_MAX_CORNER_RADIUS: f32 = 4.0;

#[derive(Debug, Default)]
pub(crate) struct BodyAutoScrollState {
    gesture: auto_scroll::AutoScrollGesture,
    publication: Option<BodyAutoScrollPublication>,
    actual: Option<BodyScrollSnapshot>,
    compatibility: Option<BodyScrollCompatibility>,
    requested_offset: Option<Vec2>,
}

#[derive(Debug, Clone)]
struct BodyAutoScrollPublication {
    interaction_rect: Rect,
    clip: Rect,
    note_markers: Vec<NoteMarkerGeometry>,
    alt_controls: Vec<AltOverlayGeometry>,
}

impl BodyAutoScrollPublication {
    fn eligible(&self, point: Pos2) -> bool {
        let eligible_rect = self.interaction_rect.intersect(self.clip);
        finite_positive_rect(eligible_rect)
            && eligible_rect.contains(point)
            && marker_at(&self.note_markers, point).is_none()
            && hovered_alt_control_at(&self.alt_controls, Some(point)).is_none()
    }
}

#[derive(Debug, Clone, Copy)]
struct BodyScrollSnapshot {
    offset: Vec2,
    inner_rect: Rect,
    content_size: Vec2,
}

#[derive(Debug, Clone)]
struct BodyScrollCompatibility {
    surface: EditorSurface,
    viewport: egui::ViewportId,
    root_view: crate::app::RootDocumentView,
    mode: ScriptViewMode,
    scroll_area_id: egui::Id,
    outer_rect: Rect,
    root_rect: Rect,
    page_count: usize,
    paper_size: Vec2,
    scale: f32,
    pixels_per_point: f32,
    zoom_percent: u16,
    revision: u64,
    activation_generation: u64,
    document_identity: Arc<()>,
}

impl BodyScrollCompatibility {
    fn compatible_with(&self, other: &Self) -> bool {
        self.surface == other.surface
            && self.viewport == other.viewport
            && self.root_view == other.root_view
            && self.mode == other.mode
            && self.scroll_area_id == other.scroll_area_id
            && self.outer_rect == other.outer_rect
            && self.root_rect == other.root_rect
            && self.page_count == other.page_count
            && self.paper_size == other.paper_size
            && self.scale == other.scale
            && self.pixels_per_point == other.pixels_per_point
            && self.zoom_percent == other.zoom_percent
            && self.revision == other.revision
            && self.activation_generation == other.activation_generation
            && Arc::ptr_eq(&self.document_identity, &other.document_identity)
    }
}

impl BodyAutoScrollState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn cancel_gesture(&mut self) {
        self.gesture.cancel();
        self.requested_offset = None;
    }

    pub(crate) fn owns_middle(&self, point: Option<Pos2>) -> bool {
        if self.gesture.is_active() {
            return true;
        }
        let Some(point) = point.filter(|point| finite_pos(*point)) else {
            return false;
        };
        self.publication
            .as_ref()
            .is_some_and(|publication| publication.eligible(point))
    }

    fn contains_body_region(&self, point: Pos2) -> bool {
        let Some(publication) = self.publication.as_ref() else {
            return false;
        };
        let eligible_rect = publication.interaction_rect.intersect(publication.clip);
        finite_positive_rect(eligible_rect) && eligible_rect.contains(point)
    }

    fn higher_priority_overlay_at(&self, point: Pos2) -> bool {
        self.publication.as_ref().is_some_and(|publication| {
            marker_at(&publication.note_markers, point).is_some()
                || hovered_alt_control_at(&publication.alt_controls, Some(point)).is_some()
        })
    }
}

fn finite_nonnegative_vec(vector: Vec2) -> bool {
    vector.x.is_finite() && vector.y.is_finite() && vector.x >= 0.0 && vector.y >= 0.0
}

fn finite_positive_rect_size(rect: Rect) -> bool {
    finite_positive_rect(rect)
        && rect.size().x.is_finite()
        && rect.size().y.is_finite()
        && rect.size().x > 0.0
        && rect.size().y > 0.0
}

pub(crate) fn chrome_clear_color(
    mode: ScriptViewMode,
    palette: theme::ScriptWorkspacePalette,
) -> [f32; 4] {
    super::zoom_scroll::script_view_backdrop(mode, palette).to_normalized_gamma_f32()
}

pub(crate) fn central_panel_frame(
    _ctx: &egui::Context,
    mode: ScriptViewMode,
    palette: theme::ScriptWorkspacePalette,
) -> egui::Frame {
    // Keep the resolved Script View surface color without a fixed viewport inset.
    egui::Frame::NONE.fill(super::zoom_scroll::script_view_backdrop(mode, palette))
}

pub(crate) fn with_editor_surface_scrollbar_presentation<R>(
    ui: &mut egui::Ui,
    palette: theme::EditorScrollbarPalette,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let previous_scroll = ui.style().spacing.scroll;
    let previous_visuals = ui.visuals().clone();
    let mut editor_scroll = previous_scroll;
    editor_scroll.floating = true;
    editor_scroll.floating_width = EDITOR_SCROLLBAR_TRACK_WIDTH;
    editor_scroll.bar_width = EDITOR_SCROLLBAR_TRACK_WIDTH;
    editor_scroll.floating_allocated_width = 0.0;
    editor_scroll.foreground_color = true;
    editor_scroll.dormant_background_opacity = 1.0;
    editor_scroll.active_background_opacity = 1.0;
    editor_scroll.interact_background_opacity = 1.0;
    editor_scroll.dormant_handle_opacity = 0.0;
    editor_scroll.active_handle_opacity = 0.0;
    editor_scroll.interact_handle_opacity = 0.0;
    ui.style_mut().spacing.scroll = editor_scroll;

    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = palette.track;

    let result = add_contents(ui);
    ui.style_mut().spacing.scroll = previous_scroll;
    *ui.visuals_mut() = previous_visuals;
    result
}

fn paint_editor_scrollbar_handle<R>(
    ui: &egui::Ui,
    scroll_output: &egui::scroll_area::ScrollAreaOutput<R>,
    palette: theme::EditorScrollbarPalette,
) {
    let inner_rect = scroll_output.inner_rect;
    let content_size = scroll_output.content_size;
    let max_offset = content_size - inner_rect.size();
    let scroll_offset = scroll_output.state.unclamped_offset();
    let scroll_style = ui.style().spacing.scroll;

    for axis in 0..2 {
        let needed = content_size[axis] > inner_rect.size()[axis];
        let show_factor = ui.ctx().animate_bool_responsive(
            scroll_output.id.with(if axis == 0 { "h" } else { "v" }),
            needed,
        );
        if !needed || show_factor == 0.0 {
            continue;
        }

        // With zero floating allocation, the stock outer rectangle and the
        // published inner rectangle share these bounds.
        let outer_margin = show_factor * scroll_style.bar_outer_margin;
        let mut max_cross = inner_rect.max[1 - axis] - outer_margin;
        if ui.clip_rect().max[1 - axis] - outer_margin < max_cross {
            max_cross = ui.clip_rect().max[1 - axis] - outer_margin;
        }

        let track_thickness = EDITOR_SCROLLBAR_TRACK_WIDTH * show_factor;
        let track_cross_min = max_cross - track_thickness;
        let track_rect = if axis == 0 {
            egui::Rect::from_min_max(
                egui::pos2(inner_rect.min.x, track_cross_min),
                egui::pos2(inner_rect.max.x, max_cross),
            )
        } else {
            egui::Rect::from_min_max(
                egui::pos2(track_cross_min, inner_rect.min.y),
                egui::pos2(max_cross, inner_rect.max.y),
            )
        };

        let handle_cross_thickness = EDITOR_SCROLLBAR_HANDLE_THICKNESS * show_factor;
        let handle_cross_min = track_cross_min + (track_thickness - handle_cross_thickness) * 0.5;
        let from_content = |content| {
            egui::emath::remap_clamp(
                content,
                0.0..=content_size[axis],
                inner_rect.min[axis]..=inner_rect.max[axis],
            )
        };
        let handle_length = (from_content(scroll_offset[axis] + inner_rect.size()[axis])
            - from_content(scroll_offset[axis]))
        .max(scroll_style.handle_min_length);
        let handle_start = egui::emath::remap_clamp(
            scroll_offset[axis],
            0.0..=max_offset[axis],
            inner_rect.min[axis]..=(inner_rect.max[axis] - handle_length),
        );
        let handle_rect = if axis == 0 {
            egui::Rect::from_min_max(
                egui::pos2(handle_start, handle_cross_min),
                egui::pos2(
                    handle_start + handle_length,
                    handle_cross_min + handle_cross_thickness,
                ),
            )
        } else {
            egui::Rect::from_min_max(
                egui::pos2(handle_cross_min, handle_start),
                egui::pos2(
                    handle_cross_min + handle_cross_thickness,
                    handle_start + handle_length,
                ),
            )
        };

        let response = ui.ctx().read_response(scroll_output.id.with(axis));
        let pointer_on_handle = response.as_ref().is_some_and(|response| response.hovered())
            && ui.input(|input| {
                input
                    .pointer
                    .latest_pos()
                    .is_some_and(|pointer_pos| handle_rect.contains(pointer_pos))
            });
        let handle_color = match response.as_ref() {
            Some(response) if response.is_pointer_button_down_on() || response.dragged() => {
                palette.dragged_handle
            }
            Some(response) if response.hovered() && pointer_on_handle => palette.hovered_handle,
            _ => palette.resting_handle,
        };

        if ui.is_rect_visible(track_rect) {
            let corner_radius = EDITOR_SCROLLBAR_HANDLE_MAX_CORNER_RADIUS
                .min(handle_rect.width().min(handle_rect.height()) * 0.5);
            ui.painter().add(egui::epaint::Shape::rect_filled(
                handle_rect,
                corner_radius,
                handle_color,
            ));
        }
    }
}

struct SurfaceFramePrep {
    element_windows_own_input: bool,
    presentation_mode: ScriptViewMode,
    layout: Arc<ScreenplayLayout>,
    editor_id: egui::Id,
    ruler_rect: Option<Rect>,
    popup_hit_rect: Option<Rect>,
    reveal_intent: RevealIntent,
    zoom_compensation_queued: bool,
    selection: Selection,
    page_compatibility: Option<BodyScrollCompatibility>,
    page_compatibility_changed: bool,
    page_auto_was_active: bool,
    page_auto_frame: auto_scroll::GestureFrame,
    scroll_fade: egui::style::ScrollFadeStyle,
}

struct SurfaceFrameOutputs<'a> {
    presented_pages: Vec<PresentedPage>,
    frame_projections: Vec<Option<Vec<Option<presentation_geometry::PresentationLine<'a>>>>>,
    rendered_scale: f32,
    frame_note_markers: Vec<NoteMarkerGeometry>,
    hovered_note_marker: Option<NoteLineKey>,
    frame_alt_controls: Vec<AltOverlayGeometry>,
    hovered_alt_control: Option<AltOverlayAction>,
    popup_hit_rect: Option<Rect>,
}

impl<'a> SurfaceFrameOutputs<'a> {
    fn new(prep: &'a SurfaceFramePrep) -> Self {
        let page_count = prep.layout.pages.len();
        Self {
            presented_pages: Vec::with_capacity(page_count),
            frame_projections: std::iter::repeat_with(|| None).take(page_count).collect(),
            rendered_scale: 1.0,
            frame_note_markers: Vec::new(),
            hovered_note_marker: None,
            frame_alt_controls: Vec::new(),
            hovered_alt_control: None,
            popup_hit_rect: prep.popup_hit_rect,
        }
    }
}

impl ScriptCraftApp {
    fn page_auto_scroll(&self, surface: EditorSurface) -> &BodyAutoScrollState {
        match surface {
            EditorSurface::Body => &self.body_auto_scroll,
            EditorSurface::TitlePage => &self.title_view.auto_scroll,
        }
    }

    fn page_auto_scroll_mut(&mut self, surface: EditorSurface) -> &mut BodyAutoScrollState {
        match surface {
            EditorSurface::Body => &mut self.body_auto_scroll,
            EditorSurface::TitlePage => &mut self.title_view.auto_scroll,
        }
    }

    pub(crate) fn reset_body_auto_scroll(&mut self) {
        self.body_auto_scroll.reset();
    }

    pub(crate) fn cancel_body_auto_scroll(&mut self) {
        self.body_auto_scroll.cancel_gesture();
    }

    pub(crate) fn reset_title_auto_scroll(&mut self) {
        self.title_view.auto_scroll.reset();
    }

    pub(crate) fn cancel_title_auto_scroll(&mut self) {
        self.title_view.auto_scroll.cancel_gesture();
    }

    fn reset_page_auto_scroll(&mut self, surface: EditorSurface) {
        self.page_auto_scroll_mut(surface).reset();
    }

    fn cancel_page_auto_scroll(&mut self, surface: EditorSurface) {
        self.page_auto_scroll_mut(surface).cancel_gesture();
    }

    pub(crate) fn body_auto_scroll_blocked(&self, ctx: &egui::Context) -> bool {
        self.active_editor_surface != EditorSurface::Body
            || self.title_view_state_swapped
            || self.title_view.view.surface_focused
            || ctx.input(|input| {
                input.viewport().focused == Some(false) || input.viewport().close_requested()
            })
            || self.shared_auto_scroll_blocked(ctx)
    }

    pub(crate) fn body_auto_scroll_owns_middle(
        &self,
        ctx: &egui::Context,
        point: Option<Pos2>,
    ) -> bool {
        if !self.page_auto_scroll_compatible(EditorSurface::Body, ctx) {
            return false;
        }
        if !self.body_auto_scroll.gesture.is_active()
            && (self.view.pending_zoom_anchor.is_some()
                || self.view.reveal_intent == super::RevealIntent::Conditional)
        {
            return false;
        }
        self.body_auto_scroll.owns_middle(point)
    }

    pub(crate) fn title_auto_scroll_owns_middle(
        &self,
        ctx: &egui::Context,
        point: Option<Pos2>,
    ) -> bool {
        if !self.title_view_state_swapped
            || !self.page_auto_scroll_compatible(EditorSurface::TitlePage, ctx)
        {
            return false;
        }
        let state = &self.title_view.auto_scroll;
        if !state.gesture.is_active()
            && (self.view.pending_zoom_anchor.is_some()
                || self.view.reveal_intent == super::RevealIntent::Conditional)
        {
            return false;
        }
        state.owns_middle(point)
    }

    pub(crate) fn body_auto_scroll_contains_route(
        &self,
        ctx: &egui::Context,
        point: Option<Pos2>,
    ) -> bool {
        self.page_auto_scroll_compatible(EditorSurface::Body, ctx)
            && point
                .filter(|point| finite_pos(*point))
                .is_some_and(|point| self.body_auto_scroll.contains_body_region(point))
    }

    pub(crate) fn title_auto_scroll_contains_route(
        &self,
        ctx: &egui::Context,
        point: Option<Pos2>,
    ) -> bool {
        self.title_view_state_swapped
            && self.page_auto_scroll_compatible(EditorSurface::TitlePage, ctx)
            && point
                .filter(|point| finite_pos(*point))
                .is_some_and(|point| self.title_view.auto_scroll.contains_body_region(point))
    }

    fn page_auto_scroll_compatible(&self, surface: EditorSurface, ctx: &egui::Context) -> bool {
        if self.page_auto_scroll_blocked(surface, ctx) {
            return false;
        }
        let state = self.page_auto_scroll(surface);
        let viewport = match surface {
            EditorSurface::Body => egui::ViewportId::ROOT,
            EditorSurface::TitlePage => crate::views::title_page::viewport_id(),
        };
        let zoom_percent = self.zoom_for_surface(surface);
        let compatible = state.compatibility.as_ref().is_some_and(|signature| {
            signature.surface == surface
                && signature.viewport == viewport
                && signature.root_view == self.root_document_view
                && signature.mode == resolve_presentation_mode(surface, || self.script_view_mode)
                && signature.zoom_percent == zoom_percent
                && signature.pixels_per_point == ctx.pixels_per_point()
                && signature.revision == self.session.revision()
                && signature.activation_generation == self.script_note_workspace.reset_generation
                && Arc::ptr_eq(
                    &signature.document_identity,
                    self.session.project().layout_identity(),
                )
                && signature.root_rect == ctx.content_rect()
        });
        compatible && state.publication.is_some() && state.actual.is_some()
    }

    pub(crate) fn title_auto_scroll_blocked(&self, ctx: &egui::Context) -> bool {
        let title_focus = self.surface_view(EditorSurface::TitlePage).surface_focused;
        self.active_editor_surface != EditorSurface::TitlePage
            || !self.title_page_window_open
            || self.title_viewport_unsupported
            || !title_focus
            || ctx.input(|input| {
                input.viewport().focused != Some(true) || input.viewport().close_requested()
            })
            || self.shared_auto_scroll_blocked(ctx)
    }

    fn shared_auto_scroll_blocked(&self, ctx: &egui::Context) -> bool {
        #[cfg(target_os = "windows")]
        let native_output_owner = self.native_output_modal_active
            || self.windows_print_preparation.is_some()
            || self.windows_print_session.is_some();
        #[cfg(target_os = "macos")]
        let native_output_owner =
            self.native_output_modal_active || self.native_operation_coordinator.is_active();
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let native_output_owner = self.native_output_modal_active;
        self.root_document_view != crate::app::RootDocumentView::Script
            || self.element_windows.owns_input()
            || self.pending_fdx_open.is_some()
            || self.replacement_open_pending()
            || self.script_note_workspace.open_note.is_some()
            || self.script_note_workspace.new_type_dialog_open
            || self.story_map_target_dialog.owns_input()
            || self.story_map_context_menu.open
            || self.sprint_timer.popup_open
            || native_output_owner
            || self.menu_popup_blocks_input(ctx)
            || egui::Popup::is_any_open(ctx)
    }

    fn page_auto_scroll_blocked(&self, surface: EditorSurface, ctx: &egui::Context) -> bool {
        match surface {
            EditorSurface::Body => self.body_auto_scroll_blocked(ctx),
            EditorSurface::TitlePage => {
                self.title_auto_scroll_blocked(ctx)
                    || (self.title_view_state_swapped && !self.view.surface_focused)
            }
        }
    }

    pub(crate) fn live_document_surface(&mut self, ui: &mut egui::Ui, surface: EditorSurface) {
        let Some((prep, scroll_area)) = self.prepare_surface_frame(ui, surface) else {
            return;
        };
        let mut outputs = SurfaceFrameOutputs::new(&prep);
        let scroll_output = scroll_area.show(ui, |ui| {
            self.paint_surface_viewport(ui, surface, &prep, &mut outputs);
        });
        self.finish_surface_frame(ui, surface, &prep, outputs, scroll_output);
    }

    fn prepare_surface_frame(
        &mut self,
        ui: &mut egui::Ui,
        surface: EditorSurface,
    ) -> Option<(SurfaceFramePrep, egui::ScrollArea)> {
        if surface == EditorSurface::Body {
            self.script_note_workspace.marker_anchor = None;
        }
        let element_windows_own_input = self.element_windows.owns_input()
            || self.smart_type_lists_open
            || self.spelling_window.is_some()
            || self.dialogue_continuation_window_open;
        let presentation_mode = resolve_presentation_mode(surface, || self.script_view_mode);
        let layout = match self.layout_for_render(surface) {
            Ok(layout) => layout,
            Err(error) => {
                self.reset_page_auto_scroll(surface);
                self.view.page_geometry.invalidate();
                self.view.page_scale = None;
                self.show_error(format!(
                    "LAYOUT_BUILD_FAILED: {}; document unchanged",
                    crate::app::errors::safe_layout_error_category(&error)
                ));
                return None;
            }
        };
        let Some(prepared_fonts) = self.prepared_document_fonts.clone() else {
            self.reset_page_auto_scroll(surface);
            self.show_error(
                "FONT_PREPARATION_FAILED: no prepared environment; document unchanged".to_owned(),
            );
            return None;
        };
        let fonts_ready = self
            .document_font_store
            .register_prepared_fonts(ui.ctx(), &prepared_fonts)
            .map_err(|_| ());
        match fonts_ready {
            Err(()) => {
                self.reset_page_auto_scroll(surface);
                self.show_error(
                    "FONT_PREPARATION_FAILED: resolved face registration failed; document unchanged"
                        .to_owned(),
                );
                return None;
            }
            Ok(false) => {
                self.reset_page_auto_scroll(surface);
                // add_font publishes at the next egui pass. Do not allow either
                // editor surface to build a galley with a merely queued family.
                self.view.page_geometry.invalidate();
                self.view.page_scale = None;
                ui.ctx().request_repaint();
                return None;
            }
            Ok(true) => {}
        }
        self.view.rendered_revision = Some(self.session.revision());
        let editor_id = ui.scope_id().with(EDITOR_SURFACE_ID);
        let ruler_rect = if surface == EditorSurface::Body && self.settings_store.ruler_visible() {
            let (_, rect) =
                ui.allocate_space(Vec2::new(ui.available_width(), RULER_ALLOCATED_HEIGHT));
            ui.painter()
                .rect_filled(rect, 0.0, self.theme_palette.script_workspace.background);
            Some(rect)
        } else {
            None
        };
        let scroll_outer_rect = ui.available_rect_before_wrap();
        // Snapshot routing geometry before input callbacks; those callbacks hold the context lock.
        let popup_hit_rect = self.smart_type_popup_routing_rect(ui.ctx());
        let reveal_intent = self.view.reveal_intent;
        let pending_zoom_anchor = self.view.pending_zoom_anchor;
        let zoom_compensation_offset = pending_zoom_anchor.and_then(|anchor| {
            prepaint_zoom_scroll_offset(
                anchor,
                layout.pages.len(),
                layout.inputs.paper_width as f32,
                layout.inputs.paper_height as f32,
                presentation_mode,
                layout.pages.iter().map(|page| {
                    (
                        page.content_bounds.y as f32,
                        page.content_bounds.height as f32,
                    )
                }),
                layout.inputs.font_size as f32,
                self.view.zoom_percent,
                scroll_outer_rect,
                ui.spacing().item_spacing.y,
            )
            .map(|plan| plan.scroll_offset)
        });
        let zoom_compensation_queued = zoom_compensation_offset.is_some();
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        let scroll_area_id = ui.scope_id().with("page-editor-scroll");
        let current_metrics = presentation_metrics_at_zoom(
            ui.available_width().max(0.0),
            layout.inputs.paper_width as f32,
            layout.inputs.font_size as f32,
            self.view.zoom_percent,
        );
        let page_compatibility = Some(BodyScrollCompatibility {
            surface,
            viewport: match surface {
                EditorSurface::Body => egui::ViewportId::ROOT,
                EditorSurface::TitlePage => crate::views::title_page::viewport_id(),
            },
            root_view: self.root_document_view,
            mode: presentation_mode,
            scroll_area_id,
            outer_rect: scroll_outer_rect,
            root_rect: ui.ctx().content_rect(),
            page_count: layout.pages.len(),
            paper_size: Vec2::new(
                layout.inputs.paper_width as f32,
                layout.inputs.paper_height as f32,
            ),
            scale: current_metrics.scale,
            pixels_per_point: ui.ctx().pixels_per_point(),
            zoom_percent: self.zoom_for_surface(surface),
            revision: self.session.revision(),
            activation_generation: self.script_note_workspace.reset_generation,
            document_identity: self.session.project().layout_identity().clone(),
        });
        let page_compatibility_changed = page_compatibility.as_ref().is_some_and(|current| {
            self.page_auto_scroll(surface)
                .compatibility
                .as_ref()
                .is_some_and(|previous| !previous.compatible_with(current))
        });
        if page_compatibility_changed || self.page_auto_scroll_blocked(surface, ui.ctx()) {
            self.reset_page_auto_scroll(surface);
        }
        let prior_actual_valid = self.page_auto_scroll(surface).actual.is_some_and(|actual| {
            finite_nonnegative_vec(actual.offset)
                && finite_positive_rect_size(actual.inner_rect)
                && finite_nonnegative_vec(actual.content_size)
        });
        if self.page_auto_scroll(surface).actual.is_some() && !prior_actual_valid {
            self.reset_page_auto_scroll(surface);
        }
        let pointer = ui.ctx().input(|input| input.pointer.latest_pos());
        let wheel_over_page = self
            .page_auto_scroll(surface)
            .publication
            .as_ref()
            .is_some_and(|publication| {
                pointer.is_some_and(|point| {
                    publication
                        .interaction_rect
                        .intersect(publication.clip)
                        .contains(point)
                        && !popup_pointer_owns(popup_hit_rect, Some(point))
                })
            })
            && ui.ctx().input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
            });
        let popup_or_overlay_press = ui.ctx().input(|input| {
            input.events.iter().any(|event| match event {
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } if !popup_pointer_owns(popup_hit_rect, Some(*pos))
                    && *button == egui::PointerButton::Secondary
                    && self.page_auto_scroll(surface).contains_body_region(*pos) =>
                {
                    true
                }
                egui::Event::PointerButton {
                    pos, pressed: true, ..
                } => {
                    !popup_pointer_owns(popup_hit_rect, Some(*pos))
                        && self
                            .page_auto_scroll(surface)
                            .higher_priority_overlay_at(*pos)
                }
                _ => false,
            })
        });
        let pending_manual_owner = element_windows_own_input
            || wheel_over_page
            || popup_or_overlay_press
            || ui.ctx().input(|input| input.viewport().close_requested())
            || (pending_zoom_anchor.is_some()
                || reveal_intent == super::RevealIntent::Conditional
                || stock_scrollbar_owns_input(
                    ui,
                    scroll_area_id,
                    self.page_auto_scroll(surface).actual,
                ));
        if pending_manual_owner {
            self.cancel_page_auto_scroll(surface);
        }
        let page_auto_was_active = self.page_auto_scroll(surface).gesture.is_active();
        let mut page_auto_frame = auto_scroll::GestureFrame::default();
        if !self.page_auto_scroll_blocked(surface, ui.ctx()) {
            let publication = self.page_auto_scroll(surface).publication.clone();
            page_auto_frame = self
                .page_auto_scroll_mut(surface)
                .gesture
                .process_body_frame(ui.ctx(), |point| {
                    publication
                        .as_ref()
                        .is_some_and(|publication| publication.eligible(point))
                });
        }
        let mut page_auto_request = None;
        if page_auto_frame.active && !pending_manual_owner && !page_compatibility_changed {
            if let Some(actual) = self
                .page_auto_scroll(surface)
                .actual
                .filter(|_| prior_actual_valid)
            {
                let maximum = (actual.content_size - actual.inner_rect.size()).max(Vec2::ZERO);
                let requested = actual.offset + page_auto_frame.delta;
                if finite_nonnegative_vec(maximum)
                    && requested.x.is_finite()
                    && requested.y.is_finite()
                {
                    let requested = requested.clamp(Vec2::ZERO, maximum);
                    if finite_nonnegative_vec(requested) {
                        page_auto_request = Some(requested);
                        self.page_auto_scroll_mut(surface).requested_offset = Some(requested);
                    } else {
                        self.reset_page_auto_scroll(surface);
                        page_auto_frame = auto_scroll::GestureFrame::default();
                    }
                } else {
                    self.reset_page_auto_scroll(surface);
                    page_auto_frame = auto_scroll::GestureFrame::default();
                }
            } else if self.page_auto_scroll(surface).gesture.is_active() {
                self.reset_page_auto_scroll(surface);
                page_auto_frame = auto_scroll::GestureFrame::default();
            }
        }
        // Temporarily override the current surface Ui style; keep the shared
        // context style and this ScrollArea's persistent identity unchanged.
        let scroll_fade = ui.style().spacing.scroll.fade;
        ui.style_mut().spacing.scroll.fade.strength = 0.0;
        let mut scroll_area = egui::ScrollArea::both()
            .id_salt("page-editor-scroll")
            .content_margin(egui::Margin {
                left: 0,
                right: 0,
                top: SCRIPT_VIEW_TOP_PAGE_EDGE_PADDING as i8,
                bottom: SCRIPT_VIEW_BOTTOM_PAGE_EDGE_PADDING as i8,
            });
        if element_windows_own_input {
            scroll_area = scroll_area.scroll_source(egui::scroll_area::ScrollSource::NONE);
        }
        if let Some(offset) = zoom_compensation_offset {
            scroll_area = scroll_area.scroll_offset(offset);
        } else if reveal_intent != super::RevealIntent::Conditional {
            if let Some(offset) = page_auto_request {
                scroll_area = scroll_area.scroll_offset(offset);
            }
        }
        Some((
            SurfaceFramePrep {
                element_windows_own_input,
                presentation_mode,
                layout,
                editor_id,
                ruler_rect,
                popup_hit_rect,
                reveal_intent,
                zoom_compensation_queued,
                selection,
                page_compatibility,
                page_compatibility_changed,
                page_auto_was_active,
                page_auto_frame,
                scroll_fade,
            },
            scroll_area,
        ))
    }

    fn paint_surface_viewport<'a>(
        &mut self,
        ui: &mut egui::Ui,
        surface: EditorSurface,
        prep: &'a SurfaceFramePrep,
        outputs: &mut SurfaceFrameOutputs<'a>,
    ) {
        let SurfaceFramePrep {
            presentation_mode,
            layout,
            editor_id,
            reveal_intent,
            zoom_compensation_queued,
            selection,
            ..
        } = prep;
        let (presentation_mode, editor_id, reveal_intent, zoom_compensation_queued, selection) = (
            *presentation_mode,
            *editor_id,
            *reveal_intent,
            *zoom_compensation_queued,
            *selection,
        );
        let SurfaceFrameOutputs {
            presented_pages,
            frame_projections,
            rendered_scale,
            frame_note_markers,
            hovered_note_marker,
            frame_alt_controls,
            hovered_alt_control,
            popup_hit_rect,
        } = outputs;
        // ScrollArea's child max rect is the actual inner viewport after
        // reserved scrollbar width and parent clipping have been applied.
        let viewport_width = ui.available_width().max(0.0);
        let metrics = presentation_metrics_at_zoom(
            viewport_width,
            layout.inputs.paper_width as f32,
            layout.inputs.font_size as f32,
            self.view.zoom_percent,
        );
        let geometry = page_scroll_geometry(viewport_width, metrics.page_width);
        debug_assert_eq!(
            geometry.horizontal_overflow,
            geometry.content_width > geometry.viewport_width
        );
        let scale = metrics.scale;
        *rendered_scale = scale;
        self.view.page_scale = Some(scale);
        ui.set_min_width(geometry.content_width);
        // Allocate every page row to preserve full scroll extent and source geometry;
        // page painting is a separate viewport-bounded pass below.
        let editor_clip = ui.clip_rect();
        let popup_editor_bounds = Some(editor_clip.intersect(ui.ctx().content_rect()));
        let vertical_item_spacing = ui.spacing().item_spacing.y;
        if presentation_mode == ScriptViewMode::Speed {
            // Only page-row allocation uses this local Ui style; restore it
            // before paint/reveal widgets and leave the shared context intact.
            ui.spacing_mut().item_spacing.y = 0.0;
        }
        for (page_index, page) in layout.pages.iter().enumerate() {
            let policy = presented_page_policy(
                presentation_mode,
                layout.inputs.paper_height as f32,
                page.content_bounds.y as f32,
                page.content_bounds.height as f32,
                scale,
                vertical_item_spacing,
            );
            ui.horizontal(|ui| {
                // Explicit geometry owns all horizontal spacing; default
                // row gaps would inflate measured scroll content.
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(geometry.leading_padding);
                let page_rect = ui
                    .allocate_space(Vec2::new(metrics.page_width, policy.page_height))
                    .1;
                let trailing_padding =
                    (geometry.content_width - geometry.leading_padding - metrics.page_width)
                        .max(0.0);
                ui.add_space(trailing_padding);
                presented_pages.push(PresentedPage {
                    rect: page_rect,
                    document_y_offset: policy.document_y_offset,
                });
            });
            if policy.explicit_gap > 0.0 {
                ui.add_space(policy.explicit_gap);
            }
        }
        if presentation_mode == ScriptViewMode::Speed {
            ui.spacing_mut().item_spacing.y = vertical_item_spacing;
        }
        let paint_range = viewport_paint_page_range(presented_pages, editor_clip);
        let caret_page_index =
            self.caret_page_index(layout, surface, selection, reveal_intent, paint_range);
        let mut pages_to_project = paint_range
            .map(|(first, last)| (first..=last).collect::<Vec<_>>())
            .unwrap_or_default();
        if let Some(page_index) = caret_page_index {
            if !pages_to_project.contains(&page_index) {
                pages_to_project.push(page_index);
            }
        }
        for page_index in pages_to_project.iter().copied() {
            if frame_projections[page_index].is_none() {
                frame_projections[page_index] = Some(
                    layout.pages[page_index]
                        .lines
                        .iter()
                        .map(|line| crate::presentation::geometry::project_line(line, scale).ok())
                        .collect(),
                );
            }
        }
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            *frame_note_markers = project_visible_markers(
                layout,
                self.session.project(),
                presented_pages,
                scale,
                editor_clip,
            );
            self.script_note_workspace.marker_anchor = self
                .script_note_workspace
                .open_note
                .as_ref()
                .and_then(|open_note| {
                    frame_note_markers
                        .iter()
                        .find(|marker| marker.note_ids.contains(open_note))
                })
                .map(|marker| crate::widgets::script_note::state::MarkerAnchor {
                    line_key: (marker.line_key.page_index, marker.line_key.line_index),
                    baseline: marker.baseline,
                    marker_left: marker.marker_left,
                    marker_right: marker.marker_right,
                    baseline_visible: marker.baseline_visible,
                });
            if self.script_note_workspace.reveal_pending
                && self
                    .script_note_workspace
                    .marker_anchor
                    .is_some_and(|anchor| anchor.baseline_visible)
            {
                self.script_note_workspace.reveal_pending = false;
            }
        }
        *hovered_note_marker = hovered_marker(
            frame_note_markers,
            ui.input(|input| input.pointer.latest_pos()),
        );
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            let active_alt_element = if self.app_command_availability().dialogue_alt_add {
                self.session
                    .dialogue_alt_target()
                    .filter(|target| target.can_add)
                    .map(|target| target.element_index)
            } else {
                None
            };
            *frame_alt_controls = project_alt_controls(
                layout,
                self.session.project(),
                presented_pages,
                &pages_to_project,
                scale,
                editor_clip,
                active_alt_element,
                ui.painter(),
            );
            *hovered_alt_control = hovered_alt_control_at(
                frame_alt_controls,
                ui.input(|input| input.pointer.latest_pos()),
            );
        }
        let hovered_key = hovered_note_marker.map(|key| (key.page_index, key.line_index));
        if self.script_note_workspace.hovered_marker != hovered_key {
            self.script_note_workspace.hovered_marker = hovered_key;
            ui.ctx().request_repaint();
        }
        let caret_geometry = self.resolve_caret_geometry(
            layout,
            selection,
            reveal_intent,
            caret_page_index,
            frame_projections,
            scale,
        );
        let caret_viewport =
            caret_page_index
                .zip(caret_geometry)
                .and_then(|(page_index, caret)| {
                    presented_pages
                        .get(page_index)
                        .map(|page| viewport_caret_rect(caret, *page, scale))
                });
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            let popup_anchor = caret_viewport.map(|geometry| geometry.visual_rect);
            if let (Some(anchor), Some(bounds)) = (popup_anchor, popup_editor_bounds) {
                if let Some(painted_rect) = self.paint_smart_type_popup(ui.ctx(), anchor, bounds) {
                    *popup_hit_rect = Some(painted_rect);
                }
            } else {
                self.dismiss_current_smart_type_context();
            }
        } else {
            self.reset_smart_type_popup_context();
        }
        if self.view.surface_focused {
            let to_global = ui
                .ctx()
                .layer_transform_to_global(ui.layer_id())
                .unwrap_or_default();
            let (rect, cursor_rect) = match caret_viewport {
                Some(geometry) if editor_clip.intersects(geometry.visual_rect) => {
                    (geometry.canonical_line_rect, geometry.visual_rect)
                }
                _ => (
                    editor_clip,
                    egui::Rect::from_min_size(editor_clip.left_bottom(), egui::Vec2::ZERO),
                ),
            };
            ui.output_mut(|output| {
                if output.ime.is_none() {
                    output.ime = Some(egui::output::IMEOutput {
                        purpose: egui::IMEPurpose::Normal,
                        rect: to_global * rect,
                        cursor_rect: to_global * cursor_rect,
                        should_interrupt_composition: false,
                    });
                }
            });
        }
        let caret_paint_page_index = (selection.anchor == selection.focus)
            .then_some(caret_page_index)
            .flatten();
        caret::reveal_caret_if_needed(
            ui,
            reveal_intent,
            zoom_compensation_queued,
            caret_page_index.zip(caret_geometry),
            presented_pages,
            scale,
            editor_clip,
        );
        if let Some((first, last)) = paint_range {
            for (page_index, presented_page) in presented_pages
                .iter()
                .enumerate()
                .take(last.saturating_add(1))
                .skip(first)
            {
                let page_markers = frame_note_markers
                    .iter()
                    .filter(|marker| marker.line_key.page_index == page_index)
                    .cloned()
                    .collect::<Vec<_>>();
                let page_alt_controls = frame_alt_controls
                    .iter()
                    .filter(|control| control.page_index == page_index)
                    .cloned()
                    .collect::<Vec<_>>();
                self.paint_page(
                    ui,
                    layout,
                    page_index,
                    *presented_page,
                    metrics,
                    frame_projections[page_index].as_deref().unwrap_or(&[]),
                    editor_id,
                    caret_paint_page_index,
                    caret_geometry,
                    surface,
                    presentation_mode,
                    &page_markers,
                    *hovered_note_marker,
                    &page_alt_controls,
                    *hovered_alt_control,
                    editor_clip,
                );
            }
        }
    }

    fn finish_surface_frame(
        &mut self,
        ui: &mut egui::Ui,
        surface: EditorSurface,
        prep: &SurfaceFramePrep,
        outputs: SurfaceFrameOutputs<'_>,
        scroll_output: egui::scroll_area::ScrollAreaOutput<()>,
    ) {
        let SurfaceFramePrep {
            element_windows_own_input,
            layout,
            editor_id,
            ruler_rect,
            zoom_compensation_queued,
            selection,
            page_compatibility,
            page_compatibility_changed,
            page_auto_was_active,
            page_auto_frame,
            scroll_fade,
            ..
        } = prep;
        let (element_windows_own_input, editor_id, ruler_rect, zoom_compensation_queued) = (
            *element_windows_own_input,
            *editor_id,
            *ruler_rect,
            *zoom_compensation_queued,
        );
        let (selection, page_compatibility_changed, page_auto_was_active, page_auto_frame) = (
            *selection,
            *page_compatibility_changed,
            *page_auto_was_active,
            *page_auto_frame,
        );
        let SurfaceFrameOutputs {
            presented_pages,
            frame_projections,
            rendered_scale,
            frame_note_markers,
            hovered_note_marker,
            frame_alt_controls,
            hovered_alt_control,
            popup_hit_rect,
        } = outputs;
        let actual = BodyScrollSnapshot {
            offset: scroll_output.state.unclamped_offset(),
            inner_rect: scroll_output.inner_rect,
            content_size: scroll_output.content_size,
        };
        let finite_actual = finite_nonnegative_vec(actual.offset)
            && finite_positive_rect_size(actual.inner_rect)
            && finite_nonnegative_vec(actual.content_size);
        self.page_auto_scroll_mut(surface).requested_offset = None;
        if finite_actual
            && !self.page_auto_scroll_blocked(surface, ui.ctx())
            && !page_compatibility_changed
        {
            let state = self.page_auto_scroll_mut(surface);
            state.actual = Some(actual);
            state.compatibility = page_compatibility.clone();
        } else {
            self.reset_page_auto_scroll(surface);
        }
        if let (Some(strip), Some(first_page)) = (ruler_rect, presented_pages.first()) {
            paint_ruler(
                ui,
                strip,
                first_page.rect.left(),
                first_page.rect.width(),
                self.theme_palette.script_workspace.page.paper,
                rendered_scale,
                layout.inputs.paper_width,
                selection.focus.element,
                layout,
                &mut self.ruler,
                ui.visuals().dark_mode,
            );
        }
        let editor_scrollbar_palette = self.theme_palette.script_workspace.editor_scrollbar;
        paint_editor_scrollbar_handle(ui, &scroll_output, editor_scrollbar_palette);
        if self.development_mode {
            self.responsiveness
                .note_revision_painted(self.session.revision(), Instant::now());
        }
        ui.style_mut().spacing.scroll.fade = *scroll_fade;
        let scale = rendered_scale;
        let published_scroll_offset = scroll_output.state.unclamped_offset();
        self.reveal_intent_after_frame(zoom_compensation_queued);

        let actual_clip = scroll_output.inner_rect.intersect(ui.clip_rect());
        let geometry_count_matches = presented_pages.len() == layout.pages.len();
        let needs_repaint = if geometry_count_matches {
            self.view.page_geometry.publish(
                self.frame_index,
                self.session.revision(),
                ui.ctx().content_rect(),
                scale,
                &presented_pages,
                actual_clip,
                published_scroll_offset,
            )
        } else {
            self.view.page_geometry.invalidate();
            true
        };
        if geometry_count_matches {
            // The request is consumed only after the scaled page geometry has
            // been published. Invalid/missing anchors simply preserve old behavior.
            self.view.pending_zoom_anchor = None;
        }
        if needs_repaint {
            self.request_repaint(ui.ctx());
        }

        // This is the only interactive response in the painted editor. Pages remain
        // source-mapped geometry, not independent focusable widgets.
        let mut editor_interaction_rect = scroll_output.inner_rect;
        if !element_windows_own_input {
            let scrollbar_width = ui.style().spacing.scroll.bar_width;
            if scroll_output.content_size.y > scroll_output.inner_rect.height() {
                editor_interaction_rect.max.x = (editor_interaction_rect.max.x - scrollbar_width)
                    .max(editor_interaction_rect.min.x);
            }
            if scroll_output.content_size.x > scroll_output.inner_rect.width() {
                editor_interaction_rect.max.y = (editor_interaction_rect.max.y - scrollbar_width)
                    .max(editor_interaction_rect.min.y);
            }
        }
        let response = ui
            .interact(
                editor_interaction_rect,
                editor_id,
                if element_windows_own_input {
                    Sense::hover()
                } else {
                    Sense::click_and_drag()
                },
            )
            .on_hover_cursor(if hovered_alt_control.is_some() {
                egui::CursorIcon::PointingHand
            } else if hovered_note_marker.is_some() {
                egui::CursorIcon::PointingHand
            } else {
                document_cursor_icon()
            });
        if !element_windows_own_input {
            let secondary_on_note_marker = surface == EditorSurface::Body
                && response.secondary_clicked()
                && response
                    .interact_pointer_pos()
                    .is_some_and(|pointer| marker_at(&frame_note_markers, pointer).is_some());
            let secondary_on_alt_control = surface == EditorSurface::Body
                && response.secondary_clicked()
                && (response.interact_pointer_pos().is_some_and(|pointer| {
                    hovered_alt_control_at(&frame_alt_controls, Some(pointer)).is_some()
                }) || ui
                    .input(|input| input.pointer.press_origin())
                    .is_some_and(|origin| {
                        hovered_alt_control_at(&frame_alt_controls, Some(origin)).is_some()
                    }));
            self.handle_pointer_response(
                ui,
                editor_id,
                &response,
                layout,
                &presented_pages,
                scale,
                &frame_projections,
                surface,
                &frame_note_markers,
                &frame_alt_controls,
                page_auto_frame.owned_input || page_auto_was_active,
                popup_hit_rect,
            );
            if !secondary_on_note_marker
                && !secondary_on_alt_control
                && !popup_pointer_owns(
                    popup_hit_rect,
                    response
                        .interact_pointer_pos()
                        .or_else(|| ui.input(|input| input.pointer.press_origin())),
                )
            {
                match surface {
                    EditorSurface::Body => self.show_body_context_menu(&response, ui.ctx()),
                    EditorSurface::TitlePage => self.show_title_context_menu(&response, ui.ctx()),
                }
            }
        }
        if self.view.surface_focused && !element_windows_own_input {
            ui.ctx().memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    editor_id,
                    egui::EventFilter {
                        tab: true,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    },
                );
            });
        }
        let publication_valid = layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
            && geometry_count_matches
            && self.page_auto_scroll(surface).actual.is_some()
            && page_compatibility.is_some()
            && finite_positive_rect(editor_interaction_rect.intersect(actual_clip))
            && !self.page_auto_scroll_blocked(surface, ui.ctx());
        if publication_valid {
            let paint_anchor = {
                let state = self.page_auto_scroll_mut(surface);
                state.publication = Some(BodyAutoScrollPublication {
                    interaction_rect: editor_interaction_rect,
                    clip: actual_clip,
                    note_markers: frame_note_markers,
                    alt_controls: frame_alt_controls,
                });
                page_auto_frame.active && state.gesture.is_active()
            };
            if paint_anchor {
                auto_scroll::paint_anchor(
                    ui.painter(),
                    actual_clip,
                    self.page_auto_scroll(surface).gesture.anchor(),
                    self.theme_palette.script_workspace.page.subdued_text,
                );
                auto_scroll::set_active_cursor(ui.ctx(), true);
            }
        } else {
            self.reset_page_auto_scroll(surface);
        }
    }
}

fn stock_scrollbar_owns_input(
    ui: &egui::Ui,
    scroll_area_id: egui::Id,
    actual: Option<BodyScrollSnapshot>,
) -> bool {
    let response_active = [0, 1].into_iter().any(|axis| {
        ui.ctx()
            .read_response(scroll_area_id.with(axis))
            .is_some_and(|response| response.dragged() || response.is_pointer_button_down_on())
    });
    if response_active {
        return true;
    }
    let Some(actual) = actual else {
        return false;
    };
    let bar_width = ui.style().spacing.scroll.bar_width;
    let pointer = ui
        .ctx()
        .input(|input| (input.pointer.primary_down(), input.pointer.latest_pos()));
    let (primary_down, Some(pointer)) = pointer else {
        return false;
    };
    if !primary_down || !finite_pos(pointer) {
        return false;
    }
    let inner = actual.inner_rect;
    let vertical = actual.content_size.y > inner.height()
        && egui::Rect::from_min_max(
            egui::pos2((inner.right() - bar_width).max(inner.left()), inner.top()),
            inner.right_bottom(),
        )
        .contains(pointer);
    let horizontal = actual.content_size.x > inner.width()
        && egui::Rect::from_min_max(
            egui::pos2(inner.left(), (inner.bottom() - bar_width).max(inner.top())),
            inner.right_bottom(),
        )
        .contains(pointer);
    vertical || horizontal
}

fn document_cursor_icon() -> egui::CursorIcon {
    egui::CursorIcon::Text
}

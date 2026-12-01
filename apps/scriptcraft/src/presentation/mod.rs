//! App-private shared presentation and resource adapters.

pub(crate) mod document_font;
mod document_font_preparation;
pub(crate) mod host_font_catalog;
pub(crate) mod material_font;
mod renderer_font_registration;
// Shared app presentation geometry; Script View modules consume these primitives
// for painting and interaction.
pub(crate) mod auto_scroll;
pub(crate) mod geometry;
pub(crate) mod runtime_icon;
pub(crate) mod span_paint;
pub(crate) mod spelling_wave;
pub(crate) mod wheel_zoom;

use eframe::egui;

pub(crate) fn close_viewport(ctx: &egui::Context, id: egui::ViewportId) {
    ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
}

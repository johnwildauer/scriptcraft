//! App-private shared presentation and resource adapters.

mod bundled_font_startup;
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
pub(crate) mod style;
pub(crate) mod wheel_scroll;
pub(crate) mod wheel_zoom;

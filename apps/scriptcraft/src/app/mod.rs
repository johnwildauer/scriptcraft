//! Application-level composition.

pub(super) mod errors;
pub(super) mod render;
pub(super) mod responsiveness;
pub(super) mod schedule;
pub(crate) mod spelling;
pub(super) mod startup;
pub(super) mod state;
pub(super) mod surface;
pub(super) mod update;
pub(super) mod window;

pub(super) use state::{RootDocumentView, ScriptCraftApp, SurfaceViewState, TitlePageViewState};

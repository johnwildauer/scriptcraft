//! Finite Beat viewport and read-only card presentation.

pub(crate) mod geometry;
mod paint;
mod pointer;
mod scrollbars;
mod text_input;
mod text_paint;
mod text_pointer;
mod viewport;

use crate::app::spelling::SpellingContextTarget;
use eframe::egui;
use scriptcraft_model::StableId;
use scriptcraft_session::editing::{BeatTextField, BeatTextPosition};

pub(crate) use paint::beat_card_colors;
pub(crate) use paint::BeatLayoutCache;
pub(crate) use pointer::BeatInteraction;
pub(crate) use viewport::WHEEL_POINTS_PER_LINE;
const MULTI_CLICK_SECONDS: f64 = 0.5;
const MULTI_CLICK_DISTANCE: f32 = 6.0;

#[derive(Default)]
pub(crate) struct BeatTextState {
    pub(crate) last_press: Option<(f64, egui::Pos2)>,
    pub(crate) press_count: u8,
    pub(crate) field: Option<(StableId, BeatTextField)>,
    pub(crate) drag_anchor: Option<BeatTextPosition>,
    pub(crate) title_offset: f32,
    pub(crate) body_offset: f32,
    pub(crate) preferred_x: Option<f32>,
    pub(crate) ime_active: bool,
    pub(crate) ime_preedit: String,
    pub(crate) suppress_text_commit: Option<String>,
    pub(crate) caret_reset_time: f64,
    pub(crate) viewport_id: Option<egui::Id>,
    pub(crate) spelling_context_target: Option<SpellingContextTarget>,
    pub(crate) spelling_popup_open: bool,
}

impl BeatTextState {
    pub(crate) fn note_press(&mut self, time: f64, pos: egui::Pos2) {
        let repeat = self.last_press.is_some_and(|(last_time, last_pos)| {
            time - last_time <= MULTI_CLICK_SECONDS
                && last_pos.distance(pos) <= MULTI_CLICK_DISTANCE
        });
        self.press_count = if repeat {
            self.press_count.saturating_add(1)
        } else {
            1
        };
        self.last_press = Some((time, pos));
    }

    pub(crate) fn clear_field_view(&mut self) {
        self.title_offset = 0.0;
        self.body_offset = 0.0;
        self.preferred_x = None;
        self.drag_anchor = None;
        self.ime_preedit.clear();
        self.ime_active = false;
        self.suppress_text_commit = None;
        self.spelling_context_target = None;
        self.spelling_popup_open = false;
    }

    pub(crate) fn focused(&self) -> bool {
        self.field.is_some()
    }

    pub(crate) fn blur(&mut self) {
        self.field = None;
        self.clear_field_view();
    }

    pub(crate) fn focus(&mut self, card: StableId, field: BeatTextField, time: f64) {
        if self
            .field
            .as_ref()
            .is_none_or(|(old_card, old_field)| old_card != &card || *old_field != field)
        {
            self.clear_field_view();
        }
        self.field = Some((card, field));
        self.caret_reset_time = time;
    }
}
pub(crate) use viewport::{show, BeatAutoScrollState};

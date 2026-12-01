//! Immediate, document-scoped native Spelling viewport.

use crate::app::{
    spelling::{ProviderCapability, ProviderStatus, ProviderUnavailableReason},
    state::SpellingWindowState,
    ScriptCraftApp,
};
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_model::{
    IgnoredWordIdentity, IgnoredWords, IgnoredWordsAvailability, MAX_IGNORED_WORD_BYTES,
};
use scriptcraft_session::editing::EditingSession;
use std::collections::HashSet;
use std::sync::Arc;

const WINDOW_SIZE: [f32; 2] = [520.0, 430.0];
const MIN_WINDOW_SIZE: [f32; 2] = [420.0, 320.0];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SpellingWindowAction {
    Select(IgnoredWordIdentity),
    Add(String),
    Delete(IgnoredWordIdentity),
    SetEnabled(bool),
    Close,
}

#[derive(Debug, Clone)]
pub(crate) struct TaggedSpellingWindowIntent {
    pub(crate) document_identity: Arc<()>,
    pub(crate) window_instance: Arc<()>,
    pub(crate) mutation_token: u64,
    pub(crate) ignored_words: IgnoredWords,
    pub(crate) action: SpellingWindowAction,
}

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-spelling-window")
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.spelling_window_native_close_pending) {
        send_close(ctx);
        app.appearance_applications
            .clear(theme::AppearanceContext::Spelling);
        return;
    }
    let Some(window) = app.spelling_window.as_ref() else {
        return;
    };
    if !Arc::ptr_eq(
        &window.document_identity,
        app.session.project().layout_identity(),
    ) {
        app.spelling_window_native_close_pending = true;
        app.spelling_window = None;
        app.spelling_window_focus_requested = false;
        ctx.request_repaint();
        return;
    }
    let focus_requested = std::mem::take(&mut app.spelling_window_focus_requested);
    let enabled = app.settings_store.spell_checking_enabled();
    let provider = app.spelling.status().clone();
    let work_pending = app.spelling_work_pending;
    let mutations_available = app.app_command_availability().ignored_words_mutable;
    let Some(window) = app.spelling_window.as_mut() else {
        return;
    };
    let (intent, appearance) = show_window(
        ctx,
        &app.session,
        window,
        enabled,
        &provider,
        work_pending,
        mutations_available,
        focus_requested,
        app.appearance_mode,
        app.appearance_applications
            .get(theme::AppearanceContext::Spelling),
    );
    app.appearance_applications
        .set(theme::AppearanceContext::Spelling, appearance);
    if let Some(intent) = intent {
        app.dispatch_spelling_window_intent(intent, ctx);
    }
}

fn show_window(
    root_ctx: &egui::Context,
    session: &EditingSession,
    window: &mut SpellingWindowState,
    enabled: bool,
    provider: &ProviderStatus,
    work_pending: bool,
    mutations_available: bool,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> (Option<TaggedSpellingWindowIntent>, theme::AppliedAppearance) {
    let mut result = None;
    let mut resulting_appearance = applied_appearance;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate
            || !Arc::ptr_eq(&window.document_identity, session.project().layout_identity())
        {
            return;
        }
        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested && child_ctx.input(|input| input.viewport().focused) != Some(true) {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        let ime_events = child_ctx.input(|input| {
            (
                input.viewport().close_requested(),
                input.key_pressed(egui::Key::Escape),
                input.events.iter().filter_map(|event| match event {
                    egui::Event::Ime(event) => Some(event.clone()),
                    _ => None,
                }).collect::<Vec<_>>(),
            )
        });
        let mut close = ime_events.0 || ime_events.1;
        let ime_event_this_frame = !ime_events.2.is_empty();
        for event in ime_events.2 {
            match event {
                egui::ImeEvent::Preedit(text) => window.ime_preedit_active = !text.is_empty(),
                egui::ImeEvent::Commit(_) | egui::ImeEvent::Disabled => window.ime_preedit_active = false,
                egui::ImeEvent::Enabled => {}
            }
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, appearance, _) = theme::configure_appearance(&child_ctx, appearance_mode, applied_appearance);
        resulting_appearance = appearance;
        let mut requested_action = None;
        let mut proposed_entry = window.entry.clone();
        let mut entry_entered = false;
        let ignored = session.project().ignored_words();
        let rows = logical_rows(ignored);
        egui::CentralPanel::default().show_inside(viewport_ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("spelling-window-content")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(10.0);
                    ui.heading("Ignored words — this document");
                    ui.add_space(5.0);
                    ui.label(provider_status(enabled, provider, work_pending));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Ignored words");
                        if ignored.availability() == IgnoredWordsAvailability::Unavailable {
                            ui.colored_label(ui.visuals().error_fg_color, "The imported list cannot be edited safely.");
                        }
                    });

                    // Keep a conservative share of the viewport for the following controls.
                    // The outer scroll area remains the fallback when wrapping or long feedback
                    // makes that reservation insufficient at a constrained size.
                    let spacing = ui.spacing();
                    let controls_reserve = 5.0 * spacing.interact_size.y
                        + 7.0 * spacing.item_spacing.y
                        + 2.0 * spacing.button_padding.y
                        + 16.0;
                    let min_list_height = 2.0 * spacing.interact_size.y;
                    let list_max_height = (ui.available_height() - controls_reserve).max(min_list_height);
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("spelling-ignored-word-list")
                            .max_height(list_max_height)
                            .auto_shrink([false, false]).show(ui, |ui| {
                                if rows.is_empty() {
                                    ui.weak(if ignored.availability() == IgnoredWordsAvailability::Unavailable {
                                        "No supported list is available. Existing source is preserved."
                                    } else { "No ignored words in this document." });
                                }
                                for (identity, authored) in &rows {
                                    let selected = window.selected_identity.as_ref() == Some(identity);
                                    let response = ui.add_sized(
                                        [ui.available_width(), 22.0],
                                        egui::Button::new(authored).selected(selected),
                                    );
                                    if response.clicked() {
                                        requested_action = Some(SpellingWindowAction::Select(identity.clone()));
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        let selected_exists = window.selected_identity.as_ref().is_some_and(|selected| {
                            rows.iter().any(|(identity, _)| identity == selected)
                        });
                        if ui.add_enabled(mutations_available && selected_exists, egui::Button::new("Delete")).clicked() {
                            if let Some(identity) = window.selected_identity.clone() {
                                requested_action = Some(SpellingWindowAction::Delete(identity));
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let add_button_width = ui.spacing().interact_size.x.max(42.0);
                        let entry_width = (ui.available_width() - add_button_width - ui.spacing().item_spacing.x)
                            .max(ui.spacing().interact_size.x);
                        let field = ui.add_enabled(
                            mutations_available,
                            egui::TextEdit::singleline(&mut proposed_entry)
                                .desired_width(entry_width)
                                .hint_text("Add an ignored word")
                                .char_limit(MAX_IGNORED_WORD_BYTES),
                        );
                        entry_entered = field.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if ui.add_enabled(mutations_available, egui::Button::new("Add")).clicked() {
                            requested_action = Some(SpellingWindowAction::Add(proposed_entry.clone()));
                        }
                    });
                    let mut checked = enabled;
                    if ui.checkbox(&mut checked, "Enable spell checking — all documents").changed() {
                        requested_action = Some(SpellingWindowAction::SetEnabled(checked));
                    }
                    if let Some(message) = window.message {
                        ui.colored_label(ui.visuals().error_fg_color, message);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Close").clicked() { close = true; }
                    });
            });
        });
        if proposed_entry.len() > MAX_IGNORED_WORD_BYTES {
            let mut max_boundary = MAX_IGNORED_WORD_BYTES;
            while !proposed_entry.is_char_boundary(max_boundary) {
                max_boundary = max_boundary.saturating_sub(1);
            }
            proposed_entry.truncate(max_boundary);
            window.message = Some("Entry is limited to 1,024 UTF-8 bytes.");
        }
        window.entry = proposed_entry;
        if close {
            requested_action = Some(SpellingWindowAction::Close);
        } else if entry_entered && !window.ime_preedit_active && !ime_event_this_frame && requested_action.is_none() {
            requested_action = Some(SpellingWindowAction::Add(window.entry.clone()));
        }
        if let Some(action) = requested_action {
            result = Some(TaggedSpellingWindowIntent {
                document_identity: Arc::clone(&window.document_identity),
                window_instance: Arc::clone(&window.window_instance),
                mutation_token: session.mutation_token(),
                ignored_words: (*ignored).clone(),
                action,
            });
        }
    });
    (result, resulting_appearance)
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Spelling")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

fn logical_rows(words: &IgnoredWords) -> Vec<(IgnoredWordIdentity, String)> {
    let mut seen = HashSet::new();
    words
        .words()
        .iter()
        .filter_map(|word| {
            let identity = IgnoredWordIdentity::from_word(word).ok()?;
            seen.insert(identity.clone())
                .then(|| (identity, word.clone()))
        })
        .collect()
}

fn provider_status(enabled: bool, status: &ProviderStatus, work_pending: bool) -> String {
    let languages = status
        .effective_languages
        .iter()
        .map(|language| language.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let base = match (&status.capability, enabled) {
        (ProviderCapability::Available, false) => {
            format!("Spell checking is disabled. Effective languages: {languages}")
        }
        (ProviderCapability::Available, true) => {
            format!("Spell checking is enabled. Effective languages: {languages}")
        }
        (ProviderCapability::Unavailable(reason), false) => format!(
            "Spell checking is disabled. Provider unavailable: {}",
            unavailable_reason(*reason)
        ),
        (ProviderCapability::Unavailable(reason), true) => format!(
            "Spell checking is enabled, but unavailable: {}",
            unavailable_reason(*reason)
        ),
    };
    if enabled && work_pending {
        format!("{base}. Spelling checks are pending.")
    } else {
        base
    }
}

fn unavailable_reason(reason: ProviderUnavailableReason) -> &'static str {
    match reason {
        ProviderUnavailableReason::UnsupportedPlatform => "no provider on this platform",
        ProviderUnavailableReason::NoPreferredInstalledLanguage => {
            "no preferred installed spelling language"
        }
        ProviderUnavailableReason::ProviderFailure => "the native provider is unavailable",
        ProviderUnavailableReason::WatchdogExpired => "the native provider did not respond",
    }
}

//! Focused editable viewport for the document's dialogue-break settings.

use crate::app::{state::DialogueContinuationSettingsDraft, ScriptCraftApp};
use crate::chrome::kit::{self, ButtonKind, TextKind};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::commands::CommandInvocation;
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, DialogueContinuationSettingsValue};
use scriptcraft_model::{DialogueContinuationSourceSupport, DialogueMarkerValueStatus};
use scriptcraft_session::editing::EditingSession;
use std::sync::Arc;

const WINDOW_SIZE: [f32; 2] = [560.0, 420.0];
const MIN_WINDOW_SIZE: [f32; 2] = [440.0, 340.0];
const MAX_WINDOW_SIZE: [f32; 2] = [760.0, 600.0];

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-dialogue-continuation-settings")
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Mores and Continueds")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_max_inner_size(MAX_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsWindowIntent {
    Submit,
    Cancel,
}

pub(crate) fn show_window(
    root_ctx: &egui::Context,
    session: &EditingSession,
    draft: &mut DialogueContinuationSettingsDraft,
    t: &Tokens,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<SettingsWindowIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            outcome = Some(Err(()));
            return;
        }

        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested && child_ctx.input(|input| input.viewport().focused) != Some(true) {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if child_ctx.input(|input| input.viewport().close_requested())
            || child_ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
            outcome = Some(Ok((Some(SettingsWindowIntent::Cancel), applied_appearance)));
            return;
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, applied, _) = theme::configure_appearance(
            &child_ctx,
            appearance_mode,
            applied_appearance,
        );

        let settings = session.project().dialogue_continuation();
        let supported = settings.source_support() == DialogueContinuationSourceSupport::Supported;
        let identity_matches = Arc::ptr_eq(
            &draft.document_identity,
            session.project().layout_identity(),
        );
        if !identity_matches {
            draft.error = Some("The active document changed; these settings cannot be applied to it.".to_owned());
        }

        let mut changed = false;
        let mut cancel_clicked = false;
        let mut submit_clicked = false;
        egui::CentralPanel::default().frame(kit::dialog_frame(t)).show(viewport_ui, |ui| {
            kit::text(ui, t, TextKind::Title, "Mores and Continueds");
            kit::text(ui, t, TextKind::Note, "Marker fields are complete literal strings, including any authored parentheses.");
            kit::text(ui, t, TextKind::Note, "The top row combines Bottom of page, then Top of next page, with one space between them.");
            ui.add_space(t.space.md);

            if !supported {
                kit::text(
                    ui,
                    t,
                    TextKind::Danger,
                    "The winning FDX settings representation is unsupported; these values are read-only.",
                );
                ui.add_space(t.space.xs);
            }
            ui.add_enabled_ui(supported && identity_matches, |ui| {
                ui.horizontal(|ui| {
                    kit::checkbox(ui, t, "Bottom of page", &mut draft.bottom_of_page);
                    kit::text(ui, t, TextKind::Body, "Literal marker");
                });
                let bottom_response = kit::text_field(
                    ui,
                    t,
                    "Bottom of page marker",
                    &mut draft.dialogue_bottom,
                    "(MORE)",
                    ui.available_width() - 2.0 * t.space.md,
                );
                changed |= bottom_response.changed();
                draft.dialogue_bottom_touched |= bottom_response.changed();
                if settings.dialogue_bottom_status() == DialogueMarkerValueStatus::Unavailable {
                    kit::text(ui, t, TextKind::Note, "Imported bottom marker is unavailable; its effective value is empty.");
                }

                ui.add_space(t.space.sm);
                ui.horizontal(|ui| {
                    kit::checkbox(ui, t, "Top of next page", &mut draft.top_of_next);
                    kit::text(ui, t, TextKind::Body, "Literal marker");
                });
                let top_response = kit::text_field(
                    ui,
                    t,
                    "Top of next page marker",
                    &mut draft.dialogue_top,
                    "(CONT'D)",
                    ui.available_width() - 2.0 * t.space.md,
                );
                changed |= top_response.changed();
                draft.dialogue_top_touched |= top_response.changed();
                if settings.dialogue_top_status() == DialogueMarkerValueStatus::Unavailable {
                    kit::text(ui, t, TextKind::Note, "Imported top marker is unavailable; its effective value is empty.");
                }

                ui.add_space(t.space.md);
                changed |= kit::checkbox(
                    ui,
                    t,
                    "Automatic Character continueds",
                    &mut draft.automatic_character_continueds,
                )
                .changed();
            });

            if changed {
                draft.error = None;
                refresh_validated_value(draft);
            }

            let bottom_valid = DialogueContinuationSettingsValue::new(
                draft.automatic_character_continueds,
                draft.bottom_of_page,
                draft.top_of_next,
                draft.dialogue_bottom.clone(),
                draft.updated.dialogue_top().to_owned(),
            ).is_ok();
            let top_valid = DialogueContinuationSettingsValue::new(
                draft.automatic_character_continueds,
                draft.bottom_of_page,
                draft.top_of_next,
                draft.updated.dialogue_bottom().to_owned(),
                draft.dialogue_top.clone(),
            ).is_ok();
            let bottom_source_preserved = settings.dialogue_bottom_status()
                != DialogueMarkerValueStatus::Unavailable || draft.dialogue_bottom_touched;
            let top_source_preserved = settings.dialogue_top_status()
                != DialogueMarkerValueStatus::Unavailable || draft.dialogue_top_touched;
            if supported && identity_matches && !bottom_valid {
                kit::text(
                    ui,
                    t,
                    TextKind::Danger,
                    "Bottom marker must be valid single-line XML text of at most 128 UTF-8 bytes.",
                );
            }
            if supported && identity_matches && !top_valid {
                kit::text(
                    ui,
                    t,
                    TextKind::Danger,
                    "Top marker must be valid single-line XML text of at most 128 UTF-8 bytes.",
                );
            }
            if supported && identity_matches && (!bottom_source_preserved || !top_source_preserved) {
                kit::text(
                    ui,
                    t,
                    TextKind::Warning,
                    "An unavailable imported marker must be explicitly replaced before other settings can be applied.",
                );
            }
            if let Some(error) = draft.error.as_deref() {
                kit::text(ui, t, TextKind::Danger, error);
            }

            ui.add_space(t.space.md);
            kit::footer(ui, t, |footer| {
                submit_clicked = footer
                    .add_enabled_ui(supported && identity_matches, |ui| {
                        kit::button(ui, t, ButtonKind::Primary, None, "OK")
                    })
                    .inner
                    .clicked();
                cancel_clicked = kit::button(footer, t, ButtonKind::Secondary, None, "Cancel").clicked();
            });
        });
        let intent = if cancel_clicked {
            Some(SettingsWindowIntent::Cancel)
        } else if submit_clicked {
            let bottom_source_preserved = settings.dialogue_bottom_status()
                != DialogueMarkerValueStatus::Unavailable || draft.dialogue_bottom_touched;
            let top_source_preserved = settings.dialogue_top_status()
                != DialogueMarkerValueStatus::Unavailable || draft.dialogue_top_touched;
            if !refresh_validated_value(draft) {
                draft.error = Some(
                    "Marker text must be valid single-line XML text and within the 128-byte limit."
                        .to_owned(),
                );
                None
            } else if draft.updated != draft.expected
                && (!bottom_source_preserved || !top_source_preserved)
            {
                draft.error = Some(
                    "Replace each unavailable imported marker before applying other settings."
                        .to_owned(),
                );
                None
            } else {
                Some(SettingsWindowIntent::Submit)
            }
        } else {
            None
        };
        outcome = Some(Ok((intent, applied)));
    });
    outcome.unwrap_or(Ok((None, applied_appearance)))
}

fn refresh_validated_value(draft: &mut DialogueContinuationSettingsDraft) -> bool {
    match DialogueContinuationSettingsValue::new(
        draft.automatic_character_continueds,
        draft.bottom_of_page,
        draft.top_of_next,
        draft.dialogue_bottom.clone(),
        draft.dialogue_top.clone(),
    ) {
        Ok(value) => {
            draft.updated = value;
            draft.error = None;
            true
        }
        Err(_) => false,
    }
}

/// Services deferred child close and composes the transient settings viewport.
pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.dialogue_continuation_native_close_pending) {
        send_close(ctx);
        app.appearance_applications
            .clear(theme::AppearanceContext::DialogueContinuation);
    }
    if !app.dialogue_continuation_window_open {
        return;
    }

    let t = app.tokens.clone();
    let Some(draft) = app.dialogue_continuation_draft.as_mut() else {
        app.close_dialogue_continuation_settings(ctx);
        return;
    };
    let focus_requested = std::mem::take(&mut app.dialogue_continuation_focus_requested);
    match show_window(
        ctx,
        &app.session,
        draft,
        &t,
        focus_requested,
        app.appearance_mode,
        app.appearance_applications
            .get(theme::AppearanceContext::DialogueContinuation),
    ) {
        Ok((intent, applied)) => {
            app.appearance_applications
                .set(theme::AppearanceContext::DialogueContinuation, applied);
            match intent {
                Some(SettingsWindowIntent::Submit) => {
                    if let Some(command) = app.dialogue_continuation_draft_command() {
                        app.dispatch_command(
                            CommandInvocation::new(command, CommandOrigin::InternalFollowUp),
                            ctx,
                        );
                    } else if let Some(draft) = app.dialogue_continuation_draft.as_mut() {
                        draft.error =
                            Some("The settings draft is stale and was not applied.".to_owned());
                    }
                }
                Some(SettingsWindowIntent::Cancel) => dispatch_close(app, ctx),
                None => {}
            }
        }
        Err(()) => {
            app.show_error("MORES_CONTINUEDS_VIEWPORT_UNSUPPORTED: settings window unavailable");
            dispatch_close(app, ctx);
        }
    }
}

fn dispatch_close(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    app.dispatch_command(
        CommandInvocation::new(
            Command::DocumentMoresContinuedsClose,
            CommandOrigin::InternalFollowUp,
        ),
        ctx,
    );
}

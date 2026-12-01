use crate::app::state::DialogueContinuationSettingsDraft;
use crate::app::ScriptCraftApp;
use crate::views::script::RevealIntent;
use eframe::egui;
use scriptcraft_commands::{
    Command, CommandOutcome, CommandRejection, DialogueContinuationSettingsSetValue,
};
use std::sync::Arc;

use super::{DesktopCommandOutcome, DesktopUnavailableReason};

impl ScriptCraftApp {
    pub(super) fn dispatch_dialogue_continuation_command(
        &mut self,
        command: Command,
        ctx: &egui::Context,
    ) -> DesktopCommandOutcome {
        match command {
            Command::DocumentMoresContinuedsOpen => {
                let current = scriptcraft_commands::DialogueContinuationSettingsValue::from_core(
                    self.session.project().dialogue_continuation(),
                );
                self.dialogue_continuation_return_surface = self.active_editor_surface();
                self.dialogue_continuation_draft = Some(DialogueContinuationSettingsDraft {
                    document_identity: Arc::clone(self.session.project().layout_identity()),
                    expected: current.clone(),
                    updated: current.clone(),
                    automatic_character_continueds: current.automatic_character_continueds(),
                    bottom_of_page: current.bottom_of_page(),
                    top_of_next: current.top_of_next(),
                    dialogue_bottom: current.dialogue_bottom().to_owned(),
                    dialogue_top: current.dialogue_top().to_owned(),
                    dialogue_bottom_touched: false,
                    dialogue_top_touched: false,
                    error: None,
                });
                self.dialogue_continuation_window_open = true;
                self.dialogue_continuation_focus_requested = true;
                self.dialogue_continuation_native_close_pending = false;
                self.smart_type_popup_state.reset();
                self.smart_type_popup_document_identity = None;
                self.command_projection_cache = None;
                ctx.request_repaint();
                DesktopCommandOutcome::EffectDispatched
            }
            Command::DocumentMoresContinuedsClose => {
                self.close_dialogue_continuation_settings(ctx);
                DesktopCommandOutcome::EffectDispatched
            }
            Command::DocumentDialogueBreaksSet { request } => {
                if !self
                    .dialogue_continuation_draft
                    .as_ref()
                    .is_some_and(|draft| {
                        Arc::ptr_eq(
                            &draft.document_identity,
                            self.session.project().layout_identity(),
                        ) && draft.expected == *request.expected()
                            && draft.updated == *request.updated()
                    })
                    || !request.validate_for_project(self.session.project())
                {
                    if let Some(draft) = self.dialogue_continuation_draft.as_mut() {
                        draft.error = Some(
                            "The active document or settings changed; this draft was not applied."
                                .to_owned(),
                        );
                    }
                    return DesktopCommandOutcome::Unavailable(DesktopUnavailableReason::Selection);
                }
                let outcome = self.execute_editor(
                    &Command::DocumentDialogueBreaksSet { request },
                    RevealIntent::None,
                    ctx,
                );
                match outcome {
                    outcome @ DesktopCommandOutcome::Editor(
                        CommandOutcome::Changed | CommandOutcome::NoOp,
                    ) => {
                        self.close_dialogue_continuation_settings(ctx);
                        outcome
                    }
                    DesktopCommandOutcome::Editor(CommandOutcome::Failed(error)) => {
                        if let Some(draft) = self.dialogue_continuation_draft.as_mut() {
                            draft.error = Some(match error {
                                scriptcraft_session::editing::EditError::DialogueContinuationSettingsRejected =>
                                    "The document settings could not be applied; the draft is unchanged.".to_owned(),
                                _ => "The settings transaction failed; the draft is unchanged.".to_owned(),
                            });
                        }
                        DesktopCommandOutcome::Unavailable(DesktopUnavailableReason::Selection)
                    }
                    _ => outcome,
                }
            }
            other => {
                DesktopCommandOutcome::Rejected(CommandRejection::UnsupportedCommand(other.id()))
            }
        }
    }

    pub(crate) fn close_dialogue_continuation_settings(&mut self, ctx: &egui::Context) {
        self.dialogue_continuation_window_open = false;
        self.dialogue_continuation_focus_requested = false;
        self.dialogue_continuation_native_close_pending = false;
        self.dialogue_continuation_draft = None;
        crate::widgets::dialogue_continuation_settings::send_close(ctx);
        self.appearance_applications
            .clear(crate::chrome::theme::AppearanceContext::DialogueContinuation);
        self.element_windows
            .schedule_root_focus_return(Some(self.dialogue_continuation_return_surface));
        self.command_projection_cache = None;
        ctx.request_repaint();
    }

    pub(crate) fn dialogue_continuation_draft_command(&self) -> Option<Command> {
        let draft = self.dialogue_continuation_draft.as_ref()?;
        if !Arc::ptr_eq(
            &draft.document_identity,
            self.session.project().layout_identity(),
        ) {
            return None;
        }
        Some(Command::DocumentDialogueBreaksSet {
            request: DialogueContinuationSettingsSetValue::new(
                draft.expected.clone(),
                draft.updated.clone(),
            ),
        })
    }
}

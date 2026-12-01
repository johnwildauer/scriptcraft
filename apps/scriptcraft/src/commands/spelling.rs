use crate::app::{spelling::ProviderRefreshReason, state::SpellingWindowState, ScriptCraftApp};
use crate::chrome::theme;
use crate::commands::{CommandInvocation, DesktopCommandOutcome};
use crate::widgets::spelling_window::{SpellingWindowAction, TaggedSpellingWindowIntent};
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, CommandOutcome, IgnoredWordValue};
use scriptcraft_model::{IgnoredWordIdentity, IgnoredWordsAvailability};
use std::sync::Arc;

impl ScriptCraftApp {
    pub(super) fn dispatch_spelling_command(
        &mut self,
        command: Command,
        ctx: &egui::Context,
    ) -> DesktopCommandOutcome {
        match command {
            Command::DocumentSpellingOpen => {
                if let Some(window) = self.spelling_window.as_ref() {
                    if Arc::ptr_eq(
                        &window.document_identity,
                        self.session.project().layout_identity(),
                    ) {
                        self.spelling_window_focus_requested = true;
                        self.spelling
                            .refresh(ProviderRefreshReason::SpellingWindowOpened);
                        ctx.request_repaint();
                        return DesktopCommandOutcome::EffectDispatched;
                    }
                    self.spelling_window_native_close_pending = true;
                    self.spelling_window = None;
                }
                self.spelling.finalize_active_owner();
                self.smart_type_popup_state.reset();
                self.dismiss_smart_type_popup();
                let return_surface = self.active_editor_surface();
                self.spelling_window = Some(SpellingWindowState {
                    document_identity: Arc::clone(self.session.project().layout_identity()),
                    window_instance: Arc::new(()),
                    return_surface,
                    entry: String::new(),
                    selected_identity: None,
                    message: None,
                    ime_preedit_active: false,
                });
                self.spelling_window_focus_requested = true;
                self.spelling
                    .refresh(ProviderRefreshReason::SpellingWindowOpened);
                self.view.surface_focused = false;
                self.title_view.view.surface_focused = false;
                self.set_active_body_group(None);
                self.view.drag_anchor = None;
                self.title_view.view.drag_anchor = None;
                self.view.reveal_intent = crate::views::script::RevealIntent::None;
                self.title_view.view.reveal_intent = crate::views::script::RevealIntent::None;
                ctx.memory_mut(|memory| {
                    if let Some(editor_id) = self.editor_surface_id {
                        memory.surrender_focus(editor_id);
                    }
                    if let Some(editor_id) = self.title_editor_surface_id {
                        memory.surrender_focus(editor_id);
                    }
                });
                self.command_projection_cache = None;
                ctx.request_repaint();
                DesktopCommandOutcome::EffectDispatched
            }
            other => DesktopCommandOutcome::Rejected(
                scriptcraft_commands::CommandRejection::UnsupportedCommand(other.id()),
            ),
        }
    }

    pub(crate) fn dispatch_spelling_window_intent(
        &mut self,
        tagged: TaggedSpellingWindowIntent,
        ctx: &egui::Context,
    ) {
        let is_current = self.spelling_window.as_ref().is_some_and(|window| {
            Arc::ptr_eq(&tagged.document_identity, &window.document_identity)
                && Arc::ptr_eq(&tagged.window_instance, &window.window_instance)
                && Arc::ptr_eq(
                    &window.document_identity,
                    self.session.project().layout_identity(),
                )
        });
        if !is_current {
            return;
        }

        if matches!(&tagged.action, SpellingWindowAction::Close) {
            self.close_spelling_window_for_owner(
                &tagged.document_identity,
                &tagged.window_instance,
                ctx,
            );
            return;
        }

        match tagged.action.clone() {
            SpellingWindowAction::Select(identity) => {
                if let Some(window) = self.spelling_window.as_mut() {
                    if identity_is_present(self.session.project().ignored_words(), &identity) {
                        window.selected_identity = Some(identity);
                        window.message = None;
                    }
                }
            }
            SpellingWindowAction::Add(input) => {
                if !self.spelling_window_mutation_is_current(&tagged, ctx) {
                    return;
                }
                if !self.app_command_availability().ignored_words_mutable {
                    self.set_spelling_window_message(
                        "This document's ignored-word list is unavailable for safe editing.",
                    );
                    return;
                }
                let value = match IgnoredWordValue::new(input) {
                    Ok(value) => value,
                    Err(_) => {
                        self.set_spelling_window_message(
                            "Enter one valid spelling token (maximum 1,024 UTF-8 bytes).",
                        );
                        return;
                    }
                };
                let identity = IgnoredWordIdentity::from_word(value.as_str()).ok();
                let existed = identity.as_ref().is_some_and(|identity| {
                    identity_is_present(self.session.project().ignored_words(), identity)
                });
                let result = self.dispatch_command(
                    CommandInvocation::new(
                        Command::DocumentIgnoredWordAdd { word: value },
                        CommandOrigin::InternalFollowUp,
                    ),
                    ctx,
                );
                match result.outcome {
                    DesktopCommandOutcome::Editor(CommandOutcome::Changed) => {
                        if let Some(window) = self.spelling_window.as_mut() {
                            window.entry.clear();
                            window.selected_identity = identity;
                            window.message = None;
                        }
                    }
                    DesktopCommandOutcome::Editor(CommandOutcome::NoOp) if existed => {
                        if let Some(window) = self.spelling_window.as_mut() {
                            window.message = Some("That word is already ignored in this document.");
                        }
                    }
                    DesktopCommandOutcome::Editor(CommandOutcome::NoOp) => {
                        self.set_spelling_window_message("No list change was made.");
                    }
                    DesktopCommandOutcome::Unavailable(_) => self.set_spelling_window_message(
                        "The document or list changed; retry this action.",
                    ),
                    DesktopCommandOutcome::Editor(CommandOutcome::Failed(
                        scriptcraft_session::editing::EditError::IgnoredWordsRejected,
                    )) => {
                        self.set_spelling_window_message("The document source or ignored-word list changed or is unsupported; no change was applied.");
                    }
                    _ => self.set_spelling_window_message(
                        "The ignored-word change was rejected; the document was not modified.",
                    ),
                }
            }
            SpellingWindowAction::Delete(identity) => {
                if !self.spelling_window_mutation_is_current(&tagged, ctx) {
                    return;
                }
                if !self.app_command_availability().ignored_words_mutable {
                    self.set_spelling_window_message(
                        "This document's ignored-word list is unavailable for safe editing.",
                    );
                    return;
                }
                let authored = self
                    .session
                    .project()
                    .ignored_words()
                    .words()
                    .iter()
                    .find(|word| {
                        IgnoredWordIdentity::from_word(word).ok().as_ref() == Some(&identity)
                    })
                    .cloned();
                let Some(authored) = authored else {
                    self.set_spelling_window_message(
                        "The selected word is no longer in this document's list.",
                    );
                    return;
                };
                let value = match IgnoredWordValue::new(authored) {
                    Ok(value) => value,
                    Err(_) => {
                        self.set_spelling_window_message(
                            "The selected source entry cannot be represented safely.",
                        );
                        return;
                    }
                };
                let result = self.dispatch_command(
                    CommandInvocation::new(
                        Command::DocumentIgnoredWordDelete { word: value },
                        CommandOrigin::InternalFollowUp,
                    ),
                    ctx,
                );
                match result.outcome {
                    DesktopCommandOutcome::Editor(
                        CommandOutcome::Changed | CommandOutcome::NoOp,
                    ) => {
                        if let Some(window) = self.spelling_window.as_mut() {
                            window.selected_identity = None;
                            window.message = None;
                        }
                    }
                    DesktopCommandOutcome::Unavailable(_) => self.set_spelling_window_message(
                        "The document or list changed; retry this action.",
                    ),
                    DesktopCommandOutcome::Editor(CommandOutcome::Failed(
                        scriptcraft_session::editing::EditError::IgnoredWordsRejected,
                    )) => {
                        self.set_spelling_window_message("The document source or ignored-word list changed or is unsupported; no change was applied.");
                    }
                    _ => self.set_spelling_window_message(
                        "The ignored-word change was rejected; the document was not modified.",
                    ),
                }
            }
            SpellingWindowAction::SetEnabled(enabled) => {
                let _ = self.dispatch_command(
                    CommandInvocation::new(
                        Command::SpellCheckingEnabledSet { enabled },
                        CommandOrigin::InternalFollowUp,
                    ),
                    ctx,
                );
            }
            SpellingWindowAction::Close => {}
        }
        ctx.request_repaint();
    }

    fn spelling_window_mutation_is_current(
        &mut self,
        tagged: &TaggedSpellingWindowIntent,
        ctx: &egui::Context,
    ) -> bool {
        if self.session.mutation_token() == tagged.mutation_token
            && self.session.project().ignored_words() == &tagged.ignored_words
        {
            return true;
        }
        self.set_spelling_window_message(
            "The document changed while this window was open; review the current list and retry.",
        );
        ctx.request_repaint();
        false
    }

    fn set_spelling_window_message(&mut self, message: &'static str) {
        if let Some(window) = self.spelling_window.as_mut() {
            window.message = Some(message);
        }
    }

    fn close_spelling_window_for_owner(
        &mut self,
        document_identity: &Arc<()>,
        window_instance: &Arc<()>,
        ctx: &egui::Context,
    ) {
        let matches = self.spelling_window.as_ref().is_some_and(|window| {
            Arc::ptr_eq(document_identity, &window.document_identity)
                && Arc::ptr_eq(window_instance, &window.window_instance)
        });
        if !matches {
            return;
        }
        let return_surface = self
            .spelling_window
            .as_ref()
            .map(|window| window.return_surface);
        self.spelling_window = None;
        self.spelling_window_focus_requested = false;
        crate::widgets::spelling_window::send_close(ctx);
        self.appearance_applications
            .clear(theme::AppearanceContext::Spelling);
        self.command_projection_cache = None;
        if !self.smart_type_lists_open && !self.dialogue_continuation_window_open {
            self.element_windows
                .schedule_root_focus_return(return_surface);
        }
        ctx.request_repaint();
    }
}

fn identity_is_present(
    words: &scriptcraft_model::IgnoredWords,
    identity: &IgnoredWordIdentity,
) -> bool {
    words.availability() == IgnoredWordsAvailability::Available
        && words
            .words()
            .iter()
            .any(|word| IgnoredWordIdentity::from_word(word).ok().as_ref() == Some(identity))
}

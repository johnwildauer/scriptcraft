use crate::app::state::{
    SmartTypeListsDraft, SmartTypeListsError, SmartTypeListsFocus, SmartTypeListsTab,
};
use crate::app::ScriptCraftApp;
use crate::chrome::theme;
use crate::settings::SmartTypePreferences;
use crate::views::script::RevealIntent;
use crate::widgets::smart_type_lists::{ListsWindowAction, TaggedListsWindowIntent};
use eframe::egui;
use scriptcraft_commands::{Command, CommandId, CommandOutcome};
use scriptcraft_model::{
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings,
    SmartTypeSuppressionAvailability,
};
use scriptcraft_session::editing::{
    alphabetize_smart_type_category, delete_smart_type_entry, new_smart_type_entry,
    SmartTypeListActionError, SmartTypeSettingsRequest,
};
use std::sync::Arc;

use super::{DesktopCommandOutcome, DesktopUnavailableReason};

impl ScriptCraftApp {
    pub(super) fn dispatch_smart_type_command(
        &mut self,
        command: Command,
        ctx: &egui::Context,
    ) -> DesktopCommandOutcome {
        match command {
            Command::DocumentSmartTypeOpen => {
                if self.smart_type_lists_open {
                    self.smart_type_lists_focus_requested = true;
                    ctx.request_repaint();
                    return DesktopCommandOutcome::EffectDispatched;
                }
                self.smart_type_lists_return_surface = self.active_editor_surface();
                self.set_smart_type_learning_pause(true, std::time::Instant::now());
                let baseline = self.session.smart_type_settings_baseline();
                let expected_options = self.settings_store.smart_type_preferences();
                let document_identity = Arc::clone(self.session.project().layout_identity());
                let updated_settings = baseline.settings().clone();
                self.smart_type_lists_draft = Some(SmartTypeListsDraft {
                    document_identity,
                    window_instance: Arc::new(()),
                    baseline,
                    expected_options,
                    updated_options: expected_options,
                    updated_settings,
                    tab: SmartTypeListsTab::Lists,
                    category: SmartTypeCategory::Characters,
                    selected_identity: None,
                    entry: String::new(),
                    focus: SmartTypeListsFocus::Entry,
                    focus_request: Some(SmartTypeListsFocus::Entry),
                    ime_active: false,
                    ime_preedit_active: false,
                    error: None,
                    report: None,
                });
                self.smart_type_lists_open = true;
                self.smart_type_lists_focus_requested = true;
                self.smart_type_popup_state.reset();
                self.dismiss_smart_type_popup();
                self.view.surface_focused = false;
                self.title_view.view.surface_focused = false;
                self.set_active_body_group(None);
                self.view.drag_anchor = None;
                self.title_view.view.drag_anchor = None;
                self.view.reveal_intent = RevealIntent::None;
                self.title_view.view.reveal_intent = RevealIntent::None;
                ctx.memory_mut(|memory| {
                    if let Some(editor_id) = self.editor_surface_id {
                        memory.surrender_focus(editor_id);
                    }
                    if let Some(editor_id) = self.title_editor_surface_id {
                        memory.surrender_focus(editor_id);
                    }
                });
                ctx.request_repaint();
                DesktopCommandOutcome::EffectDispatched
            }
            Command::DocumentSmartTypeClose => {
                self.close_smart_type_lists(ctx);
                DesktopCommandOutcome::EffectDispatched
            }
            command @ Command::EditorSmartTypeAccept { .. } => {
                let category = match &command {
                    Command::EditorSmartTypeAccept { request } => request.category().as_core(),
                    _ => {
                        return DesktopCommandOutcome::Rejected(
                            scriptcraft_commands::CommandRejection::UnsupportedCommand(
                                command.id(),
                            ),
                        )
                    }
                };
                if !self
                    .session
                    .smart_type_runtime_policy()
                    .allows_matching(category)
                {
                    self.dismiss_smart_type_popup();
                    ctx.request_repaint();
                    return DesktopCommandOutcome::Unavailable(DesktopUnavailableReason::Selection);
                }
                let pending_submission_valid = match &command {
                    Command::EditorSmartTypeAccept { request } => {
                        self.take_smart_type_popup_submission(request, ctx)
                    }
                    _ => false,
                };
                let identity_matches = self
                    .smart_type_popup_document_identity
                    .as_ref()
                    .is_some_and(|identity| {
                        std::sync::Arc::ptr_eq(identity, self.session.project().layout_identity())
                    });
                let context_available = self.root_document_view
                    == crate::app::RootDocumentView::Script
                    && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
                    && self.view.surface_focused
                    && !self.title_view_state_swapped
                    && !self.title_view.view.surface_focused
                    && !self.element_windows.owns_input()
                    && !self.script_note_workspace.focused
                    && !self.beat_text.focused()
                    && !self.view.ime_active
                    && self.view.ime_preedit.is_empty()
                    && !self.smart_type_lists_open
                    && !self.dialogue_continuation_window_open
                    && !self.native_output_modal_active
                    && !self.replacement_open_pending()
                    && !(self.menu_policy.in_window_shortcuts_owned()
                        && crate::chrome::menu::in_window_menu_popup_open(ctx))
                    && !self.app_command_availability().modal_blocked;
                if !pending_submission_valid || !identity_matches || !context_available {
                    self.dismiss_smart_type_popup();
                    ctx.request_repaint();
                    return DesktopCommandOutcome::Unavailable(DesktopUnavailableReason::Selection);
                }

                // The Session semantic operation revalidates owner, caret,
                // expected source, generation, range and current membership in
                // one publication. Never set selection separately here.
                let outcome = self.execute_editor(&command, RevealIntent::None, ctx);
                self.dismiss_smart_type_popup();
                match outcome {
                    DesktopCommandOutcome::Editor(CommandOutcome::Failed(
                        scriptcraft_session::editing::EditError::SmartTypeCompletionRejected,
                    )) => DesktopCommandOutcome::Unavailable(DesktopUnavailableReason::Selection),
                    other => other,
                }
            }
            other => DesktopCommandOutcome::Rejected(
                scriptcraft_commands::CommandRejection::UnsupportedCommand(other.id()),
            ),
        }
    }

    pub(crate) fn dispatch_smart_type_lists_intent(
        &mut self,
        tagged: TaggedListsWindowIntent,
        ctx: &egui::Context,
    ) {
        let current_owner = self.smart_type_lists_draft.as_ref().is_some_and(|draft| {
            self.smart_type_lists_open
                && Arc::ptr_eq(&tagged.document_identity, &draft.document_identity)
                && Arc::ptr_eq(&tagged.window_instance, &draft.window_instance)
        });
        if !current_owner {
            return;
        }

        if !self.current_lists_draft_matches_document(&tagged.document_identity) {
            self.discard_stale_smart_type_lists_owner(
                &tagged.document_identity,
                &tagged.window_instance,
                ctx,
            );
            return;
        }
        if matches!(&tagged.action, ListsWindowAction::Cancel) {
            self.close_smart_type_lists_for_owner(
                &tagged.document_identity,
                &tagged.window_instance,
                ctx,
            );
            return;
        }

        let mutation_allowed = self
            .app_command_availability()
            .is_enabled(CommandId::DocumentSmartTypeOpen);
        if matches!(&tagged.action, ListsWindowAction::Submit) {
            self.submit_smart_type_lists_draft(
                &tagged.document_identity,
                &tagged.window_instance,
                ctx,
            );
            return;
        }
        let Some(draft) = self.smart_type_lists_draft.as_mut() else {
            return;
        };
        match tagged.action {
            ListsWindowAction::Cancel => {}
            ListsWindowAction::SelectTab(tab) => {
                draft.tab = tab;
                draft.error = None;
                draft.report = None;
            }
            ListsWindowAction::SelectCategory(category) => {
                draft.category = category;
                draft.selected_identity = None;
                draft.entry.clear();
                draft.error = None;
                draft.report = None;
            }
            ListsWindowAction::SelectEntry(identity) => {
                if draft.updated_settings.list(draft.category).availability()
                    == &SmartTypeAvailability::Available
                    && draft
                        .updated_settings
                        .list(draft.category)
                        .entries()
                        .iter()
                        .any(|value| {
                            SmartTypeIdentity::from_entry(value).ok().as_ref() == Some(&identity)
                        })
                {
                    draft.selected_identity = Some(identity);
                    draft.focus = SmartTypeListsFocus::List;
                    draft.focus_request = Some(SmartTypeListsFocus::List);
                    draft.error = None;
                }
            }
            ListsWindowAction::New => {
                if !mutation_allowed {
                    draft.error = Some(SmartTypeListsError::Unavailable);
                    return;
                }
                match new_smart_type_entry(&draft.updated_settings, draft.category, &draft.entry) {
                    Ok(change) => {
                        if let Ok(identity) = SmartTypeIdentity::from_entry(draft.entry.trim()) {
                            draft.selected_identity = Some(identity);
                        }
                        draft.updated_settings = change.into_settings();
                        draft.entry.clear();
                        draft.focus = SmartTypeListsFocus::Entry;
                        draft.focus_request = Some(SmartTypeListsFocus::Entry);
                        draft.error = None;
                        draft.report = None;
                    }
                    Err(error) => draft.error = Some(map_list_action_error(error)),
                }
            }
            ListsWindowAction::Delete => {
                if !mutation_allowed {
                    draft.error = Some(SmartTypeListsError::Unavailable);
                    return;
                }
                let Some(identity) = draft.selected_identity.as_ref() else {
                    return;
                };
                if !identity_is_stored(&draft.updated_settings, draft.category, identity) {
                    draft.selected_identity = None;
                    return;
                }
                match delete_smart_type_entry(&draft.updated_settings, draft.category, identity) {
                    Ok(change) => {
                        draft.updated_settings = change.into_settings();
                        draft.selected_identity = None;
                        draft.focus = SmartTypeListsFocus::List;
                        draft.focus_request = Some(SmartTypeListsFocus::List);
                        draft.error = None;
                        draft.report = None;
                    }
                    Err(error) => draft.error = Some(map_list_action_error(error)),
                }
            }
            ListsWindowAction::Alphabetize => {
                if !mutation_allowed {
                    draft.error = Some(SmartTypeListsError::Unavailable);
                    return;
                }
                let Some(identity) = draft.selected_identity.as_ref() else {
                    return;
                };
                if !identity_is_stored(&draft.updated_settings, draft.category, identity) {
                    draft.selected_identity = None;
                    return;
                }
                match alphabetize_smart_type_category(&draft.updated_settings, draft.category) {
                    Ok(change) => {
                        draft.updated_settings = change.into_settings();
                        draft.focus = SmartTypeListsFocus::List;
                        draft.focus_request = Some(SmartTypeListsFocus::List);
                        draft.error = None;
                        draft.report = None;
                    }
                    Err(error) => draft.error = Some(map_list_action_error(error)),
                }
            }
            ListsWindowAction::Rebuild => {
                if !mutation_allowed {
                    draft.error = Some(SmartTypeListsError::Unavailable);
                    return;
                }
                if !rebuild_is_enabled(
                    &draft.updated_settings,
                    draft.category,
                    draft.selected_identity.as_ref(),
                ) {
                    return;
                }
                match self
                    .session
                    .rebuild_smart_type_category(&draft.updated_settings, draft.category)
                {
                    Ok(change) => {
                        draft.updated_settings = change.settings().clone();
                        let report = change.report().clone();
                        draft.error = report
                            .incomplete
                            .then_some(SmartTypeListsError::RebuildIncomplete);
                        draft.report = Some(report);
                        if draft.selected_identity.as_ref().is_some_and(|identity| {
                            !identity_is_stored(&draft.updated_settings, draft.category, identity)
                        }) {
                            draft.selected_identity = None;
                        }
                        draft.focus = SmartTypeListsFocus::List;
                        draft.focus_request = Some(SmartTypeListsFocus::List);
                    }
                    Err(error) => draft.error = Some(map_list_action_error(error)),
                }
            }
            ListsWindowAction::ResetOptions => {
                if !mutation_allowed {
                    draft.error = Some(SmartTypeListsError::Unavailable);
                    return;
                }
                draft.updated_options = SmartTypePreferences::default();
                draft.error = None;
                draft.report = None;
            }
            ListsWindowAction::Submit => {
                // Submit is dispatched above after the mutable draft borrow ends.
            }
        }
    }

    pub(crate) fn submit_smart_type_lists_draft(
        &mut self,
        document_identity: &Arc<()>,
        window_instance: &Arc<()>,
        ctx: &egui::Context,
    ) {
        let Some(draft) = self.smart_type_lists_draft.as_ref() else {
            return;
        };
        if !self.smart_type_lists_open
            || !Arc::ptr_eq(document_identity, &draft.document_identity)
            || !Arc::ptr_eq(window_instance, &draft.window_instance)
        {
            return;
        }
        if !self.current_lists_draft_matches_document(document_identity) {
            self.discard_stale_smart_type_lists_owner(document_identity, window_instance, ctx);
            return;
        }
        if !self
            .app_command_availability()
            .is_enabled(CommandId::DocumentSmartTypeOpen)
        {
            self.set_lists_error(SmartTypeListsError::Unavailable);
            return;
        }
        let (entry_empty, expected_options, baseline, updated_options) = {
            let Some(draft) = self.smart_type_lists_draft.as_ref() else {
                return;
            };
            (
                draft.entry.trim().is_empty(),
                draft.expected_options,
                draft.baseline.clone(),
                draft.updated_options,
            )
        };
        if self.settings_store.smart_type_preferences() != expected_options {
            self.set_lists_error(SmartTypeListsError::OptionsChanged);
            return;
        }
        if !entry_empty {
            self.set_lists_error(SmartTypeListsError::UnstagedEntry);
            return;
        }

        let updated_result = self
            .smart_type_lists_draft
            .as_ref()
            .map(validated_draft_settings)
            .unwrap_or(Err(SmartTypeListsError::StaleDocument));
        let updated = match updated_result {
            Ok(settings) => settings,
            Err(error) => {
                self.set_lists_error(error);
                return;
            }
        };
        let before_mutation = self.session.mutation_token();
        let request = SmartTypeSettingsRequest::new(baseline, updated);
        if self.session.set_smart_type_settings(request).is_err() {
            self.set_lists_error(SmartTypeListsError::DocumentRejected);
            return;
        }

        // B3 has completed its source proof/publication (or strict no-op) while
        // the pause is still held. C3 owns the sole six-value batch and policy.
        self.apply_smart_type_preferences(updated_options, std::time::Instant::now());
        let changed_document = self.session.mutation_token() != before_mutation;
        self.command_projection_cache = None;
        if changed_document {
            self.view.rendered_revision = None;
        }
        self.close_smart_type_lists(ctx);
    }

    pub(crate) fn close_smart_type_lists_for_owner(
        &mut self,
        document_identity: &Arc<()>,
        window_instance: &Arc<()>,
        ctx: &egui::Context,
    ) {
        let matches = self.smart_type_lists_open
            && self.smart_type_lists_draft.as_ref().is_some_and(|draft| {
                Arc::ptr_eq(document_identity, &draft.document_identity)
                    && Arc::ptr_eq(window_instance, &draft.window_instance)
            });
        if matches {
            self.close_smart_type_lists(ctx);
        }
    }

    fn close_smart_type_lists(&mut self, ctx: &egui::Context) {
        if !self.smart_type_lists_open {
            return;
        }
        self.smart_type_lists_open = false;
        self.smart_type_lists_draft = None;
        self.smart_type_lists_focus_requested = false;
        crate::widgets::smart_type_lists::send_close(ctx);
        self.appearance_applications
            .clear(theme::AppearanceContext::SmartTypeLists);
        self.command_projection_cache = None;
        self.set_smart_type_learning_pause(false, std::time::Instant::now());
        self.element_windows
            .schedule_root_focus_return(Some(self.smart_type_lists_return_surface));
        ctx.request_repaint();
    }

    fn current_lists_draft_matches_document(&self, identity: &Arc<()>) -> bool {
        self.smart_type_draft_owns_document(identity)
            && Arc::ptr_eq(identity, self.session.project().layout_identity())
    }

    fn smart_type_draft_owns_document(&self, identity: &Arc<()>) -> bool {
        self.smart_type_lists_draft
            .as_ref()
            .is_some_and(|draft| Arc::ptr_eq(identity, &draft.document_identity))
    }

    pub(crate) fn discard_stale_smart_type_lists_owner(
        &mut self,
        document_identity: &Arc<()>,
        window_instance: &Arc<()>,
        ctx: &egui::Context,
    ) {
        let matches = self.smart_type_lists_draft.as_ref().is_some_and(|draft| {
            Arc::ptr_eq(document_identity, &draft.document_identity)
                && Arc::ptr_eq(window_instance, &draft.window_instance)
        });
        if !matches {
            return;
        }
        self.smart_type_lists_draft = None;
        self.smart_type_lists_open = false;
        self.smart_type_lists_focus_requested = false;
        crate::widgets::smart_type_lists::send_close(ctx);
        self.appearance_applications
            .clear(theme::AppearanceContext::SmartTypeLists);
        self.command_projection_cache = None;
        ctx.request_repaint();
    }

    fn set_lists_error(&mut self, error: SmartTypeListsError) {
        if let Some(draft) = self.smart_type_lists_draft.as_mut() {
            draft.error = Some(error);
        }
    }
}

fn identity_is_stored(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    identity: &SmartTypeIdentity,
) -> bool {
    settings.list(category).availability() == &SmartTypeAvailability::Available
        && settings
            .list(category)
            .entries()
            .iter()
            .any(|entry| SmartTypeIdentity::from_entry(entry).ok().as_ref() == Some(identity))
}

fn rebuild_is_enabled(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    selected: Option<&SmartTypeIdentity>,
) -> bool {
    settings.list(category).availability() == &SmartTypeAvailability::Available
        && settings.suppression().availability() == SmartTypeSuppressionAvailability::Available
        && (settings.list(category).entries().is_empty()
            || selected.is_some_and(|identity| identity_is_stored(settings, category, identity)))
}

fn map_list_action_error(error: SmartTypeListActionError) -> SmartTypeListsError {
    match error {
        SmartTypeListActionError::InvalidEntry => SmartTypeListsError::InvalidEntry,
        SmartTypeListActionError::Unavailable => SmartTypeListsError::Unavailable,
        SmartTypeListActionError::Limit => SmartTypeListsError::Limit,
        SmartTypeListActionError::RecognitionUnavailable => {
            SmartTypeListsError::RecognitionUnavailable
        }
        SmartTypeListActionError::StaleDocument => SmartTypeListsError::StaleDocument,
    }
}

fn validated_draft_settings(
    draft: &SmartTypeListsDraft,
) -> Result<SmartTypeSettings, SmartTypeListsError> {
    let baseline = draft.baseline.settings();
    let lists = std::array::from_fn(|index| {
        draft
            .updated_settings
            .list(SmartTypeCategory::ALL[index])
            .clone()
    });
    let updated = SmartTypeSettings::new_with_suppression(
        lists,
        draft.updated_settings.scene_intro_separator().to_owned(),
        draft.updated_settings.time_separator().to_owned(),
        draft.updated_settings.suppression().clone(),
    )
    .map_err(|_| SmartTypeListsError::Limit)?;
    if (baseline.scene_intro_separator() != updated.scene_intro_separator()
        && updated.scene_intro_separator().trim().is_empty())
        || (baseline.time_separator() != updated.time_separator()
            && updated.time_separator().trim().is_empty())
    {
        return Err(SmartTypeListsError::InvalidSeparator);
    }
    if !updated.same_projection_as(&draft.updated_settings)
        || baseline.suppression().availability() != updated.suppression().availability()
        || SmartTypeCategory::ALL.iter().any(|category| {
            baseline.list(*category).availability() != updated.list(*category).availability()
        })
    {
        return Err(SmartTypeListsError::Unavailable);
    }
    let suppression_changed = SmartTypeCategory::ALL.iter().any(|category| {
        baseline.suppression().identities(*category) != updated.suppression().identities(*category)
    });
    if suppression_changed
        && baseline.suppression().availability() != SmartTypeSuppressionAvailability::Available
    {
        return Err(SmartTypeListsError::Unavailable);
    }
    for category in SmartTypeCategory::ALL {
        if baseline.list(category).entries() != updated.list(category).entries()
            && (baseline.list(category).availability() != &SmartTypeAvailability::Available
                || updated.list(category).availability() != &SmartTypeAvailability::Available
                || baseline.suppression().availability()
                    != SmartTypeSuppressionAvailability::Available
                || updated.suppression().availability()
                    != SmartTypeSuppressionAvailability::Available)
        {
            return Err(SmartTypeListsError::Unavailable);
        }
    }
    Ok(updated)
}

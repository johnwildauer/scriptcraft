use crate::app::ScriptCraftApp;
use crate::views::script::RevealIntent;
use eframe::egui;
use scriptcraft_commands::{Command, CommandOutcome};

use super::{DesktopCommandOutcome, DesktopUnavailableReason};

impl ScriptCraftApp {
    pub(super) fn dispatch_smart_type_command(
        &mut self,
        command: Command,
        ctx: &egui::Context,
    ) -> DesktopCommandOutcome {
        match command {
            Command::DocumentSmartTypeOpen => {
                if !self.smart_type_lists_open {
                    self.smart_type_lists_return_surface = self.active_editor_surface();
                    self.smart_type_lists_selected_value = None;
                }
                self.smart_type_lists_open = true;
                self.smart_type_lists_native_close_pending = false;
                self.smart_type_lists_focus_requested = true;
                self.smart_type_popup_state.reset();
                self.dismiss_smart_type_popup();
                self.surface_focused = false;
                self.title_view.surface_focused = false;
                self.set_active_body_group(None);
                self.drag_anchor = None;
                self.title_view.drag_anchor = None;
                self.reveal_intent = RevealIntent::None;
                self.title_view.reveal_intent = RevealIntent::None;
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
                if self.smart_type_lists_open {
                    self.smart_type_lists_open = false;
                    self.smart_type_lists_focus_requested = false;
                    crate::widgets::smart_type_lists::send_close(ctx);
                    self.appearance_applications
                        .clear(crate::chrome::theme::AppearanceContext::SmartTypeLists);
                    self.element_windows
                        .schedule_root_focus_return(Some(self.smart_type_lists_return_surface));
                }
                ctx.request_repaint();
                DesktopCommandOutcome::EffectDispatched
            }
            command @ Command::EditorSmartTypeAccept { .. } => {
                let identity_matches = self
                    .smart_type_popup_document_identity
                    .as_ref()
                    .is_some_and(|identity| {
                        std::sync::Arc::ptr_eq(
                            identity,
                            self.session.project().layout_identity(),
                        )
                    });
                let context_available = self.root_document_view == crate::app::RootDocumentView::Script
                    && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
                    && self.surface_focused
                    && !self.title_view_state_swapped
                    && !self.title_view.surface_focused
                    && !self.element_windows.owns_input()
                    && !self.script_note_workspace.focused
                    && !self.beat_text.focused;
                if !identity_matches || !context_available {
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
            other => DesktopCommandOutcome::Rejected(scriptcraft_commands::CommandRejection::UnsupportedCommand(other.id())),
        }
    }
}

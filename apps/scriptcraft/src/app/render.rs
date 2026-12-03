//! Session-aware layout lookup for desktop rendering.

use super::ScriptCraftApp;
use scriptcraft_commands::EditorSurface;
use scriptcraft_layout::{
    BodyEditorPresentation, LayoutEnvironment, LayoutErrorKind, ScreenplayLayout,
};

impl ScriptCraftApp {
    pub(crate) fn show_beat_board(&mut self, ui: &mut eframe::egui::Ui) {
        let prepared = match self
            .document_font_store
            .prepare_document(self.session.project())
        {
            Ok(fonts) => {
                self.prepared_document_fonts = Some(fonts.clone());
                match self
                    .document_font_store
                    .register_prepared_fonts(ui.ctx(), &fonts)
                {
                    Ok(true) => Some(fonts),
                    Ok(false) => {
                        // Families queued with add_font become available on the next pass.
                        ui.ctx().request_repaint();
                        None
                    }
                    Err(_) => {
                        self.show_error("FONT_PREPARATION_FAILED: resolved face registration failed; document unchanged");
                        None
                    }
                }
            }
            Err(_) => {
                self.show_error(
                    "FONT_PREPARATION_FAILED: no prepared environment; document unchanged",
                );
                None
            }
        };
        let environment = prepared.as_ref().map(|fonts| {
            LayoutEnvironment::new(
                self.session.layout_inputs().page_only(),
                fonts.environment.clone(),
            )
        });
        let command_availability = self.app_command_availability();
        let menu_popup_blocked = self.menu_popup_blocks_input(ui.ctx());
        let sprint_popup_blocked = self.sprint_timer.popup_open
            && ui.ctx().input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| self.sprint_timer.popup_rect.contains(p))
            });
        let available = command_availability
            .is_enabled(scriptcraft_commands::CommandId::BeatBoardSelectionSet)
            && !menu_popup_blocked
            && !sprint_popup_blocked;
        let ime_event_in_frame = super::update::ime_event_in_frame(ui.ctx());
        let card_delete_keyboard_enabled = command_availability.beat_card_delete
            && !menu_popup_blocked
            && !sprint_popup_blocked
            && crate::chrome::shortcuts::shortcut_input_allowed(
                self.view.ime_active,
                ime_event_in_frame,
            );
        if command_availability
            .is_enabled(scriptcraft_commands::CommandId::BeatBoardParagraphElementApply)
            && !menu_popup_blocked
            && !sprint_popup_blocked
            && crate::chrome::shortcuts::shortcut_input_allowed(
                self.view.ime_active,
                ime_event_in_frame,
            )
        {
            let key_events: Vec<_> = ui.ctx().input(|i| {
                i.events
                    .iter()
                    .filter_map(|event| match event {
                        eframe::egui::Event::Key {
                            key,
                            physical_key,
                            pressed: true,
                            modifiers,
                            ..
                        } => Some((*key, *physical_key, *modifiers)),
                        _ => None,
                    })
                    .collect()
            });
            if !key_events.is_empty() {
                let bindings = self.refresh_dynamic_controls().shortcuts.bindings.clone();
                for (key, physical_key, modifiers) in key_events {
                    if let Some(
                        command @ scriptcraft_commands::Command::EditorElementChange { .. },
                    ) = crate::chrome::shortcuts::editor_command_for_key_event(
                        key,
                        physical_key,
                        modifiers,
                        crate::chrome::shortcuts::ShortcutPlatform::current(),
                        &bindings,
                    ) {
                        self.dispatch_command(
                            crate::commands::CommandInvocation::new(
                                command,
                                scriptcraft_commands::CommandOrigin::Shortcut,
                            ),
                            ui.ctx(),
                        );
                    }
                }
            }
        }
        let document_identity = self.session.project().layout_identity().clone();
        let beat_menu_enabled = [
            command_availability.is_enabled(scriptcraft_commands::CommandId::EditCut),
            command_availability.is_enabled(scriptcraft_commands::CommandId::EditCopy),
            command_availability.is_enabled(scriptcraft_commands::CommandId::EditPaste),
            command_availability.is_enabled(scriptcraft_commands::CommandId::BeatBoardSendToScript),
        ];
        let (success, command, beat_auto_scroll_owns_input, spelling_action) =
            crate::views::beat_board::show(
                ui,
                self.session.project().beat_board(),
                &mut self.beat_board_view_state,
                &mut self.beat_viewport,
                self.theme_palette.script_workspace,
                &mut self.beat_layout_cache,
                environment.as_ref().zip(prepared.as_ref()),
                self.session.beat_selection(),
                self.session.mutation_token(),
                document_identity,
                &self.spelling,
                &mut self.beat_interaction,
                &mut self.beat_auto_scroll,
                &mut self.beat_text,
                &mut self.beat_drag_coordinator,
                available,
                card_delete_keyboard_enabled,
                &self.tokens,
                beat_menu_enabled,
            );
        for command in command {
            self.dispatch_command(
                crate::commands::CommandInvocation::new(
                    command,
                    scriptcraft_commands::CommandOrigin::Pointer,
                ),
                ui.ctx(),
            );
        }
        if let Some(captured) = spelling_action {
            let current = crate::app::spelling::beat_owner_selection(
                self.session.project(),
                self.session.beat_selection(),
            )
            .filter(|owner| owner.single_owner)
            .map(|owner| (owner.key, owner.range(), owner.text.to_owned()));
            if let Some((owner_key, selection, text)) = current {
                self.dispatch_spelling_ignore_all(captured, owner_key, selection, &text, ui.ctx());
            }
        }
        if !beat_auto_scroll_owns_input && self.beat_text.focused() {
            match self.session.beat_selection() {
                scriptcraft_session::editing::BeatSelection::Text { card, field, .. } => {
                    let changed_target = self
                        .beat_text
                        .field
                        .as_ref()
                        .is_none_or(|(old_card, old_field)| old_card != card || old_field != field);
                    if changed_target {
                        self.beat_text.focus(
                            card.clone(),
                            *field,
                            ui.ctx().input(|input| input.time),
                        );
                    }
                }
                _ => self.beat_text.blur(),
            }
        }
        if !success {
            self.show_error(
                "BEAT_LAYOUT_OR_PAINT_FAILED: card presentation unavailable; document unchanged",
            );
        }
    }

    pub(crate) fn layout_for_render(
        &mut self,
        surface: EditorSurface,
    ) -> Result<std::sync::Arc<ScreenplayLayout>, scriptcraft_layout::LayoutError> {
        if surface == EditorSurface::Body {
            self.reconcile_body_active_group();
        }
        let prepared_fonts = self
            .document_font_store
            .prepare_document(self.session.project())
            .map_err(|_| scriptcraft_layout::LayoutError {
                kind: LayoutErrorKind::NoGeometry,
            })?;
        let layout_environment = LayoutEnvironment::new(
            self.session.layout_inputs().page_only(),
            prepared_fonts.environment.clone(),
        );
        self.prepared_document_fonts = Some(prepared_fonts);
        let cache = match surface {
            EditorSurface::Body => &mut self.layout_cache,
            EditorSurface::TitlePage => &mut self.title_layout_cache,
        };
        let (layout, _) = if surface == EditorSurface::Body {
            let presentation = BodyEditorPresentation::for_project(
                self.session.project(),
                self.active_body_dual_dialogue_group.clone(),
            );
            let continuation_snapshot = self.session.current_speech_relationship_projection();
            cache.get_or_build_body_editor_for_session_with_relationship_snapshot_and_environment(
                &self.session,
                &continuation_snapshot,
                &presentation,
                &layout_environment,
            )?
        } else {
            cache.get_or_build_title_page_editor_for_session_with_environment(
                &self.session,
                &layout_environment,
            )?
        };
        Ok(layout)
    }
}

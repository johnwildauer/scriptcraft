//! Script View focused keyboard, text, paste, and IME routing.

use super::{zoom_scroll::has_nonzero_mouse_wheel, ScriptCraftApp};
use crate::chrome::shortcuts::{
    editor_command_for_key_event, editor_command_for_text_event, shortcut_input_allowed,
    ShortcutPlatform,
};
use crate::commands::CommandInvocation;
use crate::views::script::RevealIntent;
use eframe::egui::{self, Key};
use scriptcraft_commands::{
    BodyFragmentValue, Command, CommandId, CommandOrigin, EditorSurface, HorizontalDirection,
    LineEdge, VerticalDirection,
};

impl ScriptCraftApp {
    fn dispatch_surface_events(
        &mut self,
        events: &[egui::Event],
        modifiers: egui::Modifiers,
        ctx: &egui::Context,
        surface: EditorSurface,
    ) {
        let ime_event_in_frame = events
            .iter()
            .any(|event| matches!(event, egui::Event::Ime(_)));
        let mut swallow_text = false;
        for (index, event) in events.iter().enumerate() {
            let mut command = None;
            let result = match event {
                egui::Event::Zoom(factor) => {
                    if let Ok(factor) = scriptcraft_commands::ZoomFactor::new(*factor) {
                        command = Some(CommandInvocation::new(
                            Command::ViewZoomPinch { factor },
                            CommandOrigin::InternalFollowUp,
                        ));
                    }
                    None
                }
                egui::Event::Text(text) if !text.is_empty() => {
                    if std::mem::take(&mut swallow_text) {
                        continue;
                    }
                    if shortcut_input_allowed(self.view.ime_active, ime_event_in_frame)
                        && self.dynamic_shortcuts_allowed(surface)
                    {
                        let controls = self.refresh_dynamic_controls();
                        command = editor_command_for_text_event(
                            text,
                            modifiers,
                            ShortcutPlatform::current(),
                            &controls.shortcuts.bindings,
                        )
                        .map(|command| CommandInvocation::new(command, CommandOrigin::Shortcut));
                    }
                    if command.is_none()
                        && !self.view.ime_active
                        && !events[index + 1..].iter().any(|next| {
                            matches!(next, egui::Event::Ime(egui::ImeEvent::Commit(commit)) if commit == text)
                        })
                        && !modifiers.command
                        && !(modifiers.ctrl && !cfg!(target_os = "macos"))
                        && text.chars().all(|character| !character.is_control())
                    {
                        command = Some(CommandInvocation::new(
                            Command::EditorTextInsert { text: text.clone(), surface },
                            CommandOrigin::Keyboard,
                        ));
                    }
                    None
                }
                egui::Event::Paste(text) if !text.is_empty() => {
                    let normalized = text.replace("\r\n", "\n");
                    let fragment = self
                        .script_clipboard
                        .as_ref()
                        .filter(|(_, held)| *held == normalized)
                        .filter(|_| surface == EditorSurface::Body)
                        .map(|(fragment, _)| fragment.clone());
                    let paste = match fragment {
                        Some(fragment) => Command::EditorFragmentPaste {
                            fragment: BodyFragmentValue::from_core(fragment),
                            surface,
                        },
                        None => Command::EditorTextPaste {
                            text: text.clone(),
                            surface,
                        },
                    };
                    command = Some(CommandInvocation::new(paste, CommandOrigin::Keyboard));
                    None
                }
                egui::Event::Ime(egui::ImeEvent::Preedit { text, .. }) => {
                    self.view.ime_active = !text.is_empty();
                    self.view.ime_preedit.clone_from(text);
                    self.view.rendered_revision = None;
                    self.reconcile_smart_type_popup_ownership(ctx);
                    None
                }
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    self.view.ime_active = false;
                    self.view.ime_preedit.clear();
                    self.reconcile_smart_type_popup_ownership(ctx);
                    if !text.is_empty() {
                        command = Some(CommandInvocation::new(
                            Command::EditorTextInsert {
                                text: text.clone(),
                                surface,
                            },
                            CommandOrigin::ImeCommit,
                        ));
                    }
                    None
                }
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } => {
                    swallow_text = false;
                    if crate::chrome::shortcuts::shortcut_input_allowed(
                        self.view.ime_active,
                        ime_event_in_frame,
                    ) {
                        if self.dynamic_shortcuts_allowed(surface) {
                            if let Some(slot) = crate::chrome::shortcuts::macro_slot_for_key_event(
                                *key,
                                *physical_key,
                                *modifiers,
                                ShortcutPlatform::current(),
                            ) {
                                swallow_text = true;
                                if *repeat {
                                    continue;
                                }
                                command = Some(CommandInvocation::new(
                                    Command::EditorMacroInsert { slot },
                                    CommandOrigin::Shortcut,
                                ));
                            }
                        }
                        if surface == EditorSurface::TitlePage
                            && self.menu_policy.in_window_shortcuts_owned()
                        {
                            command = crate::chrome::menu::command_for_key_event_command(
                                *key, *modifiers,
                            )
                            .map(|command| {
                                CommandInvocation::new(command, CommandOrigin::Shortcut)
                            });
                        }
                        if command.is_none() {
                            command = crate::chrome::shortcuts::dual_dialogue_toggle_for_focused_key_event(
                                *key,
                                *physical_key,
                                *modifiers,
                                ShortcutPlatform::current(),
                                self.menu_policy.in_window_shortcuts_owned(),
                            )
                            .filter(|_| surface == EditorSurface::Body)
                            .map(|command| {
                                CommandInvocation::new(command, CommandOrigin::Shortcut)
                            });
                        }
                        if command.is_none() {
                            let dynamic_enabled = self.dynamic_shortcuts_allowed(surface);
                            let controls = self.refresh_dynamic_controls();
                            let resolved_command = editor_command_for_key_event(
                                *key,
                                *physical_key,
                                *modifiers,
                                ShortcutPlatform::current(),
                                if dynamic_enabled {
                                    &controls.shortcuts.bindings
                                } else {
                                    &[]
                                },
                            );
                            let popup_key = match key {
                                Key::Enter => {
                                    resolved_command == Some(Command::EditorParagraphEnter)
                                }
                                Key::ArrowUp | Key::ArrowDown | Key::Escape => {
                                    !modifiers.shift
                                        && !modifiers.ctrl
                                        && !modifiers.alt
                                        && !modifiers.command
                                        && resolved_command.is_none()
                                }
                                _ => false,
                            };
                            if popup_key && self.handle_smart_type_popup_key(*key, ctx) {
                                continue;
                            }
                            if surface == EditorSurface::Body
                                && *modifiers == egui::Modifiers::NONE
                                && resolved_command.as_ref() == Some(&Command::EditorParagraphTab)
                                && self.handle_explicit_smart_type_tab(ctx)
                            {
                                continue;
                            }
                            command = resolved_command
                                .filter(|command| {
                                    surface == EditorSurface::Body
                                        || !matches!(
                                            command,
                                            Command::EditorElementChange { .. }
                                                | Command::EditorParagraphTab
                                        )
                                })
                                .map(|command| {
                                    let origin = match command.id() {
                                        CommandId::EditorParagraphEnter
                                        | CommandId::EditorParagraphTab
                                        | CommandId::EditorElementChange => CommandOrigin::Shortcut,
                                        _ => CommandOrigin::Keyboard,
                                    };
                                    CommandInvocation::new(command, origin)
                                });
                        }
                    }
                    if command.is_none() {
                        command =
                            self.navigation_key_event(*key, *modifiers, surface)
                                .map(|command| {
                                    CommandInvocation::new(command, CommandOrigin::Keyboard)
                                });
                    }
                    None
                }
                _ => continue,
            };
            if let Some(command) = command {
                self.dispatch_command(command, ctx);
                continue;
            }
            if let Some(result) = result {
                self.mutate(result, RevealIntent::Conditional);
            }
        }
    }

    fn navigation_key_event(
        &self,
        key: Key,
        modifiers: egui::Modifiers,
        surface: EditorSurface,
    ) -> Option<Command> {
        match key {
            Key::ArrowLeft => Some(Command::EditorNavigationHorizontal {
                direction: HorizontalDirection::Left,
                extend: modifiers.shift,
                surface,
            }),
            Key::ArrowRight => Some(Command::EditorNavigationHorizontal {
                direction: HorizontalDirection::Right,
                extend: modifiers.shift,
                surface,
            }),
            Key::ArrowUp => Some(Command::EditorNavigationVertical {
                direction: VerticalDirection::Up,
                extend: modifiers.shift,
                surface,
            }),
            Key::ArrowDown => Some(Command::EditorNavigationVertical {
                direction: VerticalDirection::Down,
                extend: modifiers.shift,
                surface,
            }),
            Key::Home => Some(Command::EditorNavigationLineEdge {
                edge: LineEdge::Start,
                extend: modifiers.shift,
                surface,
            }),
            Key::End => Some(Command::EditorNavigationLineEdge {
                edge: LineEdge::End,
                extend: modifiers.shift,
                surface: EditorSurface::Body,
            }),
            _ => None,
        }
    }

    fn dynamic_shortcuts_allowed(&mut self, surface: EditorSurface) -> bool {
        if surface != EditorSurface::Body
            || !self.view.surface_focused
            || self.active_editor_surface() != EditorSurface::Body
            || self.replacement_open_pending()
        {
            return false;
        }
        let availability = self.app_command_availability();
        !availability.modal_blocked
            && !availability.replacement_pending
            && !availability.native_output_active
            && availability.body_only
    }

    pub(crate) fn handle_surface_input(&mut self, ctx: &egui::Context, surface: EditorSurface) {
        self.reconcile_smart_type_popup_ownership(ctx);
        if self.replacement_open_pending() {
            // Do not consume Body or Title Page semantic input while a selected
            // replacement is pending; the frame's events are intentionally not
            // queued for replay after a later safe resume.
            return;
        }
        if self.element_windows.owns_input() {
            // Do not consume text, paste, navigation, shortcut, or IME events
            // while a root-context element window owns the keyboard. Leaving the
            // events in egui lets the topmost dialog handle its own controls.
            return;
        }
        if self.smart_type_lists_open
            || self.spelling_window.is_some()
            || self.dialogue_continuation_window_open
        {
            return;
        }
        if ctx.input(|input| has_nonzero_mouse_wheel(&input.raw.events)) {
            // Explicit user scrolling wins over a not-yet-applied zoom request.
            // It must not be pulled back to the old viewport center afterward.
            self.view.pending_zoom_anchor = None;
            self.view.reveal_intent = RevealIntent::None;
        }
        if self.element_windows.owns_input()
            || !self.view.surface_focused
            || self.active_editor_surface() != surface
        {
            return;
        }
        if self.menu_policy.in_window_shortcuts_owned()
            && crate::chrome::menu::in_window_menu_popup_open(ctx)
        {
            return;
        }
        let _ = self.refresh_dynamic_controls();
        let events = ctx.input(|input| input.events.clone());
        let modifiers = ctx.input(|input| input.modifiers);
        self.dispatch_surface_events(&events, modifiers, ctx, surface);
        self.reconcile_smart_type_popup_ownership(ctx);
        if !events.is_empty() || ctx.input(|input| has_nonzero_mouse_wheel(&input.raw.events)) {
            self.request_repaint(ctx);
        }
    }
}

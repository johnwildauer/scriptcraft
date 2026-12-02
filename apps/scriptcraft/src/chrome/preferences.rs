use crate::app::{RootDocumentView, ScriptCraftApp};
use crate::chrome::kit::{self, ButtonKind};
use crate::chrome::theme::AppearanceMode;
use crate::commands::CommandInvocation;
use crate::presentation::material_font::icons;
use crate::settings::SmartTypePreferences;
use eframe::egui;
use scriptcraft_commands::{Appearance, Command, CommandOrigin, EditorSurface};
use scriptcraft_fdx::builtin_templates;

#[derive(Clone, Copy, PartialEq)]
struct PreferenceValues {
    appearance: usize,
    template: usize,
    scroll: f32,
    spelling: bool,
    ruler: bool,
    outline: bool,
    smart_type: SmartTypePreferences,
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if !app.preferences.open {
        return;
    }
    if app.replacement_open_pending() || app.pending_fdx_open.is_some() {
        app.close_preferences(ctx);
        return;
    }
    let t = app.tokens.clone();
    let effective = app.settings_store.effective_template();
    let before = PreferenceValues {
        appearance: match app.appearance_mode {
            AppearanceMode::System => 0,
            AppearanceMode::Day => 1,
            AppearanceMode::Night => 2,
            AppearanceMode::Midnight => 3,
        },
        template: builtin_templates()
            .iter()
            .position(|meta| meta.id.as_str() == effective.as_str())
            .unwrap_or(0),
        scroll: app.settings_store.scroll_sensitivity(),
        spelling: app.settings_store.spell_checking_enabled(),
        ruler: app.settings_store.ruler_visible(),
        outline: app.settings_store.story_map_visible(),
        smart_type: app.settings_store.smart_type_preferences(),
    };
    let mut after = before;
    let mut tab = app.preferences.tab;
    let mut close = false;
    let response = kit::modal(
        ctx,
        &t,
        egui::Id::unique("scriptcraft-preferences"),
        None,
        |ui| {
            ui.set_width(520.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Preferences")
                        .font(t.font_strong(t.text.title))
                        .color(t.colors.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button(ui, &t, icons::ICON_CLOSE, "Close", false).clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(t.space.md);
            kit::segmented(
                ui,
                &t,
                "Preferences section",
                &["General", "Editing", "SmartType"],
                &mut tab,
            );
            ui.add_space(t.space.lg);
            ui.scope(|ui| {
            ui.set_min_height(240.0);
            match tab {
                0 => {
                    kit::form_row(ui, &t, "Appearance", |ui| {
                        kit::segmented(
                            ui,
                            &t,
                            "Appearance",
                            &["System", "Day", "Night", "Midnight"],
                            &mut after.appearance,
                        )
                    });
                    kit::form_row(ui, &t, "New documents", |ui| {
                        ui.vertical(|ui| {
                            for (index, meta) in builtin_templates().iter().enumerate() {
                                if kit::list_row(
                                    ui,
                                    &t,
                                    None,
                                    meta.display_name,
                                    None,
                                    index == after.template,
                                )
                                .clicked()
                                {
                                    after.template = index;
                                }
                            }
                        })
                    });
                    kit::form_row(ui, &t, "Scroll speed", |ui| {
                        kit::slider(ui, &t, "Scroll speed", &mut after.scroll, 0.5..=5.0, 0.5, 200.0);
                        ui.add_space(t.space.md);
                        ui.label(
                            egui::RichText::new(format!("{:.1}×", after.scroll))
                                .font(t.font(t.text.body))
                                .color(t.colors.text_secondary),
                        );
                    });
                }
                1 => {
                    kit::checkbox(ui, &t, "Check spelling in all documents", &mut after.spelling);
                    ui.add_space(t.space.xs);
                    kit::checkbox(ui, &t, "Show ruler", &mut after.ruler);
                    ui.add_space(t.space.xs);
                    kit::checkbox(ui, &t, "Show Outline Editor", &mut after.outline);
                    ui.add_space(t.space.xs);
                }
                _ => {
                    let smart = &mut after.smart_type;
                    kit::checkbox(ui, &t, "Match Scene Headings", &mut smart.smart_type_scene_matching);
                    kit::checkbox(
                        ui,
                        &t,
                        "Match Transitions",
                        &mut smart.smart_type_transition_matching,
                    );
                    kit::checkbox(
                        ui,
                        &t,
                        "Match Characters",
                        &mut smart.smart_type_character_matching,
                    );
                    kit::checkbox(
                        ui,
                        &t,
                        "Complete Character Extensions with Tab",
                        &mut smart.smart_type_character_extension_tab,
                    );
                    kit::checkbox(ui, &t, "Show SmartType window", &mut smart.smart_type_show_window);
                    kit::checkbox(
                        ui,
                        &t,
                        "Sort Characters by number of dialogues",
                        &mut smart.smart_type_sort_characters_by_dialogue_count,
                    );
                    ui.label(
                        egui::RichText::new(
                            "Turning off Show SmartType window disables automatic SmartType; the other choices are kept.",
                        )
                        .font(t.font(t.text.small))
                        .color(t.colors.text_weak),
                    );
                }
            }
        });
            ui.add_space(t.space.lg);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::button(ui, &t, ButtonKind::Primary, None, "Done").clicked() {
                    close = true;
                }
            });
        },
    );
    app.preferences.tab = tab;
    let dispatch = |app: &mut ScriptCraftApp, command: Command| {
        app.dispatch_command(CommandInvocation::new(command, CommandOrigin::Pointer), ctx);
    };
    if after.appearance != before.appearance {
        let appearance = [
            Appearance::System,
            Appearance::Day,
            Appearance::Night,
            Appearance::Midnight,
        ][after.appearance.min(3)];
        dispatch(app, Command::ViewAppearanceSet { appearance });
    }
    if after.ruler != before.ruler {
        dispatch(app, Command::ViewRulerToggle);
    }
    if after.outline != before.outline {
        dispatch(app, Command::ViewOutlineEditorToggle);
    }
    if after.spelling != before.spelling {
        dispatch(
            app,
            Command::SpellCheckingEnabledSet {
                enabled: after.spelling,
            },
        );
    }
    if after.template != before.template {
        app.settings_store
            .set_template(builtin_templates()[after.template].id.as_str().to_owned());
    }
    if after.scroll != before.scroll {
        app.settings_store.set_scroll_sensitivity(after.scroll);
    }
    if after.smart_type != before.smart_type {
        app.apply_smart_type_preferences(after.smart_type, std::time::Instant::now());
    }
    if after != before {
        ctx.request_repaint();
    }
    if close || response.should_close() {
        app.close_preferences(ctx);
    }
}

#[derive(Default)]
pub(crate) struct PreferencesState {
    pub(crate) open: bool,
    pub(crate) tab: usize,
    pub(crate) return_focus: bool,
}

impl ScriptCraftApp {
    pub(crate) fn toggle_preferences(&mut self, ctx: &egui::Context) {
        if self.preferences.open {
            self.close_preferences(ctx);
        } else {
            self.open_preferences(ctx);
        }
    }

    fn open_preferences(&mut self, ctx: &egui::Context) {
        let return_focus = self.view.surface_focused
            && self.root_document_view == RootDocumentView::Script
            && self.active_editor_surface == EditorSurface::Body;
        self.preferences = PreferencesState {
            open: true,
            tab: 0,
            return_focus,
        };
        self.smart_type_popup_state.reset();
        self.dismiss_smart_type_popup();
        self.view.surface_focused = false;
        self.title_view.view.surface_focused = false;
        self.view.drag_anchor = None;
        let ids = [self.editor_surface_id, self.title_editor_surface_id];
        ctx.memory_mut(|memory| {
            for id in ids.into_iter().flatten() {
                memory.surrender_focus(id);
            }
        });
        self.command_projection_cache = None;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub(crate) fn close_preferences(&mut self, ctx: &egui::Context) {
        let return_focus = self.preferences.return_focus;
        self.preferences = PreferencesState::default();
        self.command_projection_cache = None;
        if return_focus {
            self.restore_editor_focus(ctx);
            self.view.surface_focused = true;
        }
        ctx.request_repaint();
    }
}

use super::dynamic_controls::DynamicElementMenuProjection;
use super::kit;
use super::menu_items::{
    activation_for_action, menu_item_label, DynamicSubmenuKind, MenuAction, MenuActivation,
    MenuEntrySpec, MenuItemBehavior, MenuItemSpec, ViewMenuProjection, MENU_CATALOG,
    ZOOM_STEP_ITEMS,
};
use super::shortcuts::{element_shortcut_label, LogicalShortcut, ShortcutPlatform};
use crate::app::{RootDocumentView, ScriptCraftApp};
use crate::commands::{command_for_id, AppCommandAvailability};
use crate::views::script::zoom_scroll::ZOOM_PRESETS;
use eframe::egui;
use scriptcraft_commands::{
    Command, CommandId, CommandOrigin, EditorSurface, ElementTypeValue, InlineFontValue,
    ZoomPercent,
};

pub(crate) struct PaletteEntry {
    pub(crate) label: String,
    pub(crate) detail: String,
    pub(crate) activation: MenuActivation,
    pub(crate) enabled: bool,
    label_lower: String,
    haystack: String,
}

#[derive(Default)]
pub(crate) struct CommandPaletteState {
    pub(crate) open: bool,
    pub(crate) query: String,
    pub(crate) selected: usize,
    pub(crate) return_focus: bool,
    pub(crate) entries: Vec<PaletteEntry>,
    pub(crate) visible: Vec<usize>,
}

struct CollectContext {
    availability: AppCommandAvailability,
    say_undual: bool,
    invisibles_visible: bool,
    ruler_visible: bool,
    view: ViewMenuProjection,
    platform: ShortcutPlatform,
}

impl CollectContext {
    fn push(
        &self,
        out: &mut Vec<PaletteEntry>,
        path: &str,
        label: &str,
        shortcut: Option<LogicalShortcut>,
        activation: MenuActivation,
        gating: CommandId,
    ) {
        let detail = match shortcut {
            Some(shortcut) => format!(
                "{path}   {}",
                element_shortcut_label(shortcut, self.platform)
            ),
            None => path.to_owned(),
        };
        out.push(PaletteEntry {
            label: label.to_owned(),
            detail,
            activation,
            enabled: self.availability.is_enabled(gating),
            label_lower: label.to_lowercase(),
            haystack: format!("{path} {label}").to_lowercase(),
        });
    }

    fn push_item(&self, out: &mut Vec<PaletteEntry>, path: &str, item: &MenuItemSpec) {
        let activation = match item.behavior {
            MenuItemBehavior::Command(id) => command_for_id(id).map(MenuActivation::Command),
            MenuItemBehavior::MenuCommand(action) => {
                Some(activation_for_action(action, EditorSurface::Body))
            }
            MenuItemBehavior::DisabledPlaceholder(_) => None,
        };
        let Some(activation) = activation else {
            return;
        };
        let gating = match &activation {
            MenuActivation::Command(command) => command.id(),
            MenuActivation::ZoomStep(_) => CommandId::ViewZoomSet,
        };
        if gating == CommandId::ViewCommandPaletteToggle {
            return;
        }
        let label = menu_item_label(
            item,
            self.say_undual,
            self.invisibles_visible,
            self.ruler_visible,
            self.view,
        );
        let shortcut = if gating == CommandId::EditorDualDialogueToggle
            && self.platform != ShortcutPlatform::MacOS
        {
            item.windows_alias.or(item.shortcut)
        } else {
            item.shortcut
        };
        self.push(out, path, label, shortcut, activation, gating);
    }

    fn walk(
        &self,
        out: &mut Vec<PaletteEntry>,
        path: &str,
        entries: &[MenuEntrySpec],
        dynamic_elements: &DynamicElementMenuProjection,
    ) {
        for entry in entries {
            match entry {
                MenuEntrySpec::Separator => {}
                MenuEntrySpec::Submenu(sub) => {
                    let sub_path = format!("{path} › {}", sub.label);
                    self.walk(out, &sub_path, sub.entries, dynamic_elements);
                }
                MenuEntrySpec::Item(item) => self.push_item(out, path, item),
                MenuEntrySpec::DynamicSubmenu(DynamicSubmenuKind::Zoom) => {
                    let sub_path = format!("{path} › Zoom");
                    for item in &ZOOM_STEP_ITEMS {
                        self.push_item(out, &sub_path, item);
                    }
                    for percent in ZOOM_PRESETS {
                        if let Ok(zoom) = ZoomPercent::new(percent) {
                            self.push(
                                out,
                                &sub_path,
                                &format!("{percent}%"),
                                None,
                                MenuActivation::Command(Command::ViewZoomSet { percent: zoom }),
                                CommandId::ViewZoomSet,
                            );
                        }
                    }
                }
                MenuEntrySpec::DynamicSubmenu(DynamicSubmenuKind::Font) => {
                    self.push(
                        out,
                        &format!("{path} › Font"),
                        "Element Default",
                        None,
                        activation_for_action(
                            MenuAction::SetInlineFont(InlineFontValue::ElementDefault),
                            EditorSurface::Body,
                        ),
                        CommandId::EditorRunFormattingSet,
                    );
                }
                MenuEntrySpec::DynamicSubmenu(DynamicSubmenuKind::ChangeElementTo) => {
                    let sub_path = format!("{path} › Change Element To");
                    for choice in dynamic_elements.choices() {
                        self.push(
                            out,
                            &sub_path,
                            choice.label(),
                            None,
                            MenuActivation::Command(Command::EditorElementChange {
                                element_type: ElementTypeValue::from_key(choice.key.clone()),
                                surface: EditorSurface::Body,
                            }),
                            CommandId::EditorElementChange,
                        );
                    }
                }
            }
        }
    }
}

fn collect_entries(
    availability: AppCommandAvailability,
    say_undual: bool,
    invisibles_visible: bool,
    ruler_visible: bool,
    view: ViewMenuProjection,
    dynamic_elements: &DynamicElementMenuProjection,
) -> Vec<PaletteEntry> {
    let context = CollectContext {
        availability,
        say_undual,
        invisibles_visible,
        ruler_visible,
        view,
        platform: ShortcutPlatform::current(),
    };
    let mut out = Vec::new();
    for menu in MENU_CATALOG {
        context.walk(&mut out, menu.label, menu.entries, dynamic_elements);
    }
    out
}

pub(crate) fn filter_entries(entries: &[PaletteEntry], query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    let terms: Vec<&str> = q.split_whitespace().collect();
    let mut ranked: Vec<(bool, u8, usize)> = entries
        .iter()
        .enumerate()
        .filter(|(_, entry)| terms.iter().all(|term| entry.haystack.contains(term)))
        .map(|(index, entry)| {
            let rank = if q.is_empty() || entry.label_lower.starts_with(&q) {
                0
            } else if terms.first().is_some_and(|first| {
                entry
                    .label_lower
                    .split_whitespace()
                    .any(|word| word.starts_with(first))
            }) {
                1
            } else {
                2
            };
            (!entry.enabled, rank, index)
        })
        .collect();
    ranked.sort();
    ranked.into_iter().map(|(_, _, index)| index).collect()
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if !app.command_palette.open {
        return;
    }
    if app.replacement_open_pending() || app.pending_fdx_open.is_some() {
        app.close_command_palette(ctx, None);
        return;
    }
    let t = app.tokens.clone();
    let state = &mut app.command_palette;
    let (down, up, enter) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
        )
    });
    let count = state.visible.len();
    if count > 0 {
        if down {
            state.selected = (state.selected + 1) % count;
        }
        if up {
            state.selected = (state.selected + count - 1) % count;
        }
    }
    let response = kit::modal(
        ctx,
        &t,
        egui::Id::unique("scriptcraft-command-palette"),
        Some(96.0),
        |ui| {
            ui.set_width(520.0);
            let field_width = ui.available_width() - 2.0 * t.space.md - 2.0 * t.stroke.thin;
            let field = kit::text_field(
                ui,
                &t,
                "Command palette",
                &mut state.query,
                "Type a command",
                field_width,
            );
            if !field.has_focus() {
                field.request_focus();
            }
            ui.add_space(t.space.xs);
            let mut run = None;
            egui::ScrollArea::vertical()
                .max_height(10.0 * t.size.row)
                .show(ui, |ui| {
                    if state.visible.is_empty() {
                        ui.label(
                            egui::RichText::new("No matching commands")
                                .font(t.font(t.text.body))
                                .color(t.colors.text_weak),
                        );
                        return;
                    }
                    for (row, &index) in state.visible.iter().enumerate() {
                        let entry = &state.entries[index];
                        let row_response = ui
                            .add_enabled_ui(entry.enabled, |ui| {
                                kit::list_row(
                                    ui,
                                    &t,
                                    None,
                                    &entry.label,
                                    Some(entry.detail.as_str()),
                                    row == state.selected,
                                )
                            })
                            .inner;
                        if row == state.selected && (down || up) {
                            row_response.scroll_to_me(None);
                        }
                        if row_response.clicked()
                            || (enter && row == state.selected && entry.enabled)
                        {
                            run = Some(entry.activation.clone());
                        }
                    }
                });
            (run, field.changed())
        },
    );
    let should_close = response.should_close();
    let (run, query_changed) = response.inner;
    if query_changed {
        state.visible = filter_entries(&state.entries, &state.query);
        state.selected = 0;
    }
    if run.is_some() {
        app.close_command_palette(ctx, run);
    } else if should_close {
        app.close_command_palette(ctx, None);
    }
}

impl ScriptCraftApp {
    pub(crate) fn toggle_command_palette(&mut self, ctx: &egui::Context) {
        if self.command_palette.open {
            self.close_command_palette(ctx, None);
        } else {
            self.open_command_palette(ctx);
        }
    }

    fn open_command_palette(&mut self, ctx: &egui::Context) {
        let projection = self.app_command_projection();
        let dynamic_elements = self.dynamic_element_menu_projection();
        let view = ViewMenuProjection {
            show_story_map: projection.story_map_visible,
            find_open: self.find.open,
            fullscreen: ctx.input(|input| input.viewport().fullscreen) == Some(true),
            ..ViewMenuProjection::default()
        };
        let entries = collect_entries(
            projection.availability,
            projection.say_undual,
            projection.invisibles_visible,
            projection.ruler_visible,
            view,
            &dynamic_elements,
        );
        let visible = filter_entries(&entries, "");
        let return_focus = self.view.surface_focused
            && self.root_document_view == RootDocumentView::Script
            && self.active_editor_surface == EditorSurface::Body;
        self.command_palette = CommandPaletteState {
            open: true,
            return_focus,
            entries,
            visible,
            ..Default::default()
        };
        self.smart_type_popup_state.reset();
        self.dismiss_smart_type_popup();
        self.view.surface_focused = false;
        self.title_view.view.surface_focused = false;
        self.view.drag_anchor = None;
        ctx.memory_mut(|memory| {
            if let Some(editor_id) = self.editor_surface_id {
                memory.surrender_focus(editor_id);
            }
            if let Some(editor_id) = self.title_editor_surface_id {
                memory.surrender_focus(editor_id);
            }
        });
        self.command_projection_cache = None;
        ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }

    pub(crate) fn close_command_palette(
        &mut self,
        ctx: &egui::Context,
        run: Option<MenuActivation>,
    ) {
        let return_focus = self.command_palette.return_focus;
        self.command_palette = CommandPaletteState::default();
        self.command_projection_cache = None;
        if return_focus {
            self.restore_editor_focus(ctx);
            self.view.surface_focused = true;
        }
        if let Some(activation) = run {
            self.pending_commands
                .enqueue_activation(activation, CommandOrigin::Menu);
        }
        ctx.request_repaint();
    }
}

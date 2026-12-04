use super::toolbar_items::{
    EnablementPolicy, IconSpec, ToolbarBehavior, ToolbarGraphic, ToolbarIconVariant,
    ToolbarItemSpec, ToolbarLayoutPolicy, ViewsAction, ViewsChoiceSpec, ALIGNMENT_GROUP_ICONS,
    STYLE_GROUP_ICONS, VIEWS_CHOICES,
};
use super::toolbar_layout::*;
use crate::app::ScriptCraftApp;
use crate::chrome::dynamic_controls::{focused_body_element_type_key, ElementChoice};
use crate::chrome::kit;
use crate::chrome::tokens::Tokens;
use crate::commands::AppCommandAvailability;
use crate::commands::{command_for_id, CommandInvocation};
use crate::presentation::material_font::MaterialIcon;
use eframe::egui::{self, *};
use scriptcraft_commands::{
    Command, CommandId, CommandOrigin, EditorSurface, ElementTypeValue, ParagraphAlignmentValue,
    TitleTextStyle,
};
use scriptcraft_model::formatted_text::{
    project_lit_styles, project_paragraph_alignment, project_style_at_caret, RunBoundaryAffinity,
    RunStyleFlags,
};
use scriptcraft_model::formatting::ParagraphAlignment;
use scriptcraft_model::ElementTypeKey;

fn element_change_command(key: ElementTypeKey) -> Command {
    Command::EditorElementChange {
        element_type: ElementTypeValue::from_key(key),
        surface: EditorSurface::Body,
    }
}

fn toolbar_icon(spec: IconSpec) -> MaterialIcon {
    if spec.variant == Some(ToolbarIconVariant::Filled) {
        spec.icon.filled()
    } else {
        spec.icon.outlined()
    }
}

fn overflow_item_row(ui: &mut egui::Ui, t: &Tokens, item: ToolbarItemSpec) -> egui::Response {
    let icon = match item.graphic {
        ToolbarGraphic::Icon(spec) => Some(toolbar_icon(spec)),
        _ => None,
    };
    kit::menu_row(
        ui,
        t,
        kit::MenuRow {
            icon,
            ..kit::MenuRow::new(item.label)
        },
    )
}

#[derive(Debug, Clone, Copy)]
enum ShowHideAction {
    Invisibles,
    Ruler,
    OutlineEditor,
}

impl ShowHideAction {
    fn command(self) -> Command {
        match self {
            Self::Invisibles => Command::ViewInvisiblesToggle,
            Self::Ruler => Command::ViewRulerToggle,
            Self::OutlineEditor => Command::ViewOutlineEditorToggle,
        }
    }
}

impl ScriptCraftApp {
    fn toolbar_item_selected(&self, item: ToolbarItemSpec) -> bool {
        match item.behavior {
            ToolbarBehavior::ScriptView(mode) => {
                self.root_document_view == crate::app::RootDocumentView::Script
                    && self.script_view_mode == mode
            }
            ToolbarBehavior::Action(CommandId::ViewBeatBoardShow) => {
                self.root_document_view == crate::app::RootDocumentView::BeatBoard
            }
            ToolbarBehavior::Action(CommandId::ViewNavigatorToggle) => {
                self.settings_store.navigator_visible()
            }
            ToolbarBehavior::Action(CommandId::ToolsWritingStatsOpen) => {
                self.writing_stats_window.is_some()
            }
            _ => false,
        }
    }

    pub(super) fn toolbar_tile(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        width: f32,
    ) {
        let ToolbarGraphic::Icon(spec) = item.graphic else {
            ui.add_space(width);
            return;
        };
        let selected = self.toolbar_item_selected(item);
        let response = ui
            .add_enabled_ui(item.enablement == EnablementPolicy::Enabled, |ui| {
                kit::toolbar_item(
                    ui,
                    t,
                    kit::ToolbarItem {
                        icon: toolbar_icon(spec),
                        label: item.label,
                        name: item.accessibility_name,
                        chevron: false,
                        selected,
                    },
                    width,
                )
            })
            .inner;
        if let Some(command) = toolbar_action_activation(item, response.clicked()) {
            self.dispatch_command(
                CommandInvocation::new(command, CommandOrigin::Toolbar),
                ui.ctx(),
            );
        }
    }

    fn show_hide_toolbar_item(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        width: f32,
        show_story_map: bool,
    ) {
        let ToolbarGraphic::IconDisclosure { primary, .. } = item.graphic else {
            ui.add_space(width);
            return;
        };
        let enabled = item.enablement == EnablementPolicy::Enabled;
        let name = self.show_hide_accessible_name(item, show_story_map);
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                kit::toolbar_item(
                    ui,
                    t,
                    kit::ToolbarItem {
                        icon: toolbar_icon(primary),
                        label: item.label,
                        name: &name,
                        chevron: true,
                        selected: false,
                    },
                    width,
                )
            })
            .inner;
        let mut chosen = None;
        kit::menu(t, &response, |ui| {
            chosen = self.show_hide_rows(ui, t, enabled, show_story_map);
        });

        if let Some(action) = chosen {
            self.dispatch_command(
                CommandInvocation::new(action.command(), CommandOrigin::Toolbar),
                ui.ctx(),
            );
        }
    }

    fn show_hide_accessible_name(&self, item: ToolbarItemSpec, show_story_map: bool) -> String {
        format!(
            "{}: {}; {}; {}",
            item.accessibility_name,
            self.ruler_action_label(),
            ScriptCraftApp::outline_editor_action_label(show_story_map),
            self.invisibles_action_label()
        )
    }

    fn show_hide_rows(
        &self,
        ui: &mut egui::Ui,
        t: &Tokens,
        enabled: bool,
        show_story_map: bool,
    ) -> Option<ShowHideAction> {
        let mut chosen = None;
        let rows = [
            (ShowHideAction::Ruler, self.ruler_action_label()),
            (
                ShowHideAction::OutlineEditor,
                ScriptCraftApp::outline_editor_action_label(show_story_map),
            ),
            (ShowHideAction::Invisibles, self.invisibles_action_label()),
        ];
        for (index, (action, label)) in rows.into_iter().enumerate() {
            if index == 2 {
                kit::menu_separator(ui, t);
            }
            let row = ui
                .add_enabled_ui(enabled, |ui| kit::menu_row(ui, t, kit::MenuRow::new(label)))
                .inner;
            if row.clicked() {
                chosen = Some(action);
                ui.close();
            }
        }
        chosen
    }

    fn views_choice_is_current(&self, choice: ViewsChoiceSpec) -> bool {
        match choice.action {
            Some(ViewsAction::ScriptMode(mode)) => {
                self.root_document_view == crate::app::RootDocumentView::Script
                    && self.script_view_mode == mode
            }
            Some(ViewsAction::BeatBoard) => {
                self.root_document_view == crate::app::RootDocumentView::BeatBoard
            }
            None => false,
        }
    }

    fn views_current_label(&self) -> &'static str {
        VIEWS_CHOICES
            .iter()
            .copied()
            .find(|choice| self.views_choice_is_current(*choice))
            .map_or("Script - Normal View", |choice| choice.label)
    }

    fn views_popup_contents(
        &self,
        ui: &mut egui::Ui,
        t: &Tokens,
        availability: AppCommandAvailability,
    ) -> Option<ViewsAction> {
        let mut chosen = None;
        for choice in VIEWS_CHOICES {
            let action = choice.action;
            let enabled =
                action.is_some_and(|action| availability.is_enabled(action.command().id()));
            let selected = self.views_choice_is_current(choice);
            let row = ui
                .add_enabled_ui(enabled, |ui| {
                    kit::menu_row(
                        ui,
                        t,
                        kit::MenuRow {
                            icon: Some(toolbar_icon(choice.icon)),
                            checked: Some(selected),
                            ..kit::MenuRow::new(choice.label)
                        },
                    )
                })
                .inner;
            if row.clicked() {
                chosen = action;
                ui.close();
            }
        }
        chosen
    }

    fn views_toolbar_item(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        width: f32,
        availability: AppCommandAvailability,
    ) {
        let ToolbarGraphic::IconDisclosure { primary, .. } = item.graphic else {
            ui.add_space(width);
            return;
        };
        let name = format!(
            "{}: {}",
            item.accessibility_name,
            self.views_current_label()
        );
        let response = ui
            .add_enabled_ui(item.enablement == EnablementPolicy::Enabled, |ui| {
                kit::toolbar_item(
                    ui,
                    t,
                    kit::ToolbarItem {
                        icon: toolbar_icon(primary),
                        label: item.label,
                        name: &name,
                        chevron: true,
                        selected: false,
                    },
                    width,
                )
            })
            .inner;
        let mut chosen = None;
        kit::menu(t, &response, |ui| {
            chosen = self.views_popup_contents(ui, t, availability);
        });
        if let Some(action) = chosen {
            self.dispatch_command(
                CommandInvocation::new(action.command(), CommandOrigin::Toolbar),
                ui.ctx(),
            );
        }
    }

    fn selected_editor_state(
        &self,
        surface: EditorSurface,
    ) -> (RunStyleFlags, Option<ParagraphAlignment>) {
        if self.root_document_view == crate::app::RootDocumentView::BeatBoard
            && surface == EditorSurface::Body
        {
            use scriptcraft_session::editing::{BeatSelection, BeatTextField};
            let typing = self.session.beat_typing_style();
            let BeatSelection::Text {
                card,
                field: BeatTextField::Body,
                anchor,
                focus,
            } = self.session.beat_selection()
            else {
                return (RunStyleFlags::default(), None);
            };
            let Some(card) = self
                .session
                .project()
                .beat_board()
                .cards
                .iter()
                .find(|item| &item.id == card)
            else {
                return (RunStyleFlags::default(), None);
            };
            let (start, end) = if anchor <= focus {
                (*anchor, *focus)
            } else {
                (*focus, *anchor)
            };
            if start == end {
                let Some(paragraph) = card.paragraphs.get(start.paragraph) else {
                    return (typing, None);
                };
                let styles = project_style_at_caret(
                    &paragraph.text,
                    &paragraph.runs,
                    start.offset,
                    RunBoundaryAffinity::Right,
                    typing,
                )
                .unwrap_or(typing);
                return (styles, None);
            }
            let mut styles = RunStyleFlags::default();
            for index in start.paragraph..=end.paragraph {
                let Some(paragraph) = card.paragraphs.get(index) else {
                    continue;
                };
                let range = (if index == start.paragraph {
                    start.offset
                } else {
                    0
                })..(if index == end.paragraph {
                    end.offset
                } else {
                    paragraph.text.len()
                });
                if let Ok(projected) =
                    project_lit_styles(&paragraph.text, &paragraph.runs, range, typing)
                {
                    styles = style_union(styles, projected);
                }
            }
            return (styles, None);
        }
        let project = self.session.project();
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        let typing = match surface {
            EditorSurface::Body => self.session.body_typing_style(),
            EditorSurface::TitlePage => self.session.title_typing_style(),
        };
        let (start, end) = selection.ordered();
        let style = if start == end {
            let paragraph = match surface {
                EditorSurface::Body => project
                    .elements
                    .get(start.element)
                    .map(|element| (&element.text, &element.runs)),
                EditorSurface::TitlePage => project
                    .title_page
                    .get(start.element)
                    .map(|paragraph| (&paragraph.text, &paragraph.runs)),
            };
            paragraph
                .and_then(|(text, runs)| {
                    project_style_at_caret(
                        text,
                        runs,
                        start.offset,
                        RunBoundaryAffinity::Right,
                        typing,
                    )
                    .ok()
                })
                .unwrap_or(typing)
        } else {
            let mut projected = RunStyleFlags::default();
            for index in start.element..=end.element {
                let paragraph = match surface {
                    EditorSurface::Body => project
                        .elements
                        .get(index)
                        .map(|element| (&element.text, &element.runs)),
                    EditorSurface::TitlePage => project
                        .title_page
                        .get(index)
                        .map(|paragraph| (&paragraph.text, &paragraph.runs)),
                };
                let Some((text, runs)) = paragraph else {
                    continue;
                };
                let range_start = if index == start.element {
                    start.offset
                } else {
                    0
                };
                let range_end = if index == end.element {
                    end.offset
                } else {
                    text.len()
                };
                if range_start >= range_end {
                    continue;
                }
                if let Ok(flags) = project_lit_styles(text, runs, range_start..range_end, typing) {
                    projected = style_union(projected, flags);
                }
            }
            projected
        };

        let first_paragraph = start.element;
        let last_paragraph = if start == end {
            start.element
        } else {
            end.element
        };
        let alignments = (first_paragraph..=last_paragraph)
            .map(|index| match surface {
                EditorSurface::Body => project.elements.get(index).map(|element| {
                    let default = project
                        .element_definitions()
                        .get(&element.element_type())
                        .map(|definition| definition.paragraph.alignment)
                        .unwrap_or(ParagraphAlignment::Left);
                    let source = project
                        .preservation
                        .as_ref()
                        .map(|preservation| preservation.source_layout_settings());
                    let source_direct = source.and_then(|settings| {
                        settings
                            .direct_paragraph_spec(&element.id)
                            .paragraph
                            .alignment
                    });
                    let semantic_direct = project
                        .direct_paragraph_overrides
                        .get(&element.id)
                        .and_then(|overrides| overrides.paragraph.alignment);
                    semantic_direct.or(source_direct).unwrap_or(default)
                }),
                EditorSurface::TitlePage => project.title_page.get(index).map(|paragraph| {
                    paragraph
                        .formatting
                        .alignment
                        .map(ParagraphAlignment::from)
                        .unwrap_or(ParagraphAlignment::Left)
                }),
            })
            .collect::<Vec<_>>();
        let alignment = project_paragraph_alignment(&alignments).alignment;
        (style, alignment)
    }

    fn dispatch_formatting_choice(
        &mut self,
        choice: FormattingChoice,
        surface: EditorSurface,
        ctx: &egui::Context,
    ) {
        self.dispatch_command(
            CommandInvocation::new(
                formatting_choice_command(choice, surface),
                CommandOrigin::Toolbar,
            ),
            ctx,
        );
    }

    fn formatting_inline_group_button(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        width: f32,
        surface: EditorSurface,
    ) {
        let beat_target = self.root_document_view == crate::app::RootDocumentView::BeatBoard
            && surface == EditorSurface::Body;
        let enabled = if beat_target {
            matches!(item.behavior, ToolbarBehavior::StylesInlineGroup)
                && self.app_command_availability().beat_formatting
        } else {
            item.enablement == EnablementPolicy::Enabled
        };
        let (styles, alignment) = self.selected_editor_state(surface);
        let style_choices = matches!(item.behavior, ToolbarBehavior::StylesInlineGroup);
        let choices = if style_choices {
            &STYLE_CHOICES[..]
        } else {
            &ALIGNMENT_CHOICES[..]
        };
        let cells = choices
            .iter()
            .map(|choice| kit::ToolbarChoice {
                icon: toolbar_icon(choice.icon),
                name: choice.label,
                selected: formatting_choice_active(choice.choice, styles, alignment),
            })
            .collect::<Vec<_>>();
        let clicked = ui
            .add_enabled_ui(enabled, |ui| {
                kit::toolbar_group(ui, t, item.label, &cells, width)
            })
            .inner;
        if let Some(index) = clicked {
            self.dispatch_formatting_choice(choices[index].choice, surface, ui.ctx());
        }
    }

    fn formatting_overflow_submenu(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        surface: EditorSurface,
    ) {
        let beat_target = self.root_document_view == crate::app::RootDocumentView::BeatBoard
            && surface == EditorSurface::Body;
        let (styles, alignment) = self.selected_editor_state(surface);
        let choices = if matches!(item.behavior, ToolbarBehavior::StylesInlineGroup) {
            &STYLE_CHOICES[..]
        } else {
            &ALIGNMENT_CHOICES[..]
        };
        let beat_style_enabled = !beat_target
            || (matches!(item.behavior, ToolbarBehavior::StylesInlineGroup)
                && self.app_command_availability().beat_formatting);
        let mut chosen = None;
        ui.add_enabled_ui(
            beat_style_enabled && item.enablement == EnablementPolicy::Enabled,
            |ui| {
                kit::submenu(ui, t, kit::MenuRow::new(item.label), |ui| {
                    for choice in choices.iter().copied() {
                        let row = kit::MenuRow {
                            icon: Some(toolbar_icon(choice.icon)),
                            checked: Some(formatting_choice_active(
                                choice.choice,
                                styles,
                                alignment,
                            )),
                            ..kit::MenuRow::new(choice.label)
                        };
                        if kit::menu_row(ui, t, row).clicked() {
                            chosen = Some(choice.choice);
                            ui.close();
                        }
                    }
                })
            },
        );
        if let Some(choice) = chosen {
            self.dispatch_formatting_choice(choice, surface, ui.ctx());
        }
    }

    pub(super) fn focused_element_type_key(&self) -> Option<ElementTypeKey> {
        focused_body_element_type_key(
            self.session.project(),
            self.session.selection().focus.element,
        )
    }

    pub(super) fn change_element_type_from_toolbar(
        &mut self,
        key: ElementTypeKey,
        ctx: &egui::Context,
    ) {
        self.dispatch_command(
            CommandInvocation::new(element_change_command(key), CommandOrigin::Toolbar),
            ctx,
        );
    }

    pub(super) fn elements_toolbar_item(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        item: ToolbarItemSpec,
        width: f32,
        choices: &[ElementChoice],
    ) {
        let selected_key = self.focused_element_type_key();
        let value = selected_key.as_ref().map_or("", ElementTypeKey::as_str);
        let name = selected_key
            .as_ref()
            .map(|key| format!("{}: {}", item.accessibility_name, key.as_str()))
            .unwrap_or_else(|| item.accessibility_name.to_owned());
        let response = kit::toolbar_select(ui, t, item.label, value, &name, width);
        let mut chosen = None;
        kit::menu(t, &response, |ui| {
            egui::ScrollArea::vertical()
                .max_height(t.size.row * 14.0)
                .show(ui, |ui| {
                    for choice in choices {
                        let row = kit::MenuRow {
                            checked: Some(selected_key.as_ref() == Some(&choice.key)),
                            ..kit::MenuRow::new(choice.label())
                        };
                        if kit::menu_row(ui, t, row).clicked() {
                            chosen = Some(choice.key.clone());
                            ui.close();
                        }
                    }
                });
        });
        if let Some(key) = chosen.filter(|key| Some(key) != selected_key.as_ref()) {
            self.change_element_type_from_toolbar(key, ui.ctx());
        }
    }

    pub(super) fn toolbar_overflow_menu(
        &mut self,
        ui: &mut egui::Ui,
        t: &Tokens,
        indicator: ToolbarItemSpec,
        items: &[ToolbarItemSpec],
        surface: EditorSurface,
        choices: &[ElementChoice],
    ) {
        let ToolbarGraphic::Icon(icon) = indicator.graphic else {
            return;
        };
        let mut chosen_action = None;
        let mut chosen_element_type = None;
        let mut chosen_show_hide_action = None;
        let mut chosen_views_action = None;
        let availability = self.app_command_availability();
        let anchor = kit::icon_button(
            ui,
            t,
            toolbar_icon(icon),
            indicator.accessibility_name,
            false,
        );
        kit::menu(t, &anchor, |ui| {
            for item in items.iter().copied() {
                let enabled = item.enablement == EnablementPolicy::Enabled;
                match item.behavior {
                    ToolbarBehavior::Action(action) => {
                        let row = ui
                            .add_enabled_ui(enabled, |ui| overflow_item_row(ui, t, item))
                            .inner;
                        if row.clicked() {
                            chosen_action = Some(action);
                            ui.close();
                        }
                    }
                    ToolbarBehavior::ScriptView(mode) => {
                        let row = ui
                            .add_enabled_ui(enabled, |ui| overflow_item_row(ui, t, item))
                            .inner;
                        if row.clicked() {
                            chosen_views_action = Some(ViewsAction::ScriptMode(mode));
                            ui.close();
                        }
                    }
                    ToolbarBehavior::ElementsRoleDropdown => {
                        let selected_key = self.focused_element_type_key();
                        kit::submenu(ui, t, kit::MenuRow::new(item.label), |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(t.size.row * 14.0)
                                .show(ui, |ui| {
                                    for choice in choices {
                                        let row = kit::MenuRow {
                                            checked: Some(
                                                selected_key.as_ref() == Some(&choice.key),
                                            ),
                                            ..kit::MenuRow::new(choice.label())
                                        };
                                        if kit::menu_row(ui, t, row).clicked() {
                                            chosen_element_type = Some(choice.key.clone());
                                            ui.close();
                                        }
                                    }
                                });
                        });
                    }
                    ToolbarBehavior::ShowHideDropdown => {
                        ui.add_enabled_ui(enabled, |ui| {
                            kit::submenu(ui, t, kit::MenuRow::new(item.label), |ui| {
                                chosen_show_hide_action = self.show_hide_rows(
                                    ui,
                                    t,
                                    enabled,
                                    availability.story_map_visible,
                                );
                            });
                        });
                    }
                    ToolbarBehavior::ViewsDropdown => {
                        ui.add_enabled_ui(enabled, |ui| {
                            kit::submenu(ui, t, kit::MenuRow::new(item.label), |ui| {
                                chosen_views_action =
                                    self.views_popup_contents(ui, t, availability);
                            });
                        });
                    }
                    ToolbarBehavior::StylesInlineGroup | ToolbarBehavior::AlignmentInlineGroup => {
                        if enabled {
                            self.formatting_overflow_submenu(ui, t, item, surface);
                        } else {
                            ui.add_enabled_ui(false, |ui| {
                                kit::menu_row(ui, t, kit::MenuRow::new(item.label))
                            });
                        }
                    }
                    ToolbarBehavior::None if !enabled => {
                        ui.add_enabled_ui(false, |ui| overflow_item_row(ui, t, item));
                    }
                    ToolbarBehavior::None | ToolbarBehavior::OverflowMenu => {}
                }
            }
        });
        if let Some(action) = chosen_action {
            if let Some(command) = command_for_id(action) {
                self.dispatch_command(
                    CommandInvocation::new(command, CommandOrigin::Toolbar),
                    ui.ctx(),
                );
            }
        }
        if let Some(action) = chosen_show_hide_action {
            self.dispatch_command(
                CommandInvocation::new(action.command(), CommandOrigin::Toolbar),
                ui.ctx(),
            );
        }
        if let Some(action) = chosen_views_action {
            self.dispatch_command(
                CommandInvocation::new(action.command(), CommandOrigin::Toolbar),
                ui.ctx(),
            );
        }
        if let Some(key) = chosen_element_type {
            self.change_element_type_from_toolbar(key, ui.ctx());
        }
    }

    pub(crate) fn toolbar(&mut self, ui: &mut egui::Ui) {
        self.toolbar_for_surface(ui, EditorSurface::Body, false);
    }

    pub(crate) fn toolbar_for_surface(
        &mut self,
        ui: &mut egui::Ui,
        surface: EditorSurface,
        title_page_toolbar: bool,
    ) {
        let t = self.tokens.clone();
        let vertical_item_spacing = ui.spacing().item_spacing.y;
        let content_rect = ui.available_rect_before_wrap();
        let row_left = ui.cursor().left();
        let available_width =
            toolbar_actual_available_width(content_rect, ui.clip_rect(), row_left);
        let availability = self.app_command_availability();
        let configured_items = if title_page_toolbar {
            self.configured_toolbars.title_page_items()
        } else {
            self.configured_toolbars.main_items()
        };
        let toolbar_items = toolbar_items_for(configured_items, availability);
        let element_choices = self.refresh_dynamic_controls().choices.clone();
        let allocation = allocate_toolbar(&toolbar_items, available_width, |item| {
            toolbar_item_width(ui, &t, item)
        });
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.add_space(kit::TOOLBAR_PADDING);
            ui.allocate_ui_with_layout(
                Vec2::new(allocation.row_width, kit::TOOLBAR_TILE_HEIGHT),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.y = vertical_item_spacing;
                    ui.add_space(TOOLBAR_ROW_PADDING);
                    let mut first = true;
                    for (index, (item, width)) in allocation.visible.iter().copied().enumerate() {
                        if !first {
                            ui.add_space(t.space.xs);
                        }
                        first = false;
                        ui.push_id((index, item.id), |ui| match item.behavior {
                            ToolbarBehavior::Action(_) | ToolbarBehavior::ScriptView(_) => {
                                self.toolbar_tile(ui, &t, item, width)
                            }
                            ToolbarBehavior::ElementsRoleDropdown => {
                                self.elements_toolbar_item(ui, &t, item, width, &element_choices)
                            }
                            ToolbarBehavior::ShowHideDropdown => self.show_hide_toolbar_item(
                                ui,
                                &t,
                                item,
                                width,
                                availability.story_map_visible,
                            ),
                            ToolbarBehavior::ViewsDropdown => {
                                self.views_toolbar_item(ui, &t, item, width, availability)
                            }
                            ToolbarBehavior::StylesInlineGroup
                            | ToolbarBehavior::AlignmentInlineGroup => {
                                self.formatting_inline_group_button(ui, &t, item, width, surface)
                            }
                            ToolbarBehavior::None | ToolbarBehavior::OverflowMenu => {
                                if matches!(
                                    item.layout,
                                    ToolbarLayoutPolicy::FixedSpace(_)
                                        | ToolbarLayoutPolicy::FlexibleSpace
                                ) {
                                    ui.add_space(width);
                                } else {
                                    self.toolbar_tile(ui, &t, item, width);
                                }
                            }
                        });
                    }
                    if let Some(indicator) = allocation
                        .overflow_indicator
                        .filter(|_| !allocation.overflow.is_empty())
                    {
                        if !first {
                            ui.add_space(t.space.xs);
                        }
                        ui.allocate_ui_with_layout(
                            Vec2::new(allocation.overflow_width, kit::TOOLBAR_TILE_HEIGHT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                self.toolbar_overflow_menu(
                                    ui,
                                    &t,
                                    indicator,
                                    &allocation.overflow,
                                    surface,
                                    &element_choices,
                                )
                            },
                        );
                    }
                    ui.add_space(TOOLBAR_ROW_PADDING);
                },
            );
            ui.add_space(kit::TOOLBAR_PADDING);
        });
        let toolbar_rect = ui.max_rect().intersect(ui.clip_rect());
        let y = toolbar_rect.bottom() - 0.5;
        ui.painter().line_segment(
            [
                egui::pos2(toolbar_rect.left(), y),
                egui::pos2(toolbar_rect.right(), y),
            ],
            egui::Stroke::new(t.stroke.thin, t.colors.bar_border),
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FormattingChoice {
    Style(TitleTextStyle),
    Alignment(ParagraphAlignmentValue),
}

fn formatting_choice_command(choice: FormattingChoice, surface: EditorSurface) -> Command {
    match choice {
        FormattingChoice::Style(style) => Command::EditorStyleToggle { surface, style },
        FormattingChoice::Alignment(alignment) => {
            Command::EditorAlignmentSet { surface, alignment }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct FormattingChoiceSpec {
    choice: FormattingChoice,
    label: &'static str,
    pub(super) icon: IconSpec,
}

const STYLE_CHOICES: [FormattingChoiceSpec; 5] = [
    FormattingChoiceSpec {
        choice: FormattingChoice::Style(TitleTextStyle::Bold),
        label: "Bold",
        icon: STYLE_GROUP_ICONS[0],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Style(TitleTextStyle::Italics),
        label: "Italics",
        icon: STYLE_GROUP_ICONS[1],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Style(TitleTextStyle::Underline),
        label: "Underline",
        icon: STYLE_GROUP_ICONS[2],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Style(TitleTextStyle::AllCaps),
        label: "AllCaps",
        icon: STYLE_GROUP_ICONS[3],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Style(TitleTextStyle::Strikethrough),
        label: "Strikethrough",
        icon: STYLE_GROUP_ICONS[4],
    },
];

const ALIGNMENT_CHOICES: [FormattingChoiceSpec; 4] = [
    FormattingChoiceSpec {
        choice: FormattingChoice::Alignment(ParagraphAlignmentValue::Left),
        label: "Left",
        icon: ALIGNMENT_GROUP_ICONS[0],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Alignment(ParagraphAlignmentValue::Center),
        label: "Center",
        icon: ALIGNMENT_GROUP_ICONS[1],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Alignment(ParagraphAlignmentValue::Right),
        label: "Right",
        icon: ALIGNMENT_GROUP_ICONS[2],
    },
    FormattingChoiceSpec {
        choice: FormattingChoice::Alignment(ParagraphAlignmentValue::Justified),
        label: "Justified",
        icon: ALIGNMENT_GROUP_ICONS[3],
    },
];

fn style_union(left: RunStyleFlags, right: RunStyleFlags) -> RunStyleFlags {
    RunStyleFlags {
        bold: left.bold || right.bold,
        italics: left.italics || right.italics,
        underline: left.underline || right.underline,
        all_caps: left.all_caps || right.all_caps,
        strikethrough: left.strikethrough || right.strikethrough,
    }
}

fn formatting_choice_active(
    choice: FormattingChoice,
    styles: RunStyleFlags,
    alignment: Option<ParagraphAlignment>,
) -> bool {
    match choice {
        FormattingChoice::Style(style) => match style {
            TitleTextStyle::Bold => styles.bold,
            TitleTextStyle::Italics => styles.italics,
            TitleTextStyle::Underline => styles.underline,
            TitleTextStyle::AllCaps => styles.all_caps,
            TitleTextStyle::Strikethrough => styles.strikethrough,
        },
        FormattingChoice::Alignment(value) => alignment == Some(value.as_core()),
    }
}

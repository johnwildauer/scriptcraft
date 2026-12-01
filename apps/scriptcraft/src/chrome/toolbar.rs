use super::formatting_menu::ordered_positions;
use super::toolbar_items::{
    EnablementPolicy, IconSpec, ToolbarBehavior, ToolbarGraphic, ToolbarItemSpec,
    ToolbarLayoutPolicy, ViewsAction, ViewsChoiceSpec, ALIGNMENT_GROUP_ICONS, STYLE_GROUP_ICONS,
    VIEWS_CHOICES,
};
use super::toolbar_layout::*;
use crate::app::ScriptCraftApp;
use crate::chrome::dynamic_controls::{focused_body_element_type_key, ElementChoice};
use crate::commands::AppCommandAvailability;
use crate::commands::{command_for_id, CommandInvocation};
use eframe::egui::{self, *};
use egui_material_icons::icons::ICON_CHECK;
use scriptcraft_commands::{
    Command, CommandOrigin, EditorSurface, ElementTypeValue, ParagraphAlignmentValue,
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
    pub(super) fn toolbar_action_button(
        &mut self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        width: f32,
        presentation: ToolbarPresentationMetrics,
    ) {
        let palette = self.theme_palette.toolbar;
        let group_height = toolbar_item_group_height(ui.style());
        let (id, rect) = ui.allocate_space(Vec2::new(width, group_height));
        let icon_control_size = Vec2::splat(presentation.icon_control_size);
        let icon_control_rect = toolbar_icon_control_rect(rect, icon_control_size);
        let icon_rect = toolbar_icon_hover_rect(icon_control_rect, TOOLBAR_ICON_HOVER_PADDING);
        let enabled = toolbar_action_enabled(item);
        let response = ui
            .interact(icon_rect, id.with("icon"), toolbar_action_sense(enabled))
            .on_hover_cursor(egui::CursorIcon::Default);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                enabled,
                item.accessibility_name.to_owned(),
            )
        });
        let fill = if enabled {
            toolbar_action_fill(ui.style(), enabled, response.hovered())
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(icon_rect, 2.0, fill);
        }
        let body_font = presentation.font_id();
        paint_toolbar_graphic(ui, icon_control_rect.center(), item.graphic, item, palette);
        if item.caption_visible {
            let label_color = if enabled {
                toolbar_presentation::enabled_foreground(ui, item, None)
            } else {
                toolbar_presentation::disabled_caption_foreground(item, palette)
            };
            let label_galley =
                ui.painter()
                    .layout_no_wrap(item.label.to_owned(), body_font, label_color);
            let caption_rect = toolbar_caption_rect(
                rect,
                icon_control_rect.height(),
                TOOLBAR_CONTROL_CAPTION_GAP,
            );
            let label_center = egui::pos2(caption_rect.center().x, caption_rect.center().y);
            paint_toolbar_galley_with_color(
                ui,
                label_center - label_galley.size() / 2.0,
                label_galley,
                label_color,
            );
        }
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
        item: ToolbarItemSpec,
        width: f32,
        presentation: ToolbarPresentationMetrics,
        show_story_map: bool,
    ) {
        let palette = self.theme_palette.toolbar;
        let group_height = toolbar_item_group_height(ui.style());
        let (id, rect) = ui.allocate_space(Vec2::new(width, group_height));
        let icon_control_size = Vec2::splat(presentation.icon_control_size);
        let icon_control_rect = toolbar_icon_control_rect(rect, icon_control_size);
        let icon_rect = toolbar_icon_hover_rect(icon_control_rect, TOOLBAR_ICON_HOVER_PADDING);
        let enabled = item.enablement == EnablementPolicy::Enabled;
        let response = ui
            .interact(
                icon_rect,
                id.with("invisibles-dropdown"),
                toolbar_action_sense(enabled),
            )
            .on_hover_cursor(toolbar_cursor_icon());
        let accessible_name = self.show_hide_accessible_name(item, show_story_map);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, accessible_name.clone())
        });
        let fill = if enabled {
            toolbar_action_fill(ui.style(), enabled, response.hovered())
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(icon_rect, 2.0, fill);
        }
        paint_toolbar_graphic(ui, icon_control_rect.center(), item.graphic, item, palette);
        if item.caption_visible {
            let label_color = if enabled {
                toolbar_presentation::enabled_foreground(ui, item, None)
            } else {
                toolbar_presentation::disabled_caption_foreground(item, palette)
            };
            let label_galley = ui.painter().layout_no_wrap(
                item.label.to_owned(),
                presentation.font_id(),
                label_color,
            );
            let caption_rect = toolbar_caption_rect(
                rect,
                icon_control_rect.height(),
                TOOLBAR_CONTROL_CAPTION_GAP,
            );
            let label_center = egui::pos2(caption_rect.center().x, caption_rect.center().y);
            paint_toolbar_galley_with_color(
                ui,
                label_center - label_galley.size() / 2.0,
                label_galley,
                label_color,
            );
        }

        let keyboard_activated = response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            });
        let activated = enabled && (response.clicked() || keyboard_activated);
        let mut chosen = None;
        egui::Popup::menu(&response)
            .open_memory(activated.then_some(egui::SetOpenCommand::Toggle))
            .show(|ui| {
                chosen = self.show_hide_rows(ui, enabled, show_story_map);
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
                ui.add(egui::Separator::default().spacing(4.0).horizontal());
            }
            let row = ui.add_enabled(enabled, egui::Button::new(label));
            row.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
            if row.clicked() && enabled {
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

    fn views_row(
        &self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        choice: ViewsChoiceSpec,
        availability: AppCommandAvailability,
        content_width: f32,
    ) -> Option<ViewsAction> {
        let action = choice.action;
        let enabled = action.is_some_and(|action| availability.is_enabled(action.command().id()));
        let selected = self.views_choice_is_current(choice);
        let (id, rect) = ui.allocate_space(Vec2::new(content_width, VIEWS_ROW_HEIGHT));
        let response = ui
            .interact(
                rect,
                id.with(("views-choice", choice.id)),
                if enabled {
                    Sense::click()
                } else {
                    Sense::empty()
                },
            )
            .on_hover_cursor(if enabled {
                toolbar_cursor_icon()
            } else {
                egui::CursorIcon::Default
            });
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                enabled,
                selected,
                choice.label.to_owned(),
            )
        });

        let fill = if enabled && response.is_pointer_button_down_on() {
            self.theme_palette.toolbar.pressed_fill
        } else if enabled && selected {
            self.theme_palette.toolbar.selected_fill
        } else if enabled && response.hovered() {
            self.theme_palette.toolbar.hover_fill
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(rect, 2.0, fill);
        }

        let palette = self.theme_palette.toolbar;
        let check_slot_left = rect.left() + VIEWS_ROW_HORIZONTAL_PADDING;
        let icon_tile_left = check_slot_left + VIEWS_CHECK_SLOT_WIDTH + VIEWS_ROW_COLUMN_GAP;
        let icon_center = egui::pos2(icon_tile_left + VIEWS_ICON_TILE_SIZE * 0.5, rect.center().y);
        if selected {
            paint_toolbar_icon_with_enablement(
                ui,
                egui::pos2(
                    check_slot_left + VIEWS_CHECK_SLOT_WIDTH * 0.5,
                    rect.center().y,
                ),
                IconSpec {
                    point_size: Some(VIEWS_CHECK_SIZE),
                    ..IconSpec::new(ICON_CHECK)
                },
                item,
                palette,
                enabled,
            );
        }
        paint_toolbar_icon_with_enablement(ui, icon_center, choice.icon, item, palette, enabled);
        let label_color = if enabled {
            toolbar_presentation::enabled_foreground(ui, item, None)
        } else {
            toolbar_presentation::disabled_caption_foreground(item, palette)
        };
        let label = ui.painter().layout_no_wrap(
            choice.label.to_owned(),
            FontId::proportional(VIEWS_ROW_LABEL_SIZE),
            label_color,
        );
        let label_left = icon_tile_left + VIEWS_ICON_TILE_SIZE + VIEWS_ROW_COLUMN_GAP;
        paint_toolbar_galley_with_color(
            ui,
            egui::pos2(label_left, rect.center().y - label.size().y * 0.5),
            label,
            label_color,
        );

        let keyboard_activated = enabled
            && response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            });
        (enabled && (response.clicked() || keyboard_activated))
            .then_some(action)
            .flatten()
    }

    fn views_popup_rows(
        &self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        availability: AppCommandAvailability,
        content_width: f32,
    ) -> Option<ViewsAction> {
        let mut chosen = None;
        for (index, choice) in VIEWS_CHOICES.iter().copied().enumerate() {
            if index != 0 {
                ui.add_space(VIEWS_ROW_GAP);
            }
            if let Some(action) = self.views_row(ui, item, choice, availability, content_width) {
                chosen = Some(action);
                ui.close();
            }
        }
        chosen
    }

    fn views_popup_contents(
        &self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        availability: AppCommandAvailability,
    ) -> Option<ViewsAction> {
        let metrics = views_popup_metrics(ui);
        ui.set_min_width(metrics.content_width);
        ui.set_max_width(metrics.content_width);
        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
        ui.spacing_mut().item_spacing.y = 0.0;
        if metrics.desired_content_height <= metrics.available_content_height {
            self.views_popup_rows(ui, item, availability, metrics.content_width)
        } else {
            let mut chosen = None;
            egui::ScrollArea::vertical()
                .max_height(metrics.available_content_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_min_width(metrics.content_width);
                    ui.set_max_width(metrics.content_width);
                    chosen = self.views_popup_rows(ui, item, availability, metrics.content_width);
                });
            chosen
        }
    }

    fn views_toolbar_item(
        &mut self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        width: f32,
        presentation: ToolbarPresentationMetrics,
        availability: AppCommandAvailability,
    ) {
        let palette = self.theme_palette.toolbar;
        let group_height = toolbar_item_group_height(ui.style());
        let (id, rect) = ui.allocate_space(Vec2::new(width, group_height));
        let icon_control_size = Vec2::splat(presentation.icon_control_size);
        let icon_control_rect = toolbar_icon_control_rect(rect, icon_control_size);
        let icon_rect = toolbar_icon_hover_rect(icon_control_rect, TOOLBAR_ICON_HOVER_PADDING);
        let enabled = item.enablement == EnablementPolicy::Enabled;
        let response = ui
            .interact(
                icon_rect,
                id.with("views-dropdown"),
                toolbar_action_sense(enabled),
            )
            .on_hover_cursor(if enabled {
                toolbar_cursor_icon()
            } else {
                egui::CursorIcon::Default
            });
        let accessible_name = format!(
            "{}: {}",
            item.accessibility_name,
            self.views_current_label()
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, accessible_name.clone())
        });
        let fill = if enabled {
            toolbar_action_fill(ui.style(), enabled, response.hovered())
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(icon_rect, 2.0, fill);
        }
        paint_toolbar_graphic(ui, icon_control_rect.center(), item.graphic, item, palette);
        if item.caption_visible {
            let label_color = if enabled {
                toolbar_presentation::enabled_foreground(ui, item, None)
            } else {
                toolbar_presentation::disabled_caption_foreground(item, palette)
            };
            let label = ui.painter().layout_no_wrap(
                item.label.to_owned(),
                presentation.font_id(),
                label_color,
            );
            let caption_rect = toolbar_caption_rect(
                rect,
                icon_control_rect.height(),
                TOOLBAR_CONTROL_CAPTION_GAP,
            );
            paint_toolbar_galley_with_color(
                ui,
                egui::pos2(
                    caption_rect.center().x - label.size().x * 0.5,
                    caption_rect.center().y - label.size().y * 0.5,
                ),
                label,
                label_color,
            );
        }

        let keyboard_activated = enabled
            && response.has_focus()
            && ui.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            });
        let activated = enabled && (response.clicked() || keyboard_activated);
        let mut chosen = None;
        egui::Popup::menu(&response)
            .open_memory(activated.then_some(egui::SetOpenCommand::Toggle))
            .show(|ui| {
                chosen = self.views_popup_contents(ui, item, availability);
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
        let (start, end) = ordered_positions(selection);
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
                    let source_direct = source
                        .map(|settings| {
                            settings
                                .direct_paragraph_spec(&element.id)
                                .paragraph
                                .alignment
                        })
                        .flatten();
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

    fn formatting_choice_row(
        &self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        choice: FormattingChoiceSpec,
        active: bool,
        enabled: bool,
    ) -> bool {
        const ROW_HEIGHT: f32 = 28.0;
        const ICON_SIZE: f32 = 18.0;
        let row_width = (ui.available_width() - 4.0).max(120.0);
        let response = ui.add_enabled(
            enabled,
            egui::Button::new("")
                .frame(false)
                .min_size(Vec2::new(row_width, ROW_HEIGHT)),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, choice.label.to_owned())
        });
        let response = response.on_hover_cursor(toolbar_cursor_icon());
        let fill = toolbar_group_fill(ui.style(), active || response.hovered());
        if fill != Color32::TRANSPARENT {
            ui.painter().rect_filled(response.rect, 2.0, fill);
        }
        let center = egui::pos2(
            response.rect.left() + ui.spacing().button_padding.x + ICON_SIZE / 2.0,
            response.rect.center().y,
        );
        paint_toolbar_icon(ui, center, choice.icon, item, self.theme_palette.toolbar);
        let label_color = toolbar_presentation::enabled_foreground(ui, item, None);
        let label = ui.painter().layout_no_wrap(
            choice.label.to_owned(),
            FontId::proportional(13.0),
            label_color,
        );
        paint_toolbar_galley_with_color(
            ui,
            egui::pos2(
                center.x + ICON_SIZE / 2.0 + 8.0,
                response.rect.center().y - label.size().y / 2.0,
            ),
            label,
            label_color,
        );
        response.clicked()
    }

    fn formatting_inline_group_button(
        &mut self,
        ui: &mut egui::Ui,
        item: ToolbarItemSpec,
        width: f32,
        presentation: ToolbarPresentationMetrics,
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
        let group_height = toolbar_item_group_height(ui.style());
        let group_id = ui.id().with(item.id);
        let (_layout_id, group_rect) = ui.allocate_space(Vec2::new(width, group_height));
        let geometry = formatting_group_geometry(
            group_rect,
            choices,
            presentation.icon_control_size,
            TOOLBAR_CONTROL_CAPTION_GAP,
        );
        let mut chosen = None;
        for (index, choice) in choices.iter().copied().enumerate() {
            let active = formatting_choice_active(choice.choice, styles, alignment);
            let response = ui
                .interact(
                    geometry.interaction_rects[index],
                    group_id.with(("formatting-choice", choice.label)),
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                )
                .on_hover_cursor(if enabled {
                    toolbar_cursor_icon()
                } else {
                    egui::CursorIcon::Default
                });
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    enabled,
                    active,
                    choice.label.to_owned(),
                )
            });
            let fill = formatting_choice_fill(
                enabled,
                active,
                response.hovered(),
                response.is_pointer_button_down_on(),
                self.theme_palette.toolbar,
            );
            if fill != Color32::TRANSPARENT {
                ui.painter().rect_filled(response.rect, 2.0, fill);
            }
            paint_toolbar_icon(
                ui,
                geometry.icon_centers[index],
                choice.icon,
                item,
                self.theme_palette.toolbar,
            );
            let keyboard_activated = response.has_focus()
                && ui.input(|input| {
                    input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
                });
            if response.clicked() || keyboard_activated {
                chosen = Some(choice.choice);
            }
        }
        paint_formatting_group_separators(ui, &geometry, self.theme_palette.toolbar);
        if item.caption_visible {
            let caption = ui.painter().layout_no_wrap(
                item.label.to_owned(),
                presentation.font_id(),
                toolbar_presentation::enabled_foreground(ui, item, None),
            );
            paint_toolbar_galley_with_color(
                ui,
                geometry.caption_rect.center() - caption.size() / 2.0,
                caption,
                toolbar_presentation::enabled_foreground(ui, item, None),
            );
        }
        if let Some(choice) = chosen {
            self.dispatch_formatting_choice(choice, surface, ui.ctx());
        }
    }

    fn formatting_overflow_submenu(
        &mut self,
        ui: &mut egui::Ui,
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
        ui.menu_button(item.label, |ui| {
            for choice in choices.iter().copied() {
                if self.formatting_choice_row(
                    ui,
                    item,
                    choice,
                    formatting_choice_active(choice.choice, styles, alignment),
                    beat_style_enabled && item.enablement == EnablementPolicy::Enabled,
                ) {
                    chosen = Some(choice.choice);
                    ui.close();
                }
            }
        });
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
        item: ToolbarItemSpec,
        width: f32,
        presentation: ToolbarPresentationMetrics,
        choices: &[ElementChoice],
    ) {
        let selected_key = self.focused_element_type_key();
        let mut next_key = selected_key.clone();
        let group_height = toolbar_item_group_height(ui.style());
        let group_response = ui.allocate_ui_with_layout(
            Vec2::new(width, group_height),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                // ComboBox has an intrinsic minimum. Constrain this child to the
                // same explicit budget used by allocate_toolbar so it cannot
                // advance the parent row past the allocated Elements slot.
                ui.set_width(width);
                let group_rect = ui.max_rect();
                let vertical_item_spacing = ui.spacing().item_spacing.y;
                let original_interact_height = ui.spacing().interact_size.y;
                let popup_metrics = elements_popup_metrics(ui, choices, width);
                // The closed control is followed by explicitly budgeted caption
                // allocations, so do not let ComboBox's post-widget spacing push
                // those allocations beyond this Item group's declared height.
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y =
                    toolbar_presentation::DEFAULT_ELEMENTS_CLOSED_COMBO_HEIGHT;
                let combo_result = egui::ComboBox::from_id_salt(item.id)
                    .width(width)
                    .height(popup_metrics.maximum_outer_height)
                    .wrap_mode(TextWrapMode::Truncate)
                    // Keep the stock ComboBox button, popup, ID, and keyboard behavior,
                    // but replace its triangle with the outlined up/down Material glyph.
                    .icon(|ui, icon_rect, visuals, _is_open| {
                        let icon_text = crate::presentation::material_font::rich_text(
                            egui_material_icons::icons::ICON_UNFOLD_MORE.outlined(),
                            None,
                        )
                        .size(icon_rect.height());
                        let galley = WidgetText::from(icon_text).into_galley(
                            ui,
                            None,
                            icon_rect.width(),
                            TextStyle::Button,
                        );
                        ui.painter().galley(
                            icon_rect.center() - galley.size() / 2.0,
                            galley,
                            visuals.fg_stroke.color,
                        );
                    })
                    .selected_text("")
                    .show_ui(ui, |ui| {
                        ui.set_min_width(popup_metrics.minimum_content_width);
                        ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                        // Popup type rows retain the normal vertical rhythm even
                        // though the closed control/caption composition does not.
                        // The closed button's local height must not resize popup rows.
                        ui.spacing_mut().item_spacing.y = vertical_item_spacing;
                        ui.spacing_mut().interact_size.y = original_interact_height;
                        ui.spacing_mut().button_padding.x =
                            toolbar_presentation::DEFAULT_ELEMENTS_ROLE_OPTION_HORIZONTAL_PADDING;
                        let option_font = toolbar_presentation::elements_option_font_id(ui);
                        for choice in choices {
                            ui.selectable_value(
                                &mut next_key,
                                Some(choice.key.clone()),
                                RichText::new(choice.label()).font(option_font.clone()),
                            );
                        }
                    });
                // Do not let the closed-control height affect the caption or other
                // controls in this Item group.
                ui.spacing_mut().interact_size.y = original_interact_height;
                let popup_open = combo_result.inner.is_some();
                let combo_response = combo_result.response.on_hover_cursor(toolbar_cursor_icon());
                let accessible_name = selected_key
                    .as_ref()
                    .map(|key| format!("{}: {}", item.accessibility_name, key.as_str()))
                    .unwrap_or_else(|| item.accessibility_name.to_owned());
                combo_response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        accessible_name.clone(),
                    )
                });
                if !popup_open {
                    let text_rect = elements_closed_text_rect(
                        combo_response.rect,
                        ui.spacing().button_padding,
                        ui.spacing().icon_spacing,
                        ui.spacing().icon_width,
                    );
                    let text_color = toolbar_presentation::enabled_foreground(ui, item, None);
                    let galley = WidgetText::from(
                        RichText::new(next_key.as_ref().map_or("", ElementTypeKey::as_str))
                            .font(toolbar_presentation::elements_option_font_id(ui))
                            .color(text_color),
                    )
                    .into_galley(
                        ui,
                        Some(TextWrapMode::Truncate),
                        text_rect.width(),
                        TextStyle::Button,
                    );
                    let text_position = elements_closed_text_position(text_rect, galley.size());
                    ui.painter().galley(text_position, galley, text_color);
                    // Paint only the closed control's outline, using the app-owned
                    // toolbar hover foreground without changing widget visuals, the
                    // separate hover fill, or popup type rows.
                    ui.painter().rect_stroke(
                        combo_response.rect,
                        ui.visuals().widgets.inactive.corner_radius,
                        egui::Stroke::new(
                            toolbar_presentation::DEFAULT_ELEMENTS_CLOSED_COMBO_OUTLINE_WIDTH,
                            self.theme_palette.toolbar.hover_fill,
                        ),
                        egui::StrokeKind::Inside,
                    );
                }
                // This caption is decorative. Allocate/paint it instead of adding a
                // label response that can compete with the ComboBox cursor owner.
                let remaining_caption_height =
                    (group_height - combo_response.rect.height() - TOOLBAR_CONTROL_CAPTION_GAP)
                        .max(0.0);
                let (_gap_id, _gap_rect) =
                    ui.allocate_space(Vec2::new(width, TOOLBAR_CONTROL_CAPTION_GAP));
                let (_, label_rect) = ui.allocate_space(Vec2::new(width, remaining_caption_height));
                let label_font = presentation.font_id();
                let caption_rect = toolbar_caption_rect(
                    group_rect,
                    presentation.icon_control_size,
                    TOOLBAR_CONTROL_CAPTION_GAP,
                )
                .translate(Vec2::new(0.0, TOOLBAR_ELEMENTS_CAPTION_VERTICAL_OFFSET));
                ui.painter().text(
                    caption_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    item.label,
                    label_font,
                    toolbar_presentation::enabled_foreground(ui, item, None),
                );
                let _ = label_rect;
                debug_assert!(combo_response.rect.width() <= width + f32::EPSILON);
            },
        );
        // Own the label-only portion at the group boundary without making the
        // decorative label itself interactive or changing ComboBox routing.
        group_response
            .response
            .on_hover_cursor(toolbar_cursor_icon());
        if let Some(next_key) = next_key.filter(|key| Some(key) != selected_key.as_ref()) {
            self.change_element_type_from_toolbar(next_key, ui.ctx());
        }
    }

    pub(super) fn toolbar_overflow_menu(
        &mut self,
        ui: &mut egui::Ui,
        indicator: ToolbarItemSpec,
        items: &[ToolbarItemSpec],
        surface: EditorSurface,
        choices: &[ElementChoice],
    ) {
        let mut chosen_action = None;
        let mut chosen_element_type = None;
        let mut chosen_show_hide_action = None;
        let mut chosen_views_action = None;
        let availability = self.app_command_availability();
        let icon = match indicator.graphic {
            ToolbarGraphic::Icon(icon) => icon,
            _ => unreachable!("overflow indicator must use a single Material icon"),
        };
        let icon_color = toolbar_presentation::enabled_foreground(ui, indicator, Some(icon));
        ui.spacing_mut().button_padding = TOOLBAR_ICON_HOVER_PADDING.for_button();
        ui.visuals_mut().widgets.hovered.corner_radius = egui::CornerRadius::same(2);
        ui.visuals_mut().widgets.active.corner_radius = egui::CornerRadius::same(2);
        let menu_result = ui.menu_button(
            toolbar_presentation::material_icon_text(icon)
                .size(toolbar_presentation::icon_point_size(icon))
                .color(icon_color),
            |ui| {
                for item in items.iter().copied() {
                    match item.behavior {
                        ToolbarBehavior::Action(action) => {
                            if ui
                                .add_enabled(
                                    item.enablement == EnablementPolicy::Enabled,
                                    egui::Button::new(item.label),
                                )
                                .clicked()
                            {
                                chosen_action = Some(action);
                                ui.close();
                            }
                        }
                        ToolbarBehavior::ScriptView(mode) => {
                            let enabled = item.enablement == EnablementPolicy::Enabled;
                            let response = ui.add_enabled(enabled, egui::Button::new(item.label));
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    enabled,
                                    item.accessibility_name.to_owned(),
                                )
                            });
                            if response.clicked() && enabled {
                                chosen_views_action = Some(ViewsAction::ScriptMode(mode));
                                ui.close();
                            }
                        }
                        ToolbarBehavior::ElementsRoleDropdown => {
                            let selected_key = self.focused_element_type_key();
                            ui.menu_button(item.label, |ui| {
                                ui.spacing_mut().button_padding.x = toolbar_presentation::DEFAULT_ELEMENTS_ROLE_OPTION_HORIZONTAL_PADDING;
                                let popup_metrics = elements_popup_metrics(ui, choices, 0.0);
                                ui.set_min_width(popup_metrics.minimum_content_width);
                                ui.style_mut().wrap_mode = Some(TextWrapMode::Extend);
                                let option_font =
                                    toolbar_presentation::elements_option_font_id(ui);
                                egui::ScrollArea::vertical()
                                    .max_height(
                                        popup_metrics
                                            .desired_content_height
                                            .min(popup_metrics.available_content_height),
                                    )
                                    .show(ui, |ui| {
                                        for choice in choices {
                                            if ui
                                                .selectable_label(
                                                    selected_key.as_ref() == Some(&choice.key),
                                                    RichText::new(choice.label())
                                                        .font(option_font.clone()),
                                                )
                                                .clicked()
                                            {
                                                chosen_element_type = Some(choice.key.clone());
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        }
                        ToolbarBehavior::ShowHideDropdown => {
                            let enabled = item.enablement == EnablementPolicy::Enabled;
                            let accessible_name = self
                                .show_hide_accessible_name(item, availability.story_map_visible);
                            ui.add_enabled_ui(enabled, |ui| {
                                let submenu = ui.menu_button(item.label, |ui| {
                                    chosen_show_hide_action = self.show_hide_rows(
                                        ui,
                                        enabled,
                                        availability.story_map_visible,
                                    );
                                });
                                submenu.response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        enabled,
                                        accessible_name.clone(),
                                    )
                                });
                            });
                        }
                        ToolbarBehavior::ViewsDropdown => {
                            let enabled = item.enablement == EnablementPolicy::Enabled;
                            let accessible_name = format!(
                                "{}: {}",
                                item.accessibility_name,
                                self.views_current_label()
                            );
                            ui.add_enabled_ui(enabled, |ui| {
                                let submenu = ui.menu_button(item.label, |ui| {
                                    chosen_views_action = self.views_popup_contents(
                                        ui,
                                        item,
                                        availability,
                                    );
                                });
                                submenu.response.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        enabled,
                                        accessible_name.clone(),
                                    )
                                });
                            });
                        }
                        ToolbarBehavior::StylesInlineGroup
                        | ToolbarBehavior::AlignmentInlineGroup => {
                            if item.enablement == EnablementPolicy::Enabled {
                                self.formatting_overflow_submenu(ui, item, surface);
                            } else {
                                ui.add_enabled(false, egui::Button::new(item.label));
                            }
                        }
                        ToolbarBehavior::None if is_disabled_overflow_label(item) => {
                            if let Some(color) =
                                toolbar_presentation::disabled_overflow_label_foreground(
                                    item,
                                    self.theme_palette.toolbar,
                                )
                            {
                                paint_disabled_toolbar_overflow_label(ui, item, color);
                            }
                        }
                        ToolbarBehavior::None | ToolbarBehavior::OverflowMenu => {}
                    }
                }
            },
        );
        let response = menu_result
            .response
            .on_hover_cursor(egui::CursorIcon::Default);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                true,
                indicator.accessibility_name.to_owned(),
            )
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
        let palette = self.theme_palette.toolbar;
        let vertical_item_spacing = ui.spacing().item_spacing.y;
        let visuals = ui.visuals_mut();
        visuals.widgets.noninteractive.fg_stroke.color = palette.foreground;
        visuals.widgets.hovered.bg_fill = palette.hover_fill;
        visuals.widgets.hovered.weak_bg_fill = palette.hover_fill;
        visuals.widgets.hovered.fg_stroke.color = palette.hover_foreground;
        visuals.widgets.active.bg_fill = palette.pressed_fill;
        visuals.widgets.open.bg_fill = palette.open_fill;

        // Use the clipped panel content edge for both allocation and rendering.
        // The logical panel width can extend past the visible viewport after
        // frame/panel and native viewport insets have been applied.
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
        let allocation = allocate_toolbar(
            &toolbar_items,
            available_width,
            |label| toolbar_label_width(ui, label),
            toolbar_graphic_width,
        );
        let presentation = live_toolbar_metrics(ui);
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Top padding, the Item group, and bottom padding define the panel's
            // complete vertical extent. Do not let the outer top-down layout add
            // implicit gaps between those explicit allocations.
            ui.spacing_mut().item_spacing.y = 0.0;
            for text_style in [TextStyle::Body, TextStyle::Button] {
                if let Some(font) = ui.style_mut().text_styles.get_mut(&text_style) {
                    font.size = toolbar_presentation::DEFAULT_ITEM_TEXT_POINT_SIZE;
                }
            }
            ui.add_space(TOOLBAR_TOP_PADDING);
            ui.allocate_ui_with_layout(
                Vec2::new(allocation.row_width, toolbar_item_group_height(ui.style())),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    // Descendant controls and popup rows retain the normal style
                    // spacing; only the enclosing panel composition suppresses it.
                    ui.spacing_mut().item_spacing.y = vertical_item_spacing;
                    ui.add_space(TOOLBAR_ROW_PADDING);
                    let mut first = true;
                    for (index, (item, width)) in allocation.visible.iter().copied().enumerate() {
                        if !first {
                            ui.add_space(TOOLBAR_ITEM_GAP);
                        }
                        first = false;
                        ui.push_id((index, item.id), |ui| match item.behavior {
                            ToolbarBehavior::Action(_) | ToolbarBehavior::ScriptView(_) => {
                                self.toolbar_action_button(ui, item, width, presentation)
                            }
                            ToolbarBehavior::ElementsRoleDropdown => self.elements_toolbar_item(
                                ui,
                                item,
                                width,
                                presentation,
                                &element_choices,
                            ),
                            ToolbarBehavior::ShowHideDropdown => self.show_hide_toolbar_item(
                                ui,
                                item,
                                width,
                                presentation,
                                availability.story_map_visible,
                            ),
                            ToolbarBehavior::ViewsDropdown => {
                                self.views_toolbar_item(ui, item, width, presentation, availability)
                            }
                            ToolbarBehavior::StylesInlineGroup
                            | ToolbarBehavior::AlignmentInlineGroup => self
                                .formatting_inline_group_button(
                                    ui,
                                    item,
                                    width,
                                    presentation,
                                    surface,
                                ),
                            ToolbarBehavior::None | ToolbarBehavior::OverflowMenu => {
                                if matches!(
                                    item.layout,
                                    ToolbarLayoutPolicy::FixedSpace(_)
                                        | ToolbarLayoutPolicy::FlexibleSpace
                                ) {
                                    ui.add_space(width);
                                } else {
                                    self.toolbar_action_button(ui, item, width, presentation);
                                }
                            }
                        });
                    }
                    if !allocation.overflow.is_empty() && allocation.overflow_indicator.is_some() {
                        if !first {
                            ui.add_space(TOOLBAR_ITEM_GAP);
                        }
                        ui.allocate_ui_with_layout(
                            Vec2::new(allocation.overflow_width, ui.spacing().interact_size.y),
                            egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                self.toolbar_overflow_menu(
                                    ui,
                                    allocation
                                        .overflow_indicator
                                        .expect("configured overflow indicator checked above"),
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
            ui.add_space(TOOLBAR_BOTTOM_PADDING);
        });
        if palette.border != Color32::TRANSPARENT {
            let toolbar_rect = ui.max_rect().intersect(ui.clip_rect());
            let y = toolbar_rect.bottom() - 0.5;
            ui.painter().line_segment(
                [
                    egui::pos2(toolbar_rect.left(), y),
                    egui::pos2(toolbar_rect.right(), y),
                ],
                egui::Stroke::new(TOOLBAR_BOTTOM_BORDER_WIDTH, palette.border),
            );
        }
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

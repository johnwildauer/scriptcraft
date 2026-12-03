use super::draft::{
    paginate_locked, set_font_size, set_space_before_lines, space_before_lines, ElementsDraft,
    IndentField, FONT_SIZES, MAX_SPACE_BEFORE_LINES,
};
use super::state::ElementsTab;
use crate::chrome::kit::{self, ButtonKind, TextKind};
use crate::chrome::shortcuts::ShortcutPlatform;
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_model::formatted_text::InlineColor;
use scriptcraft_model::formatting::ParagraphAlignment;
use scriptcraft_model::typography::{parse_effective_text_color, EffectiveTextColor};
use scriptcraft_model::ElementTypeKey;
use scriptcraft_session::editing::PAGINATION_LOCKED_ELEMENT_LABELS;

const WINDOW_SIZE: [f32; 2] = [680.0, 500.0];
const MIN_WINDOW_SIZE: [f32; 2] = [560.0, 400.0];
const LIST_WIDTH: f32 = 176.0;
const CONTROL_WIDTH: f32 = 200.0;
const SHORT_CONTROL_WIDTH: f32 = 96.0;

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-elements-inspector")
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Elements")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ElementsWindowIntent {
    SelectElement(ElementTypeKey),
    SelectTab(ElementsTab),
    OpenTemplateSelector,
    Submit,
    CloseElements,
}

pub(crate) fn show_elements_window(
    root_ctx: &egui::Context,
    draft: &mut ElementsDraft,
    selected_key: Option<&ElementTypeKey>,
    active_tab: ElementsTab,
    t: &Tokens,
    platform: ShortcutPlatform,
    identity_matches: bool,
    selector_is_topmost: bool,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<ElementsWindowIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            outcome = Some(Err(()));
            return;
        }

        let child_ctx = viewport_ui.ctx().clone();
        if selector_is_topmost && child_ctx.input(|input| input.viewport().focused) == Some(true) {
            super::focus_topmost_element_viewport_for_state(&child_ctx, true, true);
        }
        if child_ctx.input(|input| input.viewport().close_requested()) {
            if selector_is_topmost {
                child_ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                super::focus_topmost_element_viewport_for_state(&child_ctx, true, true);
                return;
            }
            outcome = Some(Ok((
                Some(ElementsWindowIntent::CloseElements),
                applied_appearance,
            )));
            return;
        }
        if !selector_is_topmost
            && !egui::Popup::is_any_open(&child_ctx)
            && child_ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
            outcome = Some(Ok((
                Some(ElementsWindowIntent::CloseElements),
                applied_appearance,
            )));
            return;
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, applied, _) =
            theme::configure_appearance(&child_ctx, appearance_mode, applied_appearance);
        egui::CentralPanel::default()
            .frame(kit::dialog_frame(t))
            .show(viewport_ui, |ui| {
                let mut intent = None;
                ui.add_enabled_ui(!selector_is_topmost, |ui| {
                    show_elements_content(
                        ui,
                        draft,
                        selected_key,
                        active_tab,
                        t,
                        platform,
                        identity_matches,
                        focus_requested,
                        &mut intent,
                    );
                });
                outcome = Some(Ok((intent, applied)));
            });
    });
    outcome.unwrap_or(Ok((None, applied_appearance)))
}

fn show_elements_content(
    ui: &mut egui::Ui,
    draft: &mut ElementsDraft,
    selected_key: Option<&ElementTypeKey>,
    active_tab: ElementsTab,
    t: &Tokens,
    platform: ShortcutPlatform,
    identity_matches: bool,
    focus_requested: bool,
    intent: &mut Option<ElementsWindowIntent>,
) {
    let validation = draft.validation_error(platform);
    let message = if !identity_matches {
        Some("The active document changed; these settings cannot be applied to it.".to_owned())
    } else {
        draft.error.clone().or_else(|| validation.clone())
    };
    let reserved = t.size.control
        + t.space.md
        + if message.is_some() {
            t.size.row + t.space.sm
        } else {
            0.0
        };
    let body_height = (ui.available_height() - reserved).max(1.0);
    let body_width = ui.available_width().max(1.0);
    let selected_index = selected_key.and_then(|key| draft.index_of(key));

    ui.allocate_ui_with_layout(
        egui::vec2(body_width, body_height),
        egui::Layout::left_to_right(egui::Align::Min),
        |body| {
            body.spacing_mut().item_spacing.x = t.space.lg;
            body.allocate_ui_with_layout(
                egui::vec2(LIST_WIDTH, body_height),
                egui::Layout::top_down(egui::Align::Min),
                |left| {
                    kit::well(left, t, |well| {
                        well.set_min_size(egui::vec2(
                            (LIST_WIDTH - t.space.xs * 2.0).max(0.0),
                            (body_height - t.space.xs * 2.0).max(0.0),
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("elements-definition-list")
                            .auto_shrink([false, false])
                            .show(well, |rows| {
                                rows.spacing_mut().item_spacing.y = 0.0;
                                for (index, definition) in draft.updated.iter().enumerate() {
                                    let selected = selected_index == Some(index);
                                    let response = rows
                                        .push_id(index, |row| {
                                            kit::list_row(
                                                row,
                                                t,
                                                None,
                                                definition.key.as_str(),
                                                None,
                                                selected,
                                            )
                                        })
                                        .inner;
                                    if focus_requested && selected {
                                        response.request_focus();
                                    }
                                    if response.clicked() {
                                        *intent = Some(ElementsWindowIntent::SelectElement(
                                            definition.key.clone(),
                                        ));
                                    }
                                }
                            });
                    });
                },
            );
            body.allocate_ui_with_layout(
                egui::vec2(body.available_width().max(1.0), body_height),
                egui::Layout::top_down(egui::Align::Min),
                |detail| {
                    let mut tab_index = match active_tab {
                        ElementsTab::Basic => 0,
                        ElementsTab::Font => 1,
                        ElementsTab::Paragraph => 2,
                    };
                    if kit::segmented(
                        detail,
                        t,
                        "Elements section",
                        &["Basic", "Font", "Paragraph"],
                        &mut tab_index,
                    )
                    .changed()
                    {
                        *intent = Some(ElementsWindowIntent::SelectTab(match tab_index {
                            0 => ElementsTab::Basic,
                            1 => ElementsTab::Font,
                            _ => ElementsTab::Paragraph,
                        }));
                    }
                    detail.add_space(t.space.md);
                    egui::ScrollArea::vertical()
                        .id_salt("elements-selected-details")
                        .auto_shrink([false, false])
                        .show(detail, |content| {
                            let Some(index) = selected_index else {
                                return;
                            };
                            content.add_enabled_ui(identity_matches, |content| {
                                let changed = match active_tab {
                                    ElementsTab::Basic => {
                                        show_basic(content, t, draft, index, platform)
                                    }
                                    ElementsTab::Font => show_font(content, t, draft, index),
                                    ElementsTab::Paragraph => {
                                        show_paragraph(content, t, draft, index)
                                    }
                                };
                                if changed {
                                    draft.error = None;
                                }
                            });
                        });
                },
            );
        },
    );

    if let Some(message) = &message {
        ui.add_space(t.space.sm);
        kit::text(ui, t, TextKind::Danger, message);
    }

    ui.add_space(t.space.md);
    kit::footer(ui, t, |footer| {
        let ok = footer
            .add_enabled_ui(identity_matches && validation.is_none(), |ui| {
                kit::button(ui, t, ButtonKind::Primary, None, "OK")
            })
            .inner
            .clicked();
        let cancel = kit::button(footer, t, ButtonKind::Secondary, None, "Cancel").clicked();
        let template = footer
            .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                kit::button(ui, t, ButtonKind::Secondary, None, "Apply a Template")
            })
            .inner
            .clicked();
        if cancel {
            *intent = Some(ElementsWindowIntent::CloseElements);
        } else if ok {
            *intent = Some(ElementsWindowIntent::Submit);
        } else if template {
            *intent = Some(ElementsWindowIntent::OpenTemplateSelector);
        }
    });
}

fn show_basic(
    ui: &mut egui::Ui,
    t: &Tokens,
    draft: &mut ElementsDraft,
    index: usize,
    platform: ShortcutPlatform,
) -> bool {
    let keys = draft
        .updated
        .iter()
        .map(|definition| definition.key.clone())
        .collect::<Vec<_>>();
    let key_labels = keys.iter().map(ElementTypeKey::as_str).collect::<Vec<_>>();
    let ElementsDraft {
        updated, fields, ..
    } = draft;
    let (Some(definition), Some(fields)) = (updated.get_mut(index), fields.get_mut(index)) else {
        return false;
    };
    let mut changed = false;

    kit::section_header(ui, t, "Behavior");
    changed |= kit::checkbox(
        ui,
        t,
        "Start new page",
        &mut definition.paragraph.starts_new_page,
    )
    .changed();
    kit::form_row(ui, t, "Paginate as", |ui| {
        let current = definition.behavior.paginate_as.clone().unwrap_or_default();
        let mut options = PAGINATION_LOCKED_ELEMENT_LABELS.to_vec();
        if !current.is_empty() && !options.contains(&current.as_str()) {
            options.push(current.as_str());
        }
        let locked = paginate_locked(&definition.key);
        let choice = ui
            .add_enabled_ui(!locked, |ui| {
                kit::select_menu(ui, t, "Paginate as", &current, &options, CONTROL_WIDTH)
            })
            .inner;
        if let Some(label) = choice.and_then(|choice| options.get(choice)) {
            definition.behavior.paginate_as = Some((*label).to_owned());
            changed = true;
        }
    });

    kit::section_header(ui, t, "Shortcuts");
    let (hold_label, modifier_label) = match platform {
        ShortcutPlatform::MacOS => ("Hold ⌘ +", "Control"),
        _ => ("Hold Ctrl +", "Shift"),
    };
    kit::form_row(ui, t, hold_label, |ui| {
        let modifier =
            kit::checkbox(ui, t, modifier_label, &mut fields.shortcut_modifier).changed();
        let key =
            kit::text_field(ui, t, "Shortcut key", &mut fields.shortcut_key, "Key", 56.0).changed();
        if modifier || key {
            fields.apply_shortcut(definition);
            changed = true;
        }
    });

    changed |= next_element_row(
        ui,
        t,
        "Next element (Enter)",
        "Next element after Enter",
        &mut definition.behavior.return_key,
        &keys,
        &key_labels,
    );
    changed |= next_element_row(
        ui,
        t,
        "Next element (Tab)",
        "Next element after Tab",
        &mut definition.behavior.tab_key,
        &keys,
        &key_labels,
    );
    changed
}

fn next_element_row(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    name: &str,
    target: &mut Option<ElementTypeKey>,
    keys: &[ElementTypeKey],
    key_labels: &[&str],
) -> bool {
    let mut changed = false;
    kit::form_row(ui, t, label, |ui| {
        let current = target
            .as_ref()
            .map(|key| key.as_str().to_owned())
            .unwrap_or_default();
        if let Some(key) = kit::select_menu(ui, t, name, &current, key_labels, CONTROL_WIDTH)
            .and_then(|choice| keys.get(choice))
        {
            *target = Some(key.clone());
            changed = true;
        }
    });
    changed
}

fn show_font(ui: &mut egui::Ui, t: &Tokens, draft: &mut ElementsDraft, index: usize) -> bool {
    let ElementsDraft {
        updated,
        font_families,
        ..
    } = draft;
    let Some(definition) = updated.get_mut(index) else {
        return false;
    };
    let mut changed = false;

    kit::form_row(ui, t, "Font", |ui| {
        let current = definition.font.family.clone();
        let options = font_families.iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(family) = kit::select_menu(ui, t, "Font", &current, &options, CONTROL_WIDTH)
            .and_then(|choice| options.get(choice))
        {
            definition.font.family = (*family).to_owned();
            changed = true;
        }
    });

    kit::form_row(ui, t, "Size", |ui| {
        let mut sizes = FONT_SIZES.to_vec();
        if !sizes.contains(&definition.font.size) {
            sizes.push(definition.font.size);
            sizes.sort_unstable();
        }
        let labels = sizes.iter().map(u8::to_string).collect::<Vec<_>>();
        let options = labels.iter().map(String::as_str).collect::<Vec<_>>();
        let current = definition.font.size.to_string();
        if let Some(size) =
            kit::select_menu(ui, t, "Font size", &current, &options, SHORT_CONTROL_WIDTH)
                .and_then(|choice| sizes.get(choice))
        {
            set_font_size(definition, *size);
            changed = true;
        }
    });

    kit::form_row(ui, t, "Color", |ui| {
        let palette = InlineColor::MENU_PALETTE;
        let current = match definition.font.color.as_deref() {
            None => "Default",
            Some(value) => palette
                .iter()
                .find(|color| color.fdx_value().eq_ignore_ascii_case(value))
                .map_or("Custom", |color| color.label()),
        };
        let mut options = vec!["Default"];
        options.extend(palette.iter().map(|color| color.label()));
        if current == "Custom" {
            options.push("Custom");
        }
        match kit::select_menu(ui, t, "Font color", current, &options, CONTROL_WIDTH) {
            Some(0) => {
                definition.font.color = None;
                changed = true;
            }
            Some(choice) if choice <= palette.len() => {
                definition.font.color = Some(palette[choice - 1].fdx_value().to_owned());
                changed = true;
            }
            _ => {}
        }
        if let Some(EffectiveTextColor::ExplicitRgb8 { red, green, blue }) = definition
            .font
            .color
            .as_deref()
            .map(|value| parse_effective_text_color(Some(value)))
        {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(t.size.icon, t.size.icon),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(t.radius.sm),
                egui::Color32::from_rgb(red, green, blue),
            );
        }
    });

    kit::form_row(ui, t, "Style", |ui| {
        ui.vertical(|ui| {
            changed |= kit::checkbox(ui, t, "Bold", &mut definition.font.bold).changed();
            changed |= kit::checkbox(ui, t, "Italic", &mut definition.font.italic).changed();
            changed |= kit::checkbox(ui, t, "Underline", &mut definition.font.underline).changed();
            changed |= kit::checkbox(ui, t, "Strikeout", &mut definition.font.strikeout).changed();
        });
    });

    kit::form_row(ui, t, "Capitalization", |ui| {
        let current = if definition.font.all_caps {
            "All Caps"
        } else {
            "As Typed"
        };
        if let Some(choice) = kit::select_menu(
            ui,
            t,
            "Capitalization",
            current,
            &["As Typed", "All Caps"],
            CONTROL_WIDTH,
        ) {
            definition.font.all_caps = choice == 1;
            changed = true;
        }
    });
    changed
}

fn show_paragraph(ui: &mut egui::Ui, t: &Tokens, draft: &mut ElementsDraft, index: usize) -> bool {
    let ElementsDraft {
        updated, fields, ..
    } = draft;
    let (Some(definition), Some(fields)) = (updated.get_mut(index), fields.get_mut(index)) else {
        return false;
    };
    let mut changed = false;

    kit::form_row(ui, t, "Alignment", |ui| {
        const ALIGNMENTS: [(&str, ParagraphAlignment); 4] = [
            ("Left", ParagraphAlignment::Left),
            ("Center", ParagraphAlignment::Center),
            ("Right", ParagraphAlignment::Right),
            ("Justified", ParagraphAlignment::Justified),
        ];
        let current = ALIGNMENTS
            .iter()
            .find(|(_, alignment)| *alignment == definition.paragraph.alignment)
            .map_or("Left", |(label, _)| label);
        let options = ALIGNMENTS.map(|(label, _)| label);
        if let Some((_, alignment)) =
            kit::select_menu(ui, t, "Alignment", current, &options, CONTROL_WIDTH)
                .and_then(|choice| ALIGNMENTS.get(choice))
        {
            definition.paragraph.alignment = *alignment;
            changed = true;
        }
    });

    kit::form_row(ui, t, "Spacing", |ui| {
        let current = definition.paragraph.spacing.to_string();
        let mut options = vec!["1", "2"];
        if !options.contains(&current.as_str()) {
            options.push(current.as_str());
        }
        if let Some(spacing) = kit::select_menu(
            ui,
            t,
            "Line spacing",
            &current,
            &options,
            SHORT_CONTROL_WIDTH,
        )
        .filter(|choice| *choice < 2)
        {
            definition.paragraph.spacing = spacing as u8 + 1;
            changed = true;
        }
    });

    kit::form_row(ui, t, "Leading", |ui| {
        let current = definition.paragraph.leading.clone();
        let mut options = vec!["Regular", "Tight", "Very Tight", "Loose"];
        if !options.contains(&current.as_str()) {
            options.push(current.as_str());
        }
        if let Some(leading) = kit::select_menu(ui, t, "Leading", &current, &options, CONTROL_WIDTH)
            .and_then(|choice| options.get(choice))
        {
            definition.paragraph.leading = (*leading).to_owned();
            changed = true;
        }
    });

    kit::form_row(ui, t, "Space before", |ui| {
        let current = space_before_lines(definition);
        let mut lines = (0..=MAX_SPACE_BEFORE_LINES).collect::<Vec<_>>();
        if current > MAX_SPACE_BEFORE_LINES {
            lines.push(current);
        }
        let labels = lines.iter().map(u8::to_string).collect::<Vec<_>>();
        let options = labels.iter().map(String::as_str).collect::<Vec<_>>();
        if let Some(chosen) = kit::select_menu(
            ui,
            t,
            "Space before",
            &current.to_string(),
            &options,
            SHORT_CONTROL_WIDTH,
        )
        .and_then(|choice| lines.get(choice))
        {
            set_space_before_lines(definition, *chosen);
            changed = true;
        }
        kit::text(ui, t, TextKind::Body, "lines");
    });

    kit::section_header(ui, t, "Indents");
    kit::form_row(ui, t, "First", |ui| {
        let edited = kit::text_field(
            ui,
            t,
            "First indent",
            &mut fields.first_indent,
            "0.000",
            SHORT_CONTROL_WIDTH,
        )
        .changed();
        kit::text(ui, t, TextKind::Body, "in");
        if edited {
            fields.apply_indent(definition, IndentField::First);
            changed = true;
        }
    });
    kit::form_row(ui, t, "Left", |ui| {
        let edited = kit::text_field(
            ui,
            t,
            "Left indent",
            &mut fields.left_indent,
            "0.000",
            SHORT_CONTROL_WIDTH,
        )
        .changed();
        kit::text(ui, t, TextKind::Body, "in");
        if edited {
            fields.apply_indent(definition, IndentField::Left);
            changed = true;
        }
    });
    kit::form_row(ui, t, "Right", |ui| {
        let edited = kit::text_field(
            ui,
            t,
            "Right indent",
            &mut fields.right_indent,
            "0.000",
            SHORT_CONTROL_WIDTH,
        )
        .changed();
        kit::text(ui, t, TextKind::Body, "in");
        if edited {
            fields.apply_indent(definition, IndentField::Right);
            changed = true;
        }
    });
    changed
}

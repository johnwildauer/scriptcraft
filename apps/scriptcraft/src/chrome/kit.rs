use super::tokens::Tokens;
use crate::presentation::material_font::{self, MaterialIcon, MaterialIconAxisOverrides};
use eframe::egui;
use egui::emath::GuiRounding as _;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
    pub(crate) enabled: bool,
}

fn preview_id() -> egui::Id {
    egui::Id::unique("scriptcraft-kit-preview")
}

pub(crate) fn with_preview<R>(
    ui: &mut egui::Ui,
    look: Look,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.data_mut(|d| d.insert_temp(preview_id(), look));
    let result = add_contents(ui);
    ui.data_mut(|d| d.remove::<Look>(preview_id()));
    result
}

fn preview_look(ui: &egui::Ui) -> Option<Look> {
    ui.data(|d| d.get_temp::<Look>(preview_id()))
}

fn resolve_look(ui: &egui::Ui, response: &egui::Response) -> Look {
    preview_look(ui).unwrap_or(Look {
        hovered: response.hovered(),
        pressed: response.is_pointer_button_down_on(),
        focused: response.has_focus(),
        enabled: ui.is_enabled(),
    })
}

fn focus_ring(ui: &egui::Ui, t: &Tokens, rect: egui::Rect, radius: u8) {
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(radius),
        egui::Stroke::new(t.stroke.thick, t.colors.focus),
        egui::StrokeKind::Outside,
    );
}

fn text_galley(
    ui: &egui::Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
) -> Arc<egui::Galley> {
    ui.painter().layout_no_wrap(text.to_owned(), font, color)
}

fn icon_galley(
    ui: &egui::Ui,
    t: &Tokens,
    icon: MaterialIcon,
    size: f32,
    color: egui::Color32,
) -> Arc<egui::Galley> {
    let rich = material_font::rich_text(
        icon,
        Some(MaterialIconAxisOverrides {
            weight: Some(t.icon_weight),
            ..MaterialIconAxisOverrides::NONE
        }),
    )
    .size(size)
    .color(color);
    egui::WidgetText::from(rich).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    )
}

fn paint_galley(ui: &egui::Ui, left_center: egui::Pos2, galley: Arc<egui::Galley>) {
    let pos = (left_center - egui::vec2(0.0, galley.size().y / 2.0))
        .round_to_pixels(ui.pixels_per_point());
    ui.painter().galley(pos, galley, egui::Color32::PLACEHOLDER);
}

fn hover_mix(
    ui: &egui::Ui,
    t: &Tokens,
    response: &egui::Response,
    look: Look,
    rest: egui::Color32,
    hover: egui::Color32,
    pressed: egui::Color32,
) -> egui::Color32 {
    if look.pressed {
        return pressed;
    }
    let k = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), look.hovered, t.motion.fast);
    rest.lerp_to_gamma(hover, k)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

pub(crate) fn button(
    ui: &mut egui::Ui,
    t: &Tokens,
    kind: ButtonKind,
    icon: Option<MaterialIcon>,
    label: &str,
) -> egui::Response {
    let font = if kind == ButtonKind::Primary {
        t.font_strong(t.text.body)
    } else {
        t.font(t.text.body)
    };
    let icon_width = icon.map(|i| icon_galley(ui, t, i, t.size.icon, t.colors.text).size().x);
    let label_width = text_galley(ui, label, font.clone(), t.colors.text).size().x;
    let width = t.space.lg + icon_width.map_or(0.0, |w| w + t.space.sm) + label_width + t.space.lg;
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, t.size.control), egui::Sense::click());
    let look = resolve_look(ui, &response);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, look.enabled, label));

    let c = &t.colors;
    let (rest, hover, pressed) = match kind {
        ButtonKind::Primary => (c.accent, c.accent_hover, c.accent_pressed),
        ButtonKind::Secondary | ButtonKind::Danger => (c.fill, c.fill_hover, c.fill_pressed),
        ButtonKind::Ghost => (egui::Color32::TRANSPARENT, c.fill_hover, c.fill_pressed),
    };
    let (fill, content) = if look.enabled {
        let content = match kind {
            ButtonKind::Primary => c.text_on_accent,
            ButtonKind::Secondary => c.text,
            ButtonKind::Danger => c.danger,
            ButtonKind::Ghost if look.hovered || look.pressed => c.text,
            ButtonKind::Ghost => c.text_secondary,
        };
        (
            hover_mix(ui, t, &response, look, rest, hover, pressed),
            content,
        )
    } else {
        let content = if kind == ButtonKind::Primary {
            c.text_on_accent.gamma_multiply(0.7)
        } else {
            c.text_disabled
        };
        (rest.gamma_multiply(0.5), content)
    };

    let radius = egui::CornerRadius::same(t.radius.md);
    ui.painter().rect_filled(rect, radius, fill);
    let mut x = rect.left() + t.space.lg;
    let y = rect.center().y;
    if let Some(icon) = icon {
        let galley = icon_galley(ui, t, icon, t.size.icon, content);
        let w = galley.size().x;
        paint_galley(ui, egui::pos2(x, y), galley);
        x += w + t.space.sm;
    }
    paint_galley(ui, egui::pos2(x, y), text_galley(ui, label, font, content));
    if look.focused {
        focus_ring(ui, t, rect, t.radius.md);
    }
    response
}

pub(crate) fn icon_button(
    ui: &mut egui::Ui,
    t: &Tokens,
    icon: MaterialIcon,
    name: &str,
    selected: bool,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(t.size.control, t.size.control),
        egui::Sense::click(),
    );
    let look = resolve_look(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, look.enabled, selected, name)
    });

    let c = &t.colors;
    let rest = if selected {
        c.fill_selected
    } else {
        egui::Color32::TRANSPARENT
    };
    let fill = if look.enabled {
        hover_mix(ui, t, &response, look, rest, c.fill_hover, c.fill_pressed)
    } else {
        rest
    };
    let content = if !look.enabled {
        c.text_disabled
    } else if selected || look.hovered || look.pressed {
        c.text
    } else {
        c.text_secondary
    };

    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(t.radius.md), fill);
    let galley = icon_galley(ui, t, icon, t.size.icon, content);
    let left_center = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.center().y);
    paint_galley(ui, left_center, galley);
    if look.focused {
        focus_ring(ui, t, rect, t.radius.md);
    }
    response.on_hover_text(name)
}

pub(crate) const TOOLBAR_TILE_HEIGHT: f32 = 44.0;
pub(crate) const TOOLBAR_PADDING: f32 = 6.0;
pub(crate) const TOOLBAR_HEIGHT: f32 = TOOLBAR_TILE_HEIGHT + 2.0 * TOOLBAR_PADDING;
const TOOLBAR_TILE_MIN_WIDTH: f32 = 44.0;
const TOOLBAR_ICON_CENTER: f32 = 14.5;
const TOOLBAR_CAPTION_CENTER: f32 = 35.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolbarItem<'a> {
    pub(crate) icon: MaterialIcon,
    pub(crate) label: &'a str,
    pub(crate) name: &'a str,
    pub(crate) chevron: bool,
    pub(crate) selected: bool,
}

fn toolbar_caption_width(ui: &egui::Ui, t: &Tokens, label: &str) -> f32 {
    text_galley(ui, label, t.font(t.text.small), t.colors.text)
        .size()
        .x
        + 2.0 * t.space.sm
}

fn paint_toolbar_caption(
    ui: &egui::Ui,
    t: &Tokens,
    rect: egui::Rect,
    label: &str,
    color: egui::Color32,
) {
    let galley = text_galley(ui, label, t.font(t.text.small), color);
    let left_center = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.top() + TOOLBAR_CAPTION_CENTER,
    );
    paint_galley(ui, left_center, galley);
}

pub(crate) fn toolbar_item_width(ui: &egui::Ui, t: &Tokens, label: &str, chevron: bool) -> f32 {
    TOOLBAR_TILE_MIN_WIDTH
        .max(toolbar_caption_width(ui, t, label))
        .max(t.size.icon_lg + if chevron { t.size.icon_sm } else { 0.0 } + 2.0 * t.space.sm)
}

pub(crate) fn toolbar_item(
    ui: &mut egui::Ui,
    t: &Tokens,
    item: ToolbarItem<'_>,
    width: f32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, TOOLBAR_TILE_HEIGHT), egui::Sense::click());
    let look = resolve_look(ui, &response);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, look.enabled, item.selected, item.name)
    });

    let c = &t.colors;
    let rest = if item.selected || open {
        c.fill_selected
    } else {
        egui::Color32::TRANSPARENT
    };
    let fill = if look.enabled {
        hover_mix(ui, t, &response, look, rest, c.fill_hover, c.fill_pressed)
    } else {
        rest
    };
    let content = if !look.enabled {
        c.text_disabled
    } else if item.selected || open || look.hovered || look.pressed {
        c.text
    } else {
        c.text_secondary
    };

    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(t.radius.md), fill);
    let icon = icon_galley(ui, t, item.icon, t.size.icon_lg, content);
    let chevron = item.chevron.then(|| {
        icon_galley(
            ui,
            t,
            material_font::icons::ICON_KEYBOARD_ARROW_DOWN.outlined(),
            t.size.icon_sm,
            content,
        )
    });
    let total = icon.size().x + chevron.as_ref().map_or(0.0, |g| g.size().x);
    let y = rect.top() + TOOLBAR_ICON_CENTER;
    let mut x = rect.center().x - total / 2.0;
    let icon_width = icon.size().x;
    paint_galley(ui, egui::pos2(x, y), icon);
    x += icon_width;
    if let Some(chevron) = chevron {
        paint_galley(ui, egui::pos2(x, y), chevron);
    }
    paint_toolbar_caption(ui, t, rect, item.label, content);
    if look.focused {
        focus_ring(ui, t, rect, t.radius.md);
    }
    response
}

const TOOLBAR_CELL_WIDTH: f32 = 30.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolbarChoice<'a> {
    pub(crate) icon: MaterialIcon,
    pub(crate) name: &'a str,
    pub(crate) selected: bool,
}

pub(crate) fn toolbar_group_width(ui: &egui::Ui, t: &Tokens, label: &str, count: usize) -> f32 {
    (count as f32 * TOOLBAR_CELL_WIDTH + 2.0 * t.space.xxs)
        .max(toolbar_caption_width(ui, t, label))
        .max(TOOLBAR_TILE_MIN_WIDTH)
}

pub(crate) fn toolbar_group(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    choices: &[ToolbarChoice<'_>],
    width: f32,
) -> Option<usize> {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, TOOLBAR_TILE_HEIGHT), egui::Sense::hover());
    let c = &t.colors;
    let preview = preview_look(ui);
    let enabled = preview.map_or_else(|| ui.is_enabled(), |p| p.enabled);
    let tray_width = choices.len() as f32 * TOOLBAR_CELL_WIDTH + 2.0 * t.space.xxs;
    let tray = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + TOOLBAR_ICON_CENTER),
        egui::vec2(tray_width, t.size.control_sm),
    );
    ui.painter().rect_filled(
        tray,
        egui::CornerRadius::same(t.radius.md),
        if enabled {
            c.fill
        } else {
            c.fill.gamma_multiply(0.5)
        },
    );
    let first_unselected = choices.iter().position(|ch| !ch.selected);
    let mut clicked = None;
    for (i, choice) in choices.iter().enumerate() {
        let cell_rect = egui::Rect::from_min_max(
            egui::pos2(
                tray.left() + t.space.xxs + TOOLBAR_CELL_WIDTH * i as f32,
                tray.top() + t.space.xxs,
            ),
            egui::pos2(
                tray.left() + t.space.xxs + TOOLBAR_CELL_WIDTH * (i + 1) as f32,
                tray.bottom() - t.space.xxs,
            ),
        );
        let cell_response = ui.interact(cell_rect, response.id.with(i), egui::Sense::click());
        let look = match preview {
            Some(p) if Some(i) == first_unselected => p,
            Some(p) => Look {
                hovered: false,
                pressed: false,
                focused: false,
                ..p
            },
            None => resolve_look(ui, &cell_response),
        };
        let rest = if choice.selected {
            c.fill_selected
        } else {
            egui::Color32::TRANSPARENT
        };
        let fill = if enabled {
            hover_mix(
                ui,
                t,
                &cell_response,
                look,
                rest,
                c.fill_hover,
                c.fill_pressed,
            )
        } else {
            rest
        };
        ui.painter()
            .rect_filled(cell_rect, egui::CornerRadius::same(t.radius.sm), fill);
        let color = if !enabled {
            c.text_disabled
        } else if choice.selected || look.hovered || look.pressed {
            c.text
        } else {
            c.text_secondary
        };
        let galley = icon_galley(ui, t, choice.icon, t.size.icon, color);
        let left_center = egui::pos2(
            cell_rect.center().x - galley.size().x / 2.0,
            cell_rect.center().y,
        );
        paint_galley(ui, left_center, galley);
        cell_response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, choice.selected, choice.name)
        });
        if look.focused {
            focus_ring(ui, t, cell_rect, t.radius.sm);
        }
        if clicked.is_none() && cell_response.clicked() {
            clicked = Some(i);
        }
        cell_response.on_hover_text(choice.name);
    }
    paint_toolbar_caption(
        ui,
        t,
        rect,
        label,
        if enabled {
            c.text_secondary
        } else {
            c.text_disabled
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, enabled, label));
    clicked
}

pub(crate) fn toolbar_select(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    value: &str,
    name: &str,
    width: f32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, TOOLBAR_TILE_HEIGHT), egui::Sense::click());
    let look = resolve_look(ui, &response);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, look.enabled, name));

    let c = &t.colors;
    let field = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + TOOLBAR_ICON_CENTER),
        egui::vec2(rect.width() - 2.0 * t.space.xxs, t.size.control_sm),
    );
    let stroke_color = if look.hovered || look.pressed || open {
        c.border_hover
    } else {
        c.border
    };
    ui.painter().rect(
        field,
        egui::CornerRadius::same(t.radius.md),
        if look.enabled {
            c.fill
        } else {
            c.fill.gamma_multiply(0.5)
        },
        egui::Stroke::new(t.stroke.thin, stroke_color),
        egui::StrokeKind::Inside,
    );
    let (icon_color, value_color, caption_color) = if look.enabled {
        (c.text_secondary, c.text, c.text_secondary)
    } else {
        (c.text_disabled, c.text_disabled, c.text_disabled)
    };
    let icon = icon_galley(
        ui,
        t,
        material_font::icons::ICON_UNFOLD_MORE.outlined(),
        t.size.icon_sm,
        icon_color,
    );
    let icon_left = field.right() - t.space.sm - icon.size().x;
    paint_galley(ui, egui::pos2(icon_left, field.center().y), icon);
    let value_galley = text_galley(ui, value, t.font(t.text.body), value_color);
    let value_left = field.left() + t.space.md;
    let clip = egui::Rect::from_min_max(
        egui::pos2(value_left, field.top()),
        egui::pos2(icon_left - t.space.xs, field.bottom()),
    );
    let value_pos = (egui::pos2(value_left, field.center().y)
        - egui::vec2(0.0, value_galley.size().y / 2.0))
    .round_to_pixels(ui.pixels_per_point());
    ui.painter()
        .with_clip_rect(clip)
        .galley(value_pos, value_galley, egui::Color32::PLACEHOLDER);
    paint_toolbar_caption(ui, t, rect, label, caption_color);
    if look.focused {
        focus_ring(ui, t, field, t.radius.md);
    }
    response
}

pub(crate) fn select(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    value: &str,
    width: f32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, t.size.control), egui::Sense::click());
    let look = resolve_look(ui, &response);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, look.enabled, name);
        info.current_text_value = Some(value.to_owned());
        info
    });

    let c = &t.colors;
    let stroke_color = if look.hovered || look.pressed || open {
        c.border_hover
    } else {
        c.border
    };
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(t.radius.md),
        if look.enabled {
            c.fill
        } else {
            c.fill.gamma_multiply(0.5)
        },
        egui::Stroke::new(t.stroke.thin, stroke_color),
        egui::StrokeKind::Inside,
    );
    let (icon_color, value_color) = if look.enabled {
        (c.text_secondary, c.text)
    } else {
        (c.text_disabled, c.text_disabled)
    };
    let icon = icon_galley(
        ui,
        t,
        material_font::icons::ICON_UNFOLD_MORE.outlined(),
        t.size.icon_sm,
        icon_color,
    );
    let icon_left = rect.right() - t.space.sm - icon.size().x;
    paint_galley(ui, egui::pos2(icon_left, rect.center().y), icon);
    let value_galley = text_galley(ui, value, t.font(t.text.body), value_color);
    let value_left = rect.left() + t.space.md;
    let clip = egui::Rect::from_min_max(
        egui::pos2(value_left, rect.top()),
        egui::pos2(icon_left - t.space.xs, rect.bottom()),
    );
    let value_pos = (egui::pos2(value_left, rect.center().y)
        - egui::vec2(0.0, value_galley.size().y / 2.0))
    .round_to_pixels(ui.pixels_per_point());
    ui.painter()
        .with_clip_rect(clip)
        .galley(value_pos, value_galley, egui::Color32::PLACEHOLDER);
    if look.focused {
        focus_ring(ui, t, rect, t.radius.md);
    }
    response
}

pub(crate) fn select_menu(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    value: &str,
    options: &[&str],
    width: f32,
) -> Option<usize> {
    let response = select(ui, t, name, value, width);
    let mut chosen = None;
    let frames_id = egui::Popup::default_response_id(&response).with("open-frames");
    let frames = ui.data(|d| d.get_temp::<u8>(frames_id)).unwrap_or(0);
    let shown = menu(t, &response, |ui| {
        egui::ScrollArea::vertical()
            .max_height(t.size.row * 14.0)
            .show(ui, |ui| {
                for (index, option) in options.iter().enumerate() {
                    let checked = *option == value;
                    let row = MenuRow {
                        checked: Some(checked),
                        ..MenuRow::new(option)
                    };
                    let row_response = menu_row(ui, t, row);
                    if checked && frames < 2 {
                        row_response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if row_response.clicked() {
                        chosen = Some(index);
                        ui.close();
                    }
                }
            });
    });
    if shown.is_some() {
        ui.data_mut(|d| d.insert_temp(frames_id, frames.saturating_add(1)));
    } else {
        ui.data_mut(|d| d.remove::<u8>(frames_id));
    }
    chosen.filter(|index| options.get(*index).is_some_and(|option| *option != value))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ColorChoice<'a> {
    pub(crate) label: &'a str,
    pub(crate) rgb: [u8; 3],
}

pub(crate) fn color_field(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    current: [u8; 3],
    choices: &[ColorChoice<'_>],
    width: f32,
) -> Option<[u8; 3]> {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(width, t.size.control), egui::Sense::click());
    let look = resolve_look(ui, &response);
    let picker_id = response.id.with("custom-color");
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response))
        || egui::Popup::is_id_open(ui.ctx(), picker_id);
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::Button, look.enabled, name);
        info.current_text_value = Some(
            choices
                .iter()
                .find(|choice| choice.rgb == current)
                .map_or_else(
                    || format!("#{:02X}{:02X}{:02X}", current[0], current[1], current[2]),
                    |choice| choice.label.to_owned(),
                ),
        );
        info
    });

    let c = &t.colors;
    let stroke_color = if look.hovered || look.pressed || open {
        c.border_hover
    } else {
        c.border
    };
    let fill = egui::Color32::from_rgb(current[0], current[1], current[2]);
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(t.radius.md),
        if look.enabled {
            fill
        } else {
            fill.gamma_multiply(0.5)
        },
        egui::Stroke::new(t.stroke.thin, stroke_color),
        egui::StrokeKind::Inside,
    );
    if look.focused {
        focus_ring(ui, t, rect, t.radius.md);
    }

    let mut picked = None;
    let mut open_custom = false;
    menu(t, &response, |ui| {
        for choice in choices {
            let row = MenuRow {
                checked: Some(choice.rgb == current),
                swatch: Some(egui::Color32::from_rgb(
                    choice.rgb[0],
                    choice.rgb[1],
                    choice.rgb[2],
                )),
                ..MenuRow::new(choice.label)
            };
            if menu_row(ui, t, row).clicked() {
                picked = Some(choice.rgb);
                ui.close();
            }
        }
        menu_separator(ui, t);
        if menu_row(ui, t, MenuRow::new("Custom…")).clicked() {
            open_custom = true;
        }
    });
    if open_custom {
        egui::Popup::open_id(ui.ctx(), picker_id);
    }
    egui::Popup::from_response(&response)
        .id(picker_id)
        .open_memory(None::<egui::SetOpenCommand>)
        .gap(t.space.xs)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(popover_frame(t))
        .show(|ui| {
            let mut rgb = current;
            if color_picker(ui, t, name, &mut rgb) {
                picked = Some(rgb);
            }
        });
    picked.filter(|rgb| *rgb != current)
}

pub(crate) fn list_row(
    ui: &mut egui::Ui,
    t: &Tokens,
    icon: Option<MaterialIcon>,
    label: &str,
    detail: Option<&str>,
    selected: bool,
) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), t.size.row),
        egui::Sense::click(),
    );
    if response.clicked() {
        response.request_focus();
    }
    let focus_key = egui::Id::unique("scriptcraft-kit-list-row-focus");
    let previous = ui.data(|d| d.get_temp::<egui::Id>(focus_key));
    if response.has_focus() {
        if previous != Some(response.id) {
            ui.data_mut(|d| d.insert_temp(focus_key, response.id));
            if matches!(
                response.focused_via(),
                Some(egui::FocusDirection::Up | egui::FocusDirection::Down)
            ) {
                response
                    .flags
                    .insert(egui::response::Flags::FAKE_PRIMARY_CLICKED);
                response.scroll_to_me(None);
            }
        }
    } else if previous == Some(response.id) {
        ui.data_mut(|d| d.remove::<egui::Id>(focus_key));
    }
    let look = resolve_look(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::ListBoxOption, look.enabled, selected, label)
    });

    let c = &t.colors;
    let fill = if selected {
        c.accent
    } else if look.enabled {
        hover_mix(
            ui,
            t,
            &response,
            look,
            egui::Color32::TRANSPARENT,
            c.fill_hover,
            c.fill_pressed,
        )
    } else {
        egui::Color32::TRANSPARENT
    };
    let (content, muted) = if !look.enabled {
        (c.text_disabled, c.text_disabled)
    } else if selected {
        (c.text_on_accent, c.text_on_accent.gamma_multiply(0.8))
    } else {
        (c.text, c.text_weak)
    };

    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(t.radius.sm), fill);
    let y = rect.center().y;
    let mut x = rect.left() + t.space.md;
    if let Some(icon) = icon {
        let galley = icon_galley(ui, t, icon, t.size.icon, content);
        let w = galley.size().x;
        paint_galley(ui, egui::pos2(x, y), galley);
        x += w + t.space.sm;
    }
    let detail_galley = detail.map(|d| text_galley(ui, d, t.font(t.text.small), muted));
    let label_right = detail_galley
        .as_ref()
        .map_or(rect.right() - t.space.md, |g| {
            rect.right() - t.space.md - g.size().x
        });
    let label_galley = text_galley(ui, label, t.font(t.text.body), content);
    let clip = egui::Rect::from_min_max(
        egui::pos2(x, rect.top()),
        egui::pos2(label_right, rect.bottom()),
    );
    let label_pos = (egui::pos2(x, y) - egui::vec2(0.0, label_galley.size().y / 2.0))
        .round_to_pixels(ui.pixels_per_point());
    ui.painter()
        .with_clip_rect(clip)
        .galley(label_pos, label_galley, egui::Color32::PLACEHOLDER);
    if let Some(galley) = detail_galley {
        paint_galley(ui, egui::pos2(label_right, y), galley);
    }
    if look.focused {
        focus_ring(ui, t, rect, t.radius.sm);
    }
    response
}

pub(crate) fn text_field(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    text: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let id = ui.make_persistent_id(name);
    let look = preview_look(ui).unwrap_or_else(|| Look {
        hovered: ui.ctx().read_response(id).is_some_and(|r| r.hovered()),
        pressed: false,
        focused: ui.memory(|m| m.has_focus(id)),
        enabled: ui.is_enabled(),
    });
    let c = &t.colors;
    let stroke_color = if look.focused {
        c.focus
    } else if look.hovered {
        c.border_hover
    } else {
        c.border
    };
    let frame = egui::Frame::new()
        .fill(if look.enabled {
            c.field
        } else {
            c.surface_sunken
        })
        .stroke(egui::Stroke::new(t.stroke.thin, stroke_color))
        .corner_radius(egui::CornerRadius::same(t.radius.md))
        .inner_margin(egui::Margin::symmetric(t.space.md as i8, 0));
    let response = ui
        .scope(|ui| {
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = c.accent.gamma_multiply(0.4);
            visuals.selection.stroke.color = c.focus;
            visuals.text_cursor.stroke.color = c.text;
            ui.add(
                egui::TextEdit::singleline(text)
                    .id(id)
                    .desired_width(width)
                    .min_size(egui::vec2(0.0, t.size.control))
                    .font(t.font(t.text.body))
                    .text_color(if look.enabled {
                        c.text
                    } else {
                        c.text_disabled
                    })
                    .hint_text(
                        egui::RichText::new(hint)
                            .font(t.font(t.text.body))
                            .color(c.text_weak),
                    )
                    .align(egui::Align2::LEFT_CENTER)
                    .frame(frame),
            )
        })
        .inner;
    if look.focused {
        ui.painter().rect_stroke(
            response.rect,
            egui::CornerRadius::same(t.radius.md),
            egui::Stroke::new(t.stroke.thick, c.focus),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::TextInput, look.enabled, name);
        info.current_text_value = Some(text.clone());
        info
    });
    response
}

pub(crate) fn stepper_field(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    text: &mut String,
    hint: &str,
    width: f32,
) -> (egui::Response, i8) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.xs;
        let field = text_field(ui, t, name, text, hint, width);
        let mut step = 0;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (up, label) in [(true, "up"), (false, "down")] {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(16.0, t.size.control / 2.0),
                    egui::Sense::click(),
                );
                let look = resolve_look(ui, &response);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        look.enabled,
                        format!("{name} {label}"),
                    )
                });
                let c = &t.colors;
                let fill = hover_mix(
                    ui,
                    t,
                    &response,
                    look,
                    egui::Color32::TRANSPARENT,
                    c.fill_hover,
                    c.fill_pressed,
                );
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(t.radius.sm), fill);
                let color = if look.enabled {
                    c.text_secondary
                } else {
                    c.text_disabled
                };
                let m = rect.center();
                let points = if up {
                    vec![
                        egui::pos2(m.x - 4.0, m.y + 2.0),
                        egui::pos2(m.x + 4.0, m.y + 2.0),
                        egui::pos2(m.x, m.y - 2.0),
                    ]
                } else {
                    vec![
                        egui::pos2(m.x - 4.0, m.y - 2.0),
                        egui::pos2(m.x + 4.0, m.y - 2.0),
                        egui::pos2(m.x, m.y + 2.0),
                    ]
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    points,
                    color,
                    egui::Stroke::NONE,
                ));
                if response.clicked() {
                    step = if up { 1 } else { -1 };
                }
            }
        });
        if field.has_focus() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowUp) {
                    step = 1;
                } else if i.key_pressed(egui::Key::ArrowDown) {
                    step = -1;
                }
            });
        }
        (field, step)
    })
    .inner
}

const COLOR_PICKER_WIDTH: f32 = 232.0;
const COLOR_PICKER_AREA_HEIGHT: f32 = 148.0;
const COLOR_PICKER_BAR_HEIGHT: f32 = 14.0;

#[derive(Clone)]
struct ColorPickerState {
    rgb: [u8; 3],
    hsv: [f32; 3],
    fields: [String; 4],
    wheel: bool,
}

impl ColorPickerState {
    fn new(rgb: [u8; 3]) -> Self {
        Self {
            rgb,
            hsv: hsv_from_rgb8(rgb),
            fields: color_picker_fields(rgb),
            wheel: false,
        }
    }

    fn set_rgb(&mut self, rgb: [u8; 3], keep: Option<usize>) {
        self.rgb = rgb;
        for (i, field) in color_picker_fields(rgb).into_iter().enumerate() {
            if Some(i) != keep {
                self.fields[i] = field;
            }
        }
    }
}

fn color_picker_fields(rgb: [u8; 3]) -> [String; 4] {
    [
        rgb[0].to_string(),
        rgb[1].to_string(),
        rgb[2].to_string(),
        format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]),
    ]
}

fn rgb8_from_hsv(hsv: [f32; 3]) -> [u8; 3] {
    egui::ecolor::rgb_from_hsv((hsv[0], hsv[1], hsv[2])).map(|c| (c * 255.0).round() as u8)
}

fn hsv_from_rgb8(rgb: [u8; 3]) -> [f32; 3] {
    let (h, s, v) = egui::ecolor::hsv_from_rgb(rgb.map(|c| f32::from(c) / 255.0));
    [h, s, v]
}

fn paint_gradient(
    ui: &egui::Ui,
    rect: egui::Rect,
    columns: usize,
    rows: usize,
    color_at: impl Fn(f32, f32) -> egui::Color32,
) {
    let mut mesh = egui::Mesh::default();
    for row in 0..=rows {
        let y = row as f32 / rows as f32;
        for column in 0..=columns {
            let x = column as f32 / columns as f32;
            let pos = egui::pos2(
                rect.left() + x * rect.width(),
                rect.top() + y * rect.height(),
            );
            mesh.colored_vertex(pos, color_at(x, y));
        }
    }
    let stride = columns as u32 + 1;
    for row in 0..rows as u32 {
        for column in 0..columns as u32 {
            let a = row * stride + column;
            let (b, c, d) = (a + 1, a + stride, a + stride + 1);
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(b, d, c);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

fn paint_picker_marker(painter: &egui::Painter, center: egui::Pos2) {
    painter.circle_stroke(center, 5.0, egui::Stroke::new(2.0, egui::Color32::WHITE));
    painter.circle_stroke(center, 6.5, egui::Stroke::new(1.0, egui::Color32::BLACK));
}

fn pointer_fraction(response: &egui::Response, rect: egui::Rect) -> Option<egui::Vec2> {
    let (true, Some(pos)) = (
        response.is_pointer_button_down_on(),
        response.interact_pointer_pos(),
    ) else {
        return None;
    };
    Some(egui::vec2(
        ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
        ((pos.y - rect.top()) / rect.height()).clamp(0.0, 1.0),
    ))
}

pub(crate) fn color_picker(ui: &mut egui::Ui, t: &Tokens, name: &str, rgb: &mut [u8; 3]) -> bool {
    ui.vertical(|ui| {
        ui.set_width(COLOR_PICKER_WIDTH);
        ui.spacing_mut().item_spacing = egui::vec2(t.space.sm, t.space.sm);
        let state_id = ui.make_persistent_id(name).with("picker");
        let stored = ui.data(|d| d.get_temp::<ColorPickerState>(state_id));
        let wheel = stored.as_ref().is_some_and(|s| s.wheel);
        let mut state = stored.filter(|s| s.rgb == *rgb).unwrap_or_else(|| {
            let mut state = ColorPickerState::new(*rgb);
            state.wheel = wheel;
            state
        });
        let mut changed = false;
        let border = egui::Stroke::new(t.stroke.thin, t.colors.border);
        let enabled = ui.is_enabled();

        let mut mode = usize::from(state.wheel);
        segmented(
            ui,
            t,
            &format!("{name} mode"),
            &["Square", "Wheel"],
            &mut mode,
        );
        state.wheel = mode == 1;

        let (area, area_response) = ui.allocate_exact_size(
            egui::vec2(COLOR_PICKER_WIDTH, COLOR_PICKER_AREA_HEIGHT),
            egui::Sense::click_and_drag(),
        );
        let (bar, bar_response) = ui.allocate_exact_size(
            egui::vec2(COLOR_PICKER_WIDTH, COLOR_PICKER_BAR_HEIGHT),
            egui::Sense::click_and_drag(),
        );
        let center = area.center();
        let radius = COLOR_PICKER_AREA_HEIGHT / 2.0 - 1.0;
        let mut dragged = false;
        if state.wheel {
            if let (true, Some(pos)) = (
                area_response.is_pointer_button_down_on(),
                area_response.interact_pointer_pos(),
            ) {
                let d = pos - center;
                state.hsv[1] = (d.length() / radius).min(1.0);
                state.hsv[0] = (d.y.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0);
                dragged = true;
            }
            if let Some(f) = pointer_fraction(&bar_response, bar) {
                state.hsv[2] = f.x;
                dragged = true;
            }
        } else {
            if let Some(f) = pointer_fraction(&area_response, area) {
                state.hsv[1] = f.x;
                state.hsv[2] = 1.0 - f.y;
                dragged = true;
            }
            if let Some(f) = pointer_fraction(&bar_response, bar) {
                state.hsv[0] = f.x.min(0.999);
                dragged = true;
            }
        }
        if dragged {
            let next = rgb8_from_hsv(state.hsv);
            if next != *rgb {
                *rgb = next;
                state.set_rgb(next, None);
                changed = true;
            }
        }
        let [hue, sat, val] = state.hsv;
        if state.wheel {
            area_response.widget_info(|| {
                egui::WidgetInfo::slider(
                    enabled,
                    f64::from(sat),
                    format!("{name} hue and saturation"),
                )
            });
            bar_response.widget_info(|| {
                egui::WidgetInfo::slider(enabled, f64::from(val), format!("{name} value"))
            });
        } else {
            area_response.widget_info(|| {
                egui::WidgetInfo::slider(
                    enabled,
                    f64::from(sat),
                    format!("{name} saturation and value"),
                )
            });
            bar_response.widget_info(|| {
                egui::WidgetInfo::slider(enabled, f64::from(hue), format!("{name} hue"))
            });
        }

        let color = |hsv: [f32; 3]| {
            let [r, g, b] = rgb8_from_hsv(hsv);
            egui::Color32::from_rgb(r, g, b)
        };
        if state.wheel {
            const RIM: usize = 72;
            let tau = std::f32::consts::TAU;
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(center, color([0.0, 0.0, val]));
            for i in 0..RIM {
                let f = i as f32 / RIM as f32;
                let angle = f * tau;
                mesh.colored_vertex(
                    center + radius * egui::vec2(angle.cos(), angle.sin()),
                    color([f, 1.0, val]),
                );
            }
            for i in 0..RIM as u32 {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % RIM as u32);
            }
            ui.painter().add(egui::Shape::mesh(mesh));
            ui.painter().circle_stroke(center, radius, border);
            let angle = hue * tau;
            paint_picker_marker(
                &ui.painter().with_clip_rect(area),
                center + radius * sat * egui::vec2(angle.cos(), angle.sin()),
            );
            paint_gradient(ui, bar, 16, 1, |x, _| color([hue, sat, x]));
        } else {
            paint_gradient(ui, area, 24, 24, |x, y| color([hue, x, 1.0 - y]));
            ui.painter().rect_stroke(
                area,
                egui::CornerRadius::ZERO,
                border,
                egui::StrokeKind::Inside,
            );
            paint_picker_marker(
                &ui.painter().with_clip_rect(area),
                egui::pos2(
                    area.left() + sat * area.width(),
                    area.top() + (1.0 - val) * area.height(),
                ),
            );
            paint_gradient(ui, bar, 36, 1, |x, _| color([x, 1.0, 1.0]));
        }
        let thumb_fraction = if state.wheel { val } else { hue };
        ui.painter().rect_stroke(
            bar,
            egui::CornerRadius::ZERO,
            border,
            egui::StrokeKind::Inside,
        );
        let thumb = egui::Rect::from_center_size(
            egui::pos2(bar.left() + thumb_fraction * bar.width(), bar.center().y),
            egui::vec2(3.0, bar.height()),
        );
        ui.painter()
            .rect_filled(thumb, egui::CornerRadius::ZERO, egui::Color32::WHITE);
        ui.painter().rect_stroke(
            thumb,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0, egui::Color32::BLACK),
            egui::StrokeKind::Outside,
        );

        ui.horizontal(|ui| {
            for (i, (label, channel)) in [("R", "red"), ("G", "green"), ("B", "blue")]
                .into_iter()
                .enumerate()
            {
                text(ui, t, TextKind::Note, label);
                let response = text_field(
                    ui,
                    t,
                    &format!("{name} {channel}"),
                    &mut state.fields[i],
                    "0",
                    30.0,
                );
                if response.changed() {
                    if let Ok(value) = state.fields[i].trim().parse::<u8>() {
                        rgb[i] = value;
                        state.hsv = hsv_from_rgb8(*rgb);
                        state.set_rgb(*rgb, Some(i));
                        changed = true;
                    }
                }
            }
        });

        ui.horizontal(|ui| {
            let (preview, _) =
                ui.allocate_exact_size(egui::vec2(28.0, t.size.control), egui::Sense::hover());
            let corner = egui::CornerRadius::same(t.radius.sm);
            ui.painter().rect_filled(
                preview,
                corner,
                egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
            );
            ui.painter()
                .rect_stroke(preview, corner, border, egui::StrokeKind::Inside);
            text(ui, t, TextKind::Note, "Hex");
            let response = text_field(
                ui,
                t,
                &format!("{name} hex"),
                &mut state.fields[3],
                "#RRGGBB",
                72.0,
            );
            if response.changed() {
                if let Some(parsed) = parse_hex_rgb(&state.fields[3]) {
                    *rgb = parsed;
                    state.hsv = hsv_from_rgb8(parsed);
                    state.set_rgb(parsed, Some(3));
                    changed = true;
                }
            }
        });

        state.rgb = *rgb;
        ui.data_mut(|d| d.insert_temp(state_id, state));
        changed
    })
    .inner
}

fn parse_hex_rgb(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    if text.len() != 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let pair = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).ok();
    Some([pair(0)?, pair(2)?, pair(4)?])
}

pub(crate) fn segmented(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    options: &[&str],
    selected: &mut usize,
) -> egui::Response {
    let c = &t.colors;
    let preview = preview_look(ui);
    let enabled = preview.map_or_else(|| ui.is_enabled(), |p| p.enabled);
    let label_width = options
        .iter()
        .map(|o| {
            text_galley(ui, o, t.font_strong(t.text.body), c.text)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let segment_width = label_width + 2.0 * t.space.lg;
    let size = egui::vec2(
        segment_width * options.len() as f32 + 2.0 * t.space.xxs,
        t.size.control,
    );
    let (track, mut response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let segment_rect = |i: usize| {
        egui::Rect::from_min_size(
            egui::pos2(
                track.left() + t.space.xxs + segment_width * i as f32,
                track.top(),
            ),
            egui::vec2(segment_width, size.y),
        )
    };
    let first_unselected = (0..options.len()).find(|&i| i != *selected);
    let segments: Vec<(usize, egui::Response)> = (0..options.len())
        .map(|i| {
            (
                i,
                ui.interact(segment_rect(i), response.id.with(i), egui::Sense::click()),
            )
        })
        .collect();

    ui.painter().rect_filled(
        track,
        egui::CornerRadius::same(t.radius.md),
        if enabled {
            c.fill
        } else {
            c.fill.gamma_multiply(0.5)
        },
    );
    let thumb_x = ui.ctx().animate_value_with_time(
        response.id.with("thumb"),
        segment_rect(*selected).left(),
        t.motion.normal,
    );
    let thumb = egui::Rect::from_min_size(
        egui::pos2(thumb_x, track.top() + t.space.xxs),
        egui::vec2(segment_width, size.y - 2.0 * t.space.xxs),
    );
    ui.painter().add(
        t.shadow
            .low
            .as_shape(thumb, egui::CornerRadius::same(t.radius.sm)),
    );
    ui.painter()
        .rect_filled(thumb, egui::CornerRadius::same(t.radius.sm), c.thumb);

    for (i, seg) in &segments {
        let i = *i;
        let is_selected = i == *selected;
        let look = match preview {
            Some(p) => Look {
                hovered: Some(i) == first_unselected,
                focused: is_selected,
                ..p
            },
            None => resolve_look(ui, seg),
        };
        let color = if !enabled {
            c.text_disabled
        } else if is_selected || look.hovered {
            c.text
        } else {
            c.text_secondary
        };
        let font = if is_selected {
            t.font_strong(t.text.body)
        } else {
            t.font(t.text.body)
        };
        let galley = text_galley(ui, options[i], font, color);
        let rect = segment_rect(i);
        let left_center = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.center().y);
        paint_galley(ui, left_center, galley);
        if look.focused {
            focus_ring(ui, t, rect.shrink(t.space.xxs), t.radius.sm);
        }
        seg.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, is_selected, options[i])
        });
    }

    if let Some((i, _)) = segments.iter().find(|(_, s)| s.clicked()) {
        if *selected != *i {
            *selected = *i;
            response.mark_changed();
        }
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioGroup, enabled, name));
    response
}

pub(crate) fn checkbox(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    checked: &mut bool,
) -> egui::Response {
    let c = &t.colors;
    let label_galley = text_galley(ui, label, t.font(t.text.body), c.text);
    let size = egui::vec2(
        t.size.icon + t.space.md + label_galley.size().x,
        t.size.control,
    );
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let look = resolve_look(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, look.enabled, *checked, label)
    });
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - t.size.icon / 2.0),
        egui::vec2(t.size.icon, t.size.icon),
    );
    let radius = egui::CornerRadius::same(t.radius.sm);
    let dim = |color: egui::Color32| {
        if look.enabled {
            color
        } else {
            color.gamma_multiply(0.5)
        }
    };
    if *checked {
        let fill = hover_mix(
            ui,
            t,
            &response,
            look,
            c.accent,
            c.accent_hover,
            c.accent_pressed,
        );
        ui.painter().rect_filled(box_rect, radius, dim(fill));
        let check = icon_galley(
            ui,
            t,
            material_font::icons::ICON_CHECK,
            t.size.icon_sm,
            c.text_on_accent,
        );
        let left_center = egui::pos2(
            box_rect.center().x - check.size().x / 2.0,
            box_rect.center().y,
        );
        paint_galley(ui, left_center, check);
    } else {
        ui.painter().rect_filled(box_rect, radius, dim(c.field));
        let border = if look.hovered {
            c.border_hover
        } else {
            c.border
        };
        ui.painter().rect_stroke(
            box_rect,
            radius,
            egui::Stroke::new(t.stroke.thin, dim(border)),
            egui::StrokeKind::Inside,
        );
    }
    let label_galley = if look.enabled {
        label_galley
    } else {
        text_galley(ui, label, t.font(t.text.body), c.text_disabled)
    };
    paint_galley(
        ui,
        egui::pos2(box_rect.right() + t.space.md, rect.center().y),
        label_galley,
    );
    if look.focused {
        focus_ring(ui, t, box_rect, t.radius.sm);
    }
    response
}

const SLIDER_THUMB_RADIUS: f32 = 7.0;
const SLIDER_TRACK_HEIGHT: f32 = 4.0;

pub(crate) fn slider(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    width: f32,
) -> egui::Response {
    let c = &t.colors;
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(width, t.size.control),
        egui::Sense::click_and_drag(),
    );
    let track = egui::Rect::from_min_max(
        egui::pos2(rect.left() + SLIDER_THUMB_RADIUS, rect.center().y),
        egui::pos2(rect.right() - SLIDER_THUMB_RADIUS, rect.center().y),
    );
    let (start, end) = (*range.start(), *range.end());
    let snap = |v: f32| ((v / step).round() * step).clamp(start, end);
    let mut candidate = *value;
    if let (true, Some(pos)) = (
        response.is_pointer_button_down_on(),
        response.interact_pointer_pos(),
    ) {
        let fraction = ((pos.x - track.left()) / track.width()).clamp(0.0, 1.0);
        candidate = snap(start + fraction * (end - start));
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            );
        });
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
            candidate = snap(candidate - step);
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
            candidate = snap(candidate + step);
        }
    }
    if candidate != *value {
        *value = candidate;
        response.mark_changed();
    }
    let look = resolve_look(ui, &response);
    response.widget_info(|| egui::WidgetInfo::slider(look.enabled, f64::from(*value), name));
    let dim = |color: egui::Color32| {
        if look.enabled {
            color
        } else {
            color.gamma_multiply(0.5)
        }
    };
    let shown = value.clamp(start, end);
    let fraction = if end > start {
        (shown - start) / (end - start)
    } else {
        0.0
    };
    let centre = egui::pos2(track.left() + fraction * track.width(), rect.center().y);
    let half = SLIDER_TRACK_HEIGHT / 2.0;
    let pill = egui::CornerRadius::same(t.radius.pill);
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(track.left(), centre.y - half),
            egui::pos2(track.right(), centre.y + half),
        ),
        pill,
        c.separator,
    );
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(track.left(), centre.y - half),
            egui::pos2(centre.x, centre.y + half),
        ),
        pill,
        dim(c.accent),
    );
    let thumb_rect =
        egui::Rect::from_center_size(centre, egui::Vec2::splat(SLIDER_THUMB_RADIUS * 2.0));
    ui.painter().add(t.shadow.low.as_shape(
        thumb_rect,
        egui::CornerRadius::same(SLIDER_THUMB_RADIUS as u8),
    ));
    ui.painter()
        .circle_filled(centre, SLIDER_THUMB_RADIUS, dim(c.thumb));
    let border = if look.hovered || look.pressed {
        c.border_hover
    } else {
        c.border
    };
    ui.painter().circle_stroke(
        centre,
        SLIDER_THUMB_RADIUS,
        egui::Stroke::new(t.stroke.thin, border),
    );
    if look.focused {
        focus_ring(ui, t, thumb_rect, SLIDER_THUMB_RADIUS as u8);
    }
    response
}

pub(crate) fn section_header(ui: &mut egui::Ui, t: &Tokens, title: &str) {
    ui.add_space(t.space.lg);
    let galley = text_galley(
        ui,
        title,
        t.font_strong(t.text.small),
        t.colors.text_secondary,
    );
    let (rect, response) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), galley.size().y),
        egui::Sense::hover(),
    );
    paint_galley(ui, rect.left_center(), galley);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, title));
    ui.add_space(t.space.xs);
}

const FORM_LABEL_WIDTH: f32 = 140.0;

pub(crate) fn form_row<R>(
    ui: &mut egui::Ui,
    t: &Tokens,
    label: &str,
    add_control: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let result = ui
        .horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(FORM_LABEL_WIDTH, t.size.control),
                egui::Sense::hover(),
            );
            let galley = text_galley(ui, label, t.font(t.text.body), t.colors.text_secondary);
            paint_galley(ui, rect.left_center(), galley);
            ui.add_space(t.space.md);
            add_control(ui)
        })
        .inner;
    ui.add_space(t.space.sm);
    result
}

pub(crate) fn dialog_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::new()
        .fill(t.colors.surface)
        .inner_margin(egui::Margin::same(t.space.xl as i8))
}

pub(crate) fn well<R>(
    ui: &mut egui::Ui,
    t: &Tokens,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(t.colors.field)
        .stroke(egui::Stroke::new(t.stroke.thin, t.colors.border))
        .corner_radius(t.radius.md)
        .inner_margin(egui::Margin::same(t.space.xs as i8))
        .show(ui, add_contents)
        .inner
}

pub(crate) fn footer<R>(
    ui: &mut egui::Ui,
    t: &Tokens,
    add_buttons: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), t.size.control),
        egui::Layout::right_to_left(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = t.space.md;
            add_buttons(ui)
        },
    )
    .inner
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextKind {
    Title,
    Strong,
    Body,
    Note,
    Danger,
    Warning,
}

pub(crate) fn text(ui: &mut egui::Ui, t: &Tokens, kind: TextKind, text: &str) -> egui::Response {
    let (font, color) = match kind {
        TextKind::Title => (t.font_strong(t.text.title), t.colors.text),
        TextKind::Strong => (t.font_strong(t.text.body), t.colors.text),
        TextKind::Body => (t.font(t.text.body), t.colors.text),
        TextKind::Note => (t.font(t.text.small), t.colors.text_weak),
        TextKind::Danger => (t.font(t.text.body), t.colors.danger),
        TextKind::Warning => (t.font(t.text.body), t.colors.warning),
    };
    let color = if ui.is_enabled() || matches!(kind, TextKind::Danger | TextKind::Warning) {
        color
    } else {
        t.colors.text_disabled
    };
    ui.label(egui::RichText::new(text).font(font).color(color))
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MenuRow<'a> {
    pub(crate) icon: Option<MaterialIcon>,
    pub(crate) label: &'a str,
    pub(crate) shortcut: Option<&'a str>,
    pub(crate) checked: Option<bool>,
    pub(crate) swatch: Option<egui::Color32>,
}

impl<'a> MenuRow<'a> {
    pub(crate) const fn new(label: &'a str) -> Self {
        Self {
            icon: None,
            label,
            shortcut: None,
            checked: None,
            swatch: None,
        }
    }
}

const MENU_LEADING_SLOT: f32 = 20.0;

fn menu_config(t: &Tokens) -> egui::menu::MenuConfig {
    let fill = t.colors.surface_raised;
    let stroke = egui::Stroke::new(t.stroke.thin, t.colors.border);
    let radius = egui::CornerRadius::same(t.radius.lg);
    let shadow = t.shadow.mid;
    egui::menu::MenuConfig::new().style(move |style: &mut egui::Style| {
        style.visuals.window_fill = fill;
        style.visuals.window_stroke = stroke;
        style.visuals.menu_corner_radius = radius;
        style.visuals.popup_shadow = shadow;
        style.spacing.menu_margin = egui::Margin::same(4);
        style.spacing.item_spacing = egui::vec2(0.0, 0.0);
    })
}

fn show_menu<R>(
    popup: egui::Popup<'_>,
    t: &Tokens,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let config = menu_config(t);
    popup
        .close_behavior(config.close_behavior)
        .gap(t.space.xs)
        .style(config.style.clone())
        .info(
            egui::UiStackInfo::new(egui::UiKind::Menu)
                .with_tag_value(egui::menu::MenuConfig::MENU_CONFIG_TAG, config),
        )
        .show(|ui| {
            ui.set_min_width(200.0);
            add_contents(ui)
        })
        .map(|r| r.inner)
}

pub(crate) fn menu<R>(
    t: &Tokens,
    anchor: &egui::Response,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    show_menu(egui::Popup::menu(anchor), t, add_contents)
}

pub(crate) fn context_menu<R>(
    t: &Tokens,
    target: &egui::Response,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    show_menu(egui::Popup::context_menu(target), t, add_contents)
}

fn paint_menu_row(
    ui: &mut egui::Ui,
    t: &Tokens,
    row: MenuRow<'_>,
    chevron: bool,
) -> egui::Response {
    let label_width = text_galley(ui, row.label, t.font(t.text.body), t.colors.text)
        .size()
        .x;
    let shortcut_width = row.shortcut.map(|s| {
        text_galley(ui, s, t.font(t.text.small), t.colors.text_weak)
            .size()
            .x
    });
    let both_leading = row.checked.is_some() && (row.icon.is_some() || row.swatch.is_some());
    let leading = if both_leading {
        2.0 * MENU_LEADING_SLOT
    } else {
        MENU_LEADING_SLOT
    };
    let width = t.space.md
        + leading
        + label_width
        + shortcut_width.map_or(0.0, |w| t.space.xl + w)
        + if chevron {
            t.space.md + t.size.icon_sm
        } else {
            0.0
        }
        + t.space.md;
    let (rect, response) =
        ui.allocate_at_least(egui::vec2(width, t.size.row), egui::Sense::click());
    let look = resolve_look(ui, &response);
    match row.checked {
        Some(checked) => response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::MenuItemCheckBox,
                look.enabled,
                checked,
                row.label,
            )
        }),
        None => response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MenuItem, look.enabled, row.label)
        }),
    }

    let c = &t.colors;
    if look.enabled {
        let highlight = Look {
            hovered: look.hovered || look.focused,
            ..look
        };
        let fill = hover_mix(
            ui,
            t,
            &response,
            highlight,
            egui::Color32::TRANSPARENT,
            c.fill_hover,
            c.fill_pressed,
        );
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(t.radius.sm), fill);
    }
    let (text, weak) = if look.enabled {
        (c.text, c.text_weak)
    } else {
        (c.text_disabled, c.text_disabled)
    };

    let y = rect.center().y;
    let left = rect.left() + t.space.md;
    let check = row.checked == Some(true);
    if check {
        paint_galley(
            ui,
            egui::pos2(left, y),
            icon_galley(
                ui,
                t,
                material_font::icons::ICON_CHECK,
                t.size.icon_sm,
                text,
            ),
        );
    }
    if let Some(icon) = row.icon.filter(|_| both_leading || !check) {
        let icon_left = if both_leading {
            left + MENU_LEADING_SLOT
        } else {
            left
        };
        paint_galley(
            ui,
            egui::pos2(icon_left, y),
            icon_galley(ui, t, icon, t.size.icon, text),
        );
    }
    if let Some(color) = row.swatch {
        let slot_left = if both_leading {
            left + MENU_LEADING_SLOT
        } else {
            left
        };
        let centre = egui::pos2(slot_left + 0.5 * t.size.icon, y);
        ui.painter().circle_filled(centre, 5.0, color);
        ui.painter().circle_stroke(
            centre,
            5.0,
            egui::Stroke::new(t.stroke.thin, t.colors.border),
        );
    }
    paint_galley(
        ui,
        egui::pos2(left + leading, y),
        text_galley(ui, row.label, t.font(t.text.body), text),
    );
    let mut right = rect.right() - t.space.md;
    if chevron {
        let galley = icon_galley(
            ui,
            t,
            material_font::icons::ICON_CHEVRON_RIGHT,
            t.size.icon_sm,
            weak,
        );
        right -= galley.size().x;
        paint_galley(ui, egui::pos2(right, y), galley);
        right -= t.space.md;
    }
    if let Some(s) = row.shortcut {
        let galley = text_galley(ui, s, t.font(t.text.small), weak);
        paint_galley(ui, egui::pos2(right - galley.size().x, y), galley);
    }
    response
}

pub(crate) fn menu_row(ui: &mut egui::Ui, t: &Tokens, row: MenuRow<'_>) -> egui::Response {
    paint_menu_row(ui, t, row, false)
}

pub(crate) fn menu_separator(ui: &mut egui::Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_at_least(
        egui::vec2(0.0, t.stroke.thin + 2.0 * t.space.xs),
        egui::Sense::hover(),
    );
    ui.painter().hline(
        rect.shrink2(egui::vec2(t.space.md, 0.0)).x_range(),
        rect.center().y,
        egui::Stroke::new(t.stroke.thin, t.colors.separator),
    );
}

const MENU_SWATCH_RADIUS: f32 = 7.0;

pub(crate) fn menu_swatch_grid(
    ui: &mut egui::Ui,
    t: &Tokens,
    swatches: &[Option<egui::Color32>],
    selected: Option<usize>,
    columns: usize,
) -> Option<usize> {
    let columns = columns.max(1);
    let mut clicked = None;
    for (row_index, row) in swatches.chunks(columns).enumerate() {
        ui.horizontal(|ui| {
            ui.add_space(t.space.sm);
            for (column, swatch) in row.iter().enumerate() {
                let (rect, response) = ui
                    .allocate_exact_size(egui::vec2(t.size.row, t.size.row), egui::Sense::click());
                let look = resolve_look(ui, &response);
                let index = row_index * columns + column;
                let center = rect.center();
                let painter = ui.painter();
                match swatch {
                    Some(color) => {
                        painter.circle_filled(center, MENU_SWATCH_RADIUS, *color);
                    }
                    None => {
                        painter.circle_stroke(
                            center,
                            MENU_SWATCH_RADIUS - 0.5 * t.stroke.thick,
                            egui::Stroke::new(t.stroke.thick, t.colors.text_weak),
                        );
                        let offset = 0.7 * MENU_SWATCH_RADIUS;
                        painter.line_segment(
                            [
                                center + egui::vec2(-offset, offset),
                                center + egui::vec2(offset, -offset),
                            ],
                            egui::Stroke::new(t.stroke.thick, t.colors.danger),
                        );
                    }
                }
                let ring = if Some(index) == selected {
                    Some(egui::Stroke::new(t.stroke.thick, t.colors.accent))
                } else if look.enabled && look.hovered {
                    Some(egui::Stroke::new(t.stroke.thin, t.colors.border_hover))
                } else {
                    None
                };
                if let Some(stroke) = ring {
                    painter.circle_stroke(center, MENU_SWATCH_RADIUS + 3.0, stroke);
                }
                if response.clicked() {
                    clicked = Some(index);
                }
            }
            ui.add_space(t.space.sm);
        });
    }
    clicked
}

pub(crate) fn submenu<R>(
    ui: &mut egui::Ui,
    t: &Tokens,
    row: MenuRow<'_>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let response = paint_menu_row(ui, t, row, true);
    egui::menu::SubMenu::new()
        .show(ui, &response, add_contents)
        .map(|r| r.inner)
}

pub(crate) fn popover<R>(
    t: &Tokens,
    anchor: &egui::Response,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    egui::Popup::from_toggle_button_response(anchor)
        .gap(t.space.xs)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(popover_frame(t))
        .show(add_contents)
        .map(|r| r.inner)
}

fn popover_frame(t: &Tokens) -> egui::Frame {
    egui::Frame::new()
        .fill(t.colors.surface_raised)
        .stroke(egui::Stroke::new(t.stroke.thin, t.colors.border))
        .corner_radius(egui::CornerRadius::same(t.radius.lg))
        .inner_margin(egui::Margin::same(12))
        .shadow(t.shadow.mid)
}

pub(crate) fn modal<R>(
    ctx: &egui::Context,
    t: &Tokens,
    id: egui::Id,
    top_offset: Option<f32>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    let mut area = egui::Modal::default_area(id);
    if let Some(y) = top_offset {
        area = area.anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, y));
    }
    let frame = egui::Frame::new()
        .fill(t.colors.surface_raised)
        .stroke(egui::Stroke::new(t.stroke.thin, t.colors.border))
        .corner_radius(egui::CornerRadius::same(t.radius.lg))
        .inner_margin(egui::Margin::same(8))
        .shadow(t.shadow.high);
    egui::Modal::new(id)
        .area(area)
        .backdrop_color(t.colors.shadow)
        .frame(frame)
        .show(ctx, add_contents)
}

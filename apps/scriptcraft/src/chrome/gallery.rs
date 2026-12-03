use super::kit::{self, ButtonKind};
use super::theme::ResolvedAppearance;
use super::theme_specs::ThemeSpec;
use super::tokens::Tokens;
use crate::presentation::material_font::{self, icons, MaterialIcon};
use eframe::egui;

pub(crate) struct GalleryState {
    appearance: ResolvedAppearance,
    last_action: String,
    bold: bool,
    italic: bool,
    underline: bool,
    list_selected: usize,
    field_empty: String,
    field_filled: String,
    view_index: usize,
    align_index: usize,
    show_ruler: bool,
    show_invisibles: bool,
    toolbar_segmented_width: f32,
    modal_open: bool,
    modal_query: String,
    modal_selected: usize,
    check_a: bool,
    check_b: bool,
    slider_value: f32,
    swatch: usize,
    select_index: usize,
    picker_rgb: [u8; 3],
    field_rgb: [u8; 3],
    stepper_text: String,
    long_select_index: usize,
}

impl GalleryState {
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        let appearance = match ctx.theme() {
            egui::Theme::Light => ResolvedAppearance::Day,
            egui::Theme::Dark => ResolvedAppearance::Night,
        };
        Self {
            appearance,
            last_action: String::new(),
            bold: false,
            italic: false,
            underline: false,
            list_selected: 0,
            field_empty: String::new(),
            field_filled: "INT. KITCHEN — NIGHT".to_owned(),
            view_index: 0,
            align_index: 0,
            show_ruler: true,
            show_invisibles: false,
            toolbar_segmented_width: 220.0,
            modal_open: false,
            modal_query: String::new(),
            modal_selected: 0,
            check_a: true,
            check_b: false,
            slider_value: 2.0,
            swatch: 0,
            select_index: 0,
            picker_rgb: [226, 152, 221],
            field_rgb: [0, 0, 0],
            stepper_text: "1.500".to_owned(),
            long_select_index: 25,
        }
    }
}

fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-gallery")
}

pub(crate) fn show_if_open(gallery: &mut Option<GalleryState>, root_ctx: &egui::Context) {
    let Some(state) = gallery.as_mut() else {
        return;
    };
    let builder = egui::ViewportBuilder::default()
        .with_title("ScriptCraft Gallery")
        .with_inner_size([960.0, 720.0])
        .with_min_inner_size([640.0, 480.0])
        .with_resizable(true);
    let mut close = false;
    root_ctx.show_viewport_immediate(viewport_id(), builder, |ui, class| {
        if class != egui::ViewportClass::Immediate
            || ui.ctx().input(|i| i.viewport().close_requested())
        {
            close = true;
            return;
        }
        show_contents(ui, state);
    });
    if close {
        *gallery = None;
    }
}

fn text_panel(ui: &mut egui::Ui, t: &Tokens) {
    section(ui, t, "Text");
    ui.horizontal_top(|ui| {
        for fill in [t.colors.surface, t.colors.bar, t.colors.surface_raised] {
            egui::Frame::new()
                .fill(fill)
                .inner_margin(egui::Margin::same(12))
                .corner_radius(egui::CornerRadius::same(t.radius.lg))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        for size in [t.text.caption, t.text.small, t.text.body, t.text.emphasis] {
                            let line = "Scene 12 · INT. KITCHEN — NIGHT · Page 34 of 112";
                            for (text, color) in [
                                (line, t.colors.text),
                                (
                                    "Mores and Continueds   Dual Dialogue   Title Page…",
                                    t.colors.text_secondary,
                                ),
                                ("⌘S  ⇧⌘Z  Ctrl+Shift+0  1,204 words", t.colors.text_weak),
                            ] {
                                ui.label(egui::RichText::new(text).font(t.font(size)).color(color));
                            }
                            ui.label(
                                egui::RichText::new(line)
                                    .font(t.font_strong(size))
                                    .color(t.colors.text),
                            );
                            ui.add_space(t.space.sm);
                        }
                    });
                });
        }
    });
    ui.add_space(t.space.lg);
    ui.scope(|ui| {
        ui.set_max_width(520.0);
        ui.label(
            egui::RichText::new(
                "A screenplay is a document that wants to become something else. Every line \
                 on the page is an instruction to a crew, a cast, and an audience who have \
                 not yet gathered. The editor should disappear while the writer works, \
                 keeping the margins honest, the numbering steady, and the pagination \
                 faithful to what will eventually be printed. When the interface does speak, \
                 it should do so quietly, in a typeface that stays legible at small sizes \
                 and never competes with the words being written.",
            )
            .font(t.font(t.text.body))
            .color(t.colors.text),
        );
    });
}

fn show_contents(ui: &mut egui::Ui, state: &mut GalleryState) {
    let tokens = Tokens::new(state.appearance);
    *ui.visuals_mut() = if tokens.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    ui.visuals_mut().override_text_color = Some(tokens.colors.text);

    egui::Panel::top("gallery-header")
        .frame(
            egui::Frame::new()
                .fill(tokens.colors.bar)
                .inner_margin(egui::Margin::symmetric(12, 8)),
        )
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Gallery").font(tokens.font_strong(tokens.text.title)),
                );
                let names = ResolvedAppearance::ALL.map(|a| ThemeSpec::for_appearance(a).name);
                let mut index = ResolvedAppearance::ALL
                    .iter()
                    .position(|a| *a == state.appearance)
                    .unwrap_or(0);
                if kit::segmented(ui, &tokens, "Appearance", &names, &mut index).changed() {
                    state.appearance = ResolvedAppearance::ALL[index];
                    ui.ctx().request_repaint();
                }
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(tokens.colors.surface)
                .inner_margin(egui::Margin::same(16)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    text_panel(ui, &tokens);
                    components(ui, &tokens, state);
                    compositions(ui, &tokens, state);
                    token_sheet(ui, &tokens);
                });
        });
}

const PREVIEW_LOOKS: [(&str, kit::Look); 5] = [
    (
        "rest",
        kit::Look {
            hovered: false,
            pressed: false,
            focused: false,
            enabled: true,
        },
    ),
    (
        "hover",
        kit::Look {
            hovered: true,
            pressed: false,
            focused: false,
            enabled: true,
        },
    ),
    (
        "pressed",
        kit::Look {
            hovered: true,
            pressed: true,
            focused: false,
            enabled: true,
        },
    ),
    (
        "focused",
        kit::Look {
            hovered: false,
            pressed: false,
            focused: true,
            enabled: true,
        },
    ),
    (
        "disabled",
        kit::Look {
            hovered: false,
            pressed: false,
            focused: false,
            enabled: false,
        },
    ),
];

fn states_row(ui: &mut egui::Ui, t: &Tokens, add_contents: impl Fn(&mut egui::Ui, &Tokens)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.xl;
        for (name, look) in PREVIEW_LOOKS {
            ui.vertical(|ui| {
                ui.push_id(name, |ui| {
                    kit::with_preview(ui, look, |ui| add_contents(ui, t))
                });
                caption(ui, t, name);
            });
        }
    });
}

fn components(ui: &mut egui::Ui, t: &Tokens, state: &mut GalleryState) {
    const KINDS: [(ButtonKind, &str); 4] = [
        (ButtonKind::Primary, "Save"),
        (ButtonKind::Secondary, "Cancel"),
        (ButtonKind::Ghost, "Options"),
        (ButtonKind::Danger, "Delete"),
    ];
    let kind_icon = |label: &str| (label == "Save").then_some(icons::ICON_SAVE);

    section(ui, t, "Button");
    ui.horizontal(|ui| {
        for (kind, label) in KINDS {
            if kit::button(ui, t, kind, kind_icon(label), label).clicked() {
                state.last_action = label.to_owned();
            }
        }
    });
    caption(ui, t, &format!("Last action: {}", state.last_action));
    for (kind, label) in KINDS {
        states_row(ui, t, |ui, t| {
            kit::button(ui, t, kind, kind_icon(label), label);
        });
    }
    ui.add_enabled_ui(false, |ui| {
        ui.horizontal(|ui| {
            for (kind, label) in KINDS {
                kit::button(ui, t, kind, kind_icon(label), label);
            }
        });
    });

    section(ui, t, "IconButton");
    ui.horizontal(|ui| {
        for (icon, name, value) in [
            (icons::ICON_FORMAT_BOLD, "Bold", &mut state.bold),
            (icons::ICON_FORMAT_ITALIC, "Italic", &mut state.italic),
            (
                icons::ICON_FORMAT_UNDERLINED,
                "Underline",
                &mut state.underline,
            ),
        ] {
            if kit::icon_button(ui, t, icon, name, *value).clicked() {
                *value = !*value;
            }
        }
    });
    for selected in [false, true] {
        states_row(ui, t, |ui, t| {
            kit::icon_button(ui, t, icons::ICON_FORMAT_BOLD, "Bold", selected);
        });
    }

    section(ui, t, "Toolbar");
    const ALIGN_ICONS: [MaterialIcon; 4] = [
        icons::ICON_FORMAT_ALIGN_LEFT,
        icons::ICON_FORMAT_ALIGN_CENTER,
        icons::ICON_FORMAT_ALIGN_RIGHT,
        icons::ICON_FORMAT_ALIGN_JUSTIFY,
    ];
    const ALIGN_NAMES: [&str; 4] = ["Left", "Center", "Right", "Justify"];
    ui.horizontal(|ui| {
        let width = kit::toolbar_item_width(ui, t, "Save", false);
        let save = kit::ToolbarItem {
            icon: icons::ICON_SAVE.outlined(),
            label: "Save",
            name: "Save",
            chevron: false,
            selected: false,
        };
        if kit::toolbar_item(ui, t, save, width).clicked() {
            state.last_action = "Save".to_owned();
        }
        let width = kit::toolbar_item_width(ui, t, "Views", true);
        let views = kit::ToolbarItem {
            icon: icons::ICON_WEB_ASSET.outlined(),
            label: "Views",
            name: "Views",
            chevron: true,
            selected: false,
        };
        let response = kit::toolbar_item(ui, t, views, width);
        demo_menu(t, state, &response);
        let width = kit::toolbar_group_width(ui, t, "Styles", 3);
        let styles = [
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_BOLD,
                name: "Bold",
                selected: state.bold,
            },
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_ITALIC,
                name: "Italic",
                selected: state.italic,
            },
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_UNDERLINED,
                name: "Underline",
                selected: state.underline,
            },
        ];
        match kit::toolbar_group(ui, t, "Styles", &styles, width) {
            Some(0) => state.bold = !state.bold,
            Some(1) => state.italic = !state.italic,
            Some(2) => state.underline = !state.underline,
            _ => {}
        }
        let width = kit::toolbar_group_width(ui, t, "Alignment", 4);
        let align: [kit::ToolbarChoice; 4] = std::array::from_fn(|i| kit::ToolbarChoice {
            icon: ALIGN_ICONS[i],
            name: ALIGN_NAMES[i],
            selected: state.align_index == i,
        });
        if let Some(i) = kit::toolbar_group(ui, t, "Alignment", &align, width) {
            state.align_index = i;
        }
        kit::toolbar_select(ui, t, "Elements", "Action", "Elements", 128.0);
    });
    for (selected, chevron) in [(false, false), (false, true), (true, false)] {
        states_row(ui, t, |ui, t| {
            let width = kit::toolbar_item_width(ui, t, "Views", chevron);
            let item = kit::ToolbarItem {
                icon: icons::ICON_WEB_ASSET.outlined(),
                label: "Views",
                name: "Views",
                chevron,
                selected,
            };
            kit::toolbar_item(ui, t, item, width);
        });
    }
    states_row(ui, t, |ui, t| {
        let width = kit::toolbar_group_width(ui, t, "Styles", 3);
        let choices = [
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_BOLD,
                name: "Bold",
                selected: true,
            },
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_ITALIC,
                name: "Italic",
                selected: false,
            },
            kit::ToolbarChoice {
                icon: icons::ICON_FORMAT_UNDERLINED,
                name: "Underline",
                selected: false,
            },
        ];
        kit::toolbar_group(ui, t, "Styles", &choices, width);
    });
    states_row(ui, t, |ui, t| {
        kit::toolbar_select(ui, t, "Elements", "Action", "Elements", 128.0);
    });

    section(ui, t, "ListRow");
    const ROWS: [(&str, &str); 6] = [
        ("Scene Heading", "⌘1"),
        ("Action", "⌘2"),
        ("Character", "⌘3"),
        ("Parenthetical", "⌘4"),
        ("Dialogue", "⌘5"),
        ("Transition", "⌘6"),
    ];
    ui.vertical(|ui| {
        ui.set_width(280.0);
        for (i, (label, detail)) in ROWS.into_iter().enumerate() {
            let selected = state.list_selected == i;
            let row = kit::list_row(
                ui,
                t,
                Some(icons::ICON_NOTES),
                label,
                Some(detail),
                selected,
            );
            if row.clicked() {
                state.list_selected = i;
            }
        }
    });
    for selected in [false, true] {
        states_row(ui, t, |ui, t| {
            ui.set_width(200.0);
            kit::list_row(
                ui,
                t,
                Some(icons::ICON_NOTES),
                "Action",
                Some("⌘2"),
                selected,
            );
        });
    }

    section(ui, t, "TextField");
    ui.horizontal(|ui| {
        kit::text_field(
            ui,
            t,
            "Search",
            &mut state.field_empty,
            "Search scenes",
            220.0,
        );
        kit::text_field(ui, t, "Scene heading", &mut state.field_filled, "", 220.0);
        ui.add_enabled_ui(false, |ui| {
            kit::text_field(
                ui,
                t,
                "Disabled field",
                &mut String::new(),
                "Disabled",
                220.0,
            );
        });
    });
    states_row(ui, t, |ui, t| {
        let mut text = state.field_filled.clone();
        kit::text_field(ui, t, "Preview field", &mut text, "", 160.0);
    });
    let (_, step) = kit::stepper_field(
        ui,
        t,
        "Gallery stepper",
        &mut state.stepper_text,
        "0.000",
        96.0,
    );
    if step != 0 {
        let value =
            state.stepper_text.trim().parse::<f64>().unwrap_or(0.0) + 0.125 * f64::from(step);
        state.stepper_text = format!("{value:.3}");
    }

    section(ui, t, "SegmentedControl");
    ui.horizontal(|ui| {
        kit::segmented(
            ui,
            t,
            "View",
            &["Script", "Beat Board", "Story Map"],
            &mut state.view_index,
        );
        kit::segmented(
            ui,
            t,
            "Alignment",
            &["Left", "Center", "Right", "Justify"],
            &mut state.align_index,
        );
    });
    states_row(ui, t, |ui, t| {
        let mut index = 1;
        kit::segmented(
            ui,
            t,
            "Preview segmented",
            &["One", "Two", "Three"],
            &mut index,
        );
    });

    section(ui, t, "Menu");
    ui.horizontal(|ui| {
        let anchor = kit::button(ui, t, ButtonKind::Secondary, None, "File");
        demo_menu(t, state, &anchor);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let anchor = kit::button(ui, t, ButtonKind::Secondary, None, "Edge menu");
            demo_menu(t, state, &anchor);
        });
    });
    ui.add_space(t.space.lg);
    let (rect, target) = ui.allocate_exact_size(egui::vec2(280.0, 64.0), egui::Sense::click());
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(t.radius.md),
        t.colors.surface_sunken,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "Right-click here",
        t.font(t.text.body),
        t.colors.text_secondary,
    );
    kit::context_menu(t, &target, |ui| {
        for (icon, label, shortcut) in [
            (icons::ICON_CONTENT_CUT, "Cut", "⌘X"),
            (icons::ICON_CONTENT_COPY, "Copy", "⌘C"),
            (icons::ICON_CONTENT_PASTE, "Paste", "⌘V"),
        ] {
            let row = kit::MenuRow {
                icon: Some(icon),
                shortcut: Some(shortcut),
                ..kit::MenuRow::new(label)
            };
            if kit::menu_row(ui, t, row).clicked() {
                state.last_action = label.to_owned();
            }
        }
        kit::menu_separator(ui, t);
        let swatches = std::iter::once(None)
            .chain(
                scriptcraft_model::formatted_text::InlineColor::MENU_PALETTE
                    .iter()
                    .map(|color| {
                        let [red, green, blue] = color.rgb8();
                        Some(egui::Color32::from_rgb(red, green, blue))
                    }),
            )
            .collect::<Vec<_>>();
        if let Some(index) = kit::menu_swatch_grid(ui, t, &swatches, Some(state.swatch), 7) {
            state.swatch = index;
            state.last_action = format!("Swatch {index}");
        }
    });
    ui.add_space(t.space.lg);
    egui::Frame::new()
        .fill(t.colors.surface_raised)
        .stroke(egui::Stroke::new(t.stroke.thin, t.colors.border))
        .corner_radius(egui::CornerRadius::same(t.radius.lg))
        .shadow(t.shadow.mid)
        .inner_margin(egui::Margin::same(4))
        .show(ui, |ui| {
            ui.set_width(240.0);
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                kit::menu_row(ui, t, kit::MenuRow::new("Plain"));
                kit::with_preview(
                    ui,
                    kit::Look {
                        hovered: true,
                        pressed: false,
                        focused: false,
                        enabled: true,
                    },
                    |ui| {
                        kit::menu_row(
                            ui,
                            t,
                            kit::MenuRow {
                                icon: Some(icons::ICON_SAVE),
                                shortcut: Some("⌘S"),
                                ..kit::MenuRow::new("Icon and shortcut")
                            },
                        )
                    },
                );
                kit::menu_separator(ui, t);
                kit::menu_row(
                    ui,
                    t,
                    kit::MenuRow {
                        checked: Some(true),
                        ..kit::MenuRow::new("Checked")
                    },
                );
                ui.add_enabled_ui(false, |ui| {
                    kit::menu_row(ui, t, kit::MenuRow::new("Disabled"));
                });
            });
        });
    section(ui, t, "Checkbox");
    states_row(ui, t, |ui, t| {
        let mut on = true;
        kit::checkbox(ui, t, "Match Characters", &mut on);
    });
    states_row(ui, t, |ui, t| {
        let mut off = false;
        kit::checkbox(ui, t, "Match Characters", &mut off);
    });
    kit::checkbox(ui, t, "Show ruler", &mut state.check_a);
    kit::checkbox(ui, t, "Show Outline Editor", &mut state.check_b);
    section(ui, t, "Select");
    states_row(ui, t, |ui, t| {
        kit::select(ui, t, "Element", "Action", 160.0);
    });
    const SELECT_OPTIONS: [&str; 4] = ["General", "Scene Heading", "Action", "Character"];
    let current = SELECT_OPTIONS
        .get(state.select_index)
        .copied()
        .unwrap_or("");
    if let Some(index) = kit::select_menu(ui, t, "Gallery select", current, &SELECT_OPTIONS, 160.0)
    {
        state.select_index = index;
    }
    let long = (1..=40)
        .map(|n| format!("Option {n:02}"))
        .collect::<Vec<_>>();
    let long_options = long.iter().map(String::as_str).collect::<Vec<&str>>();
    let long_current = long_options
        .get(state.long_select_index)
        .copied()
        .unwrap_or("");
    if let Some(index) = kit::select_menu(
        ui,
        t,
        "Gallery long select",
        long_current,
        &long_options,
        160.0,
    ) {
        state.long_select_index = index;
    }
    section(ui, t, "ColorPicker");
    kit::color_picker(ui, t, "Gallery colour picker", &mut state.picker_rgb);
    caption(ui, t, &format!("rgb {:?}", state.picker_rgb));
    section(ui, t, "ColorField");
    const FIELD_CHOICES: [kit::ColorChoice<'static>; 4] = [
        kit::ColorChoice {
            label: "Default",
            rgb: [0, 0, 0],
        },
        kit::ColorChoice {
            label: "Red",
            rgb: [255, 0, 0],
        },
        kit::ColorChoice {
            label: "Yellow",
            rgb: [255, 255, 0],
        },
        kit::ColorChoice {
            label: "Blue",
            rgb: [0, 0, 255],
        },
    ];
    states_row(ui, t, |ui, t| {
        kit::color_field(ui, t, "Colour", [226, 152, 221], &FIELD_CHOICES, 56.0);
    });
    if let Some(rgb) = kit::color_field(
        ui,
        t,
        "Gallery colour field",
        state.field_rgb,
        &FIELD_CHOICES,
        56.0,
    ) {
        state.field_rgb = rgb;
    }
    section(ui, t, "Form");
    kit::section_header(ui, t, "General");
    kit::form_row(ui, t, "Appearance", |ui| {
        kit::segmented(
            ui,
            t,
            "Gallery form appearance",
            &["System", "Day", "Night"],
            &mut state.view_index,
        )
    });
    kit::form_row(ui, t, "Search", |ui| {
        kit::text_field(
            ui,
            t,
            "Gallery form field",
            &mut state.field_empty,
            "Type here",
            200.0,
        )
    });
    section(ui, t, "Dialog");
    kit::dialog_frame(t).show(ui, |ui| {
        ui.set_max_width(360.0);
        kit::text(ui, t, kit::TextKind::Title, "Dialog title");
        kit::text(ui, t, kit::TextKind::Strong, "Strong heading");
        kit::text(ui, t, kit::TextKind::Body, "Body text for the dialog.");
        kit::text(ui, t, kit::TextKind::Note, "Note: secondary detail.");
        kit::text(ui, t, kit::TextKind::Danger, "Danger: cannot be undone.");
        kit::text(ui, t, kit::TextKind::Warning, "Warning: unsaved changes.");
        ui.add_space(t.space.md);
        kit::well(ui, t, |ui| {
            egui::ScrollArea::vertical()
                .max_height(4.0 * t.size.row)
                .id_salt("gallery-dialog-well")
                .show(ui, |ui| {
                    for (i, label) in [
                        "Scene 1", "Scene 2", "Scene 3", "Scene 4", "Scene 5", "Scene 6",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let row = kit::list_row(
                            ui,
                            t,
                            Some(icons::ICON_NOTES),
                            label,
                            None,
                            state.list_selected == i,
                        );
                        if row.clicked() {
                            state.list_selected = i;
                        }
                    }
                });
        });
        ui.add_space(t.space.md);
        kit::footer(ui, t, |ui| {
            if kit::button(ui, t, ButtonKind::Primary, None, "OK").clicked() {
                state.last_action = "OK".to_owned();
            }
            if kit::button(ui, t, ButtonKind::Secondary, None, "Cancel").clicked() {
                state.last_action = "Cancel".to_owned();
            }
        });
    });
    section(ui, t, "Slider");
    states_row(ui, t, |ui, t| {
        let mut v = 2.0;
        kit::slider(ui, t, "Preview slider", &mut v, 0.5..=5.0, 0.5, 160.0);
    });
    ui.horizontal(|ui| {
        kit::slider(
            ui,
            t,
            "Gallery slider",
            &mut state.slider_value,
            0.5..=5.0,
            0.5,
            160.0,
        );
        ui.label(
            egui::RichText::new(format!("{:.1}×", state.slider_value))
                .font(t.font(t.text.body))
                .color(t.colors.text),
        );
    });
    caption(
        ui,
        t,
        "Drag, click the track, or focus it and use Left / Right.",
    );
}

fn compositions(ui: &mut egui::Ui, t: &Tokens, state: &mut GalleryState) {
    section(ui, t, "Toolbar row");
    toolbar_row(ui, t, state);
    caption(
        ui,
        t,
        "Narrow the window: items move into the overflow menu.",
    );
    popover_demo(ui, t, state);
    modal_demo(ui, t, state);
}

const TOOLBAR_ITEMS: [(MaterialIcon, &str); 13] = [
    (icons::ICON_DRAFT, "New"),
    (icons::ICON_FOLDER_OPEN, "Open"),
    (icons::ICON_SAVE, "Save"),
    (icons::ICON_PICTURE_AS_PDF, "Export PDF"),
    (icons::ICON_UNDO, "Undo"),
    (icons::ICON_REDO, "Redo"),
    (icons::ICON_CONTENT_CUT, "Cut"),
    (icons::ICON_CONTENT_COPY, "Copy"),
    (icons::ICON_CONTENT_PASTE, "Paste"),
    (icons::ICON_FORMAT_BOLD, "Bold"),
    (icons::ICON_FORMAT_ITALIC, "Italic"),
    (icons::ICON_FORMAT_UNDERLINED, "Underline"),
    (icons::ICON_TIMER, "Sprint Timer"),
];

const TOOLBAR_SEPARATORS_AFTER: [usize; 4] = [2, 3, 5, 8];

fn toolbar_toggle<'a>(state: &'a mut GalleryState, name: &str) -> Option<&'a mut bool> {
    match name {
        "Bold" => Some(&mut state.bold),
        "Italic" => Some(&mut state.italic),
        "Underline" => Some(&mut state.underline),
        _ => None,
    }
}

fn toolbar_activate(state: &mut GalleryState, name: &str) {
    match toolbar_toggle(state, name) {
        Some(value) => *value = !*value,
        None => state.last_action = name.to_owned(),
    }
}

fn toolbar_row(ui: &mut egui::Ui, t: &Tokens, state: &mut GalleryState) {
    let frame = egui::Frame::new()
        .fill(t.colors.bar)
        .inner_margin(egui::Margin::symmetric(4, kit::TOOLBAR_PADDING as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            ui.horizontal(|ui| {
                let gap = t.space.xs;
                ui.spacing_mut().item_spacing.x = gap;
                let widths: Vec<f32> = TOOLBAR_ITEMS
                    .iter()
                    .map(|(_, name)| kit::toolbar_item_width(ui, t, name, false))
                    .collect();
                let pitch = t.size.control + gap;
                let separator_cost = t.stroke.thin + gap;
                let fit = |available: f32| {
                    let mut used = 0.0;
                    let mut count = 0;
                    for (i, w) in widths.iter().enumerate() {
                        let cost = w
                            + gap
                            + if i > 0 && TOOLBAR_SEPARATORS_AFTER.contains(&(i - 1)) {
                                separator_cost
                            } else {
                                0.0
                            };
                        if used + cost > available {
                            break;
                        }
                        used += cost;
                        count += 1;
                    }
                    count
                };
                let available = width - state.toolbar_segmented_width - gap;
                let shown = match fit(available) {
                    n if n == TOOLBAR_ITEMS.len() => n,
                    _ => fit(available - pitch),
                };
                for (i, (icon, name)) in TOOLBAR_ITEMS.into_iter().take(shown).enumerate() {
                    let selected = toolbar_toggle(state, name).is_some_and(|v| *v);
                    let item = kit::ToolbarItem {
                        icon: icon.outlined(),
                        label: name,
                        name,
                        chevron: false,
                        selected,
                    };
                    if kit::toolbar_item(ui, t, item, widths[i]).clicked() {
                        toolbar_activate(state, name);
                    }
                    if TOOLBAR_SEPARATORS_AFTER.contains(&i) && i + 1 < shown {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(t.stroke.thin, 16.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            rect,
                            egui::CornerRadius::ZERO,
                            t.colors.separator,
                        );
                    }
                }
                if shown < TOOLBAR_ITEMS.len() {
                    let anchor = kit::icon_button(ui, t, icons::ICON_DOUBLE_ARROW, "More", false);
                    kit::menu(t, &anchor, |ui| {
                        for (icon, name) in TOOLBAR_ITEMS.into_iter().skip(shown) {
                            let checked = toolbar_toggle(state, name).map(|v| *v);
                            let row = kit::MenuRow {
                                icon: Some(icon),
                                checked,
                                ..kit::MenuRow::new(name)
                            };
                            if kit::menu_row(ui, t, row).clicked() {
                                toolbar_activate(state, name);
                            }
                        }
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let response = kit::segmented(
                        ui,
                        t,
                        "View",
                        &["Script", "Board", "Map"],
                        &mut state.view_index,
                    );
                    state.toolbar_segmented_width = response.rect.width();
                });
            });
        });
    let rect = frame.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - t.stroke.thin / 2.0,
        egui::Stroke::new(t.stroke.thin, t.colors.bar_border),
    );
}

fn popover_demo(ui: &mut egui::Ui, t: &Tokens, state: &mut GalleryState) {
    section(ui, t, "Popover");
    ui.horizontal(|ui| {
        let anchor = kit::button(ui, t, ButtonKind::Secondary, None, "Popover (left edge)");
        scene_popover(t, state, &anchor, "left");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let anchor = kit::button(ui, t, ButtonKind::Secondary, None, "Popover (right edge)");
            scene_popover(t, state, &anchor, "right");
        });
    });
    caption(
        ui,
        t,
        "Scroll so a button sits at the top or bottom edge, then open it: the popover must flip, not clip.",
    );
}

fn modal_demo(ui: &mut egui::Ui, t: &Tokens, state: &mut GalleryState) {
    const ROWS: [(&str, &str); 5] = [
        ("Bold", "Format › Style   Cmd+B"),
        ("Save As PDF...", "File   Cmd+Shift+P"),
        ("150%", "View › Zoom"),
        ("Action", "Format › Change Element To"),
        ("Night", "View › Appearance"),
    ];
    section(ui, t, "Modal");
    if kit::button(ui, t, ButtonKind::Secondary, None, "Open modal").clicked() {
        state.modal_open = true;
    }
    caption(
        ui,
        t,
        "Escape or a click outside closes it. The window behind is dimmed and inert.",
    );
    if state.modal_open {
        let response = kit::modal(
            ui.ctx(),
            t,
            egui::Id::unique("scriptcraft-gallery-modal"),
            Some(96.0),
            |ui| {
                ui.set_width(520.0);
                let width = ui.available_width() - 2.0 * t.space.md - 2.0 * t.stroke.thin;
                kit::text_field(
                    ui,
                    t,
                    "Gallery modal search",
                    &mut state.modal_query,
                    "Type a command",
                    width,
                );
                ui.add_space(t.space.xs);
                for (index, (label, detail)) in ROWS.iter().enumerate() {
                    if kit::list_row(
                        ui,
                        t,
                        None,
                        label,
                        Some(detail),
                        index == state.modal_selected,
                    )
                    .clicked()
                    {
                        state.modal_selected = index;
                    }
                }
            },
        );
        if response.should_close() {
            state.modal_open = false;
        }
    }
}

fn scene_popover(t: &Tokens, state: &mut GalleryState, anchor: &egui::Response, side: &str) {
    kit::popover(t, anchor, |ui| {
        ui.set_width(220.0);
        ui.label(
            egui::RichText::new("Scene Settings")
                .font(t.font_strong(t.text.emphasis))
                .color(t.colors.text),
        );
        ui.add_space(t.space.md);
        kit::text_field(
            ui,
            t,
            &format!("Scene name ({side})"),
            &mut state.field_empty,
            "Scene name",
            220.0,
        );
        ui.add_space(t.space.md);
        kit::segmented(
            ui,
            t,
            &format!("Scene view ({side})"),
            &["Script", "Board", "Map"],
            &mut state.view_index,
        );
        ui.add_space(t.space.lg);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button(ui, t, ButtonKind::Primary, None, "Apply").clicked() {
                ui.close();
            }
            if kit::button(ui, t, ButtonKind::Ghost, None, "Cancel").clicked() {
                ui.close();
            }
        });
    });
}

fn demo_menu(t: &Tokens, state: &mut GalleryState, anchor: &egui::Response) {
    kit::menu(t, anchor, |ui| {
        let mut action = |ui: &mut egui::Ui, row: kit::MenuRow<'_>| {
            if kit::menu_row(ui, t, row).clicked() {
                state.last_action = row.label.to_owned();
            }
        };
        action(
            ui,
            kit::MenuRow {
                icon: Some(icons::ICON_DRAFT),
                shortcut: Some("⌘N"),
                ..kit::MenuRow::new("New")
            },
        );
        action(
            ui,
            kit::MenuRow {
                icon: Some(icons::ICON_FOLDER_OPEN),
                shortcut: Some("⌘O"),
                ..kit::MenuRow::new("Open…")
            },
        );
        kit::submenu(ui, t, kit::MenuRow::new("Open Recent"), |ui| {
            action(ui, kit::MenuRow::new("Pilot.fdx"));
            action(ui, kit::MenuRow::new("Feature Draft 3.fdx"));
            action(ui, kit::MenuRow::new("Untitled.fdx"));
            kit::submenu(ui, t, kit::MenuRow::new("More"), |ui| {
                action(ui, kit::MenuRow::new("Archive.fdx"));
                action(ui, kit::MenuRow::new("Notes.fdx"));
            });
        });
        kit::menu_separator(ui, t);
        action(
            ui,
            kit::MenuRow {
                icon: Some(icons::ICON_SAVE),
                shortcut: Some("⌘S"),
                ..kit::MenuRow::new("Save")
            },
        );
        action(
            ui,
            kit::MenuRow {
                icon: Some(icons::ICON_SAVE_AS),
                shortcut: Some("⇧⌘S"),
                ..kit::MenuRow::new("Save As…")
            },
        );
        kit::menu_separator(ui, t);
        for (label, icon, value) in [
            (
                "Show Ruler",
                Some(icons::ICON_VISIBILITY),
                &mut state.show_ruler,
            ),
            ("Show Invisibles", None, &mut state.show_invisibles),
        ] {
            let row = kit::MenuRow {
                icon,
                checked: Some(*value),
                ..kit::MenuRow::new(label)
            };
            if kit::menu_row(ui, t, row).clicked() {
                *value = !*value;
            }
        }
        kit::menu_separator(ui, t);
        ui.add_enabled_ui(false, |ui| {
            action(ui, kit::MenuRow::new("Revert"));
        });
    });
}

fn section(ui: &mut egui::Ui, t: &Tokens, title: &str) {
    ui.add_space(t.space.xl);
    ui.label(
        egui::RichText::new(title)
            .font(t.font_strong(t.text.title))
            .color(t.colors.text),
    );
    ui.add_space(t.space.sm);
}

fn caption(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(t.font(t.text.caption))
            .color(t.colors.text_secondary),
    );
}

fn swatch(ui: &mut egui::Ui, t: &Tokens, color: egui::Color32, size: egui::Vec2, label: &str) {
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect(
            rect,
            egui::CornerRadius::same(t.radius.sm),
            color,
            egui::Stroke::new(t.stroke.thin, t.colors.border),
            egui::StrokeKind::Inside,
        );
        caption(ui, t, label);
    });
}

fn token_sheet(ui: &mut egui::Ui, t: &Tokens) {
    section(ui, t, "Neutral ramp");
    ui.horizontal_wrapped(|ui| {
        for (i, c) in t.neutral.iter().enumerate() {
            swatch(
                ui,
                t,
                *c,
                egui::vec2(56.0, 40.0),
                &format!("n{i} · {}", c.r()),
            );
        }
    });
    for appearance in ResolvedAppearance::ALL {
        let spec = ThemeSpec::for_appearance(appearance);
        caption(ui, t, spec.name);
        ui.horizontal(|ui| {
            for c in spec.neutral {
                swatch(ui, t, c, egui::vec2(28.0, 16.0), "");
            }
        });
    }

    section(ui, t, "Colours");
    ui.horizontal_wrapped(|ui| {
        for (name, c) in t.colors.entries() {
            swatch(ui, t, c, egui::vec2(96.0, 32.0), name);
        }
    });

    section(ui, t, "Spacing");
    let s = t.space;
    for (name, v) in [
        ("xxs", s.xxs),
        ("xs", s.xs),
        ("sm", s.sm),
        ("md", s.md),
        ("lg", s.lg),
        ("xl", s.xl),
        ("xxl", s.xxl),
    ] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(v * 12.0, 8.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::ZERO, t.colors.text_secondary);
            caption(ui, t, &format!("{name} {v}"));
        });
    }

    section(ui, t, "Radius");
    let r = t.radius;
    ui.horizontal_wrapped(|ui| {
        for (name, v) in [("sm", r.sm), ("md", r.md), ("lg", r.lg), ("pill", r.pill)] {
            ui.vertical(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(64.0, 40.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(rect, egui::CornerRadius::same(v), t.colors.fill);
                caption(ui, t, &format!("{name} {v}"));
            });
        }
    });

    section(ui, t, "Type");
    let ty = t.text;
    for (name, v) in [
        ("caption", ty.caption),
        ("small", ty.small),
        ("body", ty.body),
        ("emphasis", ty.emphasis),
        ("title", ty.title),
        ("display", ty.display),
    ] {
        let sample = "The quick brown fox jumps over the lazy dog 0123456789";
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(sample).font(t.font(v)));
            ui.label(egui::RichText::new(sample).font(t.font_strong(v)));
            caption(ui, t, &format!("{name} {v}"));
        });
    }

    section(ui, t, "Control heights");
    let z = t.size;
    for (name, v) in [
        ("control_sm", z.control_sm),
        ("control", z.control),
        ("control_lg", z.control_lg),
        ("row", z.row),
    ] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, v), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(t.radius.md), t.colors.fill);
            caption(ui, t, &format!("{name} {v}"));
        });
    }

    section(ui, t, "Icons");
    for (name, v) in [
        ("icon_sm", z.icon_sm),
        ("icon", z.icon),
        ("icon_lg", z.icon_lg),
    ] {
        ui.horizontal(|ui| {
            ui.label(
                material_font::rich_text(icons::ICON_SAVE, None)
                    .size(v)
                    .color(t.colors.text_secondary),
            );
            caption(ui, t, &format!("{name} {v}"));
        });
    }

    section(ui, t, "Strokes");
    for (name, v) in [("thin", t.stroke.thin), ("thick", t.stroke.thick)] {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 12.0), egui::Sense::hover());
            ui.painter().hline(
                rect.x_range(),
                rect.center().y,
                egui::Stroke::new(v, t.colors.text),
            );
            caption(ui, t, &format!("{name} {v}"));
        });
    }

    section(ui, t, "Shadows");
    ui.horizontal_wrapped(|ui| {
        for (name, shadow) in [
            ("low", t.shadow.low),
            ("mid", t.shadow.mid),
            ("high", t.shadow.high),
        ] {
            ui.vertical(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(160.0, 96.0), egui::Sense::hover());
                let card = rect.shrink(24.0);
                let radius = egui::CornerRadius::same(t.radius.lg);
                ui.painter().add(shadow.as_shape(card, radius));
                ui.painter().rect(
                    card,
                    radius,
                    t.colors.surface_raised,
                    egui::Stroke::new(t.stroke.thin, t.colors.border),
                    egui::StrokeKind::Inside,
                );
                caption(ui, t, name);
            });
        }
    });

    section(ui, t, "Motion");
    caption(ui, t, &format!("fast {} s", t.motion.fast));
    caption(ui, t, &format!("normal {} s", t.motion.normal));
    caption(ui, t, &format!("slow {} s", t.motion.slow));
}

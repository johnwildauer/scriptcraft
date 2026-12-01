//! Detached native Lists/Options viewport for document SmartType settings.

use crate::app::{
    state::{SmartTypeListsDraft, SmartTypeListsError, SmartTypeListsFocus, SmartTypeListsTab},
    ScriptCraftApp,
};
use crate::chrome::{status_bar, theme};
use eframe::egui;
use scriptcraft_model::{
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings,
    SmartTypeSuppressionAvailability, MAX_SMARTTYPE_ENTRY_BYTES,
};
use scriptcraft_session::editing::{EditingSession, SmartTypeLearningReport};
use std::collections::HashSet;
use std::sync::Arc;

const WINDOW_SIZE: [f32; 2] = [660.0, 480.0];
const MIN_WINDOW_SIZE: [f32; 2] = [520.0, 360.0];
const CATEGORY_PANE_WIDTH: f32 = 176.0;
const PANE_GAP: f32 = 10.0;
const ROW_HEIGHT: f32 = 23.0;
const LIST_FONT_SIZE: f32 = 12.0;
const LIST_WELL_INSET: f32 = 4.0;
const FOOTER_BUTTON_SIZE: [f32; 2] = [88.0, 30.0];
const FOOTER_GAP: f32 = 8.0;
const HEADER_HEIGHT: f32 = 30.0;
const FEEDBACK_HEIGHT: f32 = 44.0;
const CONTENT_GAP: f32 = 8.0;
const OUTER_INSET: f32 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ListsWindowIntent {
    SelectTab(SmartTypeListsTab),
    SelectCategory(SmartTypeCategory),
    SelectEntry(SmartTypeIdentity),
    New,
    Rebuild,
    Alphabetize,
    Delete,
    ResetOptions,
    Submit,
    Cancel,
}

#[derive(Debug, Clone)]
pub(crate) struct TaggedListsWindowIntent {
    pub(crate) document_identity: Arc<()>,
    pub(crate) window_instance: Arc<()>,
    pub(crate) action: ListsWindowIntent,
}

pub(crate) type ListsWindowAction = ListsWindowIntent;

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-smart-type-lists")
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("SmartType Lists/Options")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Close);
}

/// Composes from the immutable live Session plus one detached, identity-tagged draft.
pub(crate) fn show_window(
    root_ctx: &egui::Context,
    session: &EditingSession,
    draft: &mut SmartTypeListsDraft,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<TaggedListsWindowIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            outcome = Some(Err(()));
            return;
        }
        if !Arc::ptr_eq(
            &draft.document_identity,
            session.project().layout_identity(),
        ) {
            outcome = Some(Ok((None, applied_appearance)));
            return;
        }

        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested && child_ctx.input(|input| input.viewport().focused) != Some(true) {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }

        let (close_requested, escape_pressed, ime_events) = child_ctx.input(|input| {
            (
                input.viewport().close_requested(),
                input.key_pressed(egui::Key::Escape),
                input
                    .events
                    .iter()
                    .filter_map(|event| match event {
                        egui::Event::Ime(ime) => Some(ime.clone()),
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
            )
        });
        if close_requested || escape_pressed {
            outcome = Some(Ok((
                Some(tag_action(draft, ListsWindowAction::Cancel)),
                applied_appearance,
            )));
            return;
        }
        for event in ime_events {
            match event {
                egui::ImeEvent::Enabled => draft.ime_active = true,
                egui::ImeEvent::Preedit(text) => {
                    draft.ime_active = true;
                    draft.ime_preedit_active = !text.is_empty();
                }
                egui::ImeEvent::Commit(_) => {
                    draft.ime_active = false;
                    draft.ime_preedit_active = false;
                }
                egui::ImeEvent::Disabled => {
                    draft.ime_active = false;
                    draft.ime_preedit_active = false;
                }
            }
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, applied, _) =
            theme::configure_appearance(&child_ctx, appearance_mode, applied_appearance);

        let mut pending_tab = None;
        let mut pending_category = None;
        let mut pending_entry = None;
        let mut new_clicked = false;
        let mut rebuild_clicked = false;
        let mut alphabetize_clicked = false;
        let mut delete_clicked = false;
        let mut reset_clicked = false;
        let mut cancel_clicked = false;
        let mut submit_clicked = false;
        let mut field_enter = false;
        egui::CentralPanel::default().show_inside(viewport_ui, |ui| {
            let panel_size = ui.available_size();
            let content_width = (panel_size.x - OUTER_INSET * 2.0).max(0.0);
            let content_height = (panel_size.y - OUTER_INSET * 2.0).max(0.0);
            let center_height = (content_height
                - HEADER_HEIGHT
                - FEEDBACK_HEIGHT
                - FOOTER_BUTTON_SIZE[1]
                - CONTENT_GAP * 3.0)
                .max(0.0);
            ui.set_min_size(panel_size);
            ui.horizontal(|outer| {
                outer.spacing_mut().item_spacing.x = 0.0;
                outer.add_space(OUTER_INSET);
                outer.allocate_ui_with_layout(
                    egui::vec2(content_width, panel_size.y),
                    egui::Layout::top_down(egui::Align::Min),
                    |content| {
                        let ui = content;
                        ui.add_space(OUTER_INSET);

                        ui.allocate_ui_with_layout(
                            egui::vec2(content_width, HEADER_HEIGHT),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |header| {
                                let lists = header.add_sized(
                                    [88.0, HEADER_HEIGHT],
                                    egui::Button::new("Lists")
                                        .selected(draft.tab == SmartTypeListsTab::Lists),
                                );
                                if lists.clicked() {
                                    pending_tab = Some(SmartTypeListsTab::Lists);
                                }
                                let options = header.add_sized(
                                    [88.0, HEADER_HEIGHT],
                                    egui::Button::new("Options")
                                        .selected(draft.tab == SmartTypeListsTab::Options),
                                );
                                if options.clicked() {
                                    pending_tab = Some(SmartTypeListsTab::Options);
                                }
                            },
                        );
                        ui.add_space(CONTENT_GAP);

                        let ime_frame = child_ctx.input(|input| {
                            input
                                .events
                                .iter()
                                .any(|event| matches!(event, egui::Event::Ime(_)))
                        });
                        if draft.tab == SmartTypeListsTab::Lists {
                            render_lists_center(
                                ui,
                                draft,
                                content_width,
                                center_height,
                                ime_frame,
                                &mut pending_category,
                                &mut pending_entry,
                                &mut new_clicked,
                                &mut rebuild_clicked,
                                &mut alphabetize_clicked,
                                &mut delete_clicked,
                                &mut field_enter,
                            );
                        } else {
                            render_options_center(
                                ui,
                                draft,
                                content_width,
                                center_height,
                                &mut reset_clicked,
                            );
                        }

                        ui.add_space(CONTENT_GAP);
                        render_feedback(ui, draft, content_width, FEEDBACK_HEIGHT);
                        ui.add_space(CONTENT_GAP);
                        ui.allocate_ui_with_layout(
                            egui::vec2(content_width, FOOTER_BUTTON_SIZE[1]),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |footer| {
                                cancel_clicked = footer
                                    .add_sized(FOOTER_BUTTON_SIZE, egui::Button::new("Cancel"))
                                    .clicked();
                                footer.add_space(FOOTER_GAP);
                                submit_clicked = footer
                                    .add_sized(FOOTER_BUTTON_SIZE, egui::Button::new("OK"))
                                    .clicked();
                            },
                        );
                        ui.add_space(OUTER_INSET);
                    },
                );
            });
        });

        // Discard signals are checked again after all immediate callbacks and win
        // over every staged action, even if controls changed earlier this frame.
        let discard_requested = child_ctx.input(|input| {
            input.viewport().close_requested() || input.key_pressed(egui::Key::Escape)
        });
        let action = if discard_requested || cancel_clicked {
            Some(ListsWindowAction::Cancel)
        } else if field_enter {
            Some(ListsWindowAction::New)
        } else if new_clicked {
            Some(ListsWindowAction::New)
        } else if submit_clicked {
            Some(ListsWindowAction::Submit)
        } else if reset_clicked {
            Some(ListsWindowAction::ResetOptions)
        } else if rebuild_clicked {
            Some(ListsWindowAction::Rebuild)
        } else if alphabetize_clicked {
            Some(ListsWindowAction::Alphabetize)
        } else if delete_clicked {
            Some(ListsWindowAction::Delete)
        } else if let Some(identity) = pending_entry {
            Some(ListsWindowAction::SelectEntry(identity))
        } else if let Some(category) = pending_category {
            Some(ListsWindowAction::SelectCategory(category))
        } else {
            pending_tab.map(ListsWindowAction::SelectTab)
        };
        outcome = Some(Ok((
            action.map(|action| tag_action(draft, action)),
            applied,
        )));
    });
    outcome.unwrap_or(Ok((None, applied_appearance)))
}

#[allow(clippy::too_many_arguments)]
fn render_lists_center(
    ui: &mut egui::Ui,
    draft: &mut SmartTypeListsDraft,
    width: f32,
    height: f32,
    ime_frame: bool,
    pending_category: &mut Option<SmartTypeCategory>,
    pending_entry: &mut Option<SmartTypeIdentity>,
    new_clicked: &mut bool,
    rebuild_clicked: &mut bool,
    alphabetize_clicked: &mut bool,
    delete_clicked: &mut bool,
    field_enter: &mut bool,
) {
    let right_width = (width - CATEGORY_PANE_WIDTH - PANE_GAP).max(0.0);
    let right_min_width = 220.0;
    let category_width = (width - PANE_GAP - right_min_width)
        .max(0.0)
        .min(CATEGORY_PANE_WIDTH);
    let right_width = (width - category_width - PANE_GAP)
        .max(0.0)
        .min(right_width.max(right_min_width));
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Min),
        |panes| {
            let window_key = Arc::as_ptr(&draft.window_instance) as usize;
            let category_well_height = list_well_height(height, right_width, draft.category);
            let left_header_height = 20.0
                + if matches!(
                    draft.category,
                    SmartTypeCategory::SceneIntros | SmartTypeCategory::Times
                ) {
                    16.0
                } else {
                    0.0
                };
            panes.allocate_ui_with_layout(
                egui::vec2(category_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |left| {
                    left.add_space(left_header_height);
                    list_well_frame(left).show(left, |well| {
                        well.set_min_size(egui::vec2(
                            (category_width - LIST_WELL_INSET * 2.0).max(0.0),
                            (category_well_height - LIST_WELL_INSET * 2.0).max(0.0),
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt(("smart-type-categories", window_key))
                            .auto_shrink([false, false])
                            .show(well, |rows| {
                                rows.spacing_mut().item_spacing.y = 0.0;
                                for category in SmartTypeCategory::ALL {
                                    let response = selectable_row(
                                        rows,
                                        category_label(category),
                                        category == draft.category,
                                        ("category", category),
                                    );
                                    if response.clicked() {
                                        *pending_category = Some(category);
                                    }
                                }
                            });
                    });
                },
            );
            panes.add_space(PANE_GAP);
            panes.allocate_ui_with_layout(
                egui::vec2(right_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |right| {
                    right.set_min_size(egui::vec2(right_width, height));
                    right.add_sized(
                        [right_width, 20.0],
                        egui::Label::new(
                            egui::RichText::new(category_label(draft.category)).strong(),
                        ),
                    );
                    let separator_label = match draft.category {
                        SmartTypeCategory::SceneIntros => Some(format!(
                            "Separator: {}",
                            literal_value(draft.updated_settings.scene_intro_separator()),
                        )),
                        SmartTypeCategory::Times => Some(format!(
                            "Separator: {}",
                            literal_value(draft.updated_settings.time_separator()),
                        )),
                        _ => None,
                    };
                    if let Some(label) = separator_label {
                        right.add_sized([right_width, 16.0], egui::Label::new(label).truncate());
                    }
                    let list_height = list_well_height(height, right_width, draft.category);
                    let state_key = (window_key, draft.category);
                    render_value_well(
                        right,
                        &draft.updated_settings,
                        draft.category,
                        draft.selected_identity.as_ref(),
                        right_width,
                        list_height,
                        state_key,
                        &mut draft.focus,
                        &mut draft.focus_request,
                        pending_entry,
                    );
                    right.add_space(6.0);
                    let usable = category_usable(&draft.updated_settings, draft.category);
                    let mut proposed = draft.entry.clone();
                    let field = right
                        .add_enabled_ui(usable, |field_ui| {
                            field_ui.add_sized(
                                [right_width, 28.0],
                                egui::TextEdit::singleline(&mut proposed)
                                    .hint_text("New entry")
                                    .desired_width(right_width),
                            )
                        })
                        .inner;
                    if usable && draft.focus_request == Some(SmartTypeListsFocus::Entry) {
                        field.request_focus();
                        draft.focus_request = None;
                    }
                    if field.has_focus() || field.gained_focus() {
                        draft.focus = SmartTypeListsFocus::Entry;
                    }
                    if field.changed() {
                        if proposed.len() <= MAX_SMARTTYPE_ENTRY_BYTES
                            && input_is_xml_safe_single_line(&proposed)
                        {
                            draft.entry = proposed;
                            draft.error = None;
                            draft.report = None;
                        } else {
                            draft.error = Some(if proposed.len() > MAX_SMARTTYPE_ENTRY_BYTES {
                                SmartTypeListsError::FieldTooLong
                            } else {
                                SmartTypeListsError::InvalidField
                            });
                        }
                    }
                    let field_valid = usable
                        && !draft.entry.trim().is_empty()
                        && draft.entry.len() <= MAX_SMARTTYPE_ENTRY_BYTES
                        && input_is_xml_safe_single_line(&draft.entry)
                        && SmartTypeIdentity::from_entry(draft.entry.trim()).is_ok();
                    *field_enter = field.has_focus()
                        && !ime_frame
                        && !draft.ime_active
                        && !draft.ime_preedit_active
                        && right.input(|input| {
                            input.key_pressed(egui::Key::Enter)
                                && input.modifiers == egui::Modifiers::NONE
                        });
                    let button_width = ((right_width - FOOTER_GAP * 3.0) / 4.0).max(0.0);
                    right.horizontal(|actions| {
                        *new_clicked |= actions
                            .add_enabled(
                                field_valid,
                                egui::Button::new(egui::RichText::new("New").size(10.0))
                                    .min_size(egui::vec2(button_width, 28.0)),
                            )
                            .clicked();
                        *rebuild_clicked |= actions
                            .add_enabled(
                                rebuild_enabled(
                                    &draft.updated_settings,
                                    draft.category,
                                    draft.selected_identity.as_ref(),
                                ),
                                egui::Button::new(egui::RichText::new("Rebuild").size(10.0))
                                    .min_size(egui::vec2(button_width, 28.0)),
                            )
                            .clicked();
                        *alphabetize_clicked |= actions
                            .add_enabled(
                                usable
                                    && draft.selected_identity.as_ref().is_some_and(|identity| {
                                        identity_is_stored(
                                            &draft.updated_settings,
                                            draft.category,
                                            identity,
                                        )
                                    }),
                                egui::Button::new(egui::RichText::new("Alphabetize").size(10.0))
                                    .min_size(egui::vec2(button_width, 28.0)),
                            )
                            .clicked();
                        *delete_clicked |= actions
                            .add_enabled(
                                usable
                                    && draft.selected_identity.as_ref().is_some_and(|identity| {
                                        identity_is_stored(
                                            &draft.updated_settings,
                                            draft.category,
                                            identity,
                                        )
                                    }),
                                egui::Button::new(egui::RichText::new("Delete").size(10.0))
                                    .min_size(egui::vec2(button_width, 28.0)),
                            )
                            .clicked();
                    });
                },
            );
        },
    );
}

fn render_value_well(
    ui: &mut egui::Ui,
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    selected: Option<&SmartTypeIdentity>,
    width: f32,
    height: f32,
    state_key: (usize, SmartTypeCategory),
    focus: &mut SmartTypeListsFocus,
    focus_request: &mut Option<SmartTypeListsFocus>,
    pending_entry: &mut Option<SmartTypeIdentity>,
) {
    let list = settings.list(category);
    let available = list.availability() == &SmartTypeAvailability::Available;
    let suppression_available =
        settings.suppression().availability() == SmartTypeSuppressionAvailability::Available;
    list_well_frame(ui).show(ui, |well| {
        well.set_min_size(egui::vec2(
            (width - LIST_WELL_INSET * 2.0).max(0.0),
            (height - LIST_WELL_INSET * 2.0).max(0.0),
        ));
        if !available {
            egui::ScrollArea::vertical()
                .id_salt(("smart-type-unavailable", state_key.0, category))
                .auto_shrink([false, false])
                .show(well, |notice| {
                    if !available {
                        notice.label("This native list is unavailable and read-only.");
                        if let SmartTypeAvailability::Unavailable { omitted_entries } =
                            list.availability()
                        {
                            if *omitted_entries > 0 {
                                notice.small(format!("{omitted_entries} entries omitted."));
                            }
                        }
                        if !suppression_available {
                            notice.label(
                                "Suppression metadata is unavailable; list actions are read-only.",
                            );
                        }
                    }
                });
            return;
        }

        if !suppression_available {
            well.label("Suppression metadata is unavailable; list actions are read-only.");
        }

        let mut seen = HashSet::new();
        let mut rows: Vec<(Option<SmartTypeIdentity>, String, bool, usize)> = Vec::new();
        let mut duplicates = 0usize;
        for value in list.entries() {
            if let Ok(identity) = SmartTypeIdentity::from_entry(value) {
                if !seen.insert(identity.clone()) {
                    duplicates = duplicates.saturating_add(1);
                    continue;
                }
                let suppressed = settings
                    .suppression()
                    .identities(category)
                    .contains(&identity);
                rows.push((Some(identity), value.clone(), suppressed, rows.len()));
            } else {
                rows.push((None, value.clone(), false, rows.len()));
            }
        }
        egui::ScrollArea::both()
            .id_salt(("smart-type-values", state_key.0, state_key.1))
            .auto_shrink([false, false])
            .show(well, |rows_ui| {
                rows_ui.spacing_mut().item_spacing.y = 0.0;
                if duplicates > 0 {
                    rows_ui.small(format!("{duplicates} duplicate identities hidden."));
                }
                let mut focus_on_row = false;
                if rows.is_empty() {
                    rows_ui.push_id(("empty-list", state_key.1), |empty| {
                        let (rect, response) = empty.allocate_exact_size(
                            egui::vec2(empty.available_width(), ROW_HEIGHT),
                            egui::Sense::click(),
                        );
                        empty.painter().text(
                            rect.left_center() + egui::vec2(8.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            "No entries.",
                            egui::FontId::proportional(LIST_FONT_SIZE),
                            empty.visuals().text_color(),
                        );
                        if *focus_request == Some(SmartTypeListsFocus::List) {
                            response.request_focus();
                            *focus_request = None;
                        }
                        focus_on_row = response.has_focus();
                    });
                }
                let mut focus_target_assigned = false;
                for (identity, original, suppressed, ordinal) in &rows {
                    let display = original.to_uppercase();
                    let shown = if *suppressed && suppression_available {
                        format!("{display}  —  SUPPRESSED")
                    } else {
                        display
                    };
                    let width_for_text = (shown.len() as f32 * LIST_FONT_SIZE * 0.65 + 18.0)
                        .max(width - LIST_WELL_INSET * 2.0);
                    let selected_row = identity
                        .as_ref()
                        .is_some_and(|identity| Some(identity) == selected);
                    let request_row_focus = *focus_request == Some(SmartTypeListsFocus::List)
                        && !focus_target_assigned
                        && (selected_row || selected.is_none());
                    let row_response = if let Some(identity) = identity {
                        rows_ui
                            .push_id(("entry", state_key.1, identity.clone()), |row| {
                                selectable_row_with_width(
                                    row,
                                    &shown,
                                    selected_row,
                                    width_for_text,
                                    request_row_focus,
                                )
                            })
                            .inner
                            .on_hover_text(original)
                    } else {
                        rows_ui
                            .push_id(("legacy", state_key.1, original, *ordinal), |row| {
                                selectable_row_with_width(
                                    row,
                                    &shown,
                                    false,
                                    width_for_text,
                                    request_row_focus,
                                )
                            })
                            .inner
                            .on_hover_text(original)
                    };
                    if row_response.has_focus() {
                        focus_on_row = true;
                    }
                    if row_response.clicked() {
                        if let Some(identity) = identity {
                            *pending_entry = Some(identity.clone());
                        }
                    }
                    if request_row_focus {
                        focus_target_assigned = true;
                        *focus_request = None;
                    }
                }
                if focus_on_row {
                    let (up, down) = rows_ui.input(|input| {
                        (
                            input.key_pressed(egui::Key::ArrowUp),
                            input.key_pressed(egui::Key::ArrowDown),
                        )
                    });
                    if up || down {
                        let usable = rows
                            .iter()
                            .filter_map(|row| row.0.as_ref())
                            .collect::<Vec<_>>();
                        if !usable.is_empty() {
                            let current = selected.and_then(|identity| {
                                usable.iter().position(|item| *item == identity)
                            });
                            let next = match current {
                                Some(current) if up => {
                                    current.checked_sub(1).unwrap_or(usable.len() - 1)
                                }
                                Some(current) => (current + 1) % usable.len(),
                                None if up => usable.len() - 1,
                                None => 0,
                            };
                            *pending_entry = Some((*usable[next]).clone());
                            *focus = SmartTypeListsFocus::List;
                            *focus_request = Some(SmartTypeListsFocus::List);
                        }
                    }
                }
            });
    });
}

fn render_options_center(
    ui: &mut egui::Ui,
    draft: &mut SmartTypeListsDraft,
    width: f32,
    height: f32,
    reset_clicked: &mut bool,
) {
    let window_key = Arc::as_ptr(&draft.window_instance) as usize;
    let mut changed = false;
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::top_down(egui::Align::Min),
        |center| {
            egui::Frame::group(center.style()).show(center, |frame| {
                frame.set_min_size(egui::vec2((width - 12.0).max(0.0), (height - 12.0).max(0.0)));
                egui::ScrollArea::vertical()
                    .id_salt(("smart-type-options", window_key))
                    .auto_shrink([false, false])
                    .show(frame, |options| {
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_scene_matching,
                    "Match Scene Headings",
                ).changed();
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_transition_matching,
                    "Match Transitions",
                ).changed();
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_character_matching,
                    "Match Characters",
                ).changed();
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_character_extension_tab,
                    "Complete Character Extensions with Tab",
                ).changed();
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_show_window,
                    "Show SmartType window",
                ).changed();
                changed |= options.checkbox(
                    &mut draft.updated_options.smart_type_sort_characters_by_dialogue_count,
                    "Sort Characters by number of dialogues",
                ).changed();
                options.small("Turning off Show SmartType window disables autonomous SmartType after OK; subordinate choices are retained.");
                options.add_space(8.0);
                *reset_clicked = options.button("Reset defaults").clicked();
            });
            });
        },
    );
    if changed {
        draft.error = None;
        draft.report = None;
    }
}

fn render_feedback(ui: &mut egui::Ui, draft: &SmartTypeListsDraft, width: f32, height: f32) {
    list_well_frame(ui).show(ui, |feedback| {
        feedback.set_min_size(egui::vec2((width - 12.0).max(0.0), (height - 8.0).max(0.0)));
        egui::ScrollArea::vertical()
            .id_salt((
                "smart-type-feedback",
                Arc::as_ptr(&draft.window_instance) as usize,
            ))
            .auto_shrink([false, false])
            .max_height((height - 8.0).max(0.0))
            .show(feedback, |text| {
                if let Some(error) = draft.error {
                    text.label(
                        egui::RichText::new(error_message(error))
                            .color(text.visuals().error_fg_color),
                    );
                }
                if let Some(report) = draft.report.as_ref() {
                    if report.incomplete {
                        text.label(report_message(report));
                    } else if !report_is_empty(report) {
                        text.label(report_message(report));
                    }
                }
            });
    });
}

fn list_well_height(height: f32, _right_width: f32, category: SmartTypeCategory) -> f32 {
    let separator_height = matches!(
        category,
        SmartTypeCategory::SceneIntros | SmartTypeCategory::Times
    )
    .then_some(16.0)
    .unwrap_or(0.0);
    (height - 20.0 - separator_height - 6.0 - 28.0 - 28.0).max(0.0)
}

fn list_well_frame(ui: &egui::Ui) -> egui::Frame {
    let visuals = ui.visuals();
    egui::Frame::new()
        .fill(if visuals.dark_mode {
            visuals.faint_bg_color
        } else {
            visuals.extreme_bg_color
        })
        .stroke(egui::Stroke::new(
            1.0,
            visuals.widgets.noninteractive.bg_stroke.color,
        ))
        .inner_margin(egui::Margin::same(LIST_WELL_INSET as i8))
}

fn selectable_row(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    id: impl std::hash::Hash,
) -> egui::Response {
    ui.push_id(id, |row| {
        selectable_row_with_width(row, label, selected, row.available_width(), false)
    })
    .inner
}

fn selectable_row_with_width(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    width: f32,
    focus_requested: bool,
) -> egui::Response {
    let mut style = ui.style().as_ref().clone();
    if style.visuals.dark_mode {
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(48, 88, 132);
    }
    let response = ui.scope(|row| {
        row.set_style(style);
        let (rect, response) =
            row.allocate_exact_size(egui::vec2(width.max(0.0), ROW_HEIGHT), egui::Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                response.enabled(),
                selected,
                label.to_owned(),
            )
        });
        let visuals = row.style().interact(&response);
        let fill = if selected {
            row.visuals().selection.bg_fill
        } else {
            visuals.bg_fill
        };
        row.painter()
            .rect_filled(rect, egui::CornerRadius::ZERO, fill);
        let foreground = if selected {
            row.visuals().selection.stroke.color
        } else {
            visuals.fg_stroke.color
        };
        let label_rect = rect.shrink2(egui::vec2(8.0, 2.0));
        let mut label_ui = row.new_child(
            egui::UiBuilder::new()
                .max_rect(label_rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        label_ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .size(LIST_FONT_SIZE)
                    .color(foreground),
            )
            .selectable(false)
            .truncate(),
        );
        if focus_requested {
            response.request_focus();
        }
        if response.has_focus() {
            row.painter().rect_stroke(
                response.rect.shrink(1.0),
                row.visuals().widgets.active.corner_radius,
                egui::Stroke::new(1.0, row.visuals().selection.stroke.color),
                egui::StrokeKind::Inside,
            );
        }
        response
    });
    response.inner
}

fn category_usable(settings: &SmartTypeSettings, category: SmartTypeCategory) -> bool {
    settings.list(category).availability() == &SmartTypeAvailability::Available
        && settings.suppression().availability() == SmartTypeSuppressionAvailability::Available
}

fn identity_is_stored(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    identity: &SmartTypeIdentity,
) -> bool {
    settings.list(category).availability() == &SmartTypeAvailability::Available
        && settings
            .list(category)
            .entries()
            .iter()
            .any(|value| SmartTypeIdentity::from_entry(value).ok().as_ref() == Some(identity))
}

fn rebuild_enabled(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    selected: Option<&SmartTypeIdentity>,
) -> bool {
    category_usable(settings, category)
        && (settings.list(category).entries().is_empty()
            || selected.is_some_and(|identity| identity_is_stored(settings, category, identity)))
}

fn input_is_xml_safe_single_line(value: &str) -> bool {
    !value
        .chars()
        .any(|character| matches!(character, '\n' | '\r'))
        && value.chars().all(|character| {
            matches!(
                character,
                '\t' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
            )
        })
}

fn tag_action(draft: &SmartTypeListsDraft, action: ListsWindowIntent) -> TaggedListsWindowIntent {
    TaggedListsWindowIntent {
        document_identity: Arc::clone(&draft.document_identity),
        window_instance: Arc::clone(&draft.window_instance),
        action,
    }
}

fn error_message(error: SmartTypeListsError) -> &'static str {
    match error {
        SmartTypeListsError::FieldTooLong => "Entry exceeds the 1,024-byte limit; the previous text was kept.",
        SmartTypeListsError::InvalidField => "Entry must be single-line XML-safe text; the previous text was kept.",
        SmartTypeListsError::InvalidEntry => "Enter a nonempty, valid SmartType value.",
        SmartTypeListsError::Unavailable => "This category or its suppression metadata is unavailable and cannot be edited safely.",
        SmartTypeListsError::Limit => "The complete SmartType settings exceed a supported limit; no draft change was applied.",
        SmartTypeListsError::RecognitionUnavailable => "SmartType recognition is unavailable; this category was not rebuilt.",
        SmartTypeListsError::RebuildIncomplete => "Rebuild completed with bounded omissions; see the value-free counts below.",
        SmartTypeListsError::UnstagedEntry => "Use New or clear the entry field before selecting OK.",
        SmartTypeListsError::OptionsChanged => "Global SmartType options changed elsewhere; cancel and reopen before applying.",
        SmartTypeListsError::StaleDocument => "The document changed; cancel and reopen this window.",
        SmartTypeListsError::DocumentRejected => "Document/list/source state changed or cannot be applied safely; nothing was applied. Cancel and reopen.",
    }
}

fn report_is_empty(report: &SmartTypeLearningReport) -> bool {
    report.added.iter().all(|value| *value == 0)
        && report.restored.iter().all(|value| *value == 0)
        && report.omitted_invalid.iter().all(|value| *value == 0)
        && report.omitted_limit.iter().all(|value| *value == 0)
}

fn report_message(report: &SmartTypeLearningReport) -> String {
    let added = report
        .added
        .iter()
        .copied()
        .fold(0usize, usize::saturating_add);
    let restored = report
        .restored
        .iter()
        .copied()
        .fold(0usize, usize::saturating_add);
    let invalid = report
        .omitted_invalid
        .iter()
        .copied()
        .fold(0usize, usize::saturating_add);
    let limited = report
        .omitted_limit
        .iter()
        .copied()
        .fold(0usize, usize::saturating_add);
    format!("Rebuild report — added {added}, restored {restored}, omitted invalid {invalid}, omitted by limits {limited}.")
}

fn category_label(category: SmartTypeCategory) -> &'static str {
    match category {
        SmartTypeCategory::Characters => "Characters",
        SmartTypeCategory::Extensions => "Extensions",
        SmartTypeCategory::SceneIntros => "Scene Intros",
        SmartTypeCategory::Locations => "Locations",
        SmartTypeCategory::Times => "Times",
        SmartTypeCategory::Transitions => "Transitions",
    }
}

fn literal_value(value: &str) -> String {
    format!("\"{value}\"")
}

/// Services the deferred native close and dispatches one returned typed action.
pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.smart_type_lists_native_close_pending) {
        send_close(ctx);
        app.appearance_applications
            .clear(theme::AppearanceContext::SmartTypeLists);
        return;
    }
    if !app.smart_type_lists_open {
        return;
    }
    let Some(draft) = app.smart_type_lists_draft.as_ref() else {
        return;
    };
    if !Arc::ptr_eq(
        &draft.document_identity,
        app.session.project().layout_identity(),
    ) {
        let document_identity = Arc::clone(&draft.document_identity);
        let window_instance = Arc::clone(&draft.window_instance);
        app.discard_stale_smart_type_lists_owner(&document_identity, &window_instance, ctx);
        return;
    }
    let Some(draft) = app.smart_type_lists_draft.as_mut() else {
        return;
    };
    let focus_requested = std::mem::take(&mut app.smart_type_lists_focus_requested);
    let (intent, appearance) = match show_window(
        ctx,
        &app.session,
        draft,
        focus_requested,
        app.appearance_mode,
        app.appearance_applications
            .get(theme::AppearanceContext::SmartTypeLists),
    ) {
        Ok(value) => value,
        Err(()) => {
            app.show_error("SMARTTYPE_LISTS_VIEWPORT_UNSUPPORTED: Lists window closed");
            let owner = app.smart_type_lists_draft.as_ref().map(|draft| {
                (
                    Arc::clone(&draft.document_identity),
                    Arc::clone(&draft.window_instance),
                )
            });
            if let Some((document_identity, window_instance)) = owner {
                app.close_smart_type_lists_for_owner(&document_identity, &window_instance, ctx);
            }
            return;
        }
    };
    app.appearance_applications
        .set(theme::AppearanceContext::SmartTypeLists, appearance);
    if let Some(intent) = intent {
        app.dispatch_smart_type_lists_intent(intent, ctx);
    }
}

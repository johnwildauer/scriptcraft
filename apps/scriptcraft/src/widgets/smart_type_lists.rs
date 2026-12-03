//! Detached native Lists/Options viewport for document SmartType settings.

use crate::app::{
    state::{SmartTypeListsDraft, SmartTypeListsError, SmartTypeListsFocus, SmartTypeListsTab},
    ScriptCraftApp,
};
use crate::chrome::kit::{self, ButtonKind, TextKind};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_model::{
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings,
    SmartTypeSuppressionAvailability, MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_SEPARATOR_BYTES,
};
use scriptcraft_session::editing::{EditingSession, SmartTypeLearningReport};
use std::collections::HashSet;
use std::sync::Arc;

const WINDOW_SIZE: [f32; 2] = [660.0, 480.0];
const MIN_WINDOW_SIZE: [f32; 2] = [520.0, 360.0];
const CATEGORY_PANE_WIDTH: f32 = 176.0;
const PANE_GAP: f32 = 10.0;
const FEEDBACK_HEIGHT: f32 = 36.0;
const PANE_HEADER_HEIGHT: f32 = 20.0;
const FIELD_LABEL_HEIGHT: f32 = 16.0;
const SEPARATOR_FIELD_WIDTH: f32 = 80.0;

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
        .with_title("SmartType")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

/// Composes from the immutable live Session plus one detached, identity-tagged draft.
pub(crate) fn show_window(
    root_ctx: &egui::Context,
    session: &EditingSession,
    draft: &mut SmartTypeListsDraft,
    t: &Tokens,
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
                egui::ImeEvent::Preedit { text, .. } => {
                    draft.ime_active = !text.is_empty();
                    draft.ime_preedit_active = !text.is_empty();
                }
                egui::ImeEvent::Commit(_) => {
                    draft.ime_active = false;
                    draft.ime_preedit_active = false;
                }
                _ => {}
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
        egui::CentralPanel::default()
            .frame(kit::dialog_frame(t))
            .show(viewport_ui, |ui| {
                let panel_size = ui.available_size();
                let content_width = panel_size.x;
                let content_height = panel_size.y;
                let has_feedback = draft.error.is_some()
                    || draft
                        .report
                        .as_ref()
                        .is_some_and(|report| report.incomplete || !report_is_empty(report));
                let center_height = (content_height
                    - 2.0 * t.size.control
                    - 2.0 * t.space.md
                    - t.space.xs
                    - if has_feedback {
                        FEEDBACK_HEIGHT + t.space.md
                    } else {
                        0.0
                    })
                .max(0.0);
                ui.set_min_size(panel_size);
                ui.horizontal(|outer| {
                    outer.spacing_mut().item_spacing.x = 0.0;
                    outer.allocate_ui_with_layout(
                        egui::vec2(content_width, panel_size.y),
                        egui::Layout::top_down(egui::Align::Min),
                        |content| {
                            let ui = content;
                            ui.spacing_mut().item_spacing.y = 0.0;

                            ui.allocate_ui_with_layout(
                                egui::vec2(content_width, t.size.control),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |header| {
                                    let mut tab_index =
                                        usize::from(draft.tab == SmartTypeListsTab::Options);
                                    if kit::segmented(
                                        header,
                                        t,
                                        "SmartType section",
                                        &["Lists", "Options"],
                                        &mut tab_index,
                                    )
                                    .changed()
                                    {
                                        pending_tab = Some(if tab_index == 0 {
                                            SmartTypeListsTab::Lists
                                        } else {
                                            SmartTypeListsTab::Options
                                        });
                                    }
                                },
                            );
                            ui.add_space(t.space.md);

                            let ime_frame = child_ctx.input(|input| {
                                input
                                    .events
                                    .iter()
                                    .any(|event| matches!(event, egui::Event::Ime(_)))
                            });
                            let center_rect = egui::Rect::from_min_size(
                                ui.cursor().min,
                                egui::vec2(content_width, center_height),
                            );
                            let center = &mut ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(center_rect)
                                    .layout(egui::Layout::top_down(egui::Align::Min)),
                            );
                            center.set_clip_rect(center_rect.intersect(ui.clip_rect()));
                            if draft.tab == SmartTypeListsTab::Lists {
                                render_lists_center(
                                    center,
                                    t,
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
                                    center,
                                    t,
                                    draft,
                                    content_width,
                                    center_height,
                                    &mut reset_clicked,
                                );
                            }
                            ui.allocate_rect(center_rect, egui::Sense::hover());

                            ui.add_space(t.space.md);
                            if has_feedback {
                                render_feedback(ui, t, draft, content_width, FEEDBACK_HEIGHT);
                                ui.add_space(t.space.md);
                            }
                            kit::footer(ui, t, |footer| {
                                submit_clicked =
                                    kit::button(footer, t, ButtonKind::Primary, None, "OK")
                                        .clicked();
                                cancel_clicked =
                                    kit::button(footer, t, ButtonKind::Secondary, None, "Cancel")
                                        .clicked();
                            });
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
        } else if field_enter || new_clicked {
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
    t: &Tokens,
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
    let category_width = (width - PANE_GAP - right_min_width).clamp(0.0, CATEGORY_PANE_WIDTH);
    let right_width = (width - category_width - PANE_GAP)
        .max(0.0)
        .min(right_width.max(right_min_width));
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        egui::Layout::left_to_right(egui::Align::Min),
        |panes| {
            let window_key = Arc::as_ptr(&draft.window_instance) as usize;
            let category_well_height = list_well_height(height, t);
            panes.allocate_ui_with_layout(
                egui::vec2(category_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |left| {
                    left.spacing_mut().item_spacing.y = 0.0;
                    left.add_space(PANE_HEADER_HEIGHT);
                    kit::well(left, t, |well| {
                        let inner = (category_well_height - 2.0 * t.space.xs - 2.0 * t.stroke.thin)
                            .max(0.0);
                        well.set_min_size(egui::vec2(
                            (category_width - t.space.xs * 2.0).max(0.0),
                            inner,
                        ));
                        well.set_max_height(inner);
                        egui::ScrollArea::vertical()
                            .id_salt(("smart-type-categories", window_key))
                            .auto_shrink([false, false])
                            .show(well, |rows| {
                                rows.spacing_mut().item_spacing.y = 0.0;
                                for category in SmartTypeCategory::ALL {
                                    let response = rows
                                        .push_id(("category", category), |row| {
                                            kit::list_row(
                                                row,
                                                t,
                                                None,
                                                category_label(category),
                                                None,
                                                category == draft.category,
                                            )
                                        })
                                        .inner;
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
                    right.spacing_mut().item_spacing.y = 0.0;
                    right.allocate_ui_with_layout(
                        egui::vec2(right_width, PANE_HEADER_HEIGHT),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| kit::text(ui, t, TextKind::Strong, category_label(draft.category)),
                    );
                    let list_height = list_well_height(height, t);
                    let state_key = (window_key, draft.category);
                    render_value_well(
                        right,
                        t,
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
                    right.add_space(t.space.sm);
                    let usable = category_usable(&draft.updated_settings, draft.category);
                    let mut proposed = draft.entry.clone();
                    let show_separator = matches!(
                        draft.category,
                        SmartTypeCategory::SceneIntros | SmartTypeCategory::Times
                    );
                    let entry_width = right_width
                        - 2.0 * t.space.md
                        - if show_separator {
                            t.space.md + SEPARATOR_FIELD_WIDTH + 2.0 * t.space.md
                        } else {
                            0.0
                        };
                    let field = right
                        .horizontal(|row| {
                            row.spacing_mut().item_spacing.x = t.space.md;
                            let field = row
                                .vertical(|group| {
                                    group.allocate_ui_with_layout(
                                        egui::vec2(
                                            entry_width + 2.0 * t.space.md,
                                            FIELD_LABEL_HEIGHT,
                                        ),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| kit::text(ui, t, TextKind::Note, "New entry"),
                                    );
                                    group.add_space(t.space.xs);
                                    group
                                        .add_enabled_ui(usable, |field_ui| {
                                            kit::text_field(
                                                field_ui,
                                                t,
                                                "New entry",
                                                &mut proposed,
                                                "New entry",
                                                entry_width,
                                            )
                                        })
                                        .inner
                                })
                                .inner;
                            if show_separator {
                                row.vertical(|group| {
                                    group.allocate_ui_with_layout(
                                        egui::vec2(
                                            SEPARATOR_FIELD_WIDTH + 2.0 * t.space.md,
                                            FIELD_LABEL_HEIGHT,
                                        ),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| kit::text(ui, t, TextKind::Note, "Separator"),
                                    );
                                    group.add_space(t.space.xs);
                                    group.push_id(draft.category, |group| {
                                        let mut proposed = match draft.category {
                                            SmartTypeCategory::SceneIntros => {
                                                draft.updated_settings.scene_intro_separator()
                                            }
                                            _ => draft.updated_settings.time_separator(),
                                        }
                                        .to_owned();
                                        let separator = group
                                            .add_enabled_ui(usable, |ui| {
                                                kit::text_field(
                                                    ui,
                                                    t,
                                                    "Separator",
                                                    &mut proposed,
                                                    "",
                                                    SEPARATOR_FIELD_WIDTH,
                                                )
                                            })
                                            .inner;
                                        if separator.changed() {
                                            let updated = (proposed.len()
                                                <= MAX_SMARTTYPE_SEPARATOR_BYTES
                                                && input_is_xml_safe_single_line(&proposed))
                                            .then(|| {
                                                draft
                                                    .updated_settings
                                                    .with_separator(draft.category, proposed)
                                                    .ok()
                                            })
                                            .flatten();
                                            if let Some(settings) = updated {
                                                draft.updated_settings = settings;
                                                draft.error = None;
                                                draft.report = None;
                                            } else {
                                                draft.error =
                                                    Some(SmartTypeListsError::InvalidSeparator);
                                            }
                                        }
                                    });
                                });
                            }
                            field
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
                    right.add_space(t.space.sm);
                    right.horizontal(|actions| {
                        actions.spacing_mut().item_spacing.x = t.space.md;
                        *new_clicked |= actions
                            .add_enabled_ui(field_valid, |ui| {
                                kit::button(ui, t, ButtonKind::Secondary, None, "New")
                            })
                            .inner
                            .clicked();
                        *rebuild_clicked |= actions
                            .add_enabled_ui(
                                rebuild_enabled(
                                    &draft.updated_settings,
                                    draft.category,
                                    draft.selected_identity.as_ref(),
                                ),
                                |ui| kit::button(ui, t, ButtonKind::Secondary, None, "Rebuild"),
                            )
                            .inner
                            .clicked();
                        *alphabetize_clicked |= actions
                            .add_enabled_ui(
                                usable
                                    && draft.selected_identity.as_ref().is_some_and(|identity| {
                                        identity_is_stored(
                                            &draft.updated_settings,
                                            draft.category,
                                            identity,
                                        )
                                    }),
                                |ui| kit::button(ui, t, ButtonKind::Secondary, None, "Alphabetize"),
                            )
                            .inner
                            .clicked();
                        *delete_clicked |= actions
                            .add_enabled_ui(
                                usable
                                    && draft.selected_identity.as_ref().is_some_and(|identity| {
                                        identity_is_stored(
                                            &draft.updated_settings,
                                            draft.category,
                                            identity,
                                        )
                                    }),
                                |ui| kit::button(ui, t, ButtonKind::Danger, None, "Delete"),
                            )
                            .inner
                            .clicked();
                    });
                },
            );
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn render_value_well(
    ui: &mut egui::Ui,
    t: &Tokens,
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
    kit::well(ui, t, |well| {
        let inner = (height - 2.0 * t.space.xs - 2.0 * t.stroke.thin).max(0.0);
        well.set_min_size(egui::vec2((width - t.space.xs * 2.0).max(0.0), inner));
        well.set_max_height(inner);
        if !available {
            egui::ScrollArea::vertical()
                .id_salt(("smart-type-unavailable", state_key.0, category))
                .auto_shrink([false, false])
                .show(well, |notice| {
                    if !available {
                        kit::text(
                            notice,
                            t,
                            TextKind::Note,
                            "This native list is unavailable and read-only.",
                        );
                        if let SmartTypeAvailability::Unavailable { omitted_entries } =
                            list.availability()
                        {
                            if *omitted_entries > 0 {
                                kit::text(
                                    notice,
                                    t,
                                    TextKind::Note,
                                    &format!("{omitted_entries} entries omitted."),
                                );
                            }
                        }
                        if !suppression_available {
                            kit::text(
                                notice,
                                t,
                                TextKind::Note,
                                "Suppression metadata is unavailable; list actions are read-only.",
                            );
                        }
                    }
                });
            return;
        }

        if !suppression_available {
            kit::text(
                well,
                t,
                TextKind::Note,
                "Suppression metadata is unavailable; list actions are read-only.",
            );
        }

        let mut seen = HashSet::new();
        let mut rows: Vec<(Option<SmartTypeIdentity>, String, String, usize)> = Vec::new();
        let mut duplicates = 0usize;
        for value in list.entries() {
            let display = value.to_uppercase();
            if let Ok(identity) = SmartTypeIdentity::from_entry(value) {
                if !seen.insert(identity.clone()) {
                    duplicates = duplicates.saturating_add(1);
                    continue;
                }
                let suppressed = settings
                    .suppression()
                    .identities(category)
                    .contains(&identity);
                let shown = if suppressed && suppression_available {
                    format!("{display}  —  SUPPRESSED")
                } else {
                    display
                };
                rows.push((Some(identity), value.clone(), shown, rows.len()));
            } else {
                rows.push((None, value.clone(), display, rows.len()));
            }
        }
        egui::ScrollArea::both()
            .id_salt(("smart-type-values", state_key.0, state_key.1))
            .auto_shrink([false, false])
            .show(well, |rows_ui| {
                rows_ui.spacing_mut().item_spacing.y = 0.0;
                if duplicates > 0 {
                    kit::text(
                        rows_ui,
                        t,
                        TextKind::Note,
                        &format!("{duplicates} duplicate identities hidden."),
                    );
                }
                let max_width = rows
                    .iter()
                    .map(|row| {
                        rows_ui
                            .painter()
                            .layout_no_wrap(row.2.clone(), t.font(t.text.body), t.colors.text)
                            .size()
                            .x
                            + 2.0 * t.space.md
                    })
                    .fold(0.0, f32::max);
                rows_ui.set_min_width(max_width);
                let mut focus_on_row = false;
                if rows.is_empty() {
                    rows_ui.push_id(("empty-list", state_key.1), |empty| {
                        let response = kit::list_row(empty, t, None, "No entries.", None, false);
                        if *focus_request == Some(SmartTypeListsFocus::List) {
                            response.request_focus();
                            *focus_request = None;
                        }
                        focus_on_row = response.has_focus();
                    });
                }
                let mut focus_target_assigned = false;
                for (identity, original, shown, ordinal) in &rows {
                    let selected_row = identity
                        .as_ref()
                        .is_some_and(|identity| Some(identity) == selected);
                    let request_row_focus = *focus_request == Some(SmartTypeListsFocus::List)
                        && !focus_target_assigned
                        && (selected_row || selected.is_none());
                    let row_response = if let Some(identity) = identity {
                        rows_ui
                            .push_id(("entry", state_key.1, identity.clone()), |row| {
                                let response =
                                    kit::list_row(row, t, None, shown, None, selected_row);
                                if request_row_focus {
                                    response.request_focus();
                                }
                                response
                            })
                            .inner
                            .on_hover_text(original)
                    } else {
                        rows_ui
                            .push_id(("legacy", state_key.1, original, *ordinal), |row| {
                                let response = kit::list_row(row, t, None, shown, None, false);
                                if request_row_focus {
                                    response.request_focus();
                                }
                                response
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
    t: &Tokens,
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
            kit::well(center, t, |frame| {
                let inner = (height - 2.0 * t.space.xs - 2.0 * t.stroke.thin).max(0.0);
                frame.set_min_size(egui::vec2((width - 12.0).max(0.0), inner));
                frame.set_max_height(inner);
                egui::ScrollArea::vertical()
                    .id_salt(("smart-type-options", window_key))
                    .auto_shrink([false, false])
                    .show(frame, |options| {
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Match Scene Headings",
                            &mut draft.updated_options.smart_type_scene_matching,
                        )
                        .changed();
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Match Transitions",
                            &mut draft.updated_options.smart_type_transition_matching,
                        )
                        .changed();
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Match Characters",
                            &mut draft.updated_options.smart_type_character_matching,
                        )
                        .changed();
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Complete Character Extensions with Tab",
                            &mut draft.updated_options.smart_type_character_extension_tab,
                        )
                        .changed();
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Show SmartType window",
                            &mut draft.updated_options.smart_type_show_window,
                        )
                        .changed();
                        changed |= kit::checkbox(
                            options,
                            t,
                            "Sort Characters by number of dialogues",
                            &mut draft.updated_options.smart_type_sort_characters_by_dialogue_count,
                        )
                        .changed();
                        kit::text(
                            options,
                            t,
                            TextKind::Note,
                            "Turning off Show SmartType window disables autonomous SmartType after OK; subordinate choices are retained.",
                        );
                        options.add_space(t.space.md);
                        *reset_clicked =
                            kit::button(options, t, ButtonKind::Secondary, None, "Reset defaults")
                                .clicked();
                    });
            });
        },
    );
    if changed {
        draft.error = None;
        draft.report = None;
    }
}

fn render_feedback(
    ui: &mut egui::Ui,
    t: &Tokens,
    draft: &SmartTypeListsDraft,
    width: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let child = &mut ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt((
            "smart-type-feedback",
            Arc::as_ptr(&draft.window_instance) as usize,
        ))
        .auto_shrink([false, false])
        .max_height(height)
        .min_scrolled_height(0.0)
        .show(child, |text| {
            if let Some(error) = draft.error {
                kit::text(text, t, TextKind::Danger, error_message(error));
            }
            if let Some(report) = draft
                .report
                .as_ref()
                .filter(|report| report.incomplete || !report_is_empty(report))
            {
                kit::text(text, t, TextKind::Body, &report_message(report));
            }
        });
}

fn list_well_height(height: f32, t: &Tokens) -> f32 {
    (height
        - PANE_HEADER_HEIGHT
        - t.space.sm
        - FIELD_LABEL_HEIGHT
        - t.space.xs
        - t.size.control
        - t.space.sm
        - t.size.control)
        .max(0.0)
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
        SmartTypeListsError::InvalidSeparator => "Separator must be 1 to 32 bytes of single-line text and not only spaces.",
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
    let t = app.tokens.clone();
    let Some(draft) = app.smart_type_lists_draft.as_mut() else {
        return;
    };
    let focus_requested = std::mem::take(&mut app.smart_type_lists_focus_requested);
    let (intent, appearance) = match show_window(
        ctx,
        &app.session,
        draft,
        &t,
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

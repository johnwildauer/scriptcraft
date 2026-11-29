//! Read-only native viewport for the active document's SmartType lists.

use crate::chrome::{status_bar, theme};
use crate::{app::ScriptCraftApp, commands::CommandInvocation};
use eframe::egui;
use scriptcraft_model::{SmartTypeAvailability, SmartTypeCategory};
use scriptcraft_session::editing::EditingSession;
use scriptcraft_commands::{Command, CommandOrigin};

const WINDOW_SIZE: [f32; 2] = [660.0, 480.0];
const MIN_WINDOW_SIZE: [f32; 2] = [440.0, 320.0];
const MAX_WINDOW_SIZE: [f32; 2] = [920.0, 720.0];
const CATEGORY_PANE_WIDTH: f32 = 184.0;

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-smart-type-lists")
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("SmartType Lists")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_max_inner_size(MAX_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Close);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ListsWindowIntent {
    SelectCategory(SmartTypeCategory),
    SelectValue(String),
    Close,
}

/// Composes the native read-only Lists viewport from the one active Session.
pub(crate) fn show_window(
    root_ctx: &egui::Context,
    session: &EditingSession,
    selected_category: SmartTypeCategory,
    selected_value: Option<&str>,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<ListsWindowIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            outcome = Some(Err(()));
            return;
        }

        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested
            && child_ctx.input(|input| input.viewport().focused) != Some(true)
        {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if child_ctx.input(|input| input.viewport().close_requested()) {
            outcome = Some(Ok((Some(ListsWindowIntent::Close), applied_appearance)));
            return;
        }
        if child_ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            outcome = Some(Ok((Some(ListsWindowIntent::Close), applied_appearance)));
            return;
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, applied, _) = theme::configure_appearance(
            &child_ctx,
            appearance_mode,
            applied_appearance,
        );

        let live_projection = session.current_smart_type_projection();
        let work = session.smart_type_projection_work_summary();
        let mut intent = None;
        let mut close_clicked = false;
        egui::CentralPanel::default().show_inside(viewport_ui, |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(CATEGORY_PANE_WIDTH, ui.available_height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |categories| {
                        categories.heading("Categories");
                        categories.separator();
                        for category in SmartTypeCategory::ALL {
                            let response = categories.selectable_label(
                                category == selected_category,
                                category_label(category),
                            );
                            if response.clicked() {
                                intent = Some(ListsWindowIntent::SelectCategory(category));
                            }
                        }
                    },
                );
                ui.separator();
                ui.vertical(|detail| {
                    detail.heading(category_label(selected_category));
                    detail.label("Selected value");
                    if matches!(selected_category, SmartTypeCategory::SceneIntros) {
                        detail.label(format!(
                            "Scene intro separator: {}",
                            literal_value(session.project().smart_type().scene_intro_separator())
                        ));
                    } else if matches!(selected_category, SmartTypeCategory::Times) {
                        detail.label(format!(
                            "Time separator: {}",
                            literal_value(session.project().smart_type().time_separator())
                        ));
                    }
                    detail.separator();

                    let (entries, available, omitted, is_live) = match selected_category {
                        SmartTypeCategory::Characters | SmartTypeCategory::Locations => {
                            let list = live_projection
                                .list(selected_category)
                                .expect("live SmartType category has a derived list");
                            (
                                list.entries(),
                                list.is_available(),
                                list.overflow_count(),
                                true,
                            )
                        }
                        category => {
                            let list = session.project().smart_type().list(category);
                            let (available, omitted) = match list.availability() {
                                SmartTypeAvailability::Available => (true, 0),
                                SmartTypeAvailability::Unavailable { omitted_entries } => {
                                    (false, *omitted_entries)
                                }
                            };
                            (list.entries(), available, omitted, false)
                        }
                    };

                    if !available {
                        detail.label("No value selected");
                        if omitted == 0 {
                            detail.label("Unavailable");
                        } else {
                            detail.label(format!("Unavailable — {omitted} entries omitted"));
                        }
                    } else {
                        if let Some(value) = selected_value.filter(|value| {
                            entries.iter().any(|entry| entry.as_str() == *value)
                        }) {
                            detail.add(egui::Label::new(value).selectable(true));
                        } else {
                            detail.label("No value selected");
                        }
                        if is_live && work.pending {
                            detail.label("Current-document projection refresh pending; showing the last published values.");
                        } else if is_live && work.failed {
                            detail.label("Projection refresh failed; showing the last published values.");
                        }
                        if omitted > 0 {
                            detail.label(format!("{omitted} entries omitted by projection bounds"));
                        }
                        if entries.is_empty() {
                            detail.label("No entries.");
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("smart-type-list-entries")
                                .auto_shrink([false, false])
                                .show(detail, |rows| {
                                    for entry in entries {
                                        let response = rows.selectable_label(
                                            selected_value == Some(entry.as_str()),
                                            entry.as_str(),
                                        );
                                        if response.clicked() {
                                            intent = Some(ListsWindowIntent::SelectValue(
                                                entry.clone(),
                                            ));
                                        }
                                    }
                                });
                        }
                    }
                });
            });

            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |footer| {
                close_clicked = footer.button("Close").clicked();
            });
        });
        outcome = Some(Ok((
            if close_clicked {
                Some(ListsWindowIntent::Close)
            } else {
                intent
            },
            applied,
        )));
    });
    outcome.unwrap_or(Ok((None, applied_appearance)))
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

/// Services deferred child close and composes the transient Lists viewport.
pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if std::mem::take(&mut app.smart_type_lists_native_close_pending) {
        send_close(ctx);
        app.appearance_applications
            .clear(theme::AppearanceContext::SmartTypeLists);
    }
    if !app.smart_type_lists_open {
        return;
    }

    let focus_requested = std::mem::take(&mut app.smart_type_lists_focus_requested);
    match show_window(
        ctx,
        &app.session,
        app.smart_type_lists_category,
        app.smart_type_lists_selected_value.as_deref(),
        focus_requested,
        app.appearance_mode,
        app.appearance_applications
            .get(theme::AppearanceContext::SmartTypeLists),
    ) {
        Ok((intent, applied)) => {
            app.appearance_applications
                .set(theme::AppearanceContext::SmartTypeLists, applied);
            match intent {
                Some(ListsWindowIntent::SelectCategory(category)) => {
                    app.smart_type_lists_category = category;
                    app.smart_type_lists_selected_value = None;
                }
                Some(ListsWindowIntent::SelectValue(value)) => {
                    app.smart_type_lists_selected_value = Some(value);
                }
                Some(ListsWindowIntent::Close) => dispatch_close(app, ctx),
                None => {}
            }
        }
        Err(()) => {
            app.show_error("SMARTTYPE_LISTS_VIEWPORT_UNSUPPORTED: Lists window closed");
            dispatch_close(app, ctx);
        }
    }
}

fn dispatch_close(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    app.dispatch_command(
        CommandInvocation::new(Command::DocumentSmartTypeClose, CommandOrigin::InternalFollowUp),
        ctx,
    );
}

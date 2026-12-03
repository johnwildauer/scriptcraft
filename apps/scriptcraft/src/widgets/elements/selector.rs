//! Compact presentation for the ordered built-in template catalog.

use super::state::{
    selector_mode_can_apply, selector_mode_can_create_new, TemplateSelectorError,
    TemplateSelectorMode,
};
use crate::chrome::kit::{self, ButtonKind, TextKind};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_fdx::{
    builtin_template_metadata, builtin_template_preview_description, builtin_templates,
    BuiltinTemplateId,
};

const CANCEL_LABEL: &str = "Cancel";
const APPLY_LABEL: &str = "Apply";
const NEW_LABEL: &str = "New";
const WINDOW_SIZE: [f32; 2] = [560.0, 360.0];
const MIN_WINDOW_SIZE: [f32; 2] = [480.0, 300.0];
const LIST_WIDTH: f32 = 176.0;

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-elements-template-selector")
}

fn viewport_builder(mode: TemplateSelectorMode) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(selector_title(mode))
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

/// A deferred selector interaction. None of these intents loads or constructs a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateSelectorIntent {
    SelectionChanged(BuiltinTemplateId),
    Cancel,
    Apply(BuiltinTemplateId),
    New(BuiltinTemplateId),
}

/// Apply is reachable only in the current-document mode with a catalog selection.
pub(crate) const fn selector_can_apply(
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
) -> bool {
    selector_mode_can_apply(mode, selected_template)
}

pub(crate) const fn selector_can_new(
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
) -> bool {
    selector_mode_can_create_new(mode, selected_template)
}

/// Shows the native catalog/preview viewport and returns an intent or unsupported outcome.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_template_selector(
    root_ctx: &egui::Context,
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
    error: Option<TemplateSelectorError>,
    t: &Tokens,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<TemplateSelectorIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(
        viewport_id(),
        viewport_builder(mode),
        |viewport_ui, class| {
            if class != egui::ViewportClass::Immediate {
                outcome = Some(Err(()));
                return;
            }
            let child_ctx = viewport_ui.ctx().clone();
            if child_ctx.input(|input| input.viewport().close_requested()) {
                outcome = Some(Ok((
                    Some(TemplateSelectorIntent::Cancel),
                    applied_appearance,
                )));
                return;
            }
            let escape_pressed = child_ctx.input(|input| input.key_pressed(egui::Key::Escape));
            if escape_pressed {
                outcome = Some(Ok((
                    Some(TemplateSelectorIntent::Cancel),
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
                    let mut selected = selected_template;
                    let mut cancel_clicked = false;
                    let mut primary_clicked = false;
                    show_selector_content(
                        ui,
                        t,
                        mode,
                        error,
                        focus_requested,
                        &mut selected,
                        &mut cancel_clicked,
                        &mut primary_clicked,
                    );
                    outcome = Some(Ok((
                        resolve_selector_intent(
                            true,
                            false,
                            cancel_clicked,
                            primary_clicked,
                            mode,
                            selected_template,
                            selected,
                        ),
                        applied,
                    )));
                });
        },
    );
    outcome.unwrap_or(Ok((None, applied_appearance)))
}

#[allow(clippy::too_many_arguments)]
fn show_selector_content(
    ui: &mut egui::Ui,
    t: &Tokens,
    mode: TemplateSelectorMode,
    error: Option<TemplateSelectorError>,
    focus_requested: bool,
    selected: &mut Option<BuiltinTemplateId>,
    cancel_clicked: &mut bool,
    primary_clicked: &mut bool,
) {
    let message = selector_error_text(error);
    let reserved = t.size.control
        + t.space.md
        + if message.is_some() {
            t.size.row + t.space.sm
        } else {
            0.0
        };
    let body_height = (ui.available_height() - reserved).max(1.0);
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width().max(1.0), body_height),
        egui::Layout::left_to_right(egui::Align::Min),
        |body| {
            body.spacing_mut().item_spacing.x = t.space.lg;
            let inset = t.space.xs * 2.0;
            body.allocate_ui_with_layout(
                egui::vec2(LIST_WIDTH, body_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    kit::well(ui, t, |ui| {
                        ui.set_min_size(egui::vec2(
                            (LIST_WIDTH - inset).max(0.0),
                            (body_height - inset).max(0.0),
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("elements-template-catalog")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for metadata in builtin_templates() {
                                    ui.push_id(metadata.id.as_str(), |ui| {
                                        let is_selected = *selected == Some(metadata.id);
                                        let response = kit::list_row(
                                            ui,
                                            t,
                                            None,
                                            metadata.display_name,
                                            None,
                                            is_selected,
                                        );
                                        if is_selected && focus_requested {
                                            response.request_focus();
                                        }
                                        if response.clicked() {
                                            *selected = Some(metadata.id);
                                        }
                                    });
                                }
                            });
                    });
                },
            );
            let preview_width = body.available_width().max(1.0);
            body.allocate_ui_with_layout(
                egui::vec2(preview_width, body_height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    kit::well(ui, t, |ui| {
                        ui.set_min_size(egui::vec2(
                            (preview_width - inset).max(0.0),
                            (body_height - inset).max(0.0),
                        ));
                        if let Some(id) = *selected {
                            let metadata = builtin_template_metadata(id);
                            kit::text(ui, t, TextKind::Title, metadata.display_name);
                            ui.add_space(t.space.sm);
                            if let Some(description) = builtin_template_preview_description(id) {
                                egui::ScrollArea::vertical()
                                    .id_salt("elements-template-preview-description")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let response = ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(description.as_str())
                                                    .font(t.font(t.text.body))
                                                    .color(t.colors.text),
                                            )
                                            .wrap()
                                            .selectable(true),
                                        );
                                        response.widget_info(|| {
                                            egui::WidgetInfo::labeled(
                                                egui::Role::Label,
                                                response.enabled(),
                                                format!("Preview Description: {description}"),
                                            )
                                        });
                                    });
                            }
                        }
                    });
                },
            );
        },
    );

    if let Some(message) = message {
        ui.add_space(t.space.sm);
        kit::text(ui, t, TextKind::Danger, message);
    }
    ui.add_space(t.space.md);
    let primary_enabled = selector_can_apply(mode, *selected) || selector_can_new(mode, *selected);
    kit::footer(ui, t, |footer| {
        *primary_clicked = footer
            .add_enabled_ui(primary_enabled, |ui| {
                kit::button(ui, t, ButtonKind::Primary, None, primary_label(mode))
            })
            .inner
            .clicked();
        *cancel_clicked =
            kit::button(footer, t, ButtonKind::Secondary, None, CANCEL_LABEL).clicked();
    });
}

fn resolve_selector_intent(
    window_open: bool,
    escape_pressed: bool,
    cancel_clicked: bool,
    primary_clicked: bool,
    mode: TemplateSelectorMode,
    previous_selection: Option<BuiltinTemplateId>,
    current_selection: Option<BuiltinTemplateId>,
) -> Option<TemplateSelectorIntent> {
    if !window_open || escape_pressed || cancel_clicked {
        Some(TemplateSelectorIntent::Cancel)
    } else if primary_clicked {
        match mode {
            TemplateSelectorMode::ApplyToCurrent if selector_can_apply(mode, current_selection) => {
                current_selection.map(TemplateSelectorIntent::Apply)
            }
            TemplateSelectorMode::NewDocument if selector_can_new(mode, current_selection) => {
                current_selection.map(TemplateSelectorIntent::New)
            }
            TemplateSelectorMode::ApplyToCurrent | TemplateSelectorMode::NewDocument => None,
        }
    } else if current_selection != previous_selection {
        current_selection.map(TemplateSelectorIntent::SelectionChanged)
    } else {
        None
    }
}

fn selector_title(mode: TemplateSelectorMode) -> &'static str {
    match mode {
        TemplateSelectorMode::ApplyToCurrent => "Apply a Template",
        TemplateSelectorMode::NewDocument => "New from Template",
    }
}

fn primary_label(mode: TemplateSelectorMode) -> &'static str {
    match mode {
        TemplateSelectorMode::ApplyToCurrent => APPLY_LABEL,
        TemplateSelectorMode::NewDocument => NEW_LABEL,
    }
}

fn selector_error_text(error: Option<TemplateSelectorError>) -> Option<&'static str> {
    match error? {
        TemplateSelectorError::TargetLoad => {
            Some("The selected template could not be loaded. The current document was not changed.")
        }
        TemplateSelectorError::CurrentDocumentEdit => {
            Some("The template could not be applied. The current document was not changed.")
        }
        TemplateSelectorError::NewDocumentLaunch => Some("The new document could not be opened."),
    }
}

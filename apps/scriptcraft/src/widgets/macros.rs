use crate::app::ScriptCraftApp;
use crate::chrome::kit::{self, ButtonKind, TextKind};
use crate::chrome::shortcuts::{macro_slot_label, ShortcutPlatform};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::commands::CommandInvocation;
use crate::presentation::close_viewport;
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, MacroSettingsSetValue};
use scriptcraft_model::{ElementTypeKey, MacroSettings, MacroSlot, Project, MACRO_SLOT_COUNT};
use std::sync::Arc;

const WINDOW_SIZE: [f32; 2] = [600.0, 360.0];
const MIN_WINDOW_SIZE: [f32; 2] = [520.0, 320.0];
const LIST_WIDTH: f32 = 200.0;
const CONTROL_WIDTH: f32 = 200.0;

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-macros")
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Macros")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacrosWindowIntent {
    Submit,
    Cancel,
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MacroSlotDraft {
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) element: Option<ElementTypeKey>,
    pub(crate) transition: Option<ElementTypeKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MacrosDraft {
    pub(crate) document_identity: Arc<()>,
    pub(crate) expected: MacroSettings,
    pub(crate) slots: Vec<MacroSlotDraft>,
    pub(crate) element_keys: Vec<ElementTypeKey>,
    pub(crate) selected: usize,
    pub(crate) error: Option<String>,
}

impl MacrosDraft {
    pub(crate) fn from_project(project: &Project) -> Self {
        let expected = project.macros().clone();
        let slots = expected
            .slots()
            .iter()
            .map(|slot| MacroSlotDraft {
                name: slot.name().to_owned(),
                text: slot.text().to_owned(),
                element: slot.element().cloned(),
                transition: slot.transition().cloned(),
            })
            .collect();
        Self {
            document_identity: Arc::clone(project.layout_identity()),
            expected,
            slots,
            element_keys: project
                .element_definitions()
                .iter()
                .map(|definition| definition.key.clone())
                .collect(),
            selected: 0,
            error: None,
        }
    }

    pub(crate) fn updated(&self) -> Option<MacroSettings> {
        let slots = self
            .slots
            .iter()
            .map(|slot| {
                MacroSlot::new(
                    slot.name.clone(),
                    slot.text.clone(),
                    slot.element.clone(),
                    slot.transition.clone(),
                )
                .ok()
            })
            .collect::<Option<Vec<_>>>()?;
        MacroSettings::new(<[MacroSlot; MACRO_SLOT_COUNT]>::try_from(slots).ok()?).ok()
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_window(
    root_ctx: &egui::Context,
    draft: &mut MacrosDraft,
    t: &Tokens,
    platform: ShortcutPlatform,
    identity_matches: bool,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> Result<(Option<MacrosWindowIntent>, theme::AppliedAppearance), ()> {
    let mut outcome = None;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            outcome = Some(Err(()));
            return;
        }

        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested && child_ctx.input(|input| input.viewport().focused) != Some(true) {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if child_ctx.input(|input| input.viewport().close_requested())
            || child_ctx.input(|input| input.key_pressed(egui::Key::Escape))
        {
            outcome = Some(Ok((Some(MacrosWindowIntent::Cancel), applied_appearance)));
            return;
        }

        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, applied, _) =
            theme::configure_appearance(&child_ctx, appearance_mode, applied_appearance);

        let mut cancel_clicked = false;
        let mut submit_clicked = false;
        egui::CentralPanel::default().frame(kit::dialog_frame(t)).show(viewport_ui, |ui| {
            draft.selected = draft.selected.min(draft.slots.len().saturating_sub(1));
            let selected = draft.selected;
            let valid = draft.updated().is_some();
            let message = if !identity_matches {
                Some("The active document changed; these macros cannot be applied to it.".to_owned())
            } else if draft.error.is_some() {
                draft.error.clone()
            } else if !valid {
                Some(
                    "A macro name is at most 128 bytes and its text at most 1024 bytes of single-line text."
                        .to_owned(),
                )
            } else {
                None
            };

            let message_height = if message.is_some() {
                t.size.row + t.space.sm
            } else {
                0.0
            };
            let body_height =
                (ui.available_height() - (t.size.control + t.space.md) - message_height).max(1.0);
            let labels: Vec<String> = draft
                .slots
                .iter()
                .enumerate()
                .map(|(index, slot)| format!("{}: {}", macro_slot_label(index, platform), slot.name))
                .collect();
            let mut changed = false;
            let mut clicked = None;

            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), body_height),
                egui::Layout::left_to_right(egui::Align::Min),
                |body| {
                    body.spacing_mut().item_spacing.x = t.space.lg;
                    body.allocate_ui_with_layout(
                        egui::vec2(LIST_WIDTH, body_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |left| {
                            left.spacing_mut().item_spacing.y = 0.0;
                            left.add_enabled_ui(identity_matches, |left| {
                                changed |= kit::text_field(
                                    left,
                                    t,
                                    "Macro name",
                                    &mut draft.slots[selected].name,
                                    "Name",
                                    LIST_WIDTH,
                                )
                                .changed();
                                left.add_space(t.space.sm);
                                let list_height =
                                    (body_height - t.size.control - t.space.sm).max(1.0);
                                let list_inner_height =
                                    (list_height - 2.0 * t.space.xs - 2.0 * t.stroke.thin).max(1.0);
                                kit::well(left, t, |well| {
                                    well.set_min_size(egui::vec2(
                                        (LIST_WIDTH - t.space.xs * 2.0).max(0.0),
                                        list_inner_height,
                                    ));
                                    egui::ScrollArea::vertical()
                                        .id_salt("macros-slot-list")
                                        .max_height(list_inner_height)
                                        .auto_shrink([false, false])
                                        .show(well, |rows| {
                                            rows.spacing_mut().item_spacing.y = 0.0;
                                            for (index, label) in labels.iter().enumerate() {
                                                let is_selected = index == selected;
                                                let response = rows
                                                    .push_id(index, |row| {
                                                        kit::list_row(
                                                            row,
                                                            t,
                                                            None,
                                                            label,
                                                            None,
                                                            is_selected,
                                                        )
                                                    })
                                                    .inner;
                                                if focus_requested && is_selected {
                                                    response.request_focus();
                                                }
                                                if response.clicked() {
                                                    clicked = Some(index);
                                                }
                                            }
                                        });
                                });
                            });
                        },
                    );
                    let right_width = body.available_width();
                    body.allocate_ui_with_layout(
                        egui::vec2(right_width, body_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |right| {
                            right.add_enabled_ui(identity_matches, |right| {
                                let slot = &mut draft.slots[selected];
                                let keys = &draft.element_keys;
                                kit::text(right, t, TextKind::Body, "Macro Text");
                                changed |= kit::text_field(
                                    right,
                                    t,
                                    "Macro text",
                                    &mut slot.text,
                                    "",
                                    right.available_width(),
                                )
                                .changed();
                                kit::form_row(right, t, "Macro Element", |row| {
                                    changed |= element_select(
                                        row,
                                        t,
                                        "Macro element",
                                        keys,
                                        &mut slot.element,
                                    );
                                });
                                kit::form_row(right, t, "Transition To", |row| {
                                    changed |= element_select(
                                        row,
                                        t,
                                        "Macro transition",
                                        keys,
                                        &mut slot.transition,
                                    );
                                });
                            });
                        },
                    );
                },
            );

            if let Some(index) = clicked {
                draft.selected = index;
            }
            if changed {
                draft.error = None;
            }

            if let Some(message) = message.as_deref() {
                ui.add_space(t.space.sm);
                kit::text(ui, t, TextKind::Danger, message);
            }
            ui.add_space(t.space.md);
            kit::footer(ui, t, |footer| {
                submit_clicked = footer
                    .add_enabled_ui(identity_matches && valid, |ui| {
                        kit::button(ui, t, ButtonKind::Primary, None, "OK")
                    })
                    .inner
                    .clicked();
                cancel_clicked =
                    kit::button(footer, t, ButtonKind::Secondary, None, "Cancel").clicked();
            });
        });
        let intent = if cancel_clicked {
            Some(MacrosWindowIntent::Cancel)
        } else if submit_clicked {
            Some(MacrosWindowIntent::Submit)
        } else {
            None
        };
        outcome = Some(Ok((intent, applied)));
    });
    outcome.unwrap_or(Ok((None, applied_appearance)))
}

fn element_select(
    ui: &mut egui::Ui,
    t: &Tokens,
    name: &str,
    keys: &[ElementTypeKey],
    current: &mut Option<ElementTypeKey>,
) -> bool {
    let current_label = current.as_ref().map_or("None", ElementTypeKey::as_str);
    let mut options = vec!["None"];
    options.extend(keys.iter().map(ElementTypeKey::as_str));
    if current.is_some() && !options.contains(&current_label) {
        options.push(current_label);
    }
    let Some(choice) = kit::select_menu(ui, t, name, current_label, &options, CONTROL_WIDTH) else {
        return false;
    };
    let picked = if choice == 0 {
        None
    } else {
        ElementTypeKey::new(options[choice]).ok()
    };
    *current = picked;
    true
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    if !app.element_windows.macros_open() {
        return;
    }

    let t = app.tokens.clone();
    let identity = Arc::clone(app.session.project().layout_identity());
    let focus_requested = app.element_windows.take_macros_focus_request();
    let appearance_mode = app.appearance_mode;
    let applied = app
        .appearance_applications
        .get(theme::AppearanceContext::Macros);
    let Some(draft) = app.element_windows.macros_draft_mut() else {
        return;
    };
    let identity_matches = Arc::ptr_eq(&draft.document_identity, &identity);
    let result = show_window(
        ctx,
        draft,
        &t,
        ShortcutPlatform::current(),
        identity_matches,
        focus_requested,
        appearance_mode,
        applied,
    );
    let submit = match &result {
        Ok((Some(MacrosWindowIntent::Submit), _)) => {
            draft.updated().map(|updated| Command::DocumentMacrosSet {
                request: Box::new(MacroSettingsSetValue::new(draft.expected.clone(), updated)),
            })
        }
        _ => None,
    };
    match result {
        Ok((intent, applied)) => {
            app.appearance_applications
                .set(theme::AppearanceContext::Macros, applied);
            match intent {
                Some(MacrosWindowIntent::Submit) => {
                    if let Some(command) = submit {
                        dispatch(app, ctx, command);
                    }
                }
                Some(MacrosWindowIntent::Cancel) => {
                    dispatch(app, ctx, Command::DocumentMacrosClose)
                }
                None => {}
            }
        }
        Err(()) => {
            app.show_error("MACROS_VIEWPORT_UNSUPPORTED: macros window unavailable");
            dispatch(app, ctx, Command::DocumentMacrosClose);
        }
    }
}

fn dispatch(app: &mut ScriptCraftApp, ctx: &egui::Context, command: Command) {
    app.dispatch_command(
        CommandInvocation::new(command, CommandOrigin::InternalFollowUp),
        ctx,
    );
}

//! Same-process native title-page viewport and its child-only composition.
//!
//! This remains an ordinary top-level native window, not a native OS owned child.
//! The callback borrows the existing ScriptCraftApp synchronously through egui's
//! public immediate-viewport API; no application, process, session, document,
//! menu controller, or save path is created here. Embedded fallback callbacks are
//! rejected rather than rendered as an in-place editor.

use crate::{
    app::{ScriptCraftApp, TitlePageViewState},
    chrome::{status_bar, theme},
    commands::CommandInvocation,
};
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, EditorSurface};

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-title-page-editor")
}
pub(crate) fn native_title(main_window_title: &str) -> String {
    format!("Title Page - {main_window_title}")
}

fn viewport_builder(main_window_title: &str) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(native_title(main_window_title))
        .with_inner_size([820.0, 680.0])
        .with_min_inner_size([520.0, 420.0])
        .with_resizable(true)
}

fn accepts_viewport_class(class: egui::ViewportClass) -> bool {
    class == egui::ViewportClass::Immediate
}

pub(crate) fn send_close(ctx: &egui::Context) {
    ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Close);
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, root_ctx: &egui::Context) {
    if !app.title_page_window_open || app.title_viewport_unsupported {
        if app.title_viewport_unsupported {
            app.appearance_applications
                .clear(theme::AppearanceContext::TitlePage);
        }
        return;
    }

    let focus_requested = std::mem::take(&mut app.title_page_focus_requested);
    root_ctx.show_viewport_immediate(
        viewport_id(),
        viewport_builder(&app.native_title),
        |ui, class| {
            if !accepts_viewport_class(class) {
                // egui 0.34 deliberately falls back to an embedded Window when
                // the renderer/backend cannot create another native viewport.
                // Do not render any editor content in that callback.
                app.title_viewport_unsupported = true;
                app.set_title_page_window_open(false);
                app.title_page_focus_requested = false;
                app.show_error(
                    "TITLE_PAGE_VIEWPORT_UNSUPPORTED: this renderer cannot create a separate native window; title editor remains closed",
                );
                return;
            }

            let child_ctx = ui.ctx().clone();
            if child_ctx.input(|input| input.viewport().close_requested()) {
                if app.timer_popup_surface == EditorSurface::TitlePage {
                    app.finalize_sprint_timer_popup(&child_ctx);
                }
                app.set_title_page_window_open(false);
                return;
            }
            if child_ctx.input(|input| input.viewport().focused) == Some(true) {
                if app.dialogue_continuation_window_open {
                    child_ctx.send_viewport_cmd_to(
                        crate::widgets::dialogue_continuation_settings::viewport_id(),
                        egui::ViewportCommand::Focus,
                    );
                } else if app.smart_type_lists_open {
                    child_ctx.send_viewport_cmd_to(
                        crate::widgets::smart_type_lists::viewport_id(),
                        egui::ViewportCommand::Focus,
                    );
                } else if app.spelling_window.is_some() {
                    child_ctx.send_viewport_cmd_to(
                        crate::widgets::spelling_window::viewport_id(),
                        egui::ViewportCommand::Focus,
                    );
                } else if app.element_windows.owns_input() {
                    crate::widgets::elements::focus_topmost_element_viewport(app, &child_ctx);
                } else {
                    app.set_active_editor_surface(EditorSurface::TitlePage);
                }
            }

            app.swap_title_view_state();
            let native_scale =
                child_ctx.input(|input| input.viewport().native_pixels_per_point);
            let effective_scale = status_bar::resolved_ui_pixels_per_point(native_scale);
            let scale_changed = app.effective_pixels_per_point != Some(effective_scale);
            app.effective_pixels_per_point = Some(effective_scale);
            child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
            if scale_changed {
                app.page_geometry.invalidate();
                app.page_scale = None;
            }
            let (_, applied, palette) = theme::configure_appearance(
                &child_ctx,
                app.appearance_mode,
                app.appearance_applications
                    .get(theme::AppearanceContext::TitlePage),
            );
            app.appearance_applications
                .set(theme::AppearanceContext::TitlePage, applied);
            app.theme_palette = palette;
            if app.pending_fdx_open.is_none()
                && !app.replacement_open_pending()
                && !app.element_windows.owns_input()
                && !app.smart_type_lists_open
                && app.spelling_window.is_none()
                && !app.dialogue_continuation_window_open
            {
                app.adapt_title_page_wheel_input(&child_ctx);
                app.handle_surface_input(&child_ctx, EditorSurface::TitlePage);
            }
            show_child_panels(app, ui, &child_ctx);
            app.swap_title_view_state();
        },
    );

    if !app.title_page_window_open {
        app.close_title_page_window(root_ctx);
        app.title_view = TitlePageViewState::default();
        app.title_view_reset_pending = false;
    }

    if focus_requested && app.title_page_window_open && !app.title_viewport_unsupported {
        root_ctx.send_viewport_cmd_to(viewport_id(), egui::ViewportCommand::Focus);
    }
}

fn show_child_panels(app: &mut ScriptCraftApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let now = app.timer_now();
    app.reconcile_sprint_timer(now);
    let palette = app.theme_palette;

    egui::Panel::top("title-page-toolbar")
        .frame(egui::Frame::NONE.fill(palette.toolbar.background))
        .show_separator_line(false)
        .exact_size(crate::chrome::toolbar::toolbar_content_height(
            &ctx.global_style(),
        ))
        .show_inside(ui, |ui| {
            ui.scope(|ui| {
                app.toolbar_for_surface(ui, EditorSurface::TitlePage, true);
            });
            if palette.toolbar.border != egui::Color32::TRANSPARENT {
                let rect = ui.max_rect().intersect(ui.clip_rect());
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left(), rect.bottom() - 0.5),
                        egui::pos2(rect.right(), rect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(
                        crate::chrome::toolbar::TOOLBAR_BOTTOM_BORDER_WIDTH,
                        palette.toolbar.border,
                    ),
                );
            }
        });

    let page = app.page_geometry.visible_page(
        app.performance.frames,
        app.session.revision(),
        ctx.content_rect(),
        app.page_scale.unwrap_or(f32::NAN),
        app.reveal_intent == crate::views::script::RevealIntent::Conditional
            || crate::views::script::zoom_scroll::page_geometry_input_invalidated(
                ctx,
                app.page_geometry.clip(),
            ),
    );
    let mut timer_button_rect = None;
    let status_panel = egui::Panel::bottom("title-page-status")
        .frame(status_bar::status_panel_frame(ctx, palette.status))
        .default_size(status_bar::default_panel_height())
        .show_separator_line(false)
        .show_inside(ui, |ui| {
            let intents = status_bar::show_title_page(
                ui,
                palette.status,
                page,
                app.zoom_percent,
                app.appearance_mode,
            );
            timer_button_rect = intents.timer_button_rect;
            for command in intents.commands {
                let opening_timer = matches!(command, Command::ToolsSprintTimerTogglePopup)
                    && !app.sprint_timer.popup_open;
                app.dispatch_command(CommandInvocation::new(command, CommandOrigin::Pointer), ctx);
                if opening_timer {
                    app.attach_sprint_timer_popup_to_surface(
                        timer_button_rect.unwrap_or(egui::Rect::NOTHING),
                        EditorSurface::TitlePage,
                        ctx,
                    );
                }
            }
        });
    status_bar::paint_panel_top_border(ui, status_panel.response.rect, palette.status);

    egui::CentralPanel::default()
        .frame(crate::views::script::central_panel_frame(
            ctx,
            scriptcraft_commands::ScriptViewMode::Page,
            palette.script_workspace,
        ))
        .show_inside(ui, |ui| {
            let editor_scrollbar = palette.script_workspace.editor_scrollbar;
            crate::views::script::with_editor_surface_scrollbar_presentation(
                ui,
                editor_scrollbar,
                |ui| {
                    app.live_document_surface(ui, EditorSurface::TitlePage)
                },
            )
        });
    if app.pending_fdx_open.is_none()
        && !app.replacement_open_pending()
        && !app.element_windows.owns_input()
        && !app.smart_type_lists_open
        && app.spelling_window.is_none()
        && !app.dialogue_continuation_window_open
    {
        app.open_pending_sprint_timer_completion(
            EditorSurface::TitlePage,
            timer_button_rect,
            ctx,
        );
    }
    if app.timer_popup_surface == EditorSurface::TitlePage
        && !app.element_windows.owns_input()
        && !app.smart_type_lists_open
        && app.spelling_window.is_none()
        && !app.dialogue_continuation_window_open
    {
        let host_geometry = app.sprint_timer_host_geometry(EditorSurface::TitlePage);
        for command in crate::widgets::sprint_timer::show_popup_with_host_geometry(
            ctx,
            &mut app.sprint_timer,
            now,
            host_geometry,
        ) {
            app.dispatch_command(CommandInvocation::new(command, CommandOrigin::Pointer), ctx);
        }
        if app.sprint_timer.take_popup_close_completion() {
            app.finalize_sprint_timer_popup(ctx);
        }
    }
}

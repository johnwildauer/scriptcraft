use crate::app::ScriptCraftApp;
use crate::chrome::kit;
use crate::commands::CommandInvocation;
use crate::presentation::material_font::icons;
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, EditorSurface};

#[derive(Default)]
pub(crate) struct NavigatorState {
    last_current: Option<usize>,
}

pub(crate) fn show(app: &mut ScriptCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let t = app.tokens.clone();
    let caret_element = app.session.selection().focus.element;
    let last_current = app.navigator.last_current;

    let mut clicked: Option<(usize, egui::Id)> = None;
    let mut close = false;
    let mut current: Option<usize> = None;

    let panel = egui::Panel::left("navigator")
        .resizable(true)
        .default_size(240.0)
        .size_range(180.0..=420.0)
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(t.colors.surface)
                .inner_margin(egui::Margin::same(8)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Navigator")
                        .font(t.font_strong(t.text.emphasis))
                        .color(t.colors.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if kit::icon_button(ui, &t, icons::ICON_CLOSE, "Hide Navigator", false)
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
            kit::section_header(ui, &t, "Scenes");
            let scenes = app
                .story_map_projection
                .snapshot()
                .map(|snapshot| snapshot.scenes.as_slice())
                .filter(|scenes| !scenes.is_empty());
            let Some(scenes) = scenes else {
                ui.label(
                    egui::RichText::new("No scenes yet")
                        .font(t.font(t.text.body))
                        .color(t.colors.text_weak),
                );
                return;
            };
            current = scenes
                .iter()
                .rposition(|scene| scene.element_index <= caret_element);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (index, scene) in scenes.iter().enumerate() {
                        let label = if scene.heading.trim().is_empty() {
                            "Untitled scene"
                        } else {
                            scene.heading.as_str()
                        };
                        let detail = (scene.start_page.floor() as u64 + 1).to_string();
                        let is_current = Some(index) == current;
                        let row =
                            kit::list_row(ui, &t, None, label, Some(detail.as_str()), is_current);
                        if is_current && current != last_current {
                            row.scroll_to_me(None);
                        }
                        if row.clicked() {
                            clicked = Some((scene.element_index, row.id));
                        }
                    }
                });
        });

    let rect = panel.response.rect;
    ui.painter().vline(
        rect.right(),
        rect.y_range(),
        egui::Stroke::new(t.stroke.thin, t.colors.bar_border),
    );

    app.navigator.last_current = current;

    if let Some((element, row_id)) = clicked {
        if let Ok(selection) = scriptcraft_commands::Selection::from_core(
            scriptcraft_model::Selection::caret(scriptcraft_model::Position { element, offset: 0 }),
        ) {
            app.dispatch_command(
                CommandInvocation::new(
                    Command::EditorSelectionSet {
                        selection,
                        surface: EditorSurface::Body,
                    },
                    CommandOrigin::Pointer,
                ),
                &ctx,
            );
        }
        if !ctx.input(|input| input.key_pressed(egui::Key::Enter)) {
            ctx.memory_mut(|memory| memory.request_focus(row_id));
        }
    }

    if close {
        app.dispatch_command(
            CommandInvocation::new(Command::ViewNavigatorToggle, CommandOrigin::Pointer),
            &ctx,
        );
    }
}

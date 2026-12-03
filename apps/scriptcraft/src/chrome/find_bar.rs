use crate::app::{RootDocumentView, ScriptCraftApp};
use crate::chrome::kit::{self, ButtonKind};
use crate::commands::{CommandInvocation, DesktopCommandOutcome};
use crate::presentation::material_font::icons;
use eframe::egui;
use scriptcraft_commands::{
    Command, CommandOrigin, CommandOutcome, EditorSurface, Selection as CommandSelection,
};
use scriptcraft_model::Selection;
use scriptcraft_session::editing::{find_body_matches, FindOptions};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct FindState {
    pub(crate) open: bool,
    pub(crate) field_focused: bool,
    query: String,
    replacement: String,
    options: FindOptions,
    matches: Vec<Selection>,
    current: Option<usize>,
    origin: (usize, usize),
    searched: Option<(usize, u64, String, FindOptions)>,
    focus_query: bool,
    select_on_search: bool,
    notice: Option<String>,
}

pub(crate) fn show(app: &mut ScriptCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    let t = app.tokens.clone();

    let key = (
        Arc::as_ptr(app.session.project().layout_identity()) as usize,
        app.session.revision(),
        app.find.query.clone(),
        app.find.options,
    );
    let mut select_now = false;
    if app.find.searched.as_ref() != Some(&key) {
        app.find.matches =
            find_body_matches(app.session.project(), &app.find.query, app.find.options);
        let origin = app.find.origin;
        app.find.current = app
            .find
            .matches
            .iter()
            .position(|m| {
                let start = m.ordered().0;
                (start.element, start.offset) >= origin
            })
            .or((!app.find.matches.is_empty()).then_some(0));
        app.find.searched = Some(key);
        select_now = std::mem::take(&mut app.find.select_on_search) && app.find.current.is_some();
    }

    let mut close = false;
    let mut next = false;
    let mut previous = false;
    let mut replace_one = false;
    let mut replace_all = false;
    let mut refocus = None;

    if app.find.field_focused {
        ctx.input_mut(|input| {
            if input.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter) {
                previous = true;
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                next = true;
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                close = true;
            }
        });
    }

    let panel = egui::Panel::top("find-bar")
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(t.colors.bar)
                .inner_margin(egui::Margin::symmetric(8, 6)),
        )
        .show(ui, |ui| {
            let has_matches = !app.find.matches.is_empty();
            let find = ui
                .horizontal(|ui| {
                    let find = kit::text_field(
                        ui,
                        &t,
                        "Find",
                        &mut app.find.query,
                        "Find in script",
                        220.0,
                    );
                    if app.find.focus_query {
                        find.request_focus();
                        app.find.focus_query = false;
                    }
                    if find.changed() {
                        app.find.select_on_search = true;
                        app.find.notice = None;
                    }
                    ui.add_enabled_ui(has_matches, |ui| {
                        if kit::icon_button(
                            ui,
                            &t,
                            icons::ICON_CHEVRON_LEFT,
                            "Previous match",
                            false,
                        )
                        .clicked()
                        {
                            previous = true;
                        }
                        if kit::icon_button(ui, &t, icons::ICON_CHEVRON_RIGHT, "Next match", false)
                            .clicked()
                        {
                            next = true;
                        }
                    });
                    let count = if app.find.query.is_empty() {
                        None
                    } else if !has_matches {
                        Some("No results".to_owned())
                    } else {
                        app.find
                            .current
                            .map(|i| format!("{} of {}", i + 1, app.find.matches.len()))
                    };
                    if let Some(count) = count {
                        ui.label(
                            egui::RichText::new(count)
                                .font(t.font(t.text.small))
                                .color(t.colors.text_secondary),
                        );
                    }
                    let case =
                        kit::checkbox(ui, &t, "Match case", &mut app.find.options.match_case);
                    let word =
                        kit::checkbox(ui, &t, "Whole word", &mut app.find.options.whole_word);
                    if case.changed() || word.changed() {
                        app.find.select_on_search = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if kit::icon_button(ui, &t, icons::ICON_CLOSE, "Close Find", false)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                    find
                })
                .inner;
            ui.add_space(t.space.xs);
            let replace = ui
                .horizontal(|ui| {
                    let replace = kit::text_field(
                        ui,
                        &t,
                        "Replace",
                        &mut app.find.replacement,
                        "Replace with",
                        220.0,
                    );
                    ui.add_enabled_ui(app.find.current.is_some(), |ui| {
                        if kit::button(ui, &t, ButtonKind::Secondary, None, "Replace").clicked() {
                            replace_one = true;
                        }
                    });
                    ui.add_enabled_ui(has_matches, |ui| {
                        if kit::button(ui, &t, ButtonKind::Secondary, None, "Replace All").clicked()
                        {
                            replace_all = true;
                        }
                    });
                    if let Some(notice) = &app.find.notice {
                        ui.label(
                            egui::RichText::new(notice)
                                .font(t.font(t.text.small))
                                .color(t.colors.text_secondary),
                        );
                    }
                    replace
                })
                .inner;
            app.find.field_focused = find.has_focus() || replace.has_focus();
            refocus = Some(if replace.has_focus() {
                replace.id
            } else {
                find.id
            });
        });
    let rect = panel.response.rect;
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        egui::Stroke::new(t.stroke.thin, t.colors.bar_border),
    );

    let replacement = app.find.replacement.replace(['\r', '\n'], " ");
    let mut dispatched = false;
    let mut select_index = None;
    let mut replace_ranges = None;
    if close {
        app.close_find_bar(&ctx);
        return;
    } else if replace_all {
        let ranges = app
            .find
            .matches
            .iter()
            .map(|m| CommandSelection::from_core(*m))
            .collect::<Result<Vec<_>, _>>();
        replace_ranges = ranges.ok().map(|ranges| (ranges, true));
    } else if replace_one {
        let range = app
            .find
            .current
            .and_then(|i| app.find.matches.get(i))
            .and_then(|m| CommandSelection::from_core(*m).ok());
        replace_ranges = range.map(|range| (vec![range], false));
    } else {
        let n = app.find.matches.len();
        select_index = if n == 0 {
            None
        } else if previous {
            Some(app.find.current.map_or(n - 1, |c| (c + n - 1) % n))
        } else if next {
            Some(app.find.current.map_or(0, |c| (c + 1) % n))
        } else if select_now {
            app.find.current
        } else {
            None
        };
    }

    if let Some((ranges, all)) = replace_ranges {
        let count = ranges.len();
        let result = app.dispatch_command(
            CommandInvocation::new(
                Command::EditorFindReplace {
                    ranges,
                    replacement,
                },
                CommandOrigin::Pointer,
            ),
            &ctx,
        );
        dispatched = true;
        if matches!(
            result.outcome,
            DesktopCommandOutcome::Editor(CommandOutcome::Changed)
        ) {
            if all {
                app.find.notice = Some(format!("Replaced {count}"));
            } else {
                let focus = app.session.selection().focus;
                app.find.origin = (focus.element, focus.offset);
                app.find.select_on_search = true;
                app.find.notice = None;
            }
        }
    } else if let Some(i) = select_index {
        if let Some(m) = app.find.matches.get(i).copied() {
            let start = m.ordered().0;
            app.find.origin = (start.element, start.offset);
            app.find.current = Some(i);
            if let Ok(selection) = CommandSelection::from_core(m) {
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
                if let Some(id) = refocus {
                    ctx.memory_mut(|memory| memory.request_focus(id));
                    app.find.field_focused = true;
                }
                dispatched = true;
            }
        }
    }
    if dispatched {
        ctx.request_repaint();
    }
}

impl ScriptCraftApp {
    pub(crate) fn open_find_bar(&mut self, ctx: &egui::Context) {
        let (start, end) = self.session.selection().ordered();
        if !self.find.open
            && start.element == end.element
            && start.offset < end.offset
            && end.offset - start.offset <= 200
        {
            if let Some(seed) = self
                .session
                .project()
                .elements
                .get(start.element)
                .and_then(|element| element.text.get(start.offset..end.offset))
            {
                self.find.query = seed.to_owned();
            }
        }
        self.find.origin = (start.element, start.offset);
        self.find.open = true;
        self.find.field_focused = true;
        self.find.focus_query = true;
        self.find.select_on_search = true;
        self.find.searched = None;
        self.find.current = None;
        self.find.notice = None;
        self.smart_type_popup_state.reset();
        self.dismiss_smart_type_popup();
        self.view.surface_focused = false;
        self.title_view.view.surface_focused = false;
        self.view.drag_anchor = None;
        ctx.memory_mut(|memory| {
            if let Some(editor_id) = self.editor_surface_id {
                memory.surrender_focus(editor_id);
            }
            if let Some(editor_id) = self.title_editor_surface_id {
                memory.surrender_focus(editor_id);
            }
        });
        self.command_projection_cache = None;
        ctx.request_repaint();
    }

    pub(crate) fn close_find_bar(&mut self, ctx: &egui::Context) {
        self.find.open = false;
        self.find.field_focused = false;
        self.find.matches.clear();
        self.find.current = None;
        self.find.searched = None;
        self.find.notice = None;
        self.command_projection_cache = None;
        if self.root_document_view == RootDocumentView::Script
            && self.active_editor_surface == EditorSurface::Body
        {
            self.restore_editor_focus(ctx);
            self.view.surface_focused = true;
        }
        ctx.request_repaint();
    }
}

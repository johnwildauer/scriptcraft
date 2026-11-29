//! Transient Body SmartType completion context, keyboard routing, and popup paint.

use super::ScriptCraftApp;
use crate::app::RootDocumentView;
use crate::commands::CommandInvocation;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use scriptcraft_commands::{
    Command, CommandOrigin, SmartTypeAcceptanceValue, SmartTypeCategoryValue,
    SmartTypeOwnerIdValue,
};
use scriptcraft_model::{
    parse_cue_identity, parse_scene_heading, SceneHeadingParse, SmartTypeAvailability,
    SmartTypeCategory, StableId,
};
use std::ops::Range;
use std::sync::Arc;

const POPUP_WIDTH: f32 = 280.0;
const ROW_HEIGHT: f32 = 24.0;
const MAX_POPUP_HEIGHT: f32 = 240.0;
const POPUP_GAP: f32 = 4.0;
const POPUP_VERTICAL_FRAME_PADDING: f32 = 16.0;

#[derive(Debug, Clone)]
struct SmartTypePopupContext {
    document_identity: Arc<()>,
    owner_index: usize,
    owner_id: StableId,
    owner_type: String,
    owner_text: String,
    caret_offset: usize,
    component_range: Range<usize>,
    category: SmartTypeCategory,
    projection_generation: u64,
    mutation_token: u64,
}

impl PartialEq for SmartTypePopupContext {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.document_identity, &other.document_identity)
            && self.owner_index == other.owner_index
            && self.owner_id == other.owner_id
            && self.owner_type == other.owner_type
            && self.owner_text == other.owner_text
            && self.caret_offset == other.caret_offset
            && self.component_range == other.component_range
            && self.category == other.category
            && self.projection_generation == other.projection_generation
            && self.mutation_token == other.mutation_token
    }
}

impl Eq for SmartTypePopupContext {}

#[derive(Debug, Clone)]
struct SmartTypePopupModel {
    context: SmartTypePopupContext,
    matches: Vec<String>,
    return_captures: bool,
}

#[derive(Debug, Default)]
pub(crate) struct SmartTypePopupState {
    active: Option<SmartTypePopupContext>,
    dismissed: Option<SmartTypePopupContext>,
    highlighted: usize,
    hit_rect: Option<Rect>,
}

impl SmartTypePopupState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn clear_hit_rect(&mut self) {
        self.hit_rect = None;
    }
}

#[derive(Debug, Clone)]
struct CompletionComponent {
    category: SmartTypeCategory,
    range: Range<usize>,
}

impl ScriptCraftApp {
    fn smart_type_popup_safe(&self, ctx: &egui::Context) -> bool {
        self.root_document_view == RootDocumentView::Script
            && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
            && self.surface_focused
            && !self.title_view_state_swapped
            && !self.title_view.surface_focused
            && !self.script_note_workspace.focused
            && !self.beat_text.focused
            && !self.smart_type_lists_open
            && !self.dialogue_continuation_window_open
            && !self.ime_active
            && self.ime_preedit.is_empty()
            && !self.body_auto_scroll_blocked(ctx)
    }

    fn smart_type_popup_model(&self, ctx: &egui::Context) -> Option<SmartTypePopupModel> {
        if !self.smart_type_popup_safe(ctx) {
            return None;
        }
        let selection = self.session.selection();
        if selection.anchor != selection.focus {
            return None;
        }
        let caret = selection.focus;
        let project = self.session.project();
        let owner = project.elements.get(caret.element)?;
        if owner.text.chars().any(|character| matches!(character, '\n' | '\r'))
            || !owner.text.is_char_boundary(caret.offset)
        {
            return None;
        }
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        let projection = self.session.current_smart_type_projection();
        if !projection.belongs_to(project) {
            return None;
        }
        let component = completion_component(
            &owner.text,
            caret.offset,
            project.smart_type(),
            capabilities.character_cue,
            capabilities.scene_boundary,
            capabilities.transition,
        )?;
        let prefix = owner.text.get(component.range.clone())?.to_owned();
        let matches = if component.category == SmartTypeCategory::Extensions {
            let list = project.smart_type().list(SmartTypeCategory::Extensions);
            if matches!(list.availability(), SmartTypeAvailability::Available) {
                let folded_prefix = prefix.to_lowercase();
                list.entries()
                    .iter()
                    .filter(|value| {
                        parenthetical_inner(value)
                            .to_lowercase()
                            .starts_with(&folded_prefix)
                    })
                    .take(100)
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            }
        } else {
            self.session.smart_type_suggestions(
                component.category,
                &prefix,
                Some(owner.id.as_str()),
            )
        };
        let return_captures = !(matches.len() == 1
            && suggestion_component(component.category, &matches[0]).to_lowercase()
                == prefix.to_lowercase());
        Some(SmartTypePopupModel {
            context: SmartTypePopupContext {
                document_identity: Arc::clone(project.layout_identity()),
                owner_index: caret.element,
                owner_id: owner.id.clone(),
                owner_type: owner.element_type.as_str().to_owned(),
                owner_text: owner.text.clone(),
                caret_offset: caret.offset,
                component_range: component.range,
                category: component.category,
                projection_generation: projection.generation(),
                mutation_token: self.session.mutation_token(),
            },
            matches,
            return_captures,
        })
    }

    fn current_smart_type_popup(&mut self, ctx: &egui::Context) -> Option<SmartTypePopupModel> {
        if !self.smart_type_popup_safe(ctx) {
            self.smart_type_popup_state.reset();
            self.dismiss_smart_type_popup();
            return None;
        }
        let Some(model) = self.smart_type_popup_model(ctx) else {
            self.smart_type_popup_state.reset();
            self.dismiss_smart_type_popup();
            return None;
        };
        if model.matches.is_empty() {
            self.smart_type_popup_state.active = None;
            self.smart_type_popup_state.dismissed = None;
            self.dismiss_smart_type_popup();
            return None;
        }
        if self.smart_type_popup_state.dismissed.as_ref() == Some(&model.context) {
            self.smart_type_popup_state.active = None;
            self.dismiss_smart_type_popup();
            return None;
        }
        if self.smart_type_popup_state.active.as_ref() != Some(&model.context) {
            self.smart_type_popup_state.active = Some(model.context.clone());
            self.smart_type_popup_state.highlighted = 0;
            self.smart_type_popup_state.dismissed = None;
        }
        self.bind_smart_type_popup_to_current_document();
        Some(model)
    }

    fn dismiss_current_smart_type_context(&mut self) {
        if let Some(active) = self.smart_type_popup_state.active.take() {
            self.smart_type_popup_state.dismissed = Some(active);
        }
        self.dismiss_smart_type_popup();
    }

    pub(super) fn dismiss_smart_type_popup_anchor_missing(&mut self) {
        self.dismiss_current_smart_type_context();
    }

    pub(super) fn reset_smart_type_popup_context(&mut self) {
        self.smart_type_popup_state.reset();
        self.dismiss_smart_type_popup();
    }

    /// Popup key ownership runs only after the existing host/modal/IME gates.
    /// Returning true consumes the key; ordinary Return remains untouched when
    /// the sole row is already an exact match.
    pub(super) fn handle_smart_type_popup_key(
        &mut self,
        key: egui::Key,
        ctx: &egui::Context,
    ) -> bool {
        let Some(model) = self.current_smart_type_popup(ctx) else {
            return false;
        };
        match key {
            egui::Key::ArrowDown => {
                self.smart_type_popup_state.highlighted = self
                    .smart_type_popup_state
                    .highlighted
                    .saturating_add(1)
                    .min(model.matches.len().saturating_sub(1));
                ctx.request_repaint();
                true
            }
            egui::Key::ArrowUp => {
                self.smart_type_popup_state.highlighted =
                    self.smart_type_popup_state.highlighted.saturating_sub(1);
                ctx.request_repaint();
                true
            }
            egui::Key::Escape => {
                self.dismiss_current_smart_type_context();
                ctx.request_repaint();
                true
            }
            egui::Key::Enter if model.return_captures => {
                let index = self
                    .smart_type_popup_state
                    .highlighted
                    .min(model.matches.len().saturating_sub(1));
                if let Some(item) = model.matches.get(index) {
                    self.dispatch_smart_type_popup_acceptance(
                        &model,
                        item,
                        CommandOrigin::Keyboard,
                        ctx,
                    );
                }
                true
            }
            _ => false,
        }
    }

    /// Paints the list-only popup in a topmost transient layer and returns its
    /// hit rectangle so Body pointer selection can yield to it.
    pub(super) fn paint_smart_type_popup(
        &mut self,
        ctx: &egui::Context,
        caret_rect: Rect,
        editor_bounds: Rect,
    ) -> Option<Rect> {
        let model = self.current_smart_type_popup(ctx)?;
        let bounds = editor_bounds.intersect(ctx.content_rect());
        if !bounds.is_positive() || !bounds.intersects(caret_rect) {
            self.dismiss_current_smart_type_context();
            return None;
        }
        let popup_width = POPUP_WIDTH.min(bounds.width());
        let maximum_scroll_height = (MAX_POPUP_HEIGHT - POPUP_VERTICAL_FRAME_PADDING)
            .min((bounds.height() - POPUP_VERTICAL_FRAME_PADDING).max(0.0));
        if popup_width <= POPUP_VERTICAL_FRAME_PADDING || maximum_scroll_height <= 0.0 {
            self.dismiss_current_smart_type_context();
            return None;
        }
        let content_height = (model.matches.len() as f32 * ROW_HEIGHT).min(maximum_scroll_height);
        let popup_height = (content_height + POPUP_VERTICAL_FRAME_PADDING).min(bounds.height());
        let below = caret_rect.bottom() + POPUP_GAP;
        let above = caret_rect.top() - popup_height - POPUP_GAP;
        let y = if below + popup_height <= bounds.bottom() {
            below
        } else if above >= bounds.top() {
            above
        } else {
            below.min(bounds.bottom() - popup_height).max(bounds.top())
        };
        let x = caret_rect.left().clamp(bounds.left(), (bounds.right() - popup_width).max(bounds.left()));
        let position = Pos2::new(x, y);
        let mut clicked_index = None;
        let model_for_paint = model.clone();
        let output = egui::Area::new(egui::Id::new("body-smart-type-popup"))
            .order(egui::Order::Tooltip)
            .fixed_pos(position)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_min_width(popup_width);
                ui.set_max_width(popup_width);
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let inner_width = (popup_width - POPUP_VERTICAL_FRAME_PADDING).max(1.0);
                    ui.set_min_width(inner_width);
                    ui.set_max_width(inner_width);
                    egui::ScrollArea::vertical()
                        .id_salt("body-smart-type-popup-list")
                        .max_height(maximum_scroll_height)
                        .auto_shrink([false, false])
                        .show_rows(ui, ROW_HEIGHT, model_for_paint.matches.len(), |ui, rows| {
                            for index in rows {
                                let row_width = ui.available_width();
                                let (row_rect, response) = ui.allocate_exact_size(
                                    Vec2::new(row_width, ROW_HEIGHT),
                                    Sense::click(),
                                );
                                if response.hovered() {
                                    self.smart_type_popup_state.highlighted = index;
                                }
                                let selected = self.smart_type_popup_state.highlighted == index;
                                let fill = if selected {
                                    ui.visuals().selection.bg_fill
                                } else if response.hovered() {
                                    ui.visuals().widgets.hovered.bg_fill
                                } else {
                                    Color32::TRANSPARENT
                                };
                                if fill != Color32::TRANSPARENT {
                                    ui.painter().rect_filled(row_rect, 2.0, fill);
                                }
                                let text_color = if selected {
                                    ui.visuals().selection.stroke.color
                                } else {
                                    ui.visuals().text_color()
                                };
                                ui.painter().text(
                                    row_rect.left_center() + Vec2::new(8.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    &model_for_paint.matches[index],
                                    FontId::proportional(13.0),
                                    text_color,
                                );
                                if response.clicked() && !response.double_clicked() {
                                    clicked_index = Some(index);
                                }
                                if selected {
                                    ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
                                }
                            }
                        });
                });
            });
        self.smart_type_popup_state.hit_rect = Some(output.response.rect);
        if let Some(index) = clicked_index {
            if let Some(item) = model.matches.get(index) {
                self.dispatch_smart_type_popup_acceptance(
                    &model,
                    item,
                    CommandOrigin::Pointer,
                    ctx,
                );
            }
        }
        Some(output.response.rect)
    }

    pub(crate) fn smart_type_popup_pointer_rect(&self) -> Option<Rect> {
        self.smart_type_popup_state.hit_rect
    }

    fn dispatch_smart_type_popup_acceptance(
        &mut self,
        rendered_model: &SmartTypePopupModel,
        selected_item: &str,
        origin: CommandOrigin,
        ctx: &egui::Context,
    ) {
        // Re-derive and document-check at the last possible point before the
        // desktop adapter dispatch. The Session still performs semantic checks.
        let Some(current) = self.current_smart_type_popup(ctx) else {
            return;
        };
        let identity_matches = self
            .smart_type_popup_document_identity
            .as_ref()
            .is_some_and(|identity| Arc::ptr_eq(identity, self.session.project().layout_identity()));
        if current.context != rendered_model.context
            || !current.matches.iter().any(|item| item == selected_item)
            || !identity_matches
        {
            self.dismiss_current_smart_type_context();
            ctx.request_repaint();
            return;
        }
        let Ok(caret_offset) = u32::try_from(current.context.caret_offset) else {
            self.dismiss_current_smart_type_context();
            return;
        };
        let Ok(component_start) = u32::try_from(current.context.component_range.start) else {
            self.dismiss_current_smart_type_context();
            return;
        };
        let Ok(component_end) = u32::try_from(current.context.component_range.end) else {
            self.dismiss_current_smart_type_context();
            return;
        };
        let Ok(request) = SmartTypeAcceptanceValue::new(
            current.context.mutation_token,
            current.context.projection_generation,
            SmartTypeOwnerIdValue::from_core(current.context.owner_id.clone()),
            current.context.owner_text.clone(),
            caret_offset,
            component_start,
            component_end,
            SmartTypeCategoryValue::from_core(current.context.category),
            selected_item.to_owned(),
        ) else {
            self.dismiss_current_smart_type_context();
            return;
        };
        self.dispatch_command(
            CommandInvocation::new(Command::EditorSmartTypeAccept { request }, origin),
            ctx,
        );
        let dismissed_context = self
            .smart_type_popup_model(ctx)
            .map(|model| model.context)
            .or(Some(current.context));
        self.smart_type_popup_state.active = None;
        self.smart_type_popup_state.dismissed = dismissed_context;
        self.dismiss_smart_type_popup();
        ctx.request_repaint();
    }
}

fn completion_component(
    text: &str,
    caret: usize,
    settings: &scriptcraft_model::SmartTypeSettings,
    character_cue: bool,
    scene_heading: bool,
    transition: bool,
) -> Option<CompletionComponent> {
    if character_cue {
        let extensions = settings
            .list(SmartTypeCategory::Extensions)
            .entries();
        if let Some(open) = text.get(..caret)?.rfind('(') {
            let closes_before_caret = text[..caret].rfind(')').is_some_and(|close| close > open);
            if !closes_before_caret
                && !text[open + 1..caret]
                    .chars()
                    .any(|character| matches!(character, '(' | ')'))
                && (text.get(caret..).is_some_and(|suffix| suffix.is_empty() || suffix.starts_with(')')))
                && parse_cue_identity(text[..open].trim_end(), extensions)
                    .ok()
                    .flatten()
                    .is_some()
            {
                return Some(CompletionComponent {
                    category: SmartTypeCategory::Extensions,
                    range: open + 1..caret,
                });
            }
        }
        if !has_unclosed_opening_parenthesis(&text[..caret]) {
            if let Some(identity) = parse_cue_identity(text, extensions).ok().flatten() {
                if caret == identity.authored_name.end {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::Characters,
                        range: identity.authored_name,
                    });
                }
            } else if text.trim().is_empty() && caret == text.len() {
                return Some(CompletionComponent {
                    category: SmartTypeCategory::Characters,
                    range: leading_trim_offset(text)..caret,
                });
            }
        }
    }

    if scene_heading {
        let parsed = parse_scene_heading(text, settings).ok()?;
        if let SceneHeadingParse::Components(components) = &parsed {
            if let Some(intro) = &components.intro {
                if !settings.scene_intro_separator().is_empty()
                    && caret == intro.end
                    && (text[caret..].is_empty()
                        || text[caret..].starts_with(settings.scene_intro_separator()))
                {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::SceneIntros,
                        range: intro.clone(),
                    });
                }
            }
            if let Some(time) = &components.time {
                if !settings.time_separator().is_empty() && caret == time.end {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::Times,
                        range: time.clone(),
                    });
                }
            }
            if caret == components.location.end {
                return Some(CompletionComponent {
                    category: SmartTypeCategory::Locations,
                    range: components.location.clone(),
                });
            }
        }

        let time_separator = settings.time_separator();
        if !time_separator.is_empty()
            && text.get(..caret)?.rfind(time_separator).is_some()
            && text[caret..].trim().is_empty()
        {
            let separator_start = text[..caret].rfind(time_separator)?;
            match parse_scene_heading(&text[..separator_start], settings).ok()? {
                SceneHeadingParse::Components(_) | SceneHeadingParse::UnknownLocation(_) => {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::Times,
                        range: separator_start + time_separator.len()..caret,
                    });
                }
                SceneHeadingParse::Ambiguous | SceneHeadingParse::DisabledSeparators => {}
            }
        }

        if matches!(&parsed, SceneHeadingParse::UnknownLocation(_)) {
            if let Some(start) = empty_location_after_intro(text, caret, settings) {
                return Some(CompletionComponent {
                    category: SmartTypeCategory::Locations,
                    range: start..caret,
                });
            }
            let prefix_range = leading_trim_offset(text)..caret;
            if !settings.scene_intro_separator().is_empty()
                && (caret == text.len()
                || text[caret..].starts_with(settings.scene_intro_separator())
                )
            {
                let prefix = text.get(prefix_range.clone())?;
                if settings
                    .list(SmartTypeCategory::SceneIntros)
                    .entries()
                    .iter()
                    .any(|entry| entry.to_lowercase().starts_with(&prefix.to_lowercase()))
                {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::SceneIntros,
                        range: prefix_range,
                    });
                }
            }
            if let SceneHeadingParse::UnknownLocation(location) = &parsed {
                if caret == location.end {
                    return Some(CompletionComponent {
                        category: SmartTypeCategory::Locations,
                        range: location.clone(),
                    });
                }
            }
        }
    }

    if transition && caret >= leading_trim_offset(text) && text[caret..].trim().is_empty() {
        return Some(CompletionComponent {
            category: SmartTypeCategory::Transitions,
            range: leading_trim_offset(text)..caret,
        });
    }
    None
}

fn empty_location_after_intro(
    text: &str,
    caret: usize,
    settings: &scriptcraft_model::SmartTypeSettings,
) -> Option<usize> {
    if caret != text.len() || caret == 0 {
        return None;
    }
    let mut probe = text.to_owned();
    probe.push('x');
    match parse_scene_heading(&probe, settings).ok()? {
        SceneHeadingParse::Components(components)
            if components.location.start == caret && components.location.end == caret + 1 =>
        {
            Some(caret)
        }
        _ => None,
    }
}

fn suggestion_component(category: SmartTypeCategory, suggestion: &str) -> &str {
    if category == SmartTypeCategory::Extensions {
        parenthetical_inner(suggestion)
    } else {
        suggestion
    }
}

fn parenthetical_inner(value: &str) -> &str {
    value
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(value)
}

fn leading_trim_offset(text: &str) -> usize {
    text.len().saturating_sub(text.trim_start().len())
}

fn has_unclosed_opening_parenthesis(text: &str) -> bool {
    match (text.rfind('('), text.rfind(')')) {
        (Some(open), Some(close)) => open > close,
        (Some(_), None) => true,
        _ => false,
    }
}

pub(super) fn popup_pointer_owns(rect: Option<Rect>, point: Option<Pos2>) -> bool {
    rect.zip(point).is_some_and(|(rect, point)| rect.contains(point))
}

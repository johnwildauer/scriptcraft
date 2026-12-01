//! Transient Body SmartType completion context, keyboard routing, and popup paint.

use super::ScriptCraftApp;
use crate::app::RootDocumentView;
use crate::commands::CommandInvocation;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use scriptcraft_commands::{
    Command, CommandOrigin, CommandOutcome, EditorSurface, SmartTypeAcceptanceValue,
    SmartTypeCategoryValue, SmartTypeOwnerIdValue,
};
use scriptcraft_model::{
    smart_type_completion_component, SmartTypeCategory, SmartTypeIdentity, StableId,
};
use std::ops::Range;
use std::sync::Arc;

const POPUP_WIDTH: f32 = 280.0;
const ROW_HEIGHT: f32 = 20.0;
const MAX_POPUP_HEIGHT: f32 = 240.0;
const POPUP_GAP: f32 = 4.0;
const POPUP_VERTICAL_FRAME_PADDING: f32 = 8.0;
const POPUP_HORIZONTAL_FRAME_PADDING: f32 = 16.0;

#[derive(Debug, Clone)]
pub(crate) struct SmartTypePopupOwnership {
    document_identity: Arc<()>,
    focus_tenure: Arc<()>,
    owner_id: StableId,
    owner_type: String,
    category: SmartTypeCategory,
    component_start: usize,
    component_occurrence: usize,
}

impl PartialEq for SmartTypePopupOwnership {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.document_identity, &other.document_identity)
            && Arc::ptr_eq(&self.focus_tenure, &other.focus_tenure)
            && self.owner_id == other.owner_id
            && self.owner_type == other.owner_type
            && self.category == other.category
            && self.component_start == other.component_start
            && self.component_occurrence == other.component_occurrence
    }
}

impl Eq for SmartTypePopupOwnership {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SmartTypePopupRequestReason {
    AutomaticCommittedInput,
    ExplicitTab,
}

#[derive(Debug)]
pub(crate) struct SmartTypePopupRequest {
    reason: SmartTypePopupRequestReason,
    ownership: SmartTypePopupOwnership,
    context: SmartTypePopupContext,
}

#[derive(Debug, Clone)]
struct SmartTypePopupContext {
    ownership: SmartTypePopupOwnership,
    document_identity: Arc<()>,
    owner_index: usize,
    owner_id: StableId,
    owner_type: String,
    owner_text: String,
    caret_offset: usize,
    component_range: Range<usize>,
    category: SmartTypeCategory,
    projection_generation: u64,
    work_generation: u64,
    mutation_token: u64,
}

impl PartialEq for SmartTypePopupContext {
    fn eq(&self, other: &Self) -> bool {
        self.ownership == other.ownership
            && Arc::ptr_eq(&self.document_identity, &other.document_identity)
            && self.owner_index == other.owner_index
            && self.owner_id == other.owner_id
            && self.owner_type == other.owner_type
            && self.owner_text == other.owner_text
            && self.caret_offset == other.caret_offset
            && self.component_range == other.component_range
            && self.category == other.category
            && self.projection_generation == other.projection_generation
            && self.work_generation == other.work_generation
            && self.mutation_token == other.mutation_token
    }
}

impl Eq for SmartTypePopupContext {}

#[derive(Debug, Clone)]
struct SmartTypePopupModel {
    context: SmartTypePopupContext,
    matches: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct SmartTypePopupState {
    ownership: Option<SmartTypePopupOwnership>,
    activated: bool,
    reason: Option<SmartTypePopupRequestReason>,
    edit_serial: u64,
    dismissed: Option<(SmartTypePopupOwnership, u64)>,
    highlighted_category: Option<SmartTypeCategory>,
    highlighted_identity: Option<SmartTypeIdentity>,
    reveal_identity: Option<SmartTypeIdentity>,
    presented: Option<SmartTypePopupModel>,
    pending_submission: Option<PendingSmartTypePopupSubmission>,
    hit_rect: Option<Rect>,
    focus_tenure: Arc<()>,
    focus_owned: bool,
    focus_loss_frame: Option<u64>,
    consumed_frame_rect: Option<(u64, Rect)>,
    press_owner: Option<Arc<()>>,
    enter_press_owned: bool,
}

impl Default for SmartTypePopupState {
    fn default() -> Self {
        Self {
            ownership: None,
            activated: false,
            reason: None,
            edit_serial: 0,
            dismissed: None,
            highlighted_category: None,
            highlighted_identity: None,
            reveal_identity: None,
            presented: None,
            pending_submission: None,
            hit_rect: None,
            focus_tenure: Arc::new(()),
            focus_owned: false,
            focus_loss_frame: None,
            consumed_frame_rect: None,
            press_owner: None,
            enter_press_owned: false,
        }
    }
}

#[derive(Debug)]
struct PendingSmartTypePopupSubmission {
    value: SmartTypeAcceptanceValue,
    context: SmartTypePopupContext,
    identity: SmartTypeIdentity,
    frame: u64,
}

#[derive(Debug)]
enum PopupEditOperation {
    Insert {
        payload: String,
        replaced_range: Range<usize>,
    },
    Delete {
        before_component: String,
    },
    UndoRedo,
}

/// Opaque bounded pre-edit evidence; never contains a Project or Body snapshot.
#[derive(Debug)]
pub(crate) struct SmartTypePopupEdit {
    document_identity: Arc<()>,
    focus_tenure: Arc<()>,
    owner_id: StableId,
    owner_type: String,
    ownership: Option<SmartTypePopupOwnership>,
    owner_index: usize,
    owner_text: String,
    component_range: Option<Range<usize>>,
    before_component: Option<String>,
    popup_hit_rect: Option<Rect>,
    captured_frame: u64,
    operation: PopupEditOperation,
}

impl SmartTypePopupState {
    pub(crate) fn reset(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn clear_hit_rect(&mut self) {
        self.hit_rect = None;
    }

    fn clear_presentation(&mut self) {
        self.presented = None;
        self.hit_rect = None;
        self.pending_submission = None;
    }
}

impl ScriptCraftApp {
    fn smart_type_popup_surface_safe(&self, ctx: &egui::Context) -> bool {
        self.root_document_view == RootDocumentView::Script
            && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
            && self.view.surface_focused
            && !self.title_view_state_swapped
            && !self.title_view.view.surface_focused
            && !self.script_note_workspace.focused
            && !self.beat_text.focused
            && !self.smart_type_lists_open
            && self.spelling_window.is_none()
            && !self.dialogue_continuation_window_open
            && !self.element_windows.owns_input()
            && !self.replacement_open_pending()
            && !self.native_output_modal_active
            && !(self.menu_policy.in_window_shortcuts_owned()
                && crate::chrome::menu::in_window_menu_popup_open(ctx))
            && !self.body_auto_scroll_blocked(ctx)
    }

    fn smart_type_popup_safe(&self, ctx: &egui::Context) -> bool {
        self.smart_type_popup_surface_safe(ctx)
            && !self.view.ime_active
            && self.view.ime_preedit.is_empty()
    }

    fn explicit_smart_type_tab_preflight(
        &self,
        ctx: &egui::Context,
    ) -> Option<scriptcraft_session::editing::SmartTypeTabPreparation> {
        let frame_is_safe = ctx.input(|input| {
            input.modifiers == egui::Modifiers::NONE
                && !input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::Ime(_)))
        });
        if !frame_is_safe || !self.smart_type_popup_safe(ctx) {
            return None;
        }
        self.session.smart_type_tab_preparation()
    }

    /// Handles one eligible explicit Tab request; false leaves the existing A1
    /// command as the sole fallback owner.
    pub(crate) fn handle_explicit_smart_type_tab(&mut self, ctx: &egui::Context) -> bool {
        let Some(preparation) = self.explicit_smart_type_tab_preflight(ctx) else {
            return false;
        };
        let category = preparation.category();
        let changes_text = preparation.changes_text();
        if let Err(error) = self.session.prepare_smart_type_tab(preparation) {
            self.reset_smart_type_popup_context();
            self.mutate(Err(error), super::RevealIntent::Conditional);
            return true;
        }
        if changes_text {
            self.mutate(Ok(()), super::RevealIntent::Conditional);
        }
        self.reconcile_smart_type_popup_ownership(ctx);
        let opened = self
            .capture_explicit_smart_type_popup_request(category, ctx)
            .is_some_and(|request| self.consume_smart_type_popup_request(request, ctx));
        if !opened {
            self.reset_smart_type_popup_context();
        }
        ctx.request_repaint();
        true
    }

    /// Read-only guidance projection using the same Session plan as the key path.
    pub(crate) fn explicit_smart_type_tab_hint(
        &self,
        ctx: &egui::Context,
    ) -> Option<SmartTypeCategory> {
        self.explicit_smart_type_tab_preflight(ctx)
            .map(|plan| plan.category())
    }

    fn smart_type_popup_context(
        &self,
        ctx: &egui::Context,
    ) -> Option<(SmartTypePopupOwnership, SmartTypePopupContext, String)> {
        let policy = self.session.smart_type_runtime_policy();
        if !policy.enabled || !self.smart_type_popup_surface_safe(ctx) {
            return None;
        }
        let selection = self.session.selection();
        if selection.anchor != selection.focus {
            return None;
        }
        let caret = selection.focus;
        let project = self.session.project();
        let owner = project.elements.get(caret.element)?;
        if owner
            .text
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
            || !owner.text.is_char_boundary(caret.offset)
        {
            return None;
        }
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        if (capabilities.character_cue && !policy.character_matching)
            || (capabilities.scene_boundary && !policy.scene_matching)
            || (capabilities.transition && !policy.transition_matching)
        {
            return None;
        }
        let projection = self.session.current_smart_type_projection();
        if !projection.belongs_to(project) {
            return None;
        }
        let component = smart_type_completion_component(
            &owner.text,
            caret.offset,
            project.smart_type(),
            capabilities,
        )
        .ok()??;
        if !policy.allows_matching(component.category) {
            return None;
        }
        let prefix = owner.text.get(component.range.clone())?.to_owned();
        let work_generation = self.session.smart_type_projection_work_summary().generation;
        let occurrence = if component.category == SmartTypeCategory::Extensions {
            component.range.start.saturating_sub(1)
        } else {
            component.range.start
        };
        let ownership = SmartTypePopupOwnership {
            document_identity: Arc::clone(project.layout_identity()),
            focus_tenure: Arc::clone(&self.smart_type_popup_state.focus_tenure),
            owner_id: owner.id.clone(),
            owner_type: owner.element_type.as_str().to_owned(),
            category: component.category,
            component_start: component.range.start,
            component_occurrence: occurrence,
        };
        let context = SmartTypePopupContext {
            ownership: ownership.clone(),
            document_identity: Arc::clone(project.layout_identity()),
            owner_index: caret.element,
            owner_id: owner.id.clone(),
            owner_type: owner.element_type.as_str().to_owned(),
            owner_text: owner.text.clone(),
            caret_offset: caret.offset,
            component_range: component.range,
            category: component.category,
            projection_generation: projection.generation(),
            work_generation,
            mutation_token: self.session.mutation_token(),
        };
        Some((ownership, context, prefix))
    }

    fn popup_model_for_context(
        &self,
        context: SmartTypePopupContext,
        prefix: &str,
    ) -> Option<SmartTypePopupModel> {
        if context.projection_generation != context.work_generation
            || self
                .session
                .smart_type_has_exact_component_match(context.category, prefix)
        {
            return None;
        }
        let matches = self.session.smart_type_suggestions(
            context.category,
            prefix,
            Some(context.owner_id.as_str()),
        );
        if matches.is_empty() {
            return None;
        }
        Some(SmartTypePopupModel { context, matches })
    }

    fn smart_type_popup_model(&self, ctx: &egui::Context) -> Option<SmartTypePopupModel> {
        if !self.smart_type_popup_safe(ctx) {
            return None;
        }
        let (ownership, context, prefix) = self.smart_type_popup_context(ctx)?;
        if !self.smart_type_popup_state.activated
            || self.smart_type_popup_state.reason.is_none()
            || self.smart_type_popup_state.ownership.as_ref() != Some(&ownership)
            || self
                .smart_type_popup_state
                .dismissed
                .as_ref()
                .is_some_and(|(owner, serial)| {
                    owner == &ownership && *serial == self.smart_type_popup_state.edit_serial
                })
        {
            return None;
        }
        self.popup_model_for_context(context, &prefix)
    }

    pub(crate) fn reconcile_smart_type_popup_ownership(&mut self, ctx: &egui::Context) {
        let frame = ctx.cumulative_frame_nr();
        if self
            .smart_type_popup_state
            .consumed_frame_rect
            .is_some_and(|(stamp, _)| stamp != frame)
        {
            self.smart_type_popup_state.consumed_frame_rect = None;
        }
        if self
            .smart_type_popup_state
            .pending_submission
            .as_ref()
            .is_some_and(|pending| pending.frame != frame)
        {
            self.smart_type_popup_state.pending_submission = None;
            self.dismiss_smart_type_popup();
        }
        let (primary_down, release_seen) = ctx.input(|input| {
            (
                input.pointer.primary_down(),
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            ..
                        }
                    )
                }),
            )
        });
        if !primary_down && !release_seen {
            self.smart_type_popup_state.press_owner = None;
        }
        if ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: false,
                        ..
                    }
                )
            })
        }) {
            self.smart_type_popup_state.enter_press_owned = false;
        }
        let native_loss = ctx.input(|input| {
            input.viewport().focused == Some(false)
                || input
                    .events
                    .iter()
                    .any(|event| matches!(event, egui::Event::WindowFocused(false)))
        });
        if native_loss {
            if self.smart_type_popup_state.focus_loss_frame != Some(frame) {
                self.smart_type_popup_state.focus_loss_frame = Some(frame);
                self.smart_type_popup_state.focus_tenure = Arc::new(());
                self.smart_type_popup_state.focus_owned = false;
                self.smart_type_popup_state.reset();
                self.smart_type_popup_state.focus_loss_frame = Some(frame);
                self.dismiss_smart_type_popup();
            }
            return;
        }
        if !self.session.smart_type_runtime_policy().enabled
            || !self.smart_type_popup_surface_safe(ctx)
        {
            if self.smart_type_popup_state.focus_owned {
                self.smart_type_popup_state.focus_tenure = Arc::new(());
            }
            self.smart_type_popup_state.reset();
            self.dismiss_smart_type_popup();
            return;
        }
        self.smart_type_popup_state.focus_owned = true;
        let Some((ownership, _, _)) = self.smart_type_popup_context(ctx) else {
            self.smart_type_popup_state.ownership = None;
            self.smart_type_popup_state.activated = false;
            self.smart_type_popup_state.reason = None;
            self.smart_type_popup_state.dismissed = None;
            self.smart_type_popup_state.highlighted_identity = None;
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
            return;
        };
        if self.smart_type_popup_state.ownership.as_ref() != Some(&ownership) {
            self.smart_type_popup_state.ownership = Some(ownership);
            self.smart_type_popup_state.activated = false;
            self.smart_type_popup_state.reason = None;
            self.smart_type_popup_state.edit_serial = 0;
            self.smart_type_popup_state.dismissed = None;
            self.smart_type_popup_state.highlighted_identity = None;
            self.smart_type_popup_state.highlighted_category = None;
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
        }
        if self.view.ime_active || !self.view.ime_preedit.is_empty() {
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
        }
    }

    pub(crate) fn begin_smart_type_popup_edit(
        &mut self,
        command: &Command,
        ctx: &egui::Context,
    ) -> Option<SmartTypePopupEdit> {
        self.reconcile_smart_type_popup_ownership(ctx);
        if !self.session.smart_type_runtime_policy().enabled || !self.smart_type_popup_safe(ctx) {
            return None;
        }
        let project = self.session.project();
        let selection = self.session.selection();
        let (index, start, end) = if selection.anchor.element == selection.focus.element {
            (
                selection.focus.element,
                selection.anchor.offset.min(selection.focus.offset),
                selection.anchor.offset.max(selection.focus.offset),
            )
        } else {
            return None;
        };
        let owner = project.elements.get(index)?;
        if owner.text.len() > scriptcraft_model::MAX_TEXT_BYTES
            || owner
                .text
                .chars()
                .any(|character| matches!(character, '\n' | '\r'))
            || !owner.text.is_char_boundary(start)
            || !owner.text.is_char_boundary(end)
        {
            return None;
        }
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        let policy = self.session.smart_type_runtime_policy();
        if (capabilities.character_cue && !policy.character_matching)
            || (capabilities.scene_boundary && !policy.scene_matching)
            || (capabilities.transition && !policy.transition_matching)
        {
            return None;
        }
        let caret = end;
        let component =
            smart_type_completion_component(&owner.text, caret, project.smart_type(), capabilities)
                .ok()
                .flatten();
        if let Some(component) = &component {
            if start < component.range.start
                || end > component.range.end
                || !self
                    .session
                    .smart_type_runtime_policy()
                    .allows_matching(component.category)
            {
                return None;
            }
        } else if start != end {
            return None;
        }
        let operation = match command {
            Command::EditorTextInsert {
                text,
                surface: EditorSurface::Body,
            }
            | Command::EditorTextPaste {
                text,
                surface: EditorSurface::Body,
            } if !text.is_empty()
                && text.len() <= scriptcraft_model::MAX_SMARTTYPE_ENTRY_BYTES
                && !text
                    .chars()
                    .any(|character| matches!(character, '\n' | '\r')) =>
            {
                PopupEditOperation::Insert {
                    payload: text.clone(),
                    replaced_range: start..end,
                }
            }
            Command::EditorDeleteBackward | Command::EditDelete
                if start == end
                    && selection.anchor == selection.focus
                    && component
                        .as_ref()
                        .is_some_and(|component| component.range.end == end) =>
            {
                PopupEditOperation::Delete {
                    before_component: owner
                        .text
                        .get(component.as_ref()?.range.clone())?
                        .to_owned(),
                }
            }
            _ => return None,
        };
        let ownership = component.as_ref().map(|component| {
            let occurrence = if component.category == SmartTypeCategory::Extensions {
                component.range.start.saturating_sub(1)
            } else {
                component.range.start
            };
            SmartTypePopupOwnership {
                document_identity: Arc::clone(project.layout_identity()),
                focus_tenure: Arc::clone(&self.smart_type_popup_state.focus_tenure),
                owner_id: owner.id.clone(),
                owner_type: owner.element_type.as_str().to_owned(),
                category: component.category,
                component_start: component.range.start,
                component_occurrence: occurrence,
            }
        });
        Some(SmartTypePopupEdit {
            document_identity: Arc::clone(project.layout_identity()),
            focus_tenure: Arc::clone(&self.smart_type_popup_state.focus_tenure),
            owner_id: owner.id.clone(),
            owner_type: owner.element_type.as_str().to_owned(),
            ownership,
            owner_index: index,
            owner_text: owner.text.clone(),
            before_component: component
                .as_ref()
                .and_then(|component| owner.text.get(component.range.clone()))
                .map(str::to_owned),
            component_range: component.map(|component| component.range),
            popup_hit_rect: self.smart_type_popup_state.hit_rect,
            captured_frame: ctx.cumulative_frame_nr(),
            operation,
        })
    }

    pub(crate) fn finish_smart_type_popup_edit(
        &mut self,
        edit: Option<SmartTypePopupEdit>,
        command: &Command,
        outcome: &CommandOutcome,
        ctx: &egui::Context,
    ) {
        if matches!(command, Command::EditUndo | Command::EditRedo) {
            if matches!(outcome, CommandOutcome::Changed | CommandOutcome::NoOp) {
                self.reset_smart_type_popup_context();
            }
            return;
        }
        if matches!(outcome, CommandOutcome::Changed) {
            if let Some(edit) = edit.as_ref() {
                if edit.captured_frame == ctx.cumulative_frame_nr() {
                    if let Some(rect) = edit.popup_hit_rect {
                        self.smart_type_popup_state.consumed_frame_rect =
                            Some((edit.captured_frame, rect));
                    }
                }
            }
        }
        self.reconcile_smart_type_popup_ownership(ctx);
        if !matches!(outcome, CommandOutcome::Changed) {
            return;
        }
        let Some(edit) = edit else {
            return;
        };
        if !Arc::ptr_eq(
            &edit.document_identity,
            self.session.project().layout_identity(),
        ) || !Arc::ptr_eq(
            &edit.focus_tenure,
            &self.smart_type_popup_state.focus_tenure,
        ) {
            return;
        }
        let Some(owner) = self.session.project().elements.get(edit.owner_index) else {
            return;
        };
        if owner.id != edit.owner_id
            || owner.element_type.as_str() != edit.owner_type
            || owner.text == edit.owner_text
        {
            return;
        }
        let selection = self.session.selection();
        if selection.anchor != selection.focus || selection.focus.element != edit.owner_index {
            return;
        }
        let Some(semantics) = self
            .session
            .project()
            .element_semantics(&owner.element_type())
        else {
            return;
        };
        let Ok(Some(component)) = smart_type_completion_component(
            &owner.text,
            selection.focus.offset,
            self.session.project().smart_type(),
            semantics.capabilities(),
        ) else {
            return;
        };
        if edit.ownership.as_ref().is_some_and(|ownership| {
            component.category != ownership.category
                || component.range.start != ownership.component_start
        }) || edit
            .component_range
            .as_ref()
            .is_some_and(|range| range.start != component.range.start)
            || component.range.end != selection.focus.offset
        {
            return;
        }
        let Some(after_component) = owner.text.get(component.range.clone()) else {
            return;
        };
        if edit
            .before_component
            .as_deref()
            .is_some_and(|before| before == after_component)
        {
            return;
        }
        let insertion_contributes = match &edit.operation {
            PopupEditOperation::Insert {
                payload,
                replaced_range,
            } => {
                let Some(inserted_end) = replaced_range.start.checked_add(payload.len()) else {
                    return;
                };
                let Some(inserted) = owner.text.get(replaced_range.start..inserted_end) else {
                    return;
                };
                inserted == payload
                    && selection.focus.offset == inserted_end
                    && replaced_range.start < component.range.end
                    && inserted_end > component.range.start
            }
            PopupEditOperation::Delete { before_component } => {
                if before_component != after_component
                    && self.smart_type_popup_state.activated
                    && edit.ownership.as_ref().is_some_and(|ownership| {
                        self.smart_type_popup_state.ownership.as_ref() == Some(ownership)
                    })
                {
                    if let Some(next_serial) =
                        self.smart_type_popup_state.edit_serial.checked_add(1)
                    {
                        self.smart_type_popup_state.edit_serial = next_serial;
                        self.smart_type_popup_state.dismissed = None;
                        self.smart_type_popup_state.clear_presentation();
                        self.dismiss_smart_type_popup();
                        ctx.request_repaint();
                    } else {
                        self.smart_type_popup_state.focus_tenure = Arc::new(());
                        self.reset_smart_type_popup_context();
                    }
                }
                return;
            }
            PopupEditOperation::UndoRedo => false,
        };
        if !insertion_contributes {
            return;
        }
        self.reconcile_smart_type_popup_ownership(ctx);
        let Some((ownership, context, _)) = self.smart_type_popup_context(ctx) else {
            return;
        };
        if edit
            .ownership
            .as_ref()
            .is_some_and(|before| ownership != *before)
        {
            return;
        }
        if self.smart_type_popup_state.activated {
            let Some(next_serial) = self.smart_type_popup_state.edit_serial.checked_add(1) else {
                self.smart_type_popup_state.focus_tenure = Arc::new(());
                self.reset_smart_type_popup_context();
                return;
            };
            self.smart_type_popup_state.edit_serial = next_serial;
        }
        let request = SmartTypePopupRequest {
            reason: SmartTypePopupRequestReason::AutomaticCommittedInput,
            ownership,
            context,
        };
        let _ = self.consume_smart_type_popup_request(request, ctx);
    }

    pub(crate) fn capture_explicit_smart_type_popup_request(
        &mut self,
        category: SmartTypeCategory,
        ctx: &egui::Context,
    ) -> Option<SmartTypePopupRequest> {
        self.reconcile_smart_type_popup_ownership(ctx);
        if !matches!(
            category,
            SmartTypeCategory::Times | SmartTypeCategory::Extensions
        ) || !self.smart_type_popup_safe(ctx)
            || (category == SmartTypeCategory::Extensions
                && !self
                    .session
                    .smart_type_runtime_policy()
                    .character_extension_tab)
        {
            return None;
        }
        let (ownership, context, prefix) = self.smart_type_popup_context(ctx)?;
        if context.category != category
            || context.projection_generation != context.work_generation
            || self
                .session
                .smart_type_has_exact_component_match(category, &prefix)
        {
            return None;
        }
        if self
            .session
            .smart_type_suggestions(category, &prefix, Some(context.owner_id.as_str()))
            .is_empty()
        {
            return None;
        }
        Some(SmartTypePopupRequest {
            reason: SmartTypePopupRequestReason::ExplicitTab,
            ownership,
            context,
        })
    }

    pub(crate) fn consume_smart_type_popup_request(
        &mut self,
        request: SmartTypePopupRequest,
        ctx: &egui::Context,
    ) -> bool {
        self.reconcile_smart_type_popup_ownership(ctx);
        let Some((ownership, context, prefix)) = self.smart_type_popup_context(ctx) else {
            return false;
        };
        if ownership != request.ownership
            || context.document_identity.as_ref() != request.context.document_identity.as_ref()
            || context.owner_index != request.context.owner_index
            || context.owner_id != request.context.owner_id
            || context.owner_type != request.context.owner_type
            || context.owner_text != request.context.owner_text
            || context.caret_offset != request.context.caret_offset
            || context.component_range != request.context.component_range
            || context.category != request.context.category
            || context.mutation_token != request.context.mutation_token
        {
            return false;
        }
        if request.reason == SmartTypePopupRequestReason::ExplicitTab
            && (context != request.context
                || context.projection_generation != context.work_generation
                || (context.category == SmartTypeCategory::Extensions
                    && !self
                        .session
                        .smart_type_runtime_policy()
                        .character_extension_tab)
                || self
                    .session
                    .smart_type_has_exact_component_match(context.category, &prefix)
                || self
                    .session
                    .smart_type_suggestions(
                        context.category,
                        &prefix,
                        Some(context.owner_id.as_str()),
                    )
                    .is_empty())
        {
            return false;
        }
        self.smart_type_popup_state.ownership = Some(ownership);
        self.smart_type_popup_state.activated = true;
        self.smart_type_popup_state.reason = Some(request.reason);
        self.smart_type_popup_state.dismissed = None;
        self.smart_type_popup_state.clear_presentation();
        true
    }

    fn current_smart_type_popup(
        &mut self,
        ctx: &egui::Context,
        publish_presented: bool,
    ) -> Option<SmartTypePopupModel> {
        self.reconcile_smart_type_popup_ownership(ctx);
        let Some(model) = self.smart_type_popup_model(ctx) else {
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
            return None;
        };
        self.reconcile_popup_highlight(&model);
        if publish_presented {
            self.smart_type_popup_state.presented = Some(model.clone());
        }
        self.bind_smart_type_popup_to_current_document();
        Some(model)
    }

    fn reconcile_popup_highlight(&mut self, model: &SmartTypePopupModel) {
        let current = self.smart_type_popup_state.highlighted_identity.clone();
        let retained = current.as_ref().is_some_and(|identity| {
            model
                .matches
                .iter()
                .any(|entry| SmartTypeIdentity::from_entry(entry).ok().as_ref() == Some(identity))
        });
        let old_index = self
            .smart_type_popup_state
            .presented
            .as_ref()
            .and_then(|presented| {
                let identity = current.as_ref()?;
                presented.matches.iter().position(|entry| {
                    SmartTypeIdentity::from_entry(entry).ok().as_ref() == Some(identity)
                })
            });
        let new_index = current.as_ref().and_then(|identity| {
            model.matches.iter().position(|entry| {
                SmartTypeIdentity::from_entry(entry).ok().as_ref() == Some(identity)
            })
        });
        if !retained
            || self.smart_type_popup_state.highlighted_category != Some(model.context.category)
        {
            self.smart_type_popup_state.highlighted_identity = model
                .matches
                .first()
                .and_then(|entry| SmartTypeIdentity::from_entry(entry).ok());
            self.smart_type_popup_state.highlighted_category = Some(model.context.category);
            self.smart_type_popup_state.reveal_identity =
                self.smart_type_popup_state.highlighted_identity.clone();
        } else if old_index.is_some() && old_index != new_index {
            self.smart_type_popup_state.reveal_identity = current;
        }
    }

    fn highlighted_index(&self, model: &SmartTypePopupModel) -> Option<usize> {
        let identity = self.smart_type_popup_state.highlighted_identity.as_ref()?;
        model
            .matches
            .iter()
            .position(|entry| SmartTypeIdentity::from_entry(entry).ok().as_ref() == Some(identity))
    }

    fn dismiss_current_smart_type_context(&mut self) {
        if let Some(ownership) = self.smart_type_popup_state.ownership.clone() {
            self.smart_type_popup_state.dismissed =
                Some((ownership, self.smart_type_popup_state.edit_serial));
        }
        self.smart_type_popup_state.clear_presentation();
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
    /// Returning true consumes the key only while the current popup owns it.
    pub(super) fn handle_smart_type_popup_key(
        &mut self,
        key: egui::Key,
        ctx: &egui::Context,
    ) -> bool {
        if key == egui::Key::Enter {
            let Some(presented) = self.smart_type_popup_state.presented.clone() else {
                return self.smart_type_popup_state.enter_press_owned;
            };
            self.reconcile_smart_type_popup_ownership(ctx);
            if self
                .smart_type_popup_context(ctx)
                .is_some_and(|(_, context, prefix)| {
                    context.projection_generation == context.work_generation
                        && self
                            .session
                            .smart_type_has_exact_component_match(context.category, &prefix)
                })
            {
                self.preserve_popup_geometry_for_current_frame(ctx);
                self.smart_type_popup_state.clear_presentation();
                self.dismiss_smart_type_popup();
                ctx.request_repaint();
                return true;
            }
            self.smart_type_popup_state.enter_press_owned = true;
            let live = self.smart_type_popup_model(ctx);
            if live.as_ref().is_none_or(|model| {
                model.context != presented.context || model.matches != presented.matches
            }) {
                self.preserve_popup_geometry_for_current_frame(ctx);
                self.smart_type_popup_state.clear_presentation();
                self.dismiss_smart_type_popup();
                ctx.request_repaint();
                return true;
            }
            let model = presented;
            let Some(index) = self.highlighted_index(&model) else {
                self.preserve_popup_geometry_for_current_frame(ctx);
                self.smart_type_popup_state.clear_presentation();
                return true;
            };
            if let Some(item) = model.matches.get(index) {
                self.dispatch_smart_type_popup_acceptance(
                    &model,
                    item,
                    CommandOrigin::Keyboard,
                    ctx,
                );
            }
            return true;
        }
        let Some(model) = self.current_smart_type_popup(ctx, false) else {
            return false;
        };
        match key {
            egui::Key::ArrowDown => {
                let Some(index) = self.highlighted_index(&model) else {
                    return false;
                };
                let next = if index + 1 >= model.matches.len() {
                    0
                } else {
                    index + 1
                };
                self.smart_type_popup_state.highlighted_identity =
                    SmartTypeIdentity::from_entry(&model.matches[next]).ok();
                self.smart_type_popup_state.reveal_identity =
                    self.smart_type_popup_state.highlighted_identity.clone();
                ctx.request_repaint();
                true
            }
            egui::Key::ArrowUp => {
                let Some(index) = self.highlighted_index(&model) else {
                    return false;
                };
                let previous = if index == 0 {
                    model.matches.len() - 1
                } else {
                    index - 1
                };
                self.smart_type_popup_state.highlighted_identity =
                    SmartTypeIdentity::from_entry(&model.matches[previous]).ok();
                self.smart_type_popup_state.reveal_identity =
                    self.smart_type_popup_state.highlighted_identity.clone();
                ctx.request_repaint();
                true
            }
            egui::Key::Escape => {
                if self.current_smart_type_popup(ctx, false).is_none() {
                    return false;
                }
                self.dismiss_current_smart_type_context();
                ctx.request_repaint();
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
        self.smart_type_popup_state.clear_hit_rect();
        let model = self.current_smart_type_popup(ctx, true)?;
        let bounds = editor_bounds.intersect(ctx.content_rect());
        if !bounds.is_positive()
            || !bounds.intersects(caret_rect)
            || ![
                bounds.left(),
                bounds.right(),
                bounds.top(),
                bounds.bottom(),
                caret_rect.left(),
                caret_rect.right(),
                caret_rect.top(),
                caret_rect.bottom(),
            ]
            .into_iter()
            .all(f32::is_finite)
        {
            self.dismiss_current_smart_type_context();
            return None;
        }
        let popup_width = POPUP_WIDTH.min(bounds.width());
        let maximum_scroll_height = (MAX_POPUP_HEIGHT - POPUP_VERTICAL_FRAME_PADDING)
            .min((bounds.height() - POPUP_VERTICAL_FRAME_PADDING).max(0.0));
        if popup_width <= POPUP_HORIZONTAL_FRAME_PADDING || maximum_scroll_height <= 0.0 {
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
        let x = caret_rect.left().clamp(
            bounds.left(),
            (bounds.right() - popup_width).max(bounds.left()),
        );
        let position = Pos2::new(x, y);
        let mut clicked_index = None;
        let mut press_started = false;
        let pointer_moved = ctx.input(|input| {
            input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::PointerMoved(_)))
        });
        let reveal_identity = self.smart_type_popup_state.reveal_identity.clone();
        let model_for_paint = model.clone();
        let output = egui::Area::new(egui::Id::new("body-smart-type-popup"))
            .order(egui::Order::Tooltip)
            .fixed_pos(position)
            .constrain(false)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.set_min_width(popup_width);
                ui.set_max_width(popup_width);
                egui::Frame::popup(ui.style())
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 4,
                        bottom: 4,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        let inner_width = (popup_width - POPUP_HORIZONTAL_FRAME_PADDING).max(1.0);
                        ui.set_min_width(inner_width);
                        ui.set_max_width(inner_width);
                        egui::ScrollArea::vertical()
                            .id_salt("body-smart-type-popup-list")
                            .max_height(maximum_scroll_height)
                            .auto_shrink([false, false])
                            .show_rows(
                                ui,
                                ROW_HEIGHT,
                                model_for_paint.matches.len(),
                                |ui, rows| {
                                    for index in rows {
                                        let row_width = ui.available_width();
                                        let (row_rect, response) = ui.allocate_exact_size(
                                            Vec2::new(row_width, ROW_HEIGHT),
                                            Sense::click(),
                                        );
                                        if response.hovered() && pointer_moved {
                                            self.smart_type_popup_state.highlighted_identity =
                                                SmartTypeIdentity::from_entry(
                                                    &model_for_paint.matches[index],
                                                )
                                                .ok();
                                            self.smart_type_popup_state.highlighted_category =
                                                Some(model_for_paint.context.category);
                                        }
                                        let row_identity = SmartTypeIdentity::from_entry(
                                            &model_for_paint.matches[index],
                                        )
                                        .ok();
                                        let selected = row_identity.as_ref()
                                            == self
                                                .smart_type_popup_state
                                                .highlighted_identity
                                                .as_ref()
                                            && self.smart_type_popup_state.highlighted_category
                                                == Some(model_for_paint.context.category);
                                        let fill = if selected {
                                            ui.visuals().selection.bg_fill
                                        } else if response.hovered() {
                                            ui.visuals().widgets.hovered.bg_fill
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        if fill != Color32::TRANSPARENT {
                                            ui.painter().rect_filled(row_rect, 0.0, fill);
                                        }
                                        let text_color = if selected {
                                            ui.visuals().selection.stroke.color
                                        } else {
                                            ui.visuals().text_color()
                                        };
                                        let label_left =
                                            (row_rect.left() + 8.0).min(row_rect.right());
                                        let label_clip = Rect::from_min_max(
                                            Pos2::new(label_left, row_rect.top()),
                                            Pos2::new(
                                                (row_rect.right() - 8.0).max(label_left),
                                                row_rect.bottom(),
                                            ),
                                        );
                                        let label = model_for_paint.matches[index].to_uppercase();
                                        ui.painter().with_clip_rect(label_clip).text(
                                            row_rect.left_center() + Vec2::new(8.0, 0.0),
                                            Align2::LEFT_CENTER,
                                            label,
                                            FontId::proportional(13.0),
                                            text_color,
                                        );
                                        press_started |= response.is_pointer_button_down_on();
                                        if response.clicked()
                                            && !response.double_clicked()
                                            && !response.triple_clicked()
                                        {
                                            clicked_index = Some(index);
                                        }
                                        if selected
                                            && row_identity.as_ref() == reveal_identity.as_ref()
                                        {
                                            ui.scroll_to_rect(row_rect, Some(egui::Align::Center));
                                        }
                                    }
                                },
                            );
                    });
            });
        self.smart_type_popup_state.hit_rect = Some(output.response.rect);
        if press_started && self.smart_type_popup_state.press_owner.is_none() {
            self.smart_type_popup_state.press_owner = Some(Arc::new(()));
        }
        self.smart_type_popup_state.reveal_identity = None;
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

    pub(crate) fn smart_type_popup_routing_rect(&self, ctx: &egui::Context) -> Option<Rect> {
        let frame = ctx.cumulative_frame_nr();
        self.smart_type_popup_state.hit_rect.or_else(|| {
            self.smart_type_popup_state
                .consumed_frame_rect
                .filter(|(stamp, _)| *stamp == frame)
                .map(|(_, rect)| rect)
        })
    }

    fn preserve_popup_geometry_for_current_frame(&mut self, ctx: &egui::Context) {
        if let Some(rect) = self.smart_type_popup_state.hit_rect {
            self.smart_type_popup_state.consumed_frame_rect =
                Some((ctx.cumulative_frame_nr(), rect));
        }
    }

    pub(crate) fn smart_type_popup_press_owns_pointer(&mut self, ctx: &egui::Context) -> bool {
        if self.smart_type_popup_state.press_owner.is_none() {
            return false;
        }
        let releasing = ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } | egui::Event::PointerGone
                        | egui::Event::WindowFocused(false)
                )
            })
        });
        if releasing {
            self.smart_type_popup_state.press_owner = None;
            true
        } else {
            ctx.input(|input| input.pointer.primary_down())
        }
    }

    /// Takes and validates the one-shot desktop submission captured by Enter or click.
    pub(crate) fn take_smart_type_popup_submission(
        &mut self,
        request: &SmartTypeAcceptanceValue,
        ctx: &egui::Context,
    ) -> bool {
        let Some(pending) = self.smart_type_popup_state.pending_submission.take() else {
            return false;
        };
        let current = self.smart_type_popup_context(ctx);
        let valid = pending.value == *request
            && pending.frame == ctx.cumulative_frame_nr()
            && self.smart_type_popup_safe(ctx)
            && self
                .session
                .smart_type_runtime_policy()
                .allows_matching(request.category().as_core())
            && current
                .as_ref()
                .is_some_and(|(ownership, context, prefix)| {
                    ownership == &pending.context.ownership
                        && context == &pending.context
                        && self
                            .popup_model_for_context(context.clone(), prefix)
                            .is_some_and(|model| {
                                model
                                    .matches
                                    .iter()
                                    .any(|item| item == request.selected_item())
                            })
                })
            && SmartTypeIdentity::from_entry(request.selected_item())
                .ok()
                .as_ref()
                == Some(&pending.identity)
            && self
                .smart_type_popup_document_identity
                .as_ref()
                .is_some_and(|identity| {
                    Arc::ptr_eq(identity, self.session.project().layout_identity())
                        && Arc::ptr_eq(identity, &pending.context.document_identity)
                });
        if !valid {
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
        }
        valid
    }

    fn dispatch_smart_type_popup_acceptance(
        &mut self,
        rendered_model: &SmartTypePopupModel,
        selected_item: &str,
        origin: CommandOrigin,
        ctx: &egui::Context,
    ) {
        // Compare with the exact model that was presented. Never refresh a stale
        // Enter/click into a different row and then accept the newer evidence.
        let Some((ownership, live_context, prefix)) = self.smart_type_popup_context(ctx) else {
            if origin == CommandOrigin::Keyboard {
                self.preserve_popup_geometry_for_current_frame(ctx);
            }
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
            ctx.request_repaint();
            return;
        };
        let Some(current) = self.popup_model_for_context(live_context, &prefix) else {
            if origin == CommandOrigin::Keyboard {
                self.preserve_popup_geometry_for_current_frame(ctx);
            }
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
            ctx.request_repaint();
            return;
        };
        let identity_matches = self
            .smart_type_popup_document_identity
            .as_ref()
            .is_some_and(|identity| {
                Arc::ptr_eq(identity, self.session.project().layout_identity())
            });
        if ownership != rendered_model.context.ownership
            || current.context != rendered_model.context
            || !current.matches.iter().any(|item| item == selected_item)
            || !identity_matches
        {
            if origin == CommandOrigin::Keyboard {
                self.preserve_popup_geometry_for_current_frame(ctx);
            }
            self.smart_type_popup_state.clear_presentation();
            self.dismiss_smart_type_popup();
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
        let identity = SmartTypeIdentity::from_entry(selected_item);
        let Ok(identity) = identity else {
            self.dismiss_current_smart_type_context();
            return;
        };
        self.smart_type_popup_state.pending_submission = Some(PendingSmartTypePopupSubmission {
            value: request.clone(),
            context: current.context.clone(),
            identity,
            frame: ctx.cumulative_frame_nr(),
        });
        if let Some(rect) = self.smart_type_popup_state.hit_rect {
            self.smart_type_popup_state.consumed_frame_rect =
                Some((ctx.cumulative_frame_nr(), rect));
        }
        self.dispatch_command(
            CommandInvocation::new(Command::EditorSmartTypeAccept { request }, origin),
            ctx,
        );
        self.smart_type_popup_state.pending_submission = None;
        self.smart_type_popup_state.dismissed =
            Some((ownership, self.smart_type_popup_state.edit_serial));
        self.smart_type_popup_state.clear_presentation();
        self.dismiss_smart_type_popup();
        ctx.request_repaint();
    }
}

pub(super) fn popup_pointer_owns(rect: Option<Rect>, point: Option<Pos2>) -> bool {
    rect.zip(point)
        .is_some_and(|(rect, point)| rect.contains(point))
}

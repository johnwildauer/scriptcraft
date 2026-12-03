//! Ephemeral visibility and pending-operation state for the Elements windows.

use super::draft::ElementsDraft;
use crate::widgets::macros::MacrosDraft;
use scriptcraft_commands::EditorSurface;
use scriptcraft_fdx::{BuiltinTemplateId, DEFAULT_BUILTIN_TEMPLATE_ID};
use scriptcraft_model::ElementTypeKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ElementsTab {
    #[default]
    Basic,
    Font,
    Paragraph,
}

/// The selector operation currently presented to the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateSelectorMode {
    ApplyToCurrent,
    /// Starts a selected built-in in a fresh independent child document.
    NewDocument,
}

/// A fixed, value-free failure category suitable for bounded inline feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateSelectorError {
    TargetLoad,
    CurrentDocumentEdit,
    NewDocumentLaunch,
}

/// Pending selector presentation state; never stores template contents or plans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TemplateSelectorState {
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
    error: Option<TemplateSelectorError>,
    focus_requested: bool,
}

impl TemplateSelectorState {
    fn new(mode: TemplateSelectorMode, new_document_template: BuiltinTemplateId) -> Self {
        Self {
            mode,
            selected_template: Some(match mode {
                TemplateSelectorMode::ApplyToCurrent => DEFAULT_BUILTIN_TEMPLATE_ID,
                TemplateSelectorMode::NewDocument => new_document_template,
            }),
            error: None,
            focus_requested: true,
        }
    }

    pub(crate) const fn mode(self) -> TemplateSelectorMode {
        self.mode
    }

    pub(crate) const fn selected_template(self) -> Option<BuiltinTemplateId> {
        self.selected_template
    }

    pub(crate) const fn error(self) -> Option<TemplateSelectorError> {
        self.error
    }

    pub(crate) const fn can_apply(self) -> bool {
        selector_mode_can_apply(self.mode, self.selected_template)
    }

    fn select(&mut self, selected_template: BuiltinTemplateId) {
        self.selected_template = Some(selected_template);
        self.error = None;
    }

    fn set_error(&mut self, error: TemplateSelectorError) {
        self.error = Some(error);
    }
}

pub(crate) const fn selector_mode_can_apply(
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
) -> bool {
    matches!(mode, TemplateSelectorMode::ApplyToCurrent) && selected_template.is_some()
}

pub(crate) const fn selector_mode_can_create_new(
    mode: TemplateSelectorMode,
    selected_template: Option<BuiltinTemplateId>,
) -> bool {
    matches!(mode, TemplateSelectorMode::NewDocument) && selected_template.is_some()
}

/// All Elements inspector/selector state owned by the desktop app.
///
/// `focus_return_surface` is captured once when Elements opens. Repeated open
/// activations do not disturb an in-progress selector or overwrite that return
/// target. A New-document selector may stand alone; Apply remains nested under
/// Elements. Both cases are represented here rather than in separate flags.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ElementWindowState {
    elements_open: bool,
    selector: Option<TemplateSelectorState>,
    focus_return_surface: Option<EditorSurface>,
    pending_root_focus_return: Option<EditorSurface>,
    elements_focus_requested: bool,
    selected_element: Option<ElementTypeKey>,
    active_tab: ElementsTab,
    elements_viewport_unsupported: bool,
    selector_viewport_unsupported: bool,
    native_close_pending: bool,
    draft: Option<ElementsDraft>,
    macros: Option<MacrosDraft>,
    macros_focus_requested: bool,
}

impl ElementWindowState {
    pub(crate) const fn macros_open(&self) -> bool {
        self.macros.is_some()
    }

    pub(crate) fn macros_draft(&self) -> Option<&MacrosDraft> {
        self.macros.as_ref()
    }

    pub(crate) fn macros_draft_mut(&mut self) -> Option<&mut MacrosDraft> {
        self.macros.as_mut()
    }

    pub(crate) fn take_macros_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.macros_focus_requested)
    }

    pub(crate) fn open_macros(
        &mut self,
        return_surface: EditorSurface,
        draft: MacrosDraft,
    ) -> bool {
        if self.macros.is_some() {
            self.macros_focus_requested = true;
            return false;
        }
        if self.elements_open || self.selector.is_some() {
            return false;
        }
        self.cancel_pending_root_focus_return();
        self.macros = Some(draft);
        self.focus_return_surface = Some(return_surface);
        self.macros_focus_requested = true;
        true
    }

    pub(crate) fn close_macros(&mut self) -> bool {
        if self.macros.is_none() {
            return false;
        }
        self.clear_dialog_state();
        true
    }

    pub(crate) fn draft(&self) -> Option<&ElementsDraft> {
        self.draft.as_ref()
    }

    pub(crate) fn draft_mut(&mut self) -> Option<&mut ElementsDraft> {
        self.draft.as_mut()
    }

    pub(crate) fn set_draft(&mut self, draft: Option<ElementsDraft>) {
        self.draft = draft;
    }

    pub(crate) const fn elements_open(&self) -> bool {
        self.elements_open
    }

    pub(crate) const fn selector_open(&self) -> bool {
        self.selector.is_some()
    }

    pub(crate) const fn elements_viewport_unsupported(&self) -> bool {
        self.elements_viewport_unsupported
    }

    pub(crate) const fn selector_viewport_unsupported(&self) -> bool {
        self.selector_viewport_unsupported
    }

    /// Schedules one presentation-only close for the next Elements composition.
    pub(crate) fn schedule_native_close(&mut self) {
        self.native_close_pending = true;
    }

    /// Consumes a deferred native close request exactly once.
    pub(crate) fn take_native_close_request(&mut self) -> bool {
        std::mem::take(&mut self.native_close_pending)
    }

    pub(crate) fn mark_elements_viewport_unsupported(&mut self) {
        self.elements_viewport_unsupported = true;
    }

    pub(crate) fn mark_selector_viewport_unsupported(&mut self) {
        self.selector_viewport_unsupported = true;
    }

    /// Element windows own keyboard and pointer input while either surface is
    /// visible, independently of the migration/native-modal lock state.
    pub(crate) const fn owns_input(&self) -> bool {
        self.elements_open || self.selector.is_some() || self.macros.is_some()
    }

    pub(crate) const fn selector(&self) -> Option<TemplateSelectorState> {
        self.selector
    }

    pub(crate) const fn focus_return_surface(&self) -> Option<EditorSurface> {
        self.focus_return_surface
    }

    /// Schedules one transient root-editor focus return after the final dialog
    /// close. A missing captured target retains the existing Body fallback.
    pub(crate) fn schedule_root_focus_return(&mut self, surface: Option<EditorSurface>) {
        self.pending_root_focus_return = Some(surface.unwrap_or(EditorSurface::Body));
    }

    pub(crate) const fn pending_root_focus_return(&self) -> Option<EditorSurface> {
        self.pending_root_focus_return
    }

    pub(crate) fn take_pending_root_focus_return(&mut self) -> Option<EditorSurface> {
        self.pending_root_focus_return.take()
    }

    fn cancel_pending_root_focus_return(&mut self) {
        self.pending_root_focus_return = None;
    }

    pub(crate) fn selected_element(&self) -> Option<&ElementTypeKey> {
        self.selected_element.as_ref()
    }

    pub(crate) const fn active_tab(&self) -> ElementsTab {
        self.active_tab
    }

    /// Changes only the transient inspector selection.
    pub(crate) fn select_element(&mut self, selected_element: Option<ElementTypeKey>) {
        self.selected_element = selected_element;
    }

    /// Changes only the transient inspector tab.
    pub(crate) fn select_tab(&mut self, active_tab: ElementsTab) {
        self.active_tab = active_tab;
    }

    /// Consumed by the root window composition to focus Elements after an open
    /// activation. This flag is presentation-only and never encodes a document
    /// selection.
    pub(crate) fn take_elements_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.elements_focus_requested)
    }

    /// Consumed by the root window composition to focus the selector after an
    /// open/reopen activation without resetting its pending selection/error.
    pub(crate) fn take_selector_focus_request(&mut self) -> bool {
        self.selector
            .as_mut()
            .is_some_and(|selector| std::mem::take(&mut selector.focus_requested))
    }

    pub(crate) const fn selector_apply_ready(&self) -> bool {
        match self.selector {
            Some(selector) => selector.can_apply(),
            None => false,
        }
    }

    pub(crate) const fn selector_new_ready(&self) -> bool {
        match self.selector {
            Some(selector) => {
                selector_mode_can_create_new(selector.mode(), selector.selected_template())
            }
            None => false,
        }
    }

    /// True only for an open Apply selector and the exact currently selected ID.
    pub(crate) fn selector_apply_matches(&self, requested: BuiltinTemplateId) -> bool {
        matches!(
            self.selector,
            Some(TemplateSelectorState {
                mode: TemplateSelectorMode::ApplyToCurrent,
                selected_template: Some(selected),
                ..
            }) if selected == requested
        )
    }

    pub(crate) fn selector_new_matches(&self, requested: BuiltinTemplateId) -> bool {
        matches!(
            self.selector,
            Some(TemplateSelectorState {
                mode: TemplateSelectorMode::NewDocument,
                selected_template: Some(selected),
                ..
            }) if selected == requested
        )
    }

    /// Opens once and captures the currently active editor surface. Reopening
    /// an already-open Elements window is intentionally a non-resetting focus
    /// activation, including when the selector is currently topmost.
    pub(crate) fn open_elements(&mut self, return_surface: EditorSurface) -> bool {
        if self.elements_viewport_unsupported {
            return false;
        }
        if self.elements_open {
            if let Some(selector) = self.selector.as_mut() {
                selector.focus_requested = true;
            } else {
                self.elements_focus_requested = true;
            }
            return false;
        }
        self.cancel_pending_root_focus_return();
        self.elements_open = true;
        self.focus_return_surface = Some(return_surface);
        self.elements_focus_requested = true;
        true
    }

    /// Opens the Apply selector only as a child of the Elements inspector, or
    /// leaves an existing selector untouched so activation only focuses it.
    pub(crate) fn open_selector(&mut self, mode: TemplateSelectorMode) -> bool {
        if self.selector_viewport_unsupported {
            return false;
        }
        if let Some(selector) = self.selector.as_mut() {
            selector.focus_requested = true;
            return false;
        }
        if !self.elements_open || mode != TemplateSelectorMode::ApplyToCurrent {
            return false;
        }
        self.cancel_pending_root_focus_return();
        self.selector = Some(TemplateSelectorState::new(
            mode,
            DEFAULT_BUILTIN_TEMPLATE_ID,
        ));
        true
    }

    /// File → New from Template presents the shared selector without opening
    /// the read-only Elements inspector behind it.
    pub(crate) fn open_new_template_selector(
        &mut self,
        return_surface: EditorSurface,
        initial_template: BuiltinTemplateId,
    ) -> bool {
        if self.selector_viewport_unsupported {
            return false;
        }
        if let Some(selector) = self.selector.as_mut() {
            selector.focus_requested = true;
            return false;
        }
        self.cancel_pending_root_focus_return();
        self.focus_return_surface = Some(return_surface);
        self.selector = Some(TemplateSelectorState::new(
            TemplateSelectorMode::NewDocument,
            initial_template,
        ));
        true
    }

    /// Changes only pending selection/error presentation state.
    pub(crate) fn select_template(&mut self, selected_template: BuiltinTemplateId) -> bool {
        let Some(selector) = self.selector.as_mut() else {
            return false;
        };
        selector.select(selected_template);
        true
    }

    /// Records a bounded category only while a selector is open.
    pub(crate) fn set_selector_error(&mut self, error: TemplateSelectorError) -> bool {
        let Some(selector) = self.selector.as_mut() else {
            return false;
        };
        selector.set_error(error);
        true
    }

    /// Cancel, title close, and Escape share this state-only transition.
    pub(crate) fn cancel_selector(&mut self) -> bool {
        let Some(selector) = self.selector.take() else {
            return false;
        };
        if self.elements_open {
            self.elements_focus_requested = true;
        } else if selector.mode() == TemplateSelectorMode::NewDocument {
            self.clear_dialog_state();
        }
        true
    }

    /// Closing Elements closes its child selector and clears all return/error
    /// state without touching any project/session authority.
    pub(crate) fn close_elements(&mut self) -> bool {
        if !self.elements_open
            && self.selector.is_none()
            && self.focus_return_surface.is_none()
            && self.selected_element.is_none()
            && self.active_tab == ElementsTab::Basic
            && self.draft.is_none()
        {
            return false;
        }
        self.clear_dialog_state();
        true
    }

    /// Document activation and authorized root close discard all dialog state.
    pub(crate) fn reset(&mut self) {
        self.clear_dialog_state();
    }

    fn clear_dialog_state(&mut self) {
        let elements_viewport_unsupported = self.elements_viewport_unsupported;
        let selector_viewport_unsupported = self.selector_viewport_unsupported;
        *self = Self {
            elements_viewport_unsupported,
            selector_viewport_unsupported,
            ..Self::default()
        };
    }
}

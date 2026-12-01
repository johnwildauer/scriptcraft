use super::ScriptCraftApp;
use crate::views::script::RevealIntent;
use scriptcraft_commands::Command;
use scriptcraft_fdx as fdx;
use scriptcraft_session::editing::EditError;

pub(crate) fn safe_layout_error_category(error: &scriptcraft_layout::LayoutError) -> &'static str {
    use scriptcraft_layout::LayoutErrorKind;
    match &error.kind {
        LayoutErrorKind::Model(_) => "model validation",
        LayoutErrorKind::InvalidProfile => "invalid layout profile",
        LayoutErrorKind::InvalidPosition => "invalid layout position",
        LayoutErrorKind::NoGeometry => "layout geometry unavailable",
        LayoutErrorKind::UnsupportedDocumentLeading => "unsupported document leading",
        LayoutErrorKind::InvalidEffectiveLeading => "invalid effective leading",
        LayoutErrorKind::InvalidSpaceBefore => "invalid SpaceBefore derivation",
        LayoutErrorKind::InvalidGeneratedText => "invalid generated text",
        LayoutErrorKind::GeneratedLineLimitExceeded => "generated text line limit exceeded",
    }
}

impl ScriptCraftApp {
    pub(crate) fn show_error(&mut self, detail: impl AsRef<str>) {
        let health = self.session_health();
        self.post_diagnostic(&format!("{}; {health}", detail.as_ref()));
    }

    pub(crate) fn show_edit_error(&mut self, error: EditError) {
        if let Some(category) = error.managed_text_mismatch_diagnostic() {
            self.show_error(format!(
                "EDIT_MANAGED_TEXT_MISMATCH: {category}; document unchanged"
            ));
        } else {
            let code = match error {
                EditError::InvalidElement => "EDIT_INVALID_ELEMENT",
                EditError::InvalidUtf8Boundary => "EDIT_INVALID_TEXT_BOUNDARY",
                EditError::InvalidSelection => "EDIT_INVALID_SELECTION",
                EditError::EmptyHistory => "EDIT_EMPTY_HISTORY",
                EditError::TextTooLong => "EDIT_TEXT_LIMIT",
                EditError::TooManyElements => "EDIT_ELEMENT_LIMIT",
                EditError::InlineAltsRoleChange => "EDIT_INLINE_ALTS_ROLE_CHANGE",
                EditError::Preservation(_) => "EDIT_PRESERVATION_CONSTRAINT",
                EditError::InvalidDefinitionCandidate => "EDIT_INVALID_DEFINITION_CANDIDATE",
                EditError::SmartTypeCompletionRejected => "EDIT_SMARTTYPE_COMPLETION_REJECTED",
                EditError::SmartTypeSettingsRejected => "EDIT_SMARTTYPE_SETTINGS_REJECTED",
                EditError::DialogueContinuationSettingsRejected => {
                    "EDIT_DIALOGUE_SETTINGS_REJECTED"
                }
                EditError::IgnoredWordsRejected => "EDIT_IGNORED_WORDS_REJECTED",
                EditError::CastList(_) => "EDIT_CAST_LIST_CONSTRAINT",
                EditError::FormattedText(_) => "EDIT_FORMATTING_CONSTRAINT",
                EditError::Model(_) => "EDIT_MODEL_VALIDATION",
            };
            self.show_error(format!("{code}; document unchanged"));
        }
    }

    fn session_health(&self) -> String {
        let validation = match self.session.validate() {
            Ok(()) => "session valid",
            Err(_) => "session validation failed",
        };
        let serialization = if fdx::write_v6(self.session.project()).is_ok() {
            "FDX projection valid"
        } else {
            "FDX projection unavailable"
        };
        format!("{validation}; {serialization}")
    }

    pub(crate) fn clear_error(&mut self) {
        self.pending_diagnostic_commands
            .push_back(Command::UiStatusSet { message: None });
    }

    pub(crate) fn mutate(&mut self, result: Result<(), EditError>, reveal_intent: RevealIntent) {
        match result {
            Ok(()) => {
                let surface = self.active_editor_surface();
                let view = self.surface_view_mut(surface);
                view.preferred_vertical_x = None;
                view.reveal_intent = reveal_intent;
                self.clear_error();
                self.invalidate_surface(surface);
                self.reconcile_body_active_group();
            }
            Err(error) => self.show_edit_error(error),
        }
    }
}

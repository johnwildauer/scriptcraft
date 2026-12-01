//! Atomic edits for the document-owned dialogue continuation settings.

use super::history::Snapshot;
use super::{validate_full_candidate, EditError, EditingSession};
use scriptcraft_model::{DialogueContinuationSettings, DialogueMarkerTypography, ModelError};
use std::sync::Arc;

/// The five user-editable dialogue settings. Marker typography and source
/// support remain owned by the current Project value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueContinuationSettingsValues {
    automatic_character_continueds: bool,
    bottom_of_page: bool,
    top_of_next: bool,
    dialogue_bottom: String,
    dialogue_top: String,
}

impl DialogueContinuationSettingsValues {
    pub fn new(
        automatic_character_continueds: bool,
        bottom_of_page: bool,
        top_of_next: bool,
        dialogue_bottom: String,
        dialogue_top: String,
    ) -> Result<Self, ModelError> {
        DialogueContinuationSettings::new(
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom.clone(),
            dialogue_top.clone(),
            DialogueMarkerTypography::default(),
        )?;
        Ok(Self {
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom,
            dialogue_top,
        })
    }

    pub fn from_settings(settings: &DialogueContinuationSettings) -> Self {
        Self {
            automatic_character_continueds: settings.automatic_character_continueds(),
            bottom_of_page: settings.bottom_of_page(),
            top_of_next: settings.top_of_next(),
            dialogue_bottom: settings.dialogue_bottom().to_owned(),
            dialogue_top: settings.dialogue_top().to_owned(),
        }
    }

    pub const fn automatic_character_continueds(&self) -> bool {
        self.automatic_character_continueds
    }
    pub const fn bottom_of_page(&self) -> bool {
        self.bottom_of_page
    }
    pub const fn top_of_next(&self) -> bool {
        self.top_of_next
    }
    pub fn dialogue_bottom(&self) -> &str {
        &self.dialogue_bottom
    }
    pub fn dialogue_top(&self) -> &str {
        &self.dialogue_top
    }

    fn apply_to(
        &self,
        current: &DialogueContinuationSettings,
    ) -> Result<DialogueContinuationSettings, ModelError> {
        current.with_values(
            self.automatic_character_continueds,
            self.bottom_of_page,
            self.top_of_next,
            self.dialogue_bottom.clone(),
            self.dialogue_top.clone(),
        )
    }
}

/// A detached complete edit, guarded by clone-stable document identity and the
/// settings that were visible when the draft was opened.
#[derive(Debug, Clone)]
pub struct DialogueContinuationSettingsRequest {
    document_identity: Arc<()>,
    expected: DialogueContinuationSettingsValues,
    updated: DialogueContinuationSettingsValues,
}

impl DialogueContinuationSettingsRequest {
    pub fn new(
        document_identity: Arc<()>,
        expected: DialogueContinuationSettingsValues,
        updated: DialogueContinuationSettingsValues,
    ) -> Self {
        Self {
            document_identity,
            expected,
            updated,
        }
    }
}

impl EditingSession {
    /// Applies all five editable values as one undoable source-aware transaction.
    /// No selection, transient typing state, or marker typography is changed.
    pub fn set_dialogue_continuation_settings(
        &mut self,
        request: DialogueContinuationSettingsRequest,
    ) -> Result<(), EditError> {
        if !Arc::ptr_eq(&request.document_identity, self.project.layout_identity()) {
            return Err(EditError::DialogueContinuationSettingsRejected);
        }

        let source_settings = self.project.dialogue_continuation().clone();
        if source_settings.source_support()
            != scriptcraft_model::DialogueContinuationSourceSupport::Supported
        {
            return Err(EditError::DialogueContinuationSettingsRejected);
        }
        if DialogueContinuationSettingsValues::from_settings(&source_settings) != request.expected {
            return Err(EditError::DialogueContinuationSettingsRejected);
        }
        if request.expected == request.updated {
            return Ok(());
        }

        let updated_settings = request
            .updated
            .apply_to(&source_settings)
            .map_err(|_| EditError::DialogueContinuationSettingsRejected)?;
        let mut candidate = self.project.clone();
        if let Some(preservation) = candidate.preservation.as_mut() {
            scriptcraft_fdx::reconcile_dialogue_continuation(
                preservation,
                &source_settings,
                &updated_settings,
            )
            .map_err(|_| EditError::DialogueContinuationSettingsRejected)?;
        }
        candidate
            .replace_dialogue_continuation(updated_settings)
            .map_err(|_| EditError::DialogueContinuationSettingsRejected)?;
        validate_full_candidate(&candidate)?;
        super::selection::validate_selection(&candidate, self.selection)?;
        super::selection::validate_title_selection(&candidate, self.title_selection)?;
        super::beat_board::validate_beat_selection(&candidate, &self.beat_selection)?;
        super::script_notes::validate_script_note_selection(
            &candidate,
            &self.script_note_selection,
        )?;

        self.push_history(Snapshot {
            project: self.project.clone(),
            selection: self.selection,
            title_selection: self.title_selection,
            beat_selection: self.beat_selection.clone(),
            beat_typing_style: self.beat_typing_style,
            beat_typing_formatting: self.beat_typing_formatting,
            script_note_typing_style: self.script_note_typing_style,
            script_note_typing_formatting: self.script_note_typing_formatting,
            title_typing_style: self.title_typing_style,
            body_typing_style: self.body_typing_style,
            body_typing_formatting: self.body_typing_formatting,
            generated_parentheticals: self.generated_parentheticals.clone(),
        });
        self.speech_relationship_projection
            .note_project_change(&self.project, &candidate);
        self.project = candidate;
        self.redo.clear();
        self.revision = self.revision.saturating_add(1);
        self.dialogue_continuation_generation =
            self.dialogue_continuation_generation.wrapping_add(1);
        self.dirty = self.project != self.clean_project;
        self.validated_baseline = true;
        self.mark_mutated();
        Ok(())
    }
}

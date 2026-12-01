//! Guarded, source-aware publication of complete SmartType settings.

use super::history::Snapshot;
use super::{validate_full_candidate, EditError, EditingSession};
use scriptcraft_model::preservation::PreservationState;
use scriptcraft_model::{
    Project, SmartTypeAvailability, SmartTypeCategory, SmartTypeSettings,
    SmartTypeSuppressionAvailability,
};
use std::sync::Arc;

/// Opaque complete values/source baseline captured from one Session document.
#[derive(Debug, Clone)]
pub struct SmartTypeSettingsBaseline {
    document_identity: Arc<()>,
    settings: SmartTypeSettings,
    preservation: Option<PreservationState>,
}

impl SmartTypeSettingsBaseline {
    /// Borrows the complete expected settings for building a detached candidate.
    pub fn settings(&self) -> &SmartTypeSettings {
        &self.settings
    }
}

/// Detached complete SmartType replacement; construction alone grants no authority.
#[derive(Debug, Clone)]
pub struct SmartTypeSettingsRequest {
    expected: SmartTypeSettingsBaseline,
    updated: SmartTypeSettings,
}

impl SmartTypeSettingsRequest {
    pub fn new(expected: SmartTypeSettingsBaseline, updated: SmartTypeSettings) -> Self {
        Self { expected, updated }
    }
}

impl EditingSession {
    /// Captures document identity, complete settings, and optional retained source together.
    pub fn smart_type_settings_baseline(&self) -> SmartTypeSettingsBaseline {
        SmartTypeSettingsBaseline {
            document_identity: Arc::clone(self.project.layout_identity()),
            settings: self.project.smart_type().clone(),
            preservation: self.project.preservation.clone(),
        }
    }

    /// Publishes one complete guarded SmartType replacement as one history entry.
    pub fn set_smart_type_settings(
        &mut self,
        request: SmartTypeSettingsRequest,
    ) -> Result<(), EditError> {
        let rejected = || EditError::SmartTypeSettingsRejected;
        if !Arc::ptr_eq(
            &request.expected.document_identity,
            self.project.layout_identity(),
        ) {
            return Err(rejected());
        }

        let live_settings = self.project.smart_type();
        if !live_settings.same_projection_as(&request.expected.settings)
            || self.project.preservation != request.expected.preservation
        {
            return Err(rejected());
        }

        let expected = validate_settings(&request.expected.settings).map_err(|_| rejected())?;
        let updated = validate_settings(&request.updated).map_err(|_| rejected())?;

        if expected.scene_intro_separator() != updated.scene_intro_separator()
            || expected.time_separator() != updated.time_separator()
        {
            return Err(rejected());
        }
        for category in SmartTypeCategory::ALL {
            if expected.list(category).availability() != updated.list(category).availability() {
                return Err(rejected());
            }
        }
        let expected_suppression = expected.suppression().availability();
        let updated_suppression = updated.suppression().availability();
        if expected_suppression != updated_suppression {
            return Err(rejected());
        }

        let suppression_changed = SmartTypeCategory::ALL.iter().any(|category| {
            expected.suppression().identities(*category)
                != updated.suppression().identities(*category)
        });
        if suppression_changed
            && expected_suppression != SmartTypeSuppressionAvailability::Available
        {
            return Err(rejected());
        }
        for category in SmartTypeCategory::ALL {
            if expected.list(category).entries() != updated.list(category).entries()
                && (expected.list(category).availability() != &SmartTypeAvailability::Available
                    || updated.list(category).availability() != &SmartTypeAvailability::Available
                    || expected_suppression != SmartTypeSuppressionAvailability::Available
                    || updated_suppression != SmartTypeSuppressionAvailability::Available)
            {
                return Err(rejected());
            }
        }

        let mut expected_project = self.project.clone();
        expected_project
            .replace_smart_type(expected.clone())
            .map_err(|_| rejected())?;
        validate_full_candidate(&expected_project).map_err(|_| rejected())?;

        let mut candidate = self.project.clone();
        stage_smart_type_settings(&mut candidate, &expected, &updated)?;
        validate_full_candidate(&candidate).map_err(|_| rejected())?;
        super::selection::validate_selection(&candidate, self.selection).map_err(|_| rejected())?;
        super::selection::validate_title_selection(&candidate, self.title_selection)
            .map_err(|_| rejected())?;
        super::beat_board::validate_beat_selection(&candidate, &self.beat_selection)
            .map_err(|_| rejected())?;
        super::script_notes::validate_script_note_selection(
            &candidate,
            &self.script_note_selection,
        )
        .map_err(|_| rejected())?;

        if expected.same_projection_as(&updated) {
            return Ok(());
        }
        if self.history_limit == 0 {
            return Err(rejected());
        }

        let snapshot = Snapshot {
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
        };

        self.smart_type_projection
            .note_settings_change(&self.project, &candidate);
        self.speech_relationship_projection
            .note_project_change(&self.project, &candidate);
        self.push_history(snapshot);
        self.project = candidate;
        self.redo.clear();
        self.revision = self.revision.saturating_add(1);
        self.dirty = self.project != self.clean_project;
        self.validated_baseline = true;
        self.mark_mutated();
        Ok(())
    }
}

/// Stages a complete SmartType change on a detached Project candidate. The
/// supplied candidate is untouched on failure; callers retain publication
/// ownership and must perform their own full operation validation.
pub(super) fn stage_smart_type_settings(
    candidate: &mut Project,
    expected: &SmartTypeSettings,
    updated: &SmartTypeSettings,
) -> Result<(), EditError> {
    let rejected = || EditError::SmartTypeSettingsRejected;
    if !candidate.smart_type().same_projection_as(expected) {
        return Err(rejected());
    }
    let expected = validate_settings(expected).map_err(|_| rejected())?;
    let updated = validate_settings(updated).map_err(|_| rejected())?;
    if expected.scene_intro_separator() != updated.scene_intro_separator()
        || expected.time_separator() != updated.time_separator()
        || expected.suppression().availability() != updated.suppression().availability()
        || SmartTypeCategory::ALL.iter().any(|category| {
            expected.list(*category).availability() != updated.list(*category).availability()
        })
    {
        return Err(rejected());
    }
    let mut staged = candidate.clone();
    if let Some(preservation) = staged.preservation.as_mut() {
        scriptcraft_fdx::reconcile_smart_type(preservation, &expected, &updated)
            .map_err(|_| rejected())?;
    }
    staged.replace_smart_type(updated).map_err(|_| rejected())?;
    validate_full_candidate(&staged).map_err(|_| rejected())?;
    *candidate = staged;
    Ok(())
}

fn validate_settings(settings: &SmartTypeSettings) -> Result<SmartTypeSettings, ()> {
    let lists = std::array::from_fn(|index| settings.list(SmartTypeCategory::ALL[index]).clone());
    let validated = SmartTypeSettings::new_with_suppression(
        lists,
        settings.scene_intro_separator().to_owned(),
        settings.time_separator().to_owned(),
        settings.suppression().clone(),
    )
    .map_err(|_| ())?;
    if !validated.same_projection_as(settings) {
        return Err(());
    }
    Ok(validated)
}

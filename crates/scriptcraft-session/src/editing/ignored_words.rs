//! Guarded, reversible publication of document ignored-word changes.

use super::history::Snapshot;
use super::{validate_full_candidate, EditError, EditingSession};
use scriptcraft_model::preservation::PreservationState;
use scriptcraft_model::{IgnoredWordIdentity, IgnoredWords, IgnoredWordsAvailability};
use std::sync::Arc;

/// Opaque complete value/source baseline captured from one Session document.
#[derive(Debug, Clone)]
pub struct IgnoredWordsBaseline {
    document_identity: Arc<()>,
    ignored_words: IgnoredWords,
    preservation: Option<PreservationState>,
}

impl IgnoredWordsBaseline {
    /// Borrows the exact authored projection captured for this document.
    pub fn ignored_words(&self) -> &IgnoredWords {
        &self.ignored_words
    }
}

/// A request to add one authored spelling to a captured baseline.
#[derive(Debug, Clone)]
pub struct AddIgnoredWordRequest {
    expected: IgnoredWordsBaseline,
    word: String,
}

impl AddIgnoredWordRequest {
    pub fn new(expected: IgnoredWordsBaseline, word: impl Into<String>) -> Self {
        Self {
            expected,
            word: word.into(),
        }
    }
}

/// A request to remove every occurrence of one normalized identity.
#[derive(Debug, Clone)]
pub struct DeleteIgnoredWordRequest {
    expected: IgnoredWordsBaseline,
    identity: IgnoredWordIdentity,
}

impl DeleteIgnoredWordRequest {
    pub fn new(expected: IgnoredWordsBaseline, identity: IgnoredWordIdentity) -> Self {
        Self { expected, identity }
    }
}

/// Whether a guarded ignored-word operation changed the durable Project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoredWordMutationOutcome {
    Changed,
    NoOp,
}

impl EditingSession {
    /// Captures the document identity, exact list projection, and retained source together.
    pub fn ignored_words_baseline(&self) -> IgnoredWordsBaseline {
        IgnoredWordsBaseline {
            document_identity: Arc::clone(self.project.layout_identity()),
            ignored_words: self.project.ignored_words().clone(),
            preservation: self.project.preservation.clone(),
        }
    }

    /// Adds one validated authored word through the shared guarded transaction path.
    pub fn add_ignored_word(
        &mut self,
        request: AddIgnoredWordRequest,
    ) -> Result<IgnoredWordMutationOutcome, EditError> {
        let expected = self.validate_ignored_words_baseline(&request.expected)?;
        let updated = expected
            .with_added_word(&request.word)
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        self.publish_ignored_words(&request.expected, expected, updated)
    }

    /// Deletes every authored occurrence with the requested case-folded identity.
    pub fn delete_ignored_word(
        &mut self,
        request: DeleteIgnoredWordRequest,
    ) -> Result<IgnoredWordMutationOutcome, EditError> {
        let expected = self.validate_ignored_words_baseline(&request.expected)?;
        let updated = expected
            .without_identity(&request.identity)
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        self.publish_ignored_words(&request.expected, expected, updated)
    }

    fn validate_ignored_words_baseline(
        &self,
        baseline: &IgnoredWordsBaseline,
    ) -> Result<IgnoredWords, EditError> {
        if !Arc::ptr_eq(&baseline.document_identity, self.project.layout_identity())
            || self.project.ignored_words() != &baseline.ignored_words
            || self.project.preservation != baseline.preservation
            || baseline.ignored_words.availability() != IgnoredWordsAvailability::Available
        {
            return Err(EditError::IgnoredWordsRejected);
        }
        Ok(baseline.ignored_words.clone())
    }

    fn publish_ignored_words(
        &mut self,
        baseline: &IgnoredWordsBaseline,
        expected: IgnoredWords,
        updated: IgnoredWords,
    ) -> Result<IgnoredWordMutationOutcome, EditError> {
        let mut candidate = self.project.clone();
        if let Some(preservation) = candidate.preservation.as_mut() {
            scriptcraft_fdx::reconcile_ignored_words(preservation, &expected, &updated)
                .map_err(|_| EditError::IgnoredWordsRejected)?;
        }
        candidate
            .replace_ignored_words(updated.clone())
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        validate_full_candidate(&candidate).map_err(|_| EditError::IgnoredWordsRejected)?;
        super::selection::validate_selection(&candidate, self.selection)
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        super::selection::validate_title_selection(&candidate, self.title_selection)
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        super::beat_board::validate_beat_selection(&candidate, &self.beat_selection)
            .map_err(|_| EditError::IgnoredWordsRejected)?;
        super::script_notes::validate_script_note_selection(
            &candidate,
            &self.script_note_selection,
        )
        .map_err(|_| EditError::IgnoredWordsRejected)?;

        if expected == updated {
            return Ok(IgnoredWordMutationOutcome::NoOp);
        }
        if self.history_limit == 0 {
            return Err(EditError::IgnoredWordsRejected);
        }

        // The baseline is also the exact source guard for the publication.
        if self.project.preservation != baseline.preservation {
            return Err(EditError::IgnoredWordsRejected);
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

        self.push_history(snapshot);
        self.project = candidate;
        self.redo.clear();
        self.revision = self.revision.saturating_add(1);
        self.dirty = self.project != self.clean_project;
        self.validated_baseline = true;
        self.mark_mutated();
        Ok(IgnoredWordMutationOutcome::Changed)
    }
}

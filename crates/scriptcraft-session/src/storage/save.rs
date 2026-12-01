//! Transactional native save preparation, verification, publication, and rebase.

use super::candidate::PreparedFdx;
use super::error::{FdxStorageErrorKind, TransactionalSaveError, TransactionalSaveOutcome};
use super::filesystem::FdxStorageFileSystem;
use super::publication::{replace, save_as, save_as_overwrite};
use super::target::{FdxSaveMode, FdxSaveTarget};
use crate::editing::{
    map_selection_to_project, map_title_selection_to_project, BeatIdentityRebase, EditError,
    EditingSession, ScriptNoteIdentityRebase,
};
use scriptcraft_fdx::{
    self as fdx, same_dual_dialogue_projection, write_v6_for_transactional_save, FdxError,
};
use scriptcraft_model::formatted_text::{normalize_project_runs, FormattedTextError};
use scriptcraft_model::{
    cast_list, BodyOwner, ElementTypeKey, Project, StableId, TitlePageParagraph,
};

/// Save against the session's opened/saved target, or create a new target using
/// the mode's Save As policy. Session and target state change only after publish.
pub fn save_session<F: FdxStorageFileSystem>(
    fs: &F,
    session: &mut EditingSession,
    target: &mut FdxSaveTarget,
    mode: FdxSaveMode,
) -> Result<TransactionalSaveOutcome, TransactionalSaveError> {
    let text_state = fdx::TextState {
        scaling: 100,
        selection: session.selection(),
    };
    save_session_with_view_state(
        fs,
        session,
        target,
        mode,
        fdx::WindowState::DEFAULT,
        text_state,
        fdx::InvisiblesState::default(),
        fdx::ScriptPanelDisplayMode::Page,
        fdx::BeatBoardViewState::default(),
        fdx::StoryMapViewState::default(),
    )
}

/// Save using the latest desktop-reported logical native geometry. Geometry is
/// save-scoped disposable FDX view state and never enters the editing session.
pub fn save_session_with_window_state<F: FdxStorageFileSystem>(
    fs: &F,
    session: &mut EditingSession,
    target: &mut FdxSaveTarget,
    mode: FdxSaveMode,
    window_state: fdx::WindowState,
) -> Result<TransactionalSaveOutcome, TransactionalSaveError> {
    let text_state = fdx::TextState {
        scaling: 100,
        selection: session.selection(),
    };
    save_session_with_view_state(
        fs,
        session,
        target,
        mode,
        window_state,
        text_state,
        fdx::InvisiblesState::default(),
        fdx::ScriptPanelDisplayMode::Page,
        fdx::BeatBoardViewState::default(),
        fdx::StoryMapViewState::default(),
    )
}

/// Save with the editor selection and persisted whole-percent page zoom. Both
/// values are captured in the detached save candidate only.
pub fn save_session_with_view_state<F: FdxStorageFileSystem>(
    fs: &F,
    session: &mut EditingSession,
    target: &mut FdxSaveTarget,
    mode: FdxSaveMode,
    window_state: fdx::WindowState,
    text_state: fdx::TextState,
    invisibles_state: fdx::InvisiblesState,
    display_mode: fdx::ScriptPanelDisplayMode,
    beat_board_view_state: fdx::BeatBoardViewState,
    story_map_view_state: fdx::StoryMapViewState,
) -> Result<TransactionalSaveOutcome, TransactionalSaveError> {
    save_session_with_codec_and_view_state(
        fs,
        session,
        target,
        mode,
        &NativeSaveCandidateCodec,
        window_state,
        text_state,
        invisibles_state,
        display_mode,
        beat_board_view_state,
        story_map_view_state,
    )
}

trait SaveCandidateCodec {
    fn serialize(
        &self,
        project: &Project,
        context: &mut fdx::SaveContext,
    ) -> Result<PreparedFdx, TransactionalSaveError>;
    fn reread(&self, bytes: &[u8]) -> Result<Project, FdxError>;
}

struct NativeSaveCandidateCodec;

impl SaveCandidateCodec for NativeSaveCandidateCodec {
    fn serialize(
        &self,
        project: &Project,
        context: &mut fdx::SaveContext,
    ) -> Result<PreparedFdx, TransactionalSaveError> {
        let bytes = write_v6_for_transactional_save(project, context)
            .map_err(TransactionalSaveError::Codec)?;
        PreparedFdx::from_validated_bytes(bytes).map_err(|error| match &error.kind {
            FdxStorageErrorKind::InvalidFdx(codec_error) => {
                TransactionalSaveError::Codec(codec_error.clone())
            }
            _ => TransactionalSaveError::Storage(error),
        })
    }

    fn reread(&self, bytes: &[u8]) -> Result<Project, FdxError> {
        fdx::read_v6(bytes)
            .map(|document| document.project)
            .map_err(|error| {
                fdx::save_diagnostic_at(error, fdx::SaveDiagnosticCode::StorageRereadPropagation)
            })
    }
}

fn save_session_with_codec_and_view_state<F: FdxStorageFileSystem, C: SaveCandidateCodec>(
    fs: &F,
    session: &mut EditingSession,
    target: &mut FdxSaveTarget,
    mode: FdxSaveMode,
    codec: &C,
    window_state: fdx::WindowState,
    text_state: fdx::TextState,
    invisibles_state: fdx::InvisiblesState,
    display_mode: fdx::ScriptPanelDisplayMode,
    beat_board_view_state: fdx::BeatBoardViewState,
    story_map_view_state: fdx::StoryMapViewState,
) -> Result<TransactionalSaveOutcome, TransactionalSaveError> {
    let operation = match &mode {
        FdxSaveMode::Save => fdx::SaveOperation::Save,
        FdxSaveMode::SaveAs(_) | FdxSaveMode::SaveAsOverwrite(_) => fdx::SaveOperation::SaveAs,
    };
    let context = fdx::SaveContext::new(operation)
        .with_session_open_timestamp(session.session_open_timestamp().to_owned())
        .with_window_state(window_state)
        .with_text_state(text_state)
        .with_invisibles_state(invisibles_state)
        .with_display_mode(display_mode)
        .with_beat_board_view_state(beat_board_view_state)
        .with_story_map_view_state(story_map_view_state);
    save_session_with_context(fs, session, target, mode, context, codec)
}

fn save_session_with_context<F: FdxStorageFileSystem, C: SaveCandidateCodec>(
    fs: &F,
    session: &mut EditingSession,
    target: &mut FdxSaveTarget,
    mode: FdxSaveMode,
    mut context: fdx::SaveContext,
    codec: &C,
) -> Result<TransactionalSaveOutcome, TransactionalSaveError> {
    let (destination, existing_baseline, overwrite_consent) = match mode {
        FdxSaveMode::Save => {
            let path = target
                .path
                .clone()
                .ok_or(TransactionalSaveError::MissingBaseline)?;
            let baseline = target
                .baseline
                .as_ref()
                .ok_or(TransactionalSaveError::MissingBaseline)?
                .clone();
            (path, Some(baseline), false)
        }
        FdxSaveMode::SaveAs(destination) => (destination, None, false),
        FdxSaveMode::SaveAsOverwrite(destination) => (destination, None, true),
    };

    let corrected = session
        .prepare_cast_list_save_candidate()
        .map_err(TransactionalSaveError::Session)?;
    let normalized = normalize_project_runs(&corrected)
        .map_err(|error| TransactionalSaveError::Codec(map_normalization_error(error)))?;
    let normalized =
        fdx::finalize_beat_board_candidate(&normalized).map_err(TransactionalSaveError::Codec)?;
    let normalized =
        fdx::finalize_script_notes_candidate(&normalized).map_err(TransactionalSaveError::Codec)?;
    let normalized =
        fdx::finalize_story_map_candidate(&normalized).map_err(TransactionalSaveError::Codec)?;
    let prepared = codec.serialize(&normalized, &mut context)?;
    let rebased_project = codec
        .reread(&prepared.bytes)
        .map_err(TransactionalSaveError::Codec)?;
    if !same_save_projection(&normalized, &rebased_project) {
        return Err(TransactionalSaveError::Codec(
            fdx::SaveDiagnosticCode::StorageSemanticProjectionMismatch.error(),
        ));
    }
    let publishable_session = session
        .prepare_saved_rebase(&normalized, rebased_project)
        .map_err(TransactionalSaveError::Session)?;

    // The destination and all session work are now prepared. No fallible
    // application transition follows successful filesystem publication.
    let receipt = match existing_baseline.as_ref() {
        Some(baseline) => replace(fs, &destination, &prepared, baseline),
        None if overwrite_consent => save_as_overwrite(fs, &destination, &prepared),
        None => save_as(fs, &destination, &prepared),
    }
    .map_err(TransactionalSaveError::Storage)?;

    let outcome = TransactionalSaveOutcome {
        temporary_cleanup_warning: receipt.temporary_cleanup_failed,
    };
    target.path = Some(destination);
    target.baseline = Some(receipt.baseline);
    *session = publishable_session;
    Ok(outcome)
}

fn map_normalization_error(error: FormattedTextError) -> FdxError {
    match error {
        FormattedTextError::TextTooLong
        | FormattedTextError::TooManyRuns
        | FormattedTextError::TooManyRunAttributes
        | FormattedTextError::RunAttributeTooLarge => FdxError::ResourceLimit,
        _ => FdxError::InvalidValue,
    }
}

fn same_save_projection(expected: &Project, actual: &Project) -> bool {
    fn same_owner_overrides(expected: &Project, actual: &Project) -> bool {
        let expected_owned_overrides = expected
            .elements
            .iter()
            .filter(|owner| expected.direct_paragraph_overrides.contains_key(&owner.id))
            .count();
        let actual_owned_overrides = actual
            .elements
            .iter()
            .filter(|owner| actual.direct_paragraph_overrides.contains_key(&owner.id))
            .count();
        expected.elements.len() == actual.elements.len()
            && expected_owned_overrides == expected.direct_paragraph_overrides.len()
            && actual_owned_overrides == actual.direct_paragraph_overrides.len()
            && expected.elements.iter().zip(&actual.elements).all(
                |(expected_owner, actual_owner)| {
                    expected.direct_paragraph_overrides.get(&expected_owner.id)
                        == actual.direct_paragraph_overrides.get(&actual_owner.id)
                },
            )
    }

    fn same_elements(
        expected: &[std::sync::Arc<BodyOwner>],
        actual: &[std::sync::Arc<BodyOwner>],
    ) -> bool {
        expected.len() == actual.len()
            && expected.iter().zip(actual).all(|(expected, actual)| {
                expected.element_type() == actual.element_type()
                    && expected.text == actual.text
                    && if expected.runs.is_empty() {
                        actual.runs.iter().all(|run| run.attributes.is_empty())
                    } else {
                        expected.runs == actual.runs
                    }
            })
    }

    expected.element_definitions() == actual.element_definitions()
        && expected.page_layout() == actual.page_layout()
        && expected.smart_type() == actual.smart_type()
        && expected.ignored_words() == actual.ignored_words()
        && fdx::same_dialogue_continuation_projection(expected, actual)
        && same_owner_overrides(expected, actual)
        && same_title_paragraphs(&expected.title_page, &actual.title_page)
        && same_elements(&expected.elements, &actual.elements)
        && same_dual_dialogue_projection(expected, actual)
        && fdx::same_beat_board_projection(expected, actual)
        && fdx::same_story_map_projection(expected, actual)
        && fdx::same_script_notes_projection(expected, actual)
}

fn same_title_paragraphs(expected: &[TitlePageParagraph], actual: &[TitlePageParagraph]) -> bool {
    expected.len() == actual.len()
        && expected.iter().zip(actual).all(|(expected, actual)| {
            expected.element_type() == actual.element_type()
                && expected.text == actual.text
                && expected.formatting == actual.formatting
                && if expected.runs.is_empty() {
                    actual.runs.iter().all(|run| run.attributes.is_empty())
                } else {
                    expected.runs == actual.runs
                }
        })
}

fn map_body_owner_identity<'a>(
    old_project: &Project,
    old_id: &StableId,
    new_project: &'a Project,
) -> Option<&'a BodyOwner> {
    let old = old_project
        .elements
        .iter()
        .find(|owner| &owner.id == old_id)?;
    if old_project
        .elements
        .iter()
        .filter(|owner| owner.id == *old_id)
        .count()
        != 1
    {
        return None;
    }

    let stable_matches = new_project
        .elements
        .iter()
        .filter(|owner| {
            owner.id == *old_id
                && match (
                    old.source_provenance.as_ref(),
                    owner.source_provenance.as_ref(),
                ) {
                    (Some(old), Some(new)) => {
                        old.format == new.format
                            && old.section == new.section
                            && old.foreign_id == new.foreign_id
                    }
                    (Some(_), None) => false,
                    _ => true,
                }
        })
        .collect::<Vec<_>>();
    if let [owner] = stable_matches.as_slice() {
        return Some(owner);
    }

    if let Some(old_source) = old.source_provenance.as_ref() {
        if let Some(foreign_id) = old_source.foreign_id.as_deref() {
            let old_matches = old_project
                .elements
                .iter()
                .filter(|owner| {
                    owner.source_provenance.as_ref().is_some_and(|source| {
                        source.foreign_id.as_deref() == Some(foreign_id)
                            && source.format == old_source.format
                            && source.section == old_source.section
                    })
                })
                .count();
            let new_matches = new_project
                .elements
                .iter()
                .filter(|owner| {
                    owner.source_provenance.as_ref().is_some_and(|source| {
                        source.foreign_id.as_deref() == Some(foreign_id)
                            && source.format == old_source.format
                            && source.section == old_source.section
                    })
                })
                .collect::<Vec<_>>();
            if old_matches == 1 {
                if let [owner] = new_matches.as_slice() {
                    return Some(owner);
                }
            }
            // A repeated foreign ID is not an owner key. Continue only to the
            // established exact-content-unique fallback below; repeated text
            // remains ambiguous and returns None there.
        }
    }

    // The final fallback is deliberately content-unique rather than positional
    // or Type-dependent. It can disambiguate changed/repeated foreign IDs only
    // when the exact authored content is unique on both sides.
    let mut old_matches = old_project
        .elements
        .iter()
        .filter(|owner| owner.text == old.text);
    let old_match = old_matches.next()?;
    if old_matches.next().is_some() || old_match.id != old.id {
        return None;
    }
    let mut new_matches = new_project
        .elements
        .iter()
        .filter(|owner| owner.text == old.text);
    let owner = new_matches.next()?;
    if new_matches.next().is_some() {
        return None;
    }
    Some(owner.as_ref())
}

impl EditingSession {
    pub(crate) fn prepare_cast_list_save_candidate(&self) -> Result<Project, EditError> {
        cast_list::prepare_save_candidate(self.project()).map_err(EditError::CastList)
    }

    pub(crate) fn prepare_saved_rebase(
        &self,
        candidate: &Project,
        mut project: Project,
    ) -> Result<Self, EditError> {
        project.validate()?;
        // The caller has already verified the candidate and reread projection.
        // Resolve using allocated candidate identities, never reread positions.
        // Card selection maps through the same durable correspondence used by
        // the verified writer candidate and reread.
        let beat_rebase = BeatIdentityRebase::new(candidate, &project)?;
        let script_note_rebase = ScriptNoteIdentityRebase::new(candidate, &project)?;
        let script_note_selection =
            script_note_rebase.map_selection(candidate, &project, &self.script_note_selection)?;
        let beat_selection = match &self.beat_selection {
            crate::editing::BeatSelection::None => crate::editing::BeatSelection::None,
            crate::editing::BeatSelection::Card { card } => crate::editing::BeatSelection::Card {
                card: beat_rebase
                    .card_for_candidate_id(card)
                    .ok_or(EditError::InvalidSelection)?
                    .id
                    .clone(),
            },
            crate::editing::BeatSelection::Text {
                card,
                field,
                anchor,
                focus,
            } => {
                let old_card = candidate
                    .beat_board()
                    .cards
                    .iter()
                    .find(|item| &item.id == card)
                    .ok_or(EditError::InvalidSelection)?;
                let new_card = beat_rebase
                    .card_for_candidate_id(card)
                    .ok_or(EditError::InvalidSelection)?;
                let map_position = |position: crate::editing::BeatTextPosition| -> Result<crate::editing::BeatTextPosition, EditError> {
                    match field {
                        crate::editing::BeatTextField::Title => Ok(crate::editing::BeatTextPosition { paragraph: 0,
                            offset: crate::editing::clamp_beat_text_offset(&new_card.title, position.offset) }),
                        crate::editing::BeatTextField::Body => {
                            let old_paragraph = old_card.paragraphs.get(position.paragraph).ok_or(EditError::InvalidSelection)?;
                            let mapped = if old_paragraph.foreign_id.is_some() {
                                let (mapped_card, paragraph) = beat_rebase.paragraph_for_candidate_id(&old_paragraph.id).ok_or(EditError::InvalidSelection)?;
                                if mapped_card.foreign_id != new_card.foreign_id { return Err(EditError::InvalidSelection); }
                                paragraph
                            } else {
                                crate::editing::map_idless_beat_paragraph(candidate.beat_board(), project.beat_board(),
                                    &old_card.foreign_id, &old_paragraph.id)?
                            };
                            let paragraph = new_card.paragraphs.iter().position(|item| item.id == mapped.id).ok_or(EditError::InvalidSelection)?;
                            Ok(crate::editing::BeatTextPosition { paragraph, offset: crate::editing::clamp_beat_text_offset(&mapped.text, position.offset) })
                        }
                    }
                };
                crate::editing::BeatSelection::Text {
                    card: new_card.id.clone(),
                    field: *field,
                    anchor: map_position(*anchor)?,
                    focus: map_position(*focus)?,
                }
            }
        };
        project.share_unchanged_body_owners_from(self.project());
        // FDX deliberately keeps Alts on non-Dialogue owners opaque. Preserve
        // the dormant semantic value through this owner-based reread rebase.
        for old_owner in candidate.elements.iter().filter(|owner| {
            owner.dialogue_alternatives.is_some()
                && !candidate
                    .element_semantics(&owner.element_type())
                    .is_some_and(|semantics| semantics.capabilities().dialogue)
        }) {
            let mapped_id = map_body_owner_identity(candidate, &old_owner.id, &project)
                .ok_or(EditError::InvalidSelection)?
                .id
                .clone();
            let Some(index) = project
                .elements
                .iter()
                .position(|owner| owner.id == mapped_id)
            else {
                return Err(EditError::InvalidSelection);
            };
            BodyOwner::update(&mut project.elements[index], |owner| {
                owner.dialogue_alternatives = old_owner.dialogue_alternatives.clone();
            });
        }
        if let Some(preservation) = project.preservation.as_mut() {
            preservation.rebuild_indexes();
        }
        let mut rebased = self.clone();
        let selection = map_selection_to_project(self.selection, self.project(), &project)
            .ok_or(EditError::InvalidSelection)?;
        let title_selection =
            map_title_selection_to_project(self.title_selection, self.project(), &project);
        let generated_parentheticals = self
            .generated_parentheticals
            .iter()
            .filter_map(|old_id| {
                let old = self
                    .project()
                    .elements
                    .iter()
                    .find(|owner| owner.id.as_str() == old_id)?;
                let old_is_parenthetical = self
                    .project()
                    .element_semantics(&old.element_type())
                    .is_some_and(|semantics| semantics.capabilities().parenthetical);
                if !old_is_parenthetical || old.text != "()" {
                    return None;
                }
                let new = map_body_owner_identity(self.project(), &old.id, &project)?;
                let new_is_parenthetical = project
                    .element_semantics(&new.element_type())
                    .is_some_and(|semantics| semantics.capabilities().parenthetical);
                (new_is_parenthetical && new.text == "()").then(|| new.id.as_str().to_owned())
            })
            .collect();

        rebased.project = project.clone();
        rebased.refresh_layout_inputs_from_project();
        rebased.clean_project = project;
        rebased.selection = selection;
        rebased.title_selection = title_selection;
        rebased.beat_selection = beat_selection;
        rebased.script_note_selection = script_note_selection;
        rebased.generated_parentheticals = generated_parentheticals;
        rebased.dirty = false;
        rebased.reset_derived_after_saved_rebase();
        // Saving changes the preservation baseline and therefore invalidates
        // render caches even when the visible semantic text did not change.
        rebased.revision = rebased.revision.saturating_add(1);
        rebased.mark_mutated();
        rebased.validate()?;
        Ok(rebased)
    }
}

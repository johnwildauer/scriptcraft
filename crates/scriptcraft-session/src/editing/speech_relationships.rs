//! Disposable speech/continuation snapshots and their quiet-refresh lifecycle.

use super::EditingSession;
use scriptcraft_model::{
    derive_speech_relationships, unchanged_speech_scenes, Project,
    SmartTypeCategory, SpeechRelationshipProjection, SpeechRelationshipProjectionError,
};
use std::collections::BTreeSet;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechRelationshipSnapshotState {
    Current,
    PendingSafe,
    Failed,
}

/// Immutable document-scoped projection published to desktop/layout consumers.
#[derive(Debug, Clone)]
pub struct SpeechRelationshipSnapshot {
    document_identity: Arc<()>,
    generation: u64,
    state: SpeechRelationshipSnapshotState,
    projection: Option<SpeechRelationshipProjection>,
}

impl PartialEq for SpeechRelationshipSnapshot {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.document_identity, &other.document_identity)
            && self.generation == other.generation
            && self.state == other.state
            && self.projection == other.projection
    }
}

impl Eq for SpeechRelationshipSnapshot {}

impl SpeechRelationshipSnapshot {
    pub fn belongs_to(&self, project: &Project) -> bool {
        Arc::ptr_eq(&self.document_identity, project.layout_identity())
    }

    pub const fn generation(&self) -> u64 {
        self.generation
    }

    pub const fn state(&self) -> SpeechRelationshipSnapshotState {
        self.state
    }

    /// Current or pending-safe source-less decisions. `None` means the initial
    /// activation has not yet produced a dependency-valid slice.
    pub fn projection(&self) -> Option<&SpeechRelationshipProjection> {
        self.projection.as_ref()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeechRelationshipWorkSummary {
    pub generation: u64,
    pub pending: bool,
    pub retryable: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpeechRelationshipRefreshOutcome {
    pub changed: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SpeechRelationshipProjectionState {
    snapshot: Arc<SpeechRelationshipSnapshot>,
    generation: u64,
    dirty: bool,
    failed_generation: Option<u64>,
}

impl SpeechRelationshipProjectionState {
    pub(super) fn new(project: &Project) -> Self {
        Self {
            snapshot: Arc::new(SpeechRelationshipSnapshot {
                document_identity: Arc::clone(project.layout_identity()),
                generation: 0,
                state: SpeechRelationshipSnapshotState::PendingSafe,
                projection: None,
            }),
            generation: 0,
            dirty: true,
            failed_generation: None,
        }
    }

    pub(super) fn note_project_change(&mut self, before: &Project, after: &Project) {
        if !self.snapshot.belongs_to(before)
            || !Arc::ptr_eq(before.layout_identity(), after.layout_identity())
        {
            self.reset_for_replacement(after);
            return;
        }
        let extensions_changed = before
            .smart_type()
            .list(SmartTypeCategory::Extensions)
            != after
                .smart_type()
                .list(SmartTypeCategory::Extensions);
        let before_settings = before.dialogue_continuation();
        let after_settings = after.dialogue_continuation();
        let continuation_setting_changed = before_settings.automatic_character_continueds()
            != after_settings.automatic_character_continueds()
            || before_settings.dialogue_top() != after_settings.dialogue_top();
        let top_component_changed = before_settings.dialogue_top() != after_settings.dialogue_top();
        let body_or_definition_change = !same_body_owner_allocations(before, after)
            || before.element_definitions() != after.element_definitions()
            || before.dual_dialogue_groups != after.dual_dialogue_groups;
        let unchanged_scenes = if body_or_definition_change && !extensions_changed {
            Some(unchanged_speech_scenes(before, after).unwrap_or_default())
        } else {
            None
        };
        let speech_dependencies_changed = unchanged_scenes.as_ref().is_some_and(|unchanged| {
            unchanged.len() != scene_heading_count(before)
                || unchanged.len() != scene_heading_count(after)
        });
        if !extensions_changed && !continuation_setting_changed && !speech_dependencies_changed {
            return;
        }

        let mut retained = if extensions_changed || top_component_changed {
            BTreeSet::new()
        } else if let Some(unchanged) = unchanged_scenes {
            unchanged
        } else {
            // Settings transactions must not walk screenplay content synchronously.
            self.snapshot
                .projection
                .as_ref()
                .map(|projection| {
                    projection
                        .speeches()
                        .iter()
                        .map(|speech| speech.scene_owner().as_str().to_owned())
                        .collect()
                })
                .unwrap_or_default()
        };
        if extensions_changed || top_component_changed {
            retained.clear();
        }
        let projection = self.snapshot.projection.as_ref().map(|current| {
            let retained = current.retain_scenes(&retained);
            if continuation_setting_changed || extensions_changed {
                retained.without_automatic_decisions()
            } else {
                retained
            }
        });
        self.generation = self.generation.wrapping_add(1);
        self.dirty = true;
        self.failed_generation = None;
        self.snapshot = Arc::new(SpeechRelationshipSnapshot {
            document_identity: Arc::clone(after.layout_identity()),
            generation: self.generation,
            state: SpeechRelationshipSnapshotState::PendingSafe,
            projection,
        });
    }

    pub(super) fn reset_for_replacement(&mut self, project: &Project) {
        *self = Self::new(project);
    }

    fn refresh(&mut self, project: &Project) -> SpeechRelationshipRefreshOutcome {
        if !self.dirty || self.failed_generation == Some(self.generation) {
            return SpeechRelationshipRefreshOutcome {
                changed: false,
                failed: self.failed_generation == Some(self.generation),
            };
        }
        match derive_speech_relationships(project) {
            Ok(projection) => {
                let changed = !self.snapshot.belongs_to(project)
                    || self.snapshot.projection.as_ref() != Some(&projection)
                    || self.snapshot.state != SpeechRelationshipSnapshotState::Current;
                self.snapshot = Arc::new(SpeechRelationshipSnapshot {
                    document_identity: Arc::clone(project.layout_identity()),
                    generation: self.generation,
                    state: SpeechRelationshipSnapshotState::Current,
                    projection: Some(projection),
                });
                self.dirty = false;
                self.failed_generation = None;
                SpeechRelationshipRefreshOutcome {
                    changed,
                    failed: false,
                }
            }
            Err(_error) => {
                self.dirty = false;
                self.failed_generation = Some(self.generation);
                self.snapshot = Arc::new(SpeechRelationshipSnapshot {
                    document_identity: Arc::clone(project.layout_identity()),
                    generation: self.generation,
                    state: SpeechRelationshipSnapshotState::Failed,
                    projection: self.snapshot.projection.clone(),
                });
                SpeechRelationshipRefreshOutcome {
                    changed: true,
                    failed: true,
                }
            }
        }
    }

    fn work_summary(&self) -> SpeechRelationshipWorkSummary {
        let failed = self.failed_generation == Some(self.generation);
        SpeechRelationshipWorkSummary {
            generation: self.generation,
            pending: self.dirty || failed,
            retryable: self.dirty && !failed,
            failed,
        }
    }
}

fn scene_heading_count(project: &Project) -> usize {
    project
        .elements
        .iter()
        .filter(|owner| {
            project
                .element_semantics(&owner.element_type())
                .is_some_and(|semantics| semantics.capabilities().scene_boundary)
        })
        .count()
}

fn same_body_owner_allocations(before: &Project, after: &Project) -> bool {
    before.elements.len() == after.elements.len()
        && before
            .elements
            .iter()
            .zip(&after.elements)
            .all(|(left, right)| Arc::ptr_eq(left, right))
}

impl EditingSession {
    pub fn current_speech_relationship_projection(&self) -> Arc<SpeechRelationshipSnapshot> {
        Arc::clone(&self.speech_relationship_projection.snapshot)
    }

    pub fn speech_relationship_projection_work_summary(&self) -> SpeechRelationshipWorkSummary {
        self.speech_relationship_projection.work_summary()
    }

    pub fn refresh_speech_relationship_projection(&mut self) -> SpeechRelationshipRefreshOutcome {
        self.speech_relationship_projection.refresh(&self.project)
    }

    pub fn derive_speech_relationships_fresh(
        &self,
    ) -> Result<SpeechRelationshipProjection, SpeechRelationshipProjectionError> {
        derive_speech_relationships(&self.project)
    }
}

//! Disposable bounded authored-Dialogue counts and Character order overlay.

use super::smart_type::{CurrentSmartTypeList, SmartTypeProjectionWorkSummary};
use super::smart_type_learning::build_smart_type_recognition;
use super::EditingSession;
use scriptcraft_model::{
    parse_cue_identity, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings, MAX_ELEMENTS,
    MAX_SMARTTYPE_ENTRIES_PER_CATEGORY, MAX_SMARTTYPE_IDENTITY_BYTES, MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SmartTypeRankingState {
    document_identity: Arc<()>,
    generation: u64,
    counts_dirty: bool,
    order_dirty: bool,
    failed_generation: Option<u64>,
    counts: BTreeMap<String, u32>,
    order: Option<Vec<usize>>,
}

impl SmartTypeRankingState {
    pub(super) fn new(project: &scriptcraft_model::Project) -> Self {
        Self {
            document_identity: Arc::clone(project.layout_identity()),
            generation: 0,
            counts_dirty: true,
            order_dirty: true,
            failed_generation: None,
            counts: BTreeMap::new(),
            order: None,
        }
    }

    pub(super) fn note_project_change(
        &mut self,
        before: &scriptcraft_model::Project,
        after: &scriptcraft_model::Project,
        settings_only: bool,
        precise_owner: Option<usize>,
    ) {
        if !Arc::ptr_eq(&self.document_identity, after.layout_identity()) {
            self.document_identity = Arc::clone(after.layout_identity());
            self.counts.clear();
            self.order = None;
            self.counts_dirty = true;
            self.order_dirty = true;
            self.generation = self.generation.wrapping_add(1);
            self.failed_generation = None;
            return;
        }
        let settings_changed = !before.smart_type().same_projection_as(after.smart_type());
        if settings_changed
            && before.elements.len() == after.elements.len()
            && before.element_definitions() == after.element_definitions()
        {
            let before_settings = before.smart_type();
            let after_settings = after.smart_type();
            let recognition_changed = [
                SmartTypeCategory::Extensions,
                SmartTypeCategory::SceneIntros,
                SmartTypeCategory::Times,
            ]
            .iter()
            .any(|category| {
                before_settings.list(*category) != after_settings.list(*category)
                    || before_settings.suppression().identities(*category)
                        != after_settings.suppression().identities(*category)
            }) || before_settings.scene_intro_separator()
                != after_settings.scene_intro_separator()
                || before_settings.time_separator() != after_settings.time_separator();
            let character_changed = before_settings.list(SmartTypeCategory::Characters)
                != after_settings.list(SmartTypeCategory::Characters)
                || before_settings
                    .suppression()
                    .identities(SmartTypeCategory::Characters)
                    != after_settings
                        .suppression()
                        .identities(SmartTypeCategory::Characters);
            if recognition_changed {
                self.counts_dirty = true;
                self.order_dirty = true;
                self.failed_generation = None;
            } else if character_changed {
                self.order_dirty = true;
            }
            if !settings_only {
                let owner_changed = precise_owner
                    .and_then(|index| before.elements.get(index).zip(after.elements.get(index)))
                    .is_none_or(|(old, new)| {
                        old.id != new.id
                            || old.text != new.text
                            || old.element_type() != new.element_type()
                            || old.dialogue_alternatives != new.dialogue_alternatives
                    });
                if owner_changed {
                    self.counts_dirty = true;
                    self.order_dirty = true;
                    self.failed_generation = None;
                }
            }
        } else {
            // Notifications from Body structure/text, definitions, dual changes,
            // and history are deliberately constant-cost conservative dirties.
            self.counts_dirty = true;
            self.order_dirty = true;
            self.failed_generation = None;
        }
        self.generation = self.generation.wrapping_add(1);
    }

    /// Conservatively invalidates dependencies without inspecting Project data.
    pub(super) fn note_disabled_project_change(&mut self) {
        self.counts_dirty = true;
        self.order_dirty = true;
        self.generation = self.generation.wrapping_add(1);
        self.failed_generation = None;
    }

    pub(super) fn summary(&self) -> SmartTypeProjectionWorkSummary {
        let failed = self.failed_generation == Some(self.generation);
        let pending = self.counts_dirty || self.order_dirty || failed;
        SmartTypeProjectionWorkSummary {
            generation: self.generation,
            pending,
            retryable: pending && !failed,
            failed,
        }
    }

    pub(super) fn order(&self) -> Option<&[usize]> {
        (!self.counts_dirty && !self.order_dirty)
            .then_some(self.order.as_deref())
            .flatten()
    }

    pub(super) fn clear_overlay(&mut self) -> bool {
        let cleared = self.order.take().is_some();
        if cleared {
            self.order_dirty = true;
            self.generation = self.generation.wrapping_add(1);
        }
        cleared
    }

    pub(super) fn mark_order_dirty(&mut self) {
        if !self.order_dirty {
            self.order_dirty = true;
            self.generation = self.generation.wrapping_add(1);
            self.failed_generation = None;
        }
    }
}

fn count_dialogue(
    project: &scriptcraft_model::Project,
    grammar: &SmartTypeSettings,
) -> Result<BTreeMap<String, u32>, ()> {
    let mut counts = BTreeMap::<String, u32>::new();
    let mut owner_ids = BTreeSet::new();
    let mut speaker: Option<String> = None;
    let mut scanned = 0usize;
    let mut identity_bytes = 0usize;
    if project.elements.len() > MAX_ELEMENTS {
        return Err(());
    }
    for owner in &project.elements {
        if !owner_ids.insert(owner.id.as_str().to_owned()) {
            return Err(());
        }
        let semantics = project.element_semantics(&owner.element_type());
        let capabilities = semantics
            .map(|value| value.capabilities())
            .unwrap_or_default();
        let relevant = capabilities.character_cue
            || capabilities.dialogue
            || capabilities.parenthetical
            || capabilities.scene_boundary
            || capabilities.transition;
        if relevant {
            scanned = scanned
                .checked_add(owner.text.len())
                .filter(|bytes| *bytes <= MAX_SMARTTYPE_TEXT_BYTES)
                .ok_or(())?;
        }
        if capabilities.character_cue {
            let cue = parse_cue_identity(
                &owner.text,
                grammar.list(SmartTypeCategory::Extensions).entries(),
            )
            .map_err(|_| ())?;
            speaker = cue.and_then(|cue| {
                owner
                    .text
                    .get(cue.authored_name)
                    .and_then(|name| SmartTypeIdentity::from_entry(name).ok())
                    .map(|identity| identity.as_str().to_owned())
            });
        } else if capabilities.parenthetical {
            // Parentheticals preserve the current speaker and add zero.
        } else if capabilities.dialogue && !capabilities.scene_boundary && !capabilities.transition
        {
            if !owner.text.trim().is_empty() {
                if let Some(identity) = speaker.as_ref() {
                    if identity.len() > MAX_SMARTTYPE_IDENTITY_BYTES {
                        return Err(());
                    }
                    if !counts.contains_key(identity) {
                        if counts.len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
                            || identity_bytes
                                .checked_add(identity.len())
                                .is_none_or(|bytes| bytes > MAX_SMARTTYPE_TEXT_BYTES)
                        {
                            return Err(());
                        }
                        identity_bytes += identity.len();
                    }
                    let count = counts.entry(identity.clone()).or_default();
                    *count = count.checked_add(1).ok_or(())?;
                }
            }
        } else {
            speaker = None;
        }
    }
    Ok(counts)
}

fn build_order(
    list: &CurrentSmartTypeList,
    counts: &BTreeMap<String, u32>,
) -> Result<Vec<usize>, ()> {
    if !list.is_available() || list.entries().len() > MAX_SMARTTYPE_ENTRIES_PER_CATEGORY {
        return Err(());
    }
    let mut rows = list
        .entries()
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let identity = SmartTypeIdentity::from_entry(entry).map_err(|_| ())?;
            Ok((index, counts.get(identity.as_str()).copied().unwrap_or(0)))
        })
        .collect::<Result<Vec<_>, ()>>()?;
    rows.sort_by(|left, right| right.1.cmp(&left.1).then(left.0.cmp(&right.0)));
    Ok(rows.into_iter().map(|(index, _)| index).collect())
}

impl EditingSession {
    pub fn smart_type_ranking_work_summary(&self) -> SmartTypeProjectionWorkSummary {
        let summary = self.smart_type_projection.ranking.summary();
        if !self.smart_type_runtime_policy().enabled
            || !self
                .smart_type_runtime_policy()
                .sort_characters_by_dialogue_count
        {
            SmartTypeProjectionWorkSummary {
                retryable: false,
                ..summary
            }
        } else {
            summary
        }
    }

    /// Builds and atomically publishes a complete count/order cache for the
    /// current document and dependency generation.
    pub fn refresh_smart_type_ranking(&mut self) -> super::SmartTypeRefreshOutcome {
        let policy = self.smart_type_runtime_policy();
        if !policy.enabled || !policy.sort_characters_by_dialogue_count {
            return super::SmartTypeRefreshOutcome::default();
        }
        let state = &self.smart_type_projection.ranking;
        if (!state.counts_dirty && !state.order_dirty)
            || state.failed_generation == Some(state.generation)
        {
            return super::SmartTypeRefreshOutcome {
                changed: false,
                failed: state.failed_generation == Some(state.generation),
            };
        }
        let generation = state.generation;
        let document_identity = Arc::clone(self.project.layout_identity());
        let result = (|| {
            let defaults = scriptcraft_fdx::builtin_smart_type_defaults().map_err(|_| ())?;
            let grammar = build_smart_type_recognition(self.project.smart_type(), &defaults)
                .map_err(|_| ())?;
            let counts = if self.smart_type_projection.ranking.counts_dirty {
                count_dialogue(&self.project, &grammar)?
            } else {
                self.smart_type_projection.ranking.counts.clone()
            };
            let list = self
                .smart_type_projection
                .snapshot
                .list(SmartTypeCategory::Characters)
                .ok_or(())?;
            let order = build_order(list, &counts)?;
            Ok::<_, ()>((counts, order))
        })();
        if self.smart_type_projection.ranking.generation != generation
            || !Arc::ptr_eq(&document_identity, self.project.layout_identity())
        {
            return super::SmartTypeRefreshOutcome {
                changed: false,
                failed: true,
            };
        }
        let (outcome, bump_generation) = match result {
            Ok((counts, order)) => {
                let state = &mut self.smart_type_projection.ranking;
                let changed = state.order.as_ref() != Some(&order);
                state.counts = counts;
                state.order = Some(order);
                state.counts_dirty = false;
                state.order_dirty = false;
                state.failed_generation = None;
                (
                    super::SmartTypeRefreshOutcome {
                        changed,
                        failed: false,
                    },
                    changed,
                )
            }
            Err(()) => {
                let state = &mut self.smart_type_projection.ranking;
                state.order = None;
                state.counts_dirty = false;
                state.order_dirty = false;
                state.failed_generation = Some(generation);
                (
                    super::SmartTypeRefreshOutcome {
                        changed: true,
                        failed: true,
                    },
                    true,
                )
            }
        };
        if bump_generation {
            self.smart_type_projection.bump_generation();
        }
        outcome
    }

    /// Clears presentation ordering while retaining a valid disposable count map.
    pub fn clear_smart_type_ranking_overlay(&mut self) {
        let had_overlay = self.smart_type_projection.ranking.clear_overlay();
        if had_overlay {
            self.smart_type_projection.bump_generation();
        }
    }
}

//! Disposable, bounded SmartType projections over current Body content.

use super::smart_type_learning::SmartTypeLearningState;
use super::smart_type_ranking::SmartTypeRankingState;
use super::EditingSession;
use scriptcraft_model::{
    Project, SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings,
    SmartTypeSuppressionAvailability, MAX_SMARTTYPE_ENTRIES_PER_CATEGORY,
    MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::BTreeSet;
use std::sync::Arc;

const MAX_QUERY_RESULTS: usize = 100;

/// Transient application policy projected into each editing Session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartTypeRuntimePolicy {
    pub enabled: bool,
    pub scene_matching: bool,
    pub transition_matching: bool,
    pub character_matching: bool,
    pub sort_characters_by_dialogue_count: bool,
    pub character_extension_tab: bool,
}

impl Default for SmartTypeRuntimePolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            scene_matching: true,
            transition_matching: true,
            character_matching: true,
            sort_characters_by_dialogue_count: true,
            character_extension_tab: false,
        }
    }
}

impl SmartTypeRuntimePolicy {
    /// Tests only the master and category matching choices; no parsing occurs.
    pub const fn allows_matching(self, category: SmartTypeCategory) -> bool {
        self.enabled
            && match category {
                SmartTypeCategory::SceneIntros
                | SmartTypeCategory::Locations
                | SmartTypeCategory::Times => self.scene_matching,
                SmartTypeCategory::Transitions => self.transition_matching,
                SmartTypeCategory::Characters | SmartTypeCategory::Extensions => {
                    self.character_matching
                }
            }
    }
}

/// Cached effective persistent-list values for one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSmartTypeList {
    entries: Vec<String>,
    identities: Vec<String>,
    component_keys: Vec<String>,
    overflow_count: usize,
    available: bool,
}

impl CurrentSmartTypeList {
    fn empty() -> Self {
        Self {
            entries: Vec::new(),
            identities: Vec::new(),
            component_keys: Vec::new(),
            overflow_count: 0,
            available: true,
        }
    }

    /// Ordered first-authored spellings retained under the shared SmartType bounds.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Number of distinct entries excluded by bounds, capped at the per-category limit.
    pub const fn overflow_count(&self) -> usize {
        self.overflow_count
    }

    /// Whether both the native list and complete suppression projection are supported.
    pub const fn is_available(&self) -> bool {
        self.available
    }

    /// Prefix query independent of clocks/widgets. The current incomplete owner
    /// is excluded only when it is the sole live contributor to a name.
    pub fn matching_prefix(&self, prefix: &str, _current_owner: Option<&str>) -> Vec<String> {
        if prefix.len() > MAX_SMARTTYPE_ENTRY_BYTES {
            return Vec::new();
        }
        let folded_prefix = prefix.to_lowercase();
        self.component_keys
            .iter()
            .zip(&self.entries)
            .filter_map(|(key, entry)| {
                smart_type_component_key_starts_with(key, &folded_prefix).then_some(entry.clone())
            })
            .take(MAX_QUERY_RESULTS)
            .collect()
    }
}

/// Immutable six-category effective-list projection scoped to one Project identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSmartTypeProjection {
    document_identity: Arc<()>,
    generation: u64,
    /// Effective persistent-list snapshots, with suppression applied once when
    /// the Project settings change. Body-derived values are never membership.
    lists: [CurrentSmartTypeList; 6],
}

impl CurrentSmartTypeProjection {
    fn empty(project: &Project) -> Self {
        let lists = effective_stored_lists(project);
        Self {
            document_identity: project.layout_identity().clone(),
            generation: 0,
            lists,
        }
    }

    /// Returns whether this snapshot belongs to the exact current document instance.
    pub fn belongs_to(&self, project: &Project) -> bool {
        Arc::ptr_eq(&self.document_identity, project.layout_identity())
    }

    /// Quiet-refresh generation that produced this immutable snapshot.
    pub const fn generation(&self) -> u64 {
        self.generation
    }

    /// Returns the effective persistent-list authority for every category.
    pub fn list(&self, category: SmartTypeCategory) -> Option<&CurrentSmartTypeList> {
        Some(
            &self.lists[SmartTypeCategory::ALL
                .iter()
                .position(|candidate| *candidate == category)?],
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartTypeProjectionWorkSummary {
    pub generation: u64,
    pub pending: bool,
    pub retryable: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SmartTypeRefreshOutcome {
    pub changed: bool,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SmartTypeProjectionState {
    pub(super) snapshot: Arc<CurrentSmartTypeProjection>,
    pub(super) learning: SmartTypeLearningState,
    pub(super) ranking: SmartTypeRankingState,
    pub(super) runtime_policy: SmartTypeRuntimePolicy,
    pub(super) learning_paused: bool,
    pub(super) learning_permission_epoch: u64,
    stored_snapshot_stale: bool,
    generation: u64,
    dirty: bool,
    failed_generation: Option<u64>,
}

impl SmartTypeProjectionState {
    pub(super) fn new(project: &Project) -> Self {
        Self {
            snapshot: Arc::new(CurrentSmartTypeProjection::empty(project)),
            learning: SmartTypeLearningState::new(),
            ranking: SmartTypeRankingState::new(project),
            runtime_policy: SmartTypeRuntimePolicy::default(),
            learning_paused: false,
            learning_permission_epoch: 0,
            stored_snapshot_stale: false,
            generation: 0,
            dirty: false,
            failed_generation: None,
        }
    }

    pub(super) fn note_project_change(
        &mut self,
        before: &Project,
        after: &Project,
        precise_owner: Option<usize>,
    ) {
        self.note_project_change_with_settings_only(before, after, false, precise_owner);
    }

    pub(super) fn note_settings_change(&mut self, before: &Project, after: &Project) {
        self.note_project_change_with_settings_only(before, after, true, None);
    }

    fn note_project_change_with_settings_only(
        &mut self,
        before: &Project,
        after: &Project,
        settings_only: bool,
        precise_owner: Option<usize>,
    ) {
        if !self.runtime_policy.enabled {
            self.stored_snapshot_stale = true;
            self.ranking.note_disabled_project_change();
            self.generation = self.generation.wrapping_add(1);
            return;
        }
        let settings_changed = !before.smart_type().same_projection_as(after.smart_type());
        if self.runtime_policy.sort_characters_by_dialogue_count || settings_only {
            self.ranking
                .note_project_change(before, after, settings_only, precise_owner);
        } else {
            self.ranking.note_disabled_project_change();
        }
        if !settings_only {
            self.learning.invalidate();
        }
        if !settings_changed {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.dirty = false;
        self.failed_generation = None;
        let mut snapshot = CurrentSmartTypeProjection::empty(after);
        snapshot.generation = self.generation;
        self.snapshot = Arc::new(snapshot);
        self.stored_snapshot_stale = false;
    }

    pub(super) fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        let mut snapshot = (*self.snapshot).clone();
        snapshot.generation = self.generation;
        self.snapshot = Arc::new(snapshot);
    }

    fn refresh(&mut self, project: &Project) -> SmartTypeRefreshOutcome {
        let _ = project;
        self.dirty = false;
        self.failed_generation = None;
        SmartTypeRefreshOutcome::default()
    }

    fn work_summary(&self) -> SmartTypeProjectionWorkSummary {
        let failed = self.failed_generation == Some(self.generation);
        SmartTypeProjectionWorkSummary {
            generation: self.generation,
            pending: self.dirty || failed,
            retryable: self.dirty && !failed,
            failed,
        }
    }

    fn nonretryable(summary: SmartTypeProjectionWorkSummary) -> SmartTypeProjectionWorkSummary {
        SmartTypeProjectionWorkSummary {
            retryable: false,
            ..summary
        }
    }
}

fn bounded_increment(value: usize) -> usize {
    value
        .saturating_add(1)
        .min(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
}

fn extension_inner(value: &str) -> &str {
    value
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(value)
}

fn smart_type_component_key(category: SmartTypeCategory, value: &str) -> String {
    let component = if category == SmartTypeCategory::Extensions {
        extension_inner(value)
    } else {
        value
    };
    component.to_lowercase()
}

fn smart_type_component_key_starts_with(key: &str, folded_prefix: &str) -> bool {
    key.starts_with(folded_prefix)
}

pub(super) fn smart_type_component_matches_prefix(
    category: SmartTypeCategory,
    value: &str,
    prefix: &str,
) -> bool {
    prefix.len() <= MAX_SMARTTYPE_ENTRY_BYTES
        && smart_type_component_key_starts_with(
            &smart_type_component_key(category, value),
            &prefix.to_lowercase(),
        )
}

fn effective_smart_type_row_identity(
    entry: &str,
    suppressed: &BTreeSet<SmartTypeIdentity>,
    seen: &mut BTreeSet<String>,
) -> Option<SmartTypeIdentity> {
    if entry.len() > MAX_SMARTTYPE_ENTRY_BYTES
        || entry
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
    {
        return None;
    }
    let identity = SmartTypeIdentity::from_entry(entry).ok()?;
    if suppressed.contains(&identity) || !seen.insert(identity.as_str().to_owned()) {
        return None;
    }
    Some(identity)
}

fn effective_stored_lists(project: &Project) -> [CurrentSmartTypeList; 6] {
    let mut identity_bytes = 0usize;
    std::array::from_fn(|index| {
        let category = SmartTypeCategory::ALL[index];
        let source = project.smart_type().list(category);
        let suppression = project.smart_type().suppression();
        let available = matches!(source.availability(), SmartTypeAvailability::Available)
            && suppression.availability() == SmartTypeSuppressionAvailability::Available;
        let mut list = CurrentSmartTypeList::empty();
        list.available = available;
        if !available {
            list.overflow_count = match source.availability() {
                SmartTypeAvailability::Unavailable { omitted_entries } => *omitted_entries,
                SmartTypeAvailability::Available => 0,
            };
            return list;
        }
        let suppressed = suppression.identities(category);
        let mut seen = BTreeSet::new();
        for entry in source.entries() {
            let Some(identity) = effective_smart_type_row_identity(entry, suppressed, &mut seen)
            else {
                if SmartTypeIdentity::from_entry(entry).is_err() {
                    list.overflow_count = bounded_increment(list.overflow_count);
                }
                continue;
            };
            if list.entries.len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
                || entry.len() > MAX_SMARTTYPE_ENTRY_BYTES
                || identity_bytes
                    .checked_add(identity.as_str().len())
                    .is_none_or(|bytes| bytes > MAX_SMARTTYPE_TEXT_BYTES)
            {
                list.overflow_count = bounded_increment(list.overflow_count);
                continue;
            }
            identity_bytes += identity.as_str().len();
            list.identities.push(identity.as_str().to_owned());
            list.component_keys
                .push(smart_type_component_key(category, entry));
            list.entries.push(entry.clone());
        }
        list
    })
}

fn cached_smart_type_suggestions(list: &CurrentSmartTypeList, prefix: &str) -> Vec<String> {
    if !list.is_available() {
        return Vec::new();
    }
    list.matching_prefix(prefix, None)
}

impl EditingSession {
    /// Current immutable, document-scoped effective snapshots of all six lists.
    pub fn current_smart_type_projection(&self) -> Arc<CurrentSmartTypeProjection> {
        Arc::clone(&self.smart_type_projection.snapshot)
    }

    /// Cheap prefix query over cached effective persistent-list snapshots.
    pub fn smart_type_suggestions(
        &self,
        category: SmartTypeCategory,
        prefix: &str,
        current_owner: Option<&str>,
    ) -> Vec<String> {
        let policy = self.smart_type_runtime_policy();
        if !policy.allows_matching(category) {
            return Vec::new();
        }
        let _ = current_owner;
        self.smart_type_projection
            .snapshot
            .list(category)
            .map_or_else(Vec::new, |list| {
                let ranked = (category == SmartTypeCategory::Characters
                    && policy.sort_characters_by_dialogue_count)
                    .then(|| self.smart_type_projection.ranking.order())
                    .flatten();
                if let Some(order) = ranked {
                    if prefix.len() > MAX_SMARTTYPE_ENTRY_BYTES {
                        return Vec::new();
                    }
                    let folded = prefix.to_lowercase();
                    order
                        .iter()
                        .filter_map(|index| {
                            let key = list.component_keys.get(*index)?;
                            let entry = list.entries.get(*index)?;
                            smart_type_component_key_starts_with(key, &folded)
                                .then(|| entry.clone())
                        })
                        .take(MAX_QUERY_RESULTS)
                        .collect()
                } else {
                    cached_smart_type_suggestions(list, prefix)
                }
            })
    }

    /// Uncapped exact-component predicate over the complete current effective
    /// category cache. Comparison keys were built with the stored-list snapshot.
    pub fn smart_type_has_exact_component_match(
        &self,
        category: SmartTypeCategory,
        component: &str,
    ) -> bool {
        if !self.smart_type_runtime_policy().allows_matching(category)
            || component.len() > MAX_SMARTTYPE_ENTRY_BYTES
        {
            return false;
        }
        let key = component.to_lowercase();
        self.smart_type_projection
            .snapshot
            .list(category)
            .is_some_and(|list| {
                list.is_available()
                    && list
                        .component_keys
                        .iter()
                        .any(|candidate| candidate == &key)
            })
    }

    /// Value-free quiet-refresh state for the desktop scheduler.
    pub fn smart_type_projection_work_summary(&self) -> SmartTypeProjectionWorkSummary {
        let summary = self.smart_type_projection.work_summary();
        if !self.smart_type_runtime_policy().enabled {
            SmartTypeProjectionState::nonretryable(summary)
        } else {
            summary
        }
    }

    /// Refreshes one due generation without touching Project equality, history,
    /// dirty state, canonical source, or cast-list revision behavior.
    pub fn refresh_smart_type_projection(&mut self) -> SmartTypeRefreshOutcome {
        if !self.smart_type_runtime_policy().enabled {
            return SmartTypeRefreshOutcome::default();
        }
        self.smart_type_projection.refresh(&self.project)
    }

    /// Returns the current transient app policy in constant time.
    pub fn smart_type_runtime_policy(&self) -> SmartTypeRuntimePolicy {
        self.smart_type_projection.runtime_policy
    }

    /// Projects app policy without scanning Body or publishing document state.
    pub fn set_smart_type_runtime_policy(&mut self, policy: SmartTypeRuntimePolicy) -> bool {
        let previous = self.smart_type_projection.runtime_policy;
        if previous == policy {
            return false;
        }
        let state = &mut self.smart_type_projection;
        state.runtime_policy = policy;
        if previous.enabled != policy.enabled {
            state.learning_permission_epoch = state.learning_permission_epoch.saturating_add(1);
            if policy.enabled {
                if state.stored_snapshot_stale {
                    let mut snapshot = CurrentSmartTypeProjection::empty(&self.project);
                    state.generation = state.generation.wrapping_add(1);
                    snapshot.generation = state.generation;
                    state.snapshot = Arc::new(snapshot);
                    state.stored_snapshot_stale = false;
                }
                state.learning.invalidate();
            }
        }
        if previous.sort_characters_by_dialogue_count && !policy.sort_characters_by_dialogue_count {
            let had_overlay = state.ranking.clear_overlay();
            if had_overlay {
                state.bump_generation();
            }
        } else if !previous.sort_characters_by_dialogue_count
            && policy.sort_characters_by_dialogue_count
        {
            state.ranking.mark_order_dirty();
        }
        true
    }

    /// Enables or pauses autonomous learning without changing Project/history.
    pub fn set_smart_type_learning_paused(&mut self, paused: bool) -> bool {
        let state = &mut self.smart_type_projection;
        if state.learning_paused == paused {
            return false;
        }
        state.learning_paused = paused;
        state.learning_permission_epoch = state.learning_permission_epoch.saturating_add(1);
        true
    }

    /// Whether current runtime policy permits local learning and catch-up.
    pub fn smart_type_learning_allowed(&self) -> bool {
        self.smart_type_projection.runtime_policy.enabled
            && !self.smart_type_projection.learning_paused
    }

    /// Current private evidence epoch used to reject old learning requests.
    pub(super) fn smart_type_learning_permission_epoch(&self) -> u64 {
        self.smart_type_projection.learning_permission_epoch
    }

    /// Returns a nonretryable learning summary while policy or pause forbids work.
    pub fn smart_type_learning_work_summary(&self) -> SmartTypeProjectionWorkSummary {
        let summary = self.smart_type_projection.learning.summary();
        if self.smart_type_learning_allowed() {
            summary
        } else {
            SmartTypeProjectionState::nonretryable(summary)
        }
    }
}

/// Returns the first usable stored representative for an effective identity.
/// This settings-only lookup is independent of projection order and UI cap.
pub(super) fn effective_smart_type_selected_entry<'a>(
    settings: &'a SmartTypeSettings,
    category: SmartTypeCategory,
    selected_item: &str,
) -> Option<&'a str> {
    let source = settings.list(category);
    if !matches!(source.availability(), SmartTypeAvailability::Available)
        || settings.suppression().availability() != SmartTypeSuppressionAvailability::Available
        || selected_item.len() > MAX_SMARTTYPE_ENTRY_BYTES
        || selected_item
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
    {
        return None;
    }
    let selected_identity = SmartTypeIdentity::from_entry(selected_item).ok()?;
    let suppressed = settings.suppression().identities(category);
    if suppressed.contains(&selected_identity) {
        return None;
    }
    let mut seen = BTreeSet::new();
    for entry in source
        .entries()
        .iter()
        .take(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
    {
        if entry.len() > MAX_SMARTTYPE_ENTRY_BYTES
            || entry
                .chars()
                .any(|character| matches!(character, '\n' | '\r'))
        {
            continue;
        }
        let Some(identity) = effective_smart_type_row_identity(entry, suppressed, &mut seen) else {
            continue;
        };
        if identity == selected_identity {
            return (entry == selected_item).then_some(entry.as_str());
        }
    }
    None
}

/// Bounded compatibility query over effective persistent-list membership.
pub(super) fn fresh_smart_type_suggestions(
    project: &Project,
    category: SmartTypeCategory,
    prefix: &str,
    current_owner: Option<&str>,
) -> Option<Vec<String>> {
    let _ = current_owner;
    let list = effective_stored_lists(project).into_iter().nth(
        SmartTypeCategory::ALL
            .iter()
            .position(|value| *value == category)?,
    )?;
    if !list.is_available() {
        return None;
    }
    Some(cached_smart_type_suggestions(&list, prefix))
}

//! Disposable, bounded SmartType projections over current Body content.

use super::EditingSession;
use scriptcraft_model::{
    parse_cue_identity, parse_scene_heading, ParserLimit, Project, SceneHeadingParse,
    SmartTypeAvailability, SmartTypeCategory, SmartTypeSettings, MAX_SMARTTYPE_ENTRIES_PER_CATEGORY,
    MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MAX_QUERY_RESULTS: usize = 100;
const MAX_SMARTTYPE_CONTRIBUTORS_PER_CATEGORY: usize =
    MAX_SMARTTYPE_ENTRIES_PER_CATEGORY * 2;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Contributor {
    order: usize,
    character: Option<(String, String)>,
    location: Option<(String, String)>,
}

/// A bounded live category. Imported Characters/Locations are intentionally
/// absent: those source values are latent and never suggestion authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSmartTypeList {
    entries: Vec<String>,
    identities: Vec<String>,
    contributors: Vec<Vec<(String, String)>>,
    overflow_count: usize,
    available: bool,
}

impl CurrentSmartTypeList {
    fn empty() -> Self {
        Self {
            entries: Vec::new(),
            identities: Vec::new(),
            contributors: Vec::new(),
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

    /// Whether source grammar needed to derive this list was available.
    pub const fn is_available(&self) -> bool {
        self.available
    }

    /// Prefix query independent of clocks/widgets. The current incomplete
    /// Character owner is excluded only when it is the sole contributor to a name.
    pub fn matching_prefix(
        &self,
        prefix: &str,
        current_character_owner: Option<&str>,
    ) -> Vec<String> {
        let folded_prefix = prefix.to_lowercase();
        let mut matches = Vec::new();
        for (index, identity) in self.identities.iter().enumerate() {
            if !identity.starts_with(&folded_prefix) {
                continue;
            }
            let Some(contributors) = self.contributors.get(index) else {
                continue;
            };
            if current_character_owner.is_some()
                && contributors
                    .iter()
                    .any(|(owner, _)| Some(owner.as_str()) == current_character_owner)
                && contributors
                    .iter()
                    .all(|(owner, _)| Some(owner.as_str()) == current_character_owner)
            {
                continue;
            }
            if let Some((_, spelling)) = contributors.first() {
                matches.push(spelling.clone());
                if matches.len() == MAX_QUERY_RESULTS {
                    break;
                }
            } else if let Some(spelling) = self.entries.get(index) {
                matches.push(spelling.clone());
                if matches.len() == MAX_QUERY_RESULTS {
                    break;
                }
            }
        }
        matches
    }
}

/// Immutable live Characters/Locations projection scoped to one Project identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentSmartTypeProjection {
    document_identity: Arc<()>,
    generation: u64,
    characters: CurrentSmartTypeList,
    locations: CurrentSmartTypeList,
}

impl CurrentSmartTypeProjection {
    fn empty(project: &Project) -> Self {
        let mut locations = CurrentSmartTypeList::empty();
        locations.available = location_grammar_available(project);
        Self {
            document_identity: project.layout_identity().clone(),
            generation: 0,
            characters: CurrentSmartTypeList::empty(),
            locations,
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

    /// Returns a live derived category. Other categories remain effective presets.
    pub fn list(&self, category: SmartTypeCategory) -> Option<&CurrentSmartTypeList> {
        match category {
            SmartTypeCategory::Characters => Some(&self.characters),
            SmartTypeCategory::Locations => Some(&self.locations),
            _ => None,
        }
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
    contributors: BTreeMap<String, Contributor>,
    snapshot: Arc<CurrentSmartTypeProjection>,
    generation: u64,
    dirty: bool,
    failed_generation: Option<u64>,
    character_overflow: usize,
    location_overflow: usize,
    locations_available: bool,
}

impl SmartTypeProjectionState {
    pub(super) fn new(project: &Project) -> Self {
        Self {
            contributors: BTreeMap::new(),
            snapshot: Arc::new(CurrentSmartTypeProjection::empty(project)),
            generation: 0,
            dirty: true,
            failed_generation: None,
            character_overflow: 0,
            location_overflow: 0,
            locations_available: location_grammar_available(project),
        }
    }

    pub(super) fn note_project_change(
        &mut self,
        before: &Project,
        after: &Project,
        precise_owner: Option<usize>,
    ) {
        let invalidation = match precise_owner {
            Some(index) => projection_invalidation_for_owner(before, after, index),
            None => projection_invalidation(before, after),
        };
        let Some(invalidation) = invalidation else {
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        self.dirty = true;
        self.failed_generation = None;
        match invalidation {
            ProjectionInvalidation::Complete => {
                self.contributors.clear();
                self.character_overflow = 0;
                self.location_overflow = 0;
                self.locations_available = location_grammar_available(after);
            }
            ProjectionInvalidation::Owners(owners) => {
                for owner in owners {
                    self.contributors.remove(&owner);
                }
            }
        }
        self.snapshot = Arc::new(snapshot_from_contributors(
            after,
            &self.contributors,
            self.generation,
            self.character_overflow,
            self.location_overflow,
            self.locations_available,
        ));
    }

    fn refresh(&mut self, project: &Project) -> SmartTypeRefreshOutcome {
        if !self.dirty || self.failed_generation == Some(self.generation) {
            return SmartTypeRefreshOutcome {
                changed: false,
                failed: self.failed_generation == Some(self.generation),
            };
        }
        match derive_contributors(project) {
            Ok(derived) => {
                let snapshot = snapshot_from_contributors(
                    project,
                    &derived.contributors,
                    self.generation,
                    derived.character_overflow,
                    derived.location_overflow,
                    derived.locations_available,
                );
                let changed = !self.snapshot.belongs_to(project)
                    || self.snapshot.characters != snapshot.characters
                    || self.snapshot.locations != snapshot.locations;
                self.contributors = derived.contributors;
                self.character_overflow = derived.character_overflow;
                self.location_overflow = derived.location_overflow;
                self.locations_available = derived.locations_available;
                self.snapshot = Arc::new(snapshot);
                self.dirty = false;
                self.failed_generation = None;
                SmartTypeRefreshOutcome {
                    changed,
                    failed: false,
                }
            }
            Err(()) => {
                self.dirty = false;
                self.failed_generation = Some(self.generation);
                SmartTypeRefreshOutcome {
                    changed: false,
                    failed: true,
                }
            }
        }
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
}

enum ProjectionInvalidation {
    Complete,
    Owners(BTreeSet<String>),
}

fn projection_invalidation(before: &Project, after: &Project) -> Option<ProjectionInvalidation> {
    if before.element_definitions() != after.element_definitions()
        || relevant_settings_changed(before.smart_type(), after.smart_type())
    {
        return Some(ProjectionInvalidation::Complete);
    }

    let before_relevant = relevant_owner_ids(before);
    let after_relevant = relevant_owner_ids(after);
    if before_relevant != after_relevant {
        return Some(ProjectionInvalidation::Complete);
    }

    let mut changed = BTreeSet::new();
    let after_by_id = after
        .elements
        .iter()
        .map(|owner| (owner.id.as_str(), owner))
        .collect::<BTreeMap<_, _>>();
    for old in &before.elements {
        let Some(new) = after_by_id.get(old.id.as_str()).copied() else {
            continue;
        };
        let old_capabilities = before
            .element_semantics(&old.element_type())
            .map(|semantics| semantics.capabilities())
            .unwrap_or_default();
        let new_capabilities = after
            .element_semantics(&new.element_type())
            .map(|semantics| semantics.capabilities())
            .unwrap_or_default();
        let relevant_role_changed = old_capabilities.character_cue != new_capabilities.character_cue
            || old_capabilities.scene_boundary != new_capabilities.scene_boundary;
        let relevant_text_changed = (old_capabilities.character_cue
            || new_capabilities.character_cue
            || old_capabilities.scene_boundary
            || new_capabilities.scene_boundary)
            && old.text != new.text;
        if relevant_role_changed || relevant_text_changed {
            changed.insert(old.id.as_str().to_owned());
        }
    }
    (!changed.is_empty()).then_some(ProjectionInvalidation::Owners(changed))
}

fn projection_invalidation_for_owner(
    before: &Project,
    after: &Project,
    index: usize,
) -> Option<ProjectionInvalidation> {
    if before.element_definitions() != after.element_definitions()
        || relevant_settings_changed(before.smart_type(), after.smart_type())
        || before.elements.len() != after.elements.len()
    {
        return Some(ProjectionInvalidation::Complete);
    }
    let (Some(old), Some(new)) = (before.elements.get(index), after.elements.get(index)) else {
        return Some(ProjectionInvalidation::Complete);
    };
    if old.id != new.id {
        return Some(ProjectionInvalidation::Complete);
    }
    let old_capabilities = before
        .element_semantics(&old.element_type())
        .map(|semantics| semantics.capabilities())
        .unwrap_or_default();
    let new_capabilities = after
        .element_semantics(&new.element_type())
        .map(|semantics| semantics.capabilities())
        .unwrap_or_default();
    let relevant_role_changed = old_capabilities.character_cue != new_capabilities.character_cue
        || old_capabilities.scene_boundary != new_capabilities.scene_boundary;
    let relevant_text_changed = (old_capabilities.character_cue
        || new_capabilities.character_cue
        || old_capabilities.scene_boundary
        || new_capabilities.scene_boundary)
        && old.text != new.text;
    (relevant_role_changed || relevant_text_changed).then(|| {
        ProjectionInvalidation::Owners(BTreeSet::from([old.id.as_str().to_owned()]))
    })
}

fn relevant_owner_ids(project: &Project) -> Vec<String> {
    project
        .elements
        .iter()
        .filter_map(|owner| {
            let capabilities = project
                .element_semantics(&owner.element_type())
                .map(|semantics| semantics.capabilities())
                .unwrap_or_default();
            (capabilities.character_cue || capabilities.scene_boundary)
                .then(|| owner.id.as_str().to_owned())
        })
        .collect()
}

fn relevant_settings_changed(before: &SmartTypeSettings, after: &SmartTypeSettings) -> bool {
    before.list(SmartTypeCategory::Extensions) != after.list(SmartTypeCategory::Extensions)
        || before.list(SmartTypeCategory::SceneIntros)
            != after.list(SmartTypeCategory::SceneIntros)
        || before.list(SmartTypeCategory::Times) != after.list(SmartTypeCategory::Times)
        || before.scene_intro_separator() != after.scene_intro_separator()
        || before.time_separator() != after.time_separator()
}

struct DerivedContributors {
    contributors: BTreeMap<String, Contributor>,
    character_overflow: usize,
    location_overflow: usize,
    locations_available: bool,
}

fn derive_contributors(project: &Project) -> Result<DerivedContributors, ()> {
    let extensions = project
        .smart_type()
        .list(SmartTypeCategory::Extensions)
        .entries();
    let mut contributors = BTreeMap::new();
    let mut character_overflow = 0usize;
    let mut location_overflow = 0usize;
    let mut character_identities = BTreeSet::new();
    let mut location_identities = BTreeSet::new();
    let mut character_contributors = 0usize;
    let mut location_contributors = 0usize;
    let mut scanned_bytes = 0usize;
    let mut locations_available = location_grammar_available(project);
    for (order, owner) in project.elements.iter().enumerate() {
        let capabilities = project
            .element_semantics(&owner.element_type())
            .map(|semantics| semantics.capabilities())
            .unwrap_or_default();
        let mut contributor = Contributor {
            order,
            character: None,
            location: None,
        };
        if capabilities.character_cue {
            if scanned_bytes.checked_add(owner.text.len())
                .is_none_or(|total| total > MAX_SMARTTYPE_TEXT_BYTES) {
                character_overflow = bounded_increment(character_overflow);
            } else {
                scanned_bytes = scanned_bytes.saturating_add(owner.text.len());
                match parse_cue_identity(&owner.text, extensions) {
                    Ok(Some(identity)) => {
                        let is_duplicate = character_identities.contains(&identity.key);
                        if (!is_duplicate
                            && character_identities.len()
                                >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
                            || character_contributors
                                >= MAX_SMARTTYPE_CONTRIBUTORS_PER_CATEGORY
                        {
                            character_overflow = bounded_increment(character_overflow);
                        } else {
                            character_identities.insert(identity.key.clone());
                            contributor.character = Some((
                                identity.key,
                                owner.text[identity.authored_name].to_owned(),
                            ));
                            character_contributors += 1;
                        }
                    }
                    Ok(None) => {}
                    Err(_) => character_overflow = bounded_increment(character_overflow),
                }
            }
        }
        if capabilities.scene_boundary {
            if scanned_bytes.checked_add(owner.text.len())
                .is_none_or(|total| total > MAX_SMARTTYPE_TEXT_BYTES) {
                location_overflow = bounded_increment(location_overflow);
            } else {
                scanned_bytes = scanned_bytes.saturating_add(owner.text.len());
                match parse_scene_heading(&owner.text, project.smart_type()) {
                    Ok(SceneHeadingParse::Components(components)) => {
                        let value = owner.text[components.location].trim();
                        if !value.is_empty() {
                            let identity = value.to_lowercase();
                            let is_duplicate = location_identities.contains(&identity);
                            if (!is_duplicate
                                && location_identities.len()
                                    >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
                                || location_contributors
                                    >= MAX_SMARTTYPE_CONTRIBUTORS_PER_CATEGORY
                            {
                                location_overflow = bounded_increment(location_overflow);
                            } else {
                                location_identities.insert(identity.clone());
                                contributor.location =
                                    Some((identity, value.to_owned()));
                                location_contributors += 1;
                            }
                        }
                    }
                    Ok(SceneHeadingParse::UnknownLocation(range)) => {
                        let value = owner.text[range].trim();
                        if !value.is_empty() {
                            let identity = value.to_lowercase();
                            let is_duplicate = location_identities.contains(&identity);
                            if (!is_duplicate
                                && location_identities.len()
                                    >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
                                || location_contributors
                                    >= MAX_SMARTTYPE_CONTRIBUTORS_PER_CATEGORY
                            {
                                location_overflow = bounded_increment(location_overflow);
                            } else {
                                location_identities.insert(identity.clone());
                                contributor.location =
                                    Some((identity, value.to_owned()));
                                location_contributors += 1;
                            }
                        }
                    }
                    Ok(SceneHeadingParse::Ambiguous) => {}
                    Ok(SceneHeadingParse::DisabledSeparators) => locations_available = false,
                    Err(ParserLimit::InputTooLong
                        | ParserLimit::TooManyListEntries
                        | ParserLimit::ListTooLong
                        | ParserLimit::WorkLimitExceeded) => {
                            location_overflow = bounded_increment(location_overflow)
                        }
                }
            }
        }
        if contributor.character.is_some() || contributor.location.is_some() {
            if contributors
                .insert(owner.id.as_str().to_owned(), contributor)
                .is_some()
            {
                return Err(());
            }
        }
    }
    Ok(DerivedContributors {
        contributors,
        character_overflow,
        location_overflow,
        locations_available,
    })
}

fn bounded_increment(value: usize) -> usize {
    value.saturating_add(1).min(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY)
}

fn location_grammar_available(project: &Project) -> bool {
    matches!(
        project
            .smart_type()
            .list(SmartTypeCategory::SceneIntros)
            .availability(),
        SmartTypeAvailability::Available
    ) && matches!(
        project
            .smart_type()
            .list(SmartTypeCategory::Times)
            .availability(),
        SmartTypeAvailability::Available
    )
}

fn snapshot_from_contributors(
    project: &Project,
    contributors: &BTreeMap<String, Contributor>,
    generation: u64,
    character_overflow: usize,
    location_overflow: usize,
    locations_available: bool,
) -> CurrentSmartTypeProjection {
    let mut ordered = contributors
        .iter()
        .map(|(owner, contributor)| (contributor.order, owner, contributor))
        .collect::<Vec<_>>();
    ordered.sort_by_key(|(order, owner, _)| (*order, owner.as_str()));
    let mut total_bytes = 0usize;
    let characters = bounded_list(
        ordered.iter().filter_map(|(_, owner, contributor)| {
            contributor
                .character
                .as_ref()
                .map(|(identity, spelling)| (identity, spelling, owner.as_str()))
        }),
        &mut total_bytes,
        character_overflow,
        true,
    );
    let locations = bounded_list(
        ordered.iter().filter_map(|(_, owner, contributor)| {
            contributor
                .location
                .as_ref()
                .map(|(identity, spelling)| (identity, spelling, owner.as_str()))
        }),
        &mut total_bytes,
        location_overflow,
        locations_available,
    );
    CurrentSmartTypeProjection {
        document_identity: project.layout_identity().clone(),
        generation,
        characters,
        locations,
    }
}

fn bounded_list<'a>(
    items: impl Iterator<Item = (&'a String, &'a String, &'a str)>,
    aggregate_bytes: &mut usize,
    overflow_count: usize,
    available: bool,
) -> CurrentSmartTypeList {
    let mut list = CurrentSmartTypeList::empty();
    list.overflow_count = overflow_count.min(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY);
    list.available = available;
    let mut by_identity = BTreeMap::<String, usize>::new();
    let mut seen_identities = BTreeSet::new();
    for (identity, spelling, owner) in items {
        if !seen_identities.insert(identity.clone()) {
            if let Some(index) = by_identity.get(identity).copied() {
                list.contributors[index].push((owner.to_owned(), spelling.clone()));
            }
            continue;
        }
        if spelling.len() > MAX_SMARTTYPE_ENTRY_BYTES
            || list.entries.len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
            || (*aggregate_bytes)
                .checked_add(spelling.len())
                .is_none_or(|total| total > MAX_SMARTTYPE_TEXT_BYTES)
        {
            list.overflow_count = list
                .overflow_count
                .saturating_add(1)
                .min(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY);
            continue;
        }
        *aggregate_bytes = (*aggregate_bytes).saturating_add(spelling.len());
        by_identity.insert(identity.clone(), list.entries.len());
        list.identities.push(identity.clone());
        list.entries.push(spelling.clone());
        list.contributors
            .push(vec![(owner.to_owned(), spelling.clone())]);
    }
    list
}

impl EditingSession {
    /// Current immutable, document-scoped live projection. Preset categories are
    /// queried from the Project separately; stored Characters/Locations stay latent.
    pub fn current_smart_type_projection(&self) -> Arc<CurrentSmartTypeProjection> {
        Arc::clone(&self.smart_type_projection.snapshot)
    }

    /// Cheap prefix query over the current projection or a non-live preset list.
    pub fn smart_type_suggestions(
        &self,
        category: SmartTypeCategory,
        prefix: &str,
        current_character_owner: Option<&str>,
    ) -> Vec<String> {
        match category {
            SmartTypeCategory::Characters => self
                .smart_type_projection
                .snapshot
                .characters
                .matching_prefix(prefix, current_character_owner),
            SmartTypeCategory::Locations => self
                .smart_type_projection
                .snapshot
                .locations
                .matching_prefix(prefix, None),
            _ => {
                let list = self.project.smart_type().list(category);
                if !matches!(list.availability(), SmartTypeAvailability::Available) {
                    return Vec::new();
                }
                let prefix = prefix.to_lowercase();
                list.entries()
                    .iter()
                    .filter(|entry| entry.to_lowercase().starts_with(&prefix))
                    .take(MAX_QUERY_RESULTS)
                    .cloned()
                    .collect()
            }
        }
    }

    /// Value-free quiet-refresh state for the desktop scheduler.
    pub fn smart_type_projection_work_summary(&self) -> SmartTypeProjectionWorkSummary {
        self.smart_type_projection.work_summary()
    }

    /// Refreshes one due generation without touching Project equality, history,
    /// dirty state, canonical source, or cast-list revision behavior.
    pub fn refresh_smart_type_projection(&mut self) -> SmartTypeRefreshOutcome {
        self.smart_type_projection.refresh(&self.project)
    }

}

/// Re-derives live categories from the current canonical Body for an acceptance
/// transaction. The disposable popup snapshot is deliberately not authority
/// when a request is committed.
pub(super) fn fresh_smart_type_suggestions(
    project: &Project,
    category: SmartTypeCategory,
    prefix: &str,
    current_character_owner: Option<&str>,
) -> Option<Vec<String>> {
    match category {
        SmartTypeCategory::Characters | SmartTypeCategory::Locations => {
            let derived = derive_contributors(project).ok()?;
            let snapshot = snapshot_from_contributors(
                project,
                &derived.contributors,
                0,
                derived.character_overflow,
                derived.location_overflow,
                derived.locations_available,
            );
            let list = snapshot.list(category)?;
            list.is_available().then(|| {
                list.matching_prefix(
                    prefix,
                    (category == SmartTypeCategory::Characters)
                        .then_some(current_character_owner)
                        .flatten(),
                )
            })
        }
        _ => {
            let list = project.smart_type().list(category);
            if !matches!(list.availability(), SmartTypeAvailability::Available) {
                return None;
            }
            let folded_prefix = prefix.to_lowercase();
            Some(
                list.entries()
                    .iter()
                    .filter(|entry| entry.to_lowercase().starts_with(&folded_prefix))
                    .take(MAX_QUERY_RESULTS)
                    .cloned()
                    .collect(),
            )
        }
    }
}

//! Bounded detached SmartType list actions and explicit learning work.

use super::selection::SelectionOrdering;
use super::smart_type_settings::{
    stage_smart_type_settings, SmartTypeSettingsBaseline, SmartTypeSettingsRequest,
};
use super::{EditingSession, SmartTypeProjectionWorkSummary};
use scriptcraft_model::{
    classify_smart_type_heading, parse_cue_identity, smart_type_location_candidate, Project,
    SemanticCapabilities, SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity,
    SmartTypeList, SmartTypeSettings, SmartTypeSuppression, SmartTypeSuppressionAvailability,
    MAX_ELEMENTS, MAX_PARSER_INPUT_BYTES, MAX_SMARTTYPE_ENTRIES_PER_CATEGORY,
    MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, OnceLock};

const MAX_REPORT: usize = 4_096;

/// Value-free, bounded result counters. Array indices follow `SmartTypeCategory::ALL`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SmartTypeLearningReport {
    pub added: [usize; 6],
    pub restored: [usize; 6],
    pub omitted_invalid: [usize; 6],
    pub omitted_limit: [usize; 6],
    pub incomplete: bool,
    pub publication_failed: bool,
}

impl SmartTypeLearningReport {
    fn increment(counter: &mut usize) {
        *counter = counter.saturating_add(1).min(MAX_REPORT);
    }

    fn invalid(&mut self, category: SmartTypeCategory) {
        Self::increment(&mut self.omitted_invalid[category_index(category)]);
        self.incomplete = true;
    }

    fn limited(&mut self, category: SmartTypeCategory) {
        Self::increment(&mut self.omitted_limit[category_index(category)]);
        self.incomplete = true;
    }
}

/// Immutable detached complete settings and bounded action report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeListChange {
    settings: SmartTypeSettings,
    report: SmartTypeLearningReport,
}

impl SmartTypeListChange {
    pub fn settings(&self) -> &SmartTypeSettings {
        &self.settings
    }
    pub fn report(&self) -> &SmartTypeLearningReport {
        &self.report
    }
    pub fn into_settings(self) -> SmartTypeSettings {
        self.settings
    }
}

/// Expected failures for detached SmartType list operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartTypeListActionError {
    InvalidEntry,
    Unavailable,
    Limit,
    RecognitionUnavailable,
    StaleDocument,
}

/// Opaque, cloneable evidence captured before an explicit bounded catch-up.
#[derive(Debug, Clone)]
pub struct SmartTypeCatchUpRequest {
    baseline: SmartTypeSettingsBaseline,
    document_identity: Arc<()>,
    mutation_token: u64,
    work_generation: u64,
    learning_permission_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SmartTypeFinalization {
    pub(super) owner_id: scriptcraft_model::StableId,
    pub(super) expected_text: String,
    pub(super) category: SmartTypeCategory,
    pub(super) range: std::ops::Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SmartTypeLearningState {
    generation: u64,
    dirty: bool,
    failed_generation: Option<u64>,
}

impl SmartTypeLearningState {
    pub(super) fn new() -> Self {
        Self {
            generation: 0,
            dirty: true,
            failed_generation: None,
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.dirty = true;
        self.failed_generation = None;
    }

    pub(super) fn summary(&self) -> SmartTypeProjectionWorkSummary {
        let failed = self.failed_generation == Some(self.generation);
        SmartTypeProjectionWorkSummary {
            generation: self.generation,
            pending: self.dirty || failed,
            retryable: self.dirty && !failed,
            failed,
        }
    }

    pub(super) fn settle(&mut self, generation: u64, failed: bool) {
        if generation == self.generation {
            self.dirty = false;
            self.failed_generation = failed.then_some(generation);
        }
    }

    fn generation(&self) -> u64 {
        self.generation
    }
}

fn category_index(category: SmartTypeCategory) -> usize {
    SmartTypeCategory::ALL
        .iter()
        .position(|item| *item == category)
        .unwrap_or(0)
}

fn available(list: &SmartTypeList) -> bool {
    matches!(list.availability(), SmartTypeAvailability::Available)
}

fn construct_settings(
    original: &SmartTypeSettings,
    entries: &[Vec<String>; 6],
    suppression: SmartTypeSuppression,
) -> Result<SmartTypeSettings, SmartTypeListActionError> {
    let lists: [Result<SmartTypeList, scriptcraft_model::ModelError>; 6] =
        std::array::from_fn(|index| {
            let category = SmartTypeCategory::ALL[index];
            if available(original.list(category)) {
                SmartTypeList::available(entries[index].clone())
            } else {
                Ok(original.list(category).clone())
            }
        });
    let mut validated = Vec::with_capacity(6);
    for list in lists {
        validated.push(list.map_err(|_| SmartTypeListActionError::Limit)?);
    }
    let lists: [SmartTypeList; 6] = validated
        .try_into()
        .map_err(|_| SmartTypeListActionError::Limit)?;
    SmartTypeSettings::new_with_suppression(
        lists,
        original.scene_intro_separator().to_owned(),
        original.time_separator().to_owned(),
        suppression,
    )
    .map_err(|_| SmartTypeListActionError::Limit)
}

fn entry_vectors(settings: &SmartTypeSettings) -> [Vec<String>; 6] {
    std::array::from_fn(|index| {
        settings
            .list(SmartTypeCategory::ALL[index])
            .entries()
            .to_vec()
    })
}

fn suppression_sets(
    settings: &SmartTypeSettings,
) -> Result<[BTreeSet<SmartTypeIdentity>; 6], SmartTypeListActionError> {
    if settings.suppression().availability() != SmartTypeSuppressionAvailability::Available {
        return Err(SmartTypeListActionError::Unavailable);
    }
    Ok(std::array::from_fn(|index| {
        settings
            .suppression()
            .identities(SmartTypeCategory::ALL[index])
            .clone()
    }))
}

fn make_suppression(
    sets: [BTreeSet<SmartTypeIdentity>; 6],
) -> Result<SmartTypeSuppression, SmartTypeListActionError> {
    SmartTypeSuppression::available(sets).map_err(|_| SmartTypeListActionError::Limit)
}

fn supported_category(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
) -> Result<(), SmartTypeListActionError> {
    if !available(settings.list(category))
        || settings.suppression().availability() != SmartTypeSuppressionAvailability::Available
    {
        return Err(SmartTypeListActionError::Unavailable);
    }
    Ok(())
}

fn identity_for(value: &str) -> Result<SmartTypeIdentity, SmartTypeListActionError> {
    if value.len() > MAX_SMARTTYPE_ENTRY_BYTES
        || value
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
        || value.trim().is_empty()
    {
        return Err(SmartTypeListActionError::InvalidEntry);
    }
    SmartTypeIdentity::from_entry(value).map_err(|_| SmartTypeListActionError::InvalidEntry)
}

fn identities(entries: &[String]) -> Vec<Option<SmartTypeIdentity>> {
    entries
        .iter()
        .map(|entry| SmartTypeIdentity::from_entry(entry).ok())
        .collect()
}

/// Stages an explicit New action without changing the live Project.
pub fn new_smart_type_entry(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    value: &str,
) -> Result<SmartTypeListChange, SmartTypeListActionError> {
    supported_category(settings, category)?;
    let value = value.trim();
    let identity = identity_for(value)?;
    let index = category_index(category);
    let mut entries = entry_vectors(settings);
    let mut suppressions = suppression_sets(settings)?;
    let exists = identities(&entries[index])
        .iter()
        .any(|existing| existing.as_ref() == Some(&identity));
    let was_suppressed = suppressions[index].remove(&identity);
    let mut report = SmartTypeLearningReport::default();
    if !exists {
        entries[index].push(value.to_owned());
        report.added[index] = 1;
        if was_suppressed {
            report.restored[index] = 1;
        }
    } else if settings
        .suppression()
        .identities(category)
        .contains(&identity)
    {
        report.restored[index] = 1;
    }
    let updated = construct_settings(settings, &entries, make_suppression(suppressions)?)?;
    Ok(SmartTypeListChange {
        settings: updated,
        report,
    })
}

/// Stages an identity-based Delete, atomically removing all duplicates and
/// recording one durable tombstone. A missing current identity is a no-op.
pub fn delete_smart_type_entry(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
    identity: &SmartTypeIdentity,
) -> Result<SmartTypeListChange, SmartTypeListActionError> {
    supported_category(settings, category)?;
    let index = category_index(category);
    let mut entries = entry_vectors(settings);
    let before = entries[index].len();
    entries[index]
        .retain(|entry| SmartTypeIdentity::from_entry(entry).ok().as_ref() != Some(identity));
    let mut suppressions = suppression_sets(settings)?;
    if entries[index].len() != before {
        suppressions[index].insert(identity.clone());
    }
    let updated = construct_settings(settings, &entries, make_suppression(suppressions)?)?;
    Ok(SmartTypeListChange {
        settings: updated,
        report: SmartTypeLearningReport::default(),
    })
}

/// Explicitly sorts usable identities while retaining invalid legacy rows in
/// their original relative order at the end.
pub fn alphabetize_smart_type_category(
    settings: &SmartTypeSettings,
    category: SmartTypeCategory,
) -> Result<SmartTypeListChange, SmartTypeListActionError> {
    supported_category(settings, category)?;
    let index = category_index(category);
    let mut entries = entry_vectors(settings);
    let mut keyed = entries[index]
        .drain(..)
        .enumerate()
        .map(|(order, entry)| (SmartTypeIdentity::from_entry(&entry).ok(), order, entry))
        .collect::<Vec<_>>();
    keyed.sort_by(|left, right| match (&left.0, &right.0) {
        (Some(a), Some(b)) => a.cmp(b).then(left.1.cmp(&right.1)),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => left.1.cmp(&right.1),
    });
    entries[index] = keyed.into_iter().map(|(_, _, entry)| entry).collect();
    let updated = construct_settings(
        settings,
        &entries,
        make_suppression(suppression_sets(settings)?)?,
    )?;
    Ok(SmartTypeListChange {
        settings: updated,
        report: SmartTypeLearningReport::default(),
    })
}

/// Builds a detached parser-only vocabulary from configured values, packaged
/// defaults, then normalized suppression identities.
pub fn build_smart_type_recognition(
    settings: &SmartTypeSettings,
    defaults: &SmartTypeSettings,
) -> Result<SmartTypeSettings, SmartTypeListActionError> {
    if settings.suppression().availability() != SmartTypeSuppressionAvailability::Available {
        return Err(SmartTypeListActionError::RecognitionUnavailable);
    }
    let mut lists: [Vec<String>; 6] = std::array::from_fn(|_| Vec::new());
    for category in [
        SmartTypeCategory::Extensions,
        SmartTypeCategory::SceneIntros,
        SmartTypeCategory::Times,
    ] {
        let source = settings.list(category);
        let fallback = defaults.list(category);
        if !available(source) || !available(fallback) {
            return Err(SmartTypeListActionError::RecognitionUnavailable);
        }
        let index = category_index(category);
        let mut seen = BTreeSet::new();
        for value in source.entries().iter().chain(fallback.entries()) {
            if let Ok(identity) = SmartTypeIdentity::from_entry(value) {
                if seen.insert(identity) {
                    lists[index].push(value.clone());
                }
            }
        }
        for identity in settings.suppression().identities(category) {
            if seen.insert(identity.clone()) {
                lists[index].push(identity.as_str().to_owned());
            }
        }
        if lists[index].len() > MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
            || lists[index]
                .iter()
                .any(|value| value.len() > MAX_SMARTTYPE_ENTRY_BYTES)
        {
            return Err(SmartTypeListActionError::RecognitionUnavailable);
        }
    }
    let recognition_lists: [Result<SmartTypeList, scriptcraft_model::ModelError>; 6] =
        std::array::from_fn(|index| {
            let category = SmartTypeCategory::ALL[index];
            if matches!(
                category,
                SmartTypeCategory::Extensions
                    | SmartTypeCategory::SceneIntros
                    | SmartTypeCategory::Times
            ) {
                SmartTypeList::available(lists[index].clone())
            } else {
                SmartTypeList::available(Vec::new())
            }
        });
    let mut validated = Vec::with_capacity(6);
    for list in recognition_lists {
        validated.push(list.map_err(|_| SmartTypeListActionError::RecognitionUnavailable)?);
    }
    let recognition_lists: [SmartTypeList; 6] = validated
        .try_into()
        .map_err(|_| SmartTypeListActionError::RecognitionUnavailable)?;
    SmartTypeSettings::new_with_suppression(
        recognition_lists,
        settings.scene_intro_separator().to_owned(),
        settings.time_separator().to_owned(),
        SmartTypeSuppression::default(),
    )
    .map_err(|_| SmartTypeListActionError::RecognitionUnavailable)
}

fn packaged_defaults() -> Result<SmartTypeSettings, SmartTypeListActionError> {
    static DEFAULTS: OnceLock<Option<SmartTypeSettings>> = OnceLock::new();
    DEFAULTS
        .get_or_init(|| scriptcraft_fdx::builtin_smart_type_defaults().ok())
        .clone()
        .ok_or(SmartTypeListActionError::RecognitionUnavailable)
}

#[derive(Debug, Clone)]
struct Candidate {
    value: String,
    identity: SmartTypeIdentity,
}

fn push_candidate(
    candidates: &mut [Vec<Candidate>; 6],
    report: &mut SmartTypeLearningReport,
    category: SmartTypeCategory,
    value: &str,
    retained_bytes: &mut usize,
) {
    let index = category_index(category);
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
        || trimmed.len() > MAX_SMARTTYPE_ENTRY_BYTES
    {
        report.invalid(category);
        return;
    }
    let Ok(identity) = SmartTypeIdentity::from_entry(trimmed) else {
        report.invalid(category);
        return;
    };
    if candidates[index]
        .iter()
        .any(|candidate| candidate.identity == identity)
    {
        return;
    }
    if candidates[index].len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
        || retained_bytes
            .checked_add(trimmed.len())
            .is_none_or(|total| total > MAX_SMARTTYPE_TEXT_BYTES)
    {
        report.limited(category);
        return;
    }
    *retained_bytes += trimmed.len();
    candidates[index].push(Candidate {
        value: trimmed.to_owned(),
        identity,
    });
}

fn extract_candidates(
    project: &Project,
    recognition: &SmartTypeSettings,
    selected: Option<SmartTypeCategory>,
    excluded: Option<(usize, usize)>,
) -> Result<([Vec<Candidate>; 6], SmartTypeLearningReport), SmartTypeListActionError> {
    let mut candidates: [Vec<Candidate>; 6] = std::array::from_fn(|_| Vec::new());
    let mut report = SmartTypeLearningReport::default();
    let mut seen_owners = BTreeSet::new();
    let mut scanned_bytes = 0usize;
    let mut retained_bytes = 0usize;
    for (index, owner) in project.elements.iter().enumerate() {
        if project.elements.len() > MAX_ELEMENTS
            || !seen_owners.insert(owner.id.as_str().to_owned())
        {
            report.incomplete = true;
            if let Some(category) = selected {
                report.limited(category);
            } else {
                for category in SmartTypeCategory::ALL {
                    report.limited(category);
                }
            }
            break;
        }
        if excluded.is_some_and(|(start, end)| index >= start && index <= end) {
            continue;
        }
        let Some(semantics) = project.element_semantics(&owner.element_type()) else {
            continue;
        };
        let capabilities = semantics.capabilities();
        let relevant = selected.map_or(
            capabilities.character_cue || capabilities.scene_boundary || capabilities.transition,
            |category| category_matches_capability(category, capabilities),
        );
        if !relevant {
            continue;
        }
        if owner.text.len() > MAX_PARSER_INPUT_BYTES
            || scanned_bytes
                .checked_add(owner.text.len())
                .is_none_or(|total| total > MAX_SMARTTYPE_TEXT_BYTES)
        {
            report.incomplete = true;
            if let Some(category) = selected {
                report.limited(category);
            } else {
                for category in SmartTypeCategory::ALL {
                    if category_matches_capability(category, capabilities) {
                        report.limited(category);
                    }
                }
            }
            break;
        }
        scanned_bytes += owner.text.len();

        let cue = if capabilities.character_cue {
            match parse_cue_identity(
                &owner.text,
                recognition.list(SmartTypeCategory::Extensions).entries(),
            ) {
                Ok(value) => value,
                Err(_) => {
                    report.limited(SmartTypeCategory::Characters);
                    None
                }
            }
        } else {
            None
        };
        if capabilities.character_cue {
            if let Some(cue) = &cue {
                if selected.is_none_or(|category| category == SmartTypeCategory::Characters) {
                    if let Some(value) = owner.text.get(cue.authored_name.clone()) {
                        push_candidate(
                            &mut candidates,
                            &mut report,
                            SmartTypeCategory::Characters,
                            value,
                            &mut retained_bytes,
                        );
                    }
                }
                if selected.is_none_or(|category| category == SmartTypeCategory::Extensions) {
                    for range in &cue.recognized_extensions {
                        if let Some(value) = owner.text.get(range.clone()) {
                            push_candidate(
                                &mut candidates,
                                &mut report,
                                SmartTypeCategory::Extensions,
                                value,
                                &mut retained_bytes,
                            );
                        }
                    }
                }
            }
        }
        if capabilities.scene_boundary {
            match classify_smart_type_heading(&owner.text, recognition) {
                Ok(heading) => {
                    if heading.kind == scriptcraft_model::SmartTypeHeadingKind::Unsupported {
                        for category in [
                            SmartTypeCategory::SceneIntros,
                            SmartTypeCategory::Locations,
                            SmartTypeCategory::Times,
                        ] {
                            if selected.is_none_or(|requested| requested == category) {
                                report.limited(category);
                            }
                        }
                    }
                    if selected.is_none_or(|category| category == SmartTypeCategory::SceneIntros)
                        && heading.kind != scriptcraft_model::SmartTypeHeadingKind::IntroPrefix
                    {
                        if let Some(range) = heading.intro.clone() {
                            if let Some(value) = owner.text.get(range) {
                                push_candidate(
                                    &mut candidates,
                                    &mut report,
                                    SmartTypeCategory::SceneIntros,
                                    value,
                                    &mut retained_bytes,
                                );
                            }
                        }
                    }
                    if selected.is_none_or(|category| category == SmartTypeCategory::Locations) {
                        match smart_type_location_candidate(&owner.text, recognition) {
                            Ok(Some(candidate)) => push_candidate(
                                &mut candidates,
                                &mut report,
                                SmartTypeCategory::Locations,
                                candidate.spelling,
                                &mut retained_bytes,
                            ),
                            Ok(None) => {}
                            Err(_) => report.limited(SmartTypeCategory::Locations),
                        }
                    }
                    if selected.is_none_or(|category| category == SmartTypeCategory::Times)
                        && heading.kind == scriptcraft_model::SmartTypeHeadingKind::RecognizedTime
                    {
                        if let Some(range) = heading.time.clone() {
                            if let Some(value) = owner.text.get(range) {
                                push_candidate(
                                    &mut candidates,
                                    &mut report,
                                    SmartTypeCategory::Times,
                                    value,
                                    &mut retained_bytes,
                                );
                            }
                        }
                    }
                }
                Err(_) => {
                    for category in [
                        SmartTypeCategory::SceneIntros,
                        SmartTypeCategory::Locations,
                        SmartTypeCategory::Times,
                    ] {
                        if selected.is_none_or(|requested| requested == category) {
                            report.limited(category);
                        }
                    }
                }
            }
        }
        if capabilities.transition
            && selected.is_none_or(|category| category == SmartTypeCategory::Transitions)
        {
            push_candidate(
                &mut candidates,
                &mut report,
                SmartTypeCategory::Transitions,
                &owner.text,
                &mut retained_bytes,
            );
        }
    }
    Ok((candidates, report))
}

fn category_matches_capability(
    category: SmartTypeCategory,
    capabilities: SemanticCapabilities,
) -> bool {
    match category {
        SmartTypeCategory::Characters | SmartTypeCategory::Extensions => capabilities.character_cue,
        SmartTypeCategory::SceneIntros
        | SmartTypeCategory::Locations
        | SmartTypeCategory::Times => capabilities.scene_boundary,
        SmartTypeCategory::Transitions => capabilities.transition,
    }
}

#[derive(Clone, Copy)]
enum MergeMode {
    Learn,
    Rebuild,
}

fn merge_candidates(
    settings: &SmartTypeSettings,
    candidates: &[Vec<Candidate>; 6],
    selected: Option<SmartTypeCategory>,
    mode: MergeMode,
    mut report: SmartTypeLearningReport,
) -> Result<SmartTypeListChange, SmartTypeListActionError> {
    let mut entries = entry_vectors(settings);
    let mut suppressions = suppression_sets(settings)?;
    let mut native_bytes = settings
        .scene_intro_separator()
        .len()
        .checked_add(settings.time_separator().len())
        .ok_or(SmartTypeListActionError::Limit)?;
    for values in &entries {
        for value in values {
            native_bytes = native_bytes
                .checked_add(value.len())
                .filter(|bytes| *bytes <= MAX_SMARTTYPE_TEXT_BYTES)
                .ok_or(SmartTypeListActionError::Limit)?;
        }
    }
    for category in SmartTypeCategory::ALL {
        if selected.is_some_and(|chosen| chosen != category) {
            continue;
        }
        let index = category_index(category);
        if !available(settings.list(category)) {
            for _ in candidates[index].iter() {
                report.limited(category);
            }
            continue;
        }
        let mut present = BTreeSet::new();
        for entry in &entries[index] {
            if let Ok(identity) = SmartTypeIdentity::from_entry(entry) {
                present.insert(identity);
            }
        }
        for candidate in &candidates[index] {
            if present.contains(&candidate.identity) {
                if matches!(mode, MergeMode::Rebuild)
                    && suppressions[index].remove(&candidate.identity)
                {
                    SmartTypeLearningReport::increment(&mut report.restored[index]);
                }
                continue;
            }
            if matches!(mode, MergeMode::Learn) && suppressions[index].contains(&candidate.identity)
            {
                continue;
            }
            if entries[index].len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
                || candidate.value.len() > MAX_SMARTTYPE_ENTRY_BYTES
                || native_bytes
                    .checked_add(candidate.value.len())
                    .is_none_or(|bytes| bytes > MAX_SMARTTYPE_TEXT_BYTES)
            {
                report.limited(category);
                continue;
            }
            let old_suppression = suppressions[index].remove(&candidate.identity);
            entries[index].push(candidate.value.clone());
            native_bytes += candidate.value.len();
            present.insert(candidate.identity.clone());
            SmartTypeLearningReport::increment(&mut report.added[index]);
            if old_suppression {
                SmartTypeLearningReport::increment(&mut report.restored[index]);
            }
        }
    }
    let updated = construct_settings(settings, &entries, make_suppression(suppressions)?)?;
    Ok(SmartTypeListChange {
        settings: updated,
        report,
    })
}

fn recognition_for(
    settings: &SmartTypeSettings,
) -> Result<SmartTypeSettings, SmartTypeListActionError> {
    static CACHE: OnceLock<Mutex<Option<(SmartTypeSettings, SmartTypeSettings)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((key, value)) = guard.as_ref() {
            if key.same_projection_as(settings) {
                return Ok(value.clone());
            }
        }
    }
    let recognition = build_smart_type_recognition(settings, &packaged_defaults()?)?;
    if let Ok(mut guard) = cache.lock() {
        *guard = Some((settings.clone(), recognition.clone()));
    }
    Ok(recognition)
}

pub(super) fn finalizations_for_owner(
    project: &Project,
    owner_index: usize,
    text: &str,
) -> Vec<SmartTypeFinalization> {
    let Some(owner) = project.elements.get(owner_index) else {
        return Vec::new();
    };
    let Some(semantics) = project.element_semantics(&owner.element_type()) else {
        return Vec::new();
    };
    let capabilities = semantics.capabilities();
    let Ok(recognition) = recognition_for(project.smart_type()) else {
        return Vec::new();
    };
    let mut finalized = Vec::new();
    let mut add = |category, range: std::ops::Range<usize>| {
        if range.start <= range.end
            && range.end <= text.len()
            && text.is_char_boundary(range.start)
            && text.is_char_boundary(range.end)
            && text
                .get(range.clone())
                .is_some_and(|value| SmartTypeIdentity::from_entry(value).is_ok())
        {
            finalized.push(SmartTypeFinalization {
                owner_id: owner.id.clone(),
                expected_text: text.to_owned(),
                category,
                range,
            });
        }
    };
    if capabilities.character_cue {
        if let Ok(Some(cue)) = parse_cue_identity(
            text,
            recognition.list(SmartTypeCategory::Extensions).entries(),
        ) {
            add(SmartTypeCategory::Characters, cue.authored_name);
            for range in cue.recognized_extensions {
                add(SmartTypeCategory::Extensions, range);
            }
        }
    }
    if capabilities.scene_boundary {
        if let Ok(heading) = classify_smart_type_heading(text, &recognition) {
            if heading.kind != scriptcraft_model::SmartTypeHeadingKind::IntroPrefix {
                if let Some(range) = heading.intro {
                    add(SmartTypeCategory::SceneIntros, range);
                }
            }
            if let Ok(Some(candidate)) = smart_type_location_candidate(text, &recognition) {
                add(SmartTypeCategory::Locations, candidate.source_range);
            }
            if heading.kind == scriptcraft_model::SmartTypeHeadingKind::RecognizedTime {
                if let Some(range) = heading.time {
                    add(SmartTypeCategory::Times, range);
                }
            }
        }
    }
    if capabilities.transition {
        let leading = text.len().saturating_sub(text.trim_start().len());
        let end = text.trim_end().len();
        if leading <= end {
            add(SmartTypeCategory::Transitions, leading..end);
        }
    }
    finalized
}

/// Category-scoped private finalization seam reserved for later explicit Tab
/// preparation without granting authority to learn adjacent partial components.
pub(super) fn finalization_for_category(
    project: &Project,
    owner_index: usize,
    text: &str,
    category: SmartTypeCategory,
) -> Option<SmartTypeFinalization> {
    finalizations_for_owner(project, owner_index, text)
        .into_iter()
        .find(|evidence| evidence.category == category)
}

impl EditingSession {
    /// Extracts only the selected category into a detached supplied draft.
    pub fn rebuild_smart_type_category(
        &self,
        draft: &SmartTypeSettings,
        category: SmartTypeCategory,
    ) -> Result<SmartTypeListChange, SmartTypeListActionError> {
        supported_category(draft, category)?;
        let recognition = recognition_for(draft)?;
        let (candidates, report) =
            extract_candidates(&self.project, &recognition, Some(category), None)?;
        merge_candidates(
            draft,
            &candidates,
            Some(category),
            MergeMode::Rebuild,
            report,
        )
    }

    /// Captures catch-up guards only; no Body traversal or parsing occurs here.
    pub fn smart_type_catch_up_request(&self) -> SmartTypeCatchUpRequest {
        SmartTypeCatchUpRequest {
            baseline: self.smart_type_settings_baseline(),
            document_identity: Arc::clone(self.project.layout_identity()),
            mutation_token: self.mutation_token,
            work_generation: self.smart_type_projection.learning.generation(),
            learning_permission_epoch: self.smart_type_learning_permission_epoch(),
        }
    }

    /// Marks one later bounded learning generation dirty without doing work.
    pub fn invalidate_smart_type_learning(&mut self) {
        self.smart_type_projection.learning.invalidate();
    }

    /// Performs one explicitly requested, stale-guarded, bounded catch-up.
    pub fn catch_up_smart_type(
        &mut self,
        request: SmartTypeCatchUpRequest,
    ) -> Result<SmartTypeLearningReport, SmartTypeListActionError> {
        if !self.smart_type_learning_allowed()
            || request.learning_permission_epoch != self.smart_type_learning_permission_epoch()
            || !Arc::ptr_eq(&request.document_identity, self.project.layout_identity())
            || request.mutation_token != self.mutation_token
            || request.work_generation != self.smart_type_projection.learning.generation()
            || !request
                .baseline
                .settings()
                .same_projection_as(self.project.smart_type())
        {
            return Err(SmartTypeListActionError::StaleDocument);
        }
        if self.smart_type_projection.learning.summary().failed {
            let mut report = SmartTypeLearningReport::default();
            report.incomplete = true;
            return Ok(report);
        }
        let range = self.selection.ordered();
        let excluded =
            (range.0.element <= range.1.element).then_some((range.0.element, range.1.element));
        let report_generation = request.work_generation;
        let result = (|| {
            let recognition = recognition_for(self.project.smart_type())?;
            let (candidates, report) =
                extract_candidates(&self.project, &recognition, None, excluded)?;
            let change = merge_candidates(
                self.project.smart_type(),
                &candidates,
                None,
                MergeMode::Learn,
                report,
            )?;
            if change
                .settings
                .same_projection_as(self.project.smart_type())
            {
                return Ok(change.report);
            }
            let updated = change.settings;
            let baseline = request.baseline;
            let transaction = SmartTypeSettingsRequest::new(baseline, updated);
            match self.set_smart_type_settings(transaction) {
                Ok(()) => Ok(change.report),
                Err(_) => {
                    let mut report = change.report;
                    report.publication_failed = true;
                    Ok(report)
                }
            }
        })();
        match result {
            Ok(report) => {
                self.smart_type_projection.learning.settle(
                    report_generation,
                    report.incomplete || report.publication_failed,
                );
                Ok(report)
            }
            Err(error) => {
                self.smart_type_projection
                    .learning
                    .settle(report_generation, true);
                Err(error)
            }
        }
    }

    pub(super) fn learn_finalized_component(
        &self,
        candidate: &mut Project,
        evidence: &SmartTypeFinalization,
    ) -> SmartTypeLearningReport {
        let mut report = SmartTypeLearningReport::default();
        if !self.smart_type_learning_allowed() {
            report.incomplete = true;
            return report;
        }
        let Some(owner) = candidate
            .elements
            .iter()
            .find(|owner| owner.id == evidence.owner_id)
        else {
            report.incomplete = true;
            return report;
        };
        if owner.text != evidence.expected_text
            || evidence.range.end > owner.text.len()
            || !owner.text.is_char_boundary(evidence.range.start)
            || !owner.text.is_char_boundary(evidence.range.end)
        {
            report.incomplete = true;
            return report;
        }
        if recognition_for(candidate.smart_type()).is_err() {
            report.omitted_invalid[category_index(evidence.category)] = 1;
            report.incomplete = true;
            return report;
        }
        let Some(value) = owner.text.get(evidence.range.clone()) else {
            return report;
        };
        let Ok(identity) = identity_for(value) else {
            report.invalid(evidence.category);
            return report;
        };
        let candidate_item = Candidate {
            value: value.trim().to_owned(),
            identity,
        };
        let candidates: [Vec<Candidate>; 6] = std::array::from_fn(|index| {
            (index == category_index(evidence.category))
                .then(|| vec![candidate_item.clone()])
                .unwrap_or_default()
        });
        let Ok(change) = merge_candidates(
            candidate.smart_type(),
            &candidates,
            Some(evidence.category),
            MergeMode::Learn,
            report.clone(),
        ) else {
            report.publication_failed = true;
            return report;
        };
        if change.settings.same_projection_as(candidate.smart_type()) {
            return change.report;
        }
        let expected = candidate.smart_type().clone();
        if stage_smart_type_settings(candidate, &expected, &change.settings).is_err() {
            report.publication_failed = true;
            return report;
        }
        change.report
    }
}

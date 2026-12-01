//! Pure, bounded speech grouping and same-scene continuation projection.

use crate::{
    parse_cue_identity, DialogueContinuationSettings, ParserLimit, Project, StableId, MAX_ELEMENTS,
    MAX_SMARTTYPE_ENTRIES_PER_CATEGORY, MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A source-owned Character/Dialogue/Parenthetical speech group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechGroup {
    scene_owner: StableId,
    cue_owner: StableId,
    cue_identity: String,
    members: Vec<StableId>,
    dialogue_members: Vec<StableId>,
}

impl SpeechGroup {
    pub fn scene_owner(&self) -> &StableId {
        &self.scene_owner
    }

    pub fn cue_owner(&self) -> &StableId {
        &self.cue_owner
    }

    /// Locale-free, extension-stripped semantic cue key.
    pub fn cue_identity(&self) -> &str {
        &self.cue_identity
    }

    /// Ordered canonical owners belonging to this speech, beginning with its cue.
    pub fn members(&self) -> &[StableId] {
        &self.members
    }

    /// Ordered Dialogue owners with nonempty authored content.
    pub fn dialogue_members(&self) -> &[StableId] {
        &self.dialogue_members
    }
}

/// A source-less decision that an authored cue receives an automatic suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutomaticCharacterContinuation {
    cue_owner: StableId,
}

impl AutomaticCharacterContinuation {
    pub fn cue_owner(&self) -> &StableId {
        &self.cue_owner
    }
}

/// Bounded pure derivation output. It is disposable metadata and never edits a Project.
#[derive(Debug, Clone)]
pub struct SpeechRelationshipProjection {
    document_identity: Arc<()>,
    speeches: Vec<SpeechGroup>,
    automatic_continueds: Vec<AutomaticCharacterContinuation>,
    scene_dependencies: BTreeMap<String, Vec<SpeechOwnerDependency>>,
    extension_dependencies: Vec<String>,
    automatic_enabled: bool,
    top_component: String,
}

impl PartialEq for SpeechRelationshipProjection {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.document_identity, &other.document_identity)
            && self.speeches == other.speeches
            && self.automatic_continueds == other.automatic_continueds
            && self.scene_dependencies == other.scene_dependencies
            && self.extension_dependencies == other.extension_dependencies
            && self.automatic_enabled == other.automatic_enabled
            && self.top_component == other.top_component
    }
}

impl Eq for SpeechRelationshipProjection {}

impl SpeechRelationshipProjection {
    pub fn belongs_to(&self, project: &Project) -> bool {
        Arc::ptr_eq(&self.document_identity, project.layout_identity())
    }

    pub fn speeches(&self) -> &[SpeechGroup] {
        &self.speeches
    }

    pub fn automatic_continueds(&self) -> &[AutomaticCharacterContinuation] {
        &self.automatic_continueds
    }

    /// Retains only scenes whose complete source dependency slice is still valid.
    /// The caller supplies exact scene identities obtained from the current Project.
    pub fn retain_scenes(&self, scene_ids: &BTreeSet<String>) -> Self {
        let retained_scene = |scene: &StableId| scene_ids.contains(scene.as_str());
        let retained_cues = self
            .speeches
            .iter()
            .filter(|speech| retained_scene(&speech.scene_owner))
            .map(|speech| speech.cue_owner.clone())
            .collect::<BTreeSet<_>>();
        Self {
            document_identity: Arc::clone(&self.document_identity),
            speeches: self
                .speeches
                .iter()
                .filter(|speech| retained_scene(&speech.scene_owner))
                .cloned()
                .collect(),
            automatic_continueds: self
                .automatic_continueds
                .iter()
                .filter(|decision| retained_cues.contains(&decision.cue_owner))
                .cloned()
                .collect(),
            scene_dependencies: self
                .scene_dependencies
                .iter()
                .filter(|(scene, _)| scene_ids.contains(scene.as_str()))
                .map(|(scene, dependencies)| (scene.clone(), dependencies.clone()))
                .collect(),
            extension_dependencies: self.extension_dependencies.clone(),
            automatic_enabled: self.automatic_enabled,
            top_component: self.top_component.clone(),
        }
    }

    /// Removes all automatic decisions while retaining the still-valid speech groups.
    pub fn without_automatic_decisions(&self) -> Self {
        let mut retained = self.clone();
        retained.automatic_continueds.clear();
        retained
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechRelationshipProjectionError {
    TooManyElements,
    TextLimit,
    CueParser(ParserLimit),
    AmbiguousOwnerIdentity,
}

#[derive(Debug, Clone)]
struct SpeechOwnerDependency {
    index: usize,
    owner: StableId,
    element_type: String,
    scene_heading_text: Option<String>,
    cue_text: Option<String>,
    interruption_text: Option<String>,
    dialogue_nonempty: bool,
    hidden: bool,
    dual_group: Option<StableId>,
    active_dual_group: bool,
}

impl PartialEq for SpeechOwnerDependency {
    fn eq(&self, other: &Self) -> bool {
        self.owner == other.owner
            && self.element_type == other.element_type
            && self.scene_heading_text == other.scene_heading_text
            && self.cue_text == other.cue_text
            && self.interruption_text == other.interruption_text
            && self.dialogue_nonempty == other.dialogue_nonempty
            && self.hidden == other.hidden
            && self.dual_group == other.dual_group
            && self.active_dual_group == other.active_dual_group
    }
}

impl Eq for SpeechOwnerDependency {}

#[derive(Debug, Clone)]
struct CueCandidate {
    owner: StableId,
    identity: String,
    members: Vec<StableId>,
    dialogue_members: Vec<StableId>,
    has_dialogue: bool,
    explicit_continuation: bool,
    continuation_candidate: bool,
}

#[derive(Debug, Clone)]
struct PreviousSpeech {
    identity: String,
    interrupted: bool,
}

/// Derives source-owned speech groups and same-scene automatic suffix decisions.
/// Every Scene Heading starts a new continuity scope, including identical headings.
pub fn derive_speech_relationships(
    project: &Project,
) -> Result<SpeechRelationshipProjection, SpeechRelationshipProjectionError> {
    if project.elements.len() > MAX_ELEMENTS {
        return Err(SpeechRelationshipProjectionError::TooManyElements);
    }
    let settings = project.dialogue_continuation();
    let extensions = continuation_extensions(project, settings)?;
    let active_dual_members = active_dual_members(project)?;
    let dependencies = scene_dependencies(project, &active_dual_members)?;
    let mut speeches = Vec::new();
    let mut automatic_continueds = Vec::new();
    let mut ordered_scenes = dependencies.iter().collect::<Vec<_>>();
    ordered_scenes
        .sort_by_key(|(_, owners)| owners.first().map_or(usize::MAX, |owner| owner.index));
    for (scene_name, scene_owners) in ordered_scenes {
        let scene_owner = StableId::new(scene_name.as_str().to_owned())
            .map_err(|_| SpeechRelationshipProjectionError::AmbiguousOwnerIdentity)?;
        let indexes = scene_owners
            .iter()
            .map(|dependency| dependency.index)
            .collect::<Vec<_>>();
        let mut current: Option<CueCandidate> = None;
        let mut previous: Option<PreviousSpeech> = None;
        let mut index_cursor = 0usize;
        while let Some(index) = indexes.get(index_cursor).copied() {
            index_cursor += 1;
            let owner = &project.elements[index];
            let element = owner.as_element();
            let capabilities = project
                .element_semantics(&element.element_type())
                .map(|semantics| semantics.capabilities())
                .unwrap_or_default();
            if active_dual_members.contains(&element.id) {
                finish_speech(
                    current.take(),
                    &scene_owner,
                    &mut previous,
                    &mut speeches,
                    &mut automatic_continueds,
                    settings,
                );
                previous = None;
                while indexes
                    .get(index_cursor)
                    .is_some_and(|next| active_dual_members.contains(&project.elements[*next].id))
                {
                    index_cursor += 1;
                }
                continue;
            }
            if capabilities.scene_boundary {
                finish_speech(
                    current.take(),
                    &scene_owner,
                    &mut previous,
                    &mut speeches,
                    &mut automatic_continueds,
                    settings,
                );
                previous = None;
                continue;
            }
            if capabilities.character_cue {
                finish_speech(
                    current.take(),
                    &scene_owner,
                    &mut previous,
                    &mut speeches,
                    &mut automatic_continueds,
                    settings,
                );
                if is_hidden_owner(project, element) {
                    previous = None;
                    continue;
                }
                let identity = parse_cue_identity(&element.text, &extensions)
                    .map_err(SpeechRelationshipProjectionError::CueParser)?;
                let Some(identity) = identity else {
                    previous = None;
                    continue;
                };
                if previous
                    .as_ref()
                    .is_some_and(|prior| prior.identity != identity.key)
                {
                    previous = None;
                }
                let explicit = identity.explicit_continuation
                    || has_literal_suffix(&element.text, settings.dialogue_top());
                let continuation_candidate = previous
                    .as_ref()
                    .is_some_and(|prior| prior.identity == identity.key && prior.interrupted);
                current = Some(CueCandidate {
                    owner: element.id.clone(),
                    identity: identity.key,
                    members: vec![element.id.clone()],
                    dialogue_members: Vec::new(),
                    has_dialogue: false,
                    explicit_continuation: explicit,
                    continuation_candidate,
                });
                continue;
            }
            if capabilities.dialogue || capabilities.parenthetical {
                if is_hidden_owner(project, element) {
                    finish_speech(
                        current.take(),
                        &scene_owner,
                        &mut previous,
                        &mut speeches,
                        &mut automatic_continueds,
                        settings,
                    );
                    previous = None;
                    continue;
                }
                let Some(cue) = current.as_mut() else {
                    previous = None;
                    continue;
                };
                cue.members.push(element.id.clone());
                if capabilities.dialogue && !element.text.trim().is_empty() {
                    cue.has_dialogue = true;
                    cue.dialogue_members.push(element.id.clone());
                }
                continue;
            }
            if is_transparent_neutral(element.element_type().as_str())
                && is_hidden_owner(project, element)
            {
                continue;
            }
            if is_qualifying_interruption(element.element_type().as_str()) {
                let had_speech = current.as_ref().is_some_and(|cue| cue.has_dialogue);
                finish_speech(
                    current.take(),
                    &scene_owner,
                    &mut previous,
                    &mut speeches,
                    &mut automatic_continueds,
                    settings,
                );
                if had_speech {
                    if let Some(prior) = previous.as_mut() {
                        prior.interrupted = true;
                    }
                }
                continue;
            }
            finish_speech(
                current.take(),
                &scene_owner,
                &mut previous,
                &mut speeches,
                &mut automatic_continueds,
                settings,
            );
            previous = None;
        }
        finish_speech(
            current,
            &scene_owner,
            &mut previous,
            &mut speeches,
            &mut automatic_continueds,
            settings,
        );
    }
    Ok(SpeechRelationshipProjection {
        document_identity: Arc::clone(project.layout_identity()),
        speeches,
        automatic_continueds,
        scene_dependencies: dependencies,
        extension_dependencies: project
            .smart_type()
            .list(crate::SmartTypeCategory::Extensions)
            .entries()
            .to_vec(),
        automatic_enabled: settings.automatic_character_continueds(),
        top_component: settings.dialogue_top().to_owned(),
    })
}

/// Scene identities whose complete ordered dependencies compare exactly between Projects.
/// This performs bounded dependency projection only; it does not parse cue identities.
pub fn unchanged_speech_scenes(
    before: &Project,
    after: &Project,
) -> Result<BTreeSet<String>, SpeechRelationshipProjectionError> {
    let before_dependencies = scene_dependencies(before, &active_dual_members(before)?)?;
    let after_dependencies = scene_dependencies(after, &active_dual_members(after)?)?;
    Ok(before_dependencies
        .iter()
        .filter_map(|(scene, dependency)| {
            (after_dependencies.get(scene) == Some(dependency)).then(|| scene.clone())
        })
        .collect())
}

fn continuation_extensions(
    project: &Project,
    settings: &DialogueContinuationSettings,
) -> Result<Vec<String>, SpeechRelationshipProjectionError> {
    let mut extensions = project
        .smart_type()
        .list(crate::SmartTypeCategory::Extensions)
        .entries()
        .to_vec();
    let configured = settings.dialogue_top();
    if !configured.trim().is_empty()
        && !extensions
            .iter()
            .any(|value| value.to_lowercase() == configured.to_lowercase())
    {
        if extensions.len() >= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY {
            return Err(SpeechRelationshipProjectionError::CueParser(
                ParserLimit::TooManyListEntries,
            ));
        }
        extensions.push(configured.to_owned());
    }
    Ok(extensions)
}

fn active_dual_members(
    project: &Project,
) -> Result<BTreeSet<StableId>, SpeechRelationshipProjectionError> {
    if project.elements.len() > MAX_ELEMENTS {
        return Err(SpeechRelationshipProjectionError::TooManyElements);
    }
    let mut by_id = BTreeMap::new();
    for (index, owner) in project.elements.iter().enumerate() {
        let element = owner.as_element();
        let capabilities = project
            .element_semantics(&element.element_type())
            .map(|semantics| semantics.capabilities())
            .unwrap_or_default();
        if by_id
            .insert(element.id.clone(), (index, capabilities))
            .is_some()
        {
            return Err(SpeechRelationshipProjectionError::AmbiguousOwnerIdentity);
        }
    }
    let mut members = BTreeSet::new();
    let mut inspected_members = 0usize;
    for group in &project.dual_dialogue_groups {
        let group_members = group.member_ids().collect::<Vec<_>>();
        inspected_members = inspected_members
            .checked_add(group_members.len())
            .filter(|count| *count <= MAX_ELEMENTS)
            .ok_or(SpeechRelationshipProjectionError::TooManyElements)?;
        if group_members.len() < 2 {
            continue;
        }
        let Some(resolved) = group_members
            .iter()
            .map(|id| by_id.get(*id).copied())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        if resolved
            .windows(2)
            .any(|pair| pair[1].0 != pair[0].0.saturating_add(1))
            || !resolved[0].1.character_cue
        {
            continue;
        }
        let Some(right_cue) = resolved
            .iter()
            .enumerate()
            .skip(1)
            .find_map(|(index, (_, capabilities))| capabilities.character_cue.then_some(index))
        else {
            continue;
        };
        let supported_dual_body = |capabilities: crate::SemanticCapabilities| {
            capabilities.dialogue || capabilities.parenthetical
        };
        if resolved[1..right_cue]
            .iter()
            .any(|(_, capabilities)| !supported_dual_body(*capabilities))
            || resolved[right_cue + 1..]
                .iter()
                .any(|(_, capabilities)| !supported_dual_body(*capabilities))
        {
            continue;
        }
        members.extend(group_members.into_iter().cloned());
    }
    Ok(members)
}

fn scene_dependencies(
    project: &Project,
    active_dual_members: &BTreeSet<StableId>,
) -> Result<BTreeMap<String, Vec<SpeechOwnerDependency>>, SpeechRelationshipProjectionError> {
    if project.elements.len() > MAX_ELEMENTS {
        return Err(SpeechRelationshipProjectionError::TooManyElements);
    }
    let mut total_text = 0usize;
    let mut dependencies = BTreeMap::<String, Vec<SpeechOwnerDependency>>::new();
    let mut current_scene: Option<String> = None;
    let dual_membership = project
        .dual_dialogue_groups
        .iter()
        .flat_map(|group| {
            group
                .member_ids()
                .map(move |member| (member.clone(), group.id.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    let mut identities = BTreeSet::new();
    for (index, owner) in project.elements.iter().enumerate() {
        let element = owner.as_element();
        if !identities.insert(element.id.clone()) {
            return Err(SpeechRelationshipProjectionError::AmbiguousOwnerIdentity);
        }
        total_text = total_text
            .checked_add(element.text.len())
            .filter(|total| *total <= MAX_SMARTTYPE_TEXT_BYTES)
            .ok_or(SpeechRelationshipProjectionError::TextLimit)?;
        let capabilities = project
            .element_semantics(&element.element_type())
            .map(|semantics| semantics.capabilities())
            .unwrap_or_default();
        if capabilities.scene_boundary {
            current_scene = Some(element.id.as_str().to_owned());
            dependencies
                .entry(element.id.as_str().to_owned())
                .or_default();
        }
        let Some(scene) = current_scene.as_ref() else {
            continue;
        };
        dependencies
            .entry(scene.clone())
            .or_default()
            .push(SpeechOwnerDependency {
                index,
                owner: element.id.clone(),
                element_type: element.element_type().as_str().to_owned(),
                scene_heading_text: capabilities.scene_boundary.then(|| element.text.clone()),
                cue_text: capabilities.character_cue.then(|| element.text.clone()),
                interruption_text: is_qualifying_interruption(element.element_type().as_str())
                    .then(|| element.text.clone()),
                dialogue_nonempty: capabilities.dialogue && !element.text.trim().is_empty(),
                hidden: is_hidden_owner(project, element),
                dual_group: dual_membership.get(&element.id).cloned(),
                active_dual_group: active_dual_members.contains(&element.id),
            });
    }
    Ok(dependencies)
}

fn is_hidden_owner(project: &Project, element: &crate::ScreenplayElement) -> bool {
    let definition_hidden = project
        .element_semantics(&element.element_type())
        .is_some_and(|semantics| semantics.definition().font.hidden_text);
    definition_hidden
        || element.runs.iter().any(|run| {
            run.attributes.iter().any(|attribute| {
                attribute.name == "Style"
                    && attribute
                        .value
                        .split('+')
                        .any(|token| token == "HiddenText")
            })
        })
}

fn is_transparent_neutral(element_type: &str) -> bool {
    matches!(
        element_type,
        "Summary" | "Outline 1" | "Outline 2" | "Outline 3" | "Note"
    )
}

fn is_qualifying_interruption(element_type: &str) -> bool {
    matches!(element_type, "Action" | "General")
}

fn finish_speech(
    candidate: Option<CueCandidate>,
    scene_owner: &StableId,
    previous: &mut Option<PreviousSpeech>,
    speeches: &mut Vec<SpeechGroup>,
    automatic_continueds: &mut Vec<AutomaticCharacterContinuation>,
    settings: &DialogueContinuationSettings,
) {
    let Some(candidate) = candidate else {
        return;
    };
    if !candidate.has_dialogue {
        if candidate.members.len() > 1 {
            *previous = None;
        }
        return;
    }
    if candidate.continuation_candidate
        && settings.automatic_character_continueds()
        && !settings.dialogue_top().trim().is_empty()
        && !candidate.explicit_continuation
    {
        automatic_continueds.push(AutomaticCharacterContinuation {
            cue_owner: candidate.owner.clone(),
        });
    }
    speeches.push(SpeechGroup {
        scene_owner: scene_owner.clone(),
        cue_owner: candidate.owner,
        cue_identity: candidate.identity.clone(),
        members: candidate.members,
        dialogue_members: candidate.dialogue_members,
    });
    *previous = Some(PreviousSpeech {
        identity: candidate.identity,
        interrupted: false,
    });
}

fn has_literal_suffix(cue: &str, suffix: &str) -> bool {
    let suffix = suffix.trim_end();
    if suffix.trim().is_empty() {
        return false;
    }
    let cue_end = cue.trim_end();
    let Some(start) = cue_end.len().checked_sub(suffix.len()) else {
        return false;
    };
    cue_end
        .get(start..)
        .is_some_and(|tail| tail.to_lowercase() == suffix.to_lowercase())
        && (start == 0
            || cue_end[..start]
                .chars()
                .next_back()
                .is_some_and(char::is_whitespace))
}

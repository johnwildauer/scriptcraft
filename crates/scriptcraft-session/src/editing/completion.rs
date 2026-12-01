//! Source-aware SmartType completion acceptance as one Session mutation.

use super::candidate::MutationValidationScope;
use super::smart_type::{
    effective_smart_type_selected_entry, smart_type_component_matches_prefix,
    SmartTypeRuntimePolicy,
};
use super::smart_type_learning::{
    build_smart_type_recognition, finalization_for_category, finalizations_for_owner,
};
use super::text::{replace_range, synchronize_body_typing_style};
use super::{EditError, EditingSession, Position, Selection};
use scriptcraft_model::{
    classify_smart_type_heading,
    formatted_text::{project_style_at_caret, RunBoundaryAffinity},
    parse_cue_identity, smart_type_completion_component, BodyOwner, Project, SmartTypeCategory,
    SmartTypeHeadingKind, StableId, MAX_SMARTTYPE_ENTRY_BYTES, MAX_TEXT_BYTES,
};
use std::ops::Range;
use std::sync::Arc;

/// Bounded semantic evidence captured by a completion surface. It contains no
/// widget/XML pointers; the document identity is Project's clone-stable token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeAcceptanceRequest {
    expected_document_identity: Arc<()>,
    expected_mutation_token: u64,
    expected_projection_generation: u64,
    expected_owner_id: StableId,
    expected_owner_text: String,
    expected_caret_offset: usize,
    component_range: Range<usize>,
    category: SmartTypeCategory,
    selected_item: String,
}

/// One-use, exact-evidence plan for explicit Tab completion preparation.
///
/// It is deliberately separate from both ordinary Tab policy and completion
/// acceptance: it can only prepare a component boundary and never selects an
/// entry.
#[derive(Debug)]
pub struct SmartTypeTabPreparation {
    expected_document_identity: Arc<()>,
    expected_mutation_token: u64,
    expected_projection_generation: u64,
    expected_work_generation: u64,
    expected_owner_id: StableId,
    expected_owner_index: usize,
    expected_owner_type: String,
    expected_owner_text: String,
    expected_selection: Selection,
    expected_policy: SmartTypeRuntimePolicy,
    category: SmartTypeCategory,
    insert_at: usize,
    insertion: String,
    final_caret: usize,
    proposed_text: String,
    component_range: Range<usize>,
}

impl SmartTypeTabPreparation {
    pub fn category(&self) -> SmartTypeCategory {
        self.category
    }

    pub fn changes_text(&self) -> bool {
        !self.insertion.is_empty()
    }

    fn same_plan(&self, other: &Self) -> bool {
        Arc::ptr_eq(
            &self.expected_document_identity,
            &other.expected_document_identity,
        ) && self.expected_mutation_token == other.expected_mutation_token
            && self.expected_projection_generation == other.expected_projection_generation
            && self.expected_work_generation == other.expected_work_generation
            && self.expected_owner_id == other.expected_owner_id
            && self.expected_owner_index == other.expected_owner_index
            && self.expected_owner_type == other.expected_owner_type
            && self.expected_owner_text == other.expected_owner_text
            && self.expected_selection == other.expected_selection
            && self.expected_policy == other.expected_policy
            && self.category == other.category
            && self.insert_at == other.insert_at
            && self.insertion == other.insertion
            && self.final_caret == other.final_caret
            && self.proposed_text == other.proposed_text
            && self.component_range == other.component_range
    }
}

impl SmartTypeAcceptanceRequest {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        expected_document_identity: Arc<()>,
        expected_mutation_token: u64,
        expected_projection_generation: u64,
        expected_owner_id: StableId,
        expected_owner_text: String,
        expected_caret_offset: usize,
        component_range: Range<usize>,
        category: SmartTypeCategory,
        selected_item: String,
    ) -> Result<Self, EditError> {
        if expected_owner_text.len() > MAX_TEXT_BYTES
            || selected_item.len() > MAX_SMARTTYPE_ENTRY_BYTES
            || expected_owner_text
                .chars()
                .any(|character| character == '\n' || character == '\r')
            || selected_item
                .chars()
                .any(|character| character == '\n' || character == '\r')
            || component_range.start > component_range.end
            || component_range.end != expected_caret_offset
            || expected_caret_offset > expected_owner_text.len()
            || !expected_owner_text.is_char_boundary(component_range.start)
            || !expected_owner_text.is_char_boundary(component_range.end)
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }
        Ok(Self {
            expected_document_identity,
            expected_mutation_token,
            expected_projection_generation,
            expected_owner_id,
            expected_owner_text,
            expected_caret_offset,
            component_range,
            category,
            selected_item,
        })
    }
}

#[derive(Debug)]
struct ResolvedReplacement {
    text: String,
    caret_offset: usize,
}

impl EditingSession {
    /// Builds a bounded, read-only explicit Tab plan from the current owner.
    /// Empty/unusable choices and every unsupported context return `None` so
    /// the desktop can dispatch the ordinary shared Tab decision unchanged.
    pub fn smart_type_tab_preparation(&self) -> Option<SmartTypeTabPreparation> {
        let policy = self.smart_type_runtime_policy();
        if !policy.enabled {
            return None;
        }
        let selection = self.selection;
        if selection.anchor != selection.focus {
            return None;
        }
        let caret = selection.focus;
        let project = &self.project;
        let owner = project.elements.get(caret.element)?;
        if owner.text.len() > MAX_TEXT_BYTES
            || owner
                .text
                .chars()
                .any(|character| matches!(character, '\n' | '\r'))
            || caret.offset > owner.text.len()
            || !owner.text.is_char_boundary(caret.offset)
        {
            return None;
        }
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        let projection = self.current_smart_type_projection();
        let work_generation = self.smart_type_projection_work_summary().generation;
        if !projection.belongs_to(project) || projection.generation() != work_generation {
            return None;
        }

        if capabilities.scene_boundary && policy.allows_matching(SmartTypeCategory::Times) {
            if let Some(plan) = self.scene_times_tab_preparation(
                owner,
                caret.element,
                caret.offset,
                selection,
                policy,
                projection.generation(),
                work_generation,
            ) {
                return Some(plan);
            }
        }

        if capabilities.character_cue
            && policy.allows_matching(SmartTypeCategory::Extensions)
            && policy.character_extension_tab
        {
            return self.character_extension_tab_preparation(
                owner,
                caret.element,
                caret.offset,
                selection,
                policy,
                projection.generation(),
                work_generation,
            );
        }
        None
    }

    /// Consumes one captured plan and publishes only its missing boundary bytes.
    /// A stale plan is rejected without rebasing or partially publishing it.
    pub fn prepare_smart_type_tab(
        &mut self,
        preparation: SmartTypeTabPreparation,
    ) -> Result<(), EditError> {
        let Some(live) = self.smart_type_tab_preparation() else {
            return Err(EditError::SmartTypeCompletionRejected);
        };
        if !preparation.same_plan(&live)
            || !Arc::ptr_eq(
                &preparation.expected_document_identity,
                self.project.layout_identity(),
            )
            || preparation.expected_mutation_token != self.mutation_token()
            || preparation.expected_selection != self.selection
            || preparation.expected_policy != self.smart_type_runtime_policy()
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }
        if !preparation.changes_text() {
            return Ok(());
        }

        let owner = self
            .project
            .elements
            .get(preparation.expected_owner_index)
            .ok_or(EditError::SmartTypeCompletionRejected)?;
        if owner.id != preparation.expected_owner_id
            || owner.element_type.as_str() != preparation.expected_owner_type
            || owner.text != preparation.expected_owner_text
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }
        let finalizations = if self.smart_type_learning_allowed() {
            finalization_for_category(
                &self.project,
                preparation.expected_owner_index,
                &preparation.expected_owner_text,
                match preparation.category {
                    SmartTypeCategory::Times => SmartTypeCategory::Locations,
                    SmartTypeCategory::Extensions => SmartTypeCategory::Characters,
                    category => category,
                },
            )
            .into_iter()
            .collect()
        } else {
            Vec::new()
        };
        let start = Position {
            element: preparation.expected_owner_index,
            offset: preparation.insert_at,
        };
        let end = start;
        let selection_before = preparation.expected_selection;
        let expected_id = preparation.expected_owner_id.clone();
        let expected_type = preparation.expected_owner_type.clone();
        let expected_text = preparation.expected_owner_text.clone();
        let proposed_text = preparation.proposed_text.clone();
        let insertion = preparation.insertion.clone();
        let target_selection = Selection::caret(Position {
            element: preparation.expected_owner_index,
            offset: preparation.final_caret,
        });
        let expected_category = preparation.category;
        let expected_component = preparation.component_range.clone();
        let final_caret = preparation.final_caret;
        let typing_style = self.body_typing_style;
        self.mutate_with_smart_type_finalization(
            MutationValidationScope::SingleParagraph,
            false,
            finalizations,
            move |candidate, selection, _, _| {
                if *selection != selection_before {
                    return Err(EditError::SmartTypeCompletionRejected);
                }
                let candidate_owner = candidate
                    .elements
                    .get(start.element)
                    .ok_or(EditError::SmartTypeCompletionRejected)?;
                if candidate_owner.id != expected_id
                    || candidate_owner.element_type.as_str() != expected_type
                    || candidate_owner.text != expected_text
                {
                    return Err(EditError::SmartTypeCompletionRejected);
                }
                let insertion_style = project_style_at_caret(
                    &candidate_owner.text,
                    &candidate_owner.runs,
                    start.offset,
                    RunBoundaryAffinity::Right,
                    typing_style,
                )
                .map_err(EditError::FormattedText)?;
                replace_range(candidate, start, end, &insertion)?;
                synchronize_body_typing_style(candidate, start, &insertion, insertion_style)?;
                let prepared_owner = candidate
                    .elements
                    .get(start.element)
                    .ok_or(EditError::SmartTypeCompletionRejected)?;
                if prepared_owner.text != proposed_text {
                    return Err(EditError::SmartTypeCompletionRejected);
                }
                let capabilities = candidate
                    .element_semantics(&prepared_owner.element_type())
                    .ok_or(EditError::SmartTypeCompletionRejected)?
                    .capabilities();
                let component = smart_type_completion_component(
                    &prepared_owner.text,
                    final_caret,
                    candidate.smart_type(),
                    capabilities,
                )
                .map_err(|_| EditError::SmartTypeCompletionRejected)?
                .filter(|component| {
                    component.category == expected_category && component.range == expected_component
                })
                .ok_or(EditError::SmartTypeCompletionRejected)?;
                let _ = component;
                Ok(target_selection)
            },
        )
    }

    fn scene_times_tab_preparation(
        &self,
        owner: &BodyOwner,
        owner_index: usize,
        caret: usize,
        selection: Selection,
        policy: SmartTypeRuntimePolicy,
        projection_generation: u64,
        work_generation: u64,
    ) -> Option<SmartTypeTabPreparation> {
        let project = &self.project;
        let configured = project.smart_type();
        let separator = configured.time_separator();
        if separator.is_empty()
            || separator.trim().is_empty()
            || !owner.text.get(caret..)?.chars().all(char::is_whitespace)
        {
            return None;
        }
        let defaults = scriptcraft_fdx::builtin_smart_type_defaults().ok()?;
        let recognition = build_smart_type_recognition(configured, &defaults).ok()?;
        let heading = classify_smart_type_heading(&owner.text, &recognition).ok()?;
        if matches!(
            heading.kind,
            SmartTypeHeadingKind::Ambiguous
                | SmartTypeHeadingKind::Unsupported
                | SmartTypeHeadingKind::RecognizedTime
        ) || heading.intro.is_none()
            || !heading
                .location
                .as_ref()
                .and_then(|range| owner.text.get(range.clone()))
                .is_some_and(|location| !location.trim().is_empty())
        {
            return None;
        }
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        if !capabilities.scene_boundary {
            return None;
        }

        let live_component =
            smart_type_completion_component(&owner.text, caret, configured, capabilities)
                .ok()
                .flatten()
                .filter(|component| component.category == SmartTypeCategory::Times);
        let (insertion, proposed_text, final_caret, component_range) = if let Some(component) =
            live_component
        {
            if heading.time.is_none() || heading.time.as_ref() != Some(&component.range) {
                return None;
            }
            let prefix = owner.text.get(component.range.clone())?;
            if !self.has_usable_tab_choice(
                owner,
                SmartTypeCategory::Times,
                prefix,
                &owner.text,
                component.range.clone(),
                caret,
            ) {
                return None;
            }
            (String::new(), owner.text.clone(), caret, component.range)
        } else {
            if heading.time_separator.is_some() {
                // A configured separator is already present. Without the shared
                // component at the actual caret, do not manufacture a caret move.
                return None;
            }
            if !matches!(
                heading.kind,
                SmartTypeHeadingKind::IntroWithLocation
                    | SmartTypeHeadingKind::DanglingTimeSeparator
            ) {
                return None;
            }
            let (matched, suffix_start) = longest_separator_suffix(&owner.text, separator);
            if let Some(progress) = heading.time_separator_progress.as_ref() {
                let source = owner.text.get(progress.range.clone())?;
                if source.len() != progress.matched_bytes
                    || !separator.starts_with(source)
                    || progress.range.end > owner.text.len()
                {
                    return None;
                }
            }
            let location = heading.location.as_ref()?;
            if suffix_start < location.start
                || owner
                    .text
                    .get(location.start..suffix_start)?
                    .trim()
                    .is_empty()
                || !owner
                    .text
                    .get(location.end.min(suffix_start)..suffix_start)?
                    .trim()
                    .is_empty()
            {
                return None;
            }
            let missing = separator.get(matched..)?;
            if missing.is_empty() {
                return None;
            }
            let mut proposed = owner.text.clone();
            proposed.try_reserve(missing.len()).ok()?;
            proposed.push_str(missing);
            if proposed.len() > MAX_TEXT_BYTES {
                return None;
            }
            let final_caret = proposed.len();
            let proposed_component =
                smart_type_completion_component(&proposed, final_caret, configured, capabilities)
                    .ok()
                    .flatten()
                    .filter(|component| component.category == SmartTypeCategory::Times)?;
            if !proposed_component.range.is_empty() {
                return None;
            }
            if !self.has_usable_tab_choice(
                owner,
                SmartTypeCategory::Times,
                "",
                &proposed,
                proposed_component.range.clone(),
                final_caret,
            ) {
                return None;
            }
            (
                missing.to_owned(),
                proposed,
                final_caret,
                proposed_component.range,
            )
        };
        Some(self.tab_plan(
            owner,
            owner_index,
            selection,
            policy,
            projection_generation,
            work_generation,
            SmartTypeCategory::Times,
            insertion,
            final_caret,
            proposed_text,
            component_range,
        ))
    }

    fn character_extension_tab_preparation(
        &self,
        owner: &BodyOwner,
        owner_index: usize,
        caret: usize,
        selection: Selection,
        policy: SmartTypeRuntimePolicy,
        projection_generation: u64,
        work_generation: u64,
    ) -> Option<SmartTypeTabPreparation> {
        let project = &self.project;
        let semantics = project.element_semantics(&owner.element_type())?;
        let capabilities = semantics.capabilities();
        if !capabilities.character_cue {
            return None;
        }
        let defaults = scriptcraft_fdx::builtin_smart_type_defaults().ok()?;
        let recognition = build_smart_type_recognition(project.smart_type(), &defaults).ok()?;
        let extensions = recognition.list(SmartTypeCategory::Extensions).entries();
        let existing_component =
            smart_type_completion_component(&owner.text, caret, project.smart_type(), capabilities)
                .ok()
                .flatten()
                .filter(|component| component.category == SmartTypeCategory::Extensions);
        let (insertion, proposed_text, final_caret, component_range, prefix) =
            if let Some(component) = existing_component {
                let suffix = owner.text.get(caret..)?;
                if !suffix.is_empty()
                    && !suffix
                        .strip_prefix(')')
                        .is_some_and(|tail| tail.trim().is_empty())
                {
                    return None;
                }
                let prefix = owner.text.get(component.range.clone())?;
                (
                    String::new(),
                    owner.text.clone(),
                    caret,
                    component.range,
                    prefix.to_owned(),
                )
            } else {
                let trimmed_end = owner.text.trim_end().len();
                let cue = parse_cue_identity(&owner.text, extensions).ok()??;
                let name = owner.text.get(cue.authored_name.clone())?;
                if name.trim().is_empty()
                    || name.chars().any(|character| matches!(character, '(' | ')'))
                {
                    return None;
                }
                let logical_end = cue
                    .recognized_extensions
                    .last()
                    .map_or(cue.authored_name.end, |range| range.end);
                if caret < logical_end
                    || caret > owner.text.len()
                    || !owner.text.get(caret..)?.chars().all(char::is_whitespace)
                    || !owner.text.get(logical_end..trimmed_end)?.trim().is_empty()
                {
                    return None;
                }
                let insertion = if owner
                    .text
                    .chars()
                    .next_back()
                    .is_some_and(char::is_whitespace)
                {
                    "(".to_owned()
                } else {
                    " (".to_owned()
                };
                let mut proposed = owner.text.clone();
                proposed.try_reserve(insertion.len()).ok()?;
                proposed.push_str(&insertion);
                if proposed.len() > MAX_TEXT_BYTES {
                    return None;
                }
                let final_caret = proposed.len();
                let component = smart_type_completion_component(
                    &proposed,
                    final_caret,
                    project.smart_type(),
                    capabilities,
                )
                .ok()
                .flatten()
                .filter(|component| component.category == SmartTypeCategory::Extensions)?;
                (
                    insertion,
                    proposed,
                    final_caret,
                    component.range,
                    String::new(),
                )
            };
        if !self.has_usable_tab_choice(
            owner,
            SmartTypeCategory::Extensions,
            &prefix,
            &proposed_text,
            component_range.clone(),
            final_caret,
        ) {
            return None;
        }
        Some(self.tab_plan(
            owner,
            owner_index,
            selection,
            policy,
            projection_generation,
            work_generation,
            SmartTypeCategory::Extensions,
            insertion,
            final_caret,
            proposed_text,
            component_range,
        ))
    }

    fn has_usable_tab_choice(
        &self,
        owner: &BodyOwner,
        category: SmartTypeCategory,
        prefix: &str,
        canonical_text: &str,
        component_range: Range<usize>,
        caret: usize,
    ) -> bool {
        if self.smart_type_has_exact_component_match(category, prefix) {
            return false;
        }
        self.smart_type_suggestions(category, prefix, None)
            .into_iter()
            .any(|entry| {
                effective_smart_type_selected_entry(self.project.smart_type(), category, &entry)
                    .is_some_and(|authoritative| authoritative == entry)
                    && replacement_for_component(
                        &self.project,
                        owner,
                        canonical_text,
                        component_range.clone(),
                        caret,
                        category,
                        &entry,
                    )
                    .is_some()
            })
    }

    #[allow(clippy::too_many_arguments)]
    fn tab_plan(
        &self,
        owner: &BodyOwner,
        owner_index: usize,
        selection: Selection,
        policy: SmartTypeRuntimePolicy,
        projection_generation: u64,
        work_generation: u64,
        category: SmartTypeCategory,
        insertion: String,
        final_caret: usize,
        proposed_text: String,
        component_range: Range<usize>,
    ) -> SmartTypeTabPreparation {
        SmartTypeTabPreparation {
            expected_document_identity: Arc::clone(self.project.layout_identity()),
            expected_mutation_token: self.mutation_token(),
            expected_projection_generation: projection_generation,
            expected_work_generation: work_generation,
            expected_owner_id: owner.id.clone(),
            expected_owner_index: owner_index,
            expected_owner_type: owner.element_type.as_str().to_owned(),
            expected_owner_text: owner.text.clone(),
            expected_selection: selection,
            expected_policy: policy,
            category,
            insert_at: owner.text.len(),
            insertion,
            final_caret,
            proposed_text,
            component_range,
        }
    }

    /// Revalidates the live source and commits one completion replacement.
    /// Stale or ineligible requests are rejected before candidate publication.
    pub fn accept_smart_type_completion(
        &mut self,
        request: SmartTypeAcceptanceRequest,
    ) -> Result<(), EditError> {
        if !self
            .smart_type_runtime_policy()
            .allows_matching(request.category)
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }
        let project = &self.project;
        if !Arc::ptr_eq(
            &request.expected_document_identity,
            project.layout_identity(),
        ) || request.expected_mutation_token != self.mutation_token()
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }
        let projection = self.current_smart_type_projection();
        if !projection.belongs_to(project)
            || projection.generation() != request.expected_projection_generation
            || self.smart_type_projection_work_summary().generation
                != request.expected_projection_generation
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }

        let owner_matches = project
            .elements
            .iter()
            .enumerate()
            .filter(|(_, owner)| owner.id == request.expected_owner_id)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let [owner_index] = owner_matches.as_slice() else {
            return Err(EditError::SmartTypeCompletionRejected);
        };
        let owner = &project.elements[*owner_index];
        if owner.text != request.expected_owner_text
            || self.selection
                != Selection::caret(Position {
                    element: *owner_index,
                    offset: request.expected_caret_offset,
                })
        {
            return Err(EditError::SmartTypeCompletionRejected);
        }

        let Some(replacement) = resolve_replacement(project, owner, &request) else {
            return Err(EditError::SmartTypeCompletionRejected);
        };
        let expected_range = request.component_range.clone();
        let insertion = replacement.text;
        let caret_offset = replacement.caret_offset;
        let typing_style = self.body_typing_style;
        let start = Position {
            element: *owner_index,
            offset: expected_range.start,
        };
        let end = Position {
            element: *owner_index,
            offset: expected_range.end,
        };
        let target_selection = Selection::caret(Position {
            element: *owner_index,
            offset: caret_offset,
        });
        let finalizations = if self.smart_type_learning_allowed() {
            let finalized_text = format!(
                "{}{}{}",
                &owner.text[..expected_range.start],
                insertion,
                &owner.text[expected_range.end..]
            );
            let finalized_identity =
                scriptcraft_model::SmartTypeIdentity::from_entry(&request.selected_item).ok();
            finalizations_for_owner(project, *owner_index, &finalized_text)
                .into_iter()
                .filter(|evidence| evidence.category == request.category)
                .filter(|evidence| {
                    let Some(value) = finalized_text.get(evidence.range.clone()) else {
                        return false;
                    };
                    finalized_identity.as_ref().is_some_and(|identity| {
                        scriptcraft_model::SmartTypeIdentity::from_entry(value)
                            .ok()
                            .as_ref()
                            == Some(identity)
                    })
                })
                .take(1)
                .collect()
        } else {
            Vec::new()
        };
        self.mutate_with_smart_type_finalization(
            MutationValidationScope::SingleParagraph,
            false,
            finalizations,
            move |candidate, _, _, _| {
                let candidate_owner = candidate
                    .elements
                    .get(start.element)
                    .ok_or(EditError::InvalidElement)?;
                if candidate_owner.id != request.expected_owner_id
                    || candidate_owner.text != request.expected_owner_text
                {
                    return Err(EditError::SmartTypeCompletionRejected);
                }
                let insertion_style = project_style_at_caret(
                    &candidate_owner.text,
                    &candidate_owner.runs,
                    start.offset,
                    RunBoundaryAffinity::Right,
                    typing_style,
                )
                .map_err(EditError::FormattedText)?;
                replace_range(candidate, start, end, &insertion)?;
                if !insertion.is_empty() {
                    synchronize_body_typing_style(candidate, start, &insertion, insertion_style)?;
                }
                Ok(target_selection)
            },
        )
    }
}

fn resolve_replacement(
    project: &Project,
    owner: &BodyOwner,
    request: &SmartTypeAcceptanceRequest,
) -> Option<ResolvedReplacement> {
    let range = request.component_range.clone();
    let caret = request.expected_caret_offset;
    let text = owner.text.as_str();
    let typed = text.get(range.clone())?;
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    let result = replacement_for_component(
        project,
        owner,
        text,
        range,
        caret,
        request.category,
        &request.selected_item,
    )?;
    let authoritative = effective_smart_type_selected_entry(
        project.smart_type(),
        request.category,
        &request.selected_item,
    )?;
    if authoritative != request.selected_item
        || !smart_type_component_matches_prefix(request.category, authoritative, typed)
    {
        return None;
    }
    Some(result)
}

fn replacement_for_component(
    project: &Project,
    owner: &BodyOwner,
    text: &str,
    range: Range<usize>,
    caret: usize,
    category: SmartTypeCategory,
    selected_item: &str,
) -> Option<ResolvedReplacement> {
    if range.start > range.end
        || range.end != caret
        || caret > text.len()
        || !text.is_char_boundary(range.start)
        || !text.is_char_boundary(range.end)
        || text.len() > MAX_TEXT_BYTES
        || text
            .chars()
            .any(|character| matches!(character, '\n' | '\r'))
    {
        return None;
    }
    let typed = text.get(range.clone())?;
    let semantics = project.element_semantics(&owner.element_type())?;
    let capabilities = semantics.capabilities();
    let component =
        smart_type_completion_component(text, caret, project.smart_type(), capabilities).ok()??;
    if component.category != category || component.range != range {
        return None;
    }

    let result = match category {
        SmartTypeCategory::Characters if capabilities.character_cue => {
            let insertion = selected_item.to_owned();
            let final_caret = range.start.saturating_add(insertion.len());
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        SmartTypeCategory::Extensions if capabilities.character_cue => {
            text[..caret].rfind('(')?;
            let suffix = text.get(caret..)?;
            if !suffix.is_empty()
                && !suffix
                    .strip_prefix(')')
                    .is_some_and(|tail| tail.trim().is_empty())
            {
                return None;
            }
            let inner = extension_inner(selected_item)?;
            let close = !suffix.starts_with(')');
            let insertion = format!("{}{}", inner, if close { ")" } else { "" });
            let final_caret = range.start.saturating_add(inner.len()).saturating_add(1);
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        SmartTypeCategory::SceneIntros if capabilities.scene_boundary => {
            let separator = project.smart_type().scene_intro_separator();
            if separator.is_empty() {
                return None;
            }
            let append_separator = !text[caret..].starts_with(separator);
            let insertion = if append_separator {
                format!("{}{}", selected_item, separator)
            } else {
                selected_item.to_owned()
            };
            let final_caret = range.start.saturating_add(insertion.len());
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        SmartTypeCategory::Locations if capabilities.scene_boundary => {
            let insertion = selected_item.to_owned();
            let final_caret = range.start.saturating_add(insertion.len());
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        SmartTypeCategory::Times if capabilities.scene_boundary => {
            let insertion = selected_item.to_owned();
            let final_caret = range.start.saturating_add(insertion.len());
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        SmartTypeCategory::Transitions if capabilities.transition => {
            let insertion = selected_item.to_owned();
            let final_caret = range.start.saturating_add(insertion.len());
            ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            }
        }
        _ => return None,
    };

    if !smart_type_component_matches_prefix(category, selected_item, typed) {
        return None;
    }
    if result
        .text
        .chars()
        .any(|character| character == '\n' || character == '\r')
    {
        return None;
    }
    if matches!(
        category,
        SmartTypeCategory::SceneIntros | SmartTypeCategory::Times
    ) {
        let candidate_text = format!(
            "{}{}{}",
            &text[..range.start],
            result.text,
            &text[range.end..]
        );
        let heading = classify_smart_type_heading(&candidate_text, project.smart_type()).ok()?;
        match category {
            SmartTypeCategory::SceneIntros => {
                let expected_intro = range.start..range.start.saturating_add(selected_item.len());
                if heading.intro != Some(expected_intro)
                    || matches!(
                        heading.kind,
                        SmartTypeHeadingKind::Ambiguous
                            | SmartTypeHeadingKind::Unsupported
                            | SmartTypeHeadingKind::IntroPrefix
                    )
                {
                    return None;
                }
            }
            SmartTypeCategory::Times if heading.kind == SmartTypeHeadingKind::RecognizedTime => {
                let expected_time = range.start..range.start.saturating_add(selected_item.len());
                if heading.time != Some(expected_time) {
                    return None;
                }
            }
            SmartTypeCategory::Times => return None,
            _ => return None,
        }
    }
    Some(result)
}

fn extension_inner(value: &str) -> Option<&str> {
    match (value.starts_with('('), value.ends_with(')')) {
        (true, true) => {
            let inner = value.strip_prefix('(')?.strip_suffix(')')?;
            (!inner
                .chars()
                .any(|character| matches!(character, '(' | ')')))
            .then_some(inner)
        }
        (false, false) => (!value
            .chars()
            .any(|character| matches!(character, '(' | ')')))
        .then_some(value),
        _ => None,
    }
}

fn longest_separator_suffix(text: &str, separator: &str) -> (usize, usize) {
    let mut best = (0, text.len());
    if separator.is_empty() || text.is_empty() {
        return best;
    }
    let minimum_start = text.len().saturating_sub(separator.len().saturating_sub(1));
    for (start, _) in text
        .char_indices()
        .filter(|(start, _)| *start >= minimum_start)
    {
        let Some(suffix) = text.get(start..) else {
            continue;
        };
        if suffix.is_empty()
            || suffix.len() >= separator.len()
            || !separator.is_char_boundary(suffix.len())
            || !separator.starts_with(suffix)
        {
            continue;
        }
        if suffix.len() > best.0 {
            best = (suffix.len(), start);
        }
    }
    best
}

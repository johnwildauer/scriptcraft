//! Source-aware SmartType completion acceptance as one Session mutation.

use super::candidate::MutationValidationScope;
use super::smart_type::fresh_smart_type_suggestions;
use super::text::{replace_range, synchronize_body_typing_style};
use super::{EditError, EditingSession, Position, Selection};
use scriptcraft_model::{
    formatted_text::{project_style_at_caret, RunBoundaryAffinity},
    parse_cue_identity, parse_scene_heading, BodyOwner, Project, SceneHeadingParse,
    SmartTypeCategory, StableId, MAX_SMARTTYPE_ENTRY_BYTES, MAX_TEXT_BYTES,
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
            || expected_owner_text.chars().any(|character| character == '\n' || character == '\r')
            || selected_item.chars().any(|character| character == '\n' || character == '\r')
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
    /// Revalidates the live source and commits one completion replacement.
    /// Stale or ineligible requests are rejected before candidate publication.
    pub fn accept_smart_type_completion(
        &mut self,
        request: SmartTypeAcceptanceRequest,
    ) -> Result<(), EditError> {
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
        self.mutate(MutationValidationScope::SingleParagraph, move |candidate, _, _, _| {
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
        })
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
    let semantics = project.element_semantics(&owner.element_type())?;
    let capabilities = semantics.capabilities();
    let extensions = project
        .smart_type()
        .list(SmartTypeCategory::Extensions)
        .entries();

    let (prefix, result) = match request.category {
        SmartTypeCategory::Characters if capabilities.character_cue => {
            if has_unclosed_opening_parenthesis(&text[..caret]) {
                return None;
            }
            let identity = parse_cue_identity(text, extensions).ok().flatten();
            let eligible_range = if let Some(identity) = identity {
                if caret != identity.authored_name.end {
                    return None;
                }
                identity.authored_name
            } else {
                let start = leading_trim_offset(text);
                if !text.trim().is_empty() || caret != text.len() {
                    return None;
                }
                start..caret
            };
            if range != eligible_range {
                return None;
            }
            let insertion = request.selected_item.clone();
            let final_caret = range.start.saturating_add(insertion.len());
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        SmartTypeCategory::Extensions if capabilities.character_cue => {
            let open = text[..caret].rfind('(')?;
            if range.start != open + 1
                || range.end != caret
                || text[open + 1..caret].chars().any(|character| character == '(' || character == ')')
            {
                return None;
            }
            let base = text[..open].trim_end();
            parse_cue_identity(base, extensions).ok().flatten()?;
            let suffix = text.get(caret..)?;
            if suffix.starts_with('(') {
                return None;
            }
            let inner = parenthetical_inner(&request.selected_item);
            let close = !suffix.starts_with(')');
            let insertion = format!("{}{}", inner, if close { ")" } else { "" });
            let final_caret = range.start.saturating_add(inner.len()).saturating_add(1);
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        SmartTypeCategory::SceneIntros if capabilities.scene_boundary => {
            if range.start != leading_trim_offset(text)
                || !text[..range.start].trim().is_empty()
                || !(text[caret..].is_empty()
                    || text[caret..].starts_with(project.smart_type().scene_intro_separator()))
            {
                return None;
            }
            let separator = project.smart_type().scene_intro_separator();
            if separator.is_empty() {
                return None;
            }
            match parse_scene_heading(text, project.smart_type()).ok()? {
                SceneHeadingParse::Components(components) => {
                    if components.intro.as_ref() != Some(&range) {
                        return None;
                    }
                }
                SceneHeadingParse::UnknownLocation(_) => {}
                SceneHeadingParse::Ambiguous | SceneHeadingParse::DisabledSeparators => return None,
            }
            let append_separator = !text[caret..].starts_with(separator);
            let insertion = if append_separator {
                format!("{}{}", request.selected_item, separator)
            } else {
                request.selected_item.clone()
            };
            let final_caret = range.start.saturating_add(insertion.len());
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        SmartTypeCategory::Locations if capabilities.scene_boundary => {
            let parsed = parse_scene_heading(text, project.smart_type()).ok()?;
            let component_range = match parsed {
                SceneHeadingParse::Components(components) => components.location,
                SceneHeadingParse::UnknownLocation(location) => location,
                SceneHeadingParse::Ambiguous | SceneHeadingParse::DisabledSeparators => return None,
            };
            if range != component_range || caret != component_range.end {
                return None;
            }
            let insertion = request.selected_item.clone();
            let final_caret = range.start.saturating_add(insertion.len());
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        SmartTypeCategory::Times if capabilities.scene_boundary => {
            let separator = project.smart_type().time_separator();
            if separator.is_empty() || text[caret..].trim().len() != 0 {
                return None;
            }
            let separator_start = text[..caret].rfind(separator)?;
            let component_start = separator_start.checked_add(separator.len())?;
            if range != (component_start..caret) {
                return None;
            }
            match parse_scene_heading(&text[..separator_start], project.smart_type()).ok()? {
                SceneHeadingParse::Components(_) | SceneHeadingParse::UnknownLocation(_) => {}
                SceneHeadingParse::Ambiguous | SceneHeadingParse::DisabledSeparators => return None,
            }
            let insertion = request.selected_item.clone();
            let final_caret = range.start.saturating_add(insertion.len());
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        SmartTypeCategory::Transitions if capabilities.transition => {
            if range.start != leading_trim_offset(text)
                || !text[caret..].trim().is_empty()
                || caret != range.end
            {
                return None;
            }
            let insertion = request.selected_item.clone();
            let final_caret = range.start.saturating_add(insertion.len());
            (typed.to_owned(), ResolvedReplacement {
                text: insertion,
                caret_offset: final_caret,
            })
        }
        _ => return None,
    };

    let query_prefix = if request.category == SmartTypeCategory::Extensions {
        ""
    } else {
        &prefix
    };
    let suggestions = fresh_smart_type_suggestions(
        project,
        request.category,
        query_prefix,
        Some(owner.id.as_str()),
    )?;
    if !suggestions
        .iter()
        .any(|suggestion| suggestion == &request.selected_item)
    {
        return None;
    }
    if request.category == SmartTypeCategory::Extensions
        && !parenthetical_inner(&request.selected_item)
            .to_lowercase()
            .starts_with(&prefix.to_lowercase())
    {
        return None;
    }
    if result
        .text
        .chars()
        .any(|character| character == '\n' || character == '\r')
    {
        return None;
    }
    if matches!(request.category, SmartTypeCategory::SceneIntros | SmartTypeCategory::Times) {
        let candidate_text = format!("{}{}{}", &text[..range.start], result.text, &text[range.end..]);
        match (request.category, parse_scene_heading(&candidate_text, project.smart_type()).ok()?) {
            (SmartTypeCategory::SceneIntros, SceneHeadingParse::Components(components)) => {
                let expected_intro = range.start
                    ..range.start.saturating_add(request.selected_item.len());
                if components.intro != Some(expected_intro) {
                    return None;
                }
            }
            (SmartTypeCategory::SceneIntros, SceneHeadingParse::UnknownLocation(_)) => {}
            (SmartTypeCategory::Times, SceneHeadingParse::Components(components)) => {
                let expected_time = range.start
                    ..range.start.saturating_add(request.selected_item.len());
                if components.time != Some(expected_time) {
                    return None;
                }
            }
            (SmartTypeCategory::Times, _) => return None,
            _ => return None,
        }
    }
    Some(result)
}

fn leading_trim_offset(text: &str) -> usize {
    text.len().saturating_sub(text.trim_start().len())
}

fn has_unclosed_opening_parenthesis(text: &str) -> bool {
    match (text.rfind('('), text.rfind(')')) {
        (Some(open), Some(close)) => open > close,
        (Some(_), None) => true,
        _ => false,
    }
}

fn parenthetical_inner(value: &str) -> &str {
    value
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
        .unwrap_or(value)
}

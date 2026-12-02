//! Settings-only Apply Template as one ordinary session candidate.

use super::definitions::{ElementDefinitionCandidate, ElementTypeRemapping};
use super::{EditError, EditingSession};
use scriptcraft_fdx::{
    extract_element_template_settings, instantiate_builtin_template, BuiltinTemplateId,
    ElementTemplateSettings,
};
use scriptcraft_model::{DocumentElementDefinitions, ElementTypeKey, Project};
use std::collections::BTreeSet;
use std::fmt;

/// The publication result of one Apply Template attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyTemplateOutcome {
    /// The generic definition candidate changed and was published once.
    Changed,
    /// The complete candidate was equal to the current session state.
    NoOp,
}

/// Bounded, privacy-safe failure categories for built-in and lower-level Apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyTemplateError {
    /// The selected built-in could not be loaded through the common reader.
    TargetLoadFailed,
    /// The loaded built-in could not be reduced to bounded template settings.
    TargetExtractionFailed,
    /// The current and target definition/type projections could not be planned.
    PlanningFailed,
    /// The detached generic candidate failed source projection or validation.
    CandidateRejected,
}

impl fmt::Display for ApplyTemplateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TargetLoadFailed => "built-in template loading failed",
            Self::TargetExtractionFailed => "built-in template extraction failed",
            Self::PlanningFailed => "template application planning failed",
            Self::CandidateRejected => "template application candidate was rejected",
        })
    }
}

impl std::error::Error for ApplyTemplateError {}

impl EditingSession {
    /// Loads and applies one built-in template through the common FDX loader
    /// and settings-only extraction path. The full target document is dropped
    /// before the current session is planned or mutated.
    pub fn apply_builtin_template(
        &mut self,
        id: BuiltinTemplateId,
    ) -> Result<ApplyTemplateOutcome, ApplyTemplateError> {
        let template = {
            let document = instantiate_builtin_template(id)
                .map_err(|_| ApplyTemplateError::TargetLoadFailed)?;
            extract_element_template_settings(&document)
                .map_err(|_| ApplyTemplateError::TargetExtractionFailed)?
        };

        self.apply_element_template_settings(&template)
    }

    /// Applies detached template settings through one ordinary undoable session
    /// candidate. The current clean baseline, selections, storage target, and
    /// filesystem are not replaced or otherwise changed by this operation.
    pub fn apply_element_template_settings(
        &mut self,
        template: &ElementTemplateSettings,
    ) -> Result<ApplyTemplateOutcome, ApplyTemplateError> {
        let mut candidate =
            plan_element_template_application(&self.project, template.definitions())
                .map_err(|_| ApplyTemplateError::PlanningFailed)?;

        if self.project.preservation.is_some() {
            candidate.retained_settings_replacement = Some(template.retained_settings().to_vec());
        }

        let previous_mutation_token = self.mutation_token;
        self.replace_element_definitions_and_remap_types(candidate)
            .map_err(|_| ApplyTemplateError::CandidateRejected)?;

        if self.mutation_token == previous_mutation_token {
            Ok(ApplyTemplateOutcome::NoOp)
        } else {
            Ok(ApplyTemplateOutcome::Changed)
        }
    }
}

fn plan_element_template_application(
    current: &Project,
    target: &DocumentElementDefinitions,
) -> Result<ElementDefinitionCandidate, EditError> {
    current
        .element_definitions()
        .validate()
        .map_err(|_| EditError::InvalidDefinitionCandidate)?;
    target
        .validate()
        .map_err(|_| EditError::InvalidDefinitionCandidate)?;

    let action_keys = target
        .iter()
        .filter(|definition| definition.key.as_str() == "Action")
        .map(|definition| definition.key.clone())
        .collect::<Vec<_>>();
    let [action_key] = action_keys.as_slice() else {
        return Err(EditError::InvalidDefinitionCandidate);
    };

    let body_remappings = plan_surface_remappings(
        current.elements.iter().map(|owner| owner.element_type()),
        current.element_definitions(),
        target,
        action_key,
    )?;
    let title_remappings = plan_surface_remappings(
        current
            .title_page
            .iter()
            .filter_map(|paragraph| paragraph.element_type()),
        current.element_definitions(),
        target,
        action_key,
    )?;

    Ok(ElementDefinitionCandidate {
        definitions: target.iter().cloned().collect(),
        body_remappings,
        title_remappings,
        retained_settings_replacement: None,
    })
}

fn plan_surface_remappings(
    current_keys: impl IntoIterator<Item = ElementTypeKey>,
    current_definitions: &DocumentElementDefinitions,
    target_definitions: &DocumentElementDefinitions,
    action_key: &ElementTypeKey,
) -> Result<Vec<ElementTypeRemapping>, EditError> {
    let mut seen_unmatched = BTreeSet::new();
    let mut remappings = Vec::new();

    for current_key in current_keys {
        if current_definitions.get(&current_key).is_none() {
            return Err(EditError::InvalidDefinitionCandidate);
        }
        if target_definitions.get(&current_key).is_some() {
            continue;
        }

        // Phase 3 represents remapping by exact source key, so one explicit
        // mapping covers every current owner sharing that key on this surface.
        if seen_unmatched.insert(current_key.clone()) {
            if target_definitions.get(action_key).is_none() {
                return Err(EditError::InvalidDefinitionCandidate);
            }
            remappings.push(ElementTypeRemapping::new(current_key, action_key.clone()));
        }
    }

    Ok(remappings)
}

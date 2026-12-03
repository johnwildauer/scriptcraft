use super::candidate::MutationValidationScope;
use super::policy::is_delimiter_only_parenthetical;
use super::smart_type_learning::finalizations_for_owner;
use super::structure::{
    clear_body_paragraph_formatting, insert_body_owner, insert_tab_owner_below,
    repair_tab_parenthetical_in_project, split_at, split_id, update_preserved_type,
};
use super::text::replace_range;
use super::{validate_full_candidate, EditError, EditPolicy, EditingSession, Position, Selection};
use scriptcraft_model::{
    dual_dialogue, BodyOwner, ElementTypeKey, MacroSettings, MacroSlot, ModelError, Project,
    ScreenplayElement,
};
use std::collections::BTreeSet;
use std::sync::Arc;

fn parenthetical(project: &Project, key: &ElementTypeKey, policy: &EditPolicy) -> bool {
    policy.auto_parenthetical
        && project
            .element_semantics(key)
            .is_some_and(|semantics| semantics.capabilities().parenthetical)
}

fn leave_paragraph(
    project: &mut Project,
    at: Position,
    current: &ElementTypeKey,
    policy: &EditPolicy,
) -> Result<(), EditError> {
    let paren = parenthetical(project, current, policy);
    let owner = project
        .elements
        .get(at.element)
        .ok_or(EditError::InvalidElement)?;
    let suffix = owner
        .text
        .get(at.offset..)
        .ok_or(EditError::InvalidUtf8Boundary)?;
    let end = Position {
        element: at.element,
        offset: owner.text.len(),
    };
    let blank = suffix.chars().all(char::is_whitespace);
    let closing_only = paren && suffix.trim_end() == ")";
    if blank && at.offset < end.offset {
        replace_range(project, at, end, "")?;
    } else if !blank && !closing_only {
        split_at(project, at, current.clone())?;
    }
    if paren
        && project
            .elements
            .get(at.element)
            .ok_or(EditError::InvalidElement)?
            .text
            .chars()
            .any(|c| !c.is_whitespace())
    {
        repair_tab_parenthetical_in_project(project, at.element)?;
    }
    Ok(())
}

fn insert_macro_in_project(
    project: &mut Project,
    selection: &Selection,
    generated: &mut BTreeSet<String>,
    policy: &EditPolicy,
    entry: &MacroSlot,
) -> Result<Selection, EditError> {
    let (start, end) = selection.ordered();
    replace_range(project, start, end, "")?;
    let mut at = start;
    let current = project
        .elements
        .get(at.element)
        .ok_or(EditError::InvalidElement)?
        .element_type();
    let text = entry.text();

    match entry.element().filter(|key| **key != current) {
        None => {
            replace_range(project, at, at, text)?;
            at.offset += text.len();
            leave_paragraph(project, at, &current, policy)?;
        }
        Some(key) => {
            let caret_text = &project
                .elements
                .get(at.element)
                .ok_or(EditError::InvalidElement)?
                .text;
            if parenthetical(project, &current, policy)
                && is_delimiter_only_parenthetical(caret_text)
            {
                let len = caret_text.len();
                let id = project.elements[at.element].id.clone();
                replace_range(
                    project,
                    Position {
                        element: at.element,
                        offset: 0,
                    },
                    Position {
                        element: at.element,
                        offset: len,
                    },
                    "",
                )?;
                generated.remove(id.as_str());
                at.offset = 0;
            }
            if project.elements[at.element].text.is_empty() {
                clear_body_paragraph_formatting(project, at.element)?;
                update_preserved_type(project, at.element, key)?;
                BodyOwner::update(&mut project.elements[at.element], |element| {
                    element.set_element_type(key.clone())
                });
            } else if at.offset == 0 {
                let new = ScreenplayElement::new(split_id(project)?, key.clone(), "")?;
                let anchor_id = project.elements[at.element].id.clone();
                dual_dialogue::insert_group_member_at_flat_index(
                    project,
                    at.element,
                    &anchor_id,
                    new.id.clone(),
                )?;
                insert_body_owner(project, at.element, new)?;
            } else {
                leave_paragraph(project, at, &current, policy)?;
                at.element =
                    insert_tab_owner_below(project, at.element, key.clone(), false, generated)?
                        .focus
                        .element;
            }
            at.offset = 0;
            replace_range(project, at, at, text)?;
            at.offset = text.len();
            if parenthetical(project, key, policy) {
                if text.is_empty() {
                    replace_range(project, at, at, "()")?;
                    generated.insert(project.elements[at.element].id.as_str().to_owned());
                    at.offset = 1;
                } else {
                    repair_tab_parenthetical_in_project(project, at.element)?;
                    let repaired = &project.elements[at.element].text;
                    if repaired.ends_with(')') {
                        at.offset = repaired.len() - 1;
                    }
                }
            }
        }
    }

    match entry.transition() {
        None => Ok(Selection::caret(at)),
        Some(target) => insert_tab_owner_below(
            project,
            at.element,
            target.clone(),
            policy.auto_parenthetical,
            generated,
        ),
    }
}

#[derive(Debug, Clone)]
pub struct MacroSettingsRequest {
    document_identity: Arc<()>,
    expected: MacroSettings,
    updated: MacroSettings,
}

impl MacroSettingsRequest {
    pub fn new(
        document_identity: Arc<()>,
        expected: MacroSettings,
        updated: MacroSettings,
    ) -> Self {
        Self {
            document_identity,
            expected,
            updated,
        }
    }
}

impl EditingSession {
    pub fn insert_macro(&mut self, slot: usize) -> Result<(), EditError> {
        let entry = self
            .project
            .macros()
            .slot(slot)
            .cloned()
            .ok_or(EditError::Model(ModelError::InvalidMacroValue))?;
        for key in [entry.element(), entry.transition()].into_iter().flatten() {
            if self.project.element_definitions().get(key).is_none() {
                return Err(EditError::Model(ModelError::MissingElementDefinition(
                    key.clone(),
                )));
            }
        }
        if entry.text().is_empty() && entry.element().is_none() && entry.transition().is_none() {
            return Ok(());
        }

        let (start, end) = self.selection.ordered();
        let owner = self
            .project
            .elements
            .get(start.element)
            .ok_or(EditError::InvalidElement)?;
        let retyped = entry
            .element()
            .is_some_and(|key| *key != owner.element_type());
        if !retyped && entry.transition().is_none() {
            return self.insert_paste(entry.text());
        }

        let learning = if self.smart_type_learning_allowed()
            && start == end
            && owner
                .text
                .get(start.offset..)
                .is_some_and(|rest| rest.chars().all(char::is_whitespace))
        {
            let mut left = owner
                .text
                .get(..start.offset)
                .ok_or(EditError::InvalidUtf8Boundary)?
                .to_owned();
            if !retyped {
                left.push_str(entry.text());
            }
            finalizations_for_owner(&self.project, start.element, &left)
        } else {
            Vec::new()
        };
        self.mutate_with_smart_type_finalization(
            MutationValidationScope::Complete,
            true,
            learning,
            |project, selection, generated, policy| {
                insert_macro_in_project(project, selection, generated, policy, &entry)
            },
        )
    }

    pub fn set_macro_settings(&mut self, request: MacroSettingsRequest) -> Result<(), EditError> {
        let rejected = || EditError::Model(ModelError::InvalidMacroValue);
        if !Arc::ptr_eq(&request.document_identity, self.project.layout_identity())
            || *self.project.macros() != request.expected
        {
            return Err(rejected());
        }
        if request.expected == request.updated {
            return Ok(());
        }

        for (old, new) in request.expected.slots().iter().zip(request.updated.slots()) {
            for (old_key, new_key) in [
                (old.element(), new.element()),
                (old.transition(), new.transition()),
            ] {
                if let Some(key) = new_key {
                    if Some(key) != old_key && self.project.element_definitions().get(key).is_none()
                    {
                        return Err(EditError::Model(ModelError::MissingElementDefinition(
                            key.clone(),
                        )));
                    }
                }
            }
        }

        let mut candidate = self.project.clone();
        if let Some(preservation) = candidate.preservation.as_mut() {
            scriptcraft_fdx::reconcile_macros(preservation, &request.expected, &request.updated)
                .map_err(|_| rejected())?;
        }
        candidate
            .replace_macros(request.updated)
            .map_err(|_| rejected())?;
        validate_full_candidate(&candidate)?;
        super::selection::validate_selection(&candidate, self.selection)?;
        super::selection::validate_title_selection(&candidate, self.title_selection)?;
        super::beat_board::validate_beat_selection(&candidate, &self.beat_selection)?;
        super::script_notes::validate_script_note_selection(
            &candidate,
            &self.script_note_selection,
        )?;

        let snapshot = self.snapshot_of(self.project.clone());
        self.push_history(snapshot);
        self.project = candidate;
        self.redo.clear();
        self.revision = self.revision.saturating_add(1);
        self.dirty = self.project != self.clean_project;
        self.mark_mutated();
        Ok(())
    }
}

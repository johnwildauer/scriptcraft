use super::candidate::MutationValidationScope;
use super::structure::{
    clear_body_paragraph_formatting, insert_body_owner, split_at, split_id, update_preserved_type,
};
use super::text::{effective_runs, normalize_run_sequence, replace_range, slice_runs};
use super::{EditError, EditingSession, Position, Selection};
use scriptcraft_model::formatting::SourceParagraphOverrides;
use scriptcraft_model::{
    BodyOwner, ElementTypeKey, ModelError, Project, ScreenplayElement, TextRun,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyFragmentParagraph {
    pub element_type: ElementTypeKey,
    pub text: String,
    pub runs: Vec<TextRun>,
    pub direct: Option<SourceParagraphOverrides>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyFragment {
    pub paragraphs: Vec<BodyFragmentParagraph>,
    pub inline: bool,
}

impl EditingSession {
    pub fn body_selection_fragment(&self) -> Option<BodyFragment> {
        let (start, end) = self.selection.ordered();
        if start == end {
            return None;
        }
        let mut paragraphs = Vec::new();
        for index in start.element..=end.element {
            let element = self.project.elements.get(index)?;
            let from = if index == start.element {
                start.offset
            } else {
                0
            };
            let to = if index == end.element {
                end.offset
            } else {
                element.text.len()
            };
            paragraphs.push(BodyFragmentParagraph {
                element_type: element.element_type(),
                text: element.text.get(from..to)?.to_owned(),
                runs: slice_runs(&effective_runs(element), from, to),
                direct: self
                    .project
                    .direct_paragraph_overrides
                    .get(&element.id)
                    .cloned(),
            });
        }
        if paragraphs.len() > 1 {
            if paragraphs.last().is_some_and(|p| p.text.is_empty()) {
                paragraphs.pop();
            }
            if paragraphs.first().is_some_and(|p| p.text.is_empty()) {
                paragraphs.remove(0);
            }
        }
        (!paragraphs.is_empty()).then_some(BodyFragment {
            paragraphs,
            inline: start.element == end.element,
        })
    }

    pub fn paste_body_fragment(&mut self, fragment: &BodyFragment) -> Result<(), EditError> {
        self.mutate_structural(
            MutationValidationScope::Complete,
            |project, selection, _, _| {
                let (start, end) = selection.ordered();
                replace_range(project, start, end, "")?;
                insert_fragment_at(project, start, fragment)
            },
        )
    }
}

pub(super) fn insert_fragment_at(
    project: &mut Project,
    position: Position,
    fragment: &BodyFragment,
) -> Result<Selection, EditError> {
    for paragraph in &fragment.paragraphs {
        if project
            .element_definitions()
            .get(&paragraph.element_type)
            .is_none()
        {
            return Err(EditError::Model(ModelError::MissingElementDefinition(
                paragraph.element_type.clone(),
            )));
        }
    }
    let paragraphs = &fragment.paragraphs;
    let Some(last) = paragraphs.last() else {
        return Ok(Selection::caret(position));
    };
    let e = position.element;
    let caret_element = project.elements.get(e).ok_or(EditError::InvalidElement)?;
    let current_type = caret_element.element_type();
    let old_len = caret_element.text.len();

    if fragment.inline && paragraphs.len() == 1 {
        let old_runs = effective_runs(caret_element);
        let paragraph = &paragraphs[0];
        replace_range(project, position, position, &paragraph.text)?;
        let mut runs = slice_runs(&old_runs, 0, position.offset);
        if paragraph.runs.is_empty() {
            runs.push(TextRun {
                text: paragraph.text.clone(),
                attributes: Vec::new(),
            });
        } else {
            runs.extend(paragraph.runs.iter().cloned());
        }
        runs.extend(slice_runs(&old_runs, position.offset, old_len));
        let new_text = project.elements[e].text.clone();
        normalize_run_sequence(&new_text, &mut runs)?;
        BodyOwner::update(&mut project.elements[e], |element| element.runs = runs);
        return Ok(Selection::caret(Position {
            element: e,
            offset: position.offset + paragraph.text.len(),
        }));
    }

    let n = paragraphs.len();
    let prefix_empty = position.offset == 0;
    let suffix_empty = position.offset == old_len;
    let (base, count, reuse_original) = match (prefix_empty, suffix_empty) {
        (false, false) => {
            split_at(project, position, current_type.clone())?;
            (e + 1, n, false)
        }
        (false, true) => (e + 1, n, false),
        (true, false) => (e, n, false),
        (true, true) => (e, n - 1, true),
    };

    for (i, paragraph) in paragraphs.iter().take(count).enumerate() {
        let k = base + i;
        let owner = ScreenplayElement::new(
            split_id(project)?,
            paragraph.element_type.clone(),
            String::new(),
        )?;
        let new_id = owner.id.clone();
        insert_body_owner(project, k, owner)?;
        fill_paragraph(project, k, paragraph)?;
        if let Some(overrides) = &paragraph.direct {
            project
                .direct_paragraph_overrides
                .insert(new_id, *overrides);
        }
    }

    if reuse_original {
        let k = e + n - 1;
        if current_type != last.element_type {
            clear_body_paragraph_formatting(project, k)?;
            update_preserved_type(project, k, &last.element_type)?;
            BodyOwner::update(&mut project.elements[k], |element| {
                element.set_element_type(last.element_type.clone());
            });
        }
        fill_paragraph(project, k, last)?;
    }

    Ok(Selection::caret(Position {
        element: e + (if base == e + 1 { n } else { n - 1 }),
        offset: last.text.len(),
    }))
}

fn fill_paragraph(
    project: &mut Project,
    index: usize,
    paragraph: &BodyFragmentParagraph,
) -> Result<(), EditError> {
    let start = Position {
        element: index,
        offset: 0,
    };
    replace_range(project, start, start, &paragraph.text)?;
    if !paragraph.runs.is_empty() {
        let mut runs = paragraph.runs.clone();
        normalize_run_sequence(&paragraph.text, &mut runs)?;
        BodyOwner::update(
            project
                .elements
                .get_mut(index)
                .ok_or(EditError::InvalidElement)?,
            |element| element.runs = runs,
        );
    }
    Ok(())
}

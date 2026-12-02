use super::candidate::MutationValidationScope;
use super::text::{replace_range, synchronize_body_typing_style};
use super::{EditError, EditingSession, Position, Selection};
use scriptcraft_model::Project;

impl EditingSession {
    pub fn replace_body_matches(
        &mut self,
        matches: &[Selection],
        replacement: &str,
    ) -> Result<(), EditError> {
        let Some(first) = matches.first().map(|range| range.ordered().0) else {
            return Ok(());
        };
        let mut previous_end: Option<Position> = None;
        for range in matches {
            let (start, end) = range.ordered();
            let ascending = previous_end.is_none_or(|previous| {
                (previous.element, previous.offset) <= (start.element, start.offset)
            });
            if start.element != end.element || start.offset >= end.offset || !ascending {
                return Err(EditError::InvalidSelection);
            }
            previous_end = Some(end);
        }
        let typing = self.body_typing_style;
        self.mutate(
            MutationValidationScope::Complete,
            |project, _selection, _generated, _policy| {
                for range in matches.iter().rev() {
                    let (start, end) = range.ordered();
                    let element = project
                        .elements
                        .get(start.element)
                        .ok_or(EditError::InvalidElement)?;
                    let insertion_style =
                        scriptcraft_model::formatted_text::project_style_at_caret(
                            &element.text,
                            &element.runs,
                            start.offset,
                            scriptcraft_model::formatted_text::RunBoundaryAffinity::Right,
                            typing,
                        )
                        .map_err(EditError::FormattedText)?;
                    replace_range(project, start, end, replacement)?;
                    if !replacement.is_empty() {
                        synchronize_body_typing_style(
                            project,
                            start,
                            replacement,
                            insertion_style,
                        )?;
                    }
                }
                Ok(Selection::caret(Position {
                    element: first.element,
                    offset: first.offset + replacement.len(),
                }))
            },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FindOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

pub fn find_body_matches(project: &Project, query: &str, options: FindOptions) -> Vec<Selection> {
    let needle: Vec<char> = query
        .chars()
        .flat_map(|c| fold(c, options.match_case))
        .collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut matches = Vec::new();
    for (element, owner) in project.elements.iter().enumerate() {
        let text = owner.text.as_str();
        let mut start = 0;
        while let Some(c) = text.get(start..).and_then(|rest| rest.chars().next()) {
            let found = match_len(text, start, &needle, options.match_case)
                .filter(|&len| !options.whole_word || at_word_boundaries(text, start, len));
            match found {
                Some(len) => {
                    matches.push(Selection {
                        anchor: Position {
                            element,
                            offset: start,
                        },
                        focus: Position {
                            element,
                            offset: start + len,
                        },
                    });
                    start += len;
                }
                None => start += c.len_utf8(),
            }
        }
    }
    matches
}

fn fold(c: char, match_case: bool) -> impl Iterator<Item = char> {
    match_case
        .then_some(c)
        .into_iter()
        .chain(c.to_lowercase().filter(move |_| !match_case))
}

fn match_len(text: &str, start: usize, needle: &[char], match_case: bool) -> Option<usize> {
    let mut matched = 0;
    let mut len = 0;
    for c in text.get(start..)?.chars() {
        for folded in fold(c, match_case) {
            if needle.get(matched) != Some(&folded) {
                return None;
            }
            matched += 1;
        }
        len += c.len_utf8();
        if matched == needle.len() {
            return Some(len);
        }
    }
    None
}

fn at_word_boundaries(text: &str, start: usize, len: usize) -> bool {
    let before = text.get(..start).and_then(|head| head.chars().next_back());
    let after = text.get(start + len..).and_then(|tail| tail.chars().next());
    !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
}

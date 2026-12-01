//! Shared, bounded SmartType completion and heading-candidate grammar.

use std::ops::Range;

use crate::{
    parse_cue_identity, parse_scene_heading, ParserLimit, SceneHeadingParse, SemanticCapabilities,
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings,
    MAX_PARSER_INPUT_BYTES, MAX_PARSER_LIST_BYTES, MAX_PARSER_LIST_ENTRIES,
};

const MAX_COMPONENT_WORK_BYTES: usize = 1_048_576;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeComponent {
    pub category: SmartTypeCategory,
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartTypeComponentError {
    InvalidCaret,
    MultilineInput,
    ParserLimit(ParserLimit),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartTypeHeadingKind {
    Empty,
    IntroPrefix,
    IntroOnly,
    IntroWithLocation,
    DanglingIntroSeparator,
    DanglingTimeSeparator,
    TimePrefix,
    RecognizedTime,
    UnknownLocation,
    Ambiguous,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeSeparatorProgress {
    pub range: Range<usize>,
    pub matched_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeHeadingContext {
    pub kind: SmartTypeHeadingKind,
    pub intro: Option<Range<usize>>,
    pub intro_separator: Option<Range<usize>>,
    pub location: Option<Range<usize>>,
    pub time: Option<Range<usize>>,
    pub time_separator: Option<Range<usize>>,
    pub intro_separator_progress: Option<SmartTypeSeparatorProgress>,
    pub time_separator_progress: Option<SmartTypeSeparatorProgress>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeLocationCandidate<'a> {
    pub source_range: Range<usize>,
    pub spelling: &'a str,
    pub identity: SmartTypeIdentity,
}

struct WorkBudget(usize);

impl WorkBudget {
    fn charge(&mut self, bytes: usize) -> Result<(), SmartTypeComponentError> {
        self.0 = self
            .0
            .checked_add(bytes)
            .filter(|total| *total <= MAX_COMPONENT_WORK_BYTES)
            .ok_or(SmartTypeComponentError::ParserLimit(
                ParserLimit::WorkLimitExceeded,
            ))?;
        Ok(())
    }
}

fn context(kind: SmartTypeHeadingKind) -> SmartTypeHeadingContext {
    SmartTypeHeadingContext {
        kind,
        intro: None,
        intro_separator: None,
        location: None,
        time: None,
        time_separator: None,
        intro_separator_progress: None,
        time_separator_progress: None,
    }
}

fn parser_error(error: ParserLimit) -> SmartTypeComponentError {
    SmartTypeComponentError::ParserLimit(error)
}

fn validate_heading_input(text: &str) -> Result<(), SmartTypeComponentError> {
    if text.len() > MAX_PARSER_INPUT_BYTES {
        return Err(parser_error(ParserLimit::InputTooLong));
    }
    if text
        .chars()
        .any(|character| matches!(character, '\n' | '\r'))
    {
        return Err(SmartTypeComponentError::MultilineInput);
    }
    Ok(())
}

fn lists_available(settings: &SmartTypeSettings) -> bool {
    matches!(
        settings.list(SmartTypeCategory::SceneIntros).availability(),
        SmartTypeAvailability::Available
    ) && matches!(
        settings.list(SmartTypeCategory::Times).availability(),
        SmartTypeAvailability::Available
    )
}

fn settings_within_parser_bounds(
    settings: &SmartTypeSettings,
) -> Result<(), SmartTypeComponentError> {
    let intros = settings.list(SmartTypeCategory::SceneIntros).entries();
    let times = settings.list(SmartTypeCategory::Times).entries();
    if intros.len() > MAX_PARSER_LIST_ENTRIES || times.len() > MAX_PARSER_LIST_ENTRIES {
        return Err(parser_error(ParserLimit::TooManyListEntries));
    }
    intros
        .iter()
        .chain(times)
        .try_fold(0usize, |total, item| total.checked_add(item.len()))
        .filter(|total| *total <= MAX_PARSER_LIST_BYTES)
        .ok_or_else(|| parser_error(ParserLimit::ListTooLong))?;
    Ok(())
}

fn trim_range(text: &str, range: Range<usize>) -> Result<Range<usize>, SmartTypeComponentError> {
    let value = text
        .get(range.clone())
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    let leading = value.len().saturating_sub(value.trim_start().len());
    let trailing = value.trim_end().len();
    let start = range
        .start
        .checked_add(leading)
        .filter(|offset| *offset <= range.end && text.is_char_boundary(*offset))
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    let end = range
        .start
        .checked_add(trailing)
        .filter(|offset| *offset <= range.end && text.is_char_boundary(*offset))
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    if end < start {
        return Err(SmartTypeComponentError::InvalidCaret);
    }
    Ok(start..end)
}

fn lower_eq(
    text: &str,
    candidate: &str,
    budget: &mut WorkBudget,
) -> Result<bool, SmartTypeComponentError> {
    budget.charge(text.len().checked_add(candidate.len()).ok_or(
        SmartTypeComponentError::ParserLimit(ParserLimit::WorkLimitExceeded),
    )?)?;
    Ok(text.len() == candidate.len() && text.to_lowercase() == candidate.to_lowercase())
}

fn proper_casefold_prefix(
    text: &str,
    candidate: &str,
    budget: &mut WorkBudget,
) -> Result<bool, SmartTypeComponentError> {
    budget.charge(text.len().checked_add(candidate.len()).ok_or(
        SmartTypeComponentError::ParserLimit(ParserLimit::WorkLimitExceeded),
    )?)?;
    if text.is_empty() || text.len() >= candidate.len() {
        return Ok(false);
    }
    Ok(candidate.to_lowercase().starts_with(&text.to_lowercase()))
}

fn separator_progress(
    text: &str,
    end: usize,
    separator: &str,
    budget: &mut WorkBudget,
) -> Result<Option<SmartTypeSeparatorProgress>, SmartTypeComponentError> {
    if separator.is_empty() || end > text.len() || !text.is_char_boundary(end) {
        return Ok(None);
    }
    let shortest_start = end.saturating_sub(separator.len().saturating_sub(1));
    let mut start = shortest_start;
    while start < end && !text.is_char_boundary(start) {
        start = start
            .checked_add(1)
            .ok_or(SmartTypeComponentError::InvalidCaret)?;
    }
    let mut best = None;
    let tail = text
        .get(start..end)
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    for (relative_start, _) in tail.char_indices() {
        let suffix_start = start
            .checked_add(relative_start)
            .ok_or(SmartTypeComponentError::InvalidCaret)?;
        let suffix = text.get(suffix_start..end).unwrap_or_default();
        if suffix.len() >= separator.len() {
            continue;
        }
        budget.charge(
            suffix
                .len()
                .checked_add(separator.len())
                .ok_or(SmartTypeComponentError::InvalidCaret)?,
        )?;
        if separator.starts_with(suffix) {
            let matched_bytes = suffix.len();
            if matched_bytes
                > best
                    .as_ref()
                    .map_or(0, |value: &SmartTypeSeparatorProgress| value.matched_bytes)
            {
                best = Some(SmartTypeSeparatorProgress {
                    range: suffix_start..end,
                    matched_bytes,
                });
            }
        }
    }
    Ok(best)
}

fn progress_would_remove_meaningful_text(
    text: &str,
    progress: &SmartTypeSeparatorProgress,
) -> bool {
    text.get(progress.range.clone())
        .is_some_and(|suffix| suffix.chars().any(char::is_alphanumeric))
}

fn unsupported_heading() -> SmartTypeHeadingContext {
    context(SmartTypeHeadingKind::Unsupported)
}

/// Classifies a heading without changing the shared general-purpose parser.
pub fn classify_smart_type_heading(
    text: &str,
    settings: &SmartTypeSettings,
) -> Result<SmartTypeHeadingContext, SmartTypeComponentError> {
    let mut budget = WorkBudget(0);
    classify_heading_with_budget(text, settings, &mut budget)
}

fn classify_heading_with_budget(
    text: &str,
    settings: &SmartTypeSettings,
    mut budget: &mut WorkBudget,
) -> Result<SmartTypeHeadingContext, SmartTypeComponentError> {
    validate_heading_input(text)?;
    settings_within_parser_bounds(settings)?;
    if !lists_available(settings) {
        return Ok(unsupported_heading());
    }
    let intro_values = settings.list(SmartTypeCategory::SceneIntros).entries();
    let time_values = settings.list(SmartTypeCategory::Times).entries();
    if (!intro_values.is_empty() && settings.scene_intro_separator().is_empty())
        || (!time_values.is_empty() && settings.time_separator().is_empty())
        || (!intro_values.is_empty() && settings.scene_intro_separator().trim().is_empty())
        || (!time_values.is_empty() && settings.time_separator().trim().is_empty())
    {
        return Ok(unsupported_heading());
    }

    let grammar_bytes = intro_values
        .iter()
        .chain(time_values)
        .try_fold(0usize, |total, value| total.checked_add(value.len()))
        .and_then(|bytes| bytes.checked_add(settings.scene_intro_separator().len()))
        .and_then(|bytes| bytes.checked_add(settings.time_separator().len()))
        .and_then(|bytes| bytes.checked_add(text.len()))
        .ok_or(SmartTypeComponentError::ParserLimit(
            ParserLimit::WorkLimitExceeded,
        ))?;
    budget.charge(grammar_bytes)?;

    let parsed = parse_scene_heading(text, settings).map_err(parser_error)?;
    let trimmed = trim_range(text, 0..text.len())?;
    if trimmed.is_empty() {
        return Ok(context(SmartTypeHeadingKind::Empty));
    }
    match parsed {
        SceneHeadingParse::Components(components) => {
            if components.time.is_none() && !settings.time_separator().is_empty() {
                let separator = settings.time_separator();
                budget.charge(
                    trimmed
                        .end
                        .checked_add(separator.len())
                        .ok_or(SmartTypeComponentError::InvalidCaret)?,
                )?;
                if let Some(separator_start) = text[..trimmed.end].rfind(separator) {
                    let suffix_start = separator_start
                        .checked_add(separator.len())
                        .ok_or(SmartTypeComponentError::InvalidCaret)?;
                    let suffix = text.get(suffix_start..trimmed.end).unwrap_or_default();
                    let mut is_time_prefix = false;
                    for time in time_values {
                        if proper_casefold_prefix(suffix, time, &mut budget)? {
                            is_time_prefix = true;
                            break;
                        }
                    }
                    let location_start = components.location.start;
                    let location = trim_range(text, location_start..separator_start)?;
                    if is_time_prefix && components.intro.is_some() && !location.is_empty() {
                        let mut result = context(SmartTypeHeadingKind::TimePrefix);
                        result.intro = components.intro;
                        result.intro_separator = components.intro_separator;
                        result.location = Some(location);
                        result.time_separator = Some(separator_start..suffix_start);
                        result.time = Some(suffix_start..trimmed.end);
                        return Ok(result);
                    }
                }
            }
            let mut result = context(if components.time.is_some() {
                SmartTypeHeadingKind::RecognizedTime
            } else {
                SmartTypeHeadingKind::IntroWithLocation
            });
            result.intro = components.intro;
            result.intro_separator = components.intro_separator;
            result.location = Some(components.location);
            result.time = components.time;
            result.time_separator = components.time_separator;
            if result.time.is_none() {
                if let Some(separator_range) =
                    trailing_complete_separator(text, settings.time_separator(), &mut budget)?
                {
                    let location = result.location.clone().unwrap_or(trimmed.clone());
                    let candidate = trim_range(text, location.start..separator_range.start)?;
                    if !candidate.is_empty() {
                        result.kind = SmartTypeHeadingKind::DanglingTimeSeparator;
                        result.location = Some(candidate);
                        result.time_separator = Some(separator_range.clone());
                        result.time = Some(separator_range.end..separator_range.end);
                        return Ok(result);
                    }
                }
                if let Some(progress) =
                    separator_progress(text, trimmed.end, settings.time_separator(), &mut budget)?
                {
                    if progress_would_remove_meaningful_text(text, &progress) {
                        return Ok(context(SmartTypeHeadingKind::Ambiguous));
                    }
                    let location = result.location.clone().unwrap_or(trimmed.clone());
                    let candidate = trim_range(text, location.start..progress.range.start)?;
                    if progress.range.start > location.start && !candidate.is_empty() {
                        result.kind = SmartTypeHeadingKind::DanglingTimeSeparator;
                        result.location = Some(candidate);
                        result.time_separator_progress = Some(progress);
                    }
                }
            }
            Ok(result)
        }
        SceneHeadingParse::Ambiguous => Ok(context(SmartTypeHeadingKind::Ambiguous)),
        SceneHeadingParse::DisabledSeparators => Ok(unsupported_heading()),
        SceneHeadingParse::UnknownLocation(range) => {
            let mut intro_exact = None;
            let mut intro_prefix_range = None;
            let mut intro_prefix = false;
            for intro in intro_values {
                if intro.is_empty() {
                    continue;
                }
                let intro_end = trimmed.start.checked_add(intro.len());
                if let Some(end) =
                    intro_end.filter(|end| *end <= text.len() && text.is_char_boundary(*end))
                {
                    if lower_eq(
                        text.get(trimmed.start..end).unwrap_or_default(),
                        intro,
                        &mut budget,
                    )? {
                        let separator = settings.scene_intro_separator();
                        budget.charge(separator.len())?;
                        if text
                            .get(end..)
                            .is_some_and(|tail| tail.starts_with(separator))
                        {
                            let sep_end = end
                                .checked_add(separator.len())
                                .ok_or(SmartTypeComponentError::InvalidCaret)?;
                            if sep_end <= text.len() && text[sep_end..].trim().is_empty() {
                                let mut result =
                                    context(SmartTypeHeadingKind::DanglingIntroSeparator);
                                result.intro = Some(trimmed.start..end);
                                result.intro_separator = Some(end..sep_end);
                                result.location = Some(sep_end..sep_end);
                                return Ok(result);
                            }
                            let separator_range = if sep_end <= text.len() {
                                end..sep_end
                            } else {
                                end..end
                            };
                            let proposed = (trimmed.start..end, separator_range);
                            if intro_exact
                                .as_ref()
                                .is_some_and(|existing| existing != &proposed)
                            {
                                return Ok(context(SmartTypeHeadingKind::Ambiguous));
                            }
                            intro_exact = Some(proposed);
                        } else {
                            let proposed = (trimmed.start..end, end..end);
                            if intro_exact
                                .as_ref()
                                .is_some_and(|existing| existing != &proposed)
                            {
                                return Ok(context(SmartTypeHeadingKind::Ambiguous));
                            }
                            intro_exact = Some(proposed);
                        }
                    }
                }
                let prefix = text.get(trimmed.start..trimmed.end).unwrap_or_default();
                if proper_casefold_prefix(prefix, intro, &mut budget)? {
                    intro_prefix = true;
                    intro_prefix_range = Some(trimmed.start..trimmed.end);
                }
            }
            if let Some((intro, separator)) = intro_exact {
                let separator_text = text.get(separator.clone()).unwrap_or_default();
                let progress = separator_progress(
                    text,
                    text.len(),
                    settings.scene_intro_separator(),
                    &mut budget,
                )?
                .filter(|progress| progress.range.start >= intro.end);
                let mut result = context(if separator_text.is_empty() && progress.is_none() {
                    SmartTypeHeadingKind::IntroOnly
                } else {
                    SmartTypeHeadingKind::DanglingIntroSeparator
                });
                result.intro = Some(intro);
                if !separator.is_empty() {
                    result.intro_separator = Some(separator);
                    result.location = Some(
                        result
                            .intro_separator
                            .as_ref()
                            .map_or(trimmed.end, |range| range.end)
                            ..trimmed.end,
                    );
                }
                result.intro_separator_progress = progress;
                return Ok(result);
            }
            if intro_prefix {
                let mut result = context(SmartTypeHeadingKind::IntroPrefix);
                result.intro = intro_prefix_range;
                return Ok(result);
            }

            let mut candidate_range = range;
            if let Some(separator_range) =
                trailing_complete_separator(text, settings.time_separator(), &mut budget)?
            {
                if separator_range.start > candidate_range.start {
                    let mut result = context(SmartTypeHeadingKind::DanglingTimeSeparator);
                    result.location = Some(trim_range(
                        text,
                        candidate_range.start..separator_range.start,
                    )?);
                    result.time_separator = Some(separator_range.clone());
                    result.time = Some(separator_range.end..separator_range.end);
                    return Ok(result);
                }
            }
            if let Some(progress) =
                separator_progress(text, trimmed.end, settings.time_separator(), &mut budget)?
            {
                if progress.range.start > candidate_range.start {
                    if progress_would_remove_meaningful_text(text, &progress) {
                        return Ok(context(SmartTypeHeadingKind::Ambiguous));
                    }
                    candidate_range.end = progress.range.start;
                    let mut result = context(SmartTypeHeadingKind::DanglingTimeSeparator);
                    result.location = Some(trim_range(text, candidate_range)?);
                    result.time_separator_progress = Some(progress);
                    return Ok(result);
                }
            }

            let mut result = context(SmartTypeHeadingKind::UnknownLocation);
            result.location = Some(candidate_range);
            Ok(result)
        }
    }
}

fn trailing_complete_separator(
    text: &str,
    separator: &str,
    budget: &mut WorkBudget,
) -> Result<Option<Range<usize>>, SmartTypeComponentError> {
    if separator.is_empty() {
        return Ok(None);
    }
    budget.charge(
        text.len()
            .checked_add(separator.len())
            .ok_or(SmartTypeComponentError::InvalidCaret)?,
    )?;
    let Some(start) = text.rfind(separator) else {
        return Ok(None);
    };
    let end = start
        .checked_add(separator.len())
        .filter(|end| *end <= text.len() && text.is_char_boundary(*end))
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    Ok(text
        .get(end..)
        .is_some_and(|suffix| suffix.trim().is_empty())
        .then_some(start..end))
}

/// Returns the sole original-byte component eligible for popup and acceptance.
pub fn smart_type_completion_component(
    text: &str,
    caret: usize,
    settings: &SmartTypeSettings,
    capabilities: SemanticCapabilities,
) -> Result<Option<SmartTypeComponent>, SmartTypeComponentError> {
    validate_heading_input(text)?;
    if caret > text.len() || !text.is_char_boundary(caret) {
        return Err(SmartTypeComponentError::InvalidCaret);
    }
    let mut budget = WorkBudget(0);
    let mut candidates = Vec::new();
    if capabilities.character_cue {
        let extensions = settings.list(SmartTypeCategory::Extensions).entries();
        let extension_bytes = extensions
            .iter()
            .try_fold(0usize, |total, value| total.checked_add(value.len()))
            .ok_or(SmartTypeComponentError::ParserLimit(
                ParserLimit::ListTooLong,
            ))?;
        if let Some(open) = text.get(..caret).and_then(|prefix| prefix.rfind('(')) {
            let closes_before = text[..caret].rfind(')').is_some_and(|close| close > open);
            let inner_start = open
                .checked_add(1)
                .ok_or(SmartTypeComponentError::InvalidCaret)?;
            let inner = text.get(inner_start..caret).unwrap_or_default();
            let suffix = text.get(caret..).unwrap_or_default();
            if !closes_before
                && !inner
                    .chars()
                    .any(|character| matches!(character, '(' | ')'))
                && (suffix.is_empty() || suffix.starts_with(')'))
                && {
                    budget.charge(text[..open].len().checked_add(extension_bytes).ok_or(
                        SmartTypeComponentError::ParserLimit(ParserLimit::WorkLimitExceeded),
                    )?)?;
                    true
                }
                && parse_cue_identity(text[..open].trim_end(), extensions)
                    .map_err(parser_error)?
                    .is_some()
            {
                candidates.push(SmartTypeComponent {
                    category: SmartTypeCategory::Extensions,
                    range: inner_start..caret,
                });
            }
        }
        let has_unclosed = match (
            text.get(..caret).and_then(|v| v.rfind('(')),
            text.get(..caret).and_then(|v| v.rfind(')')),
        ) {
            (Some(open), Some(close)) => open > close,
            (Some(_), None) => true,
            _ => false,
        };
        if !has_unclosed {
            budget.charge(text.len().checked_add(extension_bytes).ok_or(
                SmartTypeComponentError::ParserLimit(ParserLimit::WorkLimitExceeded),
            )?)?;
            if let Some(identity) = parse_cue_identity(text, extensions).map_err(parser_error)? {
                if caret == identity.authored_name.end {
                    candidates.push(SmartTypeComponent {
                        category: SmartTypeCategory::Characters,
                        range: identity.authored_name,
                    });
                }
            } else if text.trim().is_empty() && caret == text.len() {
                candidates.push(SmartTypeComponent {
                    category: SmartTypeCategory::Characters,
                    range: text.len().saturating_sub(text.trim_start().len())..caret,
                });
            }
        }
    }

    if capabilities.scene_boundary {
        let heading = classify_heading_with_budget(text, settings, &mut budget)?;
        let trailing_is_empty = text
            .get(caret..)
            .is_some_and(|suffix| suffix.trim().is_empty());
        if !matches!(
            heading.kind,
            SmartTypeHeadingKind::Ambiguous | SmartTypeHeadingKind::Unsupported
        ) {
            if let Some(intro) = heading.intro.clone() {
                let suffix = text.get(caret..).unwrap_or_default();
                budget.charge(suffix.len())?;
                if caret == intro.end
                    && (suffix.is_empty()
                        || (!settings.scene_intro_separator().is_empty()
                            && suffix.starts_with(settings.scene_intro_separator())))
                {
                    candidates.push(SmartTypeComponent {
                        category: SmartTypeCategory::SceneIntros,
                        range: intro,
                    });
                }
            }
        }
        if let Some(location) = heading.location.clone() {
            if caret == location.end {
                candidates.push(SmartTypeComponent {
                    category: SmartTypeCategory::Locations,
                    range: location,
                });
            }
        }
        if heading.intro.is_some()
            && heading
                .location
                .as_ref()
                .is_some_and(|location| !location.is_empty())
            && matches!(
                heading.kind,
                SmartTypeHeadingKind::DanglingTimeSeparator
                    | SmartTypeHeadingKind::TimePrefix
                    | SmartTypeHeadingKind::RecognizedTime
            )
        {
            if let (Some(separator), Some(time)) =
                (heading.time_separator.clone(), heading.time.clone())
            {
                let suffix_ok = trailing_is_empty && caret == time.end;
                let valid_empty_time = heading.kind == SmartTypeHeadingKind::DanglingTimeSeparator
                    && time.is_empty()
                    && caret == time.end;
                if suffix_ok || valid_empty_time {
                    candidates.push(SmartTypeComponent {
                        category: SmartTypeCategory::Times,
                        range: time,
                    });
                } else if separator.end == caret
                    && heading.time_separator_progress.is_none()
                    && heading.kind == SmartTypeHeadingKind::DanglingTimeSeparator
                {
                    // The complete separator itself is the zero-width Times boundary.
                    candidates.push(SmartTypeComponent {
                        category: SmartTypeCategory::Times,
                        range: caret..caret,
                    });
                }
            }
        }
    }

    if capabilities.transition {
        let leading = text.len().saturating_sub(text.trim_start().len());
        let suffix = text.get(caret..).unwrap_or_default();
        budget.charge(suffix.len())?;
        if caret >= leading && suffix.trim().is_empty() {
            candidates.push(SmartTypeComponent {
                category: SmartTypeCategory::Transitions,
                range: leading..caret,
            });
        }
    }

    if candidates.len() == 1 {
        return Ok(candidates.pop());
    }
    if candidates.is_empty() {
        Ok(None)
    } else {
        let first = &candidates[0];
        if candidates.iter().all(|candidate| candidate == first) {
            Ok(candidates.pop())
        } else {
            Ok(None)
        }
    }
}

/// Projects one normalized list candidate from the classified location range.
pub fn smart_type_location_candidate<'a>(
    text: &'a str,
    settings: &SmartTypeSettings,
) -> Result<Option<SmartTypeLocationCandidate<'a>>, SmartTypeComponentError> {
    let heading = classify_smart_type_heading(text, settings)?;
    if matches!(
        heading.kind,
        SmartTypeHeadingKind::Empty
            | SmartTypeHeadingKind::IntroPrefix
            | SmartTypeHeadingKind::IntroOnly
            | SmartTypeHeadingKind::DanglingIntroSeparator
            | SmartTypeHeadingKind::Ambiguous
            | SmartTypeHeadingKind::Unsupported
    ) {
        return Ok(None);
    }
    let Some(range) = heading.location else {
        return Ok(None);
    };
    let Some(source) = text.get(range.clone()) else {
        return Ok(None);
    };
    let spelling = source.trim();
    if spelling.is_empty() {
        return Ok(None);
    }
    let leading = source.len().saturating_sub(source.trim_start().len());
    let trailing = source.trim_end().len();
    let source_start = range
        .start
        .checked_add(leading)
        .filter(|offset| *offset <= text.len() && text.is_char_boundary(*offset))
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    let source_end = range
        .start
        .checked_add(trailing)
        .filter(|offset| *offset <= text.len() && text.is_char_boundary(*offset))
        .ok_or(SmartTypeComponentError::InvalidCaret)?;
    let source_range = source_start..source_end;
    let identity = match SmartTypeIdentity::from_entry(spelling) {
        Ok(identity) => identity,
        Err(_) => return Ok(None),
    };
    Ok(Some(SmartTypeLocationCandidate {
        source_range,
        spelling,
        identity,
    }))
}

//! Bounded, source-range-preserving cue identity and Scene Heading parsers.

use std::ops::Range;

use crate::{SmartTypeAvailability, SmartTypeCategory, SmartTypeSettings};

pub const MAX_PARSER_INPUT_BYTES: usize = 262_144;
pub const MAX_PARSER_LIST_ENTRIES: usize = 4_096;
pub const MAX_PARSER_LIST_BYTES: usize = 1_048_576;
const MAX_PARSE_WORK_BYTES: usize = 1_048_576;

const RECOGNIZED_CUE_EXTENSIONS: [&str; 8] = [
    "(V.O.)",
    "(O.S.)",
    "(O.C.)",
    "(CONT'D)",
    "(CONT’D)",
    "(SUBTITLE)",
    "(TEXT)",
    "(V.O)",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParserLimit {
    InputTooLong,
    TooManyListEntries,
    ListTooLong,
    WorkLimitExceeded,
}

/// Identity projection whose ranges always address the original cue bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueIdentity {
    pub key: String,
    pub authored_name: Range<usize>,
    pub recognized_extensions: Vec<Range<usize>>,
    pub explicit_continuation: bool,
}

/// Parses repeated, recognized trailing extensions without changing cue text.
pub fn parse_cue_identity(
    cue: &str,
    extension_presets: &[String],
) -> Result<Option<CueIdentity>, ParserLimit> {
    if cue.len() > MAX_PARSER_INPUT_BYTES {
        return Err(ParserLimit::InputTooLong);
    }
    let mut extensions = Vec::with_capacity(
        extension_presets
            .len()
            .min(MAX_PARSER_LIST_ENTRIES)
            .saturating_add(RECOGNIZED_CUE_EXTENSIONS.len()),
    );
    let mut list_bytes = 0usize;
    if extension_presets.len() > MAX_PARSER_LIST_ENTRIES {
        return Err(ParserLimit::TooManyListEntries);
    }
    for extension in extension_presets {
        list_bytes = list_bytes
            .checked_add(extension.len())
            .filter(|bytes| *bytes <= MAX_PARSER_LIST_BYTES)
            .ok_or(ParserLimit::ListTooLong)?;
        let extension = extension.trim();
        if !extension.is_empty() {
            extensions.push((extension.to_lowercase(), false));
        }
    }
    for extension in RECOGNIZED_CUE_EXTENSIONS {
        let continuation = extension.eq_ignore_ascii_case("(CONT'D)") || extension == "(CONT’D)";
        extensions.push((extension.to_lowercase(), continuation));
    }
    extensions.sort_by_key(|extension| std::cmp::Reverse(extension.0.len()));
    extensions.dedup_by(|left, right| left.0 == right.0);
    for (extension, continuation) in &mut extensions {
        if extension.as_str() == "(cont'd)" || extension.as_str() == "(cont’d)" {
            *continuation = true;
        }
    }

    let (trimmed_start, trimmed_end) = trim_range(cue, 0..cue.len());
    if trimmed_start == trimmed_end {
        return Ok(None);
    }
    let mut end = trimmed_end;
    let mut recognized_extensions = Vec::new();
    let mut explicit_continuation = false;
    let mut work = 0usize;
    loop {
        let candidate_end = trim_end_index(cue, trimmed_start..end);
        let Some((start, continuation)) =
            matching_suffix(cue, trimmed_start, candidate_end, &extensions, &mut work)?
        else {
            end = candidate_end;
            break;
        };
        recognized_extensions.push(start..candidate_end);
        explicit_continuation |= continuation;
        end = start;
    }
    let (name_start, name_end) = trim_range(cue, trimmed_start..end);
    if name_start == name_end {
        return Ok(None);
    }
    recognized_extensions.reverse();
    Ok(Some(CueIdentity {
        key: cue[name_start..name_end].to_lowercase(),
        authored_name: name_start..name_end,
        recognized_extensions,
        explicit_continuation,
    }))
}

fn matching_suffix(
    text: &str,
    start: usize,
    end: usize,
    extensions: &[(String, bool)],
    work: &mut usize,
) -> Result<Option<(usize, bool)>, ParserLimit> {
    for (extension, continuation) in extensions {
        let Some(suffix_start) = end.checked_sub(extension.len()) else {
            continue;
        };
        if suffix_start < start {
            continue;
        }
        if suffix_start > start
            && !extension.starts_with('(')
            && !text
                .get(..suffix_start)
                .and_then(|prefix| prefix.chars().next_back())
                .is_some_and(char::is_whitespace)
        {
            continue;
        }
        *work = work
            .checked_add(extension.len())
            .filter(|bytes| *bytes <= MAX_PARSE_WORK_BYTES)
            .ok_or(ParserLimit::WorkLimitExceeded)?;
        if text
            .get(suffix_start..end)
            .is_some_and(|suffix| suffix.to_lowercase() == *extension)
        {
            return Ok(Some((suffix_start, *continuation)));
        }
    }
    Ok(None)
}

fn trim_range(text: &str, range: Range<usize>) -> (usize, usize) {
    let value = &text[range.clone()];
    let leading = value.len().saturating_sub(value.trim_start().len());
    let end = range.start.saturating_add(value.trim_end().len());
    (range.start.saturating_add(leading), end)
}

fn trim_end_index(text: &str, range: Range<usize>) -> usize {
    range.start.saturating_add(text[range].trim_end().len())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneHeadingComponents {
    pub intro: Option<Range<usize>>,
    pub intro_separator: Option<Range<usize>>,
    pub location: Range<usize>,
    pub time_separator: Option<Range<usize>>,
    pub time: Option<Range<usize>>,
    pub recognized_intro: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneHeadingParse {
    Components(SceneHeadingComponents),
    /// The entire heading is a unique location candidate, not a recognized grammar.
    UnknownLocation(Range<usize>),
    Ambiguous,
    DisabledSeparators,
}

/// Parses one heading against the current document's literal SmartType values.
/// No case-folded offsets are used: every returned range addresses `heading`.
pub fn parse_scene_heading(
    heading: &str,
    settings: &SmartTypeSettings,
) -> Result<SceneHeadingParse, ParserLimit> {
    let intro_list = settings.list(SmartTypeCategory::SceneIntros);
    let time_list = settings.list(SmartTypeCategory::Times);
    if !matches!(intro_list.availability(), SmartTypeAvailability::Available)
        || !matches!(time_list.availability(), SmartTypeAvailability::Available)
    {
        return Ok(SceneHeadingParse::DisabledSeparators);
    }
    parse_scene_heading_with_values(
        heading,
        intro_list.entries(),
        settings.scene_intro_separator(),
        time_list.entries(),
        settings.time_separator(),
    )
}

pub fn parse_scene_heading_with_values(
    heading: &str,
    intro_presets: &[String],
    intro_separator: &str,
    time_presets: &[String],
    time_separator: &str,
) -> Result<SceneHeadingParse, ParserLimit> {
    if heading.len() > MAX_PARSER_INPUT_BYTES {
        return Err(ParserLimit::InputTooLong);
    }
    if intro_presets.len() > MAX_PARSER_LIST_ENTRIES || time_presets.len() > MAX_PARSER_LIST_ENTRIES
    {
        return Err(ParserLimit::TooManyListEntries);
    }
    intro_presets
        .iter()
        .chain(time_presets)
        .try_fold(0usize, |total, item| total.checked_add(item.len()))
        .filter(|total| *total <= MAX_PARSER_LIST_BYTES)
        .ok_or(ParserLimit::ListTooLong)?;

    let (heading_start, heading_end) = trim_range(heading, 0..heading.len());
    if heading_start == heading_end {
        return Ok(SceneHeadingParse::UnknownLocation(
            heading_start..heading_end,
        ));
    }
    let mut work = 0usize;
    let mut intro_matches = Vec::new();
    for intro in intro_presets {
        if intro.is_empty() {
            continue;
        }
        charge_work(&mut work, intro.len().saturating_add(intro_separator.len()))?;
        let Some(intro_end) = match_prefix(heading, heading_start, heading_end, intro) else {
            continue;
        };
        if !prefix_boundary(heading, intro_end, heading_end, intro_separator) {
            continue;
        }
        let separator_end = intro_end.saturating_add(intro_separator.len());
        let (location_start, _) = trim_range(heading, separator_end..heading_end);
        if location_start >= heading_end {
            continue;
        }
        intro_matches.push((intro_end, separator_end));
    }
    intro_matches.sort_by_key(|intro| std::cmp::Reverse(intro.0));
    intro_matches.dedup();

    let mut time_matches = Vec::new();
    if !time_presets.is_empty() {
        for time in time_presets {
            if time.is_empty() {
                continue;
            }
            charge_work(&mut work, time.len().saturating_add(time_separator.len()))?;
            if time_separator.is_empty() {
                for (relative, _) in heading[heading_start..heading_end].char_indices() {
                    let time_start = heading_start.saturating_add(relative);
                    if time_start <= heading_start
                        || !heading[..time_start]
                            .chars()
                            .next_back()
                            .is_some_and(char::is_whitespace)
                    {
                        continue;
                    }
                    if matches_at_end(heading, time_start, heading_end, time, &mut work)? {
                        let location_end = trim_end_index(heading, heading_start..time_start);
                        if location_end > heading_start {
                            time_matches.push((location_end, time_start, heading_end));
                        }
                    }
                }
            } else {
                let Some((time_start, _)) = matching_suffix_from_right(
                    heading,
                    heading_start,
                    heading_end,
                    time,
                    time_separator,
                    &mut work,
                )?
                else {
                    continue;
                };
                let sep_start = time_start.saturating_sub(time_separator.len());
                let location_end = trim_end_index(heading, heading_start..sep_start);
                if location_end > heading_start {
                    time_matches.push((location_end, sep_start, heading_end));
                }
            }
        }
    }
    time_matches.sort_by_key(|time| std::cmp::Reverse(time.1));
    time_matches.dedup();
    let selected_time = time_matches.first().copied();
    let ambiguous_time = time_matches
        .get(1)
        .is_some_and(|candidate| selected_time.is_some_and(|selected| candidate.1 == selected.1));
    if ambiguous_time {
        return Ok(SceneHeadingParse::Ambiguous);
    }

    if intro_matches.len() > 1 && intro_matches[0].0 == intro_matches[1].0 {
        return Ok(SceneHeadingParse::Ambiguous);
    }
    if let Some((intro_end, intro_separator_end)) = intro_matches.first().copied() {
        let location_end = selected_time.map_or(heading_end, |time| time.0);
        let (location_start, location_end) = trim_range(
            heading,
            intro_separator_end..location_end.max(intro_separator_end),
        );
        if location_start >= location_end {
            return Ok(SceneHeadingParse::Ambiguous);
        }
        let time_separator_range = selected_time.map(|time| time.1..time.1 + time_separator.len());
        let time_range = selected_time
            .map(|time| {
                let raw_start = time.1.saturating_add(time_separator.len());
                trim_range(heading, raw_start..time.2)
            })
            .map(|(start, end)| start..end);
        return Ok(SceneHeadingParse::Components(SceneHeadingComponents {
            intro: Some(heading_start..intro_end),
            intro_separator: Some(intro_end..intro_separator_end),
            location: location_start..location_end,
            time_separator: time_separator_range,
            time: time_range,
            recognized_intro: true,
        }));
    }

    if selected_time.is_some() {
        return Ok(SceneHeadingParse::Ambiguous);
    }
    Ok(SceneHeadingParse::UnknownLocation(
        heading_start..heading_end,
    ))
}

fn charge_work(work: &mut usize, amount: usize) -> Result<(), ParserLimit> {
    *work = work
        .checked_add(amount)
        .filter(|value| *value <= MAX_PARSE_WORK_BYTES)
        .ok_or(ParserLimit::WorkLimitExceeded)?;
    Ok(())
}

fn match_prefix(text: &str, start: usize, end: usize, candidate: &str) -> Option<usize> {
    let candidate_end = start.checked_add(candidate.len())?;
    (candidate_end <= end
        && text
            .get(start..candidate_end)
            .is_some_and(|value| value.to_lowercase() == candidate.to_lowercase()))
    .then_some(candidate_end)
}

fn prefix_boundary(text: &str, end: usize, limit: usize, separator: &str) -> bool {
    if !separator.is_empty() {
        return text
            .get(end..)
            .is_some_and(|tail| tail.starts_with(separator))
            && end.saturating_add(separator.len()) < limit;
    }
    if end >= limit {
        return false;
    }
    text[end..limit]
        .chars()
        .next()
        .is_some_and(|next| !next.is_alphanumeric())
}

fn matches_at_end(
    text: &str,
    start: usize,
    end: usize,
    candidate: &str,
    work: &mut usize,
) -> Result<bool, ParserLimit> {
    if end.saturating_sub(start) != candidate.len() {
        return Ok(false);
    }
    charge_work(work, candidate.len())?;
    Ok(text
        .get(start..end)
        .is_some_and(|value| value.to_lowercase() == candidate.to_lowercase()))
}

fn matching_suffix_from_right(
    text: &str,
    start: usize,
    end: usize,
    time: &str,
    separator: &str,
    work: &mut usize,
) -> Result<Option<(usize, usize)>, ParserLimit> {
    let Some(time_start) = end.checked_sub(time.len()) else {
        return Ok(None);
    };
    let Some(separator_start) = time_start.checked_sub(separator.len()) else {
        return Ok(None);
    };
    if separator_start < start
        || !text
            .get(separator_start..time_start)
            .is_some_and(|value| value == separator)
        || !matches_at_end(text, time_start, end, time, work)?
    {
        return Ok(None);
    }
    Ok(Some((time_start, separator_start)))
}

//! Bounded read-only projection of FDX dialogue continuation settings.

use crate::diagnostics::FdxError;
use crate::reader::{attribute, RawElement, RawNode};
use scriptcraft_model::{
    DialogueContinuationSettings, DialogueContinuationSourceSupport, DialogueMarkerTypography,
    DialogueMarkerValueStatus, MAX_DIALOGUE_MARKER_FONT_BYTES, MAX_DIALOGUE_MARKER_STYLE_BYTES,
    MAX_DIALOGUE_MARKER_TEXT_BYTES,
};

const DEFAULT_BOOLEAN_FIELDS: [(&str, fn(&DialogueContinuationSettings) -> bool); 3] = [
    (
        "AutomaticCharacterContinueds",
        DialogueContinuationSettings::automatic_character_continueds,
    ),
    ("BottomOfPage", DialogueContinuationSettings::bottom_of_page),
    ("TopOfNext", DialogueContinuationSettings::top_of_next),
];

pub(crate) fn packaged_defaults(
    root: &RawElement,
    root_namespace: Option<&str>,
) -> Result<DialogueContinuationSettings, FdxError> {
    let container = first_direct_element(root, "MoresAndContinueds", root_namespace)
        .ok_or(FdxError::InvalidValue)?;
    let dialogue = first_direct_element(container, "DialogueBreaks", root_namespace)
        .ok_or(FdxError::InvalidValue)?;
    let mut booleans = [false; 3];
    for (index, (name, _)) in DEFAULT_BOOLEAN_FIELDS.iter().enumerate() {
        booleans[index] = parse_boolean(attribute(dialogue, name).ok_or(FdxError::InvalidValue)?)
            .ok_or(FdxError::InvalidValue)?;
    }
    let dialogue_bottom = required_marker(dialogue, "DialogueBottom")?;
    let dialogue_top = required_marker(dialogue, "DialogueTop")?;
    let font = first_direct_element(container, "FontSpec", root_namespace)
        .ok_or(FdxError::InvalidValue)?;
    let typography = DialogueMarkerTypography::new(
        Some(required_font(font, "Font", MAX_DIALOGUE_MARKER_FONT_BYTES)?),
        Some(
            parse_font_size(attribute(font, "Size").ok_or(FdxError::InvalidValue)?)
                .ok_or(FdxError::InvalidValue)?,
        ),
        Some(required_style(font, "Style")?),
        Some(
            parse_u8(attribute(font, "AdornmentStyle").ok_or(FdxError::InvalidValue)?)
                .ok_or(FdxError::InvalidValue)?,
        ),
    )
    .map_err(crate::diagnostics::map_model_error)?;
    DialogueContinuationSettings::new(
        booleans[0],
        booleans[1],
        booleans[2],
        dialogue_bottom,
        dialogue_top,
        typography,
    )
    .map_err(crate::diagnostics::map_model_error)
}

pub(crate) fn import_dialogue_continuation(
    root: &RawElement,
    root_namespace: Option<&str>,
    defaults: &DialogueContinuationSettings,
) -> Result<DialogueContinuationSettings, FdxError> {
    let Some(container) = first_direct_element(root, "MoresAndContinueds", root_namespace) else {
        return Ok(defaults.clone());
    };

    let mut booleans = DEFAULT_BOOLEAN_FIELDS.map(|(_, accessor)| accessor(defaults));
    let mut dialogue_bottom = defaults.dialogue_bottom().to_owned();
    let mut dialogue_top = defaults.dialogue_top().to_owned();
    let mut bottom_status = DialogueMarkerValueStatus::Available;
    let mut top_status = DialogueMarkerValueStatus::Available;
    let mut source_support = DialogueContinuationSourceSupport::Supported;

    if let Some(dialogue) = first_direct_element(container, "DialogueBreaks", root_namespace) {
        for (index, (name, _)) in DEFAULT_BOOLEAN_FIELDS.iter().enumerate() {
            match read_attribute(dialogue, name) {
                AttributeValue::Missing => {}
                AttributeValue::Value(value) => match parse_boolean(value) {
                    Some(value) => booleans[index] = value,
                    None => {
                        booleans[index] = false;
                        source_support = DialogueContinuationSourceSupport::Incompatible;
                    }
                },
                AttributeValue::Invalid => {
                    booleans[index] = false;
                    source_support = DialogueContinuationSourceSupport::Incompatible;
                }
            }
        }
        match read_marker(dialogue, "DialogueBottom", defaults.dialogue_bottom()) {
            MarkerRead::Value(value) => dialogue_bottom = value,
            MarkerRead::Unavailable => {
                dialogue_bottom.clear();
                bottom_status = DialogueMarkerValueStatus::Unavailable;
                source_support = DialogueContinuationSourceSupport::Incompatible;
            }
        }
        match read_marker(dialogue, "DialogueTop", defaults.dialogue_top()) {
            MarkerRead::Value(value) => dialogue_top = value,
            MarkerRead::Unavailable => {
                dialogue_top.clear();
                top_status = DialogueMarkerValueStatus::Unavailable;
                source_support = DialogueContinuationSourceSupport::Incompatible;
            }
        }
    }

    let typography = match first_direct_element(container, "FontSpec", root_namespace) {
        None => defaults.marker_typography().clone(),
        Some(font) => import_typography(font, defaults.marker_typography())?,
    };

    DialogueContinuationSettings::projected(
        booleans[0],
        booleans[1],
        booleans[2],
        dialogue_bottom,
        dialogue_top,
        typography,
        bottom_status,
        top_status,
        source_support,
    )
    .map_err(crate::diagnostics::map_model_error)
}

fn import_typography(
    font: &RawElement,
    defaults: &DialogueMarkerTypography,
) -> Result<DialogueMarkerTypography, FdxError> {
    let family = imported_string_field(
        font,
        "Font",
        defaults.font_family(),
        MAX_DIALOGUE_MARKER_FONT_BYTES,
        false,
    );
    let size = imported_u8_field(font, "Size", defaults.size(), parse_font_size);
    let style = imported_string_field(
        font,
        "Style",
        defaults.style(),
        MAX_DIALOGUE_MARKER_STYLE_BYTES,
        true,
    );
    let adornment_style =
        imported_u8_field(font, "AdornmentStyle", defaults.adornment_style(), parse_u8);
    DialogueMarkerTypography::new(family, size, style, adornment_style)
        .map_err(crate::diagnostics::map_model_error)
}

fn imported_string_field(
    element: &RawElement,
    name: &str,
    default: Option<&str>,
    max_bytes: usize,
    empty_allowed: bool,
) -> Option<String> {
    match read_attribute(element, name) {
        AttributeValue::Missing => default.map(str::to_owned),
        AttributeValue::Invalid => None,
        AttributeValue::Value(value)
            if value.len() <= max_bytes
                && (empty_allowed || !value.is_empty())
                && valid_font_text(value) =>
        {
            Some(value.to_owned())
        }
        AttributeValue::Value(_) => None,
    }
}

fn imported_u8_field(
    element: &RawElement,
    name: &str,
    default: Option<u8>,
    parse: fn(&str) -> Option<u8>,
) -> Option<u8> {
    match read_attribute(element, name) {
        AttributeValue::Missing => default,
        AttributeValue::Invalid => None,
        AttributeValue::Value(value) => parse(value),
    }
}

fn required_marker(element: &RawElement, name: &str) -> Result<String, FdxError> {
    match read_marker(element, name, "") {
        MarkerRead::Value(value) => Ok(value),
        MarkerRead::Unavailable => Err(FdxError::InvalidValue),
    }
}

enum MarkerRead {
    Value(String),
    Unavailable,
}

fn read_marker(element: &RawElement, name: &str, default: &str) -> MarkerRead {
    match read_attribute(element, name) {
        AttributeValue::Missing => MarkerRead::Value(default.to_owned()),
        AttributeValue::Invalid => MarkerRead::Unavailable,
        AttributeValue::Value(value)
            if value.len() <= MAX_DIALOGUE_MARKER_TEXT_BYTES && valid_marker_text(value) =>
        {
            MarkerRead::Value(value.to_owned())
        }
        AttributeValue::Value(_) => MarkerRead::Unavailable,
    }
}

enum AttributeValue<'a> {
    Missing,
    Value(&'a str),
    Invalid,
}

fn read_attribute<'a>(element: &'a RawElement, name: &str) -> AttributeValue<'a> {
    let mut found = None;
    for item in &element.attributes {
        if item.name.namespace_uri.is_none() && item.name.local_name == name {
            if found.is_some() {
                return AttributeValue::Invalid;
            }
            found = Some(item.value.as_str());
        }
    }
    match found {
        Some(value) => AttributeValue::Value(value),
        None => AttributeValue::Missing,
    }
}

fn first_direct_element<'a>(
    parent: &'a RawElement,
    name: &str,
    namespace: Option<&str>,
) -> Option<&'a RawElement> {
    parent.children.iter().find_map(|node| match node {
        RawNode::Element(element)
            if element.name.local_name == name
                && element.name.namespace_uri.as_deref() == namespace =>
        {
            Some(element)
        }
        _ => None,
    })
}

fn parse_boolean(value: &str) -> Option<bool> {
    match value {
        "Yes" => Some(true),
        "No" => Some(false),
        _ => None,
    }
}

fn parse_font_size(value: &str) -> Option<u8> {
    if value.is_empty() || value.len() > 2 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let size = value.parse::<u8>().ok()?;
    (1..=72).contains(&size).then_some(size)
}

fn parse_u8(value: &str) -> Option<u8> {
    (!value.is_empty() && value.len() <= 3 && value.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| value.parse().ok())
        .flatten()
}

fn required_font(element: &RawElement, name: &str, max_bytes: usize) -> Result<String, FdxError> {
    let value = attribute(element, name).ok_or(FdxError::InvalidValue)?;
    if value.is_empty() || value.len() > max_bytes || !valid_font_text(value) {
        return Err(FdxError::InvalidValue);
    }
    Ok(value.to_owned())
}

fn required_style(element: &RawElement, name: &str) -> Result<String, FdxError> {
    let value = attribute(element, name).ok_or(FdxError::InvalidValue)?;
    if value.len() > MAX_DIALOGUE_MARKER_STYLE_BYTES || !valid_font_text(value) {
        return Err(FdxError::InvalidValue);
    }
    Ok(value.to_owned())
}

fn valid_marker_text(value: &str) -> bool {
    value.chars().all(valid_xml_char) && !value.chars().any(char::is_control)
}

fn valid_font_text(value: &str) -> bool {
    value.chars().all(valid_xml_char) && !value.chars().any(char::is_control)
}

fn valid_xml_char(character: char) -> bool {
    matches!(character, '\u{9}' | '\u{a}' | '\u{d}')
        || ('\u{20}'..='\u{d7ff}').contains(&character)
        || ('\u{e000}'..='\u{fffd}').contains(&character)
        || ('\u{10000}'..='\u{10ffff}').contains(&character)
}

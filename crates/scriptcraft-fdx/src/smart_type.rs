//! Bounded SmartType defaults and raw FDX projection.

use crate::diagnostics::FdxError;
use crate::reader::{parse_document, RawElement, RawNode};
use crate::tree::{preserved_element, preserved_element_owned};
use scriptcraft_model::preservation::PreservedNode;
use scriptcraft_model::{
    DialogueContinuationSettings, SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity,
    SmartTypeList, SmartTypeSettings, SmartTypeSuppression, MAX_SMARTTYPE_ENTRIES_PER_CATEGORY,
    MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_IDENTITY_BYTES, MAX_SMARTTYPE_SEPARATOR_BYTES,
    MAX_SMARTTYPE_SUPPRESSED_IDENTITIES_PER_CATEGORY, MAX_SMARTTYPE_SUPPRESSION_TEXT_BYTES,
    MAX_SMARTTYPE_TEXT_BYTES,
};
use std::collections::BTreeSet;
use std::sync::OnceLock;

const SUPPRESSION_NAMESPACE: &str = "urn:scriptcraft:smart-type";
const SUPPRESSION_CATEGORIES: [&str; 6] = [
    "Characters",
    "Extensions",
    "SceneIntros",
    "Locations",
    "Times",
    "Transitions",
];

const CATEGORY_ELEMENTS: [(&str, &str); 6] = [
    ("Characters", "Character"),
    ("Extensions", "Extension"),
    ("SceneIntros", "SceneIntro"),
    ("Locations", "Location"),
    ("TimesOfDay", "TimeOfDay"),
    ("Transitions", "Transition"),
];

/// Builds the supported SmartType tree for preservation-free output. Unavailable
/// categories remain empty rather than turning rejected source into valid entries.
pub(crate) fn generated_smart_type(settings: &SmartTypeSettings) -> PreservedNode {
    let mut feature = preserved_element("SmartType", Vec::new());
    for (index, (category_name, entry_name)) in CATEGORY_ELEMENTS.iter().enumerate() {
        let category = SmartTypeCategory::ALL[index];
        let separator = match category {
            SmartTypeCategory::SceneIntros => Some(settings.scene_intro_separator()),
            SmartTypeCategory::Times => Some(settings.time_separator()),
            _ => None,
        };
        let mut element = match separator {
            Some(value) => preserved_element_owned(
                category_name,
                vec![("Separator".to_owned(), value.to_owned())],
            ),
            None => preserved_element(category_name, Vec::new()),
        };
        let list = settings.list(category);
        if matches!(list.availability(), SmartTypeAvailability::Available) {
            for value in list.entries() {
                let mut entry = preserved_element(entry_name, Vec::new());
                entry
                    .children
                    .push(PreservedNode::Text(value.clone().into()));
                element.children.push(PreservedNode::Element(entry));
            }
        }
        feature.children.push(PreservedNode::Element(element));
    }
    PreservedNode::Element(feature)
}

#[derive(Clone)]
struct RawSmartTypeDefaults {
    entries: [Vec<String>; 6],
    scene_intro_separator: String,
    time_separator: String,
    dialogue_continuation: DialogueContinuationSettings,
}

/// Returns the immutable Screenplay continuation defaults from the same cached
/// raw parse used by the SmartType defaults provider.
pub fn builtin_dialogue_continuation_defaults() -> Result<DialogueContinuationSettings, FdxError> {
    let defaults = cached_packaged_defaults()?;
    Ok(defaults.dialogue_continuation)
}

/// Imports effective continuation settings using the shared Screenplay defaults.
pub(crate) fn import_dialogue_continuation(
    root: &RawElement,
    root_namespace: Option<&str>,
) -> Result<DialogueContinuationSettings, FdxError> {
    let defaults = cached_packaged_defaults()?;
    crate::mores_and_continueds::import_dialogue_continuation(
        root,
        root_namespace,
        &defaults.dialogue_continuation,
    )
}

/// Returns the immutable effective SmartType values packaged with Screenplay.
/// The raw resource is parsed once; callers receive independent validated values.
pub fn builtin_smart_type_defaults() -> Result<SmartTypeSettings, FdxError> {
    let defaults = cached_packaged_defaults()?;
    make_settings(
        defaults.entries,
        std::array::from_fn(|_| None),
        defaults.scene_intro_separator,
        defaults.time_separator,
        SmartTypeSuppression::default(),
    )
}

fn cached_packaged_defaults() -> Result<RawSmartTypeDefaults, FdxError> {
    static DEFAULTS: OnceLock<Result<RawSmartTypeDefaults, FdxError>> = OnceLock::new();
    DEFAULTS.get_or_init(parse_packaged_defaults).clone()
}

/// Imports the first supported SmartType projection, falling back field-by-field
/// to the catalog-owned Screenplay defaults without rewriting retained source.
pub(crate) fn import_smart_type(
    root: &RawElement,
    root_namespace: Option<&str>,
) -> Result<SmartTypeSettings, FdxError> {
    let defaults = builtin_smart_type_defaults()?;
    let feature = first_direct_element(root, "SmartType", root_namespace);
    let mut entries: [Vec<String>; 6] = std::array::from_fn(|index| {
        defaults
            .list(SmartTypeCategory::ALL[index])
            .entries()
            .to_vec()
    });
    let mut unavailable: [Option<usize>; 6] = [None; 6];
    let mut scene_intro_separator = defaults.scene_intro_separator().to_owned();
    let mut time_separator = defaults.time_separator().to_owned();
    let mut aggregate_bytes = SmartTypeCategory::ALL
        .iter()
        .map(|category| {
            defaults
                .list(*category)
                .entries()
                .iter()
                .map(String::len)
                .sum::<usize>()
        })
        .sum::<usize>()
        .saturating_add(defaults.scene_intro_separator().len())
        .saturating_add(defaults.time_separator().len());

    if let Some(feature) = feature {
        for (index, (category_name, entry_name)) in CATEGORY_ELEMENTS.iter().enumerate() {
            let Some(category) = first_direct_element(feature, category_name, root_namespace)
            else {
                continue;
            };
            let default_category_bytes = defaults
                .list(SmartTypeCategory::ALL[index])
                .entries()
                .iter()
                .map(String::len)
                .sum::<usize>();
            aggregate_bytes = aggregate_bytes.saturating_sub(default_category_bytes);
            let separator = match index {
                2 => read_separator(category),
                4 => read_separator(category),
                _ => SeparatorField::NotApplicable,
            };
            let mut category_unavailable = None;
            match separator {
                SeparatorField::Value(value) if value.len() <= MAX_SMARTTYPE_SEPARATOR_BYTES => {
                    let current_len = if index == 2 {
                        scene_intro_separator.len()
                    } else if index == 4 {
                        time_separator.len()
                    } else {
                        0
                    };
                    let adjusted_total = aggregate_bytes
                        .checked_sub(current_len)
                        .and_then(|total| total.checked_add(value.len()));
                    if adjusted_total.is_some_and(|total| total <= MAX_SMARTTYPE_TEXT_BYTES) {
                        aggregate_bytes = adjusted_total.unwrap_or(aggregate_bytes);
                        if index == 2 {
                            scene_intro_separator = value;
                        } else if index == 4 {
                            time_separator = value;
                        }
                    } else {
                        category_unavailable = Some(1);
                    }
                }
                SeparatorField::Value(_) | SeparatorField::Invalid => {
                    category_unavailable = Some(1);
                }
                SeparatorField::Missing | SeparatorField::NotApplicable => {}
            }

            let projection =
                project_category(category, entry_name, root_namespace, aggregate_bytes);
            if let Some(omitted) = category_unavailable {
                unavailable[index] = Some(omitted);
                entries[index].clear();
                continue;
            }
            match projection {
                CategoryProjection::Available(values, bytes) => {
                    aggregate_bytes = aggregate_bytes.saturating_add(bytes);
                    entries[index] = values;
                }
                CategoryProjection::Unavailable(omitted) => {
                    unavailable[index] = Some(omitted);
                    entries[index].clear();
                }
            }
        }
    }

    make_settings(
        entries,
        unavailable,
        scene_intro_separator,
        time_separator,
        import_suppressions(root),
    )
}

fn parse_packaged_defaults() -> Result<RawSmartTypeDefaults, FdxError> {
    let bytes = crate::builtin_templates::screenplay_bytes();
    if bytes.len() > crate::MAX_SOURCE_BYTES {
        return Err(FdxError::ResourceLimit);
    }
    let nodes = parse_document(bytes)?;
    let roots = nodes
        .iter()
        .filter_map(|node| match node {
            RawNode::Element(element) => Some(element),
            _ => None,
        })
        .collect::<Vec<_>>();
    if roots.len() != 1 {
        return Err(FdxError::InvalidRoot);
    }
    let root = roots[0];
    let namespace = root.name.namespace_uri.as_deref();
    let dialogue_continuation = crate::mores_and_continueds::packaged_defaults(root, namespace)?;
    let feature =
        first_direct_element(root, "SmartType", namespace).ok_or(FdxError::InvalidValue)?;
    let mut entries: [Vec<String>; 6] = std::array::from_fn(|_| Vec::new());
    let mut total_bytes = 0usize;
    let mut separators = [String::new(), String::new()];
    for (index, (category_name, entry_name)) in CATEGORY_ELEMENTS.iter().enumerate() {
        let category = first_direct_element(feature, category_name, namespace)
            .ok_or(FdxError::InvalidValue)?;
        let projected = project_category(category, entry_name, namespace, total_bytes);
        let CategoryProjection::Available(values, bytes) = projected else {
            return Err(FdxError::ResourceLimit);
        };
        total_bytes = total_bytes.saturating_add(bytes);
        entries[index] = values;
        if index == 2 || index == 4 {
            let separator_index = if index == 2 { 0 } else { 1 };
            separators[separator_index] = match read_separator(category) {
                SeparatorField::Value(value) if value.len() <= MAX_SMARTTYPE_SEPARATOR_BYTES => {
                    value
                }
                _ => return Err(FdxError::InvalidValue),
            };
        }
    }
    Ok(RawSmartTypeDefaults {
        entries,
        scene_intro_separator: separators[0].clone(),
        time_separator: separators[1].clone(),
        dialogue_continuation,
    })
}

enum SeparatorField {
    Missing,
    Value(String),
    Invalid,
    NotApplicable,
}

fn read_separator(element: &RawElement) -> SeparatorField {
    let mut found = None;
    for attribute in &element.attributes {
        if attribute.name.namespace_uri.is_none() && attribute.name.local_name == "Separator" {
            if found.is_some() {
                return SeparatorField::Invalid;
            }
            found = Some(attribute.value.clone());
        }
    }
    match found {
        Some(value) => SeparatorField::Value(value),
        None => SeparatorField::Missing,
    }
}

enum CategoryProjection {
    Available(Vec<String>, usize),
    Unavailable(usize),
}

fn project_category(
    category: &RawElement,
    entry_name: &str,
    namespace: Option<&str>,
    aggregate_bytes_before: usize,
) -> CategoryProjection {
    let mut entries = Vec::new();
    let mut count = 0usize;
    let mut bytes = 0usize;
    let mut omitted = 0usize;
    let mut malformed = false;

    for child in &category.children {
        match child {
            RawNode::Element(element) if element.name.namespace_uri.as_deref() != namespace => {}
            RawNode::Element(element) if element.name.local_name != entry_name => {
                malformed = true;
                omitted = omitted.saturating_add(1);
            }
            RawNode::Element(element) => {
                count = count.saturating_add(1);
                let value = direct_text_value(element);
                let Some(value) = value else {
                    malformed = true;
                    omitted = omitted.saturating_add(1);
                    continue;
                };
                let next_category_bytes = bytes.checked_add(value.len());
                let next_aggregate_bytes =
                    aggregate_bytes_before.checked_add(next_category_bytes.unwrap_or(usize::MAX));
                if value.len() > MAX_SMARTTYPE_ENTRY_BYTES
                    || count > MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
                    || next_aggregate_bytes.map_or(true, |total| total > MAX_SMARTTYPE_TEXT_BYTES)
                {
                    malformed = true;
                    omitted = omitted.saturating_add(1);
                    continue;
                }
                bytes = next_category_bytes.unwrap_or(bytes);
                entries.push(value);
            }
            RawNode::Text(value) | RawNode::CData(value) if value.trim().is_empty() => {}
            RawNode::Comment(_) | RawNode::ProcessingInstruction { .. } => {}
            RawNode::Text(_) | RawNode::CData(_) => {
                malformed = true;
                omitted = omitted.saturating_add(1);
            }
        }
    }
    if malformed {
        CategoryProjection::Unavailable(omitted.min(MAX_SMARTTYPE_ENTRIES_PER_CATEGORY))
    } else {
        CategoryProjection::Available(entries, bytes)
    }
}

fn direct_text_value(element: &RawElement) -> Option<String> {
    if !element.attributes.is_empty() {
        return None;
    }
    let mut value = String::new();
    for child in &element.children {
        match child {
            RawNode::Text(text) | RawNode::CData(text) => value.push_str(text),
            RawNode::Comment(_) | RawNode::ProcessingInstruction { .. } => return None,
            RawNode::Element(_) => return None,
        }
    }
    Some(value)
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

fn make_settings(
    entries: [Vec<String>; 6],
    unavailable: [Option<usize>; 6],
    scene_intro_separator: String,
    time_separator: String,
    suppression: SmartTypeSuppression,
) -> Result<SmartTypeSettings, FdxError> {
    let lists: [Result<SmartTypeList, scriptcraft_model::ModelError>; 6] =
        std::array::from_fn(|index| match unavailable[index] {
            Some(omitted) => SmartTypeList::unavailable(omitted),
            None => SmartTypeList::available(entries[index].clone()),
        });
    let lists = lists.map(|result| result.map_err(crate::diagnostics::map_model_error));
    let lists = lists
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| FdxError::InvalidValue)?;
    SmartTypeSettings::new_with_suppression(
        lists,
        scene_intro_separator,
        time_separator,
        suppression,
    )
    .map_err(crate::diagnostics::map_model_error)
}

/// Projects only the first direct-root private extension. Unsupported optional
/// metadata is represented as unavailable without exposing a trusted prefix.
fn import_suppressions(root: &RawElement) -> SmartTypeSuppression {
    let Some(extension) = first_direct_element(root, "Suppressions", Some(SUPPRESSION_NAMESPACE))
    else {
        return SmartTypeSuppression::default();
    };

    let mut version = None;
    for attribute in &extension.attributes {
        match attribute.name.namespace_uri.as_deref() {
            None if attribute.name.local_name == "Version" && version.is_none() => {
                version = Some(attribute.value.as_str());
            }
            None => return SmartTypeSuppression::unavailable(),
            Some(SUPPRESSION_NAMESPACE) => return SmartTypeSuppression::unavailable(),
            Some(_) => {}
        }
    }
    if version != Some("1") {
        return SmartTypeSuppression::unavailable();
    }

    let mut sets: [BTreeSet<SmartTypeIdentity>; 6] = std::array::from_fn(|_| BTreeSet::new());
    let mut selected = [false; 6];
    let mut raw_counts = [0usize; 6];
    let mut total_bytes = 0usize;
    for child in &extension.children {
        let category = match child {
            RawNode::Element(element)
                if element.name.namespace_uri.as_deref() == Some(SUPPRESSION_NAMESPACE) =>
            {
                element
            }
            RawNode::Element(element) if element.name.namespace_uri.is_none() => {
                return SmartTypeSuppression::unavailable();
            }
            RawNode::Element(_) | RawNode::Comment(_) | RawNode::ProcessingInstruction { .. } => {
                continue
            }
            RawNode::Text(value) | RawNode::CData(value) if is_xml_whitespace(value) => continue,
            RawNode::Text(_) | RawNode::CData(_) => return SmartTypeSuppression::unavailable(),
        };
        if category.name.local_name != "Category" {
            return SmartTypeSuppression::unavailable();
        }
        let mut selector = None;
        for attribute in &category.attributes {
            match attribute.name.namespace_uri.as_deref() {
                None if attribute.name.local_name == "Name" && selector.is_none() => {
                    selector = Some(attribute.value.as_str());
                }
                None => return SmartTypeSuppression::unavailable(),
                Some(SUPPRESSION_NAMESPACE) => return SmartTypeSuppression::unavailable(),
                Some(_) => {}
            }
        }
        let Some(index) =
            selector.and_then(|name| SUPPRESSION_CATEGORIES.iter().position(|item| *item == name))
        else {
            return SmartTypeSuppression::unavailable();
        };
        if selected[index] {
            continue;
        }
        selected[index] = true;
        for identity_node in &category.children {
            let identity = match identity_node {
                RawNode::Element(element)
                    if element.name.namespace_uri.as_deref() == Some(SUPPRESSION_NAMESPACE) =>
                {
                    element
                }
                RawNode::Element(element) if element.name.namespace_uri.is_none() => {
                    return SmartTypeSuppression::unavailable();
                }
                RawNode::Element(_)
                | RawNode::Comment(_)
                | RawNode::ProcessingInstruction { .. } => continue,
                RawNode::Text(value) | RawNode::CData(value) if is_xml_whitespace(value) => {
                    continue
                }
                RawNode::Text(_) | RawNode::CData(_) => return SmartTypeSuppression::unavailable(),
            };
            if identity.name.local_name != "Identity" || !identity.attributes.is_empty() {
                return SmartTypeSuppression::unavailable();
            }
            raw_counts[index] = match raw_counts[index].checked_add(1) {
                Some(count) if count <= MAX_SMARTTYPE_SUPPRESSED_IDENTITIES_PER_CATEGORY => count,
                _ => return SmartTypeSuppression::unavailable(),
            };
            let mut value = String::new();
            for part in &identity.children {
                match part {
                    RawNode::Text(text) | RawNode::CData(text) => {
                        value.push_str(text);
                    }
                    _ => return SmartTypeSuppression::unavailable(),
                }
            }
            if value.len() > MAX_SMARTTYPE_IDENTITY_BYTES {
                return SmartTypeSuppression::unavailable();
            }
            total_bytes = match total_bytes.checked_add(value.len()) {
                Some(total) if total <= MAX_SMARTTYPE_SUPPRESSION_TEXT_BYTES => total,
                _ => return SmartTypeSuppression::unavailable(),
            };
            let Ok(identity) = SmartTypeIdentity::from_normalized(value) else {
                return SmartTypeSuppression::unavailable();
            };
            sets[index].insert(identity);
        }
    }
    SmartTypeSuppression::available(sets).unwrap_or_else(|_| SmartTypeSuppression::unavailable())
}

fn is_xml_whitespace(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t' | '\n' | '\r'))
}

//! Bounded reconciliation for the native SmartType projection and private v1
//! suppression metadata.

use crate::diagnostics::{map_model_error, map_preservation_error, FdxError};
use crate::reader::{RawAttribute, RawElement, RawNode};
use crate::smart_type::import_smart_type;
use scriptcraft_model::preservation::{
    NamespaceBinding, PreservationState, PreservedAttribute, PreservedElement, PreservedNode,
    SourceName,
};
use scriptcraft_model::{
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeList, SmartTypeSettings,
    SmartTypeSuppressionAvailability,
};
use std::collections::BTreeSet;

const PRIVATE_NS: &str = "urn:scriptcraft:smart-type";
const FDX_ROOT: &str = "FinalDraft";
const NATIVE_CATEGORIES: [(&str, &str); 6] = [
    ("Characters", "Character"),
    ("Extensions", "Extension"),
    ("SceneIntros", "SceneIntro"),
    ("Locations", "Location"),
    ("TimesOfDay", "TimeOfDay"),
    ("Transitions", "Transition"),
];
const PRIVATE_CATEGORIES: [&str; 6] = [
    "Characters",
    "Extensions",
    "SceneIntros",
    "Locations",
    "Times",
    "Transitions",
];

/// Reconciles a complete candidate into a detached retained source state.
/// `source_values` must be the strict projection of that current state.
pub fn reconcile_smart_type(
    preservation: &mut PreservationState,
    source_values: &SmartTypeSettings,
    updated_values: &SmartTypeSettings,
) -> Result<(), FdxError> {
    preservation.validate().map_err(map_preservation_error)?;
    let actual = project_retained_smart_type(preservation)?;
    if !actual.same_projection_as(source_values) {
        return Err(FdxError::InvalidValue);
    }
    if source_values.same_projection_as(updated_values) {
        return Ok(());
    }
    validate_complete_candidate(updated_values)?;
    validate_support_gates(source_values, updated_values)?;

    let mut staged = preservation.clone();
    let changed_lists: [bool; 6] = std::array::from_fn(|index| {
        let category = SmartTypeCategory::ALL[index];
        source_values.list(category).entries() != updated_values.list(category).entries()
    });
    let changed_separators = [
        source_values.scene_intro_separator() != updated_values.scene_intro_separator(),
        source_values.time_separator() != updated_values.time_separator(),
    ];
    for index in 0..6 {
        let separator_changed = match index {
            2 => changed_separators[0],
            4 => changed_separators[1],
            _ => false,
        };
        if changed_lists[index] || separator_changed {
            reconcile_native_category(
                &mut staged,
                index,
                updated_values,
                source_values,
                changed_lists[index],
                separator_changed,
            )?;
        }
    }
    if source_values.suppression() != updated_values.suppression() {
        reconcile_suppressions(&mut staged, updated_values)?;
    }

    let projected = project_retained_smart_type(&staged)?;
    if !projected.same_projection_as(updated_values) {
        return Err(FdxError::InvalidValue);
    }
    staged.rebuild_managed_paragraph_index();
    staged.rebuild_indexes();
    staged.validate().map_err(map_preservation_error)?;
    validate_staged_xml(&staged)?;
    if staged.source != preservation.source
        || staged.anchors != preservation.anchors
        || staged.identities != preservation.identities
        || staged.references != preservation.references
        || staged.board_graph != preservation.board_graph
    {
        return Err(FdxError::InvalidValue);
    }
    *preservation = staged;
    Ok(())
}

/// Projects the current retained first-wins SmartType authorities.
pub(crate) fn project_retained_smart_type(
    preservation: &PreservationState,
) -> Result<SmartTypeSettings, FdxError> {
    let root = retained_root(preservation)?;
    let root_namespace = root.name.namespace_uri.as_deref();
    let native = root.children.iter().find(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "SmartType" && element.name.namespace_uri.as_deref() == root_namespace));
    let private = root.children.iter().find(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "Suppressions" && element.name.namespace_uri.as_deref() == Some(PRIVATE_NS)));
    let children = root
        .children
        .iter()
        .filter_map(|node| {
            let selected = native.is_some_and(|selected| std::ptr::eq(selected, node))
                || private.is_some_and(|selected| std::ptr::eq(selected, node));
            if !selected {
                return None;
            }
            match node {
                PreservedNode::Element(element) => Some(RawNode::Element(raw_element(element))),
                _ => None,
            }
        })
        .collect();
    let raw_root = RawElement {
        name: root.name.clone(),
        attributes: root
            .attributes
            .iter()
            .map(|attribute| RawAttribute {
                name: attribute.name.clone(),
                value: attribute.value.clone(),
            })
            .collect(),
        namespace_bindings: root.namespace_bindings.clone(),
        children,
    };
    import_smart_type(&raw_root, root_namespace)
}

/// Creates canonical private output only when available suppression is nonempty.
pub(crate) fn generated_smart_type_suppressions(
    settings: &SmartTypeSettings,
) -> Result<Option<PreservedNode>, FdxError> {
    let suppression = settings.suppression();
    if suppression.availability() != SmartTypeSuppressionAvailability::Available {
        return Err(FdxError::InvalidValue);
    }
    if PRIVATE_CATEGORIES.iter().enumerate().all(|(index, _)| {
        suppression
            .identities(SmartTypeCategory::ALL[index])
            .is_empty()
    }) {
        return Ok(None);
    }
    let mut extension = private_element(
        "scst:Suppressions",
        "Suppressions",
        vec![(None, "Version", "1")],
    );
    extension.namespace_bindings.push(NamespaceBinding {
        prefix: "scst".to_owned(),
        namespace_uri: PRIVATE_NS.to_owned(),
    });
    for (index, selector) in PRIVATE_CATEGORIES.iter().enumerate() {
        let identities = suppression.identities(SmartTypeCategory::ALL[index]);
        if identities.is_empty() {
            continue;
        }
        let mut category = private_element(
            &format!("scst:Category"),
            "Category",
            vec![(None, "Name", selector)],
        );
        for identity in identities {
            let mut node = private_element("scst:Identity", "Identity", Vec::new());
            node.children
                .push(PreservedNode::Text(identity.as_str().into()));
            category.children.push(PreservedNode::Element(node));
        }
        extension.children.push(PreservedNode::Element(category));
    }
    Ok(Some(PreservedNode::Element(extension)))
}

/// Ensures source-backed saving cannot make unsupported original authorities
/// appear supported by replacing their retained first-wins source region.
pub(crate) fn guard_original_unsupported_smart_type(
    original: &PreservationState,
    current: &PreservationState,
    candidate: &SmartTypeSettings,
) -> Result<(), FdxError> {
    let original_values = project_retained_smart_type(original)?;
    let current_values = project_retained_smart_type(current)?;
    let original_root = retained_root(original)?;
    let current_root = retained_root(current)?;
    let original_namespace = original_root.name.namespace_uri.as_deref();
    for (index, (category_name, _)) in NATIVE_CATEGORIES.iter().enumerate() {
        let category = SmartTypeCategory::ALL[index];
        if matches!(
            original_values.list(category).availability(),
            SmartTypeAvailability::Unavailable { .. }
        ) {
            if original_values.list(category).availability()
                != current_values.list(category).availability()
                || original_values.list(category).availability()
                    != candidate.list(category).availability()
            {
                return Err(FdxError::InvalidValue);
            }
            let original_region =
                selected_native_region(original_root, original_namespace, category_name);
            let current_region = selected_native_region(
                current_root,
                current_root.name.namespace_uri.as_deref(),
                category_name,
            );
            if original_region != current_region {
                return Err(FdxError::InvalidValue);
            }
        }
    }
    if original_values.suppression().availability() == SmartTypeSuppressionAvailability::Unavailable
    {
        if selected_private_region(original_root) != selected_private_region(current_root) {
            return Err(FdxError::InvalidValue);
        }
        if !native_values_same(&original_values, candidate) {
            return Err(FdxError::InvalidValue);
        }
    }
    Ok(())
}

fn validate_complete_candidate(settings: &SmartTypeSettings) -> Result<(), FdxError> {
    let lists: [Result<SmartTypeList, scriptcraft_model::ModelError>; 6] =
        std::array::from_fn(|index| {
            let category = SmartTypeCategory::ALL[index];
            match settings.list(category).availability() {
                SmartTypeAvailability::Available => {
                    SmartTypeList::available(settings.list(category).entries().to_vec())
                }
                SmartTypeAvailability::Unavailable { omitted_entries } => {
                    SmartTypeList::unavailable(*omitted_entries)
                }
            }
        });
    let lists = lists.map(|result| result.map_err(map_model_error));
    let lists = lists
        .into_iter()
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| FdxError::InvalidValue)?;
    SmartTypeSettings::new_with_suppression(
        lists,
        settings.scene_intro_separator().to_owned(),
        settings.time_separator().to_owned(),
        settings.suppression().clone(),
    )
    .map(|_| ())
    .map_err(map_model_error)
}

fn validate_support_gates(
    source: &SmartTypeSettings,
    candidate: &SmartTypeSettings,
) -> Result<(), FdxError> {
    for index in 0..6 {
        let category = SmartTypeCategory::ALL[index];
        let changed = source.list(category).entries() != candidate.list(category).entries();
        let separator_changed = match category {
            SmartTypeCategory::SceneIntros => {
                source.scene_intro_separator() != candidate.scene_intro_separator()
            }
            SmartTypeCategory::Times => source.time_separator() != candidate.time_separator(),
            _ => false,
        };
        if (changed || separator_changed)
            && (!matches!(
                source.list(category).availability(),
                SmartTypeAvailability::Available
            ) || !matches!(
                candidate.list(category).availability(),
                SmartTypeAvailability::Available
            ))
        {
            return Err(FdxError::InvalidValue);
        }
        if changed || separator_changed {
            if source.suppression().availability() != SmartTypeSuppressionAvailability::Available
                || candidate.suppression().availability()
                    != SmartTypeSuppressionAvailability::Available
            {
                return Err(FdxError::InvalidValue);
            }
        }
        if source.list(category).availability() != candidate.list(category).availability() {
            return Err(FdxError::InvalidValue);
        }
    }
    if source.suppression().availability() != candidate.suppression().availability() {
        return Err(FdxError::InvalidValue);
    }
    if source.suppression() != candidate.suppression()
        && (source.suppression().availability() != SmartTypeSuppressionAvailability::Available
            || candidate.suppression().availability()
                != SmartTypeSuppressionAvailability::Available)
    {
        return Err(FdxError::InvalidValue);
    }
    Ok(())
}

fn native_values_same(left: &SmartTypeSettings, right: &SmartTypeSettings) -> bool {
    SmartTypeCategory::ALL.iter().all(|category| {
        left.list(*category).entries() == right.list(*category).entries()
            && left.list(*category).availability() == right.list(*category).availability()
    }) && left.scene_intro_separator() == right.scene_intro_separator()
        && left.time_separator() == right.time_separator()
}

fn retained_root(preservation: &PreservationState) -> Result<&PreservedElement, FdxError> {
    let elements = preservation
        .sections
        .iter()
        .flat_map(|section| section.children.iter())
        .filter_map(|node| {
            if let PreservedNode::Element(element) = node {
                Some(element)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    if elements.len() != 1
        || elements[0].name.local_name != FDX_ROOT
        || unqualified_attribute(elements[0], "DocumentType") != Some("Script")
    {
        return Err(FdxError::InvalidRoot);
    }
    Ok(elements[0])
}

fn retained_root_mut(
    preservation: &mut PreservationState,
) -> Result<&mut PreservedElement, FdxError> {
    let positions = preservation
        .sections
        .iter()
        .enumerate()
        .flat_map(|(section_index, section)| {
            section
                .children
                .iter()
                .enumerate()
                .filter_map(move |(node_index, node)| {
                    if matches!(node, PreservedNode::Element(_)) {
                        Some((section_index, node_index))
                    } else {
                        None
                    }
                })
        })
        .collect::<Vec<_>>();
    if positions.len() != 1 {
        return Err(FdxError::InvalidRoot);
    }
    let (section_index, node_index) = positions[0];
    match preservation
        .sections
        .get_mut(section_index)
        .and_then(|section| section.children.get_mut(node_index))
    {
        Some(PreservedNode::Element(element))
            if element.name.local_name == FDX_ROOT
                && unqualified_attribute(element, "DocumentType") == Some("Script") =>
        {
            Ok(element)
        }
        _ => Err(FdxError::InvalidRoot),
    }
}

fn raw_element(element: &PreservedElement) -> RawElement {
    RawElement {
        name: element.name.clone(),
        attributes: element
            .attributes
            .iter()
            .map(|attribute| RawAttribute {
                name: attribute.name.clone(),
                value: attribute.value.clone(),
            })
            .collect(),
        namespace_bindings: element.namespace_bindings.clone(),
        children: element.children.iter().map(raw_node).collect(),
    }
}

fn raw_node(node: &PreservedNode) -> RawNode {
    match node {
        PreservedNode::Element(element) => RawNode::Element(raw_element(element)),
        PreservedNode::Text(text) => RawNode::Text(text.as_str().to_owned()),
        PreservedNode::CData(text) => RawNode::CData(text.as_str().to_owned()),
        PreservedNode::Comment(text) => RawNode::Comment(text.as_str().to_owned()),
        PreservedNode::ProcessingInstruction { target, data } => RawNode::ProcessingInstruction {
            target: target.as_str().to_owned(),
            data: data.as_str().to_owned(),
        },
    }
}

fn selected_native_region<'a>(
    root: &'a PreservedElement,
    namespace: Option<&str>,
    category_name: &str,
) -> Option<&'a PreservedNode> {
    let feature = root.children.iter().find(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "SmartType" && element.name.namespace_uri.as_deref() == namespace))?;
    let PreservedNode::Element(feature) = feature else {
        return None;
    };
    feature.children.iter().find(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == category_name && element.name.namespace_uri.as_deref() == namespace))
}

fn selected_private_region(root: &PreservedElement) -> Option<&PreservedNode> {
    root.children.iter().find(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "Suppressions" && element.name.namespace_uri.as_deref() == Some(PRIVATE_NS)))
}

fn reconcile_native_category(
    preservation: &mut PreservationState,
    index: usize,
    candidate: &SmartTypeSettings,
    baseline: &SmartTypeSettings,
    list_changed: bool,
    separator_changed: bool,
) -> Result<(), FdxError> {
    let (category_name, entry_name) = NATIVE_CATEGORIES[index];
    let root = retained_root_mut(preservation)?;
    let root_namespace = root.name.namespace_uri.clone();
    let feature_index = root.children.iter().position(|node| {
        matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "SmartType" && element.name.namespace_uri == root_namespace)
    });
    let feature_index = match feature_index {
        Some(index) => index,
        None => {
            let element = child_element(&root.name, "SmartType", Vec::new());
            root.children.push(PreservedNode::Element(element));
            root.children.len() - 1
        }
    };
    let PreservedNode::Element(feature) = &mut root.children[feature_index] else {
        return Err(FdxError::InvalidValue);
    };
    let category_index = feature.children.iter().position(|node| {
        matches!(node, PreservedNode::Element(element)
        if element.name.local_name == category_name && element.name.namespace_uri == root_namespace)
    });
    let category_was_missing = category_index.is_none();
    let category_index = match category_index {
        Some(index) => index,
        None => {
            let mut attributes = Vec::new();
            if separator_changed {
                attributes.push(plain_attribute(
                    "Separator",
                    separator_for(candidate, index)?,
                ));
            }
            let category = child_element(&feature.name, category_name, attributes);
            feature.children.push(PreservedNode::Element(category));
            feature.children.len() - 1
        }
    };
    let PreservedNode::Element(category) = &mut feature.children[category_index] else {
        return Err(FdxError::InvalidValue);
    };
    if separator_changed && !category_was_missing {
        let value = separator_for(candidate, index)?;
        if let Some(attribute) = category.attributes.iter_mut().find(|attribute| {
            attribute.name.namespace_uri.is_none() && attribute.name.local_name == "Separator"
        }) {
            attribute.value = value.to_owned();
        } else {
            category
                .attributes
                .push(plain_attribute("Separator", value));
        }
    }
    if list_changed || category_was_missing {
        // A newly materialized category must retain the current effective list
        // when only its separator changed; it may have come from defaults.
        let values = if list_changed {
            candidate.list(SmartTypeCategory::ALL[index]).entries()
        } else {
            baseline.list(SmartTypeCategory::ALL[index]).entries()
        };
        replace_native_entries(category, entry_name, root_namespace.as_deref(), values)?;
    }
    Ok(())
}

fn separator_for(settings: &SmartTypeSettings, index: usize) -> Result<&str, FdxError> {
    match index {
        2 => Ok(settings.scene_intro_separator()),
        4 => Ok(settings.time_separator()),
        _ => Err(FdxError::InvalidValue),
    }
}

fn replace_native_entries(
    category: &mut PreservedElement,
    entry_name: &str,
    namespace: Option<&str>,
    values: &[String],
) -> Result<(), FdxError> {
    let owned_indices = category
        .children
        .iter()
        .enumerate()
        .filter_map(|(index, node)| match node {
            PreservedNode::Element(element)
                if element.name.local_name == entry_name
                    && element.name.namespace_uri.as_deref() == namespace =>
            {
                Some(index)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    let old_nodes = owned_indices
        .iter()
        .filter_map(|index| category.children.get(*index))
        .collect::<Vec<_>>();
    let mut chosen = Vec::with_capacity(values.len());
    let mut used = BTreeSet::new();
    for value in values {
        let found = old_nodes.iter().enumerate().find_map(|(old_index, node)| {
            if used.contains(&old_index) {
                return None;
            }
            let PreservedNode::Element(element) = node else {
                return None;
            };
            (native_entry_value(element).as_deref() == Some(value.as_str())).then_some(old_index)
        });
        if let Some(old_index) = found {
            used.insert(old_index);
            chosen.push((*old_nodes[old_index]).clone());
        } else {
            chosen.push(PreservedNode::Element(new_native_entry(
                category, entry_name, namespace, value,
            )));
        }
    }
    for (old_index, node) in old_nodes.iter().enumerate() {
        if !used.contains(&old_index) {
            if let PreservedNode::Element(element) = node {
                if !element.namespace_bindings.is_empty() {
                    return Err(FdxError::UnsupportedConstruct);
                }
            }
        }
    }
    if owned_indices.is_empty() {
        let insert_at = category.children.len();
        category.children.splice(insert_at..insert_at, chosen);
        return Ok(());
    }
    let mut replacement = Vec::with_capacity(category.children.len() + values.len());
    let mut next_owned = 0usize;
    let mut last_owned_position = None;
    for (index, node) in category.children.iter().enumerate() {
        if owned_indices.binary_search(&index).is_ok() {
            last_owned_position = Some(replacement.len());
            if let Some(value) = chosen.get(next_owned) {
                replacement.push(value.clone());
                next_owned += 1;
            }
        } else {
            replacement.push(node.clone());
        }
    }
    if next_owned < chosen.len() {
        let position = last_owned_position.map_or(replacement.len(), |position| position + 1);
        replacement.splice(position..position, chosen[next_owned..].iter().cloned());
    }
    category.children = replacement.into();
    Ok(())
}

fn native_entry_value(element: &PreservedElement) -> Option<String> {
    if !element.attributes.is_empty() {
        return None;
    }
    let mut value = String::new();
    for child in &element.children {
        match child {
            PreservedNode::Text(text) | PreservedNode::CData(text) => value.push_str(text),
            _ => return None,
        }
    }
    Some(value)
}

fn new_native_entry(
    category: &PreservedElement,
    name: &str,
    namespace: Option<&str>,
    value: &str,
) -> PreservedElement {
    let mut element = child_element(&category.name, name, Vec::new());
    element.name.namespace_uri = namespace.map(str::to_owned);
    element
        .children
        .push(PreservedNode::Text(value.to_owned().into()));
    element
}

fn reconcile_suppressions(
    preservation: &mut PreservationState,
    settings: &SmartTypeSettings,
) -> Result<(), FdxError> {
    let root = retained_root_mut(preservation)?;
    let extension_index = root.children.iter().position(|node| matches!(node, PreservedNode::Element(element)
        if element.name.local_name == "Suppressions" && element.name.namespace_uri.as_deref() == Some(PRIVATE_NS)));
    if extension_index.is_none() {
        if let Some(PreservedNode::Element(extension)) =
            generated_smart_type_suppressions(settings)?
        {
            let prefix = safe_private_prefix(root)?;
            root.children
                .push(PreservedNode::Element(rename_private_prefix(
                    extension, &prefix,
                )));
        }
        return Ok(());
    }
    let extension_index = extension_index.unwrap_or(0);
    let PreservedNode::Element(extension) = &mut root.children[extension_index] else {
        return Err(FdxError::InvalidValue);
    };
    for index in 0..6 {
        let category = SmartTypeCategory::ALL[index];
        let candidate = settings.suppression().identities(category);
        let category_index = extension.children.iter().position(|node| matches!(node, PreservedNode::Element(element)
            if element.name.local_name == "Category" && element.name.namespace_uri.as_deref() == Some(PRIVATE_NS)
                && unqualified_attribute(element, "Name") == Some(PRIVATE_CATEGORIES[index])));
        let Some(category_index) = category_index else {
            if candidate.is_empty() {
                continue;
            }
            let mut new_category = private_child(
                extension,
                "Category",
                vec![("Name", PRIVATE_CATEGORIES[index])],
            );
            for identity in candidate {
                let mut node = private_child(&new_category, "Identity", Vec::new());
                node.children
                    .push(PreservedNode::Text(identity.as_str().into()));
                new_category.children.push(PreservedNode::Element(node));
            }
            extension
                .children
                .push(PreservedNode::Element(new_category));
            continue;
        };
        let PreservedNode::Element(category_element) = &mut extension.children[category_index]
        else {
            return Err(FdxError::InvalidValue);
        };
        let mut replacement = Vec::new();
        let mut existing = BTreeSet::new();
        for node in category_element.children.iter() {
            let identity = match node {
                PreservedNode::Element(element)
                    if element.name.local_name == "Identity"
                        && element.name.namespace_uri.as_deref() == Some(PRIVATE_NS) =>
                {
                    element_text(element)
                        .and_then(|value| SmartTypeIdentity::from_normalized(value).ok())
                }
                _ => None,
            };
            if let Some(identity) = identity {
                if candidate.contains(&identity) {
                    existing.insert(identity);
                    replacement.push(node.clone());
                } else if matches!(node, PreservedNode::Element(element) if !element.namespace_bindings.is_empty())
                {
                    return Err(FdxError::UnsupportedConstruct);
                }
            } else {
                replacement.push(node.clone());
            }
        }
        for identity in candidate.difference(&existing) {
            let mut node = private_child(category_element, "Identity", Vec::new());
            node.children
                .push(PreservedNode::Text(identity.as_str().into()));
            replacement.push(PreservedNode::Element(node));
        }
        category_element.children = replacement.into();
    }
    Ok(())
}

fn element_text(element: &PreservedElement) -> Option<String> {
    if !element.attributes.is_empty() {
        return None;
    }
    let mut value = String::new();
    for child in &element.children {
        match child {
            PreservedNode::Text(text) | PreservedNode::CData(text) => value.push_str(text),
            _ => return None,
        }
    }
    Some(value)
}

fn unqualified_attribute<'a>(element: &'a PreservedElement, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|attribute| {
            attribute.name.namespace_uri.is_none() && attribute.name.local_name == name
        })
        .map(|attribute| attribute.value.as_str())
}

fn private_child(
    parent: &PreservedElement,
    local: &str,
    attributes: Vec<(&str, &str)>,
) -> PreservedElement {
    let prefix = parent
        .name
        .qualified_name
        .as_deref()
        .and_then(|name| name.rsplit_once(':').map(|(prefix, _)| prefix));
    let qualified = prefix.map_or_else(|| local.to_owned(), |prefix| format!("{prefix}:{local}"));
    PreservedElement {
        name: SourceName {
            namespace_uri: Some(PRIVATE_NS.to_owned()),
            local_name: local.to_owned(),
            qualified_name: Some(qualified),
        },
        attributes: attributes
            .into_iter()
            .map(|(name, value)| plain_attribute(name, value))
            .collect(),
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: scriptcraft_model::preservation::SourceOwnership::Opaque,
        dependency_confidence: scriptcraft_model::preservation::DependencyConfidence::Unknown,
        anchor: None,
        children: Vec::new().into(),
    }
}

fn private_element(
    qualified: &str,
    local: &str,
    attributes: Vec<(Option<&str>, &str, &str)>,
) -> PreservedElement {
    PreservedElement {
        name: SourceName {
            namespace_uri: Some(PRIVATE_NS.to_owned()),
            local_name: local.to_owned(),
            qualified_name: Some(qualified.to_owned()),
        },
        attributes: attributes
            .into_iter()
            .map(|(_, name, value)| plain_attribute(name, value))
            .collect(),
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: scriptcraft_model::preservation::SourceOwnership::Opaque,
        dependency_confidence: scriptcraft_model::preservation::DependencyConfidence::Unknown,
        anchor: None,
        children: Vec::new().into(),
    }
}

fn safe_private_prefix(root: &PreservedElement) -> Result<String, FdxError> {
    let mut conflicts = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(element) = stack.pop() {
        for binding in &element.namespace_bindings {
            if binding.namespace_uri != PRIVATE_NS {
                conflicts.insert(binding.prefix.clone());
            }
        }
        for name in std::iter::once(&element.name)
            .chain(element.attributes.iter().map(|attribute| &attribute.name))
        {
            if let Some(prefix) = name
                .qualified_name
                .as_deref()
                .and_then(|qualified| qualified.split_once(':').map(|(prefix, _)| prefix))
            {
                if name.namespace_uri.as_deref() != Some(PRIVATE_NS) {
                    conflicts.insert(prefix.to_owned());
                }
            }
        }
        stack.extend(element.children.iter().filter_map(|node| match node {
            PreservedNode::Element(child) => Some(child),
            _ => None,
        }));
    }
    for suffix in 0..=crate::MAX_SOURCE_EVENTS {
        let candidate = if suffix == 0 {
            "scst".to_owned()
        } else {
            format!("scst{suffix}")
        };
        if !conflicts.contains(&candidate) {
            return Ok(candidate);
        }
    }
    Err(FdxError::ResourceLimit)
}

fn rename_private_prefix(mut element: PreservedElement, prefix: &str) -> PreservedElement {
    fn rename(element: &mut PreservedElement, prefix: &str) {
        if element.name.namespace_uri.as_deref() == Some(PRIVATE_NS) {
            element.name.qualified_name = Some(format!("{prefix}:{}", element.name.local_name));
        }
        for child in &mut element.children {
            if let PreservedNode::Element(child) = child {
                rename(child, prefix);
            }
        }
    }
    if let Some(binding) = element
        .namespace_bindings
        .iter_mut()
        .find(|binding| binding.prefix == "scst")
    {
        binding.prefix = prefix.to_owned();
    }
    rename(&mut element, prefix);
    element
}

fn child_element(
    parent: &SourceName,
    local: &str,
    attributes: Vec<PreservedAttribute>,
) -> PreservedElement {
    let prefix = parent
        .qualified_name
        .as_deref()
        .and_then(|name| name.rsplit_once(':').map(|(prefix, _)| prefix));
    let qualified = prefix.map_or_else(|| local.to_owned(), |prefix| format!("{prefix}:{local}"));
    PreservedElement {
        name: SourceName {
            namespace_uri: parent.namespace_uri.clone(),
            local_name: local.to_owned(),
            qualified_name: Some(qualified),
        },
        attributes,
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: scriptcraft_model::preservation::SourceOwnership::Opaque,
        dependency_confidence: scriptcraft_model::preservation::DependencyConfidence::Unknown,
        anchor: None,
        children: Vec::new().into(),
    }
}

fn plain_attribute(name: &str, value: &str) -> PreservedAttribute {
    PreservedAttribute {
        name: SourceName {
            namespace_uri: None,
            local_name: name.to_owned(),
            qualified_name: Some(name.to_owned()),
        },
        value: value.to_owned(),
    }
}

fn validate_staged_xml(preservation: &PreservationState) -> Result<(), FdxError> {
    let mut output = crate::constants::XML_DECLARATION_WITHOUT_TRAILING_LF.to_owned();
    for section in &preservation.sections {
        for node in &section.children {
            crate::writer::write_node(node, &mut output, 0)?;
        }
    }
    if output.len() > crate::MAX_SOURCE_BYTES {
        return Err(FdxError::SourceTooLarge);
    }
    Ok(())
}

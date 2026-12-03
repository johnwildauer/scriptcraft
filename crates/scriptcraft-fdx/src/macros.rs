use crate::constants::FDX_ROOT;
use crate::diagnostics::{map_model_error, map_preservation_error, FdxError};
use crate::reader::{attribute, parse_document, RawElement, RawNode};
use crate::tree::{
    is_fdx_element, is_preserved_fdx_element, new_lineage_element, raw_element,
    set_unique_attribute, unique_attribute,
};
use scriptcraft_model::preservation::{
    PreservationState, PreservedElement, PreservedNode, SourceName,
};
use scriptcraft_model::{
    ElementTypeKey, MacroSettings, MacroSlot, MACRO_SLOT_COUNT, MAX_MACRO_NAME_BYTES,
    MAX_MACRO_TEXT_BYTES,
};
use std::sync::OnceLock;

const CONTAINER: &str = "Macros";
const ENTRY: &str = "Macro";

fn packaged_container() -> Result<&'static RawElement, FdxError> {
    static PACKAGED: OnceLock<Result<RawElement, FdxError>> = OnceLock::new();
    PACKAGED
        .get_or_init(|| {
            let nodes = parse_document(crate::builtin_templates::screenplay_bytes())?;
            let mut roots = nodes.iter().filter_map(|node| match node {
                RawNode::Element(element) => Some(element),
                _ => None,
            });
            let (Some(root), None) = (roots.next(), roots.next()) else {
                return Err(FdxError::InvalidRoot);
            };
            first_container(root, root.name.namespace_uri.as_deref())
                .cloned()
                .ok_or(FdxError::InvalidValue)
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn first_container<'a>(root: &'a RawElement, namespace: Option<&str>) -> Option<&'a RawElement> {
    root.children.iter().find_map(|node| match node {
        RawNode::Element(element) if is_fdx_element(element, CONTAINER, namespace) => Some(element),
        _ => None,
    })
}

fn project_slot(entry: &RawElement) -> MacroSlot {
    let text_attribute = |name: &str, max_bytes: usize| {
        attribute(entry, name)
            .filter(|value| MacroSlot::valid_text(value, max_bytes))
            .unwrap_or("")
            .to_string()
    };
    let key_attribute = |name: &str| {
        attribute(entry, name)
            .filter(|value| *value != "None")
            .and_then(|value| ElementTypeKey::new(value).ok())
    };
    MacroSlot::new(
        text_attribute("Name", MAX_MACRO_NAME_BYTES),
        text_attribute("Text", MAX_MACRO_TEXT_BYTES),
        key_attribute("Element"),
        key_attribute("Transition"),
    )
    .unwrap_or_default()
}

pub(crate) fn project_slots(
    container: &RawElement,
    namespace: Option<&str>,
) -> Result<MacroSettings, FdxError> {
    let mut entries = container.children.iter().filter_map(|node| match node {
        RawNode::Element(element) if is_fdx_element(element, ENTRY, namespace) => Some(element),
        _ => None,
    });
    MacroSettings::new(std::array::from_fn(|_| {
        entries.next().map(project_slot).unwrap_or_default()
    }))
    .map_err(map_model_error)
}

pub(crate) fn packaged_macros() -> Result<MacroSettings, FdxError> {
    let container = packaged_container()?;
    project_slots(container, container.name.namespace_uri.as_deref())
}

pub(crate) fn import_macros(
    root: &RawElement,
    root_namespace: Option<&str>,
) -> Result<MacroSettings, FdxError> {
    match first_container(root, root_namespace) {
        Some(container) => project_slots(container, root_namespace),
        None => packaged_macros(),
    }
}

fn is_retained_root(element: &PreservedElement) -> bool {
    element.name.local_name == FDX_ROOT
        && unique_attribute(element, "DocumentType") == Some("Script")
}

fn retained_root(preservation: &PreservationState) -> Result<&PreservedElement, FdxError> {
    let mut roots = preservation
        .sections
        .iter()
        .flat_map(|section| section.children.iter())
        .filter_map(|node| match node {
            PreservedNode::Element(element) if is_retained_root(element) => Some(element),
            _ => None,
        });
    match (roots.next(), roots.next()) {
        (Some(root), None) => Ok(root),
        _ => Err(FdxError::InvalidRoot),
    }
}

fn retained_root_mut(
    preservation: &mut PreservationState,
) -> Result<&mut PreservedElement, FdxError> {
    let mut positions =
        preservation
            .sections
            .iter()
            .enumerate()
            .flat_map(|(section_index, section)| {
                section
                    .children
                    .iter()
                    .enumerate()
                    .filter_map(move |(node_index, node)| match node {
                        PreservedNode::Element(element) if is_retained_root(element) => {
                            Some((section_index, node_index))
                        }
                        _ => None,
                    })
            });
    let (Some((section_index, node_index)), None) = (positions.next(), positions.next()) else {
        return Err(FdxError::InvalidRoot);
    };
    match preservation
        .sections
        .get_mut(section_index)
        .and_then(|section| section.children.get_mut(node_index))
    {
        Some(PreservedNode::Element(element)) => Ok(element),
        _ => Err(FdxError::InvalidRoot),
    }
}

pub(crate) fn project_retained_macros(
    preservation: &PreservationState,
) -> Result<MacroSettings, FdxError> {
    let root = retained_root(preservation)?;
    let namespace = root.name.namespace_uri.as_deref();
    let container = root.children.iter().find_map(|node| match node {
        PreservedNode::Element(element)
            if is_preserved_fdx_element(element, CONTAINER, namespace) =>
        {
            Some(element)
        }
        _ => None,
    });
    match container {
        Some(container) => project_slots(&raw_element(container), namespace),
        None => packaged_macros(),
    }
}

fn lineage_clone(parent: &SourceName, source: &RawElement) -> PreservedElement {
    let attributes = source
        .attributes
        .iter()
        .map(|attribute| (attribute.name.local_name.clone(), attribute.value.clone()))
        .collect();
    let mut element = new_lineage_element(parent, &source.name.local_name, attributes);
    let children = source
        .children
        .iter()
        .filter_map(|node| match node {
            RawNode::Element(child) => {
                Some(PreservedNode::Element(lineage_clone(&element.name, child)))
            }
            RawNode::Text(text) => Some(PreservedNode::Text(text.as_str().into())),
            _ => None,
        })
        .collect::<Vec<_>>();
    element.children = children.into();
    element
}

fn write_slot(
    entry: &mut PreservedElement,
    old: Option<&MacroSlot>,
    new: &MacroSlot,
) -> Result<(), FdxError> {
    let key = |key: Option<&ElementTypeKey>| key.map_or("None", ElementTypeKey::as_str).to_string();
    let fields = |slot: &MacroSlot| {
        [
            ("Element", key(slot.element())),
            ("Name", slot.name().to_string()),
            ("Text", slot.text().to_string()),
            ("Transition", key(slot.transition())),
        ]
    };
    let old_fields = old.map(fields);
    for (index, (name, value)) in fields(new).into_iter().enumerate() {
        if old_fields
            .as_ref()
            .is_some_and(|old_fields| old_fields[index].1 == value)
        {
            continue;
        }
        set_unique_attribute(entry, name, value, FdxError::UnsupportedConstruct)?;
    }
    Ok(())
}

fn materialized(
    parent: &SourceName,
    settings: &MacroSettings,
) -> Result<PreservedElement, FdxError> {
    let mut container = lineage_clone(parent, packaged_container()?);
    let namespace = container.name.namespace_uri.clone();
    let entries = container.children.iter_mut().filter_map(|node| match node {
        PreservedNode::Element(element)
            if is_preserved_fdx_element(element, ENTRY, namespace.as_deref()) =>
        {
            Some(element)
        }
        _ => None,
    });
    for (entry, slot) in entries.zip(settings.slots()) {
        write_slot(entry, None, slot)?;
    }
    Ok(container)
}

pub fn reconcile_macros(
    preservation: &mut PreservationState,
    source_values: &MacroSettings,
    updated_values: &MacroSettings,
) -> Result<(), FdxError> {
    if project_retained_macros(preservation)? != *source_values {
        return Err(FdxError::InvalidValue);
    }
    if source_values == updated_values {
        return Ok(());
    }
    let mut staged = preservation.clone();
    let root = retained_root_mut(&mut staged)?;
    let namespace = root.name.namespace_uri.clone();
    let container_index = root.children.iter().position(|node| {
        matches!(node, PreservedNode::Element(element)
            if is_preserved_fdx_element(element, CONTAINER, namespace.as_deref()))
    });
    match container_index {
        None => {
            let container = materialized(&root.name, updated_values)?;
            root.children.push(PreservedNode::Element(container));
        }
        Some(index) => {
            let Some(PreservedNode::Element(container)) = root.children.get_mut(index) else {
                return Err(FdxError::InvalidValue);
            };
            let container_name = container.name.clone();
            let mut existing = 0;
            for node in container.children.iter_mut() {
                let PreservedNode::Element(entry) = node else {
                    continue;
                };
                if existing < MACRO_SLOT_COUNT
                    && is_preserved_fdx_element(entry, ENTRY, namespace.as_deref())
                {
                    write_slot(
                        entry,
                        Some(&source_values.slots()[existing]),
                        &updated_values.slots()[existing],
                    )?;
                    existing += 1;
                }
            }
            let needed = updated_values
                .slots()
                .iter()
                .rposition(|slot| *slot != MacroSlot::default())
                .map_or(0, |index| index + 1);
            let packaged = packaged_container()?;
            let packaged_namespace = packaged.name.namespace_uri.as_deref();
            let mut packaged_entries = packaged
                .children
                .iter()
                .filter_map(|node| match node {
                    RawNode::Element(element)
                        if is_fdx_element(element, ENTRY, packaged_namespace) =>
                    {
                        Some(element)
                    }
                    _ => None,
                })
                .skip(existing);
            for index in existing..needed {
                let packaged_entry = packaged_entries.next().ok_or(FdxError::InvalidValue)?;
                let mut entry = lineage_clone(&container_name, packaged_entry);
                write_slot(&mut entry, None, &updated_values.slots()[index])?;
                container.children.push(PreservedNode::Element(entry));
            }
        }
    }
    staged.rebuild_indexes();
    staged.validate().map_err(map_preservation_error)?;
    if project_retained_macros(&staged)? != *updated_values {
        return Err(FdxError::InvalidValue);
    }
    *preservation = staged;
    Ok(())
}

pub(crate) fn generated_macros(settings: &MacroSettings) -> Result<PreservedNode, FdxError> {
    materialized(
        &crate::tree::plain_source_name(crate::constants::FDX_ROOT),
        settings,
    )
    .map(PreservedNode::Element)
}

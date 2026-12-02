//! Low-level conversions between raw FDX XML and retained model nodes.

use crate::diagnostics::FdxError;
use crate::reader::{attribute, RawAttribute, RawElement, RawNode};
use scriptcraft_model::preservation::SharedVec;
use scriptcraft_model::preservation::{
    DependencyConfidence, PreservedAttribute, PreservedElement, PreservedNode, SourceName,
    SourceOwnership,
};

pub(crate) fn new_lineage_element(
    parent: &SourceName,
    local_name: &str,
    attributes: Vec<(String, String)>,
) -> PreservedElement {
    let prefix = parent
        .qualified_name
        .as_deref()
        .and_then(|qualified| qualified.rsplit_once(':').map(|(prefix, _)| prefix));
    let qualified_name = prefix.map_or_else(
        || local_name.to_owned(),
        |prefix| format!("{prefix}:{local_name}"),
    );
    PreservedElement {
        name: SourceName {
            namespace_uri: parent.namespace_uri.clone(),
            local_name: local_name.to_owned(),
            qualified_name: Some(qualified_name),
        },
        attributes: attributes
            .into_iter()
            .map(|(name, value)| PreservedAttribute {
                name: plain_source_name(&name),
                value,
            })
            .collect(),
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: SourceOwnership::Opaque,
        dependency_confidence: DependencyConfidence::Unknown,
        anchor: None,
        children: SharedVec::default(),
    }
}

pub(crate) fn plain_source_name(local_name: &str) -> SourceName {
    SourceName {
        namespace_uri: None,
        local_name: local_name.to_owned(),
        qualified_name: Some(local_name.to_owned()),
    }
}

pub(crate) fn preserved_element_owned(
    name: &str,
    attributes: Vec<(String, String)>,
) -> PreservedElement {
    let mut element = preserved_element(name, Vec::new());
    element.attributes = attributes
        .into_iter()
        .map(|(name, value)| PreservedAttribute {
            name: SourceName {
                namespace_uri: None,
                local_name: name.clone(),
                qualified_name: Some(name),
            },
            value,
        })
        .collect();
    element
}

pub(crate) fn preserved_element(name: &str, attributes: Vec<(&str, &str)>) -> PreservedElement {
    PreservedElement {
        name: SourceName {
            namespace_uri: None,
            local_name: name.to_owned(),
            qualified_name: Some(name.to_owned()),
        },
        attributes: attributes
            .into_iter()
            .map(|(name, value)| PreservedAttribute {
                name: SourceName {
                    namespace_uri: None,
                    local_name: name.to_owned(),
                    qualified_name: Some(name.to_owned()),
                },
                value: value.to_owned(),
            })
            .collect(),
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: SourceOwnership::Opaque,
        dependency_confidence: DependencyConfidence::Unknown,
        anchor: None,
        children: SharedVec::default(),
    }
}
pub(crate) fn preserve_misc_node(node: RawNode) -> Result<PreservedNode, FdxError> {
    match node {
        RawNode::Element(element) => preserve_opaque_element(element),
        RawNode::Text(text) => Ok(PreservedNode::Text(text.into())),
        RawNode::CData(text) => Ok(PreservedNode::CData(text.into())),
        RawNode::Comment(text) => Ok(PreservedNode::Comment(text.into())),
        RawNode::ProcessingInstruction { target, data } => {
            Ok(PreservedNode::ProcessingInstruction {
                target: target.into(),
                data: data.into(),
            })
        }
    }
}

pub(crate) fn preserve_opaque_element(element: RawElement) -> Result<PreservedNode, FdxError> {
    let source_type = attribute(&element, "Type").map(str::to_owned);
    let children = element
        .children
        .into_iter()
        .map(preserve_misc_node)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PreservedNode::Element(PreservedElement {
        name: element.name,
        attributes: element
            .attributes
            .into_iter()
            .map(|attribute| PreservedAttribute {
                name: attribute.name,
                value: attribute.value,
            })
            .collect(),
        namespace_bindings: element.namespace_bindings,
        source_type,
        ownership: SourceOwnership::Opaque,
        dependency_confidence: DependencyConfidence::Unknown,
        anchor: None,
        children: children.into(),
    }))
}

pub(crate) fn is_fdx_element(element: &RawElement, name: &str, root_ns: Option<&str>) -> bool {
    element.name.local_name == name && element.name.namespace_uri.as_deref() == root_ns
}

pub(crate) fn is_preserved_fdx_element(
    element: &PreservedElement,
    name: &str,
    root_ns: Option<&str>,
) -> bool {
    element.name.local_name == name && element.name.namespace_uri.as_deref() == root_ns
}

pub(crate) fn unique_attribute<'a>(element: &'a PreservedElement, name: &str) -> Option<&'a str> {
    let mut values = element.attributes.iter().filter(|attribute| {
        attribute.name.namespace_uri.is_none() && attribute.name.local_name == name
    });
    let value = values.next()?.value.as_str();
    values.next().is_none().then_some(value)
}

pub(crate) fn unique_id(element: &PreservedElement) -> Option<&str> {
    let mut values = element.attributes.iter().filter(|attribute| {
        attribute.name.namespace_uri.is_none()
            && attribute.name.local_name.eq_ignore_ascii_case("id")
    });
    let value = values.next()?.value.as_str();
    values.next().is_none().then_some(value)
}

pub(crate) fn attribute_values<'a>(element: &'a PreservedElement, name: &str) -> Vec<&'a str> {
    element
        .attributes
        .iter()
        .filter(|attribute| {
            attribute.name.namespace_uri.is_none() && attribute.name.local_name == name
        })
        .map(|attribute| attribute.value.as_str())
        .collect()
}

pub(crate) fn set_unique_attribute(
    element: &mut PreservedElement,
    name: &str,
    value: String,
    ambiguous: FdxError,
) -> Result<(), FdxError> {
    let mut indexes = element
        .attributes
        .iter()
        .enumerate()
        .filter(|(_, attribute)| {
            attribute.name.namespace_uri.is_none() && attribute.name.local_name == name
        })
        .map(|(index, _)| index);
    let (first, second) = (indexes.next(), indexes.next());
    match (first, second) {
        (None, _) => element.attributes.push(PreservedAttribute {
            name: plain_source_name(name),
            value,
        }),
        (Some(index), None) => element.attributes[index].value = value,
        (Some(_), Some(_)) => return Err(ambiguous),
    }
    Ok(())
}

pub(crate) fn remove_unique_attribute(
    element: &mut PreservedElement,
    name: &str,
    ambiguous: FdxError,
) -> Result<(), FdxError> {
    let mut indexes = element
        .attributes
        .iter()
        .enumerate()
        .filter(|(_, attribute)| {
            attribute.name.namespace_uri.is_none() && attribute.name.local_name == name
        })
        .map(|(index, _)| index);
    let (first, second) = (indexes.next(), indexes.next());
    match (first, second) {
        (None, _) => {}
        (Some(index), None) => {
            element.attributes.remove(index);
        }
        (Some(_), Some(_)) => return Err(ambiguous),
    }
    Ok(())
}

pub(crate) fn reconcile_setting<T: PartialEq>(
    element: &mut PreservedElement,
    name: &str,
    old: Option<T>,
    new: Option<T>,
    format: impl FnOnce(T) -> String,
    ambiguous: FdxError,
) -> Result<(), FdxError> {
    if old == new {
        return Ok(());
    }
    match new {
        Some(value) => set_unique_attribute(element, name, format(value), ambiguous),
        None => remove_unique_attribute(element, name, ambiguous),
    }
}

pub(crate) fn raw_element(element: &PreservedElement) -> RawElement {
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

pub(crate) fn raw_node(node: &PreservedNode) -> RawNode {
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

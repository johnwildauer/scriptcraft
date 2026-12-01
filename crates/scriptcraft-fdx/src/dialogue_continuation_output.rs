//! Bounded projection of the five editable dialogue-continuation attributes.

use crate::diagnostics::{map_preservation_error, FdxError};
use crate::tree::new_lineage_element;
use scriptcraft_model::preservation::{PreservationState, PreservedElement, PreservedNode};
use scriptcraft_model::{DialogueContinuationSettings, DialogueContinuationSourceSupport};

const DIALOGUE_CONTAINER: &str = "MoresAndContinueds";
const DIALOGUE_SETTINGS: &str = "DialogueBreaks";

pub(crate) fn generated_dialogue_continuation(
    settings: &DialogueContinuationSettings,
) -> PreservedNode {
    let mut container = new_lineage_element(
        &crate::tree::plain_source_name(crate::constants::FDX_ROOT),
        DIALOGUE_CONTAINER,
        Vec::new(),
    );
    let mut attributes = vec![
        (
            "AutomaticCharacterContinueds".to_owned(),
            yes_no(settings.automatic_character_continueds()),
        ),
        ("BottomOfPage".to_owned(), yes_no(settings.bottom_of_page())),
        ("TopOfNext".to_owned(), yes_no(settings.top_of_next())),
        (
            "DialogueBottom".to_owned(),
            settings.dialogue_bottom().to_owned(),
        ),
        ("DialogueTop".to_owned(), settings.dialogue_top().to_owned()),
    ];
    let mut dialogue = new_lineage_element(&container.name, DIALOGUE_SETTINGS, Vec::new());
    dialogue.attributes = attributes
        .drain(..)
        .map(
            |(name, value)| scriptcraft_model::preservation::PreservedAttribute {
                name: crate::tree::plain_source_name(&name),
                value,
            },
        )
        .collect();
    container.children.push(PreservedNode::Element(dialogue));

    let typography = settings.marker_typography();
    let mut font_attributes = Vec::new();
    if let Some(value) = typography.font_family() {
        font_attributes.push(("Font".to_owned(), value.to_owned()));
    }
    if let Some(value) = typography.size() {
        font_attributes.push(("Size".to_owned(), value.to_string()));
    }
    if let Some(value) = typography.style() {
        font_attributes.push(("Style".to_owned(), value.to_owned()));
    }
    if let Some(value) = typography.adornment_style() {
        font_attributes.push(("AdornmentStyle".to_owned(), value.to_string()));
    }
    let mut font = new_lineage_element(&container.name, "FontSpec", Vec::new());
    font.attributes = font_attributes
        .into_iter()
        .map(
            |(name, value)| scriptcraft_model::preservation::PreservedAttribute {
                name: crate::tree::plain_source_name(&name),
                value,
            },
        )
        .collect();
    container.children.push(PreservedNode::Element(font));
    PreservedNode::Element(container)
}

fn yes_no(value: bool) -> String {
    if value { "Yes" } else { "No" }.to_owned()
}

/// Reconciles only the five owned attributes in the winning direct-root
/// DialogueBreaks element. `source_values` is the effective value captured from
/// the untouched source and `updated_values` is the semantic candidate. The
/// retained tree is staged and published only after all preservation bounds
/// validate; marker FontSpec and all other source data remain untouched.
pub fn reconcile_dialogue_continuation(
    preservation: &mut PreservationState,
    source_values: &DialogueContinuationSettings,
    updated_values: &DialogueContinuationSettings,
) -> Result<(), FdxError> {
    if source_values == updated_values {
        return Ok(());
    }
    if source_values.source_support() != DialogueContinuationSourceSupport::Supported
        || updated_values.source_support() != source_values.source_support()
        || source_values.marker_typography() != updated_values.marker_typography()
    {
        return Err(FdxError::UnsupportedConstruct);
    }

    let mut staged = preservation.clone();
    with_direct_root_mut(&mut staged, |root| {
        let root_namespace = root.name.namespace_uri.as_deref();
        let container_index = root
            .children
            .iter()
            .position(|node| is_element(node, DIALOGUE_CONTAINER, root_namespace));
        let container = match container_index {
            Some(index) => match root.children.get_mut(index) {
                Some(PreservedNode::Element(container)) => container,
                _ => return Err(FdxError::InvalidValue),
            },
            None => {
                root.children
                    .push(PreservedNode::Element(new_lineage_element(
                        &root.name,
                        DIALOGUE_CONTAINER,
                        Vec::new(),
                    )));
                match root.children.last_mut() {
                    Some(PreservedNode::Element(container)) => container,
                    _ => return Err(FdxError::InvalidValue),
                }
            }
        };

        let dialogue_index = container
            .children
            .iter()
            .position(|node| is_element(node, DIALOGUE_SETTINGS, root_namespace));
        let dialogue = match dialogue_index {
            Some(index) => match container.children.get_mut(index) {
                Some(PreservedNode::Element(dialogue)) => dialogue,
                _ => return Err(FdxError::InvalidValue),
            },
            None => {
                container
                    .children
                    .push(PreservedNode::Element(new_lineage_element(
                        &container.name,
                        DIALOGUE_SETTINGS,
                        Vec::new(),
                    )));
                match container.children.last_mut() {
                    Some(PreservedNode::Element(dialogue)) => dialogue,
                    _ => return Err(FdxError::InvalidValue),
                }
            }
        };

        let values = [
            (
                "AutomaticCharacterContinueds",
                if updated_values.automatic_character_continueds() {
                    "Yes"
                } else {
                    "No"
                },
            ),
            (
                "BottomOfPage",
                if updated_values.bottom_of_page() {
                    "Yes"
                } else {
                    "No"
                },
            ),
            (
                "TopOfNext",
                if updated_values.top_of_next() {
                    "Yes"
                } else {
                    "No"
                },
            ),
            ("DialogueBottom", updated_values.dialogue_bottom()),
            ("DialogueTop", updated_values.dialogue_top()),
        ];
        for (name, value) in values {
            set_owned_attribute(dialogue, name, value)?;
        }
        Ok(())
    })?;

    staged.rebuild_indexes();
    staged.validate().map_err(map_preservation_error)?;
    *preservation = staged;
    Ok(())
}

fn with_direct_root_mut(
    preservation: &mut PreservationState,
    operation: impl FnOnce(&mut PreservedElement) -> Result<(), FdxError>,
) -> Result<(), FdxError> {
    let mut root_location = None;
    for (section_index, section) in preservation.sections.iter().enumerate() {
        for (node_index, node) in section.children.iter().enumerate() {
            let PreservedNode::Element(element) = node else {
                continue;
            };
            if element.name.local_name != crate::constants::FDX_ROOT {
                continue;
            }
            if root_location.is_some() {
                return Err(FdxError::InvalidValue);
            }
            root_location = Some((section_index, node_index));
        }
    }
    let (section_index, node_index) = root_location.ok_or(FdxError::InvalidValue)?;
    let root = match preservation
        .sections
        .get_mut(section_index)
        .and_then(|section| section.children.get_mut(node_index))
    {
        Some(PreservedNode::Element(root)) => root,
        _ => return Err(FdxError::InvalidValue),
    };
    operation(root)
}

fn is_element(node: &PreservedNode, local_name: &str, namespace: Option<&str>) -> bool {
    matches!(node, PreservedNode::Element(element)
        if element.name.local_name == local_name
            && element.name.namespace_uri.as_deref() == namespace)
}

fn set_owned_attribute(
    element: &mut PreservedElement,
    local_name: &str,
    value: &str,
) -> Result<(), FdxError> {
    let mut found = None;
    for (index, attribute) in element.attributes.iter().enumerate() {
        if attribute.name.namespace_uri.is_none() && attribute.name.local_name == local_name {
            if found.replace(index).is_some() {
                return Err(FdxError::UnsupportedConstruct);
            }
        }
    }
    match found {
        Some(index) => element.attributes[index].value = value.to_owned(),
        None => {
            if element.attributes.len()
                >= scriptcraft_model::preservation::MAX_ATTRIBUTES_PER_ELEMENT
            {
                return Err(FdxError::ResourceLimit);
            }
            element
                .attributes
                .push(scriptcraft_model::preservation::PreservedAttribute {
                    name: crate::tree::plain_source_name(local_name),
                    value: value.to_owned(),
                });
        }
    }
    Ok(())
}

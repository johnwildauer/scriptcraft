//! Narrow direct-root FDX persistence for document ignored words.

use crate::diagnostics::{map_preservation_error, FdxError};
use crate::reader::{RawAttribute, RawElement, RawNode};
use scriptcraft_model::preservation::{
    PreservationState, PreservedAttribute, PreservedElement, PreservedNode, SourceName,
};
use scriptcraft_model::{
    IgnoredWords, IgnoredWordsAvailability, Project, MAX_IGNORED_WORD_BYTES,
    MAX_IGNORED_WORD_IDENTITIES, MAX_IGNORED_WORD_TOTAL_BYTES,
};

const ROOT_NAME: &str = "FinalDraft";
const BLOCK_NAME: &str = "SpellCheckIgnoreLists";
const WORDS_NAME: &str = "IgnoredWords";
const WORD_NAME: &str = "Word";

/// Imports only the unique direct-root ignored-word authority.
pub(crate) fn import_ignored_words(
    root: &RawElement,
    root_namespace: Option<&str>,
) -> IgnoredWords {
    let blocks = root
        .children
        .iter()
        .filter_map(|node| match node {
            RawNode::Element(element) if is_element(element, BLOCK_NAME, root_namespace) => {
                Some(element)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if blocks.len() > 1 {
        return IgnoredWords::unavailable();
    }
    let Some(block) = blocks.first() else {
        return IgnoredWords::default();
    };
    let lists = block
        .children
        .iter()
        .filter_map(|node| match node {
            RawNode::Element(element) if is_element(element, WORDS_NAME, root_namespace) => {
                Some(element)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if lists.len() > 1 {
        return IgnoredWords::unavailable();
    }
    let Some(list) = lists.first() else {
        return IgnoredWords::default();
    };

    let mut words = Vec::new();
    let mut authored_bytes = 0usize;
    let mut occurrences = 0usize;
    for child in &list.children {
        match child {
            RawNode::Element(element) if is_element(element, WORD_NAME, root_namespace) => {
                occurrences = match occurrences.checked_add(1) {
                    Some(value) if value <= crate::MAX_SOURCE_EVENTS => value,
                    _ => return IgnoredWords::unavailable(),
                };
                if !element.attributes.is_empty() || !element.namespace_bindings.is_empty() {
                    return IgnoredWords::unavailable();
                }
                let mut word = String::new();
                for part in &element.children {
                    match part {
                        RawNode::Text(text) | RawNode::CData(text) => word.push_str(text),
                        _ => return IgnoredWords::unavailable(),
                    }
                }
                if word.is_empty() || word.len() > MAX_IGNORED_WORD_BYTES {
                    return IgnoredWords::unavailable();
                }
                authored_bytes = match authored_bytes.checked_add(word.len()) {
                    Some(value) if value <= MAX_IGNORED_WORD_TOTAL_BYTES => value,
                    _ => return IgnoredWords::unavailable(),
                };
                words.push(word);
            }
            RawNode::Element(element)
                if element.name.namespace_uri.as_deref() == root_namespace =>
            {
                // An unfamiliar native child makes insertion/removal ambiguous.
                return IgnoredWords::unavailable();
            }
            RawNode::Text(text) | RawNode::CData(text) if is_xml_whitespace(text) => {}
            RawNode::Comment(_) | RawNode::ProcessingInstruction { .. } => {}
            // Foreign lookalikes and their complete subtrees remain retained source.
            RawNode::Element(_) => {}
            RawNode::Text(_) | RawNode::CData(_) => return IgnoredWords::unavailable(),
        }
    }
    IgnoredWords::available(words).unwrap_or_else(|_| IgnoredWords::unavailable())
}

/// Projects the direct-root authority from retained source, not from a semantic cache.
pub(crate) fn project_retained_ignored_words(
    preservation: &PreservationState,
) -> Result<IgnoredWords, FdxError> {
    let root = retained_root(preservation)?;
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
        children: root.children.iter().map(raw_node).collect(),
    };
    Ok(import_ignored_words(
        &raw_root,
        root.name.namespace_uri.as_deref(),
    ))
}

/// Reconciles a complete expected/updated projection on a detached preservation snapshot.
pub fn reconcile_ignored_words(
    preservation: &mut PreservationState,
    expected: &IgnoredWords,
    updated: &IgnoredWords,
) -> Result<(), FdxError> {
    preservation.validate().map_err(map_preservation_error)?;
    if project_retained_ignored_words(preservation)? != *expected {
        return Err(FdxError::InvalidValue);
    }
    if expected == updated {
        return Ok(());
    }
    if expected.availability() != IgnoredWordsAvailability::Available
        || updated.availability() != IgnoredWordsAvailability::Available
    {
        return Err(FdxError::InvalidValue);
    }
    IgnoredWords::available(updated.words().to_vec())
        .map_err(crate::diagnostics::map_model_error)?;

    let old_identities = expected.identities();
    let new_identities = updated.identities();
    let removed = old_identities
        .difference(&new_identities)
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let added = new_identities
        .difference(&old_identities)
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut desired = Vec::new();
    for word in expected.words() {
        let identity = scriptcraft_model::IgnoredWordIdentity::from_word(word)
            .map_err(crate::diagnostics::map_model_error)?;
        if new_identities.contains(&identity) {
            desired.push(word.clone());
        }
    }
    let mut emitted = std::collections::BTreeSet::new();
    for word in updated.words() {
        let one = IgnoredWords::available(vec![word.clone()])
            .map_err(crate::diagnostics::map_model_error)?;
        let Some(identity) = one.identities().into_iter().next() else {
            return Err(FdxError::InvalidValue);
        };
        if added.contains(&identity) && emitted.insert(identity) {
            desired.push(word.clone());
        }
    }
    if emitted != added || desired.as_slice() != updated.words() {
        return Err(FdxError::InvalidValue);
    }

    let mut staged = preservation.clone();
    reconcile_words_in_source(&mut staged, &removed, &added, updated)?;
    if project_retained_ignored_words(&staged)? != *updated {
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

/// New-document output materializes the root block only for explicit words.
pub(crate) fn generated_ignored_words(
    words: &IgnoredWords,
) -> Result<Option<PreservedNode>, FdxError> {
    if words.availability() != IgnoredWordsAvailability::Available {
        return Err(FdxError::InvalidValue);
    }
    if words.words().is_empty() {
        return Ok(None);
    }
    let root = SourceName {
        namespace_uri: None,
        local_name: ROOT_NAME.to_owned(),
        qualified_name: Some(ROOT_NAME.to_owned()),
    };
    let mut block = child_element(&root, BLOCK_NAME);
    block.children.push(PreservedNode::Element(child_element(
        &block.name,
        "IgnoredRanges",
    )));
    let mut list = child_element(&block.name, WORDS_NAME);
    for value in words.words() {
        let mut word = child_element(&list.name, WORD_NAME);
        word.children
            .push(PreservedNode::Text(value.clone().into()));
        list.children.push(PreservedNode::Element(word));
    }
    block.children.push(PreservedNode::Element(list));
    Ok(Some(PreservedNode::Element(block)))
}

/// Prevents a source-backed save from laundering an unsupported original authority.
pub(crate) fn guard_original_unsupported_ignored_words(
    original: &PreservationState,
    current: &PreservationState,
    candidate: &IgnoredWords,
) -> Result<(), FdxError> {
    let original_words = project_retained_ignored_words(original)?;
    if original_words.availability() != IgnoredWordsAvailability::Unavailable {
        return Ok(());
    }
    let current_words = project_retained_ignored_words(current)?;
    if current_words.availability() != IgnoredWordsAvailability::Unavailable
        || candidate.availability() != IgnoredWordsAvailability::Unavailable
        || managed_block_region(retained_root(original)?)
            != managed_block_region(retained_root(current)?)
    {
        return Err(FdxError::InvalidValue);
    }
    Ok(())
}

fn reconcile_words_in_source(
    preservation: &mut PreservationState,
    removed: &std::collections::BTreeSet<scriptcraft_model::IgnoredWordIdentity>,
    added: &std::collections::BTreeSet<scriptcraft_model::IgnoredWordIdentity>,
    updated: &IgnoredWords,
) -> Result<(), FdxError> {
    let root = retained_root_mut(preservation)?;
    let namespace = root.name.namespace_uri.clone();
    let block_index = root.children.iter().position(|node| matches!(node,
        PreservedNode::Element(element) if is_preserved_element(element, BLOCK_NAME, namespace.as_deref())));
    if block_index.is_none() {
        let mut block = child_element(&root.name, BLOCK_NAME);
        block.children.push(PreservedNode::Element(child_element(
            &block.name,
            "IgnoredRanges",
        )));
        let mut list = child_element(&block.name, WORDS_NAME);
        append_added_words(&mut list, added, updated)?;
        block.children.push(PreservedNode::Element(list));
        root.children.push(PreservedNode::Element(block));
        return Ok(());
    }
    let block_index = block_index.ok_or(FdxError::InvalidValue)?;
    let PreservedNode::Element(block) = &mut root.children[block_index] else {
        return Err(FdxError::InvalidValue);
    };
    let list_index = block.children.iter().position(|node| matches!(node,
        PreservedNode::Element(element) if is_preserved_element(element, WORDS_NAME, namespace.as_deref())));
    let Some(list_index) = list_index else {
        let mut list = child_element(&block.name, WORDS_NAME);
        append_added_words(&mut list, added, updated)?;
        block.children.push(PreservedNode::Element(list));
        return Ok(());
    };
    let PreservedNode::Element(list) = &mut block.children[list_index] else {
        return Err(FdxError::InvalidValue);
    };
    let mut retained = Vec::with_capacity(list.children.len());
    for node in list.children.iter() {
        let remove = match node {
            PreservedNode::Element(element)
                if is_preserved_element(element, WORD_NAME, namespace.as_deref()) =>
            {
                let value = preserved_word_value(element).ok_or(FdxError::InvalidValue)?;
                let identity = scriptcraft_model::IgnoredWordIdentity::from_word(&value)
                    .map_err(crate::diagnostics::map_model_error)?;
                removed.contains(&identity)
            }
            _ => false,
        };
        if !remove {
            retained.push(node.clone());
        }
    }
    retained.extend(build_added_words(&list.name, added, updated)?);
    list.children = retained.into();
    Ok(())
}

fn append_added_words(
    list: &mut PreservedElement,
    added: &std::collections::BTreeSet<scriptcraft_model::IgnoredWordIdentity>,
    updated: &IgnoredWords,
) -> Result<(), FdxError> {
    let mut children = list.children.to_vec();
    children.extend(build_added_words(&list.name, added, updated)?);
    list.children = children.into();
    Ok(())
}

fn build_added_words(
    parent: &SourceName,
    added: &std::collections::BTreeSet<scriptcraft_model::IgnoredWordIdentity>,
    updated: &IgnoredWords,
) -> Result<Vec<PreservedNode>, FdxError> {
    let mut result = Vec::new();
    for value in updated.words() {
        let identity = scriptcraft_model::IgnoredWordIdentity::from_word(value)
            .map_err(crate::diagnostics::map_model_error)?;
        if added.contains(&identity) {
            let mut word = child_element(parent, WORD_NAME);
            word.children
                .push(PreservedNode::Text(value.clone().into()));
            result.push(PreservedNode::Element(word));
        }
    }
    Ok(result)
}

fn retained_root(preservation: &PreservationState) -> Result<&PreservedElement, FdxError> {
    let roots = preservation
        .sections
        .iter()
        .flat_map(|section| section.children.iter())
        .filter_map(|node| match node {
            PreservedNode::Element(element)
                if element.name.local_name == ROOT_NAME
                    && unqualified_attribute(element, "DocumentType") == Some("Script") =>
            {
                Some(element)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if roots.len() != 1 {
        return Err(FdxError::InvalidRoot);
    }
    Ok(roots[0])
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
                .filter_map(move |(node_index, node)| match node {
                    PreservedNode::Element(element)
                        if element.name.local_name == ROOT_NAME
                            && unqualified_attribute(element, "DocumentType") == Some("Script") =>
                    {
                        Some((section_index, node_index))
                    }
                    _ => None,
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
        Some(PreservedNode::Element(element)) => Ok(element),
        _ => Err(FdxError::InvalidRoot),
    }
}

fn raw_node(node: &PreservedNode) -> RawNode {
    match node {
        PreservedNode::Element(element) => RawNode::Element(RawElement {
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
        }),
        PreservedNode::Text(text) => RawNode::Text(text.as_str().to_owned()),
        PreservedNode::CData(text) => RawNode::CData(text.as_str().to_owned()),
        PreservedNode::Comment(text) => RawNode::Comment(text.as_str().to_owned()),
        PreservedNode::ProcessingInstruction { target, data } => RawNode::ProcessingInstruction {
            target: target.as_str().to_owned(),
            data: data.as_str().to_owned(),
        },
    }
}

fn preserved_word_value(element: &PreservedElement) -> Option<String> {
    if !element.attributes.is_empty() || !element.namespace_bindings.is_empty() {
        return None;
    }
    let mut value = String::new();
    for node in &element.children {
        match node {
            PreservedNode::Text(text) | PreservedNode::CData(text) => value.push_str(text),
            _ => return None,
        }
    }
    Some(value)
}

fn managed_block_region(root: &PreservedElement) -> Vec<PreservedNode> {
    root.children.iter().filter(|node| matches!(node,
        PreservedNode::Element(element) if is_preserved_element(element, BLOCK_NAME, root.name.namespace_uri.as_deref())))
        .cloned().collect()
}

fn child_element(parent: &SourceName, local: &str) -> PreservedElement {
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
        attributes: Vec::<PreservedAttribute>::new(),
        namespace_bindings: Vec::new(),
        source_type: None,
        ownership: scriptcraft_model::preservation::SourceOwnership::Opaque,
        dependency_confidence: scriptcraft_model::preservation::DependencyConfidence::Unknown,
        anchor: None,
        children: Vec::new().into(),
    }
}

fn is_element(element: &RawElement, name: &str, namespace: Option<&str>) -> bool {
    element.name.local_name == name && element.name.namespace_uri.as_deref() == namespace
}

fn is_preserved_element(element: &PreservedElement, name: &str, namespace: Option<&str>) -> bool {
    element.name.local_name == name && element.name.namespace_uri.as_deref() == namespace
}

fn is_xml_whitespace(value: &str) -> bool {
    value
        .chars()
        .all(|character| matches!(character, ' ' | '\t' | '\n' | '\r'))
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

/// Accounts explicit words for source-backed and generated output budgets.
pub(crate) fn account_ignored_words_output(
    project: &Project,
    events: &mut usize,
    text_bytes: &mut usize,
    payload_bytes: &mut usize,
) -> Result<(), FdxError> {
    let words = project.ignored_words();
    if words.availability() != IgnoredWordsAvailability::Available {
        return if project.preservation.is_some() && words.words().is_empty() {
            Ok(())
        } else {
            Err(FdxError::InvalidValue)
        };
    }
    let mut total = 0usize;
    for value in words.words() {
        if value.is_empty() || value.len() > MAX_IGNORED_WORD_BYTES {
            return Err(FdxError::ResourceLimit);
        }
        total = total
            .checked_add(value.len())
            .filter(|bytes| *bytes <= MAX_IGNORED_WORD_TOTAL_BYTES)
            .ok_or(FdxError::ResourceLimit)?;
        *text_bytes = text_bytes
            .checked_add(value.len())
            .ok_or(FdxError::ResourceLimit)?;
        let escaped = value.chars().try_fold(0usize, |sum, character| {
            let width = match character {
                '&' => 5,
                '<' | '>' => 4,
                _ => character.len_utf8(),
            };
            sum.checked_add(width).ok_or(FdxError::ResourceLimit)
        })?;
        *payload_bytes = payload_bytes
            .checked_add(escaped)
            .ok_or(FdxError::ResourceLimit)?;
        *events = events.checked_add(2).ok_or(FdxError::ResourceLimit)?;
    }
    if !words.words().is_empty() {
        *events = events.checked_add(6).ok_or(FdxError::ResourceLimit)?;
        let word_markup = 13usize
            .checked_mul(words.words().len())
            .ok_or(FdxError::ResourceLimit)?;
        *payload_bytes = payload_bytes
            .checked_add(
                BLOCK_NAME.len() + WORDS_NAME.len() + "IgnoredRanges".len() + word_markup + 64,
            )
            .ok_or(FdxError::ResourceLimit)?;
    }
    let identities = words.identities();
    if identities.len() > MAX_IGNORED_WORD_IDENTITIES {
        return Err(FdxError::ResourceLimit);
    }
    Ok(())
}

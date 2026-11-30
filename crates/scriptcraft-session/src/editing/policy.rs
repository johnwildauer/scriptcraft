//! Enter/Tab Behavior decisions and generated-parenthetical policy.

use super::selection::SelectionOrdering;
use super::{EditError, EditPolicy, Position, Selection};
use scriptcraft_model::{BehaviorTargetResolution, ElementTypeKey, ParagraphBehaviorKey, Project};
use std::collections::BTreeSet;

/// Read-only outcome for a paragraph-key projection. A `Target` is the exact
/// open key resolved by editing policy, not a promise that later safety checks will
/// allow the candidate to publish. `NoOp` describes a consumed key with no
/// semantic target; `Unavailable` describes a key that cannot resolve for the
/// current selection (or whose editing resolver rejects the request).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParagraphKeyTarget {
    Target(ElementTypeKey),
    InsertAfter(ElementTypeKey),
    NoOp,
    Unavailable,
}

/// Actual Enter and Tab target decisions for the session's current selection
/// and editing policy. This value is a nonmutating hint, not a preview edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParagraphKeyTargets {
    pub enter: ParagraphKeyTarget,
    pub tab: ParagraphKeyTarget,
}

fn strict_boundary_rejects(
    policy: &EditPolicy,
    capabilities: scriptcraft_model::SemanticCapabilities,
    text_len: usize,
    offset: usize,
) -> bool {
    policy.strict_transition_boundaries
        && (capabilities.scene_boundary || capabilities.character_cue || capabilities.transition)
        && offset != text_len
}

struct EnterDecisionText<'a> {
    text: &'a str,
    delete_suffix: bool,
}

fn enter_decision_text(text: &str, offset: usize) -> EnterDecisionText<'_> {
    let Some(suffix) = text.get(offset..) else {
        return EnterDecisionText {
            text,
            delete_suffix: false,
        };
    };
    if !suffix.is_empty() && suffix.as_bytes().iter().all(|byte| *byte == b' ') {
        EnterDecisionText {
            text: &text[..offset],
            delete_suffix: true,
        }
    } else {
        EnterDecisionText {
            text,
            delete_suffix: false,
        }
    }
}

fn resolved_target(
    project: &Project,
    source: &ElementTypeKey,
    behavior: ParagraphBehaviorKey,
) -> Option<ElementTypeKey> {
    match project.resolve_paragraph_behavior_target(source, behavior)? {
        BehaviorTargetResolution::Resolved(target) => Some(target),
        BehaviorTargetResolution::Absent | BehaviorTargetResolution::Unresolved(_) => None,
    }
}

#[derive(Debug, Clone)]
pub(super) struct EnterDecision {
    pub(super) target: ParagraphKeyTarget,
    pub(super) action: EnterAction,
}

#[derive(Debug, Clone)]
pub(super) enum EnterAction {
    NoOp,
    InsertParentheticalBefore {
        element: usize,
        automatic: bool,
    },
    ClearGeneratedAndSplit {
        position: Position,
        element_type: ElementTypeKey,
    },
    RepairAndInsert {
        element: usize,
        element_type: ElementTypeKey,
        delete_suffix: bool,
    },
    Split {
        position: Position,
        element_type: ElementTypeKey,
        delete_suffix: bool,
    },
}

#[derive(Debug, Clone)]
pub(super) struct TabDecision {
    pub(super) target: ParagraphKeyTarget,
    pub(super) action: TabAction,
}

#[derive(Debug, Clone)]
pub(super) enum TabAction {
    NoOp,
    DelimiterParentheticalToType {
        element: usize,
        element_type: ElementTypeKey,
    },
    RepairAndInsert {
        element: usize,
        element_type: ElementTypeKey,
    },
    InsertAfter {
        element: usize,
        element_type: ElementTypeKey,
    },
    SetElementType {
        position: Position,
        element_type: ElementTypeKey,
        clear_generated_parenthetical: bool,
    },
}

/// The shared Enter decision is value-only. Execution applies this action and
/// read-only guidance projects the exact same target.
pub(super) fn resolve_enter(
    project: &Project,
    selection: Selection,
    generated: &BTreeSet<String>,
    policy: &EditPolicy,
) -> Result<EnterDecision, EditError> {
    let (start, end) = selection.ordered();
    if start != end {
        return Err(EditError::InvalidSelection);
    }
    let item = project
        .elements
        .get(start.element)
        .ok_or(EditError::InvalidElement)?;
    let source_key = item.element_type();
    let Some(semantics) = project.element_semantics(&source_key) else {
        return Ok(EnterDecision {
            target: ParagraphKeyTarget::NoOp,
            action: EnterAction::NoOp,
        });
    };
    let capabilities = semantics.capabilities();
    let can_classify_suffix = capabilities.scene_boundary
        || capabilities.character_cue
        || capabilities.transition
        || capabilities.parenthetical;
    let enter_text = if can_classify_suffix {
        enter_decision_text(item.text.as_str(), start.offset)
    } else {
        EnterDecisionText {
            text: item.text.as_str(),
            delete_suffix: false,
        }
    };
    if strict_boundary_rejects(policy, capabilities, enter_text.text.len(), start.offset) {
        return Ok(EnterDecision {
            target: ParagraphKeyTarget::NoOp,
            action: EnterAction::NoOp,
        });
    }

    let mut position = start;
    if capabilities.parenthetical {
        if position.offset == 0 && item.text.starts_with('(') {
            return Ok(EnterDecision {
                target: ParagraphKeyTarget::Target(source_key),
                action: EnterAction::InsertParentheticalBefore {
                    element: position.element,
                    automatic: policy.auto_parenthetical,
                },
            });
        }
        if policy.auto_parenthetical
            && empty_parenthetical_at(item.text.as_str(), position.offset)
            && generated.contains(item.id.as_str())
        {
            position.offset = 0;
            let Some(element_type) =
                resolved_target(project, &source_key, ParagraphBehaviorKey::Return)
            else {
                return Ok(EnterDecision {
                    target: ParagraphKeyTarget::NoOp,
                    action: EnterAction::NoOp,
                });
            };
            return Ok(EnterDecision {
                target: ParagraphKeyTarget::Target(element_type.clone()),
                action: EnterAction::ClearGeneratedAndSplit {
                    position,
                    element_type,
                },
            });
        }
        if parenthetical_enter_repair_boundary(enter_text.text, position.offset).is_some() {
            let Some(element_type) =
                resolved_target(project, &source_key, ParagraphBehaviorKey::Return)
            else {
                return Ok(EnterDecision {
                    target: ParagraphKeyTarget::NoOp,
                    action: EnterAction::NoOp,
                });
            };
            return Ok(EnterDecision {
                target: ParagraphKeyTarget::Target(element_type.clone()),
                action: EnterAction::RepairAndInsert {
                    element: position.element,
                    element_type,
                    delete_suffix: enter_text.delete_suffix,
                },
            });
        }
        if !item.text.is_empty() {
            return Ok(EnterDecision {
                target: ParagraphKeyTarget::NoOp,
                action: EnterAction::NoOp,
            });
        }
    }

    let element_type = if capabilities.dialogue && position.offset < item.text.len() {
        source_key
    } else {
        let Some(target) = resolved_target(project, &source_key, ParagraphBehaviorKey::Return)
        else {
            return Ok(EnterDecision {
                target: ParagraphKeyTarget::NoOp,
                action: EnterAction::NoOp,
            });
        };
        target
    };
    Ok(EnterDecision {
        target: ParagraphKeyTarget::Target(element_type.clone()),
        action: EnterAction::Split {
            position,
            element_type,
            delete_suffix: enter_text.delete_suffix,
        },
    })
}

/// The shared Tab decision preserves consumed no-ops and resolved open-key
/// targets separately. Its action is the sole source for real Tab edits.
pub(super) fn resolve_tab(
    project: &Project,
    selection: Selection,
    _generated: &BTreeSet<String>,
    policy: &EditPolicy,
) -> Result<TabDecision, EditError> {
    let (start, end) = selection.ordered();
    if start != end {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::Unavailable,
            action: TabAction::NoOp,
        });
    }
    let Some(item) = project.elements.get(start.element) else {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::Unavailable,
            action: TabAction::NoOp,
        });
    };
    let Some(suffix) = item.text.get(start.offset..) else {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::Unavailable,
            action: TabAction::NoOp,
        });
    };
    let source_key = item.element_type();
    let Some(semantics) = project.element_semantics(&source_key) else {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::NoOp,
            action: TabAction::NoOp,
        });
    };
    let capabilities = semantics.capabilities();
    let Some(element_type) = resolved_target(project, &source_key, ParagraphBehaviorKey::Tab)
    else {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::NoOp,
            action: TabAction::NoOp,
        });
    };

    if policy.auto_parenthetical && capabilities.parenthetical {
        if is_delimiter_only_parenthetical(item.text.as_str()) {
            if element_type == source_key {
                return Ok(TabDecision {
                    target: ParagraphKeyTarget::NoOp,
                    action: TabAction::NoOp,
                });
            }
            return Ok(TabDecision {
                target: ParagraphKeyTarget::Target(element_type.clone()),
                action: TabAction::DelimiterParentheticalToType {
                    element: start.element,
                    element_type,
                },
            });
        }
    }

    if item.text.chars().all(char::is_whitespace) {
        if element_type == source_key {
            return Ok(TabDecision {
                target: ParagraphKeyTarget::NoOp,
                action: TabAction::NoOp,
            });
        }
        return Ok(TabDecision {
            target: ParagraphKeyTarget::Target(element_type.clone()),
            action: TabAction::SetElementType {
                position: start,
                element_type,
                clear_generated_parenthetical: false,
            },
        });
    }

    if policy.auto_parenthetical && capabilities.parenthetical {
        if let Some(needs_repair) = parenthetical_tab_boundary(item.text.as_str(), start.offset) {
            return Ok(TabDecision {
                target: ParagraphKeyTarget::InsertAfter(element_type.clone()),
                action: if needs_repair {
                    TabAction::RepairAndInsert {
                        element: start.element,
                        element_type,
                    }
                } else {
                    TabAction::InsertAfter {
                        element: start.element,
                        element_type,
                    }
                },
            });
        }
    }

    if !suffix.chars().all(char::is_whitespace) {
        return Ok(TabDecision {
            target: ParagraphKeyTarget::NoOp,
            action: TabAction::NoOp,
        });
    }
    Ok(TabDecision {
        target: ParagraphKeyTarget::InsertAfter(element_type.clone()),
        action: TabAction::InsertAfter {
            element: start.element,
            element_type,
        },
    })
}

/// Tab-only Parenthetical logical boundary. `true` means one or both outer
/// delimiters are missing; `false` is the supported boundary immediately
/// before a present terminal close (or after a complete pair).
fn parenthetical_tab_boundary(text: &str, offset: usize) -> Option<bool> {
    let logical_end = text.trim_end_matches(char::is_whitespace).len();
    let logical = text.get(..logical_end)?;
    let suffix = text.get(offset..)?;
    let at_effective_end = offset >= logical_end && suffix.chars().all(char::is_whitespace);
    let has_open = logical.starts_with('(');
    let has_close = logical.ends_with(')');

    if has_open && has_close && logical.len() > 2 {
        let before_terminal_close = offset == logical_end.saturating_sub(1);
        return (before_terminal_close || at_effective_end).then_some(false);
    }
    if !at_effective_end || logical.is_empty() {
        return None;
    }
    if matches!(logical, "(" | ")" | "()") {
        return None;
    }
    Some(!(has_open && has_close))
}

fn empty_parenthetical_at(text: &str, offset: usize) -> bool {
    text == "()" && offset <= 2
}

pub(super) fn is_delimiter_only_parenthetical(text: &str) -> bool {
    matches!(text, "(" | "()" | ")")
}

fn parenthetical_repair_boundary(text: &str, offset: usize) -> Option<usize> {
    let closed_pair_inner_end = text.starts_with('(')
        && text.ends_with(')')
        && text.len() > 2
        && offset == text.len().saturating_sub(1);
    let accepted = closed_pair_inner_end
        || (text.starts_with('(') && !text.ends_with(')') && text.len() > 1)
        || (!text.starts_with('(') && text.ends_with(')') && text.len() > 1)
        || (!text.starts_with('(') && !text.ends_with(')') && !text.is_empty());
    let at_supported_boundary = closed_pair_inner_end || offset == text.len();
    if !accepted || !at_supported_boundary {
        return None;
    }
    Some(match (text.starts_with('('), text.ends_with(')')) {
        (true, false) => text.len() + 1,
        (false, true) => text.len(),
        (false, false) => text.len() + 1,
        (true, true) => text.len(),
    })
}

fn parenthetical_enter_repair_boundary(text: &str, offset: usize) -> Option<usize> {
    parenthetical_repair_boundary(text, offset).or_else(|| {
        (text.starts_with('(')
            && text.ends_with(')')
            && text.len() > 2
            && offset == text.len())
        .then_some(text.len())
    })
}

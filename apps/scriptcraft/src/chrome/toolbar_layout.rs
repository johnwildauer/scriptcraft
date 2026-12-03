use super::toolbar_items::{
    EnablementPolicy, ToolbarBehavior, ToolbarGraphic, ToolbarItemSpec, ToolbarLayoutPolicy,
    ViewsAction, VIEWS_CHOICES,
};
use crate::chrome::kit;
use crate::chrome::tokens::Tokens;
use crate::commands::{command_for_id, AppCommandAvailability};
use eframe::egui;
use scriptcraft_commands::Command;

pub(super) const TOOLBAR_ROW_PADDING: f32 = 4.0;
const TOOLBAR_ITEM_GAP: f32 = 4.0;

#[derive(Debug, Clone)]
pub(super) struct ToolbarAllocation {
    pub(super) visible: Vec<(ToolbarItemSpec, f32)>,
    pub(super) overflow: Vec<ToolbarItemSpec>,
    pub(super) overflow_indicator: Option<ToolbarItemSpec>,
    pub(super) overflow_width: f32,
    pub(super) row_width: f32,
}

pub(super) fn is_flexible_toolbar_space(item: ToolbarItemSpec) -> bool {
    matches!(item.layout, ToolbarLayoutPolicy::FlexibleSpace)
}

pub(super) fn toolbar_item_width(ui: &egui::Ui, t: &Tokens, item: ToolbarItemSpec) -> f32 {
    match item.layout {
        ToolbarLayoutPolicy::FlexibleSpace => 0.0,
        ToolbarLayoutPolicy::FixedWidth(width) | ToolbarLayoutPolicy::FixedSpace(width) => width,
        ToolbarLayoutPolicy::Measured => match item.graphic {
            ToolbarGraphic::Icons(icons) => {
                kit::toolbar_group_width(ui, t, item.label, icons.len())
            }
            ToolbarGraphic::IconDisclosure { .. } => {
                kit::toolbar_item_width(ui, t, item.label, true)
            }
            _ => kit::toolbar_item_width(ui, t, item.label, false),
        },
    }
}

pub(super) fn toolbar_content_width(widths: &[(ToolbarItemSpec, f32)], overflow_width: f32) -> f32 {
    let child_count = widths.len() as f32 + f32::from(overflow_width > 0.0);
    widths.iter().map(|(_, width)| width).sum::<f32>()
        + TOOLBAR_ROW_PADDING * 2.0
        + (child_count - 1.0).max(0.0) * TOOLBAR_ITEM_GAP
        + overflow_width
}

pub(super) fn toolbar_actual_available_width(
    content_rect: egui::Rect,
    clip_rect: egui::Rect,
    row_left: f32,
) -> f32 {
    let actual_rect = content_rect.intersect(clip_rect);
    (actual_rect.right() - row_left).max(0.0)
}

/// Allocate the transient toolbar without mutating project state.
/// Fixed spacing items have one slot; rendered items use their complete,
/// graphic- and caption-aware measured width. Flexible spaces share only the remaining
/// width once every normal item fits.
pub(super) fn allocate_toolbar(
    catalog_items: &[ToolbarItemSpec],
    available_width: f32,
    measure: impl Fn(ToolbarItemSpec) -> f32 + Copy,
) -> ToolbarAllocation {
    let items: Vec<_> = catalog_items
        .iter()
        .copied()
        .filter(|item| item.behavior != ToolbarBehavior::OverflowMenu)
        .collect();
    let overflow_indicator = catalog_items
        .iter()
        .find(|item| item.behavior == ToolbarBehavior::OverflowMenu)
        .copied();
    let overflow_width = overflow_indicator
        .and_then(|item| match item.layout {
            ToolbarLayoutPolicy::FixedWidth(width) => Some(width),
            _ => None,
        })
        .unwrap_or(0.0);
    let fixed_width = items.iter().copied().map(measure).sum::<f32>();
    let full_fixed_width = fixed_width
        + TOOLBAR_ROW_PADDING * 2.0
        + (items.len().saturating_sub(1) as f32) * TOOLBAR_ITEM_GAP;
    let flexible_count = items
        .iter()
        .filter(|item| matches!(item.layout, ToolbarLayoutPolicy::FlexibleSpace))
        .count();

    if full_fixed_width <= available_width {
        let flexible_width = if flexible_count == 0 {
            0.0
        } else {
            ((available_width - full_fixed_width) / flexible_count as f32).max(0.0)
        };
        return ToolbarAllocation {
            visible: items
                .iter()
                .map(|item| {
                    let width = if is_flexible_toolbar_space(*item) {
                        flexible_width
                    } else {
                        measure(*item)
                    };
                    (*item, width)
                })
                .collect(),
            overflow: Vec::new(),
            overflow_indicator,
            overflow_width: 0.0,
            row_width: available_width,
        };
    }

    let mut visible = Vec::new();
    let mut overflow = Vec::new();
    let mut fitting = true;
    for item in items.iter().copied() {
        if is_flexible_toolbar_space(item) {
            continue;
        }
        if matches!(item.layout, ToolbarLayoutPolicy::FixedSpace(_)) {
            let mut candidate = visible.clone();
            candidate.push((item, measure(item)));
            if fitting && toolbar_content_width(&candidate, overflow_width) <= available_width {
                visible.push((item, measure(item)));
            }
            continue;
        }
        let mut candidate = visible.clone();
        candidate.push((item, measure(item)));
        if fitting && toolbar_content_width(&candidate, overflow_width) <= available_width {
            visible.push((item, measure(item)));
        } else {
            fitting = false;
            overflow.push(item);
        }
    }

    let row_width = toolbar_content_width(&visible, overflow_width);
    ToolbarAllocation {
        visible,
        overflow,
        overflow_indicator,
        overflow_width,
        row_width,
    }
}

pub(super) fn toolbar_action_activation(item: ToolbarItemSpec, activated: bool) -> Option<Command> {
    if !activated || item.enablement != EnablementPolicy::Enabled {
        return None;
    }
    match item.behavior {
        ToolbarBehavior::Action(action) => command_for_id(action),
        ToolbarBehavior::ScriptView(mode) => Some(ViewsAction::ScriptMode(mode).command()),
        _ => None,
    }
}

pub(super) fn toolbar_items_for(
    configured_items: &[ToolbarItemSpec],
    availability: AppCommandAvailability,
) -> Vec<ToolbarItemSpec> {
    let mut items = configured_items.to_vec();
    apply_toolbar_enablement(&mut items, availability);
    items
}

fn apply_toolbar_enablement(items: &mut [ToolbarItemSpec], availability: AppCommandAvailability) {
    for item in items {
        item.enablement = match item.behavior {
            ToolbarBehavior::Action(command) => {
                if availability.is_enabled(command) {
                    EnablementPolicy::Enabled
                } else {
                    EnablementPolicy::Disabled
                }
            }
            ToolbarBehavior::ScriptView(mode) => {
                if availability.is_enabled(ViewsAction::ScriptMode(mode).command().id()) {
                    EnablementPolicy::Enabled
                } else {
                    EnablementPolicy::Disabled
                }
            }
            ToolbarBehavior::StylesInlineGroup | ToolbarBehavior::AlignmentInlineGroup => {
                if availability.modal_blocked {
                    EnablementPolicy::Disabled
                } else {
                    EnablementPolicy::Enabled
                }
            }
            ToolbarBehavior::ShowHideDropdown => {
                if availability.is_enabled(scriptcraft_commands::CommandId::ViewInvisiblesToggle)
                    && availability.is_enabled(scriptcraft_commands::CommandId::ViewRulerToggle)
                    && availability
                        .is_enabled(scriptcraft_commands::CommandId::ViewOutlineEditorToggle)
                {
                    EnablementPolicy::Enabled
                } else {
                    EnablementPolicy::Disabled
                }
            }
            ToolbarBehavior::ViewsDropdown => {
                if VIEWS_CHOICES
                    .iter()
                    .filter_map(|choice| choice.action)
                    .any(|action| availability.is_enabled(action.command().id()))
                {
                    EnablementPolicy::Enabled
                } else {
                    EnablementPolicy::Disabled
                }
            }
            ToolbarBehavior::None
            | ToolbarBehavior::ElementsRoleDropdown
            | ToolbarBehavior::OverflowMenu => item.enablement,
        };
    }
}

use super::menu::{add_finite_dimensions, nonnegative_finite_dimension};
use super::toolbar::FormattingChoiceSpec;
use super::toolbar_items::{
    EnablementPolicy, IconSpec, ToolbarBehavior, ToolbarGraphic, ToolbarIconVariant,
    ToolbarItemSpec, ToolbarLayoutPolicy, ViewsAction, VIEWS_CHOICES,
};
use crate::chrome::dynamic_controls::ElementChoice;
use crate::commands::{command_for_id, AppCommandAvailability};
use eframe::egui::{self, *};
use scriptcraft_commands::Command;

// Manual toolbar geometry controls: tune Item group width and row spacing here.
// The 46-point normal slot is the compact baseline recorded by the focused
// geometry tests; labels may still expand a slot when active font metrics need it.
pub(super) const TOOLBAR_NORMAL_ITEM_WIDTH: f32 = 46.0;
pub(super) const TOOLBAR_GROUP_HORIZONTAL_PADDING: f32 = 8.0;
pub(super) const TOOLBAR_ROW_PADDING: f32 = 4.0;
pub(super) const TOOLBAR_ITEM_GAP: f32 = 4.0;
pub(super) const TOOLBAR_TOP_PADDING: f32 = 4.0;
pub(super) const TOOLBAR_CONTROL_CAPTION_GAP: f32 = 1.0;
/// Reserved logical width between inline formatting choices; WO-005 paints into these slots.
pub(super) const TOOLBAR_FORMATTING_SEPARATOR_SLOT_WIDTH: f32 = 2.0;
pub(super) const TOOLBAR_FORMATTING_SEPARATOR_LENGTH: f32 = 15.0;
pub(super) const TOOLBAR_ELEMENTS_CAPTION_VERTICAL_OFFSET: f32 = 0.0;
// Explicit owner for trailing toolbar allocation; exact panel sizing includes this value.
pub(super) const TOOLBAR_BOTTOM_PADDING: f32 = 4.0;
/// Local width for the toolbar's explicitly painted bottom divider.
pub(crate) const TOOLBAR_BOTTOM_BORDER_WIDTH: f32 = 1.5;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolbarIconHoverPadding {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl ToolbarIconHoverPadding {
    pub(crate) const fn uniform(value: f32) -> Self {
        Self {
            left: value,
            top: value,
            right: value,
            bottom: value,
        }
    }

    // egui's Button spacing accepts symmetric x/y padding, so average opposite
    // sides to preserve the total extent when this value is used by a menu button.
    pub(super) fn for_button(self) -> Vec2 {
        Vec2::new(
            (self.left + self.right) * 0.5,
            (self.top + self.bottom) * 0.5,
        )
    }
}

/// Per-edge hit/hover expansion: left, top, right, bottom (logical points).
pub(super) const TOOLBAR_ICON_HOVER_PADDING: ToolbarIconHoverPadding = ToolbarIconHoverPadding {
    left: 8.0,
    top: 0.0,
    right: 8.0,
    bottom: 3.0,
};

/// Toolbar-local visual defaults. These settings are deliberately separate
/// from status-bar presentation and all dimensions are logical points.
pub(in crate::chrome) mod toolbar_presentation {
    use super::{IconSpec, ToolbarIconVariant, ToolbarItemSpec};
    use eframe::egui::{self, Color32};

    /// Agent-default Material glyph size, initially matching the existing Body glyph size.
    pub(in crate::chrome) const DEFAULT_MATERIAL_ICON_POINT_SIZE: f32 = 19.0;
    /// Default Material glyph family; individual icons may override this variant.
    pub(in crate::chrome) const DEFAULT_MATERIAL_ICON_VARIANT: ToolbarIconVariant =
        ToolbarIconVariant::Outlined;
    /// Default toolbar caption and menu text size, in logical points.
    pub(in crate::chrome) const DEFAULT_ITEM_TEXT_POINT_SIZE: f32 = 11.0;
    /// Elements option text size, independent of toolbar item text.
    pub(in crate::chrome) const DEFAULT_ELEMENTS_ROLE_OPTION_POINT_SIZE: f32 = 13.0;
    /// Horizontal padding on each side of an Elements option row, in points.
    pub(in crate::chrome) const DEFAULT_ELEMENTS_ROLE_OPTION_HORIZONTAL_PADDING: f32 = 18.0;
    /// Stroke width for the closed Elements ComboBox outline, in logical points.
    pub(in crate::chrome) const DEFAULT_ELEMENTS_CLOSED_COMBO_OUTLINE_WIDTH: f32 = 1.0;
    /// Closed Elements ComboBox minimum height, independent of the role popup height.
    pub(in crate::chrome) const DEFAULT_ELEMENTS_CLOSED_COMBO_HEIGHT: f32 = 18.0;
    /// Gap between icons in grouped or primary/disclosure graphics, in logical points.
    pub(in crate::chrome) const DEFAULT_GRAPHIC_GAP: f32 = 0.0;

    pub(in crate::chrome) fn enabled_foreground(
        ui: &egui::Ui,
        item: ToolbarItemSpec,
        icon: Option<IconSpec>,
    ) -> Color32 {
        icon.and_then(|spec| spec.enabled_color)
            .or(item.presentation.enabled_color)
            .unwrap_or_else(|| ui.visuals().text_color())
    }

    pub(in crate::chrome) fn disabled_foreground(
        item: ToolbarItemSpec,
        icon: Option<IconSpec>,
        palette: crate::chrome::theme::ToolbarPalette,
    ) -> Color32 {
        icon.and_then(|spec| spec.disabled_color)
            .or(item.presentation.disabled_color)
            .unwrap_or(palette.disabled_foreground)
    }

    pub(in crate::chrome) fn disabled_icon_foreground(
        item: ToolbarItemSpec,
        icon: IconSpec,
        palette: crate::chrome::theme::ToolbarPalette,
    ) -> Color32 {
        disabled_foreground(item, Some(icon), palette)
    }

    pub(in crate::chrome) fn disabled_caption_foreground(
        item: ToolbarItemSpec,
        palette: crate::chrome::theme::ToolbarPalette,
    ) -> Color32 {
        disabled_foreground(item, None, palette)
    }

    pub(in crate::chrome) fn disabled_overflow_label_foreground(
        item: ToolbarItemSpec,
        palette: crate::chrome::theme::ToolbarPalette,
    ) -> Option<Color32> {
        (item.behavior == super::ToolbarBehavior::None
            && item.enablement == super::EnablementPolicy::Disabled)
            .then(|| disabled_caption_foreground(item, palette))
    }

    pub(in crate::chrome) fn icon_point_size(icon: IconSpec) -> f32 {
        icon.point_size.unwrap_or(DEFAULT_MATERIAL_ICON_POINT_SIZE)
    }

    pub(in crate::chrome) fn elements_option_font_id(ui: &egui::Ui) -> egui::FontId {
        let mut font_id = ui
            .style()
            .text_styles
            .get(&egui::TextStyle::Button)
            .cloned()
            .unwrap_or_else(|| egui::FontId::proportional(DEFAULT_ELEMENTS_ROLE_OPTION_POINT_SIZE));
        font_id.size = DEFAULT_ELEMENTS_ROLE_OPTION_POINT_SIZE;
        font_id
    }

    pub(in crate::chrome) fn material_icon_text(icon: IconSpec) -> egui::RichText {
        let material_icon = match icon.variant.unwrap_or(DEFAULT_MATERIAL_ICON_VARIANT) {
            ToolbarIconVariant::Filled => icon.icon.filled(),
            ToolbarIconVariant::Outlined => icon.icon.outlined(),
        };
        crate::presentation::material_font::rich_text(material_icon, icon.material_axes)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ElementsPopupMetrics {
    pub(super) desired_content_height: f32,
    pub(super) available_content_height: f32,
    pub(super) maximum_outer_height: f32,
    pub(super) minimum_content_width: f32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ViewsPopupMetrics {
    pub(super) desired_content_height: f32,
    pub(super) available_content_height: f32,
    pub(super) content_width: f32,
}

pub(super) const VIEWS_ROW_HEIGHT: f32 = 32.0;
pub(super) const VIEWS_ICON_TILE_SIZE: f32 = 32.0;
pub(super) const VIEWS_CHECK_SLOT_WIDTH: f32 = 0.0;
pub(super) const VIEWS_CHECK_SIZE: f32 = 14.0;
pub(super) const VIEWS_ROW_LABEL_SIZE: f32 = 14.0;
pub(super) const VIEWS_ROW_HORIZONTAL_PADDING: f32 = 8.0;
pub(super) const VIEWS_ROW_COLUMN_GAP: f32 = 8.0;
pub(super) const VIEWS_ROW_GAP: f32 = 4.0;

pub(super) fn elements_popup_metrics(
    ui: &egui::Ui,
    choices: &[ElementChoice],
    closed_control_width: f32,
) -> ElementsPopupMetrics {
    let button_font = toolbar_presentation::elements_option_font_id(ui);
    let spacing = ui.spacing();
    let mut desired_content_height = 0.0;
    let mut widest_label = 0.0_f32;
    for choice in choices {
        let measured_size = ui
            .painter()
            .layout_no_wrap(
                choice.label().to_owned(),
                button_font.clone(),
                Color32::TRANSPARENT,
            )
            .size();
        let text_height = nonnegative_finite_dimension(measured_size.y);
        widest_label = widest_label.max(nonnegative_finite_dimension(measured_size.x));
        let row_text_height = add_finite_dimensions(
            text_height,
            add_finite_dimensions(spacing.button_padding.y, spacing.button_padding.y),
        );
        let row_height = nonnegative_finite_dimension(spacing.interact_size.y).max(row_text_height);
        desired_content_height = add_finite_dimensions(desired_content_height, row_height);
    }
    let row_gap = nonnegative_finite_dimension(spacing.item_spacing.y);
    let row_gaps = (0..choices.len().saturating_sub(1))
        .fold(0.0, |height, _| add_finite_dimensions(height, row_gap));
    desired_content_height = add_finite_dimensions(desired_content_height, row_gaps);

    let popup_margin = egui::Frame::popup(ui.style()).total_margin();
    let vertical_popup_margin = add_finite_dimensions(
        nonnegative_finite_dimension(popup_margin.top),
        nonnegative_finite_dimension(popup_margin.bottom),
    );
    let available_outer_height = nonnegative_finite_dimension(ui.ctx().content_rect().height());
    let available_content_height = (available_outer_height - vertical_popup_margin).max(0.0);
    let maximum_outer_height = add_finite_dimensions(desired_content_height, vertical_popup_margin)
        .min(available_outer_height);
    let horizontal_option_padding = nonnegative_finite_dimension(
        toolbar_presentation::DEFAULT_ELEMENTS_ROLE_OPTION_HORIZONTAL_PADDING,
    );
    let widest_label_with_padding = add_finite_dimensions(
        widest_label,
        add_finite_dimensions(horizontal_option_padding, horizontal_option_padding),
    );

    ElementsPopupMetrics {
        desired_content_height,
        available_content_height,
        maximum_outer_height,
        minimum_content_width: nonnegative_finite_dimension(closed_control_width)
            .max(widest_label_with_padding),
    }
}

pub(super) fn views_popup_metrics(ui: &egui::Ui) -> ViewsPopupMetrics {
    let font = FontId::proportional(VIEWS_ROW_LABEL_SIZE);
    let mut widest_label = 0.0_f32;
    for choice in VIEWS_CHOICES {
        let size = ui
            .painter()
            .layout_no_wrap(choice.label.to_owned(), font.clone(), Color32::TRANSPARENT)
            .size();
        widest_label = widest_label.max(nonnegative_finite_dimension(size.x));
    }

    let fixed_width = VIEWS_ROW_HORIZONTAL_PADDING * 2.0
        + VIEWS_CHECK_SLOT_WIDTH
        + VIEWS_ROW_COLUMN_GAP * 2.0
        + VIEWS_ICON_TILE_SIZE;
    let content_width = add_finite_dimensions(widest_label, fixed_width);
    let row_heights = VIEWS_CHOICES.iter().fold(0.0, |height, _| {
        add_finite_dimensions(height, VIEWS_ROW_HEIGHT)
    });
    let row_gaps = (VIEWS_CHOICES.len().saturating_sub(1) as f32) * VIEWS_ROW_GAP;
    let desired_content_height = add_finite_dimensions(row_heights, row_gaps);
    let popup_margin = egui::Frame::popup(ui.style()).total_margin();
    let vertical_popup_margin = add_finite_dimensions(
        nonnegative_finite_dimension(popup_margin.top),
        nonnegative_finite_dimension(popup_margin.bottom),
    );
    let available_outer_height = nonnegative_finite_dimension(ui.ctx().content_rect().height());
    let available_content_height = (available_outer_height - vertical_popup_margin).max(0.0);

    ViewsPopupMetrics {
        desired_content_height,
        available_content_height,
        content_width,
    }
}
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

pub(super) fn toolbar_item_width<F, G>(
    item: ToolbarItemSpec,
    measure_label: F,
    measure_graphic: G,
) -> f32
where
    F: Fn(&str) -> f32,
    G: Fn(&ToolbarGraphic) -> f32,
{
    match item.layout {
        ToolbarLayoutPolicy::FlexibleSpace => 0.0,
        ToolbarLayoutPolicy::FixedWidth(width) | ToolbarLayoutPolicy::FixedSpace(width) => width,
        ToolbarLayoutPolicy::Measured => {
            if matches!(
                item.behavior,
                ToolbarBehavior::StylesInlineGroup | ToolbarBehavior::AlignmentInlineGroup
            ) {
                let row_width = match item.graphic {
                    ToolbarGraphic::Icons(icons) => {
                        icons
                            .iter()
                            .copied()
                            .map(|icon| {
                                toolbar_presentation::icon_point_size(icon)
                                    + TOOLBAR_ICON_HOVER_PADDING.left
                                    + TOOLBAR_ICON_HOVER_PADDING.right
                            })
                            .sum::<f32>()
                            + icons.len().saturating_sub(1) as f32
                                * TOOLBAR_FORMATTING_SEPARATOR_SLOT_WIDTH
                    }
                    _ => measure_graphic(&item.graphic),
                };
                let caption_width = if item.caption_visible {
                    measure_label(item.label) + TOOLBAR_GROUP_HORIZONTAL_PADDING
                } else {
                    0.0
                };
                return row_width.max(caption_width);
            }
            let graphic_width = measure_graphic(&item.graphic);
            let caption_width = if item.caption_visible {
                measure_label(item.label) + TOOLBAR_GROUP_HORIZONTAL_PADDING
            } else {
                0.0
            };
            TOOLBAR_NORMAL_ITEM_WIDTH
                .max(graphic_width)
                .max(caption_width)
        }
    }
}

pub(super) fn toolbar_graphic_width(graphic: &ToolbarGraphic) -> f32 {
    let icon_width = |icon: IconSpec| toolbar_presentation::icon_point_size(icon);
    match graphic {
        ToolbarGraphic::None | ToolbarGraphic::TextDropdown => 0.0,
        ToolbarGraphic::Icon(icon) => icon_width(*icon),
        ToolbarGraphic::Icons(icons) => {
            icons.iter().copied().map(icon_width).sum::<f32>()
                + icons.len().saturating_sub(1) as f32 * toolbar_presentation::DEFAULT_GRAPHIC_GAP
        }
        ToolbarGraphic::IconDisclosure {
            primary,
            disclosure,
        } => {
            icon_width(*primary)
                + toolbar_presentation::DEFAULT_GRAPHIC_GAP
                + icon_width(*disclosure)
        }
    }
}

pub(super) fn toolbar_label_width(ui: &egui::Ui, label: &str) -> f32 {
    let font_id = FontId::proportional(toolbar_presentation::DEFAULT_ITEM_TEXT_POINT_SIZE);
    ui.painter()
        .layout_no_wrap(label.to_owned(), font_id, Color32::TRANSPARENT)
        .size()
        .x
}

pub(super) fn toolbar_content_width(widths: &[(ToolbarItemSpec, f32)], overflow_width: f32) -> f32 {
    let child_count = widths.len() as f32 + f32::from(overflow_width > 0.0);
    widths.iter().map(|(_, width)| width).sum::<f32>()
        + TOOLBAR_ROW_PADDING * 2.0
        + (child_count - 1.0).max(0.0) * TOOLBAR_ITEM_GAP
        + overflow_width
}

pub(super) fn toolbar_row_width(widths: &[(ToolbarItemSpec, f32)], overflow_width: f32) -> f32 {
    toolbar_content_width(widths, overflow_width)
}

pub(super) fn toolbar_actual_available_width(
    content_rect: egui::Rect,
    clip_rect: egui::Rect,
    row_left: f32,
) -> f32 {
    let actual_rect = content_rect.intersect(clip_rect);
    (actual_rect.right() - row_left).max(0.0)
}

pub(super) fn elements_closed_text_rect(
    control_rect: egui::Rect,
    button_padding: egui::Vec2,
    icon_spacing: f32,
    icon_width: f32,
) -> egui::Rect {
    let content_rect = control_rect.shrink2(button_padding);
    let text_right = (content_rect.right() - icon_spacing - icon_width).max(content_rect.left());
    egui::Rect::from_min_max(
        content_rect.left_top(),
        egui::pos2(text_right, content_rect.bottom()),
    )
}

pub(super) fn elements_closed_text_position(text_rect: egui::Rect, text_size: Vec2) -> egui::Pos2 {
    egui::Align2::CENTER_CENTER
        .align_size_within_rect(text_size, text_rect)
        .min
}

/// Allocate the transient toolbar without mutating project state.
/// Fixed spacing items have one slot; rendered items use their complete,
/// graphic- and caption-aware measured width. Flexible spaces share only the remaining
/// width once every normal item fits.
pub(super) fn allocate_toolbar<F, G>(
    catalog_items: &[ToolbarItemSpec],
    available_width: f32,
    measure_label: F,
    measure_graphic: G,
) -> ToolbarAllocation
where
    F: Fn(&str) -> f32 + Copy,
    G: Fn(&ToolbarGraphic) -> f32 + Copy,
{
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
    let fixed_width = items
        .iter()
        .copied()
        .map(|item| toolbar_item_width(item, measure_label, measure_graphic))
        .sum::<f32>();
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
                        toolbar_item_width(*item, measure_label, measure_graphic)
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
            candidate.push((
                item,
                toolbar_item_width(item, measure_label, measure_graphic),
            ));
            if fitting && toolbar_content_width(&candidate, overflow_width) <= available_width {
                visible.push((
                    item,
                    toolbar_item_width(item, measure_label, measure_graphic),
                ));
            }
            continue;
        }
        let mut candidate = visible.clone();
        candidate.push((
            item,
            toolbar_item_width(item, measure_label, measure_graphic),
        ));
        if fitting && toolbar_content_width(&candidate, overflow_width) <= available_width {
            visible.push((
                item,
                toolbar_item_width(item, measure_label, measure_graphic),
            ));
        } else {
            fitting = false;
            overflow.push(item);
        }
    }

    let row_width = toolbar_row_width(&visible, overflow_width);
    ToolbarAllocation {
        visible,
        overflow,
        overflow_indicator,
        overflow_width,
        row_width,
    }
}

pub(super) fn toolbar_icon_galley(
    ui: &egui::Ui,
    icon: IconSpec,
    color: Color32,
) -> std::sync::Arc<egui::epaint::text::Galley> {
    let point_size = toolbar_presentation::icon_point_size(icon);
    WidgetText::from(
        toolbar_presentation::material_icon_text(icon)
            .size(point_size)
            .color(color),
    )
    .into_galley(ui, None, point_size, TextStyle::Button)
}

pub(super) fn paint_toolbar_galley_with_color(
    ui: &egui::Ui,
    position: egui::Pos2,
    galley: std::sync::Arc<egui::epaint::text::Galley>,
    color: Color32,
) {
    ui.painter()
        .galley_with_override_text_color(position, galley, color);
}

pub(super) fn paint_disabled_toolbar_overflow_label(
    ui: &mut egui::Ui,
    item: ToolbarItemSpec,
    color: Color32,
) -> egui::Rect {
    let mut layout_job = WidgetText::from(RichText::new(item.label).color(color))
        .into_layout_job(ui.style(), egui::FontSelection::Default, ui.text_valign())
        .as_ref()
        .clone();
    let available_width = ui.available_width();
    match ui.wrap_mode() {
        egui::TextWrapMode::Extend => layout_job.wrap.max_width = f32::INFINITY,
        egui::TextWrapMode::Wrap => layout_job.wrap.max_width = available_width,
        egui::TextWrapMode::Truncate => {
            layout_job.wrap.max_width = available_width;
            layout_job.wrap.max_rows = 1;
            layout_job.wrap.break_anywhere = true;
        }
    }
    layout_job.halign = ui.layout().horizontal_placement();
    layout_job.justify = ui.layout().horizontal_justify();
    let galley = ui.painter().layout_job(layout_job);
    let (_, rect) = ui.allocate_space(galley.size());
    let position = match galley.job.halign {
        egui::Align::LEFT => rect.left_top(),
        egui::Align::Center => rect.center_top(),
        egui::Align::RIGHT => rect.right_top(),
    };
    if ui.is_rect_visible(rect) {
        paint_toolbar_galley_with_color(ui, position, galley, color);
    }

    let accessibility_id = ui.make_persistent_id(("disabled-toolbar-overflow-label", item.id));
    ui.ctx().accesskit_node_builder(accessibility_id, |node| {
        node.set_role(egui::accesskit::Role::Label);
        node.set_label(item.accessibility_name.to_owned());
        node.set_bounds(egui::accesskit::Rect {
            x0: rect.min.x.into(),
            y0: rect.min.y.into(),
            x1: rect.max.x.into(),
            y1: rect.max.y.into(),
        });
    });
    rect
}

pub(super) fn is_disabled_overflow_label(item: ToolbarItemSpec) -> bool {
    matches!(
        (item.behavior, item.enablement),
        (ToolbarBehavior::None, EnablementPolicy::Disabled)
    )
}

pub(super) fn paint_toolbar_icon(
    ui: &egui::Ui,
    center: egui::Pos2,
    icon: IconSpec,
    item: ToolbarItemSpec,
    palette: crate::chrome::theme::ToolbarPalette,
) {
    paint_toolbar_icon_with_enablement(
        ui,
        center,
        icon,
        item,
        palette,
        item.enablement == EnablementPolicy::Enabled,
    );
}

pub(super) fn paint_toolbar_icon_with_enablement(
    ui: &egui::Ui,
    center: egui::Pos2,
    icon: IconSpec,
    item: ToolbarItemSpec,
    palette: crate::chrome::theme::ToolbarPalette,
    enabled: bool,
) {
    let color = if enabled {
        toolbar_presentation::enabled_foreground(ui, item, Some(icon))
    } else {
        toolbar_presentation::disabled_icon_foreground(item, icon, palette)
    };
    let galley = toolbar_icon_galley(ui, icon, color);
    paint_toolbar_galley_with_color(ui, center - galley.size() / 2.0, galley, color);
}

pub(super) fn paint_toolbar_graphic(
    ui: &egui::Ui,
    center: egui::Pos2,
    graphic: ToolbarGraphic,
    item: ToolbarItemSpec,
    palette: crate::chrome::theme::ToolbarPalette,
) {
    let paint_group = |icons: &[IconSpec]| {
        let total_width = icons
            .iter()
            .copied()
            .map(toolbar_presentation::icon_point_size)
            .sum::<f32>()
            + icons.len().saturating_sub(1) as f32 * toolbar_presentation::DEFAULT_GRAPHIC_GAP;
        let mut x = center.x - total_width / 2.0;
        for icon in icons.iter().copied() {
            let point_size = toolbar_presentation::icon_point_size(icon);
            paint_toolbar_icon(
                ui,
                egui::pos2(x + point_size / 2.0, center.y),
                icon,
                item,
                palette,
            );
            x += point_size + toolbar_presentation::DEFAULT_GRAPHIC_GAP;
        }
    };
    match graphic {
        ToolbarGraphic::None | ToolbarGraphic::TextDropdown => {}
        ToolbarGraphic::Icon(icon) => paint_toolbar_icon(ui, center, icon, item, palette),
        ToolbarGraphic::Icons(icons) => paint_group(icons),
        ToolbarGraphic::IconDisclosure {
            primary,
            disclosure,
        } => paint_group(&[primary, disclosure]),
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ToolbarPresentationMetrics {
    pub(super) icon_control_size: f32,
    pub(super) font_size: f32,
}

impl ToolbarPresentationMetrics {
    pub(super) fn font_id(self) -> FontId {
        FontId::proportional(self.font_size)
    }
}

pub(super) fn live_toolbar_metrics(ui: &egui::Ui) -> ToolbarPresentationMetrics {
    ToolbarPresentationMetrics {
        icon_control_size: ui.spacing().interact_size.y,
        font_size: toolbar_presentation::DEFAULT_ITEM_TEXT_POINT_SIZE,
    }
}

pub(super) fn toolbar_icon_control_rect(
    group_rect: egui::Rect,
    icon_control_size: Vec2,
) -> egui::Rect {
    egui::Rect::from_center_size(
        egui::pos2(
            group_rect.center().x,
            group_rect.min.y + icon_control_size.y / 2.0,
        ),
        icon_control_size,
    )
}

pub(super) fn toolbar_caption_rect(
    group_rect: egui::Rect,
    nominal_control_height: f32,
    control_caption_gap: f32,
) -> egui::Rect {
    egui::Rect::from_min_max(
        egui::pos2(
            group_rect.left(),
            group_rect.top() + nominal_control_height + control_caption_gap,
        ),
        group_rect.max,
    )
}

pub(crate) fn toolbar_icon_hover_rect(
    icon_control_rect: egui::Rect,
    padding: ToolbarIconHoverPadding,
) -> egui::Rect {
    egui::Rect::from_min_max(
        icon_control_rect.min - Vec2::new(padding.left, padding.top),
        icon_control_rect.max + Vec2::new(padding.right, padding.bottom),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct FormattingGroupGeometry {
    pub(super) interaction_rects: Vec<egui::Rect>,
    pub(super) separator_rects: Vec<egui::Rect>,
    pub(super) control_row_rect: egui::Rect,
    pub(super) caption_rect: egui::Rect,
    pub(super) icon_centers: Vec<egui::Pos2>,
}

/// Shared measured layout for an inline formatting group. Each hit target is
/// the 19-point glyph slot expanded by the toolbar's existing per-edge padding;
/// separator slots reserve the exact space WO-005 will later paint into.
pub(super) fn formatting_group_geometry(
    group_rect: egui::Rect,
    choices: &[FormattingChoiceSpec],
    control_height: f32,
    caption_gap: f32,
) -> FormattingGroupGeometry {
    let row_width = choices
        .iter()
        .map(|choice| {
            toolbar_presentation::icon_point_size(choice.icon)
                + TOOLBAR_ICON_HOVER_PADDING.left
                + TOOLBAR_ICON_HOVER_PADDING.right
        })
        .sum::<f32>()
        + choices.len().saturating_sub(1) as f32 * TOOLBAR_FORMATTING_SEPARATOR_SLOT_WIDTH;
    let row_left = group_rect.center().x - row_width / 2.0;
    let mut x = row_left;
    let mut interaction_rects = Vec::with_capacity(choices.len());
    let mut separator_rects = Vec::with_capacity(choices.len().saturating_sub(1));
    let mut icon_centers = Vec::with_capacity(choices.len());
    let mut row_top = group_rect.top();
    let mut row_bottom = group_rect.top() + control_height;

    for (index, choice) in choices.iter().enumerate() {
        let glyph_size = toolbar_presentation::icon_point_size(choice.icon);
        let glyph_top = group_rect.top() + (control_height - glyph_size) * 0.5;
        let glyph_rect = egui::Rect::from_min_size(
            egui::pos2(x + TOOLBAR_ICON_HOVER_PADDING.left, glyph_top),
            Vec2::splat(glyph_size),
        );
        let interaction_rect = toolbar_icon_hover_rect(glyph_rect, TOOLBAR_ICON_HOVER_PADDING);
        row_top = row_top.min(interaction_rect.top());
        row_bottom = row_bottom.max(interaction_rect.bottom());
        interaction_rects.push(interaction_rect);
        icon_centers.push(glyph_rect.center());
        x = interaction_rect.right();
        if index + 1 < choices.len() {
            let separator_rect = egui::Rect::from_min_size(
                egui::pos2(x, group_rect.top()),
                Vec2::new(TOOLBAR_FORMATTING_SEPARATOR_SLOT_WIDTH, control_height),
            );
            separator_rects.push(separator_rect);
            x = separator_rect.right();
        }
    }

    let control_row_rect = egui::Rect::from_min_max(
        egui::pos2(row_left, row_top),
        egui::pos2(row_left + row_width, row_bottom),
    );
    let caption_top = control_row_rect.bottom() + caption_gap;
    FormattingGroupGeometry {
        interaction_rects,
        separator_rects,
        control_row_rect,
        caption_rect: egui::Rect::from_min_max(
            egui::pos2(group_rect.left(), caption_top),
            group_rect.max,
        ),
        icon_centers,
    }
}

pub(super) fn formatting_choice_fill(
    enabled: bool,
    selected: bool,
    hovered: bool,
    pressed: bool,
    palette: crate::chrome::theme::ToolbarPalette,
) -> Color32 {
    if !enabled {
        Color32::TRANSPARENT
    } else if pressed {
        palette.pressed_fill
    } else if selected {
        palette.selected_fill
    } else if hovered {
        palette.hover_fill
    } else {
        Color32::TRANSPARENT
    }
}

pub(super) fn formatting_separator_stroke_width(pixels_per_point: f32) -> f32 {
    let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
        pixels_per_point
    } else {
        1.0
    };
    let width = 1.0 / scale;
    if width.is_finite() && width > 0.0 {
        width
    } else {
        1.0
    }
}

pub(super) fn formatting_separator_line(slot: egui::Rect) -> [egui::Pos2; 2] {
    let center = slot.center();
    [
        egui::pos2(
            center.x,
            center.y - TOOLBAR_FORMATTING_SEPARATOR_LENGTH * 0.5,
        ),
        egui::pos2(
            center.x,
            center.y + TOOLBAR_FORMATTING_SEPARATOR_LENGTH * 0.5,
        ),
    ]
}

pub(super) fn formatting_separator_clip(
    control_row: egui::Rect,
    ui_clip: egui::Rect,
) -> egui::Rect {
    control_row.intersect(ui_clip)
}

pub(super) fn formatting_separator_stroke(
    palette: crate::chrome::theme::ToolbarPalette,
    pixels_per_point: f32,
) -> egui::Stroke {
    egui::Stroke::new(
        formatting_separator_stroke_width(pixels_per_point),
        palette.formatting_separator,
    )
}

pub(super) fn paint_formatting_group_separators(
    ui: &egui::Ui,
    geometry: &FormattingGroupGeometry,
    palette: crate::chrome::theme::ToolbarPalette,
) {
    let painter = ui.painter().with_clip_rect(formatting_separator_clip(
        geometry.control_row_rect,
        ui.clip_rect(),
    ));
    let stroke = formatting_separator_stroke(palette, ui.ctx().pixels_per_point());
    for slot in &geometry.separator_rects {
        painter.line_segment(formatting_separator_line(*slot), stroke);
    }
}

pub(crate) fn toolbar_cursor_icon() -> egui::CursorIcon {
    egui::CursorIcon::Default
}
pub(super) fn toolbar_group_fill(style: &egui::Style, hovered: bool) -> Color32 {
    if hovered {
        style.visuals.widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    }
}

pub(super) fn toolbar_action_enabled(item: ToolbarItemSpec) -> bool {
    item.enablement == EnablementPolicy::Enabled
}

pub(super) fn toolbar_action_sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        // Disabled controls retain their explicit accessibility metadata but have
        // no pointer, hover, focus, or keyboard interaction sensing.
        Sense::empty()
    }
}

pub(super) fn toolbar_action_fill(style: &egui::Style, enabled: bool, hovered: bool) -> Color32 {
    toolbar_group_fill(style, enabled && hovered)
}

pub(super) fn toolbar_action_activation(item: ToolbarItemSpec, activated: bool) -> Option<Command> {
    if !activated || !toolbar_action_enabled(item) {
        return None;
    }
    match item.behavior {
        ToolbarBehavior::Action(action) => command_for_id(action),
        ToolbarBehavior::ScriptView(mode) => Some(ViewsAction::ScriptMode(mode).command()),
        _ => None,
    }
}

pub(super) fn toolbar_item_group_height(style: &egui::Style) -> f32 {
    style.spacing.interact_size.y * 2.0
}

pub(crate) fn toolbar_content_height(style: &egui::Style) -> f32 {
    TOOLBAR_TOP_PADDING + toolbar_item_group_height(style) + TOOLBAR_BOTTOM_PADDING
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

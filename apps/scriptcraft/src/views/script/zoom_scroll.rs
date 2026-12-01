//! Script View presentation metrics, zoom planning, and scroll geometry.

use crate::chrome::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use scriptcraft_commands::{EditorSurface, ScriptViewMode};

const PAGE_HORIZONTAL_PADDING: f32 = 16.0;
pub(super) const SCRIPT_VIEW_TOP_PAGE_EDGE_PADDING: f32 = 8.0;
pub(super) const SCRIPT_VIEW_BOTTOM_PAGE_EDGE_PADDING: f32 = 0.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PresentationMetrics {
    pub(super) page_width: f32,
    pub(super) scale: f32,
    pub(super) font_size: f32,
}

#[cfg(target_os = "windows")]
const LOGICAL_POINTS_PER_DOCUMENT_POINT: f32 = 96.0 / 72.0;
#[cfg(not(target_os = "windows"))]
const LOGICAL_POINTS_PER_DOCUMENT_POINT: f32 = 1.0;

pub(super) fn presentation_metrics_at_zoom(
    _available_width: f32,
    paper_width: f32,
    base_font_size: f32,
    zoom_percent: u16,
) -> PresentationMetrics {
    let normalized = ZoomPolicy::PAGE.normalize(zoom_percent as f64);
    let scale = LOGICAL_POINTS_PER_DOCUMENT_POINT * normalized as f32 / 100.0;
    let page_width = paper_width * scale;
    PresentationMetrics {
        page_width,
        scale,
        font_size: (base_font_size * scale).max(5.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PageScrollGeometry {
    pub(super) viewport_width: f32,
    pub(super) content_width: f32,
    pub(super) leading_padding: f32,
    pub(super) horizontal_overflow: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct PrepaintZoomPlan {
    page_origins: Vec<f32>,
    page_heights: Vec<f32>,
    page_strides: Vec<f32>,
    content_size: Vec2,
    pub(super) scroll_offset: Vec2,
}

pub(crate) fn has_nonzero_mouse_wheel(events: &[egui::Event]) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            egui::Event::MouseWheel { delta, .. } if *delta != Vec2::ZERO
        )
    })
}

pub(crate) fn page_geometry_input_invalidated(
    ctx: &egui::Context,
    previous_clip: Option<egui::Rect>,
) -> bool {
    ctx.input(|input| {
        let scroll_changed =
            has_nonzero_mouse_wheel(&input.raw.events) || input.smooth_scroll_delta != Vec2::ZERO;
        let pointer_scrolling = input.pointer.any_down()
            && input
                .pointer
                .interact_pos()
                .zip(previous_clip)
                .is_some_and(|(position, clip)| clip.contains(position));
        scroll_changed || pointer_scrolling
    })
}

pub(super) fn page_scroll_geometry(viewport_width: f32, page_width: f32) -> PageScrollGeometry {
    let viewport_width = if viewport_width.is_finite() {
        viewport_width.max(0.0)
    } else {
        0.0
    };
    let page_width = if page_width.is_finite() {
        page_width.max(0.0)
    } else {
        0.0
    };
    let buffered_page_width = page_width + PAGE_HORIZONTAL_PADDING * 2.0;
    let content_width = viewport_width.max(buffered_page_width);
    PageScrollGeometry {
        viewport_width,
        content_width,
        leading_padding: ((content_width - page_width) / 2.0).max(0.0),
        horizontal_overflow: buffered_page_width > viewport_width,
    }
}

// Pure geometry inputs stay explicit so this helper remains directly testable.
#[allow(clippy::too_many_arguments)]
pub(super) fn prepaint_zoom_scroll_offset(
    anchor: ViewportCenterAnchor,
    page_count: usize,
    paper_width: f32,
    paper_height: f32,
    mode: ScriptViewMode,
    page_content_bounds: impl ExactSizeIterator<Item = (f32, f32)> + Clone,
    base_font_size: f32,
    zoom_percent: u16,
    outer_rect: egui::Rect,
    vertical_item_spacing: f32,
) -> Option<PrepaintZoomPlan> {
    if anchor.page_index >= page_count
        || page_count == 0
        || page_content_bounds.len() != page_count
        || !paper_width.is_finite()
        || !paper_height.is_finite()
        || !base_font_size.is_finite()
        || !vertical_item_spacing.is_finite()
        || page_content_bounds
            .clone()
            .any(|(top, height)| !top.is_finite() || !height.is_finite())
    {
        return None;
    }
    // egui's overlay scrollbars do not consume the ScrollArea inner viewport.
    // Keep planning dimensions identical to the rect that will paint this frame.
    let inner_size = outer_rect.size().max(Vec2::ZERO);
    let metrics =
        presentation_metrics_at_zoom(inner_size.x, paper_width, base_font_size, zoom_percent);
    let geometry = page_scroll_geometry(inner_size.x, metrics.page_width);
    if !metrics.scale.is_finite() || metrics.scale <= 0.0 {
        return None;
    }
    let mut page_origins = Vec::with_capacity(page_count);
    let mut page_heights = Vec::with_capacity(page_count);
    let mut page_strides = Vec::with_capacity(page_count);
    let mut next_page_top = SCRIPT_VIEW_TOP_PAGE_EDGE_PADDING;
    let mut content_height =
        SCRIPT_VIEW_TOP_PAGE_EDGE_PADDING + SCRIPT_VIEW_BOTTOM_PAGE_EDGE_PADDING;
    let mut target_policy = None;
    for (page_index, (content_top, content_page_height)) in page_content_bounds.enumerate() {
        let policy = presented_page_policy(
            mode,
            paper_height,
            content_top,
            content_page_height,
            metrics.scale,
            vertical_item_spacing,
        );
        if !policy.page_height.is_finite()
            || policy.page_height <= 0.0
            || !policy.document_y_offset.is_finite()
            || !policy.explicit_gap.is_finite()
            || !policy.vertical_item_spacing.is_finite()
        {
            return None;
        }
        if page_index == anchor.page_index {
            target_policy = Some((policy, content_top, content_page_height));
        }
        let page_stride = policy.page_height + policy.explicit_gap + policy.vertical_item_spacing;
        if !page_stride.is_finite() || page_stride <= 0.0 {
            return None;
        }
        page_origins.push(next_page_top);
        page_heights.push(policy.page_height);
        page_strides.push(page_stride);
        next_page_top += page_stride;
        content_height += page_stride;
    }
    let (target_policy, target_content_top, target_content_height) = target_policy?;
    let content_size = Vec2::new(geometry.content_width, content_height);
    if !content_size.x.is_finite() || !content_size.y.is_finite() {
        return None;
    }
    let target_document_y = if mode == ScriptViewMode::Speed {
        anchor.page_local_document_point.y.clamp(
            target_content_top,
            target_content_top + target_content_height,
        )
    } else {
        anchor.page_local_document_point.y.clamp(0.0, paper_height)
    };
    let target_presented_y = target_document_y - target_policy.document_y_offset;
    let content_target = outer_rect.min
        + Vec2::new(geometry.leading_padding, page_origins[anchor.page_index])
        + Vec2::new(anchor.page_local_document_point.x, target_presented_y) * metrics.scale
        + anchor.outside_page_offset_points;
    let viewport_center = outer_rect.min + inner_size * 0.5;
    let requested_offset = content_target - viewport_center;
    let max_offset = (content_size - inner_size).max(Vec2::ZERO);
    (requested_offset.x.is_finite() && requested_offset.y.is_finite()).then(|| {
        let scroll_offset = Vec2::new(
            requested_offset.x.clamp(0.0, max_offset.x),
            requested_offset.y.clamp(0.0, max_offset.y),
        );
        PrepaintZoomPlan {
            page_origins,
            page_heights,
            page_strides,
            content_size,
            scroll_offset,
        }
    })
}

pub(crate) const MIN_ZOOM_PERCENT: u16 = 75;
pub(crate) const MAX_ZOOM_PERCENT: u16 = 300;
pub(crate) const ZOOM_PRESETS: [u16; 9] = [75, 90, 100, 125, 150, 175, 200, 250, 300];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ZoomPolicy {
    pub(crate) min: u16,
    pub(crate) max: u16,
    pub(crate) label: &'static str,
}

impl ZoomPolicy {
    pub(crate) const PAGE: Self = Self {
        min: MIN_ZOOM_PERCENT,
        max: MAX_ZOOM_PERCENT,
        label: "Page zoom",
    };
    pub(crate) const BEAT: Self = Self {
        min: 5,
        max: MAX_ZOOM_PERCENT,
        label: "Beat Board zoom",
    };

    pub(crate) fn normalize(self, value: f64) -> u16 {
        if !value.is_finite() {
            return 100;
        }
        value
            .round()
            .clamp(f64::from(self.min), f64::from(self.max)) as u16
    }

    pub(crate) fn after_factor(self, current: f64, factor: f32) -> Option<f64> {
        if !current.is_finite() || !factor.is_finite() || factor <= 0.0 {
            return None;
        }
        Some((current * f64::from(factor)).clamp(f64::from(self.min), f64::from(self.max)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisiblePage {
    Available { one_based: usize, total: usize },
    Unavailable,
}

impl VisiblePage {
    pub(crate) fn label(self) -> String {
        match self {
            Self::Available { one_based, total } => format!("{one_based} of {total}"),
            Self::Unavailable => "Page unavailable".to_owned(),
        }
    }
}

fn valid_rect(rect: Rect) -> bool {
    let min = rect.min;
    let max = rect.max;
    min.x.is_finite()
        && min.y.is_finite()
        && max.x.is_finite()
        && max.y.is_finite()
        && max.x > min.x
        && max.y > min.y
}

fn select_visible_page(pages: &[PresentedPage], clip: Rect) -> VisiblePage {
    if pages.is_empty() || !valid_rect(clip) || pages.iter().any(|page| !valid_rect(page.rect)) {
        return VisiblePage::Unavailable;
    }

    let clip_top = clip.top();
    let clip_bottom = clip.bottom();
    let mut best_index = 0;
    let mut best_overlap = 0.0_f32;

    for (index, page) in pages.iter().enumerate() {
        let page = page.rect;
        let overlap = (page.bottom().min(clip_bottom) - page.top().max(clip_top)).max(0.0);
        if overlap > best_overlap {
            best_overlap = overlap;
            best_index = index;
        }
    }

    if best_overlap == 0.0 {
        let distance = |page: &PresentedPage| {
            let page = page.rect;
            if clip_bottom < page.top() {
                page.top() - clip_bottom
            } else if clip_top > page.bottom() {
                clip_top - page.bottom()
            } else {
                0.0
            }
        };
        let mut nearest = f32::INFINITY;
        for (index, page) in pages.iter().enumerate() {
            let candidate = distance(page);
            if candidate < nearest {
                nearest = candidate;
                best_index = index;
            }
        }
    }

    match best_index.checked_add(1) {
        Some(one_based) => VisiblePage::Available {
            one_based,
            total: pages.len(),
        },
        None => VisiblePage::Unavailable,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PresentedPage {
    pub(crate) rect: Rect,
    pub(crate) document_y_offset: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct GeometrySnapshot {
    published_frame: u64,
    layout_revision: u64,
    viewport_rect: Rect,
    scale: f32,
    pages: Vec<PresentedPage>,
    clip: Rect,
    scroll_offset: Vec2,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ViewportCenterAnchor {
    pub(crate) page_index: usize,
    pub(crate) page_local_document_point: Vec2,
    pub(crate) outside_page_offset_points: Vec2,
    viewport_center: Pos2,
}

#[derive(Debug, Default)]
pub(crate) struct ViewportPageTracker {
    published: Option<GeometrySnapshot>,
    last_valid: Option<VisiblePage>,
    repaint_after_publish: bool,
}

impl ViewportPageTracker {
    pub(crate) fn capture_center_anchor(
        &self,
        frame: u64,
        layout_revision: u64,
        viewport_rect: Rect,
        scale: f32,
    ) -> Option<ViewportCenterAnchor> {
        let snapshot = self.published.as_ref()?;
        let age = frame.checked_sub(snapshot.published_frame)?;
        if age > 1
            || snapshot.layout_revision != layout_revision
            || snapshot.viewport_rect != viewport_rect
            || !scale.is_finite()
            || scale <= 0.0
            || (snapshot.scale - scale).abs() > f32::EPSILON
            || !valid_geometry_rect(snapshot.clip)
            || snapshot.pages.is_empty()
            || snapshot
                .pages
                .iter()
                .any(|page| !page.document_y_offset.is_finite())
            || !snapshot.scroll_offset.x.is_finite()
            || !snapshot.scroll_offset.y.is_finite()
            || snapshot.scroll_offset.x < 0.0
            || snapshot.scroll_offset.y < 0.0
            || snapshot
                .pages
                .iter()
                .any(|page| !valid_geometry_rect(page.rect))
        {
            return None;
        }

        let viewport_center = snapshot.clip.center();
        let content_point = viewport_center + snapshot.scroll_offset;
        // egui 0.29 lays out ScrollArea children from `inner_rect.min - offset`,
        // so allocated rectangles move with the viewport. Normalize them into
        // content coordinates before comparing with the offset-adjusted center.
        let (page_index, page_rect) = snapshot
            .pages
            .iter()
            .enumerate()
            .map(|(index, page)| (index, page.rect.translate(snapshot.scroll_offset)))
            .find(|(_, rect)| rect.contains(content_point))
            .or_else(|| {
                snapshot
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(index, page)| (index, page.rect.translate(snapshot.scroll_offset)))
                    .min_by(|(_, left), (_, right)| {
                        distance_squared_to_rect(content_point, *left)
                            .total_cmp(&distance_squared_to_rect(content_point, *right))
                    })
            })?;

        let bounded_point = Pos2::new(
            content_point.x.clamp(page_rect.left(), page_rect.right()),
            content_point.y.clamp(page_rect.top(), page_rect.bottom()),
        );
        let page_document_y_offset = snapshot.pages.get(page_index)?.document_y_offset;
        Some(ViewportCenterAnchor {
            page_index,
            page_local_document_point: Vec2::new(
                (bounded_point.x - page_rect.left()) / scale,
                page_document_y_offset + (bounded_point.y - page_rect.top()) / scale,
            ),
            outside_page_offset_points: (content_point - bounded_point),
            viewport_center,
        })
    }

    pub(crate) fn visible_page(
        &mut self,
        frame: u64,
        layout_revision: u64,
        viewport_rect: Rect,
        scale: f32,
        invalidated: bool,
    ) -> VisiblePage {
        if invalidated {
            self.published = None;
            self.repaint_after_publish = true;
            return self.last_valid.unwrap_or(VisiblePage::Unavailable);
        }
        let Some(snapshot) = self.published.as_ref() else {
            self.repaint_after_publish = true;
            return self.last_valid.unwrap_or(VisiblePage::Unavailable);
        };
        if frame.checked_sub(snapshot.published_frame) != Some(1)
            || snapshot.layout_revision != layout_revision
            || snapshot.viewport_rect != viewport_rect
            || !scale.is_finite()
            || (snapshot.scale - scale).abs() > f32::EPSILON
            || snapshot.pages.is_empty()
            || snapshot
                .pages
                .iter()
                .any(|page| !page.document_y_offset.is_finite())
        {
            self.repaint_after_publish = true;
            return self.last_valid.unwrap_or(VisiblePage::Unavailable);
        }
        let selected = select_visible_page(&snapshot.pages, snapshot.clip);
        if matches!(selected, VisiblePage::Available { .. }) {
            self.last_valid = Some(selected);
            selected
        } else {
            self.repaint_after_publish = true;
            self.last_valid.unwrap_or(VisiblePage::Unavailable)
        }
    }

    // One combined page allocation replaces parallel rectangle/offset vectors.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn publish(
        &mut self,
        frame: u64,
        layout_revision: u64,
        viewport_rect: Rect,
        scale: f32,
        pages: &[PresentedPage],
        clip: Rect,
        scroll_offset: Vec2,
    ) -> bool {
        if pages.iter().any(|page| !page.document_y_offset.is_finite()) {
            self.published = None;
            self.repaint_after_publish = true;
            return true;
        }
        let next = GeometrySnapshot {
            published_frame: frame,
            layout_revision,
            viewport_rect,
            scale,
            pages: pages.to_vec(),
            clip,
            scroll_offset,
        };
        let changed = self.published.as_ref().is_none_or(|old| {
            old.layout_revision != next.layout_revision
                || old.viewport_rect != next.viewport_rect
                || old.scale != next.scale
                || old.pages != next.pages
                || old.clip != next.clip
                || old.scroll_offset != next.scroll_offset
        });
        self.published = Some(next);
        let request_repaint = changed || self.repaint_after_publish;
        self.repaint_after_publish = false;
        request_repaint
    }

    pub(crate) fn invalidate(&mut self) {
        self.published = None;
        self.repaint_after_publish = true;
    }

    pub(crate) fn reset_for_document_replacement(&mut self) {
        self.published = None;
        self.last_valid = None;
        self.repaint_after_publish = true;
    }

    pub(crate) fn clip(&self) -> Option<Rect> {
        self.published.as_ref().map(|snapshot| snapshot.clip)
    }
}

fn valid_geometry_rect(rect: Rect) -> bool {
    rect.min.x.is_finite()
        && rect.min.y.is_finite()
        && rect.max.x.is_finite()
        && rect.max.y.is_finite()
        && rect.width() > 0.0
        && rect.height() > 0.0
}

fn distance_squared_to_rect(point: Pos2, rect: Rect) -> f32 {
    let dx = if point.x < rect.left() {
        rect.left() - point.x
    } else if point.x > rect.right() {
        point.x - rect.right()
    } else {
        0.0
    };
    let dy = if point.y < rect.top() {
        rect.top() - point.y
    } else if point.y > rect.bottom() {
        point.y - rect.bottom()
    } else {
        0.0
    };
    dx * dx + dy * dy
}

const PAGE_VERTICAL_GAP: f32 = 12.0;
pub(super) const NORMAL_VIEW_PAGE_BOTTOM_RULE_WIDTH: f32 = 1.0;
const PAGE_PAINT_OVERSCAN: usize = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PresentedPagePolicy {
    pub(super) page_height: f32,
    pub(super) document_y_offset: f32,
    pub(super) explicit_gap: f32,
    pub(super) vertical_item_spacing: f32,
}

pub(super) fn resolve_presentation_mode(
    surface: EditorSurface,
    body_mode: impl FnOnce() -> ScriptViewMode,
) -> ScriptViewMode {
    match surface {
        EditorSurface::Body => body_mode(),
        EditorSurface::TitlePage => ScriptViewMode::Page,
    }
}

pub(super) fn presented_page_policy(
    mode: ScriptViewMode,
    paper_height: f32,
    content_top: f32,
    content_height: f32,
    scale: f32,
    vertical_item_spacing: f32,
) -> PresentedPagePolicy {
    let document_y_offset = match mode {
        ScriptViewMode::Speed => content_top,
        ScriptViewMode::Normal | ScriptViewMode::Page => 0.0,
    };
    let speed_view = mode == ScriptViewMode::Speed;
    PresentedPagePolicy {
        page_height: if speed_view {
            content_height * scale
        } else {
            paper_height * scale
        },
        document_y_offset,
        explicit_gap: if speed_view { 0.0 } else { PAGE_VERTICAL_GAP },
        vertical_item_spacing: if speed_view {
            0.0
        } else {
            vertical_item_spacing
        },
    }
}

pub(super) fn page_chrome_visible(mode: ScriptViewMode) -> bool {
    mode == ScriptViewMode::Page
}

pub(super) fn normal_view_page_bottom_rule_visible(
    mode: ScriptViewMode,
    page_index: usize,
    page_count: usize,
) -> bool {
    mode == ScriptViewMode::Normal && page_index < page_count.saturating_sub(1)
}

pub(super) fn normal_view_page_bottom_rule_geometry(page_rect: egui::Rect) -> [egui::Pos2; 2] {
    [
        egui::pos2(page_rect.left(), page_rect.bottom()),
        egui::pos2(page_rect.right(), page_rect.bottom()),
    ]
}

pub(super) fn script_view_backdrop(
    mode: ScriptViewMode,
    palette: theme::ScriptWorkspacePalette,
) -> Color32 {
    match mode {
        ScriptViewMode::Page => palette.background,
        ScriptViewMode::Normal | ScriptViewMode::Speed => palette.page.paper,
    }
}

pub(super) fn document_y_to_screen(page: PresentedPage, document_y: f32, scale: f32) -> f32 {
    page.rect.top() + (document_y - page.document_y_offset) * scale
}

pub(super) fn screen_y_to_document(page: PresentedPage, screen_y: f32, scale: f32) -> f32 {
    page.document_y_offset + (screen_y - page.rect.top()) / scale
}

pub(super) fn page_local_screen_origin(page: PresentedPage, scale: f32) -> egui::Pos2 {
    egui::pos2(page.rect.left(), document_y_to_screen(page, 0.0, scale))
}

pub(super) fn viewport_paint_page_range(
    pages: &[PresentedPage],
    editor_clip: egui::Rect,
) -> Option<(usize, usize)> {
    let mut first_visible = None;
    let mut last_visible = None;
    for (page_index, page) in pages.iter().enumerate() {
        if page.rect.intersects(editor_clip) {
            first_visible.get_or_insert(page_index);
            last_visible = Some(page_index);
        }
    }
    let first_visible = first_visible?;
    let last_visible = last_visible?;
    Some((
        first_visible.saturating_sub(PAGE_PAINT_OVERSCAN),
        last_visible
            .saturating_add(PAGE_PAINT_OVERSCAN)
            .min(pages.len().saturating_sub(1)),
    ))
}

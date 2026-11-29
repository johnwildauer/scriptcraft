//! Ordinary sequential speech pagination. This module consumes already
//! prepared canonical lines and keeps every generated row outside source lines.

use crate::{
    cache::PreparedBodyParagraph,
    geometry::{
        self, FixedRect, GeneratedContentKind, GeneratedRow, GeneratedSourceOwner,
        GeneratedVisualOrder, LayoutError, LayoutPage, LayoutLine, MeasuredGeneratedText,
        MeasuredTextLine, ScreenplayLayout,
    },
    inputs::{self, EffectiveParagraph},
    paginate,
};
use scriptcraft_model::{
    formatting::FixedPoint,
    Project, StableId,
};
use std::sync::Arc;

pub(crate) struct PreparedSpeechParagraph {
    pub(crate) element: usize,
    pub(crate) paragraph: EffectiveParagraph,
    pub(crate) prepared: Arc<PreparedBodyParagraph>,
}

enum FlowItem {
    Source {
        line: LayoutLine,
        element: usize,
        dialogue: bool,
        gap_before: FixedPoint,
        hard_start: bool,
    },
    Generated {
        kind: GeneratedContentKind,
        source_owner: GeneratedSourceOwner,
        visual_order: GeneratedVisualOrder,
        text: Arc<str>,
        line: MeasuredTextLine,
    },
}

impl FlowItem {
    fn metrics(&self) -> crate::geometry::LineVerticalMetrics {
        match self {
            Self::Source { line, .. } => line.vertical_metrics,
            Self::Generated { line, .. } => line.vertical_metrics,
        }
    }

    fn dialogue(&self) -> bool {
        matches!(self, Self::Source { dialogue: true, .. })
    }

    fn source_display_text(&self) -> Option<&str> {
        match self {
            Self::Source { line, .. } => Some(&line.display_text),
            Self::Generated { .. } => None,
        }
    }

    fn hard_start(&self) -> bool {
        matches!(self, Self::Source { hard_start: true, .. })
    }

    fn gap_before(&self) -> FixedPoint {
        match self {
            Self::Source { gap_before, .. } => *gap_before,
            Self::Generated { .. } => FixedPoint::default(),
        }
    }
}

struct MarkerRows {
    bottom: Option<GeneratedRow>,
    top: Option<GeneratedRow>,
}

/// Keeps a speech or remainder whole when it fits this page; otherwise selects
/// a legal source-line fragment and reserves both sides of each marked break.
pub(crate) fn place_speech(
    layout: &mut ScreenplayLayout,
    project: &Project,
    cue_owner: &StableId,
    dialogue_member_ids: &[StableId],
    paragraphs: Vec<PreparedSpeechParagraph>,
    diagnostics: &mut Option<&mut crate::LayoutBuildDiagnostics>,
) -> Result<(), LayoutError> {
    if paragraphs.is_empty() {
        return Ok(());
    }
    let cue_id = cue_owner.clone();
    let dialogue_members = dialogue_member_ids
        .iter()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut items = Vec::new();
    let mut cue_paragraph = paragraphs[0].paragraph;
    let mut seen_dialogue = false;
    let mut promoted_page_start = false;
    for prepared in &paragraphs {
        let owner = project.elements[prepared.element].as_element();
        let is_dialogue = dialogue_members.contains(&owner.id);
        if owner.id == cue_id {
            cue_paragraph = prepared.paragraph;
        }
        for (line_index, line) in prepared.prepared.lines.iter().enumerate() {
            items.push(FlowItem::Source {
                line: line.clone(),
                element: prepared.element,
                dialogue: is_dialogue,
                gap_before: if line_index == 0 {
                    prepared.paragraph.space_before
                } else {
                    FixedPoint::default()
                },
                hard_start: line_index == 0
                    && prepared.paragraph.starts_new_page
                    && seen_dialogue,
            });
            if line_index == 0
                && prepared.paragraph.starts_new_page
                && !seen_dialogue
            {
                promoted_page_start = true;
            }
        }
        seen_dialogue |= is_dialogue && !prepared.prepared.lines.is_empty();
        for row in prepared.prepared.generated_rows.iter() {
            for line in row.measured.lines.iter() {
                items.push(FlowItem::Generated {
                    kind: row.kind,
                    source_owner: row.source_owner.clone(),
                    visual_order: row.visual_order,
                    text: Arc::clone(&row.measured.text),
                    line: line.clone(),
                });
            }
        }
    }
    if items.is_empty() {
        return Ok(());
    }

    let cue_key = project.elements[paragraphs[0].element]
        .as_element()
        .element_type();
    let settings = project.dialogue_continuation();
    let mut marker_paragraph = cue_paragraph;
    marker_paragraph.space_before = FixedPoint::default();
    marker_paragraph.starts_new_page = false;
    let marker_owner = GeneratedSourceOwner { id: cue_id };
    let bottom = settings.dialogue_bottom_marker_text();
    let top = settings.dialogue_top_marker_text();
    let marker_style = if bottom.is_some() || top.is_some() {
        Some(inputs::resolve_effective_marker_text_style(
            project,
            &cue_key,
            &layout.layout_environment,
        )?)
    } else {
        None
    };
    let rows = MarkerRows {
        bottom: prepare_marker_row(
            bottom.as_deref(),
            marker_paragraph,
            marker_style.as_ref(),
            &layout.layout_environment,
        )?
            .map(|measured| GeneratedRow {
                kind: GeneratedContentKind::DialogueBottomMarker,
                source_owner: marker_owner.clone(),
                visual_order: GeneratedVisualOrder(0),
                measured,
            }),
        top: prepare_marker_row(
            top.as_deref(),
            marker_paragraph,
            marker_style.as_ref(),
            &layout.layout_environment,
        )?
            .map(|measured| GeneratedRow {
                kind: GeneratedContentKind::DialogueTopMarker,
                source_owner: marker_owner,
                visual_order: GeneratedVisualOrder(0),
                measured,
            }),
    };

    ensure_body_page(layout);
    if (promoted_page_start || items[0].hard_start())
        && layout.pages.last().is_some_and(page_has_content)
    {
        layout.pages.push(layout.new_page(false));
    }
    let has_hard_start = items.iter().skip(1).any(FlowItem::hard_start);
    if !has_hard_start && fits_items(layout, &items, 0, items.len(), false, None, None) {
        place_items(layout, &items, 0, items.len(), diagnostics.as_deref_mut());
        return Ok(());
    }
    let mut cursor = 0usize;
    let mut continued = false;
    let mut prior_dialogue = false;
    while cursor < items.len() {
        ensure_body_page(layout);
        if items[cursor].hard_start()
            && layout.pages.last().is_some_and(page_has_content)
        {
            layout.pages.push(layout.new_page(false));
        }

        let page_has_prior_content = layout.pages.last().is_some_and(page_has_content);
        let top_row = continued.then_some(rows.top.as_ref()).flatten();
        let active_hard_start = items
            .iter()
            .enumerate()
            .skip(cursor.saturating_add(1))
            .find_map(|(index, item)| {
                (item.hard_start()
                    && (prior_dialogue || items[cursor..index].iter().any(FlowItem::dialogue)))
                .then_some(index)
            });
        if active_hard_start.is_none()
            && fits_items(layout, &items, cursor, items.len(), continued, top_row, None)
        {
            if continued {
                if let Some(row) = rows.top.as_ref() {
                    place_marker_row(layout, row);
                }
            }
            place_items(layout, &items, cursor, items.len(), diagnostics.as_deref_mut());
            cursor = items.len();
            continue;
        }
        let forced_end = active_hard_start;
        let mut legal = Vec::new();
        let scan_end = forced_end.unwrap_or(items.len());
        for end in cursor.saturating_add(1)..=scan_end {
            let previous_dialogue = items[end - 1].dialogue();
            let future_dialogue = items[end..].iter().any(FlowItem::dialogue);
            let dialogue_lines = items[cursor..end]
                .iter()
                .filter(|item| item.dialogue())
                .count();
            if previous_dialogue
                && (prior_dialogue || dialogue_lines > 0)
                && future_dialogue
            {
                legal.push((end, dialogue_lines, is_sentence_boundary(&items[end - 1])));
            }
        }

        let preferred = select_fitting_boundary(&legal, 2, |end| {
            fits_items(layout, &items, cursor, end, continued, top_row, rows.bottom.as_ref())
                && fresh_continuation_preferred(
                    layout,
                    &items,
                    end,
                    rows.top.as_ref(),
                    rows.bottom.as_ref(),
                )
        });
        let current_two_line = preferred.or_else(|| {
            select_fitting_boundary(&legal, 2, |end| {
                fits_items(layout, &items, cursor, end, continued, top_row, rows.bottom.as_ref())
                    && fresh_continuation_fits(
                        layout,
                        &items,
                        end,
                        rows.top.as_ref(),
                        rows.bottom.as_ref(),
                        2,
                    )
            })
        });
        let chosen = current_two_line.or_else(|| {
            (!page_has_prior_content).then(|| {
                select_fitting_boundary(&legal, 1, |end| {
                    fits_items(layout, &items, cursor, end, continued, top_row, rows.bottom.as_ref())
                        && fresh_continuation_fits(
                            layout,
                            &items,
                            end,
                            rows.top.as_ref(),
                            rows.bottom.as_ref(),
                            1,
                        )
                })
            })
            .flatten()
        });

        if let Some((end, _, _)) = chosen {
            let is_hard = forced_end == Some(end);
            let can_mark = !is_hard || (prior_dialogue || items[cursor..end].iter().any(FlowItem::dialogue));
            let place_top = continued && can_mark;
            if place_top {
                if let Some(row) = rows.top.as_ref() {
                    place_marker_row(layout, row);
                }
            }
            place_items(layout, &items, cursor, end, diagnostics.as_deref_mut());
            if can_mark {
                if let Some(row) = rows.bottom.as_ref() {
                    place_marker_row(layout, row);
                }
            }
            prior_dialogue |= items[cursor..end].iter().any(FlowItem::dialogue);
            cursor = end;
            continued = can_mark;
            if cursor < items.len() {
                layout.pages.push(layout.new_page(false));
            }
            continue;
        }

        if page_has_prior_content {
            layout.pages.push(layout.new_page(false));
            continue;
        }

        // On an otherwise empty page, marker reservation may be the only
        // obstruction. Suppress both rows for this break and consume at least
        // one prepared visual line, preserving bounded forward progress.
        let unmarked_complete = fits_items(
            layout,
            &items,
            cursor,
            items.len(),
            false,
            None,
            None,
        );
        let unmarked = select_fitting_boundary(&legal, 1, |end| {
            fits_items(layout, &items, cursor, end, false, None, None)
        });
        let marker_blocked = (unmarked_complete || unmarked.is_some())
            && (continued || rows.bottom.is_some() || rows.top.is_some());
        let mut end = if unmarked_complete {
            items.len()
        } else {
            unmarked.map_or_else(
            || {
                items
                    .iter()
                    .enumerate()
                    .skip(cursor)
                    .find_map(|(index, item)| item.dialogue().then_some(index.saturating_add(1)))
                    .unwrap_or_else(|| cursor.saturating_add(1).min(items.len()))
            },
            |(end, _, _)| end,
            )
        };
        if let Some(forced_end) = forced_end.filter(|end| *end > cursor) {
            end = end.min(forced_end);
        }
        let suppressed_markers = marker_blocked;
        continued = false;
        if suppressed_markers {
            if let Some(diagnostics) = diagnostics.as_deref_mut() {
                diagnostics.speech_marker_limitations =
                    diagnostics.speech_marker_limitations.saturating_add(1);
            }
        }
        place_items(layout, &items, cursor, end, diagnostics.as_deref_mut());
        prior_dialogue |= items[cursor..end].iter().any(FlowItem::dialogue);
        cursor = end;
        if cursor < items.len() {
            layout.pages.push(layout.new_page(false));
        }
    }
    Ok(())
}

fn select_fitting_boundary<F>(
    legal: &[(usize, usize, bool)],
    minimum_dialogue_lines: usize,
    mut fits: F,
) -> Option<(usize, usize, bool)>
where
    F: FnMut(usize) -> bool,
{
    let viable = legal
        .iter()
        .copied()
        .filter(|(_, dialogue_lines, _)| *dialogue_lines >= minimum_dialogue_lines)
        .filter(|(end, _, _)| fits(*end))
        .collect::<Vec<_>>();
    viable
        .iter()
        .copied()
        .filter(|(_, _, sentence_end)| *sentence_end)
        .max_by_key(|(end, _, _)| *end)
        .or_else(|| viable.into_iter().max_by_key(|(end, _, _)| *end))
}

/// Checks that an incoming marker can be followed by a complete remainder or
/// by a legal preferred source prefix with its own outgoing marker. If that
/// tier cannot fit, the one-line tier is considered only on a fresh page.
fn fresh_continuation_fits(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    top_row: Option<&GeneratedRow>,
    bottom_row: Option<&GeneratedRow>,
    minimum_dialogue_lines: usize,
) -> bool {
    if start >= items.len() {
        return true;
    }
    let page_top = FixedPoint::from_points(i64::from(layout.inputs.margin_top));
    if items[start..].iter().all(|item| !item.hard_start())
        && fits_fresh_items(layout, items, start, items.len(), page_top, top_row, None)
    {
        return true;
    }

    let scan_end = items
        .iter()
        .enumerate()
        .skip(start.saturating_add(1))
        .find_map(|(index, item)| item.hard_start().then_some(index))
        .unwrap_or(items.len());
    fresh_prefix_fits(
        layout,
        items,
        start,
        scan_end,
        page_top,
        top_row,
        bottom_row,
        minimum_dialogue_lines,
    ) || (minimum_dialogue_lines > 1
        && fresh_prefix_fits(
            layout,
            items,
            start,
            scan_end,
            page_top,
            top_row,
            bottom_row,
            1,
        ))
}

fn fresh_continuation_preferred(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    top_row: Option<&GeneratedRow>,
    bottom_row: Option<&GeneratedRow>,
) -> bool {
    if start >= items.len() {
        return true;
    }
    let page_top = FixedPoint::from_points(i64::from(layout.inputs.margin_top));
    if items[start..].iter().all(|item| !item.hard_start())
        && fits_fresh_items(layout, items, start, items.len(), page_top, top_row, None)
    {
        return items[start..]
            .iter()
            .filter(|item| item.dialogue())
            .take(2)
            .count()
            >= 2;
    }
    let scan_end = items
        .iter()
        .enumerate()
        .skip(start.saturating_add(1))
        .find_map(|(index, item)| item.hard_start().then_some(index))
        .unwrap_or(items.len());
    fresh_prefix_fits(
        layout,
        items,
        start,
        scan_end,
        page_top,
        top_row,
        bottom_row,
        2,
    )
}

fn fresh_prefix_fits(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    scan_end: usize,
    page_top: FixedPoint,
    top_row: Option<&GeneratedRow>,
    bottom_row: Option<&GeneratedRow>,
    minimum_dialogue_lines: usize,
) -> bool {
    let mut dialogue_lines = 0usize;
    for end in start.saturating_add(1)..=scan_end {
        if items[end - 1].dialogue() {
            dialogue_lines = dialogue_lines.saturating_add(1);
        }
        if dialogue_lines < minimum_dialogue_lines || !items[end - 1].dialogue() {
            continue;
        }
        if items[end..].iter().any(FlowItem::dialogue)
            && fits_fresh_items(layout, items, start, end, page_top, top_row, bottom_row)
        {
            return true;
        }
    }
    false
}

fn fits_fresh_items(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    end: usize,
    mut top: FixedPoint,
    top_row: Option<&GeneratedRow>,
    bottom_row: Option<&GeneratedRow>,
) -> bool {
    let has_top_row = if let Some(row) = top_row {
        if !fits_marker_at(layout, row, top) {
            return false;
        }
        top = advance_row(top, row);
        true
    } else {
        false
    };
    if !fits_items_from(layout, items, start, end, top, has_top_row, has_top_row) {
        return false;
    }
    let end_top = item_end_top(items, start, end, top, has_top_row, has_top_row);
    bottom_row.map_or(true, |row| fits_marker_at(layout, row, end_top))
}

fn is_sentence_boundary(item: &FlowItem) -> bool {
    let Some(text) = item.source_display_text() else {
        return false;
    };
    let mut characters = text.trim_end().chars().collect::<Vec<_>>();
    while characters.last().is_some_and(|character| {
        matches!(character, '\'' | '"' | '’' | '”' | ')' | ']' | '}' | '»' | '›')
    }) {
        characters.pop();
    }
    matches!(characters.last(), Some('.' | '?' | '!'))
}

fn ensure_body_page(layout: &mut ScreenplayLayout) {
    if layout.pages.is_empty() || layout.pages.last().is_some_and(|page| page.title_page) {
        layout.pages.push(layout.new_page(false));
    }
}

fn page_has_content(page: &LayoutPage) -> bool {
    !page.lines.is_empty() || !page.generated_rows.is_empty()
}

fn fits_items(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    end: usize,
    continued: bool,
    top_row: Option<&GeneratedRow>,
    bottom_row: Option<&GeneratedRow>,
) -> bool {
    let Some(page) = layout.pages.last() else {
        return false;
    };
    let mut top = page.next_line_top;
    let has_top_row = continued && top_row.is_some();
    if has_top_row {
        if let Some(row) = top_row {
            if !fits_marker_at(layout, row, top) {
                return false;
            }
            top = advance_row(top, row);
        }
    }
    let has_content = page_has_content(page) || has_top_row;
    let fits = fits_items_from(layout, items, start, end, top, has_content, has_top_row);
    if !fits {
        return false;
    }
    let end_top = item_end_top(items, start, end, top, has_content, has_top_row);
    bottom_row.map_or(true, |row| fits_marker_at(layout, row, end_top))
}

fn fits_items_from(
    layout: &ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    end: usize,
    mut top: FixedPoint,
    mut has_content: bool,
    suppress_first_gap: bool,
) -> bool {
    let bottom = content_bottom(layout);
    for (offset, item) in items[start..end].iter().enumerate() {
        if item.hard_start() && offset > 0 && has_content {
            return false;
        }
        if has_content && !(offset == 0 && suppress_first_gap) {
            top = FixedPoint::from_raw(top.raw().saturating_add(item.gap_before().raw().max(0)));
        }
        let metrics = item.metrics();
        if has_content && geometry::natural_bottom(top, metrics).raw() > bottom.raw() {
            return false;
        }
        top = FixedPoint::from_raw(top.raw().saturating_add(metrics.leading.raw()));
        has_content = true;
    }
    true
}

fn item_end_top(
    items: &[FlowItem],
    start: usize,
    end: usize,
    mut top: FixedPoint,
    mut has_content: bool,
    suppress_first_gap: bool,
) -> FixedPoint {
    for (offset, item) in items[start..end].iter().enumerate() {
        if has_content && !(offset == 0 && suppress_first_gap) {
            top = FixedPoint::from_raw(top.raw().saturating_add(item.gap_before().raw().max(0)));
        }
        top = FixedPoint::from_raw(top.raw().saturating_add(item.metrics().leading.raw()));
        has_content = true;
    }
    top
}

fn fits_marker_at(layout: &ScreenplayLayout, row: &GeneratedRow, mut top: FixedPoint) -> bool {
    let bottom = content_bottom(layout);
    for line in row.measured.lines.iter() {
        if geometry::natural_bottom(top, line.vertical_metrics).raw() > bottom.raw() {
            return false;
        }
        top = FixedPoint::from_raw(top.raw().saturating_add(line.vertical_metrics.leading.raw()));
    }
    true
}

fn content_bottom(layout: &ScreenplayLayout) -> FixedPoint {
    FixedPoint::from_points(i64::from(
        layout.inputs.paper_height.saturating_sub(layout.inputs.margin_bottom),
    ))
}

fn advance_row(mut top: FixedPoint, row: &GeneratedRow) -> FixedPoint {
    for line in row.measured.lines.iter() {
        top = FixedPoint::from_raw(top.raw().saturating_add(line.vertical_metrics.leading.raw()));
    }
    top
}

fn place_items(
    layout: &mut ScreenplayLayout,
    items: &[FlowItem],
    start: usize,
    end: usize,
    mut diagnostics: Option<&mut crate::LayoutBuildDiagnostics>,
) {
    for (offset, item) in items[start..end].iter().enumerate() {
        let Some(page) = layout.pages.last_mut() else { continue };
        let adjacent_to_top_marker = page.generated_rows.last().is_some_and(|row| {
            row.kind == GeneratedContentKind::DialogueTopMarker
        });
        if page_has_content(page) && !(offset == 0 && adjacent_to_top_marker) {
            page.next_line_top = FixedPoint::from_raw(
                page.next_line_top
                    .raw()
                    .saturating_add(item.gap_before().raw().max(0)),
            );
        }
        let page_index = layout.pages.len().saturating_sub(1);
        match item {
            FlowItem::Source { line, element, .. } => {
                let top = layout.pages[page_index].next_line_top;
                let mut placed = paginate::rebase_prepared_line(
                    line,
                    *element,
                    layout.pages[page_index].number,
                    top,
                    diagnostics.as_deref_mut(),
                );
                if geometry::natural_bottom(top, placed.vertical_metrics).raw()
                    > content_bottom(layout).raw()
                {
                    placed.oversized = true;
                }
                let leading = placed.vertical_metrics.leading.raw();
                let page = &mut layout.pages[page_index];
                page.lines.push(placed);
                page.occupied_lines = page.occupied_lines.saturating_add(1);
                page.next_line_top = FixedPoint::from_raw(page.next_line_top.raw().saturating_add(leading));
            }
            FlowItem::Generated { kind, source_owner, visual_order, text, line } => {
                let top = layout.pages[page_index].next_line_top;
                place_generated_line(
                    &mut layout.pages[page_index],
                    *kind,
                    source_owner.clone(),
                    *visual_order,
                    Arc::clone(text),
                    line,
                    top,
                );
            }
        }
    }
}

fn place_marker_row(layout: &mut ScreenplayLayout, row: &GeneratedRow) {
    ensure_body_page(layout);
    let page_index = layout.pages.len().saturating_sub(1);
    let top = layout.pages[page_index].next_line_top;
    let delta = FixedPoint::from_raw(top.raw().saturating_sub(row.measured.bounds.y.raw()));
    let mut measured_lines = row.measured.lines.to_vec();
    for line in &mut measured_lines {
        *line = line.translated_y(delta);
    }
    let height = row.measured.lines.iter().fold(0_i64, |sum, line| {
        sum.saturating_add(line.vertical_metrics.leading.raw())
    });
    let placed = GeneratedRow {
        kind: row.kind,
        source_owner: row.source_owner.clone(),
        visual_order: row.visual_order,
        measured: MeasuredGeneratedText {
            text: Arc::clone(&row.measured.text),
            lines: measured_lines.into(),
            bounds: FixedRect {
                x: row.measured.bounds.x,
                y: top,
                width: row.measured.bounds.width,
                height: FixedPoint::from_raw(height),
            },
        },
    };
    let page = &mut layout.pages[page_index];
    page.occupied_lines = page
        .occupied_lines
        .saturating_add(row.measured.lines.len().min(u32::MAX as usize) as u32);
    page.next_line_top = FixedPoint::from_raw(top.raw().saturating_add(height));
    page.generated_rows.push(placed);
}

fn place_generated_line(
    page: &mut LayoutPage,
    kind: GeneratedContentKind,
    source_owner: GeneratedSourceOwner,
    visual_order: GeneratedVisualOrder,
    text: Arc<str>,
    line: &MeasuredTextLine,
    top: FixedPoint,
) {
    let placed_line = line.translated_y(FixedPoint::from_raw(top.raw().saturating_sub(line.geometry.y.raw())));
    let leading = placed_line.vertical_metrics.leading;
    page.generated_rows.push(GeneratedRow {
        kind,
        source_owner,
        visual_order,
        measured: MeasuredGeneratedText {
            text,
            lines: Arc::from([placed_line.clone()]),
            bounds: FixedRect {
                x: placed_line.paragraph_bounds.x,
                y: top,
                width: placed_line.paragraph_bounds.width,
                height: leading,
            },
        },
    });
    page.occupied_lines = page.occupied_lines.saturating_add(1);
    page.next_line_top = FixedPoint::from_raw(top.raw().saturating_add(leading.raw()));
}

fn prepare_marker_row(
    text: Option<&str>,
    paragraph: EffectiveParagraph,
    style: Option<&scriptcraft_model::typography::EffectiveTextStyle>,
    environment: &crate::inputs::LayoutEnvironment,
) -> Result<Option<MeasuredGeneratedText>, LayoutError> {
    let (Some(text), Some(style)) = (text, style) else {
        return Ok(None);
    };
    crate::prepare_generated_text(text, paragraph, style, environment)
}

//! Script View page, selection, decoration, caret, and IME painting.

use super::{
    alt_dialogue_overlay::{
        paint_controls as paint_alt_controls, AltOverlayAction, AltOverlayGeometry,
    },
    caret::{caret_blink_id, caret_blink_visible, viewport_caret_rect, CaretPresentation},
    invisibles::{paint_overlay as paint_invisibles_overlay, OverlayPaintError},
    note_overlay::{
        highlight_color, highlight_display_range, paint_markers, NoteLineKey, NoteMarkerGeometry,
    },
    zoom_scroll::PresentationMetrics,
    zoom_scroll::{
        document_y_to_screen, normal_view_page_bottom_rule_geometry,
        normal_view_page_bottom_rule_visible, page_chrome_visible, page_local_screen_origin,
        NORMAL_VIEW_PAGE_BOTTOM_RULE_WIDTH,
    },
    ScriptCraftApp,
};
use crate::app::spelling::{source_owner_key, SourceOwnerKey, SpellingField, SpellingSurface};
use crate::{
    presentation::{
        document_font::PreparedDocumentFonts,
        geometry as presentation_geometry,
        span_paint::{neutral_resolved_font, resolve_span_paint, ResolvedSpanPaint},
        spelling_wave,
    },
    views::script::zoom_scroll::PresentedPage,
};
use eframe::egui::{self, Color32, Stroke};
use scriptcraft_commands::{Command, EditorSurface, ScriptViewMode};
use scriptcraft_layout::{
    Caret, FixedRect, GeneratedVisualItemRef, MeasuredTextLine, PositionedStyledSpan,
    ScreenplayLayout,
};
use scriptcraft_model::ScriptNoteRange;
use scriptcraft_session::editing::{Position, Selection};
use std::ops::Range;

const PAGE_BORDER_WIDTH: f32 = 2.5;

#[derive(Clone, Copy)]
struct PageContext<'a> {
    painter: &'a egui::Painter,
    layout: &'a ScreenplayLayout,
    page_index: usize,
    presented_page: PresentedPage,
    metrics: PresentationMetrics,
    palette: crate::chrome::theme::PagePalette,
    surface: EditorSurface,
}

#[derive(Clone, Copy)]
struct LinePaint<'a> {
    line_painter: &'a egui::Painter,
    projection: &'a presentation_geometry::PresentationLine<'a>,
    resolved_paints: &'a [ResolvedSpanPaint],
    projected_decorations: &'a [(Option<egui::Rect>, Option<egui::Rect>)],
    note_highlight: Option<(ScriptNoteRange, Color32)>,
    selection: Option<(usize, usize)>,
    spelling_ranges: &'a [Range<usize>],
    spelling_wave_y: f32,
    page_origin: egui::Pos2,
    line_top_screen: f32,
    line_box_height: f32,
    glyph_clip: egui::Rect,
}

impl ScriptCraftApp {
    fn cached_script_spelling_ranges(
        &self,
        surface: EditorSurface,
        element_index: usize,
        source_range: Range<usize>,
    ) -> Vec<Range<usize>> {
        if !self.spelling.enabled() {
            return Vec::new();
        }
        let key: SourceOwnerKey = match surface {
            EditorSurface::Body => {
                let Some(element) = self.session.project().elements.get(element_index) else {
                    return Vec::new();
                };
                source_owner_key(
                    SpellingSurface::Body,
                    element.as_element().id.as_str(),
                    SpellingField::Body,
                )
            }
            EditorSurface::TitlePage => {
                let Some(paragraph) = self.session.project().title_page.get(element_index) else {
                    return Vec::new();
                };
                source_owner_key(
                    SpellingSurface::TitlePage,
                    paragraph.id.as_str(),
                    SpellingField::Title,
                )
            }
        };
        self.spelling.cached_ranges(key, source_range)
    }

    fn post_typography_diagnostic_once(&mut self, message: &str) {
        let prefix = message
            .split_once(':')
            .map_or(message, |(code, _)| &message[..=code.len()]);
        let already_visible = self
            .diagnostic_message
            .as_ref()
            .is_some_and(|current| current.as_str().starts_with(prefix));
        let already_queued = self.pending_diagnostic_commands.iter().any(|command| {
            matches!(command, Command::UiStatusSet { message: Some(message) }
                if message.as_str().starts_with(prefix))
        });
        if !already_visible && !already_queued {
            self.post_diagnostic(message);
        }
    }

    fn selection_range(
        &self,
        line_start: usize,
        line_end: usize,
        element: usize,
        surface: EditorSurface,
    ) -> Option<(usize, usize)> {
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        let (start, end) = ordered_selection(selection);
        if start.element > element || end.element < element {
            return None;
        }
        let from = if start.element == element {
            start.offset
        } else {
            line_start
        };
        let to = if end.element == element {
            end.offset
        } else {
            line_end
        };
        (from < line_end && to > line_start).then_some((from, to))
    }

    fn selected_display_range(
        span: &PositionedStyledSpan,
        source_selection: Option<(usize, usize)>,
    ) -> Option<(usize, usize)> {
        let (selection_start, selection_end) = source_selection?;
        let mut selected_start = None;
        let mut selected_end = None;
        for segment in span.display_source_map.iter() {
            if selection_start < segment.source_end && selection_end > segment.source_start {
                selected_start = Some(
                    selected_start.map_or(segment.display_start, |current: usize| {
                        current.min(segment.display_start)
                    }),
                );
                selected_end = Some(selected_end.map_or(segment.display_end, |current: usize| {
                    current.max(segment.display_end)
                }));
            }
        }
        selected_start.zip(selected_end)
    }

    fn span_for_caret<'a>(
        line: &'a scriptcraft_layout::LayoutLine,
        offset: usize,
    ) -> Option<&'a PositionedStyledSpan> {
        line.spans
            .iter()
            .find(|span| offset >= span.source.start && offset < span.source.end)
            .or_else(|| {
                line.spans
                    .iter()
                    .rev()
                    .find(|span| offset == span.source.end)
            })
    }

    // Rendering needs these geometry and interaction inputs together; wrapping
    // them in a temporary parameter object would add noise to the paint path.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_page(
        &mut self,
        ui: &mut egui::Ui,
        layout: &ScreenplayLayout,
        page_index: usize,
        presented_page: PresentedPage,
        metrics: PresentationMetrics,
        projections: &[Option<presentation_geometry::PresentationLine<'_>>],
        editor_id: egui::Id,
        caret_page_index: Option<usize>,
        caret_geometry: Option<CaretPresentation>,
        surface: EditorSurface,
        presentation_mode: ScriptViewMode,
        note_markers: &[NoteMarkerGeometry],
        hovered_note_marker: Option<NoteLineKey>,
        alt_controls: &[AltOverlayGeometry],
        hovered_alt_control: Option<AltOverlayAction>,
        editor_clip: egui::Rect,
    ) {
        let page_rect = presented_page.rect;
        let painter = ui.painter_at(page_rect);
        let palette = self.theme_palette.script_workspace.page;
        let show_invisibles = layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
            && self.invisibles_visible_for(surface);
        let note_highlight = (surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor)
            .then(|| {
                self.script_note_workspace
                    .open_note
                    .as_ref()
                    .and_then(|id| self.session.project().script_notes().get(id))
                    .map(|note| {
                        (
                            note.range,
                            highlight_color(note.color_projection(), palette.text),
                        )
                    })
            })
            .flatten();
        let invisibles_color = show_invisibles.then(|| self.invisibles_color());
        Self::paint_page_frame(
            ui,
            &painter,
            page_rect,
            palette,
            presentation_mode,
            page_index,
            layout.pages.len(),
        );
        let ctx = PageContext {
            painter: &painter,
            layout,
            page_index,
            presented_page,
            metrics,
            palette,
            surface,
        };
        Self::paint_group_boundaries(ui, ctx);
        for (line_index, line) in layout.pages[page_index].lines.iter().enumerate() {
            self.paint_line(
                ctx,
                line_index,
                line,
                projections,
                note_highlight,
                invisibles_color,
            );
        }
        self.paint_generated_lines(ctx);
        Self::paint_overlays(
            ctx,
            editor_clip,
            note_markers,
            hovered_note_marker,
            alt_controls,
            hovered_alt_control,
        );
        self.paint_caret(ui, ctx, editor_id, caret_page_index, caret_geometry);
    }

    fn paint_page_frame(
        ui: &egui::Ui,
        painter: &egui::Painter,
        page_rect: egui::Rect,
        palette: crate::chrome::theme::PagePalette,
        presentation_mode: ScriptViewMode,
        page_index: usize,
        page_count: usize,
    ) {
        if page_chrome_visible(presentation_mode) {
            painter.rect_filled(page_rect, 2.0, palette.paper);
            painter.rect_stroke(
                page_rect,
                2.0,
                Stroke::new(PAGE_BORDER_WIDTH, palette.border),
                egui::StrokeKind::Middle,
            );
        }
        if normal_view_page_bottom_rule_visible(presentation_mode, page_index, page_count) {
            let rule_painter = ui.painter().with_clip_rect(ui.clip_rect());
            rule_painter.line_segment(
                normal_view_page_bottom_rule_geometry(page_rect),
                Stroke::new(NORMAL_VIEW_PAGE_BOTTOM_RULE_WIDTH, palette.text),
            );
        }
    }

    fn paint_group_boundaries(ui: &egui::Ui, ctx: PageContext<'_>) {
        let PageContext {
            painter,
            layout,
            page_index,
            presented_page,
            metrics,
            palette,
            surface,
        } = ctx;
        let scale = metrics.scale;
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            if let Some(active_group_id) = layout.active_group_id.as_ref() {
                for boundary in layout
                    .editor_group_boundaries
                    .iter()
                    .filter(|boundary| &boundary.group_id == active_group_id)
                {
                    for (boundary_page, geometry) in [
                        (boundary.upper_page, boundary.upper),
                        (boundary.lower_page, boundary.lower),
                    ] {
                        if boundary_page != page_index {
                            continue;
                        }
                        let (start_x, end_x, y) =
                            boundary_screen_geometry(presented_page, geometry, scale);
                        paint_dotted_boundary(
                            painter,
                            start_x,
                            end_x,
                            y,
                            ui.ctx().pixels_per_point(),
                            palette.dual_dialogue_boundary,
                        );
                    }
                }
            }
        }
    }

    fn paint_line(
        &mut self,
        ctx: PageContext<'_>,
        line_index: usize,
        line: &scriptcraft_layout::LayoutLine,
        projections: &[Option<presentation_geometry::PresentationLine<'_>>],
        note_highlight: Option<(ScriptNoteRange, Color32)>,
        invisibles_color: Option<Color32>,
    ) {
        let PageContext {
            painter,
            layout,
            presented_page,
            metrics,
            palette,
            surface,
            ..
        } = ctx;
        let scale = metrics.scale;
        let page_rect = presented_page.rect;
        let selection =
            self.selection_range(line.source.start, line.source.end, line.element, surface);
        let Some(projection) = projections.get(line_index).and_then(Option::as_ref) else {
            match presentation_geometry::project_line(line, scale) {
                Err(
                    presentation_geometry::PresentationProjectionError::InvalidVerticalGeometry,
                ) => {
                    self.post_typography_diagnostic_once(
                            "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: canonical vertical projection unavailable",
                        );
                }
                Err(
                    presentation_geometry::PresentationProjectionError::InvalidDecorationGeometry,
                ) => {
                    self.post_typography_diagnostic_once(
                            "TYPOGRAPHY_DECORATION_GEOMETRY_INVALID: canonical decoration projection unavailable",
                        );
                }
                _ => self.post_typography_diagnostic_once(
                    "TYPOGRAPHY_PROJECTION_UNAVAILABLE: canonical line projection failed",
                ),
            }
            return;
        };
        debug_assert!(std::ptr::eq(projection.core, line));
        let page_origin = page_local_screen_origin(presented_page, scale);
        let metric_cull_bounds = projection
            .metric_cull_bounds
            .translate(page_origin.to_vec2());
        if !metric_cull_bounds.intersects(painter.clip_rect()) {
            return;
        }
        let glyph_clip = egui::Rect::from_min_max(
            egui::pos2(
                page_origin.x + projection.horizontal_clip_x[0],
                page_rect.top(),
            ),
            egui::pos2(
                page_origin.x + projection.horizontal_clip_x[1],
                page_rect.bottom(),
            ),
        )
        .intersect(painter.clip_rect());
        let line_painter = painter.with_clip_rect(glyph_clip);
        let line_top_screen = page_origin.y + projection.line_box_top;
        let line_box_height = projection.line_box_height;
        let projected_decorations = projection
                .spans
                .iter()
                .map(|projected| {
                    let span = projected.core;
                    if span.underline != span.underline_geometry.is_some()
                        || span.strikethrough != span.strikethrough_geometry.is_some()
                    {
                        return Err(
                            presentation_geometry::PresentationProjectionError::InvalidDecorationGeometry,
                        );
                    }
                    let underline = span
                        .underline_geometry
                        .map(|geometry| {
                            presentation_geometry::project_decoration_rect(
                                projected,
                                geometry,
                                projection.baseline_y,
                                scale,
                            )
                        })
                        .transpose()?;
                    let strikethrough = span
                        .strikethrough_geometry
                        .map(|geometry| {
                            presentation_geometry::project_decoration_rect(
                                projected,
                                geometry,
                                projection.baseline_y,
                                scale,
                            )
                        })
                        .transpose()?;
                    Ok((underline, strikethrough))
                })
                .collect::<Result<Vec<_>, _>>();
        let Ok(projected_decorations) = projected_decorations else {
            self.post_typography_diagnostic_once(
                    "TYPOGRAPHY_DECORATION_GEOMETRY_INVALID: canonical decoration projection unavailable",
                );
            return;
        };
        let Some(prepared_fonts) = self.prepared_document_fonts.clone() else {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_FACE_UNAVAILABLE: prepared font environment missing",
            );
            return;
        };
        let resolved_paints = line
            .spans
            .iter()
            .map(|span| {
                resolve_span_paint(
                    &span.resolved_text_style,
                    span.resolved_text_style.size.to_points_f32() * scale,
                    palette,
                    &prepared_fonts,
                )
            })
            .collect::<Option<Vec<_>>>();
        let Some(resolved_paints) = resolved_paints else {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_FACE_UNAVAILABLE: prepared resolved face missing",
            );
            return;
        };
        let spelling_ranges = if layout.purpose == scriptcraft_layout::LayoutPurpose::Editor {
            self.cached_script_spelling_ranges(
                surface,
                line.element,
                line.source.start..line.source.end,
            )
        } else {
            Vec::new()
        };
        let spelling_wave_y = (page_origin.y + projection.baseline_y
            - line.vertical_metrics.natural_descent.to_points_f32() * scale * 0.5)
            .min(line_top_screen + line_box_height - 1.5);
        if resolved_paints
            .iter()
            .any(|resolved| resolved.unsupported_color)
        {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_COLOR_FALLBACK: unsupported explicit color uses the theme text palette",
            );
        }
        let line_paint = LinePaint {
            line_painter: &line_painter,
            projection,
            resolved_paints: &resolved_paints,
            projected_decorations: &projected_decorations,
            note_highlight,
            selection,
            spelling_ranges: &spelling_ranges,
            spelling_wave_y,
            page_origin,
            line_top_screen,
            line_box_height,
            glyph_clip,
        };
        self.paint_spans(ctx, &line_paint);
        self.paint_line_invisibles(ctx, &line_paint, line, &prepared_fonts, invisibles_color);
    }

    fn paint_spans(&mut self, ctx: PageContext<'_>, line_paint: &LinePaint<'_>) {
        let PageContext {
            painter,
            presented_page,
            palette,
            ..
        } = ctx;
        let page_rect = presented_page.rect;
        let LinePaint {
            line_painter,
            projection,
            resolved_paints,
            projected_decorations,
            note_highlight,
            selection,
            spelling_ranges,
            spelling_wave_y,
            page_origin,
            line_top_screen,
            line_box_height,
            glyph_clip,
        } = *line_paint;
        for ((projected, resolved), (underline_rect, strikethrough_rect)) in projection
            .spans
            .iter()
            .zip(resolved_paints)
            .zip(projected_decorations)
        {
            let span = projected.core;
            let span_origin = egui::pos2(page_rect.left() + projected.origin_x, line_top_screen);
            if let Some((note_range, note_color)) = note_highlight {
                if let Some((from, to)) =
                    highlight_display_range(self.session.project(), note_range, span)
                {
                    let boundaries = &projected.display_boundary_offsets;
                    let start = from.min(boundaries.len().saturating_sub(1));
                    let end = to.min(boundaries.len().saturating_sub(1));
                    let highlight_rect = egui::Rect::from_min_max(
                        egui::pos2(span_origin.x + boundaries[start], line_top_screen),
                        egui::pos2(
                            span_origin.x + boundaries[end],
                            line_top_screen + line_box_height,
                        ),
                    );
                    if highlight_rect.width() > 0.0 && highlight_rect.height() > 0.0 {
                        line_painter.rect_filled(highlight_rect, 0.0, note_color);
                    }
                }
            }
            let selected_display = Self::selected_display_range(span, selection);
            if let Some((from, to)) = selected_display {
                let boundaries = &projected.display_boundary_offsets;
                let start = from.min(boundaries.len().saturating_sub(1));
                let end = to.min(boundaries.len().saturating_sub(1));
                let selected_rect = egui::Rect::from_min_max(
                    egui::pos2(span_origin.x + boundaries[start], line_top_screen),
                    egui::pos2(
                        span_origin.x + boundaries[end],
                        line_top_screen + line_box_height,
                    ),
                );
                if selected_rect.width() > 0.0 {
                    line_painter.rect_filled(selected_rect, 0.0, palette.selection);
                    line_painter.rect_stroke(
                        selected_rect,
                        0.0,
                        Stroke::new(1.0, palette.selection_boundary),
                        egui::StrokeKind::Inside,
                    );
                }
            }

            let galley = match presentation_geometry::canonical_singleline_galley(
                line_painter,
                &span.display_text,
                &resolved.font,
                &projected.display_boundary_offsets,
                resolved.color,
                line_box_height,
                projection.baseline_y - projection.line_box_top,
            ) {
                Ok(galley) => galley,
                Err(presentation_geometry::CanonicalGalleyError::InvalidVerticalGeometry) => {
                    self.post_typography_diagnostic_once(
                            "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: canonical galley vertical geometry was not painted",
                        );
                    continue;
                }
                Err(_) => {
                    self.post_typography_diagnostic_once(
                            "TYPOGRAPHY_GLYPH_TOPOLOGY_UNSUPPORTED: canonical span topology was not painted",
                        );
                    continue;
                }
            };
            if !spelling_ranges.is_empty() {
                spelling_wave::paint_source_ranges(
                    line_painter,
                    spelling_ranges,
                    &span.display_source_map,
                    &projected.display_boundary_offsets,
                    span_origin.x,
                    spelling_wave_y,
                    Color32::from_rgb(220, 45, 55),
                );
            }
            line_painter.galley(span_origin, galley.clone(), resolved.color);
            if let Some((from, to)) = selected_display {
                let boundaries = &projected.display_boundary_offsets;
                let start = from.min(boundaries.len().saturating_sub(1));
                let end = to.min(boundaries.len().saturating_sub(1));
                let selected_rect = egui::Rect::from_min_max(
                    egui::pos2(span_origin.x + boundaries[start], line_top_screen),
                    egui::pos2(
                        span_origin.x + boundaries[end],
                        line_top_screen + line_box_height,
                    ),
                );
                let selected_x_clip = egui::Rect::from_min_max(
                    egui::pos2(selected_rect.left(), glyph_clip.top()),
                    egui::pos2(selected_rect.right(), glyph_clip.bottom()),
                );
                let selected_clip = glyph_clip.intersect(selected_x_clip);
                if selected_rect.width() > 0.0
                    && selected_clip.width() > 0.0
                    && selected_clip.height() > 0.0
                {
                    let selected_galley =
                        presentation_geometry::recolor_galley(&galley, palette.selection_text);
                    painter.with_clip_rect(selected_clip).galley(
                        span_origin,
                        selected_galley,
                        palette.selection_text,
                    );
                }
            }

            for rect in [*underline_rect, *strikethrough_rect].into_iter().flatten() {
                if rect.width() > 0.0 && rect.height() > 0.0 {
                    line_painter.rect_filled(
                        rect.translate(page_origin.to_vec2()),
                        0.0,
                        resolved.color,
                    );
                }
            }
        }
    }

    fn paint_line_invisibles(
        &mut self,
        ctx: PageContext<'_>,
        line_paint: &LinePaint<'_>,
        line: &scriptcraft_layout::LayoutLine,
        prepared_fonts: &PreparedDocumentFonts,
        invisibles_color: Option<Color32>,
    ) {
        let PageContext {
            presented_page,
            metrics,
            surface,
            ..
        } = ctx;
        let LinePaint {
            line_painter,
            projection,
            line_top_screen,
            ..
        } = *line_paint;
        let scale = metrics.scale;
        let page_rect = presented_page.rect;
        if let Some(color) = invisibles_color {
            let paragraph_text = match surface {
                EditorSurface::Body => self
                    .session
                    .project()
                    .elements
                    .get(line.element)
                    .map(|element| element.text.as_str()),
                EditorSurface::TitlePage => self
                    .session
                    .project()
                    .title_page
                    .get(line.element)
                    .map(|paragraph| paragraph.text.as_str()),
            };
            match paint_invisibles_overlay(
                    line_painter,
                    page_rect.left(),
                    line_top_screen,
                    projection,
                    paragraph_text,
                    scale,
                    metrics,
                    color,
                    prepared_fonts,
                ) {
                    Ok(_) => {}
                    Err(OverlayPaintError::MissingNeutralFont) => self
                        .post_typography_diagnostic_once(
                            "TYPOGRAPHY_FACE_UNAVAILABLE: prepared neutral face missing for invisibles",
                        ),
                    Err(OverlayPaintError::InvalidVerticalGeometry) => self
                        .post_typography_diagnostic_once(
                            "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: invisibles baseline projection unavailable",
                        ),
                    Err(OverlayPaintError::UnsupportedGlyphTopology) => self
                        .post_typography_diagnostic_once(
                            "TYPOGRAPHY_GLYPH_TOPOLOGY_UNSUPPORTED: invisibles glyph was not painted",
                        ),
                }
        }
    }

    fn paint_generated_lines(&mut self, ctx: PageContext<'_>) {
        let PageContext {
            painter,
            layout,
            page_index,
            presented_page,
            metrics,
            palette,
            surface,
        } = ctx;
        let scale = metrics.scale;
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            for item in layout.pages[page_index].generated_visual_order() {
                match item {
                    GeneratedVisualItemRef::Inline(fragment) => self.paint_generated_line(
                        painter,
                        presented_page,
                        scale,
                        &fragment.line,
                        palette,
                    ),
                    GeneratedVisualItemRef::Row(row) => {
                        for line in row.measured.lines.iter() {
                            self.paint_generated_line(
                                painter,
                                presented_page,
                                scale,
                                line,
                                palette,
                            );
                        }
                    }
                }
            }
        }
    }

    fn paint_overlays(
        ctx: PageContext<'_>,
        editor_clip: egui::Rect,
        note_markers: &[NoteMarkerGeometry],
        hovered_note_marker: Option<NoteLineKey>,
        alt_controls: &[AltOverlayGeometry],
        hovered_alt_control: Option<AltOverlayAction>,
    ) {
        let PageContext {
            painter,
            layout,
            presented_page,
            metrics,
            palette,
            surface,
            ..
        } = ctx;
        let scale = metrics.scale;
        let page_rect = presented_page.rect;
        if surface == EditorSurface::Body
            && layout.purpose == scriptcraft_layout::LayoutPurpose::Editor
        {
            paint_markers(
                painter,
                page_rect,
                scale,
                palette.paper,
                palette.text,
                note_markers,
                hovered_note_marker,
            );
            paint_alt_controls(
                painter,
                page_rect,
                editor_clip,
                scale,
                palette.subdued_text,
                alt_controls,
                hovered_alt_control,
            );
        }
    }

    fn paint_caret(
        &mut self,
        ui: &egui::Ui,
        ctx: PageContext<'_>,
        editor_id: egui::Id,
        caret_page_index: Option<usize>,
        caret_geometry: Option<CaretPresentation>,
    ) {
        let PageContext {
            painter,
            layout,
            page_index,
            presented_page,
            metrics,
            palette,
            surface,
        } = ctx;
        let scale = metrics.scale;
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        if caret_page_index == Some(page_index) && selection.anchor == selection.focus {
            if let Some(caret_geometry) = caret_geometry {
                let viewport_geometry = viewport_caret_rect(caret_geometry, presented_page, scale);
                let caret_rect = viewport_geometry.visual_rect;
                let canonical_line_rect = viewport_geometry.canonical_line_rect;
                let caret = Caret {
                    element: selection.focus.element,
                    offset: selection.focus.offset,
                };
                let blink_id = caret_blink_id(
                    editor_id,
                    self.session.revision(),
                    caret.clone(),
                    self.view.caret_blink_focus_generation,
                );
                let blink_active = self.view.surface_focused;
                if caret_blink_visible(
                    ui.ctx(),
                    blink_id,
                    blink_active,
                    true,
                    self.view.caret_blink_reset_time,
                ) {
                    if let Some(clip) = viewport_geometry.clip {
                        painter
                            .with_clip_rect(clip)
                            .rect_filled(caret_rect, 0.0, palette.caret);
                    } else {
                        painter.rect_filled(caret_rect, 0.0, palette.caret);
                    }
                }
                if !self.view.ime_preedit.is_empty() {
                    let caret_line = layout.pages[page_index].lines.iter().find(|line| {
                        line.element == caret.element
                            && caret.offset >= line.source.start
                            && caret.offset <= line.source.end
                    });
                    let ime_baseline_offset = caret_line
                        .map(|line| {
                            line.baseline_y().to_points_f32() * scale
                                - line.geometry.y.to_points_f32() * scale
                        })
                        .filter(|offset| offset.is_finite());
                    let caret_span =
                        caret_line.and_then(|line| Self::span_for_caret(line, caret.offset));
                    let prepared = self.prepared_document_fonts.as_ref();
                    let ime_font = caret_span
                        .and_then(|span| {
                            let style = &span.resolved_text_style;
                            prepared.and_then(|prepared| {
                                resolve_span_paint(
                                    style,
                                    style.size.to_points_f32() * scale,
                                    palette,
                                    prepared,
                                )
                            })
                        })
                        .map(|paint| paint.font)
                        .or_else(|| {
                            prepared.and_then(|prepared| {
                                neutral_resolved_font(metrics.font_size * scale, prepared)
                            })
                        });
                    if let Some(ime_font) = ime_font {
                        if let Some(ime_baseline_offset) = ime_baseline_offset {
                            let ime_painter = viewport_geometry.clip.map_or_else(
                                || painter.clone(),
                                |clip| painter.with_clip_rect(clip),
                            );
                            match presentation_geometry::ime_singleline_galley(
                                &ime_painter,
                                &self.view.ime_preedit,
                                &ime_font,
                                palette.ime_text,
                                canonical_line_rect.height(),
                                ime_baseline_offset,
                            ) {
                                Ok(galley) => {
                                    ime_painter.galley(
                                        canonical_line_rect.min,
                                        galley,
                                        palette.ime_text,
                                    );
                                }
                                Err(presentation_geometry::CanonicalGalleyError::InvalidVerticalGeometry) => {
                                    self.post_typography_diagnostic_once(
                                        "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: IME galley vertical geometry was not painted",
                                    );
                                }
                                Err(_) => self.post_typography_diagnostic_once(
                                    "TYPOGRAPHY_IME_TOPOLOGY_UNSUPPORTED: preedit topology was not painted",
                                ),
                            }
                        } else {
                            self.post_typography_diagnostic_once(
                                "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: IME baseline geometry was unavailable",
                            );
                        }
                    } else {
                        self.post_typography_diagnostic_once(
                            "TYPOGRAPHY_IME_FACE_UNAVAILABLE: prepared resolved face missing",
                        );
                    }
                }
            }
        }
    }

    fn paint_generated_line(
        &mut self,
        page_painter: &egui::Painter,
        presented_page: PresentedPage,
        scale: f32,
        line: &MeasuredTextLine,
        palette: crate::chrome::theme::PagePalette,
    ) {
        let projection = match presentation_geometry::project_generated_line(line, scale) {
            Ok(projection) => projection,
            Err(presentation_geometry::PresentationProjectionError::InvalidVerticalGeometry) => {
                self.post_typography_diagnostic_once(
                    "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: generated line projection unavailable",
                );
                return;
            }
            Err(presentation_geometry::PresentationProjectionError::InvalidDecorationGeometry) => {
                self.post_typography_diagnostic_once(
                    "TYPOGRAPHY_DECORATION_GEOMETRY_INVALID: generated decoration projection unavailable",
                );
                return;
            }
            Err(_) => {
                self.post_typography_diagnostic_once(
                    "TYPOGRAPHY_PROJECTION_UNAVAILABLE: generated measured geometry was not painted",
                );
                return;
            }
        };
        let page_origin = page_local_screen_origin(presented_page, scale);
        let page_rect = presented_page.rect;
        let metric_cull_bounds = projection
            .metric_cull_bounds
            .translate(page_origin.to_vec2());
        if !metric_cull_bounds.intersects(page_painter.clip_rect()) {
            return;
        }
        let glyph_clip = egui::Rect::from_min_max(
            egui::pos2(
                page_origin.x + projection.horizontal_clip_x[0],
                page_rect.top(),
            ),
            egui::pos2(
                page_origin.x + projection.horizontal_clip_x[1],
                page_rect.bottom(),
            ),
        )
        .intersect(page_painter.clip_rect());
        let line_painter = page_painter.with_clip_rect(glyph_clip);
        let line_top_screen = page_origin.y + projection.line_box_top;
        let Some(prepared_fonts) = self.prepared_document_fonts.clone() else {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_FACE_UNAVAILABLE: prepared font environment missing for generated text",
            );
            return;
        };
        let resolved = projection
            .spans
            .iter()
            .map(|span| {
                resolve_span_paint(
                    &span.core.resolved_text_style,
                    span.core.resolved_text_style.size.to_points_f32() * scale,
                    palette,
                    &prepared_fonts,
                )
            })
            .collect::<Option<Vec<_>>>();
        let Some(resolved) = resolved else {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_FACE_UNAVAILABLE: prepared resolved face missing for generated text",
            );
            return;
        };
        if resolved.iter().any(|paint| paint.unsupported_color) {
            self.post_typography_diagnostic_once(
                "TYPOGRAPHY_COLOR_FALLBACK: generated text uses the theme text palette",
            );
        }
        for (span, resolved) in projection.spans.iter().zip(&resolved) {
            let span_origin = egui::pos2(page_rect.left() + span.origin_x, line_top_screen);
            let galley = match presentation_geometry::canonical_singleline_galley(
                &line_painter,
                &span.core.display_text,
                &resolved.font,
                &span.display_boundary_offsets,
                resolved.color,
                projection.line_box_height,
                projection.baseline_y - projection.line_box_top,
            ) {
                Ok(galley) => galley,
                Err(presentation_geometry::CanonicalGalleyError::InvalidVerticalGeometry) => {
                    self.post_typography_diagnostic_once(
                        "TYPOGRAPHY_VERTICAL_GEOMETRY_INVALID: generated galley baseline was not painted",
                    );
                    continue;
                }
                Err(_) => {
                    self.post_typography_diagnostic_once(
                        "TYPOGRAPHY_GLYPH_TOPOLOGY_UNSUPPORTED: generated glyph topology was not painted",
                    );
                    continue;
                }
            };
            line_painter.galley(span_origin, galley, resolved.color);
            for geometry in [
                span.core.underline_geometry,
                span.core.strikethrough_geometry,
            ]
            .into_iter()
            .flatten()
            {
                let font_top = geometry.font_top.to_points_f32() * scale;
                let font_bottom = geometry.font_bottom.to_points_f32() * scale;
                let decoration = egui::Rect::from_min_max(
                    egui::pos2(span.origin_x, projection.baseline_y - font_top),
                    egui::pos2(
                        span.origin_x + span.advance,
                        projection.baseline_y - font_bottom,
                    ),
                );
                if decoration.width() > 0.0 && decoration.height() > 0.0 {
                    line_painter.rect_filled(
                        decoration.translate(page_origin.to_vec2()),
                        0.0,
                        resolved.color,
                    );
                }
            }
        }
    }
}

fn paint_dotted_boundary(
    painter: &egui::Painter,
    start_x: f32,
    end_x: f32,
    y: f32,
    pixels_per_point: f32,
    color: Color32,
) {
    let physical_pixel = boundary_stroke_width(pixels_per_point);
    for [start, end] in dotted_boundary_segments(start_x, end_x, y, pixels_per_point) {
        painter.line_segment([start, end], Stroke::new(physical_pixel, color));
    }
}

fn boundary_stroke_width(pixels_per_point: f32) -> f32 {
    1.0 / pixels_per_point.max(f32::MIN_POSITIVE)
}

fn boundary_screen_geometry(
    page: PresentedPage,
    geometry: FixedRect,
    scale: f32,
) -> (f32, f32, f32) {
    let start_x = page.rect.left() + geometry.x.to_points_f32() * scale;
    let end_x = start_x + geometry.width.to_points_f32() * scale;
    let y = document_y_to_screen(page, geometry.y.to_points_f32(), scale);
    (start_x, end_x, y)
}

fn dotted_boundary_segments(
    start_x: f32,
    end_x: f32,
    y: f32,
    pixels_per_point: f32,
) -> Vec<[egui::Pos2; 2]> {
    let physical_pixel = 1.0 / pixels_per_point.max(f32::MIN_POSITIVE);
    let dash = physical_pixel * 2.0;
    let gap = physical_pixel * 2.0;
    let mut segments = Vec::new();
    let mut x = start_x;
    while x < end_x {
        let next = (x + dash).min(end_x);
        segments.push([egui::pos2(x, y), egui::pos2(next, y)]);
        x = next + gap;
    }
    segments
}

pub(super) fn ordered_selection(selection: Selection) -> (Position, Position) {
    if (selection.anchor.element, selection.anchor.offset)
        <= (selection.focus.element, selection.focus.offset)
    {
        (selection.anchor, selection.focus)
    } else {
        (selection.focus, selection.anchor)
    }
}

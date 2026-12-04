use crate::chrome::tokens::Tokens;
use crate::stats::aggregate::{civil_from_days, month_name};
use eframe::egui;

pub(crate) struct Bars<'a> {
    pub(crate) values: &'a [f64],
    pub(crate) labels: &'a [String],
    pub(crate) goal: Option<f64>,
    pub(crate) max: f64,
}

fn nice_ceil(max: f64) -> f64 {
    if !max.is_finite() || max <= 0.0 {
        return 1.0;
    }
    let base = 10f64.powf(max.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * base)
        .find(|v| *v >= max)
        .unwrap_or(10.0 * base)
}

fn tick_text(value: f64, nice_max: f64) -> String {
    if nice_max >= 10.0 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

pub(crate) struct HeatMap<'a> {
    pub(crate) first_day: i64,
    pub(crate) levels: &'a [u8],
    pub(crate) today: i64,
    pub(crate) selected: std::ops::Range<i64>,
}

pub(crate) fn heat_map(
    ui: &mut egui::Ui,
    t: &Tokens,
    map: &HeatMap<'_>,
) -> (egui::Response, Option<i64>) {
    const GAP: f32 = 2.0;
    let c = &t.colors;
    let font = t.font(t.text.caption);
    let columns = map.levels.len() / 7;
    let width = ui.available_width();
    let gutter = ui
        .painter()
        .layout_no_wrap("Wed".to_owned(), font.clone(), c.text_weak)
        .size()
        .x
        + t.space.sm;
    let label_height = ui
        .painter()
        .layout_no_wrap("Jan".to_owned(), font.clone(), c.text_weak)
        .size()
        .y;
    let top = label_height + t.space.xs;
    let cell = if columns == 0 {
        6.0
    } else {
        ((width - gutter) / columns as f32 - GAP).clamp(6.0, 14.0)
    };
    let stride = cell + GAP;
    let (response, painter) =
        ui.allocate_painter(egui::vec2(width, top + 7.0 * stride), egui::Sense::click());
    let origin = response.rect.min + egui::vec2(gutter, top);
    let cell_rect = |column: usize, row: usize| {
        egui::Rect::from_min_size(
            origin + egui::vec2(column as f32 * stride, row as f32 * stride),
            egui::vec2(cell, cell),
        )
    };

    for (row, label) in [(1, "Mon"), (3, "Wed"), (5, "Fri")] {
        let y = origin.y + row as f32 * stride + cell / 2.0;
        painter.text(
            egui::pos2(response.rect.left(), y),
            egui::Align2::LEFT_CENTER,
            label,
            font.clone(),
            c.text_weak,
        );
    }

    let month_of = |column: usize| civil_from_days(map.first_day + column as i64 * 7).1;
    for column in 0..columns {
        if column > 0 && month_of(column) == month_of(column - 1) {
            continue;
        }
        painter.text(
            egui::pos2(origin.x + column as f32 * stride, response.rect.top()),
            egui::Align2::LEFT_TOP,
            month_name(month_of(column)),
            font.clone(),
            c.text_weak,
        );
    }

    let outline_selected = map.selected.end - map.selected.start <= 31;
    for column in 0..columns {
        for row in 0..7 {
            let day = map.first_day + (column * 7 + row) as i64;
            if day > map.today {
                continue;
            }
            let rect = cell_rect(column, row);
            let fill = match map.levels[column * 7 + row] {
                0 => c.fill,
                level @ 1..=4 => c
                    .fill
                    .lerp_to_gamma(c.accent, [0.3, 0.55, 0.8, 1.0][usize::from(level) - 1]),
                _ => c.accent,
            };
            let radius = egui::CornerRadius::same(2);
            painter.rect_filled(rect, radius, fill);
            let stroke = if day == map.today {
                Some(c.focus)
            } else if outline_selected && map.selected.contains(&day) {
                Some(c.text)
            } else {
                None
            };
            if let Some(color) = stroke {
                painter.rect_stroke(
                    rect,
                    radius,
                    egui::Stroke::new(t.stroke.thin, color),
                    egui::StrokeKind::Inside,
                );
            }
        }
    }

    let hovered = response.hover_pos().and_then(|p| {
        let rel = p - origin;
        if rel.x < 0.0 || rel.y < 0.0 || rel.x % stride >= cell || rel.y % stride >= cell {
            return None;
        }
        let (column, row) = ((rel.x / stride) as usize, (rel.y / stride) as usize);
        let day = map.first_day + (column * 7 + row) as i64;
        (column < columns && row < 7 && day <= map.today).then_some(day)
    });

    (response, hovered)
}

pub(crate) struct Ridge<'a> {
    pub(crate) slices: &'a [Vec<f64>],
    pub(crate) slice_labels: &'a [String],
    pub(crate) axis_labels: &'a [(f32, String)],
    pub(crate) max: f64,
}

pub(crate) fn ridgeline(
    ui: &mut egui::Ui,
    t: &Tokens,
    height: f32,
    ridge: &Ridge<'_>,
) -> egui::Response {
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let c = &t.colors;
    let rect = response.rect;
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(t.radius.md),
        c.surface_sunken,
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(t.radius.md),
        egui::Stroke::new(t.stroke.thin, c.border),
        egui::StrokeKind::Inside,
    );
    let n = ridge.slices.len();
    if n == 0 {
        return response;
    }
    let painter = painter.with_clip_rect(rect);
    let font = t.font(t.text.caption);

    let label_height = painter
        .layout_no_wrap("0".to_owned(), font.clone(), c.text_weak)
        .size()
        .y;
    let padded = rect.shrink(t.space.md);
    let inner = egui::Rect::from_min_max(
        padded.min,
        egui::pos2(
            padded.right() - 72.0,
            padded.bottom() - label_height - t.space.xs,
        ),
    );
    if inner.width() <= 0.0 || inner.height() <= 0.0 {
        return response;
    }

    let steps = (n - 1).max(1) as f32;
    let dx = inner.width() * 0.18 / steps;
    let dy = inner.height() * 0.55 / steps;
    let w = inner.width() - dx * (n - 1) as f32;
    let h = inner.height() - dy * (n - 1) as f32;
    let max = ridge
        .slices
        .iter()
        .flatten()
        .copied()
        .fold(0.0, f64::max)
        .max(ridge.max);
    let scale = if max <= 0.0 { 1.0 } else { max };

    let origin_of =
        |k: usize| egui::pos2(inner.left() + dx * k as f32, inner.bottom() - dy * k as f32);

    for (k, slice) in ridge.slices.iter().enumerate().rev() {
        let origin = origin_of(k);
        let last = slice.len().saturating_sub(1);
        if last == 0 {
            continue;
        }
        let points: Vec<egui::Pos2> = slice
            .iter()
            .enumerate()
            .map(|(i, &value)| {
                egui::pos2(
                    origin.x + w * i as f32 / last as f32,
                    origin.y - h * (value / scale) as f32,
                )
            })
            .collect();

        let fill = if k == 0 {
            c.surface_sunken.lerp_to_gamma(c.accent, 0.25)
        } else {
            c.surface_sunken
        };
        let mut mesh = egui::Mesh::default();
        for p in &points {
            mesh.colored_vertex(*p, fill);
            mesh.colored_vertex(egui::pos2(p.x, origin.y), fill);
        }
        for i in 0..last as u32 {
            let a = 2 * i;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 1, a + 3, a + 2);
        }
        painter.add(egui::Shape::mesh(mesh));

        painter.line_segment(
            [origin, egui::pos2(origin.x + w, origin.y)],
            egui::Stroke::new(t.stroke.thin, c.border),
        );

        let curve = c
            .accent
            .lerp_to_gamma(c.surface_sunken, 0.8 * k as f32 / n as f32);
        let width = if k == 0 {
            t.stroke.thick
        } else {
            t.stroke.thin
        };
        painter.add(egui::Shape::line(points, egui::Stroke::new(width, curve)));

        let label_step = n.div_ceil(8).max(1);
        if k % label_step != 0 {
            continue;
        }
        if let Some(label) = ridge.slice_labels.get(k).filter(|l| !l.is_empty()) {
            painter.text(
                egui::pos2(origin.x + w + t.space.sm, origin.y),
                egui::Align2::LEFT_CENTER,
                label,
                font.clone(),
                if k == 0 { c.text } else { c.text_weak },
            );
        }
    }

    let origin = origin_of(0);
    for (fraction, label) in ridge.axis_labels {
        painter.text(
            egui::pos2(origin.x + w * fraction, origin.y + t.space.xs),
            egui::Align2::CENTER_TOP,
            label,
            font.clone(),
            c.text_weak,
        );
    }

    response
}

pub(crate) fn bars(
    ui: &mut egui::Ui,
    t: &Tokens,
    height: f32,
    bars: &Bars<'_>,
) -> (egui::Response, Option<usize>) {
    let (response, painter) = ui.allocate_painter(
        egui::vec2(ui.available_width(), height),
        egui::Sense::hover(),
    );
    let c = &t.colors;
    painter.rect_filled(
        response.rect,
        egui::CornerRadius::same(t.radius.md),
        c.surface_sunken,
    );
    painter.rect_stroke(
        response.rect,
        egui::CornerRadius::same(t.radius.md),
        egui::Stroke::new(t.stroke.thin, c.border),
        egui::StrokeKind::Inside,
    );
    let n = bars.values.len();
    if n == 0 {
        return (response, None);
    }

    let max = bars
        .values
        .iter()
        .copied()
        .chain(bars.goal)
        .chain([bars.max])
        .fold(0.0, f64::max);
    let nice_max = nice_ceil(max);

    let font = t.font(t.text.caption);
    let inner = response.rect.shrink(t.space.md);
    let tick_labels: Vec<_> = (0..=4)
        .map(|i| {
            painter.layout_no_wrap(
                tick_text(nice_max * f64::from(i) / 4.0, nice_max),
                font.clone(),
                c.text_weak,
            )
        })
        .collect();
    let gutter = tick_labels.iter().map(|g| g.size().x).fold(0.0, f32::max) + t.space.sm;
    let label_height = tick_labels[0].size().y;
    let plot = egui::Rect::from_min_max(
        inner.min,
        egui::pos2(
            inner.right() - gutter,
            inner.bottom() - label_height - t.space.xs,
        ),
    );
    if plot.width() <= 0.0 || plot.height() <= 0.0 {
        return (response, None);
    }

    let grid = egui::Stroke::new(t.stroke.thin, c.separator);
    for (i, galley) in tick_labels.into_iter().enumerate() {
        let y = plot.bottom() - plot.height() * i as f32 / 4.0;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            grid,
        );
        let pos = egui::pos2(inner.right() - galley.size().x, y - galley.size().y / 2.0);
        painter.galley(pos, galley, c.text_weak);
    }

    let slot = plot.width() / n as f32;
    let hovered = response
        .hover_pos()
        .filter(|p| plot.contains(*p))
        .map(|p| (((p.x - plot.left()) / slot) as usize).min(n - 1));

    let bar_width = (slot * 0.7).max(1.0);
    let corner = egui::CornerRadius {
        nw: 2,
        ne: 2,
        sw: 0,
        se: 0,
    };
    for (i, value) in bars.values.iter().enumerate() {
        let mut bar_height = (value / nice_max) as f32 * plot.height();
        if *value > 0.0 {
            bar_height = bar_height.max(1.0);
        } else {
            bar_height = 0.0;
        }
        let center = plot.left() + slot * (i as f32 + 0.5);
        let rect = egui::Rect::from_min_max(
            egui::pos2(center - bar_width / 2.0, plot.bottom() - bar_height),
            egui::pos2(center + bar_width / 2.0, plot.bottom()),
        );
        let fill = if hovered == Some(i) {
            c.accent_hover
        } else {
            c.accent
        };
        painter.rect_filled(rect, corner, fill);
    }

    for (i, label) in bars
        .labels
        .iter()
        .enumerate()
        .take(n)
        .filter(|(_, l)| !l.is_empty())
    {
        let galley = painter.layout_no_wrap(label.clone(), font.clone(), c.text_weak);
        let half = galley.size().x / 2.0;
        let center = (plot.left() + slot * (i as f32 + 0.5))
            .max(plot.left() + half)
            .min(plot.right() - half);
        painter.galley(
            egui::pos2(center - half, plot.bottom() + t.space.xs),
            galley,
            c.text_weak,
        );
    }

    if let Some(goal) = bars.goal.filter(|g| *g <= nice_max) {
        let y = plot.bottom() - (goal / nice_max) as f32 * plot.height();
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            egui::Stroke::new(t.stroke.thin, c.warning),
        );
    }

    (response, hovered)
}

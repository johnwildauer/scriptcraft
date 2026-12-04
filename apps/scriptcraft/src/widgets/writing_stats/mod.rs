mod charts;

use crate::app::ScriptCraftApp;
use crate::chrome::kit::{self, TextKind};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use crate::presentation::material_font::icons::{ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT};
use crate::settings::STATS_TIMEOUT_CHOICES;
use crate::stats::aggregate::{
    bucket_label, bucket_name, bucketize, chart_value, civil_from_days, daily_totals, day_label,
    format_value, goal_value, heat_levels, hour_label, local_start, month_name, peak_days,
    peak_days_label, peak_hours, peak_hours_label, range_edges, range_title, ridge_slices,
    shift_anchor, streaks, weekday, Metric, Range, DAY, HOUR,
};
use crate::stats::{unix_now, Snapshot, StatsRequest};
use eframe::egui;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const WINDOW_SIZE: [f32; 2] = [760.0, 780.0];
const MIN_WINDOW_SIZE: [f32; 2] = [640.0, 620.0];
const REFRESH: Duration = Duration::from_secs(5);

const METRICS: [Metric; 3] = [Metric::Words, Metric::Pages, Metric::Time];
const RANGES: [Range; 4] = [Range::Day, Range::Week, Range::Month, Range::Year];
const RIDGE_SLICES: usize = 12;
const SCROLL_STEP: f32 = 40.0;

type RidgeKey = (u64, Metric, bool, i64);

#[derive(Debug, Default)]
pub(crate) struct WindowState {
    pub(crate) metric: Metric,
    pub(crate) range: Range,
    pub(crate) anchor_day: Option<i64>,
    pub(crate) ridge: bool,
    pub(crate) hourly: bool,
    pub(crate) focus_hour: Option<i64>,
    pub(crate) scroll: f32,
    pub(crate) ridge_cache: Option<(RidgeKey, Vec<Vec<f64>>)>,
    pub(crate) last_request: Option<std::time::Instant>,
    pub(crate) computed: Option<Computed>,
    pub(crate) goals: Option<[[String; 4]; 3]>,
    pub(crate) goals_invalid: bool,
}

#[derive(Debug)]
pub(crate) struct Computed {
    key: (u64, Metric, Range, i64, i64),
    pub(crate) edges: Vec<i64>,
    pub(crate) buckets: Vec<f64>,
    pub(crate) totals: BTreeMap<i64, f64>,
    pub(crate) streaks: (i64, i64),
    pub(crate) peak_days: Vec<i64>,
    pub(crate) peak_hours: Vec<i64>,
    pub(crate) heat_first_day: i64,
    pub(crate) levels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Intent {
    Close,
    SetTimeout(u32),
    Import,
    Export,
    SetGoal {
        goal_type: i64,
        frequency: i64,
        value: Option<f64>,
    },
}

pub(crate) struct ViewInput<'a> {
    pub(crate) snapshot: &'a Snapshot,
    pub(crate) timeout_minutes: u32,
    pub(crate) notice: Option<&'a str>,
    pub(crate) today: i64,
}

pub(crate) fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("scriptcraft-writing-stats")
}

pub(crate) fn send_close(ctx: &egui::Context) {
    close_viewport(ctx, viewport_id());
}

pub(crate) fn show_if_open(app: &mut ScriptCraftApp, ctx: &egui::Context) {
    let Some(window) = app.writing_stats_window.as_mut() else {
        return;
    };
    if window.last_request.is_none_or(|at| at.elapsed() >= REFRESH) {
        app.writing_stats.store.send(StatsRequest::Snapshot);
        window.last_request = Some(Instant::now());
    }
    ctx.request_repaint_after(REFRESH);

    let focus_requested = std::mem::take(&mut app.writing_stats_focus_requested);
    let tokens = app.tokens.clone();
    let snapshot = Arc::clone(&app.writing_stats.snapshot);
    let notice = app.writing_stats.notice.clone();
    let timeout_minutes = app.settings_store.stats_timeout_minutes();
    let today = (unix_now() + snapshot.gmt_offset).div_euclid(DAY);
    let view = ViewInput {
        snapshot: &snapshot,
        timeout_minutes,
        notice: notice.as_deref(),
        today,
    };
    let (intents, applied) = show_window(
        ctx,
        window,
        &tokens,
        &view,
        focus_requested,
        app.appearance_mode,
        app.appearance_applications
            .get(theme::AppearanceContext::WritingStats),
    );
    app.appearance_applications
        .set(theme::AppearanceContext::WritingStats, applied);

    for intent in intents {
        match intent {
            Intent::Close => {
                send_close(ctx);
                app.appearance_applications
                    .clear(theme::AppearanceContext::WritingStats);
                app.writing_stats_window = None;
            }
            Intent::SetTimeout(minutes) => {
                app.settings_store.set_stats_timeout_minutes(minutes);
            }
            Intent::SetGoal {
                goal_type,
                frequency,
                value,
            } => app.writing_stats.store.send(StatsRequest::SetGoal {
                goal_type,
                frequency,
                value,
                now: unix_now(),
            }),
            Intent::Import => app.stats_import_native(),
            Intent::Export => app.stats_export_native(),
        }
    }
}

pub(crate) fn show_window(
    root_ctx: &egui::Context,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    focus_requested: bool,
    appearance_mode: theme::AppearanceMode,
    applied_appearance: theme::AppliedAppearance,
) -> (Vec<Intent>, theme::AppliedAppearance) {
    let mut intents = Vec::new();
    let mut resulting_appearance = applied_appearance;
    root_ctx.show_viewport_immediate(viewport_id(), viewport_builder(), |viewport_ui, class| {
        if class != egui::ViewportClass::Immediate {
            return;
        }
        let child_ctx = viewport_ui.ctx().clone();
        if focus_requested && child_ctx.input(|input| input.viewport().focused) != Some(true) {
            child_ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let close = child_ctx.input(|input| {
            input.viewport().close_requested() || input.key_pressed(egui::Key::Escape)
        });
        if close {
            intents.push(Intent::Close);
        }
        let native_scale = child_ctx.input(|input| input.viewport().native_pixels_per_point);
        child_ctx.set_zoom_factor(status_bar::ui_zoom_factor(native_scale));
        let (_, appearance, _) =
            theme::configure_appearance(&child_ctx, appearance_mode, applied_appearance);
        resulting_appearance = appearance;
        egui::CentralPanel::default()
            .frame(kit::dialog_frame(t))
            .show(viewport_ui, |ui| content(ui, window, t, view, &mut intents));
    });
    (intents, resulting_appearance)
}

fn content(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    intents: &mut Vec<Intent>,
) {
    if window.goals.is_some() {
        goals_page(ui, window, t, view, intents);
        return;
    }
    kit::text(ui, t, TextKind::Title, "Writing Stats");
    ui.add_space(t.space.md);
    refresh(window, view);
    cards(ui, window, t);
    ui.add_space(t.space.md);
    heat(ui, window, t, view);
    ui.add_space(t.space.md);
    controls(ui, window, t, view);
    refresh(window, view);
    if window.ridge {
        ensure_ridge(window, view);
    }
    ui.add_space(t.space.md);
    total(ui, window, t, view);
    ui.add_space(t.space.md);
    let footer_reserve = t.size.control + t.size.row + 3.0 * t.space.md;
    let chart_height = (ui.available_height() - footer_reserve).max(160.0);
    chart(ui, window, t, view, chart_height);
    ui.add_space(t.space.md);
    if let Some(notice) = view.notice {
        kit::text(ui, t, TextKind::Note, notice);
        ui.add_space(t.space.md);
    }
    footer(ui, window, t, view, intents);
}

fn anchor_of(window: &WindowState, view: &ViewInput<'_>) -> i64 {
    window.anchor_day.unwrap_or(view.today).min(view.today)
}

fn focus_of(window: &WindowState, view: &ViewInput<'_>) -> i64 {
    if !window.hourly {
        return anchor_of(window, view);
    }
    window
        .focus_hour
        .or_else(|| {
            let last = view.snapshot.sessions.last()?;
            Some(local_start(last).div_euclid(HOUR))
        })
        .unwrap_or(view.today * 24 + 12)
        .min(view.today * 24 + 23)
}

fn step_focus(window: &mut WindowState, view: &ViewInput<'_>, step: i64) {
    let focus = focus_of(window, view);
    if window.hourly {
        let hour = (focus + step).min(view.today * 24 + 23);
        window.focus_hour = Some(hour);
        window.anchor_day = Some(hour.div_euclid(24));
    } else {
        window.anchor_day = Some((focus + step).min(view.today));
    }
}

fn ensure_ridge(window: &mut WindowState, view: &ViewInput<'_>) {
    let key = (
        view.snapshot.generation,
        window.metric,
        window.hourly,
        focus_of(window, view),
    );
    if window.ridge_cache.as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let slices = ridge_slices(&view.snapshot.sessions, key.1, key.2, key.3, RIDGE_SLICES);
    window.ridge_cache = Some((key, slices));
}

fn refresh(window: &mut WindowState, view: &ViewInput<'_>) {
    let anchor = anchor_of(window, view);
    let key = (
        view.snapshot.generation,
        window.metric,
        window.range,
        anchor,
        view.today,
    );
    if window.computed.as_ref().is_some_and(|c| c.key == key) {
        return;
    }
    let sessions = &view.snapshot.sessions;
    let edges = range_edges(window.range, anchor);
    let totals = daily_totals(sessions, window.metric);
    let end = (anchor + 182).min(view.today);
    let heat_first_day = end - weekday(end) - 52 * 7;
    window.computed = Some(Computed {
        key,
        buckets: bucketize(sessions, window.metric, &edges),
        edges,
        levels: heat_levels(&totals, heat_first_day, 53 * 7),
        heat_first_day,
        totals,
        streaks: streaks(sessions, view.today),
        peak_days: peak_days(sessions, window.metric),
        peak_hours: peak_hours(sessions, window.metric),
    });
}

fn cards(ui: &mut egui::Ui, window: &WindowState, t: &Tokens) {
    let Some(c) = window.computed.as_ref() else {
        return;
    };
    let plural = |n: i64| format!("{n} {}", if n == 1 { "day" } else { "days" });
    let items = [
        ("CURRENT STREAK", plural(c.streaks.0)),
        ("LONGEST STREAK", plural(c.streaks.1)),
        ("PEAK DAYS", peak_days_label(&c.peak_days)),
        ("PEAK TIMES", peak_hours_label(&c.peak_hours)),
    ];
    ui.columns(4, |columns| {
        for (column, (caption, value)) in columns.iter_mut().zip(&items) {
            kit::well(column, t, |ui| {
                kit::text(ui, t, TextKind::Note, caption);
                kit::text(ui, t, TextKind::Title, value);
            });
        }
    });
}

fn heat(ui: &mut egui::Ui, window: &mut WindowState, t: &Tokens, view: &ViewInput<'_>) {
    let focus = focus_of(window, view);
    let Some(c) = window.computed.as_ref() else {
        return;
    };
    let selected = if window.ridge {
        let day = if window.hourly {
            focus.div_euclid(24)
        } else {
            focus
        };
        day..day + 1
    } else {
        match (c.edges.first(), c.edges.last()) {
            (Some(&first), Some(&last)) => first.div_euclid(DAY)..last.div_euclid(DAY),
            _ => 0..0,
        }
    };
    let (response, hovered) = charts::heat_map(
        ui,
        t,
        &charts::HeatMap {
            first_day: c.heat_first_day,
            levels: &c.levels,
            today: view.today,
            selected,
        },
    );
    let Some(day) = hovered else {
        return;
    };
    let total = c.totals.get(&day).copied().unwrap_or(0.0);
    let text = format!("{}: {}", day_label(day), format_value(window.metric, total));
    if response.clicked() {
        window.anchor_day = Some(day);
        if window.ridge {
            window.focus_hour = Some(day * 24 + 12);
        }
    }
    response.on_hover_text_at_pointer(text);
}

fn controls(ui: &mut egui::Ui, window: &mut WindowState, t: &Tokens, view: &ViewInput<'_>) {
    let anchor = anchor_of(window, view);
    let today_shown =
        window
            .computed
            .as_ref()
            .is_some_and(|c| match (c.edges.first(), c.edges.last()) {
                (Some(&first), Some(&last)) => (first..last).contains(&(view.today * DAY)),
                _ => false,
            });
    ui.horizontal(|ui| {
        let mut metric = METRICS
            .iter()
            .position(|m| *m == window.metric)
            .unwrap_or(0);
        if kit::segmented(
            ui,
            t,
            "Stats metric",
            &["Words", "Pages", "Time"],
            &mut metric,
        )
        .changed()
        {
            window.metric = METRICS[metric];
            ui.ctx().request_repaint();
        }
        let mut ridge = usize::from(window.ridge);
        if kit::segmented(ui, t, "Stats chart", &["Bars", "Ridge"], &mut ridge).changed() {
            window.ridge = ridge == 1;
            ui.ctx().request_repaint();
        }
        if window.ridge {
            let mut hourly = usize::from(window.hourly);
            if kit::segmented(ui, t, "Stats level", &["Days", "Hours"], &mut hourly).changed() {
                window.hourly = hourly == 1;
                ui.ctx().request_repaint();
            }
        } else {
            let mut range = RANGES.iter().position(|r| *r == window.range).unwrap_or(0);
            if kit::segmented(
                ui,
                t,
                "Stats range",
                &["Day", "Week", "Month", "Year"],
                &mut range,
            )
            .changed()
            {
                window.range = RANGES[range];
                ui.ctx().request_repaint();
            }
        }
        if kit::icon_button(ui, t, ICON_CHEVRON_LEFT, "Previous period", false).clicked() {
            if window.ridge {
                step_focus(window, view, -1);
            } else {
                window.anchor_day = Some(shift_anchor(window.range, anchor, -1));
            }
            ui.ctx().request_repaint();
        }
        ui.add_enabled_ui(window.ridge || !today_shown, |ui| {
            if kit::icon_button(ui, t, ICON_CHEVRON_RIGHT, "Next period", false).clicked() {
                if window.ridge {
                    step_focus(window, view, 1);
                } else {
                    window.anchor_day = Some(shift_anchor(window.range, anchor, 1).min(view.today));
                }
                ui.ctx().request_repaint();
            }
        });
    });
}

fn ridge_total(ui: &mut egui::Ui, window: &WindowState, t: &Tokens, view: &ViewInput<'_>) {
    let Some((_, slices)) = window.ridge_cache.as_ref() else {
        return;
    };
    let focus = focus_of(window, view);
    let sum: f64 = slices.first().map_or(0.0, |s| s.iter().sum());
    let title = if window.hourly {
        format!(
            "{}, {} – {}",
            day_label(focus.div_euclid(24)),
            hour_label(focus.rem_euclid(24)),
            hour_label((focus + 1).rem_euclid(24))
        )
    } else {
        day_label(focus)
    };
    kit::text(ui, t, TextKind::Note, "TOTAL");
    kit::text(ui, t, TextKind::Title, &format_value(window.metric, sum));
    kit::text(ui, t, TextKind::Note, &title);
}

fn total(ui: &mut egui::Ui, window: &WindowState, t: &Tokens, view: &ViewInput<'_>) {
    if window.ridge {
        ridge_total(ui, window, t, view);
        return;
    }
    let Some(c) = window.computed.as_ref() else {
        return;
    };
    kit::text(ui, t, TextKind::Note, "TOTAL");
    let sum: f64 = c.buckets.iter().sum();
    kit::text(ui, t, TextKind::Title, &format_value(window.metric, sum));
    if let Some(goal) = goal_value(
        &view.snapshot.goals,
        window.metric,
        frequency_of(window.range),
    ) {
        kit::text(
            ui,
            t,
            TextKind::Note,
            &format!(
                "Goal: {} of {}",
                format_value(window.metric, sum),
                format_value(window.metric, goal)
            ),
        );
    }
    kit::text(
        ui,
        t,
        TextKind::Note,
        &range_title(window.range, anchor_of(window, view)),
    );
}

fn frequency_of(range: Range) -> i64 {
    match range {
        Range::Day => 0,
        Range::Week => 1,
        Range::Month => 2,
        Range::Year => 3,
    }
}

fn ridge_chart(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    chart_height: f32,
) {
    let Some((_, slices)) = window.ridge_cache.as_ref() else {
        ui.allocate_space(egui::vec2(ui.available_width(), chart_height));
        return;
    };
    let (metric, hourly) = (window.metric, window.hourly);
    let focus = focus_of(window, view);
    let values: Vec<Vec<f64>> = slices
        .iter()
        .map(|s| s.iter().map(|v| chart_value(metric, *v)).collect())
        .collect();
    let slice_labels: Vec<String> = (0..slices.len() as i64)
        .map(|k| {
            if hourly {
                hour_label((focus - k).rem_euclid(24))
            } else {
                let (_, month, day) = civil_from_days(focus - k);
                format!("{} {day}", month_name(month))
            }
        })
        .collect();
    let axis_labels: Vec<(f32, String)> = if hourly {
        [(0.0, ":00"), (0.25, ":15"), (0.5, ":30"), (0.75, ":45")]
    } else {
        [
            (0.0, "12 AM"),
            (0.25, "6 AM"),
            (0.5, "12 PM"),
            (0.75, "6 PM"),
        ]
    }
    .into_iter()
    .map(|(x, s)| (x, s.to_string()))
    .collect();
    let response = charts::ridgeline(
        ui,
        t,
        chart_height,
        &charts::Ridge {
            slices: &values,
            slice_labels: &slice_labels,
            axis_labels: &axis_labels,
        },
    );
    if response.hovered() {
        let delta = ui.input(|i| i.smooth_scroll_delta);
        window.scroll += delta.x + delta.y;
        while window.scroll.abs() >= SCROLL_STEP {
            let sign = window.scroll.signum();
            step_focus(window, view, sign as i64);
            window.scroll -= sign * SCROLL_STEP;
            ui.ctx().request_repaint();
        }
    } else {
        window.scroll = 0.0;
    }
    if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
        step_focus(window, view, -1);
        ui.ctx().request_repaint();
    }
    if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
        step_focus(window, view, 1);
        ui.ctx().request_repaint();
    }
}

fn chart(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    chart_height: f32,
) {
    if window.ridge {
        ridge_chart(ui, window, t, view, chart_height);
        return;
    }
    let Some(c) = window.computed.as_ref() else {
        ui.allocate_space(egui::vec2(ui.available_width(), chart_height));
        return;
    };
    let (metric, range) = (window.metric, window.range);
    let values: Vec<f64> = c.buckets.iter().map(|v| chart_value(metric, *v)).collect();
    let labels: Vec<String> = (0..c.buckets.len())
        .map(|i| bucket_label(range, i))
        .collect();
    let goal_frequency = match range {
        Range::Day => None,
        Range::Week | Range::Month => Some(0),
        Range::Year => Some(2),
    };
    let goal = goal_frequency
        .and_then(|f| goal_value(&view.snapshot.goals, metric, f))
        .map(|g| chart_value(metric, g));
    let (response, hovered) = charts::bars(
        ui,
        t,
        chart_height,
        &charts::Bars {
            values: &values,
            labels: &labels,
            goal,
        },
    );
    if let Some(i) = hovered {
        response.on_hover_text_at_pointer(format!(
            "{}: {}",
            bucket_name(range, &c.edges, i),
            format_value(metric, c.buckets[i])
        ));
    }
}

fn goals_page(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    intents: &mut Vec<Intent>,
) {
    let Some(draft) = window.goals.as_mut() else {
        return;
    };
    kit::text(ui, t, TextKind::Title, "Goals");
    kit::text(
        ui,
        t,
        TextKind::Note,
        "Leave a field empty for no goal. Time goals are in minutes.",
    );
    ui.add_space(t.space.md);
    egui::Grid::new("writing-stats-goals").show(ui, |ui| {
        ui.label("");
        for name in ["Daily", "Weekly", "Monthly", "Yearly"] {
            ui.label(name);
        }
        ui.end_row();
        for (goal_type, (label, row)) in ["Words", "Pages", "Time"]
            .iter()
            .zip(draft.iter_mut())
            .enumerate()
        {
            ui.label(*label);
            for (frequency, cell) in row.iter_mut().enumerate() {
                kit::text_field(
                    ui,
                    t,
                    &format!("goal-{goal_type}-{frequency}"),
                    cell,
                    "",
                    96.0,
                );
            }
            ui.end_row();
        }
    });
    if window.goals_invalid {
        ui.add_space(t.space.md);
        kit::text(ui, t, TextKind::Danger, "Goals must be positive numbers.");
    }
    ui.add_space(t.space.md);
    let (done, cancel) = kit::footer(ui, t, |ui| {
        let done = kit::button(ui, t, kit::ButtonKind::Primary, None, "Done").clicked();
        let cancel = kit::button(ui, t, kit::ButtonKind::Secondary, None, "Cancel").clicked();
        (done, cancel)
    });
    if cancel {
        window.goals = None;
        return;
    }
    if !done {
        return;
    }
    let mut parsed = Vec::new();
    for (goal_type, row) in draft.iter().enumerate() {
        for (frequency, cell) in row.iter().enumerate() {
            let cell = cell.trim();
            let value = if cell.is_empty() {
                None
            } else {
                match cell.parse::<f64>() {
                    Ok(v) if v.is_finite() && v > 0.0 => Some(v),
                    _ => {
                        window.goals_invalid = true;
                        return;
                    }
                }
            };
            parsed.push((goal_type as i64, frequency as i64, value));
        }
    }
    for (goal_type, frequency, value) in parsed {
        let current = view
            .snapshot
            .goals
            .iter()
            .find(|g| g.goal_type == goal_type && g.frequency == frequency)
            .map(|g| g.value);
        if current != value {
            intents.push(Intent::SetGoal {
                goal_type,
                frequency,
                value,
            });
        }
    }
    window.goals = None;
    window.last_request = None;
}

fn footer(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal(|ui| {
        kit::text(ui, t, TextKind::Body, "Time out after");
        let picked = kit::select_menu(
            ui,
            t,
            "Stats timeout",
            &view.timeout_minutes.to_string(),
            &["3", "5", "10", "15", "30", "60"],
            72.0,
        );
        if let Some(index) = picked {
            intents.push(Intent::SetTimeout(STATS_TIMEOUT_CHOICES[index]));
        }
        kit::text(ui, t, TextKind::Body, "minutes");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button(ui, t, kit::ButtonKind::Secondary, None, "Set Goals").clicked() {
                let mut draft: [[String; 4]; 3] = Default::default();
                for g in &view.snapshot.goals {
                    if let Some(cell) = draft
                        .get_mut(g.goal_type as usize)
                        .and_then(|row| row.get_mut(g.frequency as usize))
                    {
                        *cell = if g.value.fract() == 0.0 {
                            format!("{:.0}", g.value)
                        } else {
                            g.value.to_string()
                        };
                    }
                }
                window.goals = Some(draft);
                window.goals_invalid = false;
            }
            if kit::button(ui, t, kit::ButtonKind::Secondary, None, "Export...").clicked() {
                intents.push(Intent::Export);
            }
            if kit::button(ui, t, kit::ButtonKind::Secondary, None, "Import...").clicked() {
                intents.push(Intent::Import);
            }
        });
    });
}

fn viewport_builder() -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title("Writing Stats")
        .with_inner_size(WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_resizable(true)
}

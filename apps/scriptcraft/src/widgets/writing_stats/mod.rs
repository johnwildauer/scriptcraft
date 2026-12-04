mod charts;

use crate::app::ScriptCraftApp;
use crate::chrome::kit::{self, TextKind};
use crate::chrome::tokens::Tokens;
use crate::chrome::{status_bar, theme};
use crate::presentation::close_viewport;
use crate::presentation::material_font::icons::{
    ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT, ICON_KEYBOARD_ARROW_DOWN, ICON_KEYBOARD_ARROW_UP,
};
use crate::settings::{STATS_RIDGE_SLICE_CHOICES, STATS_TIMEOUT_CHOICES};
use crate::stats::aggregate::{
    active_goal, bucket_label, bucket_name, bucketize, chart_value, daily_totals, day_label,
    format_value, goal_text, goal_value, heat_levels, peak_bucket, peak_days, peak_days_label,
    peak_hours, peak_hours_label, range_edges, range_title, ridge_slices, shift_anchor,
    slice_label, streaks, weekday, Metric, Range, DAY, HOUR,
};
use crate::stats::{unix_now, GoalRow, Snapshot, StatsRequest};
use eframe::egui;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const WINDOW_SIZE: [f32; 2] = [760.0, 780.0];
const MIN_WINDOW_SIZE: [f32; 2] = [640.0, 620.0];
const REFRESH: Duration = Duration::from_secs(5);

const METRICS: [Metric; 3] = [Metric::Words, Metric::Pages, Metric::Time];
const RANGES: [Range; 5] = [
    Range::Hour,
    Range::Day,
    Range::Week,
    Range::Month,
    Range::Year,
];
const SCROLL_STEP: f32 = 40.0;

type RidgeKey = (u64, Metric, Range, i64, usize);

#[derive(Debug, Default)]
pub(crate) struct WindowState {
    pub(crate) metric: Metric,
    pub(crate) range: Range,
    pub(crate) anchor: Option<i64>,
    pub(crate) ridge: bool,
    pub(crate) scroll: f32,
    pub(crate) ridge_cache: Option<(RidgeKey, Vec<Vec<f64>>)>,
    pub(crate) last_request: Option<std::time::Instant>,
    pub(crate) computed: Option<Computed>,
    pub(crate) peak: Option<((u64, Metric, Range), f64)>,
    pub(crate) goals: Option<GoalsDraft>,
}

#[derive(Debug, Default)]
pub(crate) struct GoalsDraft {
    values: [String; 3],
    frequency: [usize; 3],
    hours: bool,
    invalid: bool,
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
    SetRidgeSlices(u32),
    SetGoals(Vec<GoalRow>),
}

pub(crate) struct ViewInput<'a> {
    pub(crate) snapshot: &'a Snapshot,
    pub(crate) timeout_minutes: u32,
    pub(crate) ridge_slices: usize,
    pub(crate) notice: Option<&'a str>,
    pub(crate) today: i64,
    pub(crate) now_hour: i64,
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
    let now_hour = (unix_now() + snapshot.gmt_offset).div_euclid(HOUR);
    let today = now_hour.div_euclid(24);
    let view = ViewInput {
        snapshot: &snapshot,
        timeout_minutes,
        ridge_slices: app.settings_store.stats_ridge_slices() as usize,
        notice: notice.as_deref(),
        today,
        now_hour,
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
            Intent::SetRidgeSlices(slices) => {
                app.settings_store.set_stats_ridge_slices(slices);
            }
            Intent::SetGoals(goals) => app.writing_stats.store.send(StatsRequest::SetGoals {
                goals,
                now: unix_now(),
            }),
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
            input.viewport().close_requested()
                || (window.goals.is_none() && input.key_pressed(egui::Key::Escape))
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
    kit::text(ui, t, TextKind::Title, "Writing Stats");
    ui.add_space(t.space.md);
    refresh(window, view);
    cards(ui, window, t);
    ui.add_space(t.space.md);
    heat(ui, window, t, view);
    ui.add_space(t.space.md);
    controls(ui, window, t, view, intents);
    keys(ui, window, view);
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
    if window.goals.is_some() {
        goals_dialog(ui.ctx(), window, t, view, intents);
    }
}

fn anchor_of(window: &WindowState, view: &ViewInput<'_>) -> i64 {
    window.anchor.unwrap_or(view.now_hour).min(view.now_hour)
}

fn step(window: &mut WindowState, view: &ViewInput<'_>, step: i64) {
    let shifted = shift_anchor(window.range, anchor_of(window, view), step);
    window.anchor = Some(shifted.min(view.now_hour));
}

fn zoom(window: &mut WindowState, step: i64) {
    let at = RANGES.iter().position(|r| *r == window.range).unwrap_or(0) as i64;
    window.range = RANGES[(at + step).clamp(0, RANGES.len() as i64 - 1) as usize];
}

fn ensure_ridge(window: &mut WindowState, view: &ViewInput<'_>) {
    let key = (
        view.snapshot.generation,
        window.metric,
        window.range,
        anchor_of(window, view),
        view.ridge_slices,
    );
    if window.ridge_cache.as_ref().is_some_and(|(k, _)| *k == key) {
        return;
    }
    let slices = ridge_slices(&view.snapshot.sessions, key.1, key.2, key.3, key.4);
    window.ridge_cache = Some((key, slices));
}

fn refresh(window: &mut WindowState, view: &ViewInput<'_>) {
    let anchor = anchor_of(window, view);
    let key = (
        view.snapshot.generation,
        window.metric,
        window.range,
        anchor,
        view.now_hour,
    );
    if window.computed.as_ref().is_some_and(|c| c.key == key) {
        return;
    }
    let sessions = &view.snapshot.sessions;
    let edges = range_edges(window.range, anchor);
    let totals = daily_totals(sessions, window.metric);
    let end = (anchor.div_euclid(24) + 182).min(view.today);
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
    let anchor = anchor_of(window, view);
    let Some(c) = window.computed.as_ref() else {
        return;
    };
    let selected = match (c.edges.first(), c.edges.last()) {
        (Some(&first), Some(&last)) => first.div_euclid(DAY)..(last - 1).div_euclid(DAY) + 1,
        _ => 0..0,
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
        window.anchor = Some(day * 24 + anchor.rem_euclid(24));
    }
    response.on_hover_text_at_pointer(text);
}

fn controls(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    intents: &mut Vec<Intent>,
) {
    let today_shown =
        window
            .computed
            .as_ref()
            .is_some_and(|c| match (c.edges.first(), c.edges.last()) {
                (Some(&first), Some(&last)) => (first..last).contains(&(view.now_hour * HOUR)),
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
            kit::text(ui, t, TextKind::Body, "Slices");
            let picked = kit::select_menu(
                ui,
                t,
                "Stats slices",
                &view.ridge_slices.to_string(),
                &["4", "8", "12", "16", "24", "36"],
                64.0,
            );
            if let Some(index) = picked {
                intents.push(Intent::SetRidgeSlices(STATS_RIDGE_SLICE_CHOICES[index]));
            }
        }
    });
    ui.horizontal(|ui| {
        let mut range = RANGES.iter().position(|r| *r == window.range).unwrap_or(0);
        if kit::segmented(
            ui,
            t,
            "Stats range",
            &["Hour", "Day", "Week", "Month", "Year"],
            &mut range,
        )
        .changed()
        {
            window.range = RANGES[range];
            ui.ctx().request_repaint();
        }
        if kit::icon_button(ui, t, ICON_CHEVRON_LEFT, "Previous period", false).clicked() {
            step(window, view, -1);
            ui.ctx().request_repaint();
        }
        ui.add_enabled_ui(!today_shown, |ui| {
            if kit::icon_button(ui, t, ICON_CHEVRON_RIGHT, "Next period", false).clicked() {
                step(window, view, 1);
                ui.ctx().request_repaint();
            }
        });
        ui.add_enabled_ui(window.range != Range::Year, |ui| {
            if kit::icon_button(ui, t, ICON_KEYBOARD_ARROW_UP, "Wider range", false).clicked() {
                zoom(window, 1);
                ui.ctx().request_repaint();
            }
        });
        ui.add_enabled_ui(window.range != Range::Hour, |ui| {
            if kit::icon_button(ui, t, ICON_KEYBOARD_ARROW_DOWN, "Narrower range", false).clicked()
            {
                zoom(window, -1);
                ui.ctx().request_repaint();
            }
        });
    });
}

fn keys(ui: &egui::Ui, window: &mut WindowState, view: &ViewInput<'_>) {
    if window.goals.is_some() || ui.memory(|m| m.focused().is_some()) {
        return;
    }
    let pressed = |k| ui.input(|i| i.key_pressed(k));
    if pressed(egui::Key::ArrowLeft) {
        step(window, view, -1);
    } else if pressed(egui::Key::ArrowRight) {
        step(window, view, 1);
    } else if pressed(egui::Key::ArrowUp) {
        zoom(window, 1);
    } else if pressed(egui::Key::ArrowDown) {
        zoom(window, -1);
    } else {
        return;
    }
    ui.ctx().request_repaint();
}

fn total(ui: &mut egui::Ui, window: &WindowState, t: &Tokens, view: &ViewInput<'_>) {
    let Some(c) = window.computed.as_ref() else {
        return;
    };
    kit::text(ui, t, TextKind::Note, "TOTAL");
    let sum: f64 = c.buckets.iter().sum();
    kit::text(ui, t, TextKind::Title, &format_value(window.metric, sum));
    if let Some(goal) = active_goal(&view.snapshot.goals, window.metric) {
        let text = if frequency_of(window.range) == Some(goal.frequency) {
            format!(
                "Goal: {} of {}",
                format_value(window.metric, sum),
                format_value(window.metric, goal.value)
            )
        } else {
            format!("Goal: {}", goal_text(window.metric, &goal))
        };
        kit::text(ui, t, TextKind::Note, &text);
    }
    kit::text(
        ui,
        t,
        TextKind::Note,
        &range_title(window.range, anchor_of(window, view)),
    );
}

fn frequency_of(range: Range) -> Option<i64> {
    match range {
        Range::Hour => None,
        Range::Day => Some(0),
        Range::Week => Some(1),
        Range::Month => Some(2),
        Range::Year => Some(3),
    }
}

fn peak_of(window: &mut WindowState, view: &ViewInput<'_>) -> f64 {
    let key = (view.snapshot.generation, window.metric, window.range);
    if window.peak.as_ref().is_none_or(|(k, _)| *k != key) {
        let value = peak_bucket(&view.snapshot.sessions, key.1, key.2);
        window.peak = Some((key, value));
    }
    window.peak.as_ref().map_or(0.0, |(_, v)| *v)
}

fn ridge_chart(
    ui: &mut egui::Ui,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    chart_height: f32,
) {
    let max = chart_value(window.metric, peak_of(window, view));
    let Some((_, slices)) = window.ridge_cache.as_ref() else {
        ui.allocate_space(egui::vec2(ui.available_width(), chart_height));
        return;
    };
    let (metric, range) = (window.metric, window.range);
    let anchor = anchor_of(window, view);
    let values: Vec<Vec<f64>> = slices
        .iter()
        .map(|s| s.iter().map(|v| chart_value(metric, *v)).collect())
        .collect();
    let slice_labels: Vec<String> = (0..slices.len() as i64)
        .map(|k| slice_label(range, shift_anchor(range, anchor, -k)))
        .collect();
    let len = slices.first().map_or(0, Vec::len);
    let axis_labels: Vec<(f32, String)> = (0..len)
        .map(|i| (i as f32 / (len - 1).max(1) as f32, bucket_label(range, i)))
        .filter(|(_, s)| !s.is_empty())
        .collect();
    let response = charts::ridgeline(
        ui,
        t,
        chart_height,
        &charts::Ridge {
            slices: &values,
            slice_labels: &slice_labels,
            axis_labels: &axis_labels,
            max,
        },
    );
    scroll(ui, window, view, response.hovered());
}

fn scroll(ui: &egui::Ui, window: &mut WindowState, view: &ViewInput<'_>, hovered: bool) {
    if hovered {
        let delta = ui.input(|i| i.smooth_scroll_delta);
        window.scroll += delta.x + delta.y;
        while window.scroll.abs() >= SCROLL_STEP {
            let sign = window.scroll.signum();
            step(window, view, sign as i64);
            window.scroll -= sign * SCROLL_STEP;
            ui.ctx().request_repaint();
        }
    } else {
        window.scroll = 0.0;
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
    let max = chart_value(window.metric, peak_of(window, view));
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
        Range::Hour | Range::Day => None,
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
            max,
        },
    );
    let over = response.hovered();
    if let Some(i) = hovered {
        response.on_hover_text_at_pointer(format!(
            "{}: {}",
            bucket_name(range, &c.edges, i),
            format_value(metric, c.buckets[i])
        ));
    }
    scroll(ui, window, view, over);
}

fn number_text(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        value.to_string()
    }
}

fn goals_draft(goals: &[GoalRow]) -> GoalsDraft {
    let mut draft = GoalsDraft::default();
    for (goal_type, metric) in METRICS.into_iter().enumerate() {
        let Some(goal) = active_goal(goals, metric) else {
            continue;
        };
        draft.frequency[goal_type] = goal.frequency.clamp(0, 3) as usize;
        draft.values[goal_type] = if goal_type == 2 {
            draft.hours = goal.value % 3600.0 == 0.0;
            number_text(goal.value / if draft.hours { 3600.0 } else { 60.0 })
        } else {
            number_text(goal.value)
        };
    }
    draft
}

fn goals_dialog(
    ctx: &egui::Context,
    window: &mut WindowState,
    t: &Tokens,
    view: &ViewInput<'_>,
    intents: &mut Vec<Intent>,
) {
    let Some(mut draft) = window.goals.take() else {
        return;
    };
    let (mut done, mut cancel) = (false, false);
    let response = kit::modal(
        ctx,
        t,
        egui::Id::unique("writing-stats-goals"),
        None,
        |ui| {
            ui.set_width(380.0);
            ui.vertical_centered(|ui| kit::text(ui, t, TextKind::Strong, "Writing Goals"));
            ui.add_space(t.space.md);
            for goal_type in [1usize, 0, 2] {
                kit::well(ui, t, |ui| {
                    ui.horizontal(|ui| {
                        kit::text_field(
                            ui,
                            t,
                            &format!("goal-value-{goal_type}"),
                            &mut draft.values[goal_type],
                            "#",
                            72.0,
                        );
                        match goal_type {
                            0 => {
                                kit::text(ui, t, TextKind::Body, "words");
                            }
                            1 => {
                                kit::text(ui, t, TextKind::Body, "pages");
                            }
                            _ => {
                                let unit = if draft.hours { "Hours" } else { "Minutes" };
                                if let Some(i) = kit::select_menu(
                                    ui,
                                    t,
                                    "goal-time-unit",
                                    unit,
                                    &["Minutes", "Hours"],
                                    110.0,
                                ) {
                                    draft.hours = i == 1;
                                }
                            }
                        }
                        kit::text(ui, t, TextKind::Body, "/");
                        let options = ["Day", "Week", "Month", "Year"];
                        if let Some(i) = kit::select_menu(
                            ui,
                            t,
                            &format!("goal-frequency-{goal_type}"),
                            options[draft.frequency[goal_type]],
                            &options,
                            120.0,
                        ) {
                            draft.frequency[goal_type] = i;
                        }
                    });
                });
                ui.add_space(t.space.sm);
            }
            if draft.invalid {
                kit::text(ui, t, TextKind::Danger, "Goals must be positive numbers.");
                ui.add_space(t.space.sm);
            }
            kit::footer(ui, t, |ui| {
                done = kit::button(ui, t, kit::ButtonKind::Primary, None, "OK").clicked();
                cancel = kit::button(ui, t, kit::ButtonKind::Secondary, None, "Cancel").clicked();
            });
        },
    );
    if cancel || response.should_close() {
        return;
    }
    if !done {
        window.goals = Some(draft);
        return;
    }
    let mut parsed = [None; 3];
    for (goal_type, slot) in parsed.iter_mut().enumerate() {
        let text = draft.values[goal_type].trim();
        if text.is_empty() {
            continue;
        }
        match text.parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => {
                let scale = match (goal_type, draft.hours) {
                    (2, true) => 3600.0,
                    (2, false) => 60.0,
                    _ => 1.0,
                };
                *slot = Some(v * scale);
            }
            _ => {
                draft.invalid = true;
                window.goals = Some(draft);
                return;
            }
        }
    }
    let wanted: Vec<GoalRow> = parsed
        .into_iter()
        .enumerate()
        .filter_map(|(goal_type, value)| {
            Some(GoalRow {
                goal_type: goal_type as i64,
                frequency: draft.frequency[goal_type] as i64,
                value: value?,
            })
        })
        .collect();
    let current: Vec<GoalRow> = METRICS
        .iter()
        .filter_map(|metric| active_goal(&view.snapshot.goals, *metric))
        .collect();
    if wanted != current {
        intents.push(Intent::SetGoals(wanted));
    }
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
                window.goals = Some(goals_draft(&view.snapshot.goals));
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

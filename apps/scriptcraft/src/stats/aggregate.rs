use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{GoalRow, SessionRow};

pub(crate) const DAY: i64 = 86_400;
pub(crate) const HOUR: i64 = 3_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Metric {
    #[default]
    Words,
    Pages,
    Time,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) enum Range {
    Hour,
    #[default]
    Day,
    Week,
    Month,
    Year,
}

pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

pub(crate) fn weekday(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

pub(crate) fn local_start(row: &SessionRow) -> i64 {
    row.start + row.gmt_offset
}

pub(crate) fn metric_value(row: &SessionRow, metric: Metric) -> f64 {
    match metric {
        Metric::Words => row.words_added as f64,
        Metric::Pages => row.pages_added,
        Metric::Time => (row.end - row.start).max(0) as f64,
    }
}

pub(crate) fn peak_bucket(sessions: &[SessionRow], metric: Metric, range: Range) -> f64 {
    let width = match range {
        Range::Hour => 60,
        Range::Day => HOUR,
        Range::Week | Range::Month | Range::Year => DAY,
    };
    let mut totals: HashMap<i64, f64> = HashMap::new();
    for row in sessions {
        let start = local_start(row);
        let end = (row.end + row.gmt_offset).max(start);
        let value = metric_value(row, metric);
        if range == Range::Year {
            let (year, month, _) = civil_from_days(start.div_euclid(DAY));
            *totals.entry(year * 12 + month).or_default() += value;
        } else if end == start {
            *totals.entry(start.div_euclid(width)).or_default() += value;
        } else {
            for b in start.div_euclid(width)..=(end - 1).div_euclid(width) {
                let overlap = end.min((b + 1) * width) - start.max(b * width);
                *totals.entry(b).or_default() += value * overlap as f64 / (end - start) as f64;
            }
        }
    }
    totals.into_values().fold(0.0, f64::max)
}

pub(crate) fn range_edges(range: Range, anchor: i64) -> Vec<i64> {
    let day = anchor.div_euclid(24);
    match range {
        Range::Hour => (0..=60).map(|m| anchor * HOUR + m * 60).collect(),
        Range::Day => (0..=24).map(|h| day * DAY + h * HOUR).collect(),
        Range::Week => {
            let first = day - weekday(day);
            (0..=7).map(|d| (first + d) * DAY).collect()
        }
        Range::Month => {
            let (y, m, _) = civil_from_days(day);
            let first = days_from_civil(y, m, 1);
            let next = if m == 12 {
                days_from_civil(y + 1, 1, 1)
            } else {
                days_from_civil(y, m + 1, 1)
            };
            (first..=next).map(|d| d * DAY).collect()
        }
        Range::Year => {
            let (y, _, _) = civil_from_days(day);
            (1..=12)
                .map(|m| days_from_civil(y, m, 1) * DAY)
                .chain(std::iter::once(days_from_civil(y + 1, 1, 1) * DAY))
                .collect()
        }
    }
}

pub(crate) fn shift_anchor(range: Range, anchor: i64, step: i64) -> i64 {
    let day = anchor.div_euclid(24);
    let hour = anchor.rem_euclid(24);
    match range {
        Range::Hour => anchor + step,
        Range::Day => anchor + 24 * step,
        Range::Week => anchor + 168 * step,
        Range::Month => {
            let (y, m, d) = civil_from_days(day);
            let index = y * 12 + (m - 1) + step;
            days_from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, d.min(28)) * 24 + hour
        }
        Range::Year => {
            let (y, m, d) = civil_from_days(day);
            days_from_civil(y + step, m, d.min(28)) * 24 + hour
        }
    }
}

pub(crate) fn bucketize(sessions: &[SessionRow], metric: Metric, edges: &[i64]) -> Vec<f64> {
    let mut buckets = vec![0.0; edges.len().saturating_sub(1)];
    let (Some(&first), Some(&last)) = (edges.first(), edges.last()) else {
        return buckets;
    };
    for row in sessions {
        let start = local_start(row);
        let end = (row.end + row.gmt_offset).max(start);
        if end < first || start >= last {
            continue;
        }
        let value = metric_value(row, metric);
        let span = end - start;
        for (bucket, window) in buckets.iter_mut().zip(edges.windows(2)) {
            let share = if span == 0 {
                f64::from(u8::from((window[0]..window[1]).contains(&start)))
            } else {
                (end.min(window[1]) - start.max(window[0])).max(0) as f64 / span as f64
            };
            *bucket += value * share;
        }
    }
    buckets
}

pub(crate) fn ridge_slices(
    sessions: &[SessionRow],
    metric: Metric,
    range: Range,
    anchor: i64,
    count: usize,
) -> Vec<Vec<f64>> {
    (0..count as i64)
        .map(|k| {
            let edges = range_edges(range, shift_anchor(range, anchor, -k));
            let raw = bucketize(sessions, metric, &edges);
            if raw.len() < 24 {
                return raw;
            }
            raw.iter()
                .enumerate()
                .map(|(i, &v)| {
                    let prev = i
                        .checked_sub(1)
                        .and_then(|j| raw.get(j))
                        .copied()
                        .unwrap_or(v);
                    let next = raw.get(i + 1).copied().unwrap_or(v);
                    0.25 * prev + 0.5 * v + 0.25 * next
                })
                .collect()
        })
        .collect()
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn name(names: &[&'static str], index: i64) -> &'static str {
    usize::try_from(index.rem_euclid(names.len() as i64))
        .ok()
        .and_then(|i| names.get(i).copied())
        .unwrap_or("")
}

pub(crate) fn daily_totals(sessions: &[SessionRow], metric: Metric) -> BTreeMap<i64, f64> {
    let mut totals = BTreeMap::new();
    for row in sessions {
        *totals
            .entry(local_start(row).div_euclid(DAY))
            .or_insert(0.0) += metric_value(row, metric);
    }
    totals
}

pub(crate) fn streaks(sessions: &[SessionRow], today: i64) -> (i64, i64) {
    let days: BTreeSet<i64> = sessions
        .iter()
        .filter(|row| row.words_added > 0 || row.pages_added > 0.0)
        .map(|row| local_start(row).div_euclid(DAY))
        .collect();
    let mut longest = 0;
    let mut run = 0;
    let mut prev = None;
    for &day in &days {
        run = if prev == Some(day - 1) { run + 1 } else { 1 };
        longest = longest.max(run);
        prev = Some(day);
    }
    let start = if days.contains(&today) {
        today
    } else {
        today - 1
    };
    let current = std::iter::successors(Some(start), |d| Some(d - 1))
        .take_while(|d| days.contains(d))
        .count() as i64;
    (current, longest)
}

fn top_two(totals: &[f64]) -> Vec<i64> {
    let mut ranked: Vec<(usize, f64)> = totals
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, v)| v > 0.0)
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.into_iter().take(2).map(|(i, _)| i as i64).collect()
}

pub(crate) fn peak_days(sessions: &[SessionRow], metric: Metric) -> Vec<i64> {
    let mut totals = vec![0.0; 7];
    for row in sessions {
        let slot = weekday(local_start(row).div_euclid(DAY)) as usize;
        if let Some(total) = totals.get_mut(slot) {
            *total += metric_value(row, metric);
        }
    }
    top_two(&totals)
}

pub(crate) fn peak_hours(sessions: &[SessionRow], metric: Metric) -> Vec<i64> {
    let mut totals = vec![0.0; 24];
    for row in sessions {
        let slot = (local_start(row).rem_euclid(DAY) / HOUR) as usize;
        if let Some(total) = totals.get_mut(slot) {
            *total += metric_value(row, metric);
        }
    }
    top_two(&totals)
}

pub(crate) fn heat_levels(totals: &BTreeMap<i64, f64>, first_day: i64, days: usize) -> Vec<u8> {
    let mut values: Vec<f64> = (0..days)
        .filter_map(|d| totals.get(&(first_day + d as i64)).copied())
        .filter(|v| *v > 0.0)
        .collect();
    values.sort_by(f64::total_cmp);
    let n = values.len();
    if n == 0 {
        return vec![0; days];
    }
    let thresholds =
        [n / 4, n / 2, 3 * n / 4].map(|i| values.get(i).copied().unwrap_or(f64::INFINITY));
    (0..days)
        .map(|d| match totals.get(&(first_day + d as i64)) {
            Some(&v) if v > 0.0 => 1 + thresholds.iter().filter(|&&t| t < v).count() as u8,
            _ => 0,
        })
        .collect()
}

pub(crate) fn active_goal(goals: &[GoalRow], metric: Metric) -> Option<GoalRow> {
    let goal_type = match metric {
        Metric::Words => 0,
        Metric::Pages => 1,
        Metric::Time => 2,
    };
    goals
        .iter()
        .rev()
        .find(|g| g.goal_type == goal_type)
        .copied()
}

pub(crate) fn goal_value(goals: &[GoalRow], metric: Metric, frequency: i64) -> Option<f64> {
    active_goal(goals, metric)
        .filter(|g| g.frequency == frequency)
        .map(|g| g.value)
}

pub(crate) fn goal_text(metric: Metric, goal: &GoalRow) -> String {
    let unit = match goal.frequency {
        0 => "day",
        1 => "week",
        2 => "month",
        _ => "year",
    };
    format!("{} / {unit}", format_value(metric, goal.value))
}

pub(crate) fn chart_value(metric: Metric, value: f64) -> f64 {
    if metric == Metric::Time {
        value / 60.0
    } else {
        value
    }
}

pub(crate) fn hour_label(hour: i64) -> String {
    let h12 = match hour.rem_euclid(12) {
        0 => 12,
        h => h,
    };
    let suffix = if hour.rem_euclid(24) < 12 { "AM" } else { "PM" };
    format!("{h12} {suffix}")
}

fn hour_span(hour: i64) -> String {
    let (a, b) = (hour_label(hour), hour_label(hour + 1));
    match (a.split_once(' '), b.split_once(' ')) {
        (Some((ah, asfx)), Some((bh, bsfx))) if asfx == bsfx => format!("{ah}–{bh} {bsfx}"),
        _ => format!("{a}–{b}"),
    }
}

pub(crate) fn format_value(metric: Metric, value: f64) -> String {
    match metric {
        Metric::Words => format!("{} words", value.round() as i64),
        Metric::Pages => format!("{value:.1} pages"),
        Metric::Time => {
            let minutes = (value / 60.0).round() as i64;
            if minutes < 60 {
                format!("{minutes} min")
            } else {
                format!("{} h {} min", minutes / 60, minutes % 60)
            }
        }
    }
}

pub(crate) fn month_name(month: i64) -> &'static str {
    usize::try_from(month - 1)
        .ok()
        .and_then(|i| MONTHS.get(i).copied())
        .unwrap_or("")
}

pub(crate) fn day_label(day: i64) -> String {
    let (y, m, d) = civil_from_days(day);
    format!(
        "{}, {} {d}, {y}",
        name(&WEEKDAYS, weekday(day)),
        name(&MONTHS, m - 1)
    )
}

pub(crate) fn range_title(range: Range, anchor: i64) -> String {
    let day = anchor.div_euclid(24);
    match range {
        Range::Hour => format!("{}, {}", day_label(day), hour_span(anchor.rem_euclid(24))),
        Range::Day => day_label(day),
        Range::Week => {
            let first = day - weekday(day);
            let (_, fm, fd) = civil_from_days(first);
            let (y, m, d) = civil_from_days(first + 6);
            format!(
                "{} {fd} – {} {d}, {y}",
                name(&MONTHS, fm - 1),
                name(&MONTHS, m - 1)
            )
        }
        Range::Month => {
            let (y, m, _) = civil_from_days(day);
            format!("{} {y}", name(&MONTHS, m - 1))
        }
        Range::Year => civil_from_days(day).0.to_string(),
    }
}

pub(crate) fn slice_label(range: Range, anchor: i64) -> String {
    let day = anchor.div_euclid(24);
    match range {
        Range::Hour => hour_label(anchor.rem_euclid(24)),
        Range::Day | Range::Week => {
            let day = if range == Range::Week {
                day - weekday(day)
            } else {
                day
            };
            let (_, m, d) = civil_from_days(day);
            format!("{} {d}", name(&MONTHS, m - 1))
        }
        Range::Month => {
            let (y, m, _) = civil_from_days(day);
            format!("{} {y}", name(&MONTHS, m - 1))
        }
        Range::Year => civil_from_days(day).0.to_string(),
    }
}

pub(crate) fn bucket_label(range: Range, index: usize) -> String {
    match (range, index) {
        (Range::Hour, 0 | 15 | 30 | 45) => format!(":{index:02}"),
        (Range::Day, 0 | 6 | 12 | 18) => hour_label(index as i64),
        (Range::Week, _) => name(&WEEKDAYS, index as i64).to_owned(),
        (Range::Month, 0 | 7 | 14 | 21 | 28) => (index + 1).to_string(),
        (Range::Year, _) => name(&MONTHS, index as i64).to_owned(),
        _ => String::new(),
    }
}

pub(crate) fn bucket_name(range: Range, edges: &[i64], index: usize) -> String {
    let Some(&edge) = edges.get(index) else {
        return String::new();
    };
    match range {
        Range::Hour => {
            let hour = edge.rem_euclid(DAY) / HOUR;
            let minute = edge.rem_euclid(HOUR) / 60;
            let h12 = match hour % 12 {
                0 => 12,
                h => h,
            };
            let suffix = if hour < 12 { "AM" } else { "PM" };
            format!("{h12}:{minute:02} {suffix}")
        }
        Range::Day => {
            let hour = edge.rem_euclid(DAY) / HOUR;
            format!("{} – {}", hour_label(hour), hour_label(hour + 1))
        }
        Range::Week | Range::Month => day_label(edge.div_euclid(DAY)),
        Range::Year => {
            let (y, m, _) = civil_from_days(edge.div_euclid(DAY));
            format!("{} {y}", name(&MONTHS, m - 1))
        }
    }
}

pub(crate) fn peak_days_label(days: &[i64]) -> String {
    if days.is_empty() {
        return "—".to_owned();
    }
    days.iter()
        .map(|&d| name(&WEEKDAYS, d))
        .collect::<Vec<_>>()
        .join(" & ")
}

pub(crate) fn peak_hours_label(hours: &[i64]) -> String {
    if hours.is_empty() {
        return "—".to_owned();
    }
    hours
        .iter()
        .map(|&h| hour_span(h))
        .collect::<Vec<_>>()
        .join(", ")
}

use scriptcraft_commands::CommandId;
use std::time::{Duration, Instant};

const HISTORY_CAPACITY: usize = 120;
const MIN_UPDATE_SAMPLES: usize = 2;

struct DurationHistory {
    values_nanos: [u64; HISTORY_CAPACITY],
    next: usize,
    len: usize,
}

impl Default for DurationHistory {
    fn default() -> Self {
        Self {
            values_nanos: [0; HISTORY_CAPACITY],
            next: 0,
            len: 0,
        }
    }
}

impl DurationHistory {
    fn push(&mut self, duration: Duration) {
        self.values_nanos[self.next] = duration.as_nanos().min(u128::from(u64::MAX)) as u64;
        self.next = (self.next + 1) % HISTORY_CAPACITY;
        self.len = (self.len + 1).min(HISTORY_CAPACITY);
    }

    fn summary(&self, min_samples: usize) -> Option<(u64, u64, u64)> {
        if self.len == 0 || self.len < min_samples {
            return None;
        }
        let first = (self.next + HISTORY_CAPACITY - self.len) % HISTORY_CAPACITY;
        let mut sorted = [0_u64; HISTORY_CAPACITY];
        for (offset, value) in sorted.iter_mut().take(self.len).enumerate() {
            *value = self.values_nanos[(first + offset) % HISTORY_CAPACITY];
        }
        let sorted = &mut sorted[..self.len];
        sorted.sort_unstable();
        let total: u128 = sorted.iter().map(|&nanos| u128::from(nanos)).sum();
        let p95_index = (self.len * 95)
            .div_ceil(100)
            .saturating_sub(1)
            .min(self.len - 1);
        Some((
            (total / self.len as u128).min(u128::from(u64::MAX)) as u64,
            sorted[p95_index],
            sorted[self.len - 1],
        ))
    }

    fn format(&self, min_samples: usize) -> Option<String> {
        self.summary(min_samples).map(|(average, p95, maximum)| {
            format!(
                "{:.2}/{:.2}/{:.2}",
                average as f64 / 1_000_000.0,
                p95 as f64 / 1_000_000.0,
                maximum as f64 / 1_000_000.0
            )
        })
    }
}

#[derive(Default)]
pub(crate) struct Responsiveness {
    update: DurationHistory,
    edit_paint: DurationHistory,
    pending_edit: Option<(Instant, u64)>,
}

impl Responsiveness {
    pub(crate) fn record_update(&mut self, started: Instant, ended: Instant) {
        self.update.push(ended.saturating_duration_since(started));
    }

    pub(crate) fn note_accepted_edit(&mut self, revision: u64, accepted_at: Instant) {
        let first = self.pending_edit.map_or(accepted_at, |(first, _)| first);
        self.pending_edit = Some((first, revision));
    }

    pub(crate) fn note_revision_painted(&mut self, revision: u64, painted_at: Instant) {
        let Some((accepted_at, target)) = self.pending_edit else {
            return;
        };
        if revision >= target {
            self.edit_paint
                .push(painted_at.saturating_duration_since(accepted_at));
            self.pending_edit = None;
        }
    }

    pub(crate) fn clear_pending_edit(&mut self) {
        self.pending_edit = None;
    }

    pub(crate) fn summaries(&self) -> [String; 2] {
        let line = |label: &str, history: &DurationHistory| {
            format!(
                "{label} ms avg/p95/max: {}",
                history
                    .format(MIN_UPDATE_SAMPLES)
                    .unwrap_or_else(|| "collecting".to_owned())
            )
        };
        [
            line("Update", &self.update),
            line("Edit→paint", &self.edit_paint),
        ]
    }
}

pub(crate) fn is_text_editing_command(command: CommandId) -> bool {
    matches!(
        command,
        CommandId::EditorTextInsert
            | CommandId::EditorTextPaste
            | CommandId::EditorDeleteBackward
            | CommandId::EditDelete
            | CommandId::EditorParagraphEnter
            | CommandId::EditorDialogueAltAdd
            | CommandId::EditorDialogueAltDelete
            | CommandId::EditorDialogueAltNavigate
    )
}

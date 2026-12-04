pub(crate) mod aggregate;
pub(crate) mod store;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SessionRow {
    pub(crate) start: i64,
    pub(crate) end: i64,
    pub(crate) gmt_offset: i64,
    pub(crate) words_added: i64,
    pub(crate) words_deleted: i64,
    pub(crate) pages_added: f64,
    pub(crate) pages_deleted: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GoalRow {
    pub(crate) goal_type: i64,
    pub(crate) frequency: i64,
    pub(crate) value: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) generation: u64,
    pub(crate) sessions: Vec<SessionRow>,
    pub(crate) goals: Vec<GoalRow>,
    pub(crate) gmt_offset: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SessionWrite {
    pub(crate) token: u64,
    pub(crate) start: i64,
    pub(crate) end: i64,
    pub(crate) words_added: i64,
    pub(crate) words_deleted: i64,
    pub(crate) pages_added: f64,
    pub(crate) pages_deleted: f64,
    pub(crate) document_id: Option<String>,
}

#[derive(Debug)]
pub(crate) enum StatsRequest {
    Session(SessionWrite),
    SprintStart {
        start: i64,
        goal_seconds: Option<i64>,
    },
    SprintEnd {
        end: i64,
        actual_seconds: i64,
    },
    SetGoals {
        goals: Vec<GoalRow>,
        now: i64,
    },
    Snapshot,
    Import(PathBuf),
    Shutdown {
        now: i64,
    },
}

#[derive(Debug)]
pub(crate) enum StatsEvent {
    Snapshot(Arc<Snapshot>),
    Imported(Result<usize, String>),
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

const SAMPLE_INTERVAL: Duration = Duration::from_secs(5);
const WRITE_INTERVAL: Duration = Duration::from_secs(15);

pub(crate) fn count_words(project: &scriptcraft_model::Project) -> i64 {
    let words: usize = project
        .elements
        .iter()
        .map(|owner| {
            owner
                .as_element()
                .text
                .split_whitespace()
                .filter(|word| word.chars().any(char::is_alphanumeric))
                .count()
        })
        .sum();
    i64::try_from(words).unwrap_or(i64::MAX)
}

#[derive(Debug)]
struct OpenSession {
    token: u64,
    start: i64,
    last_edit: i64,
    words_added: i64,
    words_deleted: i64,
    pages_added: f64,
    pages_deleted: f64,
    unwritten: bool,
    last_write: Option<Instant>,
}

impl OpenSession {
    fn end_bound(&self, timeout: i64) -> i64 {
        (self.last_edit + timeout).min((self.start.div_euclid(3_600) + 1) * 3_600)
    }

    fn write(&self, now: i64, timeout: i64) -> SessionWrite {
        SessionWrite {
            token: self.token,
            start: self.start,
            end: now.min(self.end_bound(timeout)).max(self.start),
            words_added: self.words_added,
            words_deleted: self.words_deleted,
            pages_added: self.pages_added,
            pages_deleted: self.pages_deleted,
            document_id: None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tracker {
    baseline: Option<(i64, f64)>,
    pending_edit: Option<i64>,
    last_edit: i64,
    needs_sample: bool,
    last_sample: Option<Instant>,
    open: Option<OpenSession>,
    next_token: u64,
}

impl Tracker {
    pub(crate) fn note_edit(&mut self, now: i64) {
        self.pending_edit.get_or_insert(now);
        self.last_edit = now;
    }

    pub(crate) fn advance(&mut self, now: i64, timeout: i64) -> Option<SessionWrite> {
        let closed = self
            .open
            .take_if(|open| now >= open.end_bound(timeout))
            .map(|open| open.write(now, timeout));
        if let Some(first_edit) = self.pending_edit.take() {
            if self.open.is_none() {
                self.next_token += 1;
                self.open = Some(OpenSession {
                    token: self.next_token,
                    start: first_edit,
                    last_edit: first_edit,
                    words_added: 0,
                    words_deleted: 0,
                    pages_added: 0.0,
                    pages_deleted: 0.0,
                    unwritten: false,
                    last_write: None,
                });
            }
            if let Some(open) = self.open.as_mut() {
                open.last_edit = self.last_edit;
                open.unwritten = true;
            }
            self.needs_sample = true;
        }
        closed
    }

    pub(crate) fn sample_due(&self, at: Instant) -> bool {
        self.baseline.is_none()
            || (self.needs_sample
                && self
                    .last_sample
                    .is_none_or(|last| at.duration_since(last) >= SAMPLE_INTERVAL))
    }

    pub(crate) fn apply_sample(&mut self, words: i64, pages: f64, at: Instant) {
        if let (Some((base_words, base_pages)), Some(open)) = (self.baseline, self.open.as_mut()) {
            let word_delta = words - base_words;
            let page_delta = pages - base_pages;
            open.words_added += word_delta.max(0);
            open.words_deleted += (-word_delta).max(0);
            open.pages_added += page_delta.max(0.0);
            open.pages_deleted += (-page_delta).max(0.0);
            open.unwritten = true;
        }
        self.baseline = Some((words, pages));
        self.needs_sample = false;
        self.last_sample = Some(at);
    }

    pub(crate) fn checkpoint(
        &mut self,
        now: i64,
        timeout: i64,
        at: Instant,
    ) -> Option<SessionWrite> {
        let open = self.open.as_mut()?;
        if !open.unwritten
            || open
                .last_write
                .is_some_and(|last| at.duration_since(last) < WRITE_INTERVAL)
        {
            return None;
        }
        open.unwritten = false;
        open.last_write = Some(at);
        Some(open.write(now, timeout))
    }

    pub(crate) fn finish(&mut self, now: i64, timeout: i64) -> Option<SessionWrite> {
        self.pending_edit = None;
        self.needs_sample = false;
        self.open.take().map(|open| open.write(now, timeout))
    }

    pub(crate) fn reset_baseline(&mut self) {
        self.baseline = None;
    }

    pub(crate) fn wake_after(&self) -> Option<Duration> {
        (self.open.is_some() || self.needs_sample).then_some(SAMPLE_INTERVAL)
    }
}

pub(crate) struct WritingStats {
    pub(crate) store: store::StatsStore,
    pub(crate) tracker: Tracker,
    pub(crate) snapshot: Arc<Snapshot>,
    pub(crate) notice: Option<String>,
    pub(crate) sprint: Option<i64>,
}

fn final_draft_stats_file() -> Option<(String, PathBuf)> {
    let root = directories::BaseDirs::new()?.data_dir().join("Final Draft");
    std::fs::read_dir(root)
        .ok()?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("Final Draft") {
                return None;
            }
            let path = entry.path().join("Data").join("productivity.db");
            let modified = std::fs::metadata(&path).ok()?;
            if !modified.is_file() {
                return None;
            }
            Some((modified.modified().ok()?, name, path))
        })
        .max_by_key(|(modified, _, _)| *modified)
        .map(|(_, name, path)| (name, path))
}

impl WritingStats {
    pub(crate) fn start() -> Self {
        Self {
            store: store::StatsStore::start(),
            tracker: Tracker::default(),
            snapshot: Arc::default(),
            notice: None,
            sprint: None,
        }
    }
}

impl crate::app::ScriptCraftApp {
    fn stats_timeout(&self) -> i64 {
        i64::from(self.settings_store.stats_timeout_minutes()) * 60
    }

    fn stats_send_session(&mut self, mut write: SessionWrite) {
        write.document_id = self
            .session
            .project()
            .preservation
            .as_ref()
            .and_then(|state| {
                state
                    .identities
                    .iter()
                    .find(|identity| {
                        identity.domain
                            == scriptcraft_model::preservation::ForeignIdDomain::Document
                    })
                    .map(|identity| identity.value.clone())
            });
        self.writing_stats.store.send(StatsRequest::Session(write));
    }

    pub(crate) fn stats_tick(&mut self, ctx: &eframe::egui::Context) {
        while let Some(event) = self.writing_stats.store.try_event() {
            match event {
                StatsEvent::Snapshot(snapshot) => self.writing_stats.snapshot = snapshot,
                StatsEvent::Imported(Ok(count)) => {
                    self.writing_stats.notice = Some(format!("Imported {count} sessions."));
                }
                StatsEvent::Imported(Err(error)) => {
                    self.writing_stats.notice = Some(format!("Import failed: {error}"));
                }
            }
        }
        let now = unix_now();
        let timeout = self.stats_timeout();
        let at = Instant::now();
        if let Some(write) = self.writing_stats.tracker.advance(now, timeout) {
            self.stats_send_session(write);
        }
        if self.writing_stats.tracker.sample_due(at)
            && self.root_document_view == crate::app::RootDocumentView::Script
            && self.pending_fdx_open.is_none()
            && !self.replacement_open_pending()
        {
            if let Ok(layout) = self.layout_for_render(scriptcraft_commands::EditorSurface::Body) {
                let pages = scriptcraft_layout::body_page_extent(&layout)
                    .ok()
                    .flatten()
                    .unwrap_or(0.0);
                let words = count_words(self.session.project());
                self.writing_stats.tracker.apply_sample(words, pages, at);
            }
        }
        if let Some(write) = self.writing_stats.tracker.checkpoint(now, timeout, at) {
            self.stats_send_session(write);
        }
        let progress = self.sprint_timer.sprint_progress(self.timer_now());
        match (self.writing_stats.sprint, progress) {
            (None, Some((goal_seconds, active))) => {
                self.writing_stats.store.send(StatsRequest::SprintStart {
                    start: now - active,
                    goal_seconds,
                });
                self.writing_stats.sprint = Some(active);
            }
            (Some(_), Some((_, active))) => self.writing_stats.sprint = Some(active),
            (Some(last), None) => {
                let actual_seconds = self.sprint_timer.completed_seconds().unwrap_or(last);
                self.writing_stats.store.send(StatsRequest::SprintEnd {
                    end: now,
                    actual_seconds,
                });
                self.writing_stats.sprint = None;
            }
            (None, None) => {}
        }
        if let Some(delay) = self.writing_stats.tracker.wake_after() {
            ctx.request_repaint_after(delay);
        }
    }

    pub(crate) fn stats_shutdown(&mut self) {
        let now = unix_now();
        let timeout = self.stats_timeout();
        if let Some(write) = self.writing_stats.tracker.finish(now, timeout) {
            self.stats_send_session(write);
        }
        if let Some(actual_seconds) = self.writing_stats.sprint.take() {
            self.writing_stats.store.send(StatsRequest::SprintEnd {
                end: now,
                actual_seconds,
            });
        }
        self.writing_stats.store.shutdown(now);
    }

    pub(crate) fn stats_import_native(&mut self) {
        #[cfg(target_os = "macos")]
        {
            use crate::platform::macos::macos_native_dialogs::{
                NativeFilePanelContinuation, NativeFilePanelRequest,
            };
            if self
                .native_operation_coordinator
                .present_file_panel(NativeFilePanelRequest {
                    continuation: NativeFilePanelContinuation::StatsImport,
                    title: "Import Writing Stats",
                    default_filename: "productivity.db",
                    allowed_extensions: &["db"],
                    include_title_page: false,
                })
                .is_err()
            {
                self.writing_stats.notice =
                    Some("The file panel could not be presented.".to_owned());
            }
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Writing stats database", &["db"])
            .pick_file()
        {
            self.writing_stats.notice = None;
            self.writing_stats.store.send(StatsRequest::Import(path));
        }
    }

    pub(crate) fn stats_import_from_final_draft(&mut self, ctx: &eframe::egui::Context) {
        self.writing_stats.notice = None;
        self.writing_stats_window
            .get_or_insert_with(Default::default);
        self.writing_stats_focus_requested = true;
        ctx.request_repaint();
        let Some((name, path)) = final_draft_stats_file() else {
            self.stats_import_native();
            return;
        };
        let answer = rfd::MessageDialog::new()
            .set_title("Import Writing Stats")
            .set_description(format!(
                "Import your writing history from {name}?\n\nSessions already in ScriptCraft are skipped. Final Draft's file is not changed."
            ))
            .set_buttons(rfd::MessageButtons::OkCancel)
            .show();
        if answer == rfd::MessageDialogResult::Ok {
            self.writing_stats.store.send(StatsRequest::Import(path));
        }
    }

    pub(crate) fn stats_note_edit(&mut self) {
        self.writing_stats.tracker.note_edit(unix_now());
    }

    pub(crate) fn stats_document_replaced(&mut self) {
        let write = self
            .writing_stats
            .tracker
            .finish(unix_now(), self.stats_timeout());
        if let Some(write) = write {
            self.stats_send_session(write);
        }
        self.writing_stats.tracker.reset_baseline();
    }
}

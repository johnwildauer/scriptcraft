//! App-owned performance/native diagnostics and status/error bookkeeping.

use super::state::SmartTypeScheduler;
use super::{responsiveness, ScriptCraftApp};
use crate::views::script::RevealIntent;
use crate::settings::SmartTypePreferences;
use eframe::egui;
use scriptcraft_commands::{Command, EditorSurface};
use scriptcraft_fdx as fdx;
use scriptcraft_model::cast_list::CAST_LIST_REFRESH_QUIET_DELAY;
use scriptcraft_session::editing::{EditError, SmartTypeRuntimePolicy};
use std::ops::{Deref, DerefMut};
use std::time::{Duration, Instant};

pub(crate) fn safe_layout_error_category(error: &scriptcraft_layout::LayoutError) -> &'static str {
    use scriptcraft_layout::LayoutErrorKind;
    match &error.kind {
        LayoutErrorKind::Model(_) => "model validation",
        LayoutErrorKind::InvalidProfile => "invalid layout profile",
        LayoutErrorKind::InvalidPosition => "invalid layout position",
        LayoutErrorKind::NoGeometry => "layout geometry unavailable",
        LayoutErrorKind::UnsupportedDocumentLeading => "unsupported document leading",
        LayoutErrorKind::InvalidEffectiveLeading => "invalid effective leading",
        LayoutErrorKind::InvalidSpaceBefore => "invalid SpaceBefore derivation",
        LayoutErrorKind::InvalidGeneratedText => "invalid generated text",
        LayoutErrorKind::GeneratedLineLimitExceeded => "generated text line limit exceeded",
    }
}

#[derive(Debug, Default)]
pub(crate) struct NativeInputDiagnostics {
    pub(crate) pointer_activations: u32,
    pub(crate) received_events: u32,
    pub(crate) dispatched_frames: u32,
    pub(crate) last_event_category: &'static str,
    pub(crate) focused: bool,
    pub(crate) focus_lock_installed: bool,
    pub(crate) dispatch_enabled: bool,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PerformanceMeasurements {
    pub(crate) frames: u64,
    pub(crate) events: u64,
    pub(crate) layout_builds: u64,
    pub(crate) layout_cache_hits: u64,
    pub(crate) painted_pages: u64,
    pub(crate) repaint_requests: u64,
    pub(crate) pages_considered: u64,
    pub(crate) pages_culled: u64,
    pub(crate) lines_submitted: u64,
    pub(crate) selection_spans_submitted: u64,
    pub(crate) metric_culled_lines: u64,
    pub(crate) natural_extent_exceeds_line_box: u64,
    /// Fresh ScriptCraft presentation galleys built from canonical line geometry.
    /// This excludes hits in egui's internal atlas-aware layout cache.
    pub(crate) galleys_built: u64,
    /// Reuses of ScriptCraft-transformed UV-bearing galleys within a pass.
    /// Currently zero by policy: without an atlas identity we rebuild variants.
    pub(crate) galleys_reused: u64,
    pub(crate) element_wraps_built: u64,
    pub(crate) element_wraps_reused: u64,
    pub(crate) layout_identity_changes: u64,
    pub(crate) caret_lookups: u64,
    pub(crate) indexed_interaction_queries: u64,
    pub(crate) linear_interaction_queries: u64,
    pub(crate) interaction_index_entries_examined: u64,
    pub(crate) derived_refresh_attempts: u64,
    pub(crate) derived_refresh_completed: u64,
    pub(crate) derived_refresh_skipped: u64,
    pub(crate) derived_refresh_changed: u64,
    pub(crate) derived_refresh_unchanged: u64,
    pub(crate) derived_refresh_deferred: u64,
    pub(crate) derived_refresh_failed: u64,
    pub(crate) derived_refresh_irrelevant_skips: u64,
    pub(crate) derived_scenes_requested: u64,
    pub(crate) derived_scenes_attempted: u64,
    pub(crate) derived_scenes_changed: u64,
    pub(crate) derived_scenes_unchanged: u64,
    pub(crate) derived_scenes_deferred: u64,
    pub(crate) derived_project_candidate_clones: u64,
    pub(crate) derived_scene_candidate_clones: u64,
    pub(crate) derived_redundant_preservation_clones: u64,
    pub(crate) zoom_anchor_capture_successes: u64,
    pub(crate) zoom_anchor_capture_misses: u64,
    pub(crate) zoom_manual_scroll_cancellations: u64,
    pub(crate) zoom_compensations_queued: u64,
    pub(crate) zoom_geometry_published: u64,
    pub(crate) zoom_anchor_consumed: u64,
    pub(crate) frame_nanos: u128,
    pub(crate) event_nanos: u128,
    pub(crate) layout_nanos: u128,
    pub(crate) layout_lookup_nanos: u128,
    pub(crate) element_wrap_nanos: u128,
    pub(crate) paint_nanos: u128,
    pub(crate) caret_lookup_nanos: u128,
    pub(crate) derived_refresh_nanos: u128,
}

impl PerformanceMeasurements {
    fn delta_since(self, baseline: Self) -> Self {
        Self {
            frames: self.frames.saturating_sub(baseline.frames),
            events: self.events.saturating_sub(baseline.events),
            layout_builds: self.layout_builds.saturating_sub(baseline.layout_builds),
            layout_cache_hits: self
                .layout_cache_hits
                .saturating_sub(baseline.layout_cache_hits),
            painted_pages: self.painted_pages.saturating_sub(baseline.painted_pages),
            repaint_requests: self
                .repaint_requests
                .saturating_sub(baseline.repaint_requests),
            pages_considered: self
                .pages_considered
                .saturating_sub(baseline.pages_considered),
            pages_culled: self.pages_culled.saturating_sub(baseline.pages_culled),
            lines_submitted: self
                .lines_submitted
                .saturating_sub(baseline.lines_submitted),
            selection_spans_submitted: self
                .selection_spans_submitted
                .saturating_sub(baseline.selection_spans_submitted),
            metric_culled_lines: self
                .metric_culled_lines
                .saturating_sub(baseline.metric_culled_lines),
            natural_extent_exceeds_line_box: self
                .natural_extent_exceeds_line_box
                .saturating_sub(baseline.natural_extent_exceeds_line_box),
            galleys_built: self.galleys_built.saturating_sub(baseline.galleys_built),
            galleys_reused: self.galleys_reused.saturating_sub(baseline.galleys_reused),
            element_wraps_built: self
                .element_wraps_built
                .saturating_sub(baseline.element_wraps_built),
            element_wraps_reused: self
                .element_wraps_reused
                .saturating_sub(baseline.element_wraps_reused),
            layout_identity_changes: self
                .layout_identity_changes
                .saturating_sub(baseline.layout_identity_changes),
            caret_lookups: self.caret_lookups.saturating_sub(baseline.caret_lookups),
            indexed_interaction_queries: self
                .indexed_interaction_queries
                .saturating_sub(baseline.indexed_interaction_queries),
            linear_interaction_queries: self
                .linear_interaction_queries
                .saturating_sub(baseline.linear_interaction_queries),
            interaction_index_entries_examined: self
                .interaction_index_entries_examined
                .saturating_sub(baseline.interaction_index_entries_examined),
            derived_refresh_attempts: self
                .derived_refresh_attempts
                .saturating_sub(baseline.derived_refresh_attempts),
            derived_refresh_completed: self
                .derived_refresh_completed
                .saturating_sub(baseline.derived_refresh_completed),
            derived_refresh_skipped: self
                .derived_refresh_skipped
                .saturating_sub(baseline.derived_refresh_skipped),
            derived_refresh_changed: self
                .derived_refresh_changed
                .saturating_sub(baseline.derived_refresh_changed),
            derived_refresh_unchanged: self
                .derived_refresh_unchanged
                .saturating_sub(baseline.derived_refresh_unchanged),
            derived_refresh_deferred: self
                .derived_refresh_deferred
                .saturating_sub(baseline.derived_refresh_deferred),
            derived_refresh_failed: self
                .derived_refresh_failed
                .saturating_sub(baseline.derived_refresh_failed),
            derived_refresh_irrelevant_skips: self
                .derived_refresh_irrelevant_skips
                .saturating_sub(baseline.derived_refresh_irrelevant_skips),
            derived_scenes_requested: self
                .derived_scenes_requested
                .saturating_sub(baseline.derived_scenes_requested),
            derived_scenes_attempted: self
                .derived_scenes_attempted
                .saturating_sub(baseline.derived_scenes_attempted),
            derived_scenes_changed: self
                .derived_scenes_changed
                .saturating_sub(baseline.derived_scenes_changed),
            derived_scenes_unchanged: self
                .derived_scenes_unchanged
                .saturating_sub(baseline.derived_scenes_unchanged),
            derived_scenes_deferred: self
                .derived_scenes_deferred
                .saturating_sub(baseline.derived_scenes_deferred),
            derived_project_candidate_clones: self
                .derived_project_candidate_clones
                .saturating_sub(baseline.derived_project_candidate_clones),
            derived_scene_candidate_clones: self
                .derived_scene_candidate_clones
                .saturating_sub(baseline.derived_scene_candidate_clones),
            derived_redundant_preservation_clones: self
                .derived_redundant_preservation_clones
                .saturating_sub(baseline.derived_redundant_preservation_clones),
            zoom_anchor_capture_successes: self
                .zoom_anchor_capture_successes
                .saturating_sub(baseline.zoom_anchor_capture_successes),
            zoom_anchor_capture_misses: self
                .zoom_anchor_capture_misses
                .saturating_sub(baseline.zoom_anchor_capture_misses),
            zoom_manual_scroll_cancellations: self
                .zoom_manual_scroll_cancellations
                .saturating_sub(baseline.zoom_manual_scroll_cancellations),
            zoom_compensations_queued: self
                .zoom_compensations_queued
                .saturating_sub(baseline.zoom_compensations_queued),
            zoom_geometry_published: self
                .zoom_geometry_published
                .saturating_sub(baseline.zoom_geometry_published),
            zoom_anchor_consumed: self
                .zoom_anchor_consumed
                .saturating_sub(baseline.zoom_anchor_consumed),
            frame_nanos: self.frame_nanos.saturating_sub(baseline.frame_nanos),
            event_nanos: self.event_nanos.saturating_sub(baseline.event_nanos),
            layout_nanos: self.layout_nanos.saturating_sub(baseline.layout_nanos),
            layout_lookup_nanos: self
                .layout_lookup_nanos
                .saturating_sub(baseline.layout_lookup_nanos),
            element_wrap_nanos: self
                .element_wrap_nanos
                .saturating_sub(baseline.element_wrap_nanos),
            paint_nanos: self.paint_nanos.saturating_sub(baseline.paint_nanos),
            caret_lookup_nanos: self
                .caret_lookup_nanos
                .saturating_sub(baseline.caret_lookup_nanos),
            derived_refresh_nanos: self
                .derived_refresh_nanos
                .saturating_sub(baseline.derived_refresh_nanos),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BenchmarkOperation {
    General,
}

impl BenchmarkOperation {
    fn label(self) -> &'static str {
        match self {
            Self::General => "general",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PerformanceDiagnostics {
    totals: PerformanceMeasurements,
    benchmark_start: PerformanceMeasurements,
    benchmark_operation: BenchmarkOperation,
}

pub(crate) fn add_performance_counter(counter: &mut u64, amount: u64) {
    *counter = counter.saturating_add(amount);
}

pub(crate) fn add_performance_nanos(total: &mut u128, amount: u128) {
    *total = total.saturating_add(amount);
}

impl Default for PerformanceDiagnostics {
    fn default() -> Self {
        Self {
            totals: PerformanceMeasurements::default(),
            benchmark_start: PerformanceMeasurements::default(),
            benchmark_operation: BenchmarkOperation::General,
        }
    }
}

impl std::ops::Deref for PerformanceDiagnostics {
    type Target = PerformanceMeasurements;

    fn deref(&self) -> &Self::Target {
        &self.totals
    }
}

impl std::ops::DerefMut for PerformanceDiagnostics {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.totals
    }
}

impl PerformanceDiagnostics {
    fn benchmark_delta(&self) -> PerformanceMeasurements {
        self.totals.delta_since(self.benchmark_start)
    }

    #[allow(dead_code)] // Retained instrumentation is intentionally not displayed.
    fn safe_summary(&self) -> String {
        let build_profile = if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        };
        let totals = self.totals;
        let benchmark = self.benchmark_delta();
        format!(
            "profile={build_profile} operation={} frames={} events={} layouts={} cache-hits={} layout-identity-changes={} pages-considered={} pages-culled={} pages-painted={} lines={} selection-spans={} metric-culled-lines={} natural-metric-outside-line-box={} galleys-built={} galleys-reused={} wraps-built={} wraps-reused={} caret-lookups={} interaction-indexed={} interaction-linear={} interaction-index-entries={} derived-attempted={} derived-completed={} derived-skipped={} derived-irrelevant-skips={} derived-changed={} derived-unchanged={} derived-deferred={} derived-failed={} derived-scenes-requested={} derived-scenes-attempted={} derived-scenes-changed={} derived-scenes-unchanged={} derived-scenes-deferred={} derived-project-candidates={} derived-scene-candidates={} derived-redundant-preservation-clones={} zoom-anchor-capture-success={} zoom-anchor-capture-miss={} zoom-scroll-canceled={} zoom-compensation-queued={} zoom-geometry-published={} zoom-anchor-consumed={} frame-ns={} event-ns={} layout-lookup-ns={} element-wrap-ns={} page-paint-ns={} caret-lookup-ns={} derived-refresh-ns={} benchmark-frames={} benchmark-layouts={} benchmark-pages-painted={} benchmark-wraps-built={} benchmark-linear-queries={} benchmark-indexed-queries={} benchmark-index-entries={}",
            self.benchmark_operation.label(),
            totals.frames,
            totals.events,
            totals.layout_builds,
            totals.layout_cache_hits,
            totals.layout_identity_changes,
            totals.pages_considered,
            totals.pages_culled,
            totals.painted_pages,
            totals.lines_submitted,
            totals.selection_spans_submitted,
            totals.metric_culled_lines,
            totals.natural_extent_exceeds_line_box,
            totals.galleys_built,
            totals.galleys_reused,
            totals.element_wraps_built,
            totals.element_wraps_reused,
            totals.caret_lookups,
            totals.indexed_interaction_queries,
            totals.linear_interaction_queries,
            totals.interaction_index_entries_examined,
            totals.derived_refresh_attempts,
            totals.derived_refresh_completed,
            totals.derived_refresh_skipped,
            totals.derived_refresh_irrelevant_skips,
            totals.derived_refresh_changed,
            totals.derived_refresh_unchanged,
            totals.derived_refresh_deferred,
            totals.derived_refresh_failed,
            totals.derived_scenes_requested,
            totals.derived_scenes_attempted,
            totals.derived_scenes_changed,
            totals.derived_scenes_unchanged,
            totals.derived_scenes_deferred,
            totals.derived_project_candidate_clones,
            totals.derived_scene_candidate_clones,
            totals.derived_redundant_preservation_clones,
            totals.zoom_anchor_capture_successes,
            totals.zoom_anchor_capture_misses,
            totals.zoom_manual_scroll_cancellations,
            totals.zoom_compensations_queued,
            totals.zoom_geometry_published,
            totals.zoom_anchor_consumed,
            totals.frame_nanos,
            totals.event_nanos,
            totals.layout_lookup_nanos,
            totals.element_wrap_nanos,
            totals.paint_nanos,
            totals.caret_lookup_nanos,
            totals.derived_refresh_nanos,
            benchmark.frames,
            benchmark.layout_builds,
            benchmark.painted_pages,
            benchmark.element_wraps_built,
            benchmark.linear_interaction_queries,
            benchmark.indexed_interaction_queries,
            benchmark.interaction_index_entries_examined
        )
    }
}

fn scheduled_refresh_failure_status(category: &'static str) -> String {
    format!(
        "CAST_LIST_REFRESH_FAILED: retry suspended until relevant document changes; category={category}; screenplay unchanged"
    )
}

pub(crate) fn smart_type_runtime_policy(
    preferences: SmartTypePreferences,
) -> SmartTypeRuntimePolicy {
    SmartTypeRuntimePolicy {
        enabled: preferences.smart_type_show_window,
        scene_matching: preferences.smart_type_scene_matching,
        transition_matching: preferences.smart_type_transition_matching,
        character_matching: preferences.smart_type_character_matching,
        sort_characters_by_dialogue_count: preferences
            .smart_type_sort_characters_by_dialogue_count,
        character_extension_tab: preferences.smart_type_character_extension_tab,
    }
}

fn quiet_deadline(now: Instant) -> Instant {
    now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY).unwrap_or(now)
}

fn reconcile_smart_type_job(
    observed_generation: &mut u64,
    deadline: &mut Option<Instant>,
    generation: u64,
    retryable: bool,
    now: Instant,
) {
    if generation != *observed_generation {
        *observed_generation = generation;
        *deadline = retryable.then(|| quiet_deadline(now));
    } else if !retryable {
        *deadline = None;
    } else if deadline.is_none() {
        *deadline = Some(quiet_deadline(now));
    }
}

impl ScriptCraftApp {
    pub(crate) fn request_repaint(&mut self, ctx: &egui::Context) {
        self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
        ctx.request_repaint();
    }

    pub(crate) fn schedule_sprint_timer_repaint(&mut self, ctx: &egui::Context, now: Duration) {
        if let Some(delay) = self.sprint_timer.next_repaint_delay(now) {
            self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
            ctx.request_repaint_after(delay);
        }
    }

    pub(crate) fn schedule_focus_mode_repaint(&mut self, ctx: &egui::Context, now: Duration) {
        if let Some(delay) = self.focus_mode.next_repaint_delay(now) {
            self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
            ctx.request_repaint_after(delay);
        }
    }

    pub(crate) fn synchronize_cast_list_scheduler(&mut self, now: Instant) {
        let pending = self.session.pending_derived_work_summary();
        self.observed_cast_list_mutation_token = self.session.mutation_token();
        self.next_cast_list_refresh = if pending.retryable {
            Some(if pending.complete {
                now
            } else {
                now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY)
                    .unwrap_or(now)
            })
        } else {
            None
        };
    }

    pub(crate) fn synchronize_smart_type_scheduler(&mut self, now: Instant) {
        if !self.session.smart_type_runtime_policy().enabled {
            self.smart_type_scheduler = SmartTypeScheduler::default();
            return;
        }
        let identity = self.session.project().layout_identity().clone();
        let identity_changed = self
            .smart_type_scheduler
            .document_identity
            .as_ref()
            .is_none_or(|observed| !std::sync::Arc::ptr_eq(observed, &identity));
        if identity_changed {
            self.smart_type_scheduler = SmartTypeScheduler {
                document_identity: Some(identity),
                ..SmartTypeScheduler::default()
            };
        }

        let projection = self.session.smart_type_projection_work_summary();
        reconcile_smart_type_job(
            &mut self.smart_type_scheduler.observed_projection_generation,
            &mut self.smart_type_scheduler.projection_deadline,
            projection.generation,
            projection.retryable,
            now,
        );
        if self.session.smart_type_learning_allowed() {
            let learning = self.session.smart_type_learning_work_summary();
            reconcile_smart_type_job(
                &mut self.smart_type_scheduler.observed_learning_generation,
                &mut self.smart_type_scheduler.learning_deadline,
                learning.generation,
                learning.retryable,
                now,
            );
        } else {
            self.smart_type_scheduler.learning_deadline = None;
        }
        if self
            .session
            .smart_type_runtime_policy()
            .sort_characters_by_dialogue_count
        {
            let ranking = self.session.smart_type_ranking_work_summary();
            reconcile_smart_type_job(
                &mut self.smart_type_scheduler.observed_ranking_generation,
                &mut self.smart_type_scheduler.ranking_deadline,
                ranking.generation,
                ranking.retryable,
                now,
            );
        } else {
            self.smart_type_scheduler.ranking_deadline = None;
        }
    }

    /// One atomic preference publication followed by one policy/job reconciliation.
    pub(crate) fn apply_smart_type_preferences(
        &mut self,
        updated: SmartTypePreferences,
        now: Instant,
    ) -> bool {
        if !self.settings_store.set_smart_type_preferences(updated) {
            return false;
        }
        self.session
            .set_smart_type_runtime_policy(smart_type_runtime_policy(updated));
        self.smart_type_popup_state.reset();
        self.dismiss_smart_type_popup();
        self.synchronize_smart_type_scheduler(now);
        true
    }

    /// Binds the existing Lists surface's learning pause to this document.
    pub(crate) fn set_smart_type_learning_pause(&mut self, paused: bool, now: Instant) {
        let identity = self.session.project().layout_identity().clone();
        if paused {
            if self
                .smart_type_learning_pause_owner
                .as_ref()
                .is_some_and(|owner| std::sync::Arc::ptr_eq(owner, &identity))
            {
                return;
            }
            self.session.set_smart_type_learning_paused(true);
            self.smart_type_learning_pause_owner = Some(identity);
            self.smart_type_scheduler.learning_deadline = None;
        } else {
            let Some(owner) = self.smart_type_learning_pause_owner.take() else {
                return;
            };
            if std::sync::Arc::ptr_eq(&owner, &identity) {
                self.session.set_smart_type_learning_paused(false);
                self.synchronize_smart_type_scheduler(now);
            }
        }
    }

    /// Clears transient ownership during authorized teardown without resuming work.
    pub(crate) fn discard_smart_type_jobs_and_pause(&mut self) {
        self.smart_type_scheduler = SmartTypeScheduler::default();
        self.smart_type_learning_pause_owner = None;
    }

    /// Runs the disposable live-list projection only after the shared quiet
    /// interval. Preset lists remain immediately queryable while this is pending.
    pub(crate) fn refresh_smart_type_projection_on_schedule(
        &mut self,
        ctx: &egui::Context,
        now: Instant,
    ) {
        let policy = self.session.smart_type_runtime_policy();
        if !policy.enabled {
            self.smart_type_scheduler = SmartTypeScheduler::default();
            return;
        }
        let learning_allowed = self.session.smart_type_learning_allowed();
        if !learning_allowed {
            self.smart_type_scheduler.learning_deadline = None;
        }
        if !policy.sort_characters_by_dialogue_count {
            self.smart_type_scheduler.ranking_deadline = None;
        }
        let document_identity = self.session.project().layout_identity();
        let identity_changed = self.smart_type_scheduler.document_identity.as_ref()
            .is_none_or(|observed| !std::sync::Arc::ptr_eq(observed, document_identity));
        if identity_changed {
            self.synchronize_smart_type_scheduler(now);
            return;
        }
        self.synchronize_smart_type_scheduler(now);

        let mut visible_changed = false;
        let projection = self.session.smart_type_projection_work_summary();
        if projection.retryable
            && projection.generation == self.smart_type_scheduler.observed_projection_generation
            && self.smart_type_scheduler.projection_deadline.is_some_and(|deadline| now >= deadline)
        {
            self.smart_type_scheduler.projection_deadline = None;
            visible_changed |= self.session.refresh_smart_type_projection().changed;
        }

        if learning_allowed {
            let learning = self.session.smart_type_learning_work_summary();
            if learning.retryable
                && learning.generation == self.smart_type_scheduler.observed_learning_generation
                && self.smart_type_scheduler.learning_deadline.is_some_and(|deadline| now >= deadline)
            {
                self.smart_type_scheduler.learning_deadline = None;
                let before_mutation = self.session.mutation_token();
                let request = self.session.smart_type_catch_up_request();
                let _ = self.session.catch_up_smart_type(request);
                visible_changed |= self.session.mutation_token() != before_mutation;
                let settled = self.session.smart_type_learning_work_summary();
                reconcile_smart_type_job(
                    &mut self.smart_type_scheduler.observed_learning_generation,
                    &mut self.smart_type_scheduler.learning_deadline,
                    settled.generation,
                    settled.retryable,
                    now,
                );
            }
        }

        if policy.sort_characters_by_dialogue_count {
            // Observe ranking only after a possible learning publication, so no
            // pre-publication generation can authorize stale count/order work.
            let ranking = self.session.smart_type_ranking_work_summary();
            reconcile_smart_type_job(
                &mut self.smart_type_scheduler.observed_ranking_generation,
                &mut self.smart_type_scheduler.ranking_deadline,
                ranking.generation,
                ranking.retryable,
                now,
            );
            if ranking.retryable
                && self.smart_type_scheduler.ranking_deadline.is_some_and(|deadline| now >= deadline)
            {
                self.smart_type_scheduler.ranking_deadline = None;
                visible_changed |= self.session.refresh_smart_type_ranking().changed;
                let settled = self.session.smart_type_ranking_work_summary();
                reconcile_smart_type_job(
                    &mut self.smart_type_scheduler.observed_ranking_generation,
                    &mut self.smart_type_scheduler.ranking_deadline,
                    settled.generation,
                    settled.retryable,
                    now,
                );
            }
        } else {
            self.smart_type_scheduler.ranking_deadline = None;
        }

        if visible_changed {
            self.request_repaint(ctx);
        } else if let Some(deadline) = [
            self.smart_type_scheduler.projection_deadline,
            self.smart_type_scheduler.learning_deadline,
            self.smart_type_scheduler.ranking_deadline,
        ]
        .into_iter()
        .flatten()
        .min()
        {
            self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    pub(crate) fn synchronize_speech_relationship_scheduler(&mut self, now: Instant) {
        let pending = self.session.speech_relationship_projection_work_summary();
        self.observed_speech_relationship_generation = pending.generation;
        self.observed_speech_relationship_document_identity =
            Some(self.session.project().layout_identity().clone());
        self.next_speech_relationship_refresh = pending.retryable.then_some(now);
    }

    /// Publishes a fresh immutable relationship snapshot after the shared quiet interval.
    pub(crate) fn refresh_speech_relationship_projection_on_schedule(
        &mut self,
        ctx: &egui::Context,
        now: Instant,
    ) {
        let pending = self.session.speech_relationship_projection_work_summary();
        let document_identity = self.session.project().layout_identity();
        let identity_changed = self
            .observed_speech_relationship_document_identity
            .as_ref()
            .is_none_or(|observed| !std::sync::Arc::ptr_eq(observed, document_identity));
        if identity_changed {
            self.observed_speech_relationship_document_identity = Some(document_identity.clone());
            self.observed_speech_relationship_generation = pending.generation;
            self.next_speech_relationship_refresh = pending.retryable.then_some(now);
        } else if pending.generation != self.observed_speech_relationship_generation {
            self.observed_speech_relationship_generation = pending.generation;
            self.next_speech_relationship_refresh = pending.retryable.then(|| {
                now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY).unwrap_or(now)
            });
        }
        if !pending.retryable {
            self.next_speech_relationship_refresh = None;
            return;
        }
        if self.next_speech_relationship_refresh.is_none() {
            self.next_speech_relationship_refresh = Some(now);
        }
        let deadline = self.next_speech_relationship_refresh.unwrap_or(now);
        if now < deadline {
            self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
            return;
        }
        self.next_speech_relationship_refresh = None;
        let outcome = self.session.refresh_speech_relationship_projection();
        if outcome.changed {
            self.request_repaint(ctx);
        }
    }

    pub(crate) fn refresh_cast_lists_on_schedule(&mut self, ctx: &egui::Context, now: Instant) {
        let started = Instant::now();
        let pending = self.session.pending_derived_work_summary();
        let mutation_token = self.session.mutation_token();
        if mutation_token != self.observed_cast_list_mutation_token {
            self.observed_cast_list_mutation_token = mutation_token;
            self.next_cast_list_refresh = if pending.retryable {
                Some(if pending.complete {
                    now
                } else {
                    now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY)
                        .unwrap_or(now)
                })
            } else {
                None
            };
        }

        if !pending.retryable {
            self.next_cast_list_refresh = None;
            self.performance.derived_refresh_skipped =
                self.performance.derived_refresh_skipped.saturating_add(1);
            if !pending.pending {
                self.performance.derived_refresh_irrelevant_skips = self
                    .performance
                    .derived_refresh_irrelevant_skips
                    .saturating_add(1);
            }
            self.performance.derived_refresh_nanos = self
                .performance
                .derived_refresh_nanos
                .saturating_add(started.elapsed().as_nanos());
            return;
        }

        if self.next_cast_list_refresh.is_none() {
            self.next_cast_list_refresh = Some(if pending.complete {
                now
            } else {
                now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY)
                    .unwrap_or(now)
            });
        }
        let deadline = self.next_cast_list_refresh.unwrap_or(now);
        if now < deadline {
            self.performance.derived_refresh_skipped =
                self.performance.derived_refresh_skipped.saturating_add(1);
            self.performance.derived_refresh_nanos = self
                .performance
                .derived_refresh_nanos
                .saturating_add(started.elapsed().as_nanos());
            let remaining = deadline.saturating_duration_since(now);
            self.performance.repaint_requests = self.performance.repaint_requests.saturating_add(1);
            ctx.request_repaint_after(remaining);
            return;
        }

        self.performance.derived_refresh_attempts =
            self.performance.derived_refresh_attempts.saturating_add(1);
        self.next_cast_list_refresh = None;
        match self.session.refresh_cast_lists_with_outcome() {
            Ok(outcome) => {
                self.performance.derived_refresh_completed =
                    self.performance.derived_refresh_completed.saturating_add(1);
                if outcome.changed {
                    self.performance.derived_refresh_changed =
                        self.performance.derived_refresh_changed.saturating_add(1);
                    self.request_repaint(ctx);
                } else {
                    self.performance.derived_refresh_unchanged =
                        self.performance.derived_refresh_unchanged.saturating_add(1);
                }
                if outcome.deferred {
                    self.performance.derived_refresh_deferred =
                        self.performance.derived_refresh_deferred.saturating_add(1);
                }
                add_performance_counter(
                    &mut self.performance.derived_scenes_requested,
                    outcome.requested_scenes,
                );
                add_performance_counter(
                    &mut self.performance.derived_scenes_attempted,
                    outcome.attempted_scenes,
                );
                add_performance_counter(
                    &mut self.performance.derived_scenes_changed,
                    outcome.changed_scenes,
                );
                add_performance_counter(
                    &mut self.performance.derived_scenes_unchanged,
                    outcome.unchanged_scenes,
                );
                add_performance_counter(
                    &mut self.performance.derived_scenes_deferred,
                    outcome.deferred_scenes,
                );
                add_performance_counter(
                    &mut self.performance.derived_project_candidate_clones,
                    outcome.project_candidate_clones,
                );
                add_performance_counter(
                    &mut self.performance.derived_scene_candidate_clones,
                    outcome.scene_candidate_clones,
                );
                add_performance_counter(
                    &mut self.performance.derived_redundant_preservation_clones,
                    outcome.redundant_preservation_clones,
                );
            }
            Err(error) => {
                self.performance.derived_refresh_failed =
                    self.performance.derived_refresh_failed.saturating_add(1);
                self.show_error(scheduled_refresh_failure_status(
                    error.scheduled_refresh_failure_category(),
                ));
            }
        }
        self.performance.derived_refresh_nanos = self
            .performance
            .derived_refresh_nanos
            .saturating_add(started.elapsed().as_nanos());
    }

    pub(crate) fn record_native_event(&mut self, category: &'static str) {
        self.native_input_diagnostics.received_events = self
            .native_input_diagnostics
            .received_events
            .saturating_add(1);
        self.native_input_diagnostics.last_event_category = category;
    }

    pub(crate) fn show_error(&mut self, detail: impl AsRef<str>) {
        let health = self.session_health();
        self.post_diagnostic(&format!("{}; {health}", detail.as_ref()));
    }

    pub(crate) fn show_edit_error(&mut self, error: EditError) {
        if let Some(category) = error.managed_text_mismatch_diagnostic() {
            self.show_error(format!(
                "EDIT_MANAGED_TEXT_MISMATCH: {category}; document unchanged"
            ));
        } else {
            let code = match error {
                EditError::InvalidElement => "EDIT_INVALID_ELEMENT",
                EditError::InvalidUtf8Boundary => "EDIT_INVALID_TEXT_BOUNDARY",
                EditError::InvalidSelection => "EDIT_INVALID_SELECTION",
                EditError::EmptyHistory => "EDIT_EMPTY_HISTORY",
                EditError::TextTooLong => "EDIT_TEXT_LIMIT",
                EditError::TooManyElements => "EDIT_ELEMENT_LIMIT",
                EditError::InlineAltsRoleChange => "EDIT_INLINE_ALTS_ROLE_CHANGE",
                EditError::Preservation(_) => "EDIT_PRESERVATION_CONSTRAINT",
                EditError::InvalidDefinitionCandidate => "EDIT_INVALID_DEFINITION_CANDIDATE",
                EditError::SmartTypeCompletionRejected => "EDIT_SMARTTYPE_COMPLETION_REJECTED",
                EditError::SmartTypeSettingsRejected => "EDIT_SMARTTYPE_SETTINGS_REJECTED",
                EditError::DialogueContinuationSettingsRejected => "EDIT_DIALOGUE_SETTINGS_REJECTED",
                EditError::IgnoredWordsRejected => "EDIT_IGNORED_WORDS_REJECTED",
                EditError::CastList(_) => "EDIT_CAST_LIST_CONSTRAINT",
                EditError::FormattedText(_) => "EDIT_FORMATTING_CONSTRAINT",
                EditError::Model(_) => "EDIT_MODEL_VALIDATION",
            };
            self.show_error(format!("{code}; document unchanged"));
        }
    }

    fn session_health(&self) -> String {
        let validation = match self.session.validate() {
            Ok(()) => "session valid",
            Err(_) => "session validation failed",
        };
        let serialization = if fdx::write_v6(self.session.project()).is_ok() {
            "FDX projection valid"
        } else {
            "FDX projection unavailable"
        };
        format!("{validation}; {serialization}")
    }

    pub(crate) fn clear_error(&mut self) {
        self.pending_diagnostic_commands
            .push_back(Command::UiStatusSet { message: None });
    }

    pub(crate) fn mutate(&mut self, result: Result<(), EditError>, reveal_intent: RevealIntent) {
        match result {
            Ok(()) => {
                let surface = self.active_editor_surface();
                if surface == EditorSurface::TitlePage && !self.title_view_state_swapped {
                    self.title_view.preferred_vertical_x = None;
                    self.title_view.reveal_intent = reveal_intent;
                } else {
                    self.preferred_vertical_x = None;
                    self.reveal_intent = reveal_intent;
                }
                self.clear_error();
                self.invalidate_surface(surface);
                self.reconcile_body_active_group();
            }
            Err(error) => self.show_edit_error(error),
        }
    }
}

pub(crate) fn measure_root_other_bucket<T>(
    app: &mut ScriptCraftApp,
    bucket: responsiveness::RootOtherBucket,
    work: impl FnOnce(&mut ScriptCraftApp) -> T,
) -> T {
    let started = app.development_mode.then(|| {
        app.responsiveness.begin_other_bucket(bucket);
        Instant::now()
    });
    let result = work(app);
    if let Some(started) = started {
        app.responsiveness
            .end_other_bucket(bucket, started.elapsed());
    }
    result
}

use super::state::SmartTypeScheduler;
use super::ScriptCraftApp;
use crate::settings::SmartTypePreferences;
use eframe::egui;
use scriptcraft_model::cast_list::CAST_LIST_REFRESH_QUIET_DELAY;
use scriptcraft_session::editing::SmartTypeRuntimePolicy;
use std::time::{Duration, Instant};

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
        sort_characters_by_dialogue_count: preferences.smart_type_sort_characters_by_dialogue_count,
        character_extension_tab: preferences.smart_type_character_extension_tab,
    }
}

fn quiet_deadline(now: Instant) -> Instant {
    now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY)
        .unwrap_or(now)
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
        ctx.request_repaint();
    }

    pub(crate) fn schedule_sprint_timer_repaint(&mut self, ctx: &egui::Context, now: Duration) {
        if let Some(delay) = self.sprint_timer.next_repaint_delay(now) {
            ctx.request_repaint_after(delay);
        }
    }

    pub(crate) fn schedule_focus_mode_repaint(&mut self, ctx: &egui::Context, now: Duration) {
        if let Some(delay) = self.focus_mode.next_repaint_delay(now) {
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

    pub(crate) fn discard_smart_type_jobs_and_pause(&mut self) {
        self.smart_type_scheduler = SmartTypeScheduler::default();
        self.smart_type_learning_pause_owner = None;
    }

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
        let identity_changed = self
            .smart_type_scheduler
            .document_identity
            .as_ref()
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
            && self
                .smart_type_scheduler
                .projection_deadline
                .is_some_and(|deadline| now >= deadline)
        {
            self.smart_type_scheduler.projection_deadline = None;
            visible_changed |= self.session.refresh_smart_type_projection().changed;
        }

        if learning_allowed {
            let learning = self.session.smart_type_learning_work_summary();
            if learning.retryable
                && learning.generation == self.smart_type_scheduler.observed_learning_generation
                && self
                    .smart_type_scheduler
                    .learning_deadline
                    .is_some_and(|deadline| now >= deadline)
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
                && self
                    .smart_type_scheduler
                    .ranking_deadline
                    .is_some_and(|deadline| now >= deadline)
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
                now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY)
                    .unwrap_or(now)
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
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
            return;
        }

        self.next_cast_list_refresh = None;
        match self.session.refresh_cast_lists_with_outcome() {
            Ok(outcome) => {
                if outcome.changed {
                    self.request_repaint(ctx);
                }
            }
            Err(error) => {
                self.show_error(scheduled_refresh_failure_status(
                    error.scheduled_refresh_failure_category(),
                ));
            }
        }
    }
}

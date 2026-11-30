//! Application and transient title-surface state plus construction.

use super::diagnostics::{NativeInputDiagnostics, PerformanceDiagnostics};
use super::responsiveness;
use super::startup::StartupDocumentInput;
use crate::chrome::status_bar::{ViewportCenterAnchor, ViewportPageTracker};
use crate::documents::save::fresh_document_title_for_builtin_template;
#[cfg(target_os = "macos")]
use crate::platform::macos::{
    macos_lifecycle, macos_menu, macos_native_dialogs, macos_open_documents,
    macos_print_dialog,
};
use crate::settings::{SettingsStore, SmartTypePreferences};
use crate::views::script::{RevealIntent, RulerState};
use crate::{
    chrome::{
        dynamic_controls::{DynamicElementControls, DynamicIssueSummary},
        focus_mode, menu, theme, toolbar_items::ConfiguredToolbars,
    },
    commands::CachedAppCommandProjection,
    documents::{
        lifecycle::RootCloseLifecycle, open::PendingFdxOpen, replacement, replacement_protocol,
        replacement_transport,
    },
    presentation::{document_font, wheel_zoom},
    widgets::{elements::state::ElementWindowState, script_note::state::ScriptNoteWorkspaceState, sprint_timer},
};
use eframe::egui;
use scriptcraft_commands::{Command, DiagnosticMessage, EditorSurface, ScriptViewMode};
use scriptcraft_layout::{LayoutCache, ScreenplayLayout};
use scriptcraft_model::{cast_list::CAST_LIST_REFRESH_QUIET_DELAY, Project, SmartTypeCategory, SmartTypeIdentity, SmartTypeSettings, StableId};
use scriptcraft_session::editing::{EditPolicy, EditingSession, Position, SmartTypeLearningReport, SmartTypeSettingsBaseline};
use scriptcraft_session::storage::FdxBaseline;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Desktop-owned editable draft. Its identity and expected source values keep a
/// later settings-window submission bound to the Project it was opened for.
#[derive(Debug, Clone)]
pub(crate) struct DialogueContinuationSettingsDraft {
    pub(crate) document_identity: std::sync::Arc<()>,
    pub(crate) expected: scriptcraft_commands::DialogueContinuationSettingsValue,
    pub(crate) updated: scriptcraft_commands::DialogueContinuationSettingsValue,
    pub(crate) automatic_character_continueds: bool,
    pub(crate) bottom_of_page: bool,
    pub(crate) top_of_next: bool,
    pub(crate) dialogue_bottom: String,
    pub(crate) dialogue_top: String,
    pub(crate) dialogue_bottom_touched: bool,
    pub(crate) dialogue_top_touched: bool,
    pub(crate) error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SmartTypeListsTab {
    #[default]
    Lists,
    Options,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SmartTypeListsFocus {
    Entry,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SmartTypeListsError {
    FieldTooLong,
    InvalidField,
    InvalidEntry,
    Unavailable,
    Limit,
    RecognitionUnavailable,
    RebuildIncomplete,
    UnstagedEntry,
    OptionsChanged,
    StaleDocument,
    DocumentRejected,
}

/// Detached Lists/Options state, scoped to one document and one child-window opening.
pub(crate) struct SmartTypeListsDraft {
    pub(crate) document_identity: std::sync::Arc<()>,
    pub(crate) window_instance: std::sync::Arc<()>,
    pub(crate) baseline: SmartTypeSettingsBaseline,
    pub(crate) expected_options: SmartTypePreferences,
    pub(crate) updated_options: SmartTypePreferences,
    pub(crate) updated_settings: SmartTypeSettings,
    pub(crate) tab: SmartTypeListsTab,
    pub(crate) category: SmartTypeCategory,
    pub(crate) selected_identity: Option<SmartTypeIdentity>,
    pub(crate) entry: String,
    pub(crate) focus: SmartTypeListsFocus,
    pub(crate) focus_request: Option<SmartTypeListsFocus>,
    pub(crate) ime_active: bool,
    pub(crate) ime_preedit_active: bool,
    pub(crate) error: Option<SmartTypeListsError>,
    pub(crate) report: Option<SmartTypeLearningReport>,
}

/// Transient Spelling viewport state, scoped to one document and opening.
pub(crate) struct SpellingWindowState {
    pub(crate) document_identity: std::sync::Arc<()>,
    pub(crate) window_instance: std::sync::Arc<()>,
    pub(crate) return_surface: EditorSurface,
    pub(crate) entry: String,
    pub(crate) selected_identity: Option<scriptcraft_model::IgnoredWordIdentity>,
    pub(crate) message: Option<&'static str>,
    pub(crate) ime_preedit_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum RootDocumentView {
    #[default]
    Script,
    BeatBoard,
}

/// Transient title-window presentation state. Semantic selection and all edits
/// remain in the shared EditingSession; only viewport-local interaction state is
/// separate from the body window.
pub(crate) struct TitlePageViewState {
    pub(crate) surface_focused: bool,
    pub(crate) drag_anchor: Option<Position>,
    pub(crate) ime_preedit: String,
    pub(crate) ime_active: bool,
    pub(crate) rendered_revision: Option<u64>,
    pub(crate) reveal_intent: RevealIntent,
    pub(crate) preferred_vertical_x: Option<i64>,
    pub(crate) page_geometry: ViewportPageTracker,
    pub(crate) pending_zoom_anchor: Option<ViewportCenterAnchor>,
    pub(crate) page_scale: Option<f32>,
    pub(crate) effective_pixels_per_point: Option<f32>,
    pub(crate) zoom_percent: u16,
    pub(crate) pinch_zoom_percent: f64,
    pub(crate) caret_blink_focus_generation: u64,
    pub(crate) caret_blink_reset_time: f64,
    pub(crate) wheel_zoom: wheel_zoom::WheelZoomAdapter,
    /// Independent transient page-surface auto-scroll state; Body keeps its own
    /// live state on the application and is never swapped with this Title value.
    pub(crate) auto_scroll: crate::views::script::BodyAutoScrollState,
}

/// Fixed-size identity/generation/deadline record for the three SmartType jobs.
#[derive(Default)]
pub(crate) struct SmartTypeScheduler {
    pub(crate) document_identity: Option<std::sync::Arc<()>>,
    pub(crate) observed_projection_generation: u64,
    pub(crate) observed_learning_generation: u64,
    pub(crate) observed_ranking_generation: u64,
    pub(crate) projection_deadline: Option<Instant>,
    pub(crate) learning_deadline: Option<Instant>,
    pub(crate) ranking_deadline: Option<Instant>,
}

impl SmartTypeScheduler {
    fn for_initial_session(session: &EditingSession, now: Instant) -> Self {
        let mut scheduler = Self {
            document_identity: Some(session.project().layout_identity().clone()),
            ..Self::default()
        };
        let policy = session.smart_type_runtime_policy();
        if !policy.enabled {
            return scheduler;
        }
        let due = now.checked_add(CAST_LIST_REFRESH_QUIET_DELAY).unwrap_or(now);
        let projection = session.smart_type_projection_work_summary();
        scheduler.observed_projection_generation = projection.generation;
        scheduler.projection_deadline = projection.retryable.then_some(due);
        let learning = session.smart_type_learning_work_summary();
        scheduler.observed_learning_generation = learning.generation;
        scheduler.learning_deadline = learning.retryable.then_some(due);
        if policy.sort_characters_by_dialogue_count {
            let ranking = session.smart_type_ranking_work_summary();
            scheduler.observed_ranking_generation = ranking.generation;
            scheduler.ranking_deadline = ranking.retryable.then_some(due);
        }
        scheduler
    }
}

impl Default for TitlePageViewState {
    fn default() -> Self {
        Self {
            surface_focused: false,
            drag_anchor: None,
            ime_preedit: String::new(),
            ime_active: false,
            rendered_revision: None,
            reveal_intent: RevealIntent::None,
            preferred_vertical_x: None,
            page_geometry: ViewportPageTracker::default(),
            pending_zoom_anchor: None,
            page_scale: None,
            effective_pixels_per_point: None,
            zoom_percent: 100,
            pinch_zoom_percent: 100.0,
            caret_blink_focus_generation: 0,
            caret_blink_reset_time: 0.0,
            wheel_zoom: wheel_zoom::WheelZoomAdapter::default(),
            auto_scroll: crate::views::script::BodyAutoScrollState::default(),
        }
    }
}

pub(crate) struct ScriptCraftApp {
    pub(crate) session: EditingSession,
    pub(crate) invisibles: scriptcraft_fdx::InvisiblesState,
    pub(crate) beat_board_view_state: scriptcraft_fdx::BeatBoardViewState,
    pub(crate) story_map_view_state: scriptcraft_fdx::StoryMapViewState,
    pub(crate) story_map_pinch_zoom_percent: f64,
    pub(crate) story_map_resize: crate::views::story_map::StoryMapResizeState,
    pub(crate) story_map_navigation: crate::views::story_map::StoryMapNavigationState,
    pub(crate) story_map_beat_interaction: crate::views::story_map::StoryMapBeatInteractionState,
    pub(crate) beat_drag_coordinator: crate::views::beat_drag::BeatDragCoordinator,
    pub(crate) story_map_projection: crate::views::story_map::StoryMapProjectionState,
    pub(crate) story_map_preview: crate::views::story_map::StoryMapPreviewState,
    pub(crate) story_map_target_dialog: crate::views::story_map::target_dialog::StoryMapTargetDialogState,
    pub(crate) story_map_context_menu: crate::views::story_map::context_menu::StoryMapContextMenuState,
    pub(crate) root_document_view: RootDocumentView,
    pub(crate) beat_pinch_zoom_percent: f64,
    pub(crate) beat_viewport: Option<crate::views::beat_board::geometry::ViewportGeometry>,
    pub(crate) beat_auto_scroll: crate::views::beat_board::BeatAutoScrollState,
    pub(crate) beat_layout_cache: crate::views::beat_board::BeatLayoutCache,
    pub(crate) beat_interaction: crate::views::beat_board::BeatInteraction,
    pub(crate) beat_text: crate::views::beat_board::BeatTextState,
    pub(crate) script_note_workspace: ScriptNoteWorkspaceState,
    pub(crate) script_note_layout_cache: crate::widgets::script_note::cache::ScriptNoteLayoutCache,
    pub(crate) root_close_lifecycle: RootCloseLifecycle,
    #[cfg(target_os = "macos")]
    pub(crate) lifecycle_save_pending: bool,
    #[cfg(target_os = "macos")]
    pub(crate) lifecycle_close_request_pending: bool,
    pub(crate) document_font_store: document_font::DocumentFontStore,
    pub(crate) prepared_document_fonts: Option<document_font::PreparedDocumentFonts>,
    pub(crate) pending_commands: menu::PendingDesktopCommands,
    pub(crate) command_projection_cache: Option<CachedAppCommandProjection>,
    pub(crate) dynamic_controls: Option<DynamicElementControls>,
    pub(crate) reported_dynamic_issue_summary: Option<DynamicIssueSummary>,
    pub(crate) menu_policy: menu::RuntimeMenuPolicy,
    pub(crate) menu_platform_choice: menu::MenuPlatformChoice,
    pub(crate) development_mode: bool,
    pub(crate) configured_toolbars: ConfiguredToolbars,
    pub(crate) settings_store: SettingsStore,
    pub(crate) spelling: super::spelling::SpellingRuntime,
    #[cfg(target_os = "macos")]
    pub(crate) native_menu: Option<macos_menu::NativeMenuController>,
    #[cfg(target_os = "macos")]
    pub(crate) native_lifecycle: Option<macos_lifecycle::NativeLifecycleController>,
    #[cfg(target_os = "macos")]
    pub(crate) native_open_documents: Option<macos_open_documents::NativeOpenDocumentsController>,
    #[cfg(target_os = "macos")]
    pub(crate) native_operation_coordinator: macos_native_dialogs::NativeOperationCoordinator,
    pub(crate) focus_mode: focus_mode::FocusModeController,
    pub(crate) sprint_timer: sprint_timer::SprintTimer,
    pub(crate) timer_popup_surface: EditorSurface,
    pub(crate) timer_body_host_geometry: Option<sprint_timer::geometry::SprintTimerHostGeometry>,
    pub(crate) timer_title_host_geometry: Option<sprint_timer::geometry::SprintTimerHostGeometry>,
    pub(crate) timer_clock_origin: Instant,
    pub(crate) next_cast_list_refresh: Option<Instant>,
    pub(crate) observed_cast_list_mutation_token: u64,
    pub(crate) smart_type_scheduler: SmartTypeScheduler,
    pub(crate) next_speech_relationship_refresh: Option<Instant>,
    pub(crate) observed_speech_relationship_generation: u64,
    pub(crate) observed_speech_relationship_document_identity: Option<std::sync::Arc<()>>,
    /// Desktop-only Lists viewport ownership. Draft contents are never durable or
    /// part of Session history, Project state, or a command payload.
    pub(crate) smart_type_lists_open: bool,
    pub(crate) smart_type_lists_draft: Option<SmartTypeListsDraft>,
    pub(crate) smart_type_lists_focus_requested: bool,
    pub(crate) smart_type_lists_native_close_pending: bool,
    pub(crate) smart_type_lists_return_surface: EditorSurface,
    pub(crate) spelling_window: Option<SpellingWindowState>,
    pub(crate) spelling_context_target: Option<super::spelling::ScriptSpellingContextTarget>,
    pub(crate) spelling_window_focus_requested: bool,
    pub(crate) spelling_window_native_close_pending: bool,
    pub(crate) spelling_work_pending: bool,
    /// Current document identity owning the existing Lists learning pause.
    pub(crate) smart_type_learning_pause_owner: Option<std::sync::Arc<()>>,
    pub(crate) smart_type_popup_document_identity: Option<std::sync::Arc<()>>,
    pub(crate) smart_type_popup_state: crate::views::script::SmartTypePopupState,
    pub(crate) dialogue_continuation_window_open: bool,
    pub(crate) dialogue_continuation_focus_requested: bool,
    pub(crate) dialogue_continuation_native_close_pending: bool,
    pub(crate) dialogue_continuation_return_surface: EditorSurface,
    pub(crate) dialogue_continuation_draft: Option<DialogueContinuationSettingsDraft>,
    pub(crate) notification_sink: sprint_timer::notifications::NativeNotificationSink,
    pub(crate) notification_results:
        Receiver<(u64, sprint_timer::notifications::NotificationResult)>,
    // The bounded event channel is paired with the optional single pending
    // record; a monotonic ID sequence scopes each acknowledged child.
    pub(crate) replacement_open_event_sender: replacement_transport::ReplacementOpenEventSender,
    pub(crate) replacement_open_events: replacement_transport::ReplacementOpenEventReceiver,
    pub(crate) replacement_handoff_ids: replacement_protocol::HandoffIdSequence,
    pub(crate) pending_replacement: Option<replacement::PendingReplacement>,
    pub(crate) replacement_resume_surface: Option<EditorSurface>,
    pub(crate) staged_replacement_open: Option<PathBuf>,
    pub(crate) surface_focused: bool,
    pub(crate) active_editor_surface: EditorSurface,
    pub(crate) active_body_dual_dialogue_group: Option<StableId>,
    pub(crate) title_page_window_open: bool,
    pub(crate) element_windows: ElementWindowState,
    pub(crate) title_page_focus_requested: bool,
    pub(crate) title_viewport_unsupported: bool,
    pub(crate) title_view_reset_pending: bool,
    pub(crate) title_view_state_swapped: bool,
    pub(crate) title_view: TitlePageViewState,
    pub(crate) wheel_zoom: wheel_zoom::WheelZoomAdapter,
    pub(crate) last_status_modifiers: egui::Modifiers,
    pub(crate) drag_anchor: Option<Position>,
    pub(crate) ime_preedit: String,
    pub(crate) ime_active: bool,
    pub(crate) rendered_revision: Option<u64>,
    pub(crate) diagnostic_message: Option<DiagnosticMessage>,
    pub(crate) pending_diagnostic_commands: VecDeque<Command>,
    pub(crate) flushing_diagnostic_commands: bool,
    /// Present only together with the matching FDX storage baseline.
    pub(crate) native_path: Option<PathBuf>,
    /// Fallback while no writable native path exists; this is presentation
    /// identity, not a native path, FDX baseline, or screenplay-content value.
    pub(crate) fresh_document_title: String,
    /// Last published native-window title, not a native path, FDX baseline, or
    /// screenplay-content value.
    pub(crate) native_title: String,
    #[cfg(target_os = "windows")]
    pub(crate) windows_print_session: Option<crate::platform::windows::windows_print::PrintSession>,
    #[cfg(target_os = "windows")]
    pub(crate) windows_print_preparation:
        Option<crate::platform::windows::windows_print::PrintPreparation>,
    pub(crate) native_output_modal_active: bool,
    /// Paired with `native_path`; absent for fresh template-backed sessions.
    pub(crate) fdx_baseline: Option<FdxBaseline>,
    pub(crate) pending_window_restore: Option<scriptcraft_fdx::WindowState>,
    pub(crate) latest_window_state: Option<scriptcraft_fdx::WindowState>,
    pub(crate) pending_fdx_open: Option<PendingFdxOpen>,
    pub(crate) startup_document: Option<StartupDocumentInput>,
    pub(crate) initial_document_slot_finalized: bool,
    pub(crate) startup_document_consumed: bool,
    pub(crate) native_input_diagnostics: NativeInputDiagnostics,
    pub(crate) editor_surface_id: Option<egui::Id>,
    pub(crate) title_editor_surface_id: Option<egui::Id>,
    pub(crate) editor_surface_rect: Option<egui::Rect>,
    pub(crate) body_auto_scroll: crate::views::script::BodyAutoScrollState,
    pub(crate) reveal_intent: RevealIntent,
    pub(crate) preferred_vertical_x: Option<i64>,
    pub(crate) page_geometry: ViewportPageTracker,
    pub(crate) ruler: RulerState,
    pub(crate) pending_zoom_anchor: Option<ViewportCenterAnchor>,
    pub(crate) page_scale: Option<f32>,
    pub(crate) effective_pixels_per_point: Option<f32>,
    pub(crate) zoom_percent: u16,
    pub(crate) pinch_zoom_percent: f64,
    pub(crate) script_view_mode: ScriptViewMode,
    pub(crate) appearance_mode: theme::AppearanceMode,
    pub(crate) appearance_applications: theme::AppearanceApplications,
    pub(crate) theme_palette: theme::ApplicationPalette,
    pub(crate) caret_blink_focus_generation: u64,
    pub(crate) caret_blink_reset_time: f64,
    pub(crate) layout_cache: LayoutCache,
    pub(crate) title_layout_cache: LayoutCache,
    pub(crate) performance: PerformanceDiagnostics,
    pub(crate) responsiveness: responsiveness::ResponsivenessDiagnostics,
    pub(crate) last_layout_identity: Option<std::sync::Weak<ScreenplayLayout>>,
}

impl ScriptCraftApp {
    pub(super) fn new() -> Result<Self, String> {
        let settings_store = SettingsStore::load();
        let appearance_mode = super::startup::appearance_mode_for_theme(settings_store.theme());
        let effective_template = settings_store.effective_template();
        Self::new_with_startup(
            menu::RuntimeMenuPolicy::for_current_target(),
            menu::MenuPlatformChoice::Auto,
            None,
            None,
            effective_template,
            appearance_mode,
            settings_store,
            false,
        )
    }

    pub(super) fn new_with_startup(
        menu_policy: menu::RuntimeMenuPolicy,
        menu_platform_choice: menu::MenuPlatformChoice,
        startup_document: Option<StartupDocumentInput>,
        startup_template: Option<scriptcraft_fdx::BuiltinTemplateId>,
        effective_template_id: scriptcraft_fdx::BuiltinTemplateId,
        appearance_mode: theme::AppearanceMode,
        settings_store: SettingsStore,
        development_mode: bool,
    ) -> Result<Self, String> {
        let configured_toolbars = ConfiguredToolbars::resolve(settings_store.settings());
        let fresh_document_title = fresh_document_title_for_builtin_template(effective_template_id);
        let builtin_document = scriptcraft_fdx::instantiate_builtin_template(effective_template_id)
            .map_err(|error| format!("startup built-in template failed: {error:?}"))?;
        let script_view_mode = Self::script_view_mode_from_fdx(builtin_document.display_mode);
        let invisibles = builtin_document.invisibles;
        let beat_board_view_state = builtin_document.beat_board_view_state;
        let story_map_view_state = builtin_document.story_map_view_state;
        let story_map_pinch_zoom_percent =
            f64::from(story_map_view_state.zoom_milli_percent()) / 1_000.0;
        let project = builtin_document.project;
        let mut session = EditingSession::with_policy(project, EditPolicy::default())
            .map_err(|error| format!("session failed: {error:?}"))?;
        let smart_type_preferences = settings_store.smart_type_preferences();
        session.set_smart_type_runtime_policy(
            super::diagnostics::smart_type_runtime_policy(smart_type_preferences),
        );
        let (notification_sink, notification_results) =
            sprint_timer::notifications::NativeNotificationSink::new();
        // The UI retains the receiver; replacement reader threads get sender
        // clones and request egui repaint only after a successful try_send.
        let (replacement_open_event_sender, replacement_open_events) =
            replacement_transport::event_channel();
        let observed_cast_list_mutation_token = session.mutation_token();
        let next_cast_list_refresh = Some(Instant::now());
        let smart_type_scheduler = SmartTypeScheduler::for_initial_session(&session, Instant::now());
        let observed_speech_relationship_generation =
            session.speech_relationship_projection_work_summary().generation;
        let observed_speech_relationship_document_identity =
            Some(session.project().layout_identity().clone());
        let next_speech_relationship_refresh = Some(Instant::now());
        Ok(Self {
            session,
            invisibles,
            beat_board_view_state,
            story_map_view_state,
            story_map_pinch_zoom_percent,
            story_map_resize: crate::views::story_map::StoryMapResizeState::default(),
            story_map_navigation: crate::views::story_map::StoryMapNavigationState::default(),
            story_map_beat_interaction: crate::views::story_map::StoryMapBeatInteractionState::default(),
            beat_drag_coordinator: crate::views::beat_drag::BeatDragCoordinator::default(),
            story_map_projection: crate::views::story_map::StoryMapProjectionState::default(),
            story_map_preview: crate::views::story_map::StoryMapPreviewState::default(),
            story_map_target_dialog: crate::views::story_map::target_dialog::StoryMapTargetDialogState::default(),
            story_map_context_menu: crate::views::story_map::context_menu::StoryMapContextMenuState::default(),
            root_document_view: RootDocumentView::Script,
            beat_pinch_zoom_percent: f64::from(beat_board_view_state.zoom_milli_percent()) / 1000.0,
            beat_viewport: None,
            beat_auto_scroll: crate::views::beat_board::BeatAutoScrollState::default(),
            beat_layout_cache: crate::views::beat_board::BeatLayoutCache::default(),
            beat_interaction: crate::views::beat_board::BeatInteraction::default(),
            beat_text: crate::views::beat_board::BeatTextState::default(),
            script_note_workspace: ScriptNoteWorkspaceState::default(),
            script_note_layout_cache: crate::widgets::script_note::cache::ScriptNoteLayoutCache::default(),
            root_close_lifecycle: RootCloseLifecycle::default(),
            #[cfg(target_os = "macos")]
            lifecycle_save_pending: false,
            #[cfg(target_os = "macos")]
            lifecycle_close_request_pending: false,
            document_font_store: document_font::DocumentFontStore::default(),
            prepared_document_fonts: None,
            pending_commands: menu::PendingDesktopCommands::default(),
            command_projection_cache: None,
            dynamic_controls: None,
            reported_dynamic_issue_summary: None,
            menu_policy,
            menu_platform_choice,
            development_mode,
            configured_toolbars,
            settings_store,
            spelling: super::spelling::SpellingRuntime::default(),
            #[cfg(target_os = "macos")]
            native_menu: None,
            #[cfg(target_os = "macos")]
            native_lifecycle: None,
            #[cfg(target_os = "macos")]
            native_open_documents: None,
            #[cfg(target_os = "macos")]
            native_operation_coordinator:
                macos_native_dialogs::NativeOperationCoordinator::new(),
            focus_mode: focus_mode::FocusModeController::default(),
            sprint_timer: sprint_timer::SprintTimer::default(),
            timer_popup_surface: EditorSurface::Body,
            timer_body_host_geometry: None,
            timer_title_host_geometry: None,
            timer_clock_origin: Instant::now(),
            next_cast_list_refresh,
            observed_cast_list_mutation_token,
            smart_type_scheduler,
            next_speech_relationship_refresh,
            observed_speech_relationship_generation,
            observed_speech_relationship_document_identity,
            smart_type_lists_open: false,
            smart_type_lists_draft: None,
            smart_type_lists_focus_requested: false,
            smart_type_lists_native_close_pending: false,
            smart_type_lists_return_surface: EditorSurface::Body,
            spelling_window: None,
            spelling_context_target: None,
            spelling_window_focus_requested: false,
            spelling_window_native_close_pending: false,
            spelling_work_pending: false,
            smart_type_learning_pause_owner: None,
            smart_type_popup_document_identity: None,
            smart_type_popup_state: crate::views::script::SmartTypePopupState::default(),
            dialogue_continuation_window_open: false,
            dialogue_continuation_focus_requested: false,
            dialogue_continuation_native_close_pending: false,
            dialogue_continuation_return_surface: EditorSurface::Body,
            dialogue_continuation_draft: None,
            notification_sink,
            notification_results,
            replacement_open_event_sender,
            replacement_open_events,
            replacement_handoff_ids: replacement_protocol::HandoffIdSequence::default(),
            pending_replacement: None,
            replacement_resume_surface: None,
            staged_replacement_open: None,
            surface_focused: false,
            active_editor_surface: EditorSurface::Body,
            active_body_dual_dialogue_group: None,
            title_page_window_open: false,
            element_windows: ElementWindowState::default(),
            title_page_focus_requested: false,
            title_viewport_unsupported: false,
            title_view_reset_pending: false,
            title_view_state_swapped: false,
            title_view: TitlePageViewState::default(),
            wheel_zoom: wheel_zoom::WheelZoomAdapter::default(),
            last_status_modifiers: egui::Modifiers::NONE,
            drag_anchor: None,
            ime_preedit: String::new(),
            ime_active: false,
            rendered_revision: None,
            diagnostic_message: None,
            pending_diagnostic_commands: VecDeque::new(),
            flushing_diagnostic_commands: false,
            // New startup is semantically clean but has no saved-target pair;
            // ordinary Save therefore routes through the FDX Save As picker.
            native_path: None,
            fresh_document_title: fresh_document_title.clone(),
            native_title: fresh_document_title,
            #[cfg(target_os = "windows")]
            windows_print_session: None,
            #[cfg(target_os = "windows")]
            windows_print_preparation: None,
            native_output_modal_active: false,
            fdx_baseline: None,
            pending_window_restore: None,
            latest_window_state: None,
            pending_fdx_open: None,
            startup_document,
            // A selected built-in already owns this child process's initial
            // document slot; later native Open events must not replace it.
            initial_document_slot_finalized: startup_template.is_some(),
            startup_document_consumed: false,
            native_input_diagnostics: NativeInputDiagnostics::default(),
            editor_surface_id: None,
            title_editor_surface_id: None,
            editor_surface_rect: None,
            body_auto_scroll: crate::views::script::BodyAutoScrollState::default(),
            reveal_intent: RevealIntent::None,
            preferred_vertical_x: None,
            page_geometry: ViewportPageTracker::default(),
            ruler: RulerState::default(),
            pending_zoom_anchor: None,
            page_scale: None,
            effective_pixels_per_point: None,
            zoom_percent: 100,
            pinch_zoom_percent: 100.0,
            script_view_mode,
            appearance_mode,
            appearance_applications: theme::AppearanceApplications::default(),
            theme_palette: theme::ApplicationPalette::from_visuals(
                theme::ResolvedAppearance::Day,
                &egui::Visuals::light(),
            ),
            caret_blink_focus_generation: 0,
            caret_blink_reset_time: 0.0,
            layout_cache: LayoutCache::default(),
            title_layout_cache: LayoutCache::default(),
            performance: PerformanceDiagnostics::default(),
            responsiveness: responsiveness::ResponsivenessDiagnostics::default(),
            last_layout_identity: None,
        })
    }
}

impl ScriptCraftApp {
    pub(crate) fn timer_now(&self) -> Duration {
        self.timer_clock_origin.elapsed()
    }

    /// Binds the transient completion surface to the exact active Project.
    /// WO-008 calls this when publishing a popup; acceptance rechecks it before
    /// passing the payload to the semantic Session executor.
    pub(crate) fn bind_smart_type_popup_to_current_document(&mut self) {
        self.smart_type_popup_document_identity =
            Some(std::sync::Arc::clone(self.session.project().layout_identity()));
    }

    pub(crate) fn dismiss_smart_type_popup(&mut self) {
        self.smart_type_popup_document_identity = None;
        self.smart_type_popup_state.clear_hit_rect();
    }
}

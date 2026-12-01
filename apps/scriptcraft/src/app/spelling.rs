//! App-private, provider-neutral spelling work and freshness coordination.
//!
//! This module owns transient exact-token memoization, source-owner snapshots,
//! bounded discovery and request queues. Native adapters own only their
//! platform resources and bounded transport; callers own semantic event wiring
//! and presentation geometry.

use scriptcraft_commands::EditorSurface;
use scriptcraft_model::{
    body_offsets::token_utf16_range_to_utf8_grapheme_range,
    spelling::{
        spelling_token_ranges, IgnoredWordIdentity, IgnoredWords, IgnoredWordsAvailability,
    },
};
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) const MAX_MEMO_ENTRIES: usize = 16_384;
pub(crate) const MAX_NATIVE_REQUESTS_IN_FLIGHT: usize = 8;
pub(crate) const MAX_TOKEN_BYTES: usize = 1_024;
pub(crate) const MAX_EFFECTIVE_LANGUAGES: usize = 16;
pub(crate) const MAX_LANGUAGE_ID_BYTES: usize = 128;
pub(crate) const MAX_COMPLETIONS_PER_UPDATE: usize = 64;
pub(crate) const MAX_RANGES_PER_COMPLETION: usize = 256;
pub(crate) const MAX_COMPLETION_RANGE_BYTES: usize = 64 * 1024;
pub(crate) const MAX_CACHED_OWNER_RANGES: usize = 1_024;
pub(crate) const MAX_DISCOVERY_TOKENS_PER_UPDATE: usize = 4_096;
pub(crate) const REQUEST_WATCHDOG: Duration = Duration::from_secs(10);
pub(crate) const RETRY_BASE_DELAY: Duration = Duration::from_millis(250);
pub(crate) const RETRY_MAX_DELAY: Duration = Duration::from_secs(30);
pub(crate) const MAX_RETRY_ATTEMPTS: u8 = 7;

const SCHEDULER_BACKPRESSURE_DELAY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct DocumentTenure(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RequestId(u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SpellingSurface {
    Body,
    TitlePage,
    BeatBoard,
    ScriptNote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SpellingField {
    Body,
    Title,
}

/// Stable semantic owner key supplied by lifecycle/input integration. Its
/// `stable_id` identifies a paragraph/card/note within one surface; owner
/// handles add a private tenure so deletion/reuse cannot attach stale results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SourceOwnerKey {
    pub(crate) surface: SpellingSurface,
    pub(crate) stable_id: u64,
    pub(crate) field: SpellingField,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct LanguageId(String);

impl LanguageId {
    pub(crate) fn new(value: String) -> Option<Self> {
        (!value.is_empty() && value.len() <= MAX_LANGUAGE_ID_BYTES).then_some(Self(value))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderUnavailableReason {
    UnsupportedPlatform,
    NoPreferredInstalledLanguage,
    ProviderFailure,
    WatchdogExpired,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ProviderCapability {
    Available,
    Unavailable(ProviderUnavailableReason),
}

/// Cached capability snapshot. `status()` on a provider must be a side-effect-
/// free read; language discovery belongs only in explicit `refresh()` calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderStatus {
    pub(crate) generation: u64,
    pub(crate) capability: ProviderCapability,
    pub(crate) effective_languages: Vec<LanguageId>,
}

impl ProviderStatus {
    pub(crate) fn unavailable(generation: u64, reason: ProviderUnavailableReason) -> Self {
        Self {
            generation,
            capability: ProviderCapability::Unavailable(reason),
            effective_languages: Vec::new(),
        }
    }

    fn validated(mut self) -> Self {
        if self.effective_languages.len() > MAX_EFFECTIVE_LANGUAGES
            || self
                .effective_languages
                .iter()
                .any(|language| language.0.is_empty() || language.0.len() > MAX_LANGUAGE_ID_BYTES)
        {
            return Self::unavailable(self.generation, ProviderUnavailableReason::ProviderFailure);
        }
        let mut seen = HashSet::new();
        self.effective_languages
            .retain(|language| seen.insert(language.clone()));
        if self.effective_languages.is_empty() && self.capability == ProviderCapability::Available {
            self.capability = ProviderCapability::Unavailable(
                ProviderUnavailableReason::NoPreferredInstalledLanguage,
            );
        }
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderRefreshReason {
    Startup,
    Enable,
    DocumentActivation,
    ApplicationReactivation,
    SpellingWindowOpened,
    ProviderInvalidated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderSubmitError {
    Busy,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NativeUtf16Range {
    pub(crate) start: u32,
    pub(crate) length: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LanguageCheckResult {
    Accepted,
    Rejected(Vec<NativeUtf16Range>),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderRequest {
    pub(crate) id: RequestId,
    pub(crate) document: DocumentTenure,
    pub(crate) enable_tenure: u64,
    pub(crate) provider_generation: u64,
    pub(crate) language: LanguageId,
    pub(crate) token: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProviderCompletion {
    pub(crate) id: RequestId,
    pub(crate) document: DocumentTenure,
    pub(crate) enable_tenure: u64,
    pub(crate) provider_generation: u64,
    /// Adapter invalidation epoch captured when this native request was submitted.
    pub(crate) notification_revision: u64,
    pub(crate) language: LanguageId,
    pub(crate) result: LanguageCheckResult,
}

/// Adapter boundary. The object stays on its owning context/thread and is not
/// required to implement `Send`. Implementations must bound copied callback
/// results, queues and per-language native work; one submission is exactly one
/// native language check and occupies one of the shared eight slots.
pub(crate) trait SpellingProvider {
    fn status(&self) -> ProviderStatus;
    /// Monotonic adapter-side invalidation epoch used to fence callback races.
    /// Adapters without native notifications use the stable epoch zero.
    fn notification_revision(&self) -> u64 {
        0
    }
    fn refresh(&mut self, reason: ProviderRefreshReason);
    fn submit(
        &mut self,
        request: ProviderRequest,
    ) -> Result<(), (ProviderSubmitError, ProviderRequest)>;
    fn poll_completion(&mut self) -> Option<ProviderCompletion>;
    fn invalidate(
        &mut self,
        document: DocumentTenure,
        enable_tenure: u64,
        provider_generation: u64,
    );
    /// Retire one watchdog-expired request without waiting for native work. The
    /// adapter should publish WatchdogExpired/unavailable status until an
    /// explicit lifecycle refresh successfully restores capability.
    fn cancel_request(
        &mut self,
        request: RequestId,
        document: DocumentTenure,
        provider_generation: u64,
    );
    fn retire_document(&mut self, document: DocumentTenure);
}

/// Application-owned coordinator/provider pair. The provider remains on its
/// platform's required owner context; this wrapper is app-thread-only and is
/// initialized lazily when an egui context is available.
pub(crate) struct SpellingRuntime {
    pub(crate) coordinator: SpellingCoordinator,
    provider: Box<dyn SpellingProvider>,
    initialized: bool,
    provider_created: bool,
    document_identity: Option<Arc<()>>,
    observed_ignored_words: Option<IgnoredWords>,
    observed_mutation_token: u64,
    observed_revision: u64,
    last_application_focused: bool,
    last_active_owner: Option<SourceOwnerKey>,
}

impl Default for SpellingRuntime {
    fn default() -> Self {
        Self {
            coordinator: SpellingCoordinator::new(),
            provider: Box::<UnsupportedPlatformProvider>::default(),
            initialized: false,
            provider_created: false,
            document_identity: None,
            observed_ignored_words: None,
            observed_mutation_token: 0,
            observed_revision: 0,
            last_application_focused: false,
            last_active_owner: None,
        }
    }
}

impl SpellingRuntime {
    pub(crate) fn initialize(
        &mut self,
        context: &eframe::egui::Context,
        enabled: bool,
        development_mode: bool,
    ) {
        if !self.initialized {
            if enabled {
                self.create_provider(context, development_mode);
                // The Windows adapter queues Startup in `new`; other adapters
                // need the coordinator to make the explicit startup refresh.
                #[cfg(not(target_os = "windows"))]
                self.coordinator
                    .refresh_provider(self.provider.as_mut(), ProviderRefreshReason::Startup);
            } else {
                self.coordinator.set_enabled(self.provider.as_mut(), false);
            }
            self.initialized = true;
        } else if enabled && !self.provider_created {
            self.create_provider(context, development_mode);
            self.coordinator.set_enabled(self.provider.as_mut(), true);
        } else {
            self.coordinator
                .set_enabled(self.provider.as_mut(), enabled);
        }
    }

    fn create_provider(&mut self, context: &eframe::egui::Context, development_mode: bool) {
        #[cfg(not(target_os = "windows"))]
        let _ = development_mode;
        #[cfg(target_os = "macos")]
        if let Some(main_thread) = objc2::MainThreadMarker::new() {
            self.provider = Box::new(
                crate::platform::macos::macos_spelling::MacOsSpellingProvider::new(
                    main_thread,
                    context.clone(),
                ),
            );
        }
        #[cfg(target_os = "windows")]
        {
            self.provider = Box::new(
                crate::platform::windows::windows_spelling::WindowsSpellingProvider::new(
                    context.clone(),
                    development_mode,
                ),
            );
        }
        self.provider_created = true;
    }

    pub(crate) fn refresh(&mut self, reason: ProviderRefreshReason) {
        if self.initialized && self.coordinator.enabled() {
            self.coordinator
                .refresh_provider(self.provider.as_mut(), reason);
        }
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if self.initialized {
            self.coordinator
                .set_enabled(self.provider.as_mut(), enabled);
        }
    }

    pub(crate) fn status(&self) -> &ProviderStatus {
        self.coordinator.provider_status()
    }

    pub(crate) fn enabled(&self) -> bool {
        self.coordinator.enabled()
    }

    pub(crate) fn advance(&mut self, now: Instant) -> SpellingWorkSummary {
        if self.initialized && self.coordinator.enabled() {
            self.coordinator.advance(self.provider.as_mut(), now)
        } else {
            SpellingWorkSummary::default()
        }
    }

    pub(crate) fn retire_document(&mut self) {
        if self.initialized {
            self.coordinator.retire_document(self.provider.as_mut());
        }
        self.document_identity = None;
        self.observed_ignored_words = None;
        self.observed_revision = 0;
        self.observed_mutation_token = 0;
        self.last_active_owner = None;
    }

    pub(crate) fn change_owner_text(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        change: OwnerTextChange,
        complete: bool,
        now: Instant,
    ) -> bool {
        self.coordinator
            .change_owner_text(key, updated_text, change, complete, now)
    }

    pub(crate) fn reset_owner_snapshot(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        caret_priority: bool,
    ) -> bool {
        if self.coordinator.owners.contains_key(&key) {
            self.coordinator
                .reset_owner_snapshot(key, updated_text, caret_priority)
        } else {
            self.coordinator
                .register_owner(key, updated_text, caret_priority)
        }
    }

    pub(crate) fn finalize_pending(&mut self, key: SourceOwnerKey, now: Instant) -> bool {
        self.coordinator.finalize_pending(key, now)
    }

    pub(crate) fn finalize_if_caret_left(
        &mut self,
        key: SourceOwnerKey,
        caret: usize,
        now: Instant,
    ) -> bool {
        self.coordinator.finalize_if_caret_left(key, caret, now)
    }

    pub(crate) fn cached_ranges(
        &self,
        key: SourceOwnerKey,
        range: Range<usize>,
    ) -> Vec<Range<usize>> {
        self.coordinator.cached_ranges(key, range)
    }

    pub(crate) fn target_for_selection(
        &self,
        key: SourceOwnerKey,
        selection: Range<usize>,
    ) -> Option<SpellingTarget> {
        self.coordinator.target_for_selection(key, selection)
    }

    pub(crate) fn revalidate_target(
        &self,
        target: &SpellingTarget,
        live_text: &str,
        ignored_words: &IgnoredWords,
    ) -> bool {
        self.coordinator
            .revalidate_target(target, live_text, ignored_words)
    }

    pub(crate) fn document_identity(&self) -> Option<&Arc<()>> {
        self.document_identity.as_ref()
    }

    pub(crate) fn bind_document(&mut self, identity: Arc<()>, mutation_token: u64) -> bool {
        let changed = self
            .document_identity
            .as_ref()
            .is_none_or(|current| !Arc::ptr_eq(current, &identity));
        if changed {
            if self.document_identity.is_some() {
                self.retire_document();
            }
            self.document_identity = Some(identity);
            self.observed_mutation_token = mutation_token;
            self.observed_ignored_words = None;
            self.observed_revision = 0;
        }
        changed
    }

    pub(crate) fn observe_revision(&mut self, revision: u64) -> bool {
        if revision == self.observed_revision {
            return false;
        }
        self.observed_revision = revision;
        true
    }

    pub(crate) fn note_revision(&mut self, revision: u64) {
        self.observed_revision = revision;
    }

    pub(crate) fn set_application_focused(&mut self, focused: bool) -> bool {
        let reactivated = focused && !self.last_application_focused;
        if !focused && self.last_application_focused {
            self.finalize_active_owner();
        }
        self.last_application_focused = focused;
        reactivated
    }

    pub(crate) fn note_active_owner(&mut self, key: SourceOwnerKey) {
        if self.last_active_owner != Some(key) {
            if let Some(previous) = self.last_active_owner {
                self.coordinator.finalize_pending(previous, Instant::now());
                self.coordinator.update_owner_priority(previous, false);
            }
        }
        self.last_active_owner = Some(key);
        self.coordinator.update_owner_priority(key, true);
    }

    pub(crate) fn finalize_active_owner(&mut self) {
        if let Some(key) = self.last_active_owner {
            self.finalize_pending(key, Instant::now());
            self.coordinator.update_owner_priority(key, false);
        }
        self.last_active_owner = None;
    }

    /// Registers the canonical source owners for a newly activated document.
    /// This is lifecycle work only; ordinary typing must use ranged owner hooks.
    pub(crate) fn register_project_owners(&mut self, project: &scriptcraft_model::Project) {
        use scriptcraft_model::beat_board::BeatBoard;
        let mut seen = HashSet::new();
        let mut register = |surface, stable_id: &str, field, text: &str| {
            let key = source_owner_key(surface, stable_id, field);
            seen.insert(key);
            let _ = self.reset_owner_snapshot(key, text.to_owned(), false);
        };
        for paragraph in &project.title_page {
            register(
                SpellingSurface::TitlePage,
                paragraph.id.as_str(),
                SpellingField::Title,
                &paragraph.text,
            );
        }
        for owner in &project.elements {
            let element = owner.as_element();
            register(
                SpellingSurface::Body,
                element.id.as_str(),
                SpellingField::Body,
                &element.text,
            );
        }
        let board: &BeatBoard = project.beat_board();
        for card in &board.cards {
            register(
                SpellingSurface::BeatBoard,
                card.id.as_str(),
                SpellingField::Title,
                &card.title,
            );
            for paragraph in &card.paragraphs {
                register(
                    SpellingSurface::BeatBoard,
                    paragraph.id.as_str(),
                    SpellingField::Body,
                    &paragraph.text,
                );
            }
        }
        for note in project.script_notes().iter() {
            register(
                SpellingSurface::ScriptNote,
                note.id.as_str(),
                SpellingField::Title,
                &note.title,
            );
            for paragraph in &note.paragraphs {
                register(
                    SpellingSurface::ScriptNote,
                    paragraph.id.as_str(),
                    SpellingField::Body,
                    &paragraph.text,
                );
            }
        }
        drop(register);
        self.coordinator.retain_owners(|key| seen.contains(key));
    }

    pub(crate) fn update_ignored_words(&mut self, project: &scriptcraft_model::Project) {
        if self.observed_ignored_words.as_ref() == Some(project.ignored_words()) {
            return;
        }
        self.coordinator
            .update_ignored_words(project.ignored_words());
        self.observed_ignored_words = Some(project.ignored_words().clone());
    }
}

fn stable_owner_id(value: &str) -> u64 {
    // FNV-1a gives deterministic app-private keys; equality is still guarded by
    // the full surface/field and coordinator-owned tenure/snapshot identity.
    value.bytes().fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

pub(crate) fn source_owner_key(
    surface: SpellingSurface,
    stable_id: &str,
    field: SpellingField,
) -> SourceOwnerKey {
    SourceOwnerKey {
        surface,
        stable_id: stable_owner_id(stable_id),
        field,
    }
}

#[derive(Clone)]
pub(crate) struct SpellingEditSnapshot {
    pub(crate) key: SourceOwnerKey,
    pub(crate) text: String,
    pub(crate) selection: Range<usize>,
    pub(crate) caret: usize,
}

impl super::state::ScriptCraftApp {
    pub(crate) fn reconcile_spelling_document(&mut self) -> bool {
        let initial = self.spelling.document_identity().is_none();
        let changed = self.spelling.bind_document(
            self.session.project().layout_identity().clone(),
            self.session.mutation_token(),
        );
        if changed {
            if !initial {
                self.spelling
                    .refresh(ProviderRefreshReason::DocumentActivation);
            }
            self.spelling
                .register_project_owners(self.session.project());
            self.spelling.note_revision(self.session.revision());
        } else if self.spelling.observe_revision(self.session.revision()) {
            // Catch successful semantic publications that did not pass through
            // a spelling-aware command boundary (for example, a host follow-up).
            self.spelling
                .register_project_owners(self.session.project());
        }
        self.spelling.update_ignored_words(self.session.project());
        changed
    }

    pub(crate) fn current_spelling_owner_position(&self) -> Option<(SourceOwnerKey, usize)> {
        use scriptcraft_session::editing::{
            BeatSelection, BeatTextField, ScriptNoteField, ScriptNoteSelection,
        };
        if self.script_note_workspace.focused && self.script_note_workspace.viewport_focused {
            if let ScriptNoteSelection::Text {
                note, field, focus, ..
            } = self.session.script_note_selection()
            {
                let note_model = self.session.project().script_notes().get(note)?;
                let key = match field {
                    ScriptNoteField::Title => source_owner_key(
                        SpellingSurface::ScriptNote,
                        note.as_str(),
                        SpellingField::Title,
                    ),
                    ScriptNoteField::Body => source_owner_key(
                        SpellingSurface::ScriptNote,
                        note_model.paragraphs.get(focus.paragraph)?.id.as_str(),
                        SpellingField::Body,
                    ),
                };
                return Some((key, focus.offset));
            }
        }
        if self.beat_text.focused {
            if let BeatSelection::Text {
                card, field, focus, ..
            } = self.session.beat_selection()
            {
                let card_model = self
                    .session
                    .project()
                    .beat_board()
                    .cards
                    .iter()
                    .find(|item| &item.id == card)?;
                let key = match field {
                    BeatTextField::Title => source_owner_key(
                        SpellingSurface::BeatBoard,
                        card.as_str(),
                        SpellingField::Title,
                    ),
                    BeatTextField::Body => source_owner_key(
                        SpellingSurface::BeatBoard,
                        card_model.paragraphs.get(focus.paragraph)?.id.as_str(),
                        SpellingField::Body,
                    ),
                };
                return Some((key, focus.offset));
            }
        }
        if self.active_editor_surface() == scriptcraft_commands::EditorSurface::TitlePage
            && self.title_view.view.surface_focused
        {
            let selection = self.session.title_selection();
            let paragraph = self
                .session
                .project()
                .title_page
                .get(selection.focus.element)?;
            return Some((
                source_owner_key(
                    SpellingSurface::TitlePage,
                    paragraph.id.as_str(),
                    SpellingField::Title,
                ),
                selection.focus.offset,
            ));
        }
        if self.view.surface_focused
            && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
        {
            let selection = self.session.selection();
            let element = self
                .session
                .project()
                .elements
                .get(selection.focus.element)?
                .as_element();
            return Some((
                source_owner_key(
                    SpellingSurface::Body,
                    element.id.as_str(),
                    SpellingField::Body,
                ),
                selection.focus.offset,
            ));
        }
        None
    }

    /// Resolves only the currently focused canonical text owner; it never scans
    /// document content and excludes inactive alternate dialogue/presentation.
    pub(crate) fn current_spelling_edit_snapshot(&self) -> Option<SpellingEditSnapshot> {
        use scriptcraft_session::editing::{
            BeatSelection, BeatTextField, ScriptNoteField, ScriptNoteSelection,
        };
        if self.script_note_workspace.focused && self.script_note_workspace.viewport_focused {
            if let ScriptNoteSelection::Text {
                note,
                field,
                anchor,
                focus,
            } = self.session.script_note_selection()
            {
                let note_model = self.session.project().script_notes().get(note)?;
                let (stable_id, text, field_kind) = match field {
                    ScriptNoteField::Title => (
                        note.as_str(),
                        note_model.title.as_str(),
                        SpellingField::Title,
                    ),
                    ScriptNoteField::Body => {
                        let paragraph = note_model.paragraphs.get(focus.paragraph)?;
                        (
                            paragraph.id.as_str(),
                            paragraph.text.as_str(),
                            SpellingField::Body,
                        )
                    }
                };
                if anchor.paragraph != focus.paragraph {
                    return None;
                }
                return Some(snapshot(
                    source_owner_key(SpellingSurface::ScriptNote, stable_id, field_kind),
                    text,
                    anchor.offset,
                    focus.offset,
                ));
            }
        }
        if self.beat_text.focused {
            if let BeatSelection::Text {
                card,
                field,
                anchor,
                focus,
            } = self.session.beat_selection()
            {
                let card_model = self
                    .session
                    .project()
                    .beat_board()
                    .cards
                    .iter()
                    .find(|item| &item.id == card)?;
                let (stable_id, text, field_kind) = match field {
                    BeatTextField::Title => (
                        card.as_str(),
                        card_model.title.as_str(),
                        SpellingField::Title,
                    ),
                    BeatTextField::Body => {
                        let paragraph = card_model.paragraphs.get(focus.paragraph)?;
                        (
                            paragraph.id.as_str(),
                            paragraph.text.as_str(),
                            SpellingField::Body,
                        )
                    }
                };
                if anchor.paragraph != focus.paragraph {
                    return None;
                }
                return Some(snapshot(
                    source_owner_key(SpellingSurface::BeatBoard, stable_id, field_kind),
                    text,
                    anchor.offset,
                    focus.offset,
                ));
            }
        }
        if self.active_editor_surface() == scriptcraft_commands::EditorSurface::TitlePage
            && self.title_view.view.surface_focused
        {
            let selection = self.session.title_selection();
            if selection.anchor.element != selection.focus.element {
                return None;
            }
            let paragraph = self
                .session
                .project()
                .title_page
                .get(selection.focus.element)?;
            return Some(snapshot(
                source_owner_key(
                    SpellingSurface::TitlePage,
                    paragraph.id.as_str(),
                    SpellingField::Title,
                ),
                &paragraph.text,
                selection.anchor.offset,
                selection.focus.offset,
            ));
        }
        if self.view.surface_focused
            && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body
        {
            let selection = self.session.selection();
            if selection.anchor.element != selection.focus.element {
                return None;
            }
            let element = self
                .session
                .project()
                .elements
                .get(selection.focus.element)?
                .as_element();
            return Some(snapshot(
                source_owner_key(
                    SpellingSurface::Body,
                    element.id.as_str(),
                    SpellingField::Body,
                ),
                &element.text,
                selection.anchor.offset,
                selection.focus.offset,
            ));
        }
        None
    }

    pub(crate) fn observe_spelling_command(
        &mut self,
        command: &scriptcraft_commands::Command,
        before: Option<SpellingEditSnapshot>,
        outcome: &crate::commands::DesktopCommandOutcome,
    ) {
        use crate::commands::DesktopCommandOutcome;
        use scriptcraft_commands::{
            BeatTextEditValue, Command, CommandOutcome, ScriptNoteTextOperationValue,
        };
        if !matches!(
            outcome,
            DesktopCommandOutcome::Editor(CommandOutcome::Changed)
        ) {
            return;
        }
        let Some(before) = before else { return };
        let now = Instant::now();
        match command {
            Command::EditorParagraphTab => {
                self.spelling.finalize_pending(before.key, now);
            }
            Command::EditorParagraphEnter => {
                self.spelling.finalize_pending(before.key, now);
                self.reset_spelling_after_split(before);
            }
            Command::EditorTextInsert { text, .. } => self.apply_spelling_edit(before, text == " "),
            Command::EditorTextPaste { .. }
            | Command::EditorSmartTypeAccept { .. }
            | Command::EditorDeleteBackward
            | Command::EditDelete => self.apply_spelling_edit(before, false),
            Command::BeatBoardTextEdit { operation } => match operation {
                BeatTextEditValue::Insert { text } => self.apply_spelling_edit(before, text == " "),
                BeatTextEditValue::Paste { .. }
                | BeatTextEditValue::DeleteBackward
                | BeatTextEditValue::DeleteForward => self.apply_spelling_edit(before, false),
                BeatTextEditValue::Enter => {
                    self.spelling.finalize_pending(before.key, now);
                    self.reset_spelling_after_split(before);
                }
            },
            Command::ScriptNoteTextEdit { edit } => match &edit.operation {
                ScriptNoteTextOperationValue::Insert { text } => {
                    self.apply_spelling_edit(before, text == " ")
                }
                ScriptNoteTextOperationValue::Paste { .. }
                | ScriptNoteTextOperationValue::DeleteBackward
                | ScriptNoteTextOperationValue::DeleteForward => {
                    self.apply_spelling_edit(before, false)
                }
                ScriptNoteTextOperationValue::Enter => {
                    self.spelling.finalize_pending(before.key, now);
                    self.reset_spelling_after_split(before);
                }
            },
            _ => {}
        }
        self.spelling.note_revision(self.session.revision());
    }

    pub(crate) fn observe_spelling_navigation(
        &mut self,
        before: Option<(SourceOwnerKey, usize)>,
        outcome: &crate::commands::DesktopCommandOutcome,
    ) {
        use crate::commands::DesktopCommandOutcome;
        use scriptcraft_commands::CommandOutcome;
        if !matches!(
            outcome,
            DesktopCommandOutcome::Editor(CommandOutcome::Changed)
        ) {
            return;
        }
        let Some((old_key, _)) = before else { return };
        let now = Instant::now();
        if let Some((new_key, caret)) = self.current_spelling_owner_position() {
            if new_key == old_key {
                let _ = self.spelling.finalize_if_caret_left(old_key, caret, now);
            } else {
                self.spelling.finalize_pending(old_key, now);
                self.spelling.note_active_owner(new_key);
            }
        } else {
            self.spelling.finalize_active_owner();
        }
    }

    fn apply_spelling_edit(&mut self, before: SpellingEditSnapshot, complete: bool) {
        let Some(after) = self
            .current_spelling_edit_snapshot()
            .filter(|a| a.key == before.key)
        else {
            self.spelling
                .register_project_owners(self.session.project());
            return;
        };
        if before.text == after.text {
            return;
        }
        let mut prefix = before
            .text
            .as_bytes()
            .iter()
            .zip(after.text.as_bytes())
            .take_while(|(left, right)| left == right)
            .count();
        while prefix > 0
            && (!before.text.is_char_boundary(prefix) || !after.text.is_char_boundary(prefix))
        {
            prefix -= 1;
        }
        let mut suffix = before.text.as_bytes()[prefix..]
            .iter()
            .rev()
            .zip(after.text.as_bytes()[prefix..].iter().rev())
            .take_while(|(left, right)| left == right)
            .count();
        while suffix > 0
            && (!before.text.is_char_boundary(before.text.len() - suffix)
                || !after.text.is_char_boundary(after.text.len() - suffix))
        {
            suffix -= 1;
        }
        let change = OwnerTextChange {
            old_range: prefix..before.text.len() - suffix,
            new_range: prefix..after.text.len() - suffix,
            caret_byte: after.caret,
        };
        let changed = self.spelling.change_owner_text(
            before.key,
            after.text,
            change,
            complete,
            Instant::now(),
        );
        if !changed {
            self.spelling
                .register_project_owners(self.session.project());
        }
    }

    fn reset_spelling_after_split(&mut self, before: SpellingEditSnapshot) {
        let split_at = before.selection.start.min(before.text.len());
        if !before.text.is_char_boundary(split_at) {
            return;
        }
        let prefix = before.text[..split_at].to_owned();
        let _ = self
            .spelling
            .reset_owner_snapshot(before.key, prefix, false);
        if let Some(after) = self.current_spelling_edit_snapshot() {
            let _ = self
                .spelling
                .reset_owner_snapshot(after.key, after.text, true);
        } else {
            self.spelling
                .register_project_owners(self.session.project());
        }
    }
}

fn snapshot(key: SourceOwnerKey, text: &str, anchor: usize, focus: usize) -> SpellingEditSnapshot {
    SpellingEditSnapshot {
        key,
        text: text.to_owned(),
        selection: anchor.min(focus)..anchor.max(focus),
        caret: focus,
    }
}

/// Explicit Linux/unsupported-platform seam. This reports no checker and never
/// substitutes a bundled, network, or hard-coded dictionary.
#[derive(Debug, Default)]
pub(crate) struct UnsupportedPlatformProvider;

impl SpellingProvider for UnsupportedPlatformProvider {
    fn status(&self) -> ProviderStatus {
        ProviderStatus::unavailable(0, ProviderUnavailableReason::UnsupportedPlatform)
    }

    fn refresh(&mut self, _reason: ProviderRefreshReason) {}

    fn submit(
        &mut self,
        request: ProviderRequest,
    ) -> Result<(), (ProviderSubmitError, ProviderRequest)> {
        Err((ProviderSubmitError::Unavailable, request))
    }

    fn poll_completion(&mut self) -> Option<ProviderCompletion> {
        None
    }

    fn invalidate(
        &mut self,
        _document: DocumentTenure,
        _enable_tenure: u64,
        _provider_generation: u64,
    ) {
    }

    fn cancel_request(
        &mut self,
        _request: RequestId,
        _document: DocumentTenure,
        _provider_generation: u64,
    ) {
    }

    fn retire_document(&mut self, _document: DocumentTenure) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkPriority {
    CompletedToken,
    CaretOwner,
    Backlog,
}

impl WorkPriority {
    fn index(self) -> usize {
        match self {
            Self::CompletedToken | Self::CaretOwner => 0,
            Self::Backlog => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerTextChange {
    pub(crate) old_range: Range<usize>,
    pub(crate) new_range: Range<usize>,
    pub(crate) caret_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LanguageMemo {
    Accepted,
    Rejected(Vec<Range<usize>>),
    Unknown {
        attempts: u8,
        retry_at: Option<Instant>,
    },
}

#[derive(Debug)]
struct MemoEntry {
    languages: HashMap<LanguageId, LanguageMemo>,
    last_used: u64,
}

#[derive(Debug, Clone)]
struct QueuedRequest {
    request: ProviderRequest,
    key: String,
    priority: WorkPriority,
    attempt: u8,
}

#[derive(Debug)]
struct InFlightRequest {
    key: String,
    language: LanguageId,
    submitted_at: Instant,
    enable_tenure: u64,
    provider_generation: u64,
    document: DocumentTenure,
    attempt: u8,
}

#[derive(Debug, Clone)]
struct TokenOccurrence {
    range: Range<usize>,
    token: String,
    identity: IgnoredWordIdentity,
}

#[derive(Debug, Clone)]
struct PendingEditedWord {
    range: Range<usize>,
    token: String,
}

#[derive(Debug)]
struct OwnerState {
    snapshot_generation: u64,
    text: String,
    caret_priority: bool,
    tokens: Vec<TokenOccurrence>,
    pending: Option<PendingEditedWord>,
}

impl OwnerState {
    fn priority(&self) -> WorkPriority {
        if self.caret_priority {
            WorkPriority::CaretOwner
        } else {
            WorkPriority::Backlog
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SpellingTarget {
    document: DocumentTenure,
    enable_tenure: u64,
    provider_generation: u64,
    owner: SourceOwnerKey,
    snapshot_generation: u64,
    range: Range<usize>,
    exact_token: String,
    identity: IgnoredWordIdentity,
}

/// A captured Body/Title context target. Its document and owner identity stay
/// attached to the exact selected source token until dispatch-time revalidation.
#[derive(Debug, Clone)]
pub(crate) struct ScriptSpellingContextTarget {
    pub(crate) surface: EditorSurface,
    pub(crate) target: SpellingTarget,
    document_identity: Arc<()>,
    owner_key: SourceOwnerKey,
    element: usize,
}

impl SpellingTarget {
    pub(crate) fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    pub(crate) fn exact_token(&self) -> &str {
        &self.exact_token
    }
}

/// A captured auxiliary-surface target. The owner key and document identity
/// stay attached to the cached token until dispatch-time revalidation.
#[derive(Debug, Clone)]
pub(crate) struct AuxiliarySpellingContextTarget {
    pub(crate) target: SpellingTarget,
    document_identity: Arc<()>,
    owner_key: SourceOwnerKey,
}

impl SpellingRuntime {
    pub(crate) fn capture_auxiliary_context_target(
        &self,
        owner_key: SourceOwnerKey,
        text: &str,
        selection: Range<usize>,
        document_identity: Arc<()>,
    ) -> Option<AuxiliarySpellingContextTarget> {
        if selection.start >= selection.end || text.get(selection.clone()).is_none_or(str::is_empty)
        {
            return None;
        }
        let target = self.target_for_selection(owner_key, selection.clone())?;
        if text.get(selection)? != target.exact_token() {
            return None;
        }
        Some(AuxiliarySpellingContextTarget {
            target,
            document_identity,
            owner_key,
        })
    }

    pub(crate) fn auxiliary_context_target_is_current(
        &self,
        captured: &AuxiliarySpellingContextTarget,
        document_identity: &Arc<()>,
        owner_key: SourceOwnerKey,
        selection: Range<usize>,
        live_text: &str,
        ignored_words: &IgnoredWords,
    ) -> bool {
        captured.owner_key == owner_key
            && Arc::ptr_eq(&captured.document_identity, document_identity)
            && captured.target.range() == selection
            && live_text
                .get(selection)
                .is_some_and(|text| text == captured.target.exact_token())
            && self.revalidate_target(&captured.target, live_text, ignored_words)
    }
}

impl super::state::ScriptCraftApp {
    pub(crate) fn capture_script_spelling_context_target(
        &self,
        surface: EditorSurface,
    ) -> Option<ScriptSpellingContextTarget> {
        if match surface {
            EditorSurface::Body => !self.view.ime_preedit.is_empty(),
            EditorSurface::TitlePage => !self.title_view.view.ime_preedit.is_empty(),
        } {
            return None;
        }
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        let (start, end) = ordered_selection(selection);
        if start.element != end.element || start.offset >= end.offset {
            return None;
        }
        let (owner_key, text) = match surface {
            EditorSurface::Body => {
                let element = self
                    .session
                    .project()
                    .elements
                    .get(start.element)?
                    .as_element();
                (
                    source_owner_key(
                        SpellingSurface::Body,
                        element.id.as_str(),
                        SpellingField::Body,
                    ),
                    element.text.as_str(),
                )
            }
            EditorSurface::TitlePage => {
                let paragraph = self.session.project().title_page.get(start.element)?;
                (
                    source_owner_key(
                        SpellingSurface::TitlePage,
                        paragraph.id.as_str(),
                        SpellingField::Title,
                    ),
                    paragraph.text.as_str(),
                )
            }
        };
        let exact_selection = start.offset..end.offset;
        let selected_text = text.get(exact_selection.clone())?;
        let target = self
            .spelling
            .target_for_selection(owner_key, exact_selection)?;
        if selected_text != target.exact_token() {
            return None;
        }
        Some(ScriptSpellingContextTarget {
            surface,
            target,
            document_identity: Arc::clone(self.session.project().layout_identity()),
            owner_key,
            element: start.element,
        })
    }

    pub(crate) fn script_spelling_context_target_is_current(
        &self,
        captured: &ScriptSpellingContextTarget,
        surface: EditorSurface,
    ) -> bool {
        if captured.surface != surface
            || !Arc::ptr_eq(
                &captured.document_identity,
                self.session.project().layout_identity(),
            )
            || self.active_editor_surface() != surface
        {
            return false;
        }
        let selection = match surface {
            EditorSurface::Body => self.session.selection(),
            EditorSurface::TitlePage => self.session.title_selection(),
        };
        let (start, end) = ordered_selection(selection);
        if start.element != captured.element
            || end.element != captured.element
            || (start.offset..end.offset) != captured.target.range()
        {
            return false;
        }
        let (owner_key, text) = match surface {
            EditorSurface::Body => {
                let Some(element) = self.session.project().elements.get(start.element) else {
                    return false;
                };
                let element = element.as_element();
                (
                    source_owner_key(
                        SpellingSurface::Body,
                        element.id.as_str(),
                        SpellingField::Body,
                    ),
                    element.text.as_str(),
                )
            }
            EditorSurface::TitlePage => {
                let Some(paragraph) = self.session.project().title_page.get(start.element) else {
                    return false;
                };
                (
                    source_owner_key(
                        SpellingSurface::TitlePage,
                        paragraph.id.as_str(),
                        SpellingField::Title,
                    ),
                    paragraph.text.as_str(),
                )
            }
        };
        owner_key == captured.owner_key
            && self.spelling.revalidate_target(
                &captured.target,
                text,
                self.session.project().ignored_words(),
            )
    }

    pub(crate) fn dispatch_auxiliary_spelling_ignore_all(
        &mut self,
        captured: AuxiliarySpellingContextTarget,
        owner_key: SourceOwnerKey,
        selection: Range<usize>,
        live_text: &str,
        ctx: &eframe::egui::Context,
    ) {
        if !self.spelling.auxiliary_context_target_is_current(
            &captured,
            self.session.project().layout_identity(),
            owner_key,
            selection,
            live_text,
            self.session.project().ignored_words(),
        ) {
            ctx.request_repaint();
            return;
        }
        let Ok(word) =
            scriptcraft_commands::IgnoredWordValue::new(captured.target.exact_token().to_owned())
        else {
            return;
        };
        let result = self.dispatch_command(
            crate::commands::CommandInvocation::new(
                scriptcraft_commands::Command::DocumentIgnoredWordAdd { word },
                scriptcraft_commands::CommandOrigin::ContextMenu,
            ),
            ctx,
        );
        if matches!(
            result.outcome,
            crate::commands::DesktopCommandOutcome::Editor(
                scriptcraft_commands::CommandOutcome::Changed
            )
        ) {
            self.spelling.update_ignored_words(self.session.project());
        }
        ctx.request_repaint();
    }
}

fn ordered_selection(
    selection: scriptcraft_session::editing::Selection,
) -> (
    scriptcraft_session::editing::Position,
    scriptcraft_session::editing::Position,
) {
    if (selection.anchor.element, selection.anchor.offset)
        <= (selection.focus.element, selection.focus.offset)
    {
        (selection.anchor, selection.focus)
    } else {
        (selection.focus, selection.anchor)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SpellingWorkSummary {
    pub(crate) visible_changed: bool,
    pub(crate) retryable: bool,
    pub(crate) coverage_pending: bool,
    pub(crate) next_deadline: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenVerdict {
    Unknown,
    Accepted,
    Rejected,
}

/// Provider-neutral coordinator. Construct once for app state, keep it on the
/// app thread, and bind document/provider lifecycle explicitly through these
/// methods; no native object is stored here.
pub(crate) struct SpellingCoordinator {
    document: DocumentTenure,
    next_document: u64,
    enabled: bool,
    enable_tenure: u64,
    provider_status: ProviderStatus,
    ignored_words: BTreeSet<IgnoredWordIdentity>,
    ignore_available: bool,
    owners: HashMap<SourceOwnerKey, OwnerState>,
    scan_order: VecDeque<SourceOwnerKey>,
    memo: HashMap<String, MemoEntry>,
    use_clock: u64,
    queues: [VecDeque<QueuedRequest>; 2],
    queued_keys: HashSet<(String, LanguageId)>,
    in_flight: HashMap<RequestId, InFlightRequest>,
    next_request: u64,
}

impl Default for SpellingCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl SpellingCoordinator {
    pub(crate) fn new() -> Self {
        Self {
            document: DocumentTenure(1),
            next_document: 2,
            enabled: true,
            enable_tenure: 1,
            provider_status: ProviderStatus::unavailable(
                0,
                ProviderUnavailableReason::UnsupportedPlatform,
            ),
            ignored_words: BTreeSet::new(),
            ignore_available: true,
            owners: HashMap::new(),
            scan_order: VecDeque::new(),
            memo: HashMap::new(),
            use_clock: 1,
            queues: std::array::from_fn(|_| VecDeque::new()),
            queued_keys: HashSet::new(),
            in_flight: HashMap::new(),
            next_request: 1,
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn provider_status(&self) -> &ProviderStatus {
        &self.provider_status
    }

    pub(crate) fn set_enabled(&mut self, provider: &mut dyn SpellingProvider, enabled: bool) {
        if self.enabled == enabled {
            return;
        }
        let old_tenure = self.enable_tenure;
        self.enable_tenure = self.enable_tenure.saturating_add(1);
        self.enabled = enabled;
        self.clear_queued_requests();
        self.in_flight.clear();
        provider.invalidate(self.document, old_tenure, self.provider_status.generation);
        if !enabled {
            for owner in self.owners.values_mut() {
                owner.pending = None;
            }
        }
        if enabled {
            self.clear_memo_and_queues();
            provider.refresh(ProviderRefreshReason::Enable);
            self.reconcile_provider_status(provider.status());
            self.requeue_all_owners();
        }
    }

    pub(crate) fn refresh_provider(
        &mut self,
        provider: &mut dyn SpellingProvider,
        reason: ProviderRefreshReason,
    ) {
        provider.refresh(reason);
        self.reconcile_provider_status(provider.status());
    }

    /// Retires one tenure without waiting for provider work to finish. Native
    /// adapters must make retirement logical/nonblocking and reject old tags.
    pub(crate) fn retire_document(&mut self, provider: &mut dyn SpellingProvider) {
        provider.retire_document(self.document);
        self.clear_all_transient_state();
        self.document = DocumentTenure(self.next_document);
        self.next_document = self.next_document.saturating_add(1).max(1);
        self.enable_tenure = self.enable_tenure.saturating_add(1);
    }

    pub(crate) fn register_owner(
        &mut self,
        key: SourceOwnerKey,
        text: String,
        caret_priority: bool,
    ) -> bool {
        if self.owners.contains_key(&key) {
            return true;
        }
        let state = OwnerState {
            snapshot_generation: 1,
            tokens: owner_tokens(&text),
            text,
            caret_priority,
            pending: None,
        };
        self.owners.insert(key, state);
        self.queue_owner(key, caret_priority);
        true
    }

    pub(crate) fn retain_owners(&mut self, keep: impl Fn(&SourceOwnerKey) -> bool) {
        let retired = self
            .owners
            .keys()
            .copied()
            .filter(|key| !keep(key))
            .collect::<Vec<_>>();
        for key in retired {
            self.remove_owner(key);
        }
    }

    pub(crate) fn update_owner_priority(
        &mut self,
        key: SourceOwnerKey,
        caret_priority: bool,
    ) -> bool {
        let Some(owner) = self.owners.get_mut(&key) else {
            return false;
        };
        owner.caret_priority = caret_priority;
        if caret_priority && self.scan_order.contains(&key) {
            self.queue_owner(key, true);
        }
        true
    }

    /// Rebinds an existing owner after undo/redo or a structural publication.
    pub(crate) fn reset_owner_snapshot(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        caret_priority: bool,
    ) -> bool {
        let Some(owner) = self.owners.get_mut(&key) else {
            return false;
        };
        owner.snapshot_generation = owner.snapshot_generation.saturating_add(1);
        owner.tokens = owner_tokens(&updated_text);
        owner.text = updated_text;
        owner.caret_priority = caret_priority;
        owner.pending = None;
        self.queue_owner(key, caret_priority);
        true
    }

    pub(crate) fn change_owner_text(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        change: OwnerTextChange,
        complete: bool,
        now: Instant,
    ) -> bool {
        let Some(owner) = self.owners.get_mut(&key) else {
            return false;
        };
        let old_pending = owner.pending.clone();
        let delta = change.new_range.len() as isize - change.old_range.len() as isize;
        owner.tokens = owner_tokens(&updated_text);
        owner.text = updated_text;
        owner.snapshot_generation = owner.snapshot_generation.saturating_add(1);
        let inserted_text = owner.text.get(change.new_range.clone()).unwrap_or_default();
        let punctuation_only = !inserted_text.is_empty()
            && inserted_text
                .chars()
                .all(|character| !character.is_alphanumeric() && !character.is_whitespace())
            && old_pending.as_ref().is_some_and(|pending| {
                let edits_pending_word = if change.old_range.is_empty() {
                    pending.range.start <= change.old_range.start
                        && change.old_range.start <= pending.range.end
                } else {
                    intersects(&pending.range, &change.old_range)
                };
                !edits_pending_word
            });
        owner.pending = if punctuation_only {
            old_pending.as_ref().and_then(|pending| {
                let range = if pending.range.start >= change.old_range.end {
                    shift_range(&pending.range, delta)?
                } else {
                    pending.range.clone()
                };
                Some(PendingEditedWord {
                    range,
                    token: pending.token.clone(),
                })
            })
        } else {
            pending_word_at_caret(&owner.text, change.caret_byte)
        };
        self.queue_owner(key, true);

        if complete {
            if let Some(pending) = old_pending {
                self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
            } else if let Some(pending) = self
                .owners
                .get(&key)
                .and_then(|owner| owner.pending.clone())
            {
                self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
            }
            if let Some(owner) = self.owners.get_mut(&key) {
                owner.pending = None;
            }
        }
        true
    }

    /// Finalizes the currently pending edited word on Space/Tab/Enter or true
    /// navigation/focus departure. Punctuation insertion alone must pass no
    /// completion reason and leave the word pending.
    pub(crate) fn finalize_pending(&mut self, key: SourceOwnerKey, now: Instant) -> bool {
        let Some(pending) = self
            .owners
            .get_mut(&key)
            .and_then(|owner| owner.pending.take())
        else {
            return false;
        };
        self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
        true
    }

    pub(crate) fn finalize_if_caret_left(
        &mut self,
        key: SourceOwnerKey,
        caret_byte: usize,
        now: Instant,
    ) -> bool {
        let Some(owner) = self.owners.get(&key) else {
            return false;
        };
        if owner
            .pending
            .as_ref()
            .is_none_or(|pending| (pending.range.start..=pending.range.end).contains(&caret_byte))
        {
            return false;
        }
        self.finalize_pending(key, now)
    }

    pub(crate) fn remove_owner(&mut self, key: SourceOwnerKey) -> bool {
        if self.owners.remove(&key).is_none() {
            return false;
        }
        self.scan_order.retain(|owner_key| *owner_key != key);
        true
    }

    /// Changes only the derived ignore filter. It never mutates memoized raw
    /// verdicts or invokes a provider. Returned owners are those whose newly
    /// exposed identities may need requeueing after Delete/undo.
    pub(crate) fn update_ignored_words(&mut self, words: &IgnoredWords) {
        let updated = words.identities();
        let available = words.availability() == IgnoredWordsAvailability::Available;
        if updated == self.ignored_words && available == self.ignore_available {
            return;
        }
        let became_visible = self
            .ignored_words
            .difference(&updated)
            .cloned()
            .collect::<HashSet<_>>();
        self.ignored_words = updated;
        self.ignore_available = available;
        if became_visible.is_empty() {
            return;
        }
        let now = Instant::now();
        let revealed = self
            .owners
            .values()
            .flat_map(|owner| {
                let priority = owner.priority();
                let pending = owner.pending.as_ref().map(|word| word.range.clone());
                owner
                    .tokens
                    .iter()
                    .filter(|token| became_visible.contains(&token.identity))
                    .filter(move |token| {
                        !pending
                            .as_ref()
                            .is_some_and(|range| intersects(range, &token.range))
                    })
                    .map(move |token| (token.token.clone(), priority))
            })
            .collect::<Vec<_>>();
        for (token, priority) in revealed {
            self.enqueue_token(&token, priority, now);
        }
    }

    pub(crate) fn cached_ranges(
        &self,
        owner_key: SourceOwnerKey,
        source_range: Range<usize>,
    ) -> Vec<Range<usize>> {
        if !self.enabled || source_range.start > source_range.end {
            return Vec::new();
        }
        let Some(owner) = self.owners.get(&owner_key) else {
            return Vec::new();
        };
        if source_range.end > owner.text.len()
            || !owner.text.is_char_boundary(source_range.start)
            || !owner.text.is_char_boundary(source_range.end)
        {
            return Vec::new();
        }
        let pending = owner.pending.as_ref().map(|word| word.range.clone());
        let first = owner
            .tokens
            .partition_point(|token| token.range.end <= source_range.start);
        let mut ranges = Vec::new();
        for occurrence in owner.tokens.iter().skip(first) {
            if occurrence.range.start >= source_range.end
                || ranges.len() >= MAX_CACHED_OWNER_RANGES
                || pending
                    .as_ref()
                    .is_some_and(|range| intersects(range, &occurrence.range))
                || self.ignored_words.contains(&occurrence.identity)
            {
                continue;
            }
            let Some(entry) = self.memo.get(&occurrence.token) else {
                continue;
            };
            if let TokenVerdict::Rejected =
                combined_verdict(entry, &self.provider_status.effective_languages)
            {
                for language in &self.provider_status.effective_languages {
                    let Some(LanguageMemo::Rejected(subranges)) = entry.languages.get(language)
                    else {
                        continue;
                    };
                    for subrange in subranges {
                        if ranges.len() >= MAX_CACHED_OWNER_RANGES {
                            break;
                        }
                        if let Some((start, end)) = occurrence
                            .range
                            .start
                            .checked_add(subrange.start)
                            .zip(occurrence.range.start.checked_add(subrange.end))
                        {
                            ranges.push(start..end);
                        }
                    }
                }
            }
        }
        ranges.sort_by_key(|range| (range.start, range.end));
        ranges.dedup();
        ranges.truncate(MAX_CACHED_OWNER_RANGES);
        ranges
    }

    pub(crate) fn target_for_selection(
        &self,
        owner_key: SourceOwnerKey,
        selection: Range<usize>,
    ) -> Option<SpellingTarget> {
        if !self.enabled
            || !self.ignore_available
            || self.provider_status.capability != ProviderCapability::Available
        {
            return None;
        }
        let owner = self.owners.get(&owner_key)?;
        let index = owner
            .tokens
            .partition_point(|token| token.range.start < selection.start);
        let occurrence = owner
            .tokens
            .get(index)
            .filter(|token| token.range == selection)?;
        if owner
            .pending
            .as_ref()
            .is_some_and(|pending| intersects(&pending.range, &selection))
            || self.ignored_words.contains(&occurrence.identity)
        {
            return None;
        }
        let entry = self.memo.get(&occurrence.token)?;
        if combined_verdict(entry, &self.provider_status.effective_languages)
            != TokenVerdict::Rejected
        {
            return None;
        }
        Some(SpellingTarget {
            document: self.document,
            enable_tenure: self.enable_tenure,
            provider_generation: self.provider_status.generation,
            owner: owner_key,
            snapshot_generation: owner.snapshot_generation,
            range: selection,
            exact_token: occurrence.token.clone(),
            identity: occurrence.identity.clone(),
        })
    }

    /// Dispatch-time guard. Callers must pass the live owner text and live
    /// document ignore projection; byte-range coincidence alone is never enough.
    pub(crate) fn revalidate_target(
        &self,
        target: &SpellingTarget,
        live_text: &str,
        ignored_words: &IgnoredWords,
    ) -> bool {
        if !self.enabled
            || target.document != self.document
            || target.enable_tenure != self.enable_tenure
            || target.provider_generation != self.provider_status.generation
            || self.provider_status.capability != ProviderCapability::Available
            || !self.ignore_available
            || ignored_words.availability() != IgnoredWordsAvailability::Available
            || self.ignored_words.contains(&target.identity)
            || ignored_words.identities().contains(&target.identity)
        {
            return false;
        }
        let Some(owner) = self.owners.get(&target.owner) else {
            return false;
        };
        if owner.text != live_text || owner.snapshot_generation != target.snapshot_generation {
            return false;
        }
        let Some(token) = live_text.get(target.range.clone()) else {
            return false;
        };
        if token != target.exact_token
            || !spelling_token_ranges(token)
                .iter()
                .any(|range| *range == (0..token.len()))
        {
            return false;
        }
        self.memo.get(token).is_some_and(|entry| {
            combined_verdict(entry, &self.provider_status.effective_languages)
                == TokenVerdict::Rejected
        })
    }

    /// One bounded scheduling turn: drain callbacks, retire watchdog-expired
    /// requests, discover a bounded source prefix, then submit prioritized work.
    /// `provider.status()` is a cached read and must never probe the OS.
    pub(crate) fn advance(
        &mut self,
        provider: &mut dyn SpellingProvider,
        now: Instant,
    ) -> SpellingWorkSummary {
        let publication_revision = provider.notification_revision();
        let mut visible_changed = self.reconcile_provider_status(provider.status().validated());
        visible_changed |= self.drain_completions(provider, now);
        visible_changed |= self.expire_requests(provider, now);
        // Cancellation/watchdog transitions can change the adapter status
        // without producing a completion; reconcile before discovery/submission.
        visible_changed |= self.reconcile_provider_status(provider.status().validated());
        self.advance_discovery(now);
        visible_changed |= self.submit_queued(provider, now);
        // Submission can detect a disconnected adapter and change status.
        visible_changed |= self.reconcile_provider_status(provider.status().validated());
        // Fence memoized verdicts against a callback accepted after the drain's
        // per-completion publication check but before this bounded UI turn ends.
        if provider.notification_revision() != publication_revision {
            self.invalidate_provider_verdicts();
            visible_changed = true;
        }
        self.update_retry_jobs(now);
        let next_deadline = self.next_deadline(now);
        SpellingWorkSummary {
            visible_changed,
            retryable: next_deadline.is_some(),
            coverage_pending: !self.scan_order.is_empty(),
            next_deadline,
        }
    }

    fn reconcile_provider_status(&mut self, status: ProviderStatus) -> bool {
        let status = status.validated();
        let changed = self.provider_status != status;
        if changed {
            self.provider_status = status;
            self.clear_memo_and_queues();
            self.in_flight.clear();
            self.requeue_all_owners();
        }
        changed
    }

    fn drain_completions(&mut self, provider: &mut dyn SpellingProvider, now: Instant) -> bool {
        let mut visible_changed = false;
        for _ in 0..MAX_COMPLETIONS_PER_UPDATE {
            let completion = provider.poll_completion();
            // Polling may publish a refresh, expire a watchdog, or discover a
            // disconnected transport even when it returns no completion.
            visible_changed |= self.reconcile_provider_status(provider.status().validated());
            let Some(completion) = completion else {
                break;
            };
            let Some(in_flight) = self.in_flight.remove(&completion.id) else {
                continue;
            };
            if completion.document != in_flight.document
                || completion.enable_tenure != in_flight.enable_tenure
                || completion.provider_generation != in_flight.provider_generation
                || completion.notification_revision != provider.notification_revision()
                || completion.notification_revision == u64::MAX
                || completion.language != in_flight.language
            {
                continue;
            }
            let converted =
                self.convert_completion(&in_flight.key, completion.result, in_flight.attempt, now);
            self.set_language_result(&in_flight.key, in_flight.language, converted);
            visible_changed = true;
            if completion.notification_revision != provider.notification_revision() {
                self.invalidate_provider_verdicts();
            }
        }
        visible_changed
    }

    fn invalidate_provider_verdicts(&mut self) {
        self.clear_memo_and_queues();
        self.in_flight.clear();
        self.requeue_all_owners();
    }

    fn convert_completion(
        &self,
        token: &str,
        result: LanguageCheckResult,
        attempt: u8,
        now: Instant,
    ) -> LanguageMemo {
        match result {
            LanguageCheckResult::Accepted => LanguageMemo::Accepted,
            LanguageCheckResult::Unknown => unknown_memo(attempt, now),
            LanguageCheckResult::Rejected(ranges) => {
                if ranges.is_empty() || ranges.len() > MAX_RANGES_PER_COMPLETION {
                    return unknown_memo(attempt, now);
                }
                let mut converted = Vec::with_capacity(ranges.len());
                for range in ranges {
                    let Some(range) = token_utf16_range_to_utf8_grapheme_range(
                        token,
                        range.start as usize,
                        range.length as usize,
                    ) else {
                        return unknown_memo(attempt, now);
                    };
                    converted.push(range);
                }
                converted.sort_by_key(|range| (range.start, range.end));
                converted.dedup();
                LanguageMemo::Rejected(converted)
            }
        }
    }

    fn expire_requests(&mut self, provider: &mut dyn SpellingProvider, now: Instant) -> bool {
        let expired =
            self.in_flight
                .iter()
                .filter_map(|(id, request)| {
                    (now.saturating_duration_since(request.submitted_at) >= REQUEST_WATCHDOG)
                        .then_some((
                            *id,
                            request.key.clone(),
                            request.language.clone(),
                            request.provider_generation,
                            request.attempt,
                        ))
                })
                .collect::<Vec<_>>();
        let changed = !expired.is_empty();
        for (id, key, language, generation, attempt) in expired {
            provider.cancel_request(id, self.document, generation);
            self.in_flight.remove(&id);
            self.set_language_result(
                &key,
                language,
                unknown_memo(MAX_RETRY_ATTEMPTS.max(attempt), now),
            );
        }
        changed
    }

    fn advance_discovery(&mut self, now: Instant) {
        if !self.enabled
            || self.provider_status.capability != ProviderCapability::Available
            || self.provider_status.effective_languages.is_empty()
        {
            return;
        }
        let mut visited = 0usize;
        while visited < MAX_DISCOVERY_TOKENS_PER_UPDATE {
            let Some(key) = self.scan_order.pop_front() else {
                break;
            };
            let Some(owner) = self.owners.get(&key) else {
                continue;
            };
            let priority = owner.priority();
            let pending = owner.pending.as_ref().map(|word| word.range.clone());
            visited = visited.saturating_add(owner.tokens.len());
            let tokens = owner
                .tokens
                .iter()
                .filter(|token| {
                    !pending
                        .as_ref()
                        .is_some_and(|range| intersects(range, &token.range))
                })
                .map(|token| token.token.clone())
                .collect::<Vec<_>>();
            for token in tokens {
                self.enqueue_token(&token, priority, now);
            }
        }
    }

    fn submit_queued(&mut self, provider: &mut dyn SpellingProvider, now: Instant) -> bool {
        if !self.enabled || self.provider_status.capability != ProviderCapability::Available {
            return false;
        }
        let mut changed = false;
        while self.in_flight.len() < MAX_NATIVE_REQUESTS_IN_FLIGHT {
            let Some(queued) = self.pop_queued() else {
                break;
            };
            let QueuedRequest {
                request,
                key,
                priority,
                attempt,
            } = queued;
            let id = request.id;
            let language = request.language.clone();
            match provider.submit(request) {
                Ok(()) => {
                    self.in_flight.insert(
                        id,
                        InFlightRequest {
                            key,
                            language,
                            submitted_at: now,
                            enable_tenure: self.enable_tenure,
                            provider_generation: self.provider_status.generation,
                            document: self.document,
                            attempt,
                        },
                    );
                }
                Err((ProviderSubmitError::Busy, request)) => {
                    let language = request.language.clone();
                    self.queued_keys.insert((key.clone(), language.clone()));
                    self.queues[priority.index()].push_front(QueuedRequest {
                        request,
                        key,
                        priority,
                        attempt,
                    });
                    break;
                }
                Err((ProviderSubmitError::Unavailable, request)) => {
                    self.set_language_result(&key, request.language, unknown_memo(attempt, now));
                    changed = true;
                }
            }
        }
        changed
    }

    fn pop_queued(&mut self) -> Option<QueuedRequest> {
        for queue in &mut self.queues {
            if let Some(request) = queue.pop_front() {
                self.queued_keys
                    .remove(&(request.key.clone(), request.request.language.clone()));
                return Some(request);
            }
        }
        None
    }

    fn enqueue_token(&mut self, token: &str, priority: WorkPriority, now: Instant) {
        if !self.enabled
            || token.is_empty()
            || token.len() > MAX_TOKEN_BYTES
            || self.provider_status.capability != ProviderCapability::Available
            || IgnoredWordIdentity::from_word(token)
                .is_ok_and(|identity| self.ignored_words.contains(&identity))
        {
            return;
        }
        let key = token.to_owned();
        if !self.ensure_memo_entry(&key) {
            return;
        }
        self.use_clock = self.use_clock.saturating_add(1);
        if let Some(entry) = self.memo.get_mut(&key) {
            entry.last_used = self.use_clock;
            if entry
                .languages
                .values()
                .any(|result| matches!(result, LanguageMemo::Accepted))
            {
                return;
            }
        }
        let missing = self
            .provider_status
            .effective_languages
            .iter()
            .filter_map(|language| {
                let result = self
                    .memo
                    .get(&key)
                    .and_then(|entry| entry.languages.get(language));
                let attempt = match result {
                    None => Some(1),
                    Some(LanguageMemo::Accepted | LanguageMemo::Rejected(_)) => None,
                    Some(LanguageMemo::Unknown { attempts, retry_at }) => (*attempts
                        < MAX_RETRY_ATTEMPTS
                        && retry_at.is_some_and(|deadline| now >= deadline))
                    .then_some((*attempts).saturating_add(1)),
                };
                attempt.map(|attempt| (language.clone(), attempt))
            })
            .collect::<Vec<_>>();
        if missing.is_empty() {
            return;
        }
        for (language, attempt) in missing {
            if self.next_request == u64::MAX {
                return;
            }
            if self.queued_keys.contains(&(key.clone(), language.clone()))
                || self
                    .in_flight
                    .values()
                    .any(|request| request.key == key && request.language == language)
            {
                continue;
            }
            let id = RequestId(self.next_request);
            self.next_request = self.next_request.saturating_add(1);
            let request = ProviderRequest {
                id,
                document: self.document,
                enable_tenure: self.enable_tenure,
                provider_generation: self.provider_status.generation,
                language: language.clone(),
                token: token.to_owned(),
            };
            self.queued_keys.insert((key.clone(), language));
            self.queues[priority.index()].push_back(QueuedRequest {
                request,
                key: key.clone(),
                priority,
                attempt,
            });
        }
    }

    fn update_retry_jobs(&mut self, now: Instant) {
        if !self.enabled {
            return;
        }
        let due = self
            .memo
            .iter()
            .filter_map(|(key, entry)| {
                if entry
                    .languages
                    .values()
                    .any(|result| matches!(result, LanguageMemo::Accepted))
                {
                    return None;
                }
                let has_unqueued_work =
                    self.provider_status
                        .effective_languages
                        .iter()
                        .any(|language| {
                            let pending =
                                self.queued_keys.contains(&(key.clone(), language.clone()))
                                    || self.in_flight.values().any(|request| {
                                        &request.key == key && &request.language == language
                                    });
                            if pending {
                                return false;
                            }
                            match entry.languages.get(language) {
                                None => true,
                                Some(LanguageMemo::Unknown { attempts, retry_at }) => {
                                    *attempts < MAX_RETRY_ATTEMPTS
                                        && retry_at.is_some_and(|deadline| now >= deadline)
                                }
                                Some(LanguageMemo::Accepted | LanguageMemo::Rejected(_)) => false,
                            }
                        });
                has_unqueued_work.then_some(key.clone())
            })
            .take(MAX_DISCOVERY_TOKENS_PER_UPDATE)
            .collect::<Vec<_>>();
        for token in due {
            self.enqueue_token(&token, WorkPriority::Backlog, now);
        }
    }

    fn set_language_result(&mut self, key: &str, language: LanguageId, result: LanguageMemo) {
        if !self.ensure_memo_entry(key) {
            return;
        }
        if let Some(entry) = self.memo.get_mut(key) {
            entry.languages.insert(language, result);
            self.use_clock = self.use_clock.saturating_add(1);
            entry.last_used = self.use_clock;
        }
    }

    fn ensure_memo_entry(&mut self, key: &str) -> bool {
        if self.memo.contains_key(key) {
            return true;
        }
        while self.memo.len() >= MAX_MEMO_ENTRIES {
            if !self.evict_one_memo() {
                return false;
            }
        }
        self.memo.insert(
            key.to_owned(),
            MemoEntry {
                languages: HashMap::new(),
                last_used: self.use_clock,
            },
        );
        true
    }

    fn evict_one_memo(&mut self) -> bool {
        let candidate = self
            .memo
            .iter()
            .filter_map(|(key, entry)| {
                let pending = self.queued_keys.iter().any(|(queued, _)| queued == key)
                    || self.in_flight.values().any(|request| &request.key == key);
                (!pending).then_some((key.clone(), entry.last_used))
            })
            .min_by_key(|(_, used)| *used)
            .map(|(key, _)| key);
        let Some(key) = candidate else {
            return false;
        };
        self.memo.remove(&key);
        true
    }

    fn requeue_all_owners(&mut self) {
        let mut keys = self
            .owners
            .iter()
            .map(|(key, owner)| (!owner.caret_priority, *key))
            .collect::<Vec<_>>();
        keys.sort_by_key(|(priority, _)| *priority);
        self.scan_order = keys.into_iter().map(|(_, key)| key).collect();
    }

    fn queue_owner(&mut self, key: SourceOwnerKey, front: bool) {
        self.scan_order.retain(|queued| *queued != key);
        if front {
            self.scan_order.push_front(key);
        } else {
            self.scan_order.push_back(key);
        }
    }

    fn clear_queued_requests(&mut self) {
        for queue in &mut self.queues {
            queue.clear();
        }
        self.queued_keys.clear();
    }

    fn clear_memo_and_queues(&mut self) {
        self.memo.clear();
        self.clear_queued_requests();
    }

    fn clear_all_transient_state(&mut self) {
        self.clear_memo_and_queues();
        self.in_flight.clear();
        self.owners.clear();
        self.scan_order.clear();
        self.ignored_words.clear();
        self.ignore_available = true;
    }

    fn has_immediate_work(&self) -> bool {
        self.enabled
            && self.provider_status.capability == ProviderCapability::Available
            && !self.provider_status.effective_languages.is_empty()
            && (!self.queues.iter().all(VecDeque::is_empty) || !self.scan_order.is_empty())
    }

    fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let queued = self
            .has_immediate_work()
            .then(|| now.checked_add(SCHEDULER_BACKPRESSURE_DELAY))
            .flatten();
        let watchdog = self
            .in_flight
            .values()
            .filter_map(|request| request.submitted_at.checked_add(REQUEST_WATCHDOG))
            .min();
        let retry = (self.enabled
            && self.provider_status.capability == ProviderCapability::Available)
            .then(|| {
                self.memo
                    .values()
                    .flat_map(|entry| entry.languages.values())
                    .filter_map(|memo| {
                        if let LanguageMemo::Unknown {
                            attempts,
                            retry_at: Some(deadline),
                        } = memo
                        {
                            (*attempts < MAX_RETRY_ATTEMPTS && *deadline > now).then_some(*deadline)
                        } else {
                            None
                        }
                    })
                    .min()
            })
            .flatten();
        [queued, watchdog, retry].into_iter().flatten().min()
    }
}

fn combined_verdict(entry: &MemoEntry, languages: &[LanguageId]) -> TokenVerdict {
    if languages.is_empty() {
        return TokenVerdict::Unknown;
    }
    if languages
        .iter()
        .any(|language| matches!(entry.languages.get(language), Some(LanguageMemo::Accepted)))
    {
        return TokenVerdict::Accepted;
    }
    if languages.iter().all(|language| {
        matches!(
            entry.languages.get(language),
            Some(LanguageMemo::Rejected(_))
        )
    }) {
        TokenVerdict::Rejected
    } else {
        TokenVerdict::Unknown
    }
}

fn unknown_memo(attempts: u8, now: Instant) -> LanguageMemo {
    let retry_at = if attempts >= MAX_RETRY_ATTEMPTS {
        None
    } else {
        let factor = 1u32
            .checked_shl(u32::from(attempts.saturating_sub(1)).min(16))
            .unwrap_or(u32::MAX);
        now.checked_add(
            RETRY_BASE_DELAY
                .checked_mul(factor)
                .unwrap_or(RETRY_MAX_DELAY)
                .min(RETRY_MAX_DELAY),
        )
    };
    LanguageMemo::Unknown { attempts, retry_at }
}

fn owner_tokens(text: &str) -> Vec<TokenOccurrence> {
    spelling_token_ranges(text)
        .into_iter()
        .filter_map(|range| {
            let token = text.get(range.clone())?;
            if token.len() > MAX_TOKEN_BYTES {
                return None;
            }
            let identity = IgnoredWordIdentity::from_word(token).ok()?;
            Some(TokenOccurrence {
                range,
                token: token.to_owned(),
                identity,
            })
        })
        .collect()
}

fn shift_range(range: &Range<usize>, delta: isize) -> Option<Range<usize>> {
    Some(range.start.checked_add_signed(delta)?..range.end.checked_add_signed(delta)?)
}

fn intersects(left: &Range<usize>, right: &Range<usize>) -> bool {
    left.start < right.end && right.start < left.end
}

fn floor_char_boundary(text: &str, mut offset: usize) -> usize {
    offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn pending_word_at_caret(text: &str, caret: usize) -> Option<PendingEditedWord> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let start = floor_char_boundary(text, caret.saturating_sub(MAX_TOKEN_BYTES));
    let local = text.get(start..caret)?;
    let range = spelling_token_ranges(local)
        .into_iter()
        .rev()
        .find(|range| {
            range.end <= local.len()
                && local[range.end..]
                    .chars()
                    .all(|character| !character.is_whitespace())
        })?;
    let absolute = start.checked_add(range.start)?..start.checked_add(range.end)?;
    let token = text.get(absolute.clone())?.to_owned();
    (token.len() <= MAX_TOKEN_BYTES).then_some(PendingEditedWord {
        range: absolute,
        token,
    })
}

//! App-private, provider-neutral spelling work and freshness coordination.
//!
//! This module owns transient exact-token memoization, source-owner snapshots,
//! bounded discovery and request queues. Native adapters own only their
//! platform resources and bounded transport; callers own semantic event wiring
//! and presentation geometry.

use scriptcraft_model::{
    body_offsets::token_utf16_range_to_utf8_grapheme_range,
    spelling::{
        spelling_token_ranges, IgnoredWordIdentity, IgnoredWords, IgnoredWordsAvailability,
    },
};
use scriptcraft_commands::EditorSurface;
use std::{
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

pub(crate) const MAX_MEMO_ENTRIES: usize = 16_384;
pub(crate) const MAX_MEMO_PAYLOAD_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const MAX_PENDING_REQUEST_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_NATIVE_REQUESTS_IN_FLIGHT: usize = 8;
pub(crate) const MAX_TOKEN_BYTES: usize = 1_024;
pub(crate) const MAX_EFFECTIVE_LANGUAGES: usize = 16;
pub(crate) const MAX_LANGUAGE_ID_BYTES: usize = 128;
pub(crate) const MAX_COMPLETIONS_PER_UPDATE: usize = 64;
pub(crate) const MAX_RANGES_PER_COMPLETION: usize = 256;
pub(crate) const MAX_COMPLETION_RANGE_BYTES: usize = 64 * 1024;
pub(crate) const MAX_OWNERS: usize = 4_096;
pub(crate) const MAX_OWNER_SNAPSHOT_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_TOTAL_OWNER_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_OCCURRENCES: usize = 131_072;
pub(crate) const MAX_OCCURRENCE_PAYLOAD_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_CACHED_OWNER_RANGES: usize = 1_024;
pub(crate) const MAX_CACHED_OWNER_TOKENS_PER_QUERY: usize = 4_096;
pub(crate) const MAX_GEOMETRY_CACHE_ENTRIES: usize = 16_384;
pub(crate) const MAX_GEOMETRY_CACHE_BYTES: usize = 2 * 1024 * 1024;
pub(crate) const MAX_DISCOVERY_BYTES_PER_UPDATE: usize = 32 * 1024;
pub(crate) const MAX_DISCOVERY_TOKENS_PER_UPDATE: usize = 4_096;
pub(crate) const HIGH_PRIORITY_DISCOVERY_QUOTA_BYTES: usize = 24 * 1024;
pub(crate) const DISCOVERY_WINDOW_BYTES: usize = 4 * 1024;
pub(crate) const MAX_SUBMISSIONS_PER_UPDATE: usize = MAX_NATIVE_REQUESTS_IN_FLIGHT;
pub(crate) const REQUEST_WATCHDOG: Duration = Duration::from_secs(10);
pub(crate) const RETRY_BASE_DELAY: Duration = Duration::from_millis(250);
pub(crate) const RETRY_MAX_DELAY: Duration = Duration::from_secs(30);
pub(crate) const MAX_RETRY_ATTEMPTS: u8 = 7;
pub(crate) const SEGMENTATION_POLICY_VERSION: u16 = 1;

const SCHEDULER_BACKPRESSURE_DELAY: Duration = Duration::from_millis(100);
const OCCURRENCE_ACCOUNTING_OVERHEAD: usize = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct DocumentTenure(u64);

impl DocumentTenure {
    pub(crate) fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct RequestId(u64);

impl RequestId {
    pub(crate) fn get(self) -> u64 {
        self.0
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct SourceOwnerId(u64);

impl SourceOwnerId {
    pub(crate) fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SourceOwnerHandle {
    document: DocumentTenure,
    id: SourceOwnerId,
    owner_tenure: u64,
    snapshot_generation: u64,
}

impl SourceOwnerHandle {
    pub(crate) fn key(self) -> SourceOwnerId {
        self.id
    }

    pub(crate) fn snapshot_generation(self) -> u64 {
        self.snapshot_generation
    }

    pub(crate) fn owner_tenure(self) -> u64 {
        self.owner_tenure
    }

    pub(crate) fn document_tenure(self) -> DocumentTenure {
        self.document
    }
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
            || self.effective_languages.iter().any(|language| {
                language.0.is_empty() || language.0.len() > MAX_LANGUAGE_ID_BYTES
            })
        {
            return Self::unavailable(
                self.generation,
                ProviderUnavailableReason::ProviderFailure,
            );
        }
        let mut seen = HashSet::new();
        self.effective_languages.retain(|language| seen.insert(language.clone()));
        if self.effective_languages.is_empty() && self.capability == ProviderCapability::Available {
            self.capability =
                ProviderCapability::Unavailable(ProviderUnavailableReason::NoPreferredInstalledLanguage);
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
    fn notification_revision(&self) -> u64 { 0 }
    fn refresh(&mut self, reason: ProviderRefreshReason);
    fn submit(
        &mut self,
        request: ProviderRequest,
    ) -> Result<(), (ProviderSubmitError, ProviderRequest)>;
    fn poll_completion(&mut self) -> Option<ProviderCompletion>;
    fn invalidate(&mut self, document: DocumentTenure, enable_tenure: u64, provider_generation: u64);
    /// Retire one watchdog-expired request without waiting for native work. The
    /// adapter should publish WatchdogExpired/unavailable status until an
    /// explicit lifecycle refresh successfully restores capability.
    fn cancel_request(&mut self, request: RequestId, document: DocumentTenure, provider_generation: u64);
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
    owners: HashMap<SourceOwnerKey, SourceOwnerHandle>,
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
            owners: HashMap::new(),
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
            self.coordinator.set_enabled(self.provider.as_mut(), enabled);
        }
    }

    fn create_provider(&mut self, context: &eframe::egui::Context, development_mode: bool) {
        #[cfg(not(target_os = "windows"))]
        let _ = development_mode;
        #[cfg(target_os = "macos")]
        if let Some(main_thread) = objc2::MainThreadMarker::new() {
            self.provider = Box::new(crate::platform::macos::macos_spelling::MacOsSpellingProvider::new(
                main_thread,
                context.clone(),
            ));
        }
        #[cfg(target_os = "windows")]
        {
            self.provider = Box::new(crate::platform::windows::windows_spelling::WindowsSpellingProvider::new(
                context.clone(),
                development_mode,
            ));
        }
        self.provider_created = true;
    }

    pub(crate) fn refresh(&mut self, reason: ProviderRefreshReason) {
        if self.initialized && self.coordinator.enabled() {
            self.coordinator.refresh_provider(self.provider.as_mut(), reason);
        }
    }

    pub(crate) fn set_enabled(&mut self, enabled: bool) {
        if self.initialized {
            self.coordinator.set_enabled(self.provider.as_mut(), enabled);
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
        self.owners.clear();
        self.document_identity = None;
        self.observed_ignored_words = None;
        self.observed_revision = 0;
        self.observed_mutation_token = 0;
        self.last_active_owner = None;
    }

    pub(crate) fn owner(&self, key: SourceOwnerKey) -> Option<SourceOwnerHandle> {
        self.owners.get(&key).copied()
    }

    pub(crate) fn register_owner(
        &mut self,
        key: SourceOwnerKey,
        text: String,
        visible: bool,
        caret_priority: bool,
    ) -> Option<SourceOwnerHandle> {
        if let Some(handle) = self.owners.get(&key).copied() {
            return Some(handle);
        }
        let handle = self.coordinator.register_owner(key, text, visible, caret_priority).ok()?;
        self.owners.insert(key, handle);
        Some(handle)
    }

    pub(crate) fn change_owner_text(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        change: OwnerTextChange,
        completion: Option<CompletionReason>,
        now: Instant,
    ) -> bool {
        let Some(handle) = self.owners.get(&key).copied() else { return false };
        let Ok(updated) = self.coordinator.change_owner_text(handle, updated_text, change, completion, now) else {
            return false;
        };
        self.owners.insert(key, updated);
        true
    }

    pub(crate) fn reset_owner_snapshot(
        &mut self,
        key: SourceOwnerKey,
        updated_text: String,
        visible: bool,
        caret_priority: bool,
    ) -> bool {
        let Some(handle) = self.owners.get(&key).copied() else {
            return self.register_owner(key, updated_text, visible, caret_priority).is_some();
        };
        let Ok(updated) = self.coordinator.reset_owner_snapshot(handle, updated_text, visible, caret_priority) else {
            return false;
        };
        self.owners.insert(key, updated);
        true
    }

    pub(crate) fn finalize_pending(&mut self, key: SourceOwnerKey, reason: CompletionReason, now: Instant) -> bool {
        self.owners.get(&key).copied().is_some_and(|handle| {
            self.coordinator.finalize_pending(handle, reason, now).unwrap_or(false)
        })
    }

    pub(crate) fn finalize_if_caret_left(&mut self, key: SourceOwnerKey, caret: usize, now: Instant) -> bool {
        self.owners.get(&key).copied().is_some_and(|handle| {
            self.coordinator.finalize_if_caret_left(handle, caret, now).unwrap_or(false)
        })
    }

    pub(crate) fn remove_owner(&mut self, key: SourceOwnerKey) {
        if let Some(handle) = self.owners.remove(&key) {
            let _ = self.coordinator.remove_owner(handle);
        }
    }

    pub(crate) fn cached_ranges(
        &self,
        key: SourceOwnerKey,
        range: Range<usize>,
    ) -> Vec<Range<usize>> {
        self.owner(key).map_or_else(Vec::new, |handle| self.coordinator.cached_ranges(handle, range))
    }

    pub(crate) fn target_for_selection(
        &self,
        key: SourceOwnerKey,
        selection: Range<usize>,
    ) -> Option<SpellingTarget> {
        let handle = self.owner(key)?;
        self.coordinator.target_for_selection(handle, selection)
    }

    pub(crate) fn revalidate_target(
        &self,
        target: &SpellingTarget,
        live_text: &str,
        ignored_words: &IgnoredWords,
    ) -> bool {
        self.coordinator.revalidate_target(target, live_text, ignored_words)
    }

    pub(crate) fn set_owner_visible(&mut self, key: SourceOwnerKey, visible: bool) {
        if let Some(handle) = self.owners.get(&key).copied() {
            let caret = self.last_active_owner == Some(key);
            let _ = self.coordinator.update_owner_priority(handle, visible, caret);
        }
    }

    pub(crate) fn document_identity(&self) -> Option<&Arc<()>> {
        self.document_identity.as_ref()
    }

    pub(crate) fn bind_document(&mut self, identity: Arc<()>, mutation_token: u64) -> bool {
        let changed = self.document_identity.as_ref().is_none_or(|current| !Arc::ptr_eq(current, &identity));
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

    pub(crate) fn observe_mutation_token(&mut self, token: u64) -> bool {
        if token == self.observed_mutation_token {
            return false;
        }
        self.observed_mutation_token = token;
        true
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
            if let Some(previous) = self.last_active_owner.and_then(|owner| self.owners.get(&owner).copied()) {
                let _ = self.coordinator.finalize_pending(
                    previous,
                    CompletionReason::FocusDeparture,
                    Instant::now(),
                );
                let _ = self.coordinator.update_owner_priority(previous, false, false);
            }
        }
        self.last_active_owner = Some(key);
        if let Some(handle) = self.owners.get(&key).copied() {
            let _ = self.coordinator.update_owner_priority(handle, false, true);
        }
    }

    pub(crate) fn finalize_active_owner(&mut self) {
        if let Some(key) = self.last_active_owner {
            let _ = self.finalize_pending(key, CompletionReason::FocusDeparture, Instant::now());
            if let Some(handle) = self.owners.get(&key).copied() {
                let _ = self.coordinator.update_owner_priority(handle, false, false);
            }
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
            let _ = self.reset_owner_snapshot(key, text.to_owned(), false, false);
        };
        for paragraph in &project.title_page {
            register(SpellingSurface::TitlePage, paragraph.id.as_str(), SpellingField::Title, &paragraph.text);
        }
        for owner in &project.elements {
            let element = owner.as_element();
            register(SpellingSurface::Body, element.id.as_str(), SpellingField::Body, &element.text);
        }
        let board: &BeatBoard = project.beat_board();
        for card in &board.cards {
            register(SpellingSurface::BeatBoard, card.id.as_str(), SpellingField::Title, &card.title);
            for paragraph in &card.paragraphs {
                register(SpellingSurface::BeatBoard, paragraph.id.as_str(), SpellingField::Body, &paragraph.text);
            }
        }
        for note in project.script_notes().iter() {
            register(SpellingSurface::ScriptNote, note.id.as_str(), SpellingField::Title, &note.title);
            for paragraph in &note.paragraphs {
                register(SpellingSurface::ScriptNote, paragraph.id.as_str(), SpellingField::Body, &paragraph.text);
            }
        }
        drop(register);
        let retired = self.owners.keys().copied().filter(|key| !seen.contains(key)).collect::<Vec<_>>();
        for key in retired { self.remove_owner(key); }
    }

    pub(crate) fn update_ignored_words(&mut self, project: &scriptcraft_model::Project) {
        if self.observed_ignored_words.as_ref() == Some(project.ignored_words()) {
            return;
        }
        let changed = self.coordinator.update_ignored_words(project.ignored_words());
        self.observed_ignored_words = Some(project.ignored_words().clone());
        for handle in changed {
            let _ = self.coordinator.prioritize_owner(handle, false, Instant::now());
        }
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
    SourceOwnerKey { surface, stable_id: stable_owner_id(stable_id), field }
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
                self.spelling.refresh(ProviderRefreshReason::DocumentActivation);
            }
            self.spelling.register_project_owners(self.session.project());
            self.spelling.note_revision(self.session.revision());
        } else if self.spelling.observe_revision(self.session.revision()) {
            // Catch successful semantic publications that did not pass through
            // a spelling-aware command boundary (for example, a host follow-up).
            self.spelling.register_project_owners(self.session.project());
        }
        self.spelling.update_ignored_words(self.session.project());
        changed
    }

    pub(crate) fn current_spelling_owner_position(&self) -> Option<(SourceOwnerKey, usize)> {
        use scriptcraft_session::editing::{
            BeatSelection, BeatTextField, ScriptNoteField, ScriptNoteSelection,
        };
        if self.script_note_workspace.focused && self.script_note_workspace.viewport_focused {
            if let ScriptNoteSelection::Text { note, field, focus, .. } = self.session.script_note_selection() {
                let note_model = self.session.project().script_notes().get(note)?;
                let key = match field {
                    ScriptNoteField::Title => source_owner_key(SpellingSurface::ScriptNote, note.as_str(), SpellingField::Title),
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
            if let BeatSelection::Text { card, field, focus, .. } = self.session.beat_selection() {
                let card_model = self.session.project().beat_board().cards.iter().find(|item| &item.id == card)?;
                let key = match field {
                    BeatTextField::Title => source_owner_key(SpellingSurface::BeatBoard, card.as_str(), SpellingField::Title),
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
            && self.title_view.surface_focused
        {
            let selection = self.session.title_selection();
            let paragraph = self.session.project().title_page.get(selection.focus.element)?;
            return Some((source_owner_key(SpellingSurface::TitlePage, paragraph.id.as_str(), SpellingField::Title), selection.focus.offset));
        }
        if self.surface_focused && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body {
            let selection = self.session.selection();
            let element = self.session.project().elements.get(selection.focus.element)?.as_element();
            return Some((source_owner_key(SpellingSurface::Body, element.id.as_str(), SpellingField::Body), selection.focus.offset));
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
            if let ScriptNoteSelection::Text { note, field, anchor, focus } = self.session.script_note_selection() {
                let note_model = self.session.project().script_notes().get(note)?;
                let (stable_id, text, field_kind) = match field {
                    ScriptNoteField::Title => (note.as_str(), note_model.title.as_str(), SpellingField::Title),
                    ScriptNoteField::Body => {
                        let paragraph = note_model.paragraphs.get(focus.paragraph)?;
                        (paragraph.id.as_str(), paragraph.text.as_str(), SpellingField::Body)
                    }
                };
                if anchor.paragraph != focus.paragraph { return None; }
                return Some(snapshot(
                    source_owner_key(SpellingSurface::ScriptNote, stable_id, field_kind),
                    text, anchor.offset, focus.offset,
                ));
            }
        }
        if self.beat_text.focused {
            if let BeatSelection::Text { card, field, anchor, focus } = self.session.beat_selection() {
                let card_model = self.session.project().beat_board().cards.iter().find(|item| &item.id == card)?;
                let (stable_id, text, field_kind) = match field {
                    BeatTextField::Title => (card.as_str(), card_model.title.as_str(), SpellingField::Title),
                    BeatTextField::Body => {
                        let paragraph = card_model.paragraphs.get(focus.paragraph)?;
                        (paragraph.id.as_str(), paragraph.text.as_str(), SpellingField::Body)
                    }
                };
                if anchor.paragraph != focus.paragraph { return None; }
                return Some(snapshot(
                    source_owner_key(SpellingSurface::BeatBoard, stable_id, field_kind),
                    text, anchor.offset, focus.offset,
                ));
            }
        }
        if self.active_editor_surface() == scriptcraft_commands::EditorSurface::TitlePage
            && self.title_view.surface_focused
        {
            let selection = self.session.title_selection();
            if selection.anchor.element != selection.focus.element { return None; }
            let paragraph = self.session.project().title_page.get(selection.focus.element)?;
            return Some(snapshot(
                source_owner_key(SpellingSurface::TitlePage, paragraph.id.as_str(), SpellingField::Title),
                &paragraph.text, selection.anchor.offset, selection.focus.offset,
            ));
        }
        if self.surface_focused && self.active_editor_surface() == scriptcraft_commands::EditorSurface::Body {
            let selection = self.session.selection();
            if selection.anchor.element != selection.focus.element { return None; }
            let element = self.session.project().elements.get(selection.focus.element)?.as_element();
            return Some(snapshot(
                source_owner_key(SpellingSurface::Body, element.id.as_str(), SpellingField::Body),
                &element.text, selection.anchor.offset, selection.focus.offset,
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
        use scriptcraft_commands::{Command, CommandOutcome};
        if !matches!(outcome, DesktopCommandOutcome::Editor(CommandOutcome::Changed)) {
            return;
        }
        let Some(before) = before else { return };
        let now = Instant::now();
        match command {
            Command::EditorParagraphTab => {
                self.spelling.finalize_pending(before.key, CompletionReason::Tab, now);
            }
            Command::EditorParagraphEnter => {
                self.spelling.finalize_pending(before.key, CompletionReason::Enter, now);
                self.reset_spelling_after_split(before, now);
            }
            Command::EditorTextInsert { text, .. } | Command::EditorTextPaste { text, .. } => {
                let completion = (matches!(command, Command::EditorTextInsert { .. }) && text == " ")
                    .then_some(CompletionReason::Space);
                self.apply_spelling_insert(before, text, completion, now);
            }
            Command::EditorSmartTypeAccept { .. } => {
                self.apply_spelling_replacement(before, now);
            }
            Command::BeatBoardTextEdit { operation } => match operation {
                scriptcraft_commands::BeatTextEditValue::Insert { text }
                | scriptcraft_commands::BeatTextEditValue::Paste { text } => {
                    let completion = (matches!(operation, scriptcraft_commands::BeatTextEditValue::Insert { .. })
                        && text == " ")
                        .then_some(CompletionReason::Space);
                    self.apply_spelling_insert(before, text, completion, now);
                }
                scriptcraft_commands::BeatTextEditValue::DeleteBackward => {
                    self.apply_spelling_delete(before, true, false, now);
                }
                scriptcraft_commands::BeatTextEditValue::DeleteForward => {
                    self.apply_spelling_delete(before, false, true, now);
                }
                scriptcraft_commands::BeatTextEditValue::Enter => {
                    self.spelling.finalize_pending(before.key, CompletionReason::Enter, now);
                    self.reset_spelling_after_split(before, now);
                }
            },
            Command::ScriptNoteTextEdit { edit } => match &edit.operation {
                scriptcraft_commands::ScriptNoteTextOperationValue::Insert { text }
                | scriptcraft_commands::ScriptNoteTextOperationValue::Paste { text } => {
                    let completion = (matches!(&edit.operation, scriptcraft_commands::ScriptNoteTextOperationValue::Insert { .. })
                        && text == " ")
                        .then_some(CompletionReason::Space);
                    self.apply_spelling_insert(before, text, completion, now);
                }
                scriptcraft_commands::ScriptNoteTextOperationValue::DeleteBackward => {
                    self.apply_spelling_delete(before, true, false, now);
                }
                scriptcraft_commands::ScriptNoteTextOperationValue::DeleteForward => {
                    self.apply_spelling_delete(before, false, true, now);
                }
                scriptcraft_commands::ScriptNoteTextOperationValue::Enter => {
                    self.spelling.finalize_pending(before.key, CompletionReason::Enter, now);
                    self.reset_spelling_after_split(before, now);
                }
            },
            Command::EditorDeleteBackward => {
                self.apply_spelling_delete(before, true, false, now);
            }
            Command::EditDelete => {
                self.apply_spelling_delete(before, false, false, now);
            }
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
        if !matches!(outcome, DesktopCommandOutcome::Editor(CommandOutcome::Changed)) { return; }
        let Some((old_key, _)) = before else { return };
        let now = Instant::now();
        if let Some((new_key, caret)) = self.current_spelling_owner_position() {
            if new_key == old_key {
                let _ = self.spelling.finalize_if_caret_left(old_key, caret, now);
            } else {
                self.spelling.finalize_pending(old_key, CompletionReason::FocusDeparture, now);
                self.spelling.note_active_owner(new_key);
            }
        } else {
            self.spelling.finalize_active_owner();
        }
    }

    fn apply_spelling_insert(
        &mut self,
        before: SpellingEditSnapshot,
        text: &str,
        completion: Option<CompletionReason>,
        now: Instant,
    ) {
        let Some(after) = self.current_spelling_edit_snapshot() else {
            self.spelling.register_project_owners(self.session.project());
            return;
        };
        if after.key != before.key {
            self.spelling.register_project_owners(self.session.project());
            return;
        }
        let Some(end) = before.selection.start.checked_add(text.len()) else {
            self.spelling.register_project_owners(self.session.project());
            return;
        };
        if after.text.get(before.selection.start..end) != Some(text) {
            self.spelling.register_project_owners(self.session.project());
            return;
        }
        let changed = self.spelling.change_owner_text(
            before.key,
            after.text,
            OwnerTextChange {
                old_range: before.selection,
                new_range: after.caret.saturating_sub(text.len())..after.caret,
                caret_byte: after.caret,
            },
            completion,
            now,
        );
        if !changed {
            self.spelling.register_project_owners(self.session.project());
        }
    }

    fn apply_spelling_delete(
        &mut self,
        before: SpellingEditSnapshot,
        backward: bool,
        forward: bool,
        now: Instant,
    ) {
        let Some(after) = self.current_spelling_edit_snapshot() else {
            self.spelling.register_project_owners(self.session.project());
            return;
        };
        if after.key != before.key {
            self.spelling.register_project_owners(self.session.project());
            return;
        }
        let Some(removed_bytes) = before.text.len().checked_sub(after.text.len()) else {
            self.spelling.register_project_owners(self.session.project());
            return;
        };
        let old_range = if !before.selection.is_empty() {
            before.selection.clone()
        } else if backward {
            after.caret..before.caret
        } else if forward {
            let Some(end) = before.caret.checked_add(removed_bytes) else { return };
            before.caret..end
        } else {
            return;
        };
        if old_range.end > before.text.len() || old_range.len() != removed_bytes {
            self.spelling.register_project_owners(self.session.project());
            return;
        }
        let changed = self.spelling.change_owner_text(
            before.key,
            after.text,
            OwnerTextChange {
                old_range: old_range.clone(),
                new_range: after.caret..after.caret,
                caret_byte: after.caret,
            },
            None,
            now,
        );
        if !changed {
            self.spelling.register_project_owners(self.session.project());
        }
    }

    fn apply_spelling_replacement(&mut self, before: SpellingEditSnapshot, now: Instant) {
        let Some(after) = self.current_spelling_edit_snapshot() else {
            self.spelling.register_project_owners(self.session.project());
            return;
        };
        if after.key != before.key {
            self.spelling.register_project_owners(self.session.project());
            return;
        }
        if before.text == after.text {
            return;
        }
        let mut prefix = before.text.as_bytes().iter().zip(after.text.as_bytes())
            .take_while(|(left, right)| left == right).count();
        while prefix > 0
            && (!before.text.is_char_boundary(prefix) || !after.text.is_char_boundary(prefix))
        {
            prefix -= 1;
        }
        let mut suffix = before.text.as_bytes()[prefix..].iter().rev()
            .zip(after.text.as_bytes()[prefix..].iter().rev())
            .take_while(|(left, right)| left == right).count();
        while suffix > 0
            && (!before.text.is_char_boundary(before.text.len() - suffix)
                || !after.text.is_char_boundary(after.text.len() - suffix))
        {
            suffix -= 1;
        }
        let changed = self.spelling.change_owner_text(
            before.key,
            after.text.clone(),
            OwnerTextChange {
                old_range: prefix..before.text.len() - suffix,
                new_range: prefix..after.text.len() - suffix,
                caret_byte: after.caret,
            },
            None,
            now,
        );
        if !changed {
            self.spelling.register_project_owners(self.session.project());
        }
    }

    fn reset_spelling_after_split(&mut self, before: SpellingEditSnapshot, _now: Instant) {
        let split_at = before.selection.start.min(before.text.len());
        if !before.text.is_char_boundary(split_at) { return; }
        let prefix = before.text[..split_at].to_owned();
        let _ = self.spelling.reset_owner_snapshot(before.key, prefix, false, false);
        if let Some(after) = self.current_spelling_edit_snapshot() {
            let _ = self.spelling.reset_owner_snapshot(after.key, after.text, false, true);
        } else {
            self.spelling.register_project_owners(self.session.project());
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

    fn invalidate(&mut self, _document: DocumentTenure, _enable_tenure: u64, _provider_generation: u64) {}

    fn cancel_request(&mut self, _request: RequestId, _document: DocumentTenure, _provider_generation: u64) {}

    fn retire_document(&mut self, _document: DocumentTenure) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkPriority {
    CompletedToken,
    CaretOwner,
    VisibleOwner,
    Backlog,
}

impl WorkPriority {
    fn index(self) -> usize {
        match self {
            Self::CompletedToken => 0,
            Self::CaretOwner => 1,
            Self::VisibleOwner => 2,
            Self::Backlog => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompletionReason {
    Space,
    Tab,
    Enter,
    Navigation,
    FocusDeparture,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OwnerTextChange {
    pub(crate) old_range: Range<usize>,
    pub(crate) new_range: Range<usize>,
    pub(crate) caret_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnerRegistrationError {
    DuplicateKey,
    OwnerLimit,
    SnapshotLimit,
    StaleHandle,
    InvalidChangeRange,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MemoKey {
    token: String,
    provider_generation: u64,
    segmentation_policy: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LanguageMemo {
    Accepted,
    Rejected(Vec<Range<usize>>),
    Unknown { attempts: u8, retry_at: Option<Instant> },
}

#[derive(Debug)]
struct MemoEntry {
    languages: HashMap<LanguageId, LanguageMemo>,
    last_used: u64,
}

#[derive(Debug, Clone)]
struct QueuedRequest {
    request: ProviderRequest,
    key: MemoKey,
    priority: WorkPriority,
    attempt: u8,
}

#[derive(Debug)]
struct InFlightRequest {
    key: MemoKey,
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
    snapshot_generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct OccurrenceRef {
    owner: SourceOwnerId,
    snapshot_generation: u64,
    start: usize,
}

#[derive(Debug, Clone)]
struct PendingEditedWord {
    range: Range<usize>,
    token: String,
}

#[derive(Debug, Clone)]
struct ScanCursor {
    start: usize,
    end: usize,
    position: usize,
    skip_leading_partial: bool,
    skip_trailing_partial: bool,
}

#[derive(Debug)]
struct OwnerState {
    key: SourceOwnerKey,
    owner_tenure: u64,
    snapshot_generation: u64,
    text: String,
    visible: bool,
    caret_priority: bool,
    tokens: Vec<TokenOccurrence>,
    scans: VecDeque<ScanCursor>,
    pending: Option<PendingEditedWord>,
    scan_deferred: bool,
}

impl OwnerState {
    fn handle(&self, document: DocumentTenure, id: SourceOwnerId) -> SourceOwnerHandle {
        SourceOwnerHandle {
            document,
            id,
            owner_tenure: self.owner_tenure,
            snapshot_generation: self.snapshot_generation,
        }
    }

    fn priority(&self) -> WorkPriority {
        if self.caret_priority {
            WorkPriority::CaretOwner
        } else if self.visible {
            WorkPriority::VisibleOwner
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
    owner: SourceOwnerHandle,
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
    pub(crate) fn owner(&self) -> SourceOwnerHandle {
        self.owner
    }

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
        if selection.start >= selection.end
            || text.get(selection.clone()).is_none_or(str::is_empty)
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
            && live_text.get(selection).is_some_and(|text| text == captured.target.exact_token())
            && self.revalidate_target(&captured.target, live_text, ignored_words)
    }
}

impl super::state::ScriptCraftApp {
    pub(crate) fn capture_script_spelling_context_target(
        &self,
        surface: EditorSurface,
    ) -> Option<ScriptSpellingContextTarget> {
        if match surface {
            EditorSurface::Body => !self.ime_preedit.is_empty(),
            EditorSurface::TitlePage => !self.title_view.ime_preedit.is_empty(),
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
                let element = self.session.project().elements.get(start.element)?.as_element();
                (
                    source_owner_key(SpellingSurface::Body, element.id.as_str(), SpellingField::Body),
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
        let target = self.spelling.target_for_selection(owner_key, exact_selection)?;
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
                    source_owner_key(SpellingSurface::Body, element.id.as_str(), SpellingField::Body),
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
        let Ok(word) = scriptcraft_commands::IgnoredWordValue::new(
            captured.target.exact_token().to_owned(),
        ) else {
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
) -> (scriptcraft_session::editing::Position, scriptcraft_session::editing::Position) {
    if (selection.anchor.element, selection.anchor.offset)
        <= (selection.focus.element, selection.focus.offset)
    {
        (selection.anchor, selection.focus)
    } else {
        (selection.focus, selection.anchor)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SpellingCounters {
    pub(crate) requests_submitted: u64,
    pub(crate) completions_drained: u64,
    pub(crate) stale_completions_dropped: u64,
    pub(crate) cache_hits: u64,
    pub(crate) cache_misses: u64,
    pub(crate) deferred_for_capacity: u64,
    pub(crate) discovery_bytes: u64,
    pub(crate) discovery_tokens: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct SpellingWorkSummary {
    pub(crate) visible_changed: bool,
    pub(crate) retryable: bool,
    pub(crate) coverage_pending: bool,
    pub(crate) next_deadline: Option<Instant>,
    pub(crate) counters: SpellingCounters,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenVerdict {
    Unknown,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, Copy, Default)]
struct ScanBudget {
    bytes: usize,
    tokens: usize,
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
    ignore_generation: u64,
    owners: HashMap<SourceOwnerId, OwnerState>,
    owner_keys: HashMap<SourceOwnerKey, SourceOwnerId>,
    scan_order: VecDeque<SourceOwnerId>,
    next_owner: u64,
    next_owner_tenure: u64,
    owner_snapshot_bytes: usize,
    memo: HashMap<MemoKey, MemoEntry>,
    memo_payload_bytes: usize,
    use_clock: u64,
    queues: [VecDeque<QueuedRequest>; 4],
    queued_keys: HashSet<(MemoKey, LanguageId)>,
    pending_request_bytes: usize,
    in_flight: HashMap<RequestId, InFlightRequest>,
    next_request: u64,
    occurrences: usize,
    occurrence_payload_bytes: usize,
    reverse_ignore_index: HashMap<IgnoredWordIdentity, BTreeSet<OccurrenceRef>>,
    counters: SpellingCounters,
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
            ignore_generation: 0,
            owners: HashMap::new(),
            owner_keys: HashMap::new(),
            scan_order: VecDeque::new(),
            next_owner: 1,
            next_owner_tenure: 1,
            owner_snapshot_bytes: 0,
            memo: HashMap::new(),
            memo_payload_bytes: 0,
            use_clock: 1,
            queues: std::array::from_fn(|_| VecDeque::new()),
            queued_keys: HashSet::new(),
            pending_request_bytes: 0,
            in_flight: HashMap::new(),
            next_request: 1,
            occurrences: 0,
            occurrence_payload_bytes: 0,
            reverse_ignore_index: HashMap::new(),
            counters: SpellingCounters::default(),
        }
    }

    pub(crate) fn document_tenure(&self) -> DocumentTenure {
        self.document
    }

    pub(crate) fn enabled(&self) -> bool {
        self.enabled
    }

    pub(crate) fn enable_tenure(&self) -> u64 {
        self.enable_tenure
    }

    pub(crate) fn provider_status(&self) -> &ProviderStatus {
        &self.provider_status
    }

    pub(crate) fn ignore_generation(&self) -> u64 {
        self.ignore_generation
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
        self.pending_request_bytes = 0;
        provider.invalidate(self.document, old_tenure, self.provider_status.generation);
        if !enabled {
            for owner in self.owners.values_mut() {
                owner.pending = None;
            }
        }
        if enabled {
            self.clear_memo_and_queues();
            self.pending_request_bytes = 0;
            for owner in self.owners.values_mut() {
                for scan in &mut owner.scans {
                    scan.position = scan.start;
                }
            }
            provider.refresh(ProviderRefreshReason::Enable);
            self.reconcile_provider_status(provider.status());
            self.scan_order.clear();
            for owner in self.owners.values_mut() {
                if owner.scans.is_empty() {
                    owner.scans.push_back(ScanCursor {
                        start: 0,
                        end: owner.text.len(),
                        position: 0,
                        skip_leading_partial: false,
                        skip_trailing_partial: false,
                    });
                }
            }
            let mut prioritized = self.owners.iter()
                .filter_map(|(id, owner)| (!owner.scans.is_empty()).then_some((owner.priority().index(), *id)))
                .collect::<Vec<_>>();
            prioritized.sort_by_key(|(priority, _)| *priority);
            self.scan_order.extend(prioritized.into_iter().map(|(_, id)| id));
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
        visible: bool,
        caret_priority: bool,
    ) -> Result<SourceOwnerHandle, OwnerRegistrationError> {
        if self.owner_keys.contains_key(&key) {
            return Err(OwnerRegistrationError::DuplicateKey);
        }
        if self.owners.len() >= MAX_OWNERS {
            return Err(OwnerRegistrationError::OwnerLimit);
        }
        if text.len() > MAX_OWNER_SNAPSHOT_BYTES
            || self.owner_snapshot_bytes.saturating_add(text.len()) > MAX_TOTAL_OWNER_SNAPSHOT_BYTES
        {
            return Err(OwnerRegistrationError::SnapshotLimit);
        }
        let id = SourceOwnerId(self.next_owner);
        self.next_owner = self.next_owner.saturating_add(1).max(1);
        let owner_tenure = self.next_owner_tenure;
        self.next_owner_tenure = self.next_owner_tenure.saturating_add(1).max(1);
        let snapshot_generation = 1;
        self.owner_snapshot_bytes = self.owner_snapshot_bytes.saturating_add(text.len());
        let state = OwnerState {
            key,
            owner_tenure,
            snapshot_generation,
            scans: VecDeque::from([ScanCursor {
                start: 0,
                end: text.len(),
                position: 0,
                skip_leading_partial: false,
                skip_trailing_partial: false,
            }]),
            text,
            visible,
            caret_priority,
            tokens: Vec::new(),
            pending: None,
            scan_deferred: false,
        };
        let handle = state.handle(self.document, id);
        self.owner_keys.insert(key, id);
        self.owners.insert(id, state);
        self.scan_order.push_back(id);
        Ok(handle)
    }

    pub(crate) fn update_owner_priority(
        &mut self,
        handle: SourceOwnerHandle,
        visible: bool,
        caret_priority: bool,
    ) -> Result<(), OwnerRegistrationError> {
        let (id, has_scans) = {
            let owner = self.owner_mut(handle).ok_or(OwnerRegistrationError::StaleHandle)?;
            owner.visible = visible;
            owner.caret_priority = caret_priority;
            if visible || caret_priority {
                owner.scan_deferred = false;
            }
            (handle.id, !owner.scans.is_empty())
        };
        if has_scans && (visible || caret_priority) && !self.scan_order.contains(&id) {
            self.scan_order.push_front(id);
        }
        Ok(())
    }

    /// Promotes a known owner for caret/visible demand and requeues its bounded
    /// cached token prefix. This is the recovery path after memo eviction; it
    /// does not tokenize or compare a whole Project.
    pub(crate) fn prioritize_owner(
        &mut self,
        handle: SourceOwnerHandle,
        caret_owner: bool,
        now: Instant,
    ) -> Result<(), OwnerRegistrationError> {
        let id = handle.id;
        let (has_scans, tokens) = {
            let owner = self.owner_mut(handle).ok_or(OwnerRegistrationError::StaleHandle)?;
            owner.caret_priority = caret_owner;
            owner.scan_deferred = false;
            let pending = owner.pending.as_ref().map(|word| word.range.clone());
            let tokens = owner.tokens.iter().take(MAX_DISCOVERY_TOKENS_PER_UPDATE)
                .filter(|token| !pending.as_ref().is_some_and(|range| intersects(range, &token.range)))
                .map(|token| token.token.clone()).collect::<Vec<_>>();
            (!owner.scans.is_empty(), tokens)
        };
        if has_scans && !self.scan_order.contains(&id) {
            self.scan_order.push_front(id);
        }
        for token in tokens {
            self.enqueue_token(&token, WorkPriority::CaretOwner, now);
        }
        Ok(())
    }

    /// Rebinds an existing owner after undo/redo or a structural publication.
    /// The new snapshot receives a generation and all prior occurrence offsets
    /// are discarded before bounded discovery restarts from its beginning.
    pub(crate) fn reset_owner_snapshot(
        &mut self,
        handle: SourceOwnerHandle,
        updated_text: String,
        visible: bool,
        caret_priority: bool,
    ) -> Result<SourceOwnerHandle, OwnerRegistrationError> {
        let Some(owner) = self.owner(handle) else {
            return Err(OwnerRegistrationError::StaleHandle);
        };
        if updated_text.len() > MAX_OWNER_SNAPSHOT_BYTES
            || self.owner_snapshot_bytes.saturating_sub(owner.text.len()).saturating_add(updated_text.len())
                > MAX_TOTAL_OWNER_SNAPSHOT_BYTES
        {
            return Err(OwnerRegistrationError::SnapshotLimit);
        }
        let id = handle.id;
        let old_bytes = owner.text.len();
        let old_tokens = owner.tokens.clone();
        for occurrence in old_tokens {
            self.remove_occurrence_accounting(id, occurrence);
        }
        let owner = self.owners.get_mut(&id).ok_or(OwnerRegistrationError::StaleHandle)?;
        owner.snapshot_generation = owner.snapshot_generation.saturating_add(1);
        owner.text = updated_text;
        owner.visible = visible;
        owner.caret_priority = caret_priority;
        owner.tokens.clear();
        owner.pending = None;
        owner.scan_deferred = false;
        owner.scans.clear();
        owner.scans.push_back(ScanCursor {
            start: 0,
            end: owner.text.len(),
            position: 0,
            skip_leading_partial: false,
            skip_trailing_partial: false,
        });
        let new_handle = owner.handle(self.document, id);
        let new_bytes = owner.text.len();
        self.owner_snapshot_bytes = self.owner_snapshot_bytes.saturating_sub(old_bytes).saturating_add(new_bytes);
        self.scan_order.retain(|owner_id| *owner_id != id);
        self.scan_order.push_front(id);
        self.resume_deferred_scans();
        Ok(new_handle)
    }

    /// Publish a successful semantic text edit with exact old/new changed
    /// ranges. Unchanged prefix/suffix are verified before the snapshot moves.
    /// Only the changed region and its neighboring token boundaries are
    /// retokenized; full-owner resets are reserved for explicit structural hints.
    pub(crate) fn change_owner_text(
        &mut self,
        handle: SourceOwnerHandle,
        updated_text: String,
        change: OwnerTextChange,
        completion: Option<CompletionReason>,
        now: Instant,
    ) -> Result<SourceOwnerHandle, OwnerRegistrationError> {
        let Some(owner) = self.owner(handle) else {
            return Err(OwnerRegistrationError::StaleHandle);
        };
        if updated_text.len() > MAX_OWNER_SNAPSHOT_BYTES
            || self.owner_snapshot_bytes.saturating_sub(owner.text.len()).saturating_add(updated_text.len())
                > MAX_TOTAL_OWNER_SNAPSHOT_BYTES
        {
            return Err(OwnerRegistrationError::SnapshotLimit);
        }
        if !valid_text_change(&owner.text, &updated_text, &change) {
            return Err(OwnerRegistrationError::InvalidChangeRange);
        }
        let id = handle.id;
        let old_bytes = owner.text.len();
        let owner_tokens = owner.tokens.clone();
        let old_pending = owner.pending.clone();
        let old_generation = owner.snapshot_generation;
        let context_start = floor_char_boundary(&owner.text, change.old_range.start.saturating_sub(MAX_TOKEN_BYTES));
        let context_end = ceil_char_boundary(
            &owner.text,
            change.old_range.end.saturating_add(MAX_TOKEN_BYTES).min(owner.text.len()),
        );
        let context_range = context_start..context_end;
        let (first, end, old_region_end) = neighbor_token_window(&owner_tokens, &context_range);
        let region_start = owner_tokens.get(first).map_or(context_start, |token| token.range.start).min(context_start);
        let old_region_end = owner_tokens
            .get(end.saturating_sub(1))
            .map_or(old_region_end, |token| token.range.end)
            .max(context_end);
        let new_region_end = shift_offset(old_region_end, change.old_range.end, change.new_range.end)
            .ok_or(OwnerRegistrationError::InvalidChangeRange)?
            .min(updated_text.len());
        let known_leading_boundary = owner_tokens.iter().any(|token| token.range.start == region_start);
        let known_trailing_boundary = old_region_end == owner.text.len()
            || owner_tokens.iter().any(|token| token.range.end == old_region_end);

        let mut retained = owner_tokens;
        let drain_end = end.min(retained.len());
        let removed = retained.drain(first..drain_end).collect::<Vec<_>>();
        for occurrence in removed {
            self.remove_occurrence_accounting(id, occurrence);
        }
        let delta = signed_delta(change.old_range.end - change.old_range.start, change.new_range.end - change.new_range.start);
        for occurrence in &mut retained {
            self.remove_occurrence_reverse_index(id, occurrence);
            if occurrence.range.start >= change.old_range.end {
                occurrence.range = shift_range(&occurrence.range, delta)
                    .ok_or(OwnerRegistrationError::InvalidChangeRange)?;
            }
            occurrence.snapshot_generation = old_generation.saturating_add(1);
        }
        let owner = self.owners.get_mut(&id).ok_or(OwnerRegistrationError::StaleHandle)?;
        owner.tokens = retained;
        owner.snapshot_generation = owner.snapshot_generation.saturating_add(1);
        owner.text = updated_text;
        let inserted_text = owner.text.get(change.new_range.clone()).unwrap_or_default();
        let punctuation_only = !inserted_text.is_empty()
            && inserted_text.chars().all(|character| !character.is_alphanumeric() && !character.is_whitespace())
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
                Some(PendingEditedWord { range, token: pending.token.clone() })
            })
        } else {
            pending_word_at_caret(&owner.text, change.caret_byte)
        };
        owner.scans.clear();
        owner.scans.push_back(ScanCursor {
            start: region_start,
            end: new_region_end.max(region_start).min(owner.text.len()),
            position: region_start,
            skip_leading_partial: region_start > 0 && !known_leading_boundary,
            skip_trailing_partial: new_region_end < owner.text.len() && !known_trailing_boundary,
        });
        owner.scan_deferred = false;
        let new_handle = owner.handle(self.document, id);
        let retained_for_index = owner.tokens.clone();
        let new_text_bytes = owner.text.len();
        for occurrence in &retained_for_index {
            self.add_occurrence_reverse_index(id, occurrence);
        }
        self.owner_snapshot_bytes = self
            .owner_snapshot_bytes
            .saturating_sub(old_bytes)
            .saturating_add(new_text_bytes);
        self.scan_order.retain(|owner_id| *owner_id != id);
        if !self.scan_order.contains(&id) {
            self.scan_order.push_front(id);
        }
        self.resume_deferred_scans();

        if completion.is_some() {
            if let Some(pending) = old_pending {
                self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
            } else if let Some(pending) = self.owners.get(&id).and_then(|owner| owner.pending.clone()) {
                self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
            }
            if let Some(owner) = self.owners.get_mut(&id) {
                owner.pending = None;
            }
        }
        Ok(new_handle)
    }

    /// Finalizes the currently pending edited word on Space/Tab/Enter or true
    /// navigation/focus departure. Punctuation insertion alone must pass no
    /// completion reason and leave the word pending.
    pub(crate) fn finalize_pending(
        &mut self,
        handle: SourceOwnerHandle,
        _reason: CompletionReason,
        now: Instant,
    ) -> Result<bool, OwnerRegistrationError> {
        let owner = self.owner_mut(handle).ok_or(OwnerRegistrationError::StaleHandle)?;
        let Some(pending) = owner.pending.take() else {
            return Ok(false);
        };
        let _range = pending.range;
        self.enqueue_token(&pending.token, WorkPriority::CompletedToken, now);
        Ok(true)
    }

    pub(crate) fn finalize_if_caret_left(
        &mut self,
        handle: SourceOwnerHandle,
        caret_byte: usize,
        now: Instant,
    ) -> Result<bool, OwnerRegistrationError> {
        let owner = self.owner(handle).ok_or(OwnerRegistrationError::StaleHandle)?;
        if owner.pending.as_ref().is_none_or(|pending| {
            (pending.range.start..=pending.range.end).contains(&caret_byte)
        }) {
            return Ok(false);
        }
        self.finalize_pending(handle, CompletionReason::Navigation, now)
    }

    pub(crate) fn remove_owner(
        &mut self,
        handle: SourceOwnerHandle,
    ) -> Result<(), OwnerRegistrationError> {
        let Some(owner) = self.owner(handle) else {
            return Err(OwnerRegistrationError::StaleHandle);
        };
        let key = owner.key;
        let id = handle.id;
        let owner = self.owners.remove(&id).ok_or(OwnerRegistrationError::StaleHandle)?;
        self.owner_snapshot_bytes = self.owner_snapshot_bytes.saturating_sub(owner.text.len());
        for occurrence in owner.tokens {
            self.remove_occurrence_accounting(id, occurrence);
        }
        self.owner_keys.remove(&key);
        self.scan_order.retain(|owner_id| *owner_id != id);
        self.resume_deferred_scans();
        Ok(())
    }

    /// Changes only the derived ignore filter. It never mutates memoized raw
    /// verdicts or invokes a provider. Returned owners are those whose newly
    /// exposed identities may need requeueing after Delete/undo.
    pub(crate) fn update_ignored_words(&mut self, words: &IgnoredWords) -> Vec<SourceOwnerHandle> {
        let updated = words.identities();
        let available = words.availability() == IgnoredWordsAvailability::Available;
        if updated == self.ignored_words && available == self.ignore_available {
            return Vec::new();
        }
        let became_visible = self
            .ignored_words
            .difference(&updated)
            .cloned()
            .collect::<Vec<_>>();
        self.ignored_words = updated;
        self.ignore_available = available;
        self.ignore_generation = self.ignore_generation.saturating_add(1);
        let mut affected = BTreeSet::new();
        for identity in became_visible {
            let references = self.reverse_ignore_index.get(&identity).cloned().unwrap_or_default();
            for reference in references {
                affected.insert(reference.owner);
                let token = self.owners.get(&reference.owner).and_then(|owner| {
                    owner.tokens.iter().find(|token| {
                        token.snapshot_generation == reference.snapshot_generation
                            && token.range.start == reference.start
                    }).map(|token| token.token.clone())
                });
                if let Some(token) = token {
                    let priority = self.owners.get(&reference.owner)
                        .map_or(WorkPriority::Backlog, OwnerState::priority);
                    self.enqueue_token(&token, priority, Instant::now());
                }
            }
        }
        affected.into_iter().filter_map(|id| {
            self.owners.get(&id).map(|owner| owner.handle(self.document, id))
        }).collect()
    }

    pub(crate) fn cached_ranges(
        &self,
        handle: SourceOwnerHandle,
        source_range: Range<usize>,
    ) -> Vec<Range<usize>> {
        if !self.enabled || source_range.start > source_range.end {
            return Vec::new();
        }
        let Some(owner) = self.owner(handle) else {
            return Vec::new();
        };
        if source_range.end > owner.text.len()
            || !owner.text.is_char_boundary(source_range.start)
            || !owner.text.is_char_boundary(source_range.end)
        {
            return Vec::new();
        }
        let pending = owner.pending.as_ref().map(|word| word.range.clone());
        let first = owner.tokens.partition_point(|token| token.range.end <= source_range.start);
        let mut ranges = Vec::new();
        for occurrence in owner.tokens.iter().skip(first).take(MAX_CACHED_OWNER_TOKENS_PER_QUERY) {
            if occurrence.range.start >= source_range.end
                || ranges.len() >= MAX_CACHED_OWNER_RANGES
                || pending.as_ref().is_some_and(|range| intersects(range, &occurrence.range))
                || self.ignored_words.contains(&occurrence.identity)
            {
                continue;
            }
            let key = self.memo_key(&occurrence.token);
            let Some(entry) = self.memo.get(&key) else {
                continue;
            };
            if let TokenVerdict::Rejected = combined_verdict(entry, &self.provider_status.effective_languages) {
                for language in &self.provider_status.effective_languages {
                    let Some(LanguageMemo::Rejected(subranges)) = entry.languages.get(language) else {
                        continue;
                    };
                    for subrange in subranges {
                        if ranges.len() >= MAX_CACHED_OWNER_RANGES {
                            break;
                        }
                        if let Some((start, end)) = occurrence.range.start.checked_add(subrange.start)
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
        handle: SourceOwnerHandle,
        selection: Range<usize>,
    ) -> Option<SpellingTarget> {
        if !self.enabled
            || !self.ignore_available
            || self.provider_status.capability != ProviderCapability::Available
        {
            return None;
        }
        let owner = self.owner(handle)?;
        let index = owner.tokens.partition_point(|token| token.range.start < selection.start);
        let occurrence = owner.tokens.get(index).filter(|token| token.range == selection)?;
        if owner.pending.as_ref().is_some_and(|pending| intersects(&pending.range, &selection))
            || self.ignored_words.contains(&occurrence.identity)
        {
            return None;
        }
        let key = self.memo_key(&occurrence.token);
        let entry = self.memo.get(&key)?;
        if combined_verdict(entry, &self.provider_status.effective_languages) != TokenVerdict::Rejected {
            return None;
        }
        Some(SpellingTarget {
            document: self.document,
            enable_tenure: self.enable_tenure,
            provider_generation: self.provider_status.generation,
            owner: handle,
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
            || target.owner.document != self.document
            || self.provider_status.capability != ProviderCapability::Available
            || !self.ignore_available
            || ignored_words.availability() != IgnoredWordsAvailability::Available
            || self.ignored_words.contains(&target.identity)
            || ignored_words.identities().contains(&target.identity)
        {
            return false;
        }
        let Some(owner) = self.owner(target.owner) else {
            return false;
        };
        if owner.text != live_text || owner.snapshot_generation != target.owner.snapshot_generation {
            return false;
        }
        let Some(token) = live_text.get(target.range.clone()) else {
            return false;
        };
        if token != target.exact_token
            || !spelling_token_ranges(token).iter().any(|range| *range == (0..token.len()))
        {
            return false;
        }
        let key = self.memo_key(token);
        self.memo.get(&key).is_some_and(|entry| {
            combined_verdict(entry, &self.provider_status.effective_languages) == TokenVerdict::Rejected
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
            coverage_pending: self.owners.values().any(|owner| owner.scan_deferred),
            next_deadline,
            counters: std::mem::take(&mut self.counters),
        }
    }

    fn reconcile_provider_status(&mut self, status: ProviderStatus) -> bool {
        let status = status.validated();
        let changed = self.provider_status != status;
        if changed {
            self.provider_status = status;
            self.clear_memo_and_queues();
            self.in_flight.clear();
            self.pending_request_bytes = 0;
            for owner in self.owners.values_mut() {
                for scan in &mut owner.scans {
                    scan.position = scan.start;
                    scan.skip_leading_partial = false;
                }
                if owner.scans.is_empty() {
                    owner.scans.push_back(ScanCursor {
                        start: 0,
                        end: owner.text.len(),
                        position: 0,
                        skip_leading_partial: false,
                        skip_trailing_partial: false,
                    });
                }
            }
            self.scan_order.retain(|id| self.owners.get(id).is_some_and(|owner| !owner.scans.is_empty()));
            let pending_owners = self.owners.iter()
                .filter_map(|(id, owner)| (!owner.scans.is_empty()).then_some(*id))
                .collect::<Vec<_>>();
            for id in pending_owners {
                if !self.scan_order.contains(&id) {
                    self.scan_order.push_back(id);
                }
            }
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
            self.counters.completions_drained = self.counters.completions_drained.saturating_add(1);
            let Some(in_flight) = self.in_flight.remove(&completion.id) else {
                self.counters.stale_completions_dropped = self.counters.stale_completions_dropped.saturating_add(1);
                continue;
            };
            self.pending_request_bytes = self.pending_request_bytes.saturating_sub(
                in_flight.key.token.len().saturating_add(in_flight.language.0.len()),
            );
            if completion.document != self.document
                || completion.document != in_flight.document
                || completion.enable_tenure != self.enable_tenure
                || completion.enable_tenure != in_flight.enable_tenure
                || completion.provider_generation != self.provider_status.generation
                || completion.provider_generation != in_flight.provider_generation
                || completion.notification_revision != provider.notification_revision()
                || completion.notification_revision == u64::MAX
                || completion.language != in_flight.language
                || !self.enabled
            {
                self.counters.stale_completions_dropped = self.counters.stale_completions_dropped.saturating_add(1);
                continue;
            }
            let converted = self.convert_completion(
                &in_flight.key.token,
                completion.result,
                in_flight.attempt,
                now,
            );
            self.set_language_result(&in_flight.key, in_flight.language, converted, now);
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
        self.pending_request_bytes = 0;
        for owner in self.owners.values_mut() {
            for scan in &mut owner.scans {
                scan.position = scan.start;
                scan.skip_leading_partial = false;
            }
            if owner.scans.is_empty() {
                owner.scans.push_back(ScanCursor {
                    start: 0,
                    end: owner.text.len(),
                    position: 0,
                    skip_leading_partial: false,
                    skip_trailing_partial: false,
                });
            }
        }
        self.scan_order.retain(|id| self.owners.get(id).is_some_and(|owner| !owner.scans.is_empty()));
        let pending_owners = self.owners.iter()
            .filter_map(|(id, owner)| (!owner.scans.is_empty()).then_some(*id))
            .collect::<Vec<_>>();
        for id in pending_owners {
            if !self.scan_order.contains(&id) {
                self.scan_order.push_back(id);
            }
        }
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
                if ranges.is_empty()
                    || ranges.len() > MAX_RANGES_PER_COMPLETION
                    || ranges.len().saturating_mul(std::mem::size_of::<NativeUtf16Range>())
                        > MAX_COMPLETION_RANGE_BYTES
                {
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
        let expired = self
            .in_flight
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
            if let Some(request) = self.in_flight.remove(&id) {
                self.pending_request_bytes = self.pending_request_bytes.saturating_sub(
                    request.key.token.len().saturating_add(request.language.0.len()),
                );
            }
            self.set_language_result(
                &key,
                language,
                unknown_memo(MAX_RETRY_ATTEMPTS.max(attempt), now),
                now,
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
        let mut budget = ScanBudget {
            bytes: MAX_DISCOVERY_BYTES_PER_UPDATE,
            tokens: MAX_DISCOVERY_TOKENS_PER_UPDATE,
        };
        let mut idle_turns = 0usize;
        while budget.bytes > 0 && budget.tokens > 0 && !self.scan_order.is_empty() {
            let high_priority_bytes = MAX_DISCOVERY_BYTES_PER_UPDATE.saturating_sub(budget.bytes);
            let prefer_background = high_priority_bytes >= HIGH_PRIORITY_DISCOVERY_QUOTA_BYTES;
            let Some(id) = self.pop_prioritized_scan_owner(prefer_background) else {
                break;
            };
            let Some((priority, discovered, consumed, still_pending)) = self.scan_owner_step(id, &mut budget) else {
                idle_turns = idle_turns.saturating_add(1);
                if idle_turns >= self.owners.len().max(1) {
                    break;
                }
                continue;
            };
            idle_turns = 0;
            self.counters.discovery_bytes = self.counters.discovery_bytes.saturating_add(consumed as u64);
            self.counters.discovery_tokens = self.counters.discovery_tokens.saturating_add(discovered.len() as u64);
            for (token, range) in discovered {
                let pending = self.owners.get(&id).and_then(|owner| owner.pending.as_ref())
                    .is_some_and(|pending| intersects(&pending.range, &range));
                if !pending {
                    self.enqueue_token(&token, priority, now);
                }
            }
            if still_pending && !self.scan_order.contains(&id) {
                self.scan_order.push_back(id);
            } else if self.owners.get(&id).is_some_and(|owner| owner.scan_deferred) {
                self.scan_order.retain(|queued| *queued != id);
            }
        }
    }

    fn pop_prioritized_scan_owner(&mut self, prefer_background: bool) -> Option<SourceOwnerId> {
        let mut selected = None;
        let mut selected_priority = usize::MAX;
        for (index, id) in self.scan_order.iter().enumerate() {
            let priority = self.owners.get(id).map_or(usize::MAX, |owner| owner.priority().index());
            if prefer_background && priority < WorkPriority::VisibleOwner.index() {
                continue;
            }
            if priority < selected_priority {
                selected = Some((index, *id));
                selected_priority = priority;
                if priority == 0 {
                    break;
                }
            }
        }
        if selected.is_none() && prefer_background {
            return self.pop_prioritized_scan_owner(false);
        }
        let (index, id) = selected?;
        self.scan_order.remove(index);
        Some(id)
    }

    fn scan_owner_step(
        &mut self,
        id: SourceOwnerId,
        budget: &mut ScanBudget,
    ) -> Option<(WorkPriority, Vec<(String, Range<usize>)>, usize, bool)> {
        let (priority, discovered, consumed, still_pending, resume_end) = {
            let owner = self.owners.get_mut(&id)?;
            let priority = owner.priority();
            let scan = owner.scans.front_mut()?;
            if scan.position >= scan.end {
                owner.scans.pop_front();
                return Some((priority, Vec::new(), 0, !owner.scans.is_empty()));
            }
            let range_end = scan.end;
            let old_position = scan.position;
            let nominal_limit = old_position.saturating_add(DISCOVERY_WINDOW_BYTES).min(range_end);
            let nominal_limit = floor_char_boundary(&owner.text, nominal_limit)
                .max(next_char_boundary(&owner.text, old_position).min(range_end));
            let lookahead_end = ceil_char_boundary(
                &owner.text,
                nominal_limit.saturating_add(MAX_TOKEN_BYTES).min(range_end),
            );
            let slice = owner.text.get(old_position..lookahead_end)?;
            let ranges = spelling_token_ranges(slice);
            let mut discovered = Vec::new();
            let mut consumed_position = nominal_limit;
            let mut carry_partial = false;
            let mut token_count = 0usize;
            for range in ranges {
                let absolute_start = old_position.saturating_add(range.start);
                let absolute_end = old_position.saturating_add(range.end);
                if absolute_start < old_position || absolute_start >= nominal_limit {
                    continue;
                }
                if scan.skip_leading_partial && absolute_start == old_position {
                    if absolute_end <= nominal_limit {
                        scan.skip_leading_partial = false;
                    } else {
                        carry_partial = true;
                    }
                    continue;
                }
                if absolute_end > nominal_limit {
                    carry_partial = true;
                    continue;
                }
                if scan.skip_trailing_partial && nominal_limit == scan.end && absolute_end == scan.end {
                    continue;
                }
                if absolute_end <= absolute_start || absolute_end > owner.text.len() {
                    continue;
                }
                let Some(token) = owner.text.get(absolute_start..absolute_end) else {
                    continue;
                };
                token_count += 1;
                if token_count > budget.tokens {
                    consumed_position = absolute_start;
                    break;
                }
                consumed_position = absolute_end;
                if token.len() <= MAX_TOKEN_BYTES && IgnoredWordIdentity::from_word(token).is_ok() {
                    discovered.push((token.to_owned(), absolute_start..absolute_end));
                }
            }
            if consumed_position == nominal_limit && token_count == 0 {
                consumed_position = nominal_limit;
            }
            let consumed = consumed_position.saturating_sub(old_position);
            scan.position = consumed_position;
            if carry_partial && scan.position == nominal_limit {
                scan.skip_leading_partial = true;
            }
            budget.bytes = budget.bytes.saturating_sub(consumed.max(1));
            budget.tokens = budget.tokens.saturating_sub(token_count.min(budget.tokens));
            let scan_finished = scan.position >= scan.end;
            if scan_finished {
                owner.scans.pop_front();
            }
            let still_pending = !owner.scans.is_empty() || !scan_finished;
            (priority, discovered, consumed, still_pending, range_end)
        };

        let mut admitted = Vec::new();
        for (token, range) in discovered {
            if !self.add_occurrence(id, range.clone(), token.clone()) {
                if let Some(owner) = self.owners.get_mut(&id) {
                    owner.scan_deferred = true;
                    let owner_len = owner.text.len();
                    owner.scans.push_front(ScanCursor {
                        start: range.start,
                        end: resume_end.max(range.end),
                        position: range.start,
                        skip_leading_partial: false,
                        skip_trailing_partial: resume_end < owner_len,
                    });
                }
                return Some((priority, admitted, consumed, false));
            }
            admitted.push((token, range));
        }
        Some((priority, admitted, consumed, still_pending))
    }

    fn submit_queued(&mut self, provider: &mut dyn SpellingProvider, now: Instant) -> bool {
        if !self.enabled || self.provider_status.capability != ProviderCapability::Available {
            return false;
        }
        let mut changed = false;
        let mut submitted = 0usize;
        while self.in_flight.len() < MAX_NATIVE_REQUESTS_IN_FLIGHT
            && submitted < MAX_SUBMISSIONS_PER_UPDATE
        {
            let Some(queued) = self.pop_queued() else {
                break;
            };
            let QueuedRequest { request, key, priority, attempt } = queued;
            let id = request.id;
            let language = request.language.clone();
            match provider.submit(request) {
                Ok(()) => {
                    self.in_flight.insert(id, InFlightRequest {
                        key,
                        language,
                        submitted_at: now,
                        enable_tenure: self.enable_tenure,
                        provider_generation: self.provider_status.generation,
                        document: self.document,
                        attempt,
                    });
                    self.counters.requests_submitted = self.counters.requests_submitted.saturating_add(1);
                    submitted += 1;
                }
                Err((ProviderSubmitError::Busy, request)) => {
                    let language = request.language.clone();
                    self.queued_keys.insert((key.clone(), language.clone()));
                    self.queues[priority.index()].push_front(QueuedRequest { request, key, priority, attempt });
                    break;
                }
                Err((ProviderSubmitError::Unavailable, request)) => {
                    self.pending_request_bytes = self.pending_request_bytes.saturating_sub(
                        request.token.len().saturating_add(request.language.0.len()),
                    );
                    self.set_language_result(
                        &key,
                        request.language,
                        unknown_memo(attempt, now),
                        now,
                    );
                    changed = true;
                }
            }
        }
        changed
    }

    fn pop_queued(&mut self) -> Option<QueuedRequest> {
        for queue in &mut self.queues {
            if let Some(request) = queue.pop_front() {
                self.queued_keys.remove(&(request.key.clone(), request.request.language.clone()));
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
        let key = self.memo_key(token);
        if !self.ensure_memo_entry(&key) {
            self.counters.deferred_for_capacity = self.counters.deferred_for_capacity.saturating_add(1);
            return;
        }
        self.use_clock = self.use_clock.saturating_add(1);
        if let Some(entry) = self.memo.get_mut(&key) {
            entry.last_used = self.use_clock;
            if entry.languages.values().any(|result| matches!(result, LanguageMemo::Accepted)) {
                self.counters.cache_hits = self.counters.cache_hits.saturating_add(1);
                return;
            }
        }
        let missing = self.provider_status.effective_languages.iter().filter_map(|language| {
            let result = self.memo.get(&key).and_then(|entry| entry.languages.get(language));
            let attempt = match result {
                None => Some(1),
                Some(LanguageMemo::Accepted | LanguageMemo::Rejected(_)) => None,
                Some(LanguageMemo::Unknown { attempts, retry_at }) => {
                    (*attempts < MAX_RETRY_ATTEMPTS && retry_at.is_some_and(|deadline| now >= deadline))
                        .then_some((*attempts).saturating_add(1))
                }
            };
            attempt.map(|attempt| (language.clone(), attempt))
        }).collect::<Vec<_>>();
        if missing.is_empty() {
            self.counters.cache_hits = self.counters.cache_hits.saturating_add(1);
            return;
        }
        self.counters.cache_misses = self.counters.cache_misses.saturating_add(1);
        for (language, attempt) in missing {
            if self.next_request == u64::MAX {
                self.counters.deferred_for_capacity = self.counters.deferred_for_capacity.saturating_add(1);
                return;
            }
            if self.queued_keys.contains(&(key.clone(), language.clone()))
                || self.in_flight.values().any(|request| request.key == key && request.language == language)
            {
                continue;
            }
            let bytes = token.len().saturating_add(language.0.len());
            if self.pending_request_bytes.saturating_add(bytes) > MAX_PENDING_REQUEST_BYTES {
                self.counters.deferred_for_capacity = self.counters.deferred_for_capacity.saturating_add(1);
                return;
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
            self.pending_request_bytes = self.pending_request_bytes.saturating_add(bytes);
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
        let due = self.memo.iter().filter_map(|(key, entry)| {
            if entry.languages.values().any(|result| matches!(result, LanguageMemo::Accepted)) {
                return None;
            }
            let has_unqueued_work = self.provider_status.effective_languages.iter().any(|language| {
                let pending = self.queued_keys.contains(&(key.clone(), language.clone()))
                    || self.in_flight.values().any(|request| &request.key == key && &request.language == language);
                if pending {
                    return false;
                }
                match entry.languages.get(language) {
                    None => true,
                    Some(LanguageMemo::Unknown { attempts, retry_at }) => {
                        *attempts < MAX_RETRY_ATTEMPTS && retry_at.is_some_and(|deadline| now >= deadline)
                    }
                    Some(LanguageMemo::Accepted | LanguageMemo::Rejected(_)) => false,
                }
            });
            has_unqueued_work.then_some(key.token.clone())
        }).take(MAX_DISCOVERY_TOKENS_PER_UPDATE).collect::<Vec<_>>();
        for token in due {
            self.enqueue_token(&token, WorkPriority::Backlog, now);
        }
    }

    fn set_language_result(
        &mut self,
        key: &MemoKey,
        language: LanguageId,
        result: LanguageMemo,
        now: Instant,
    ) {
        if !self.ensure_memo_entry(key) {
            self.counters.deferred_for_capacity = self.counters.deferred_for_capacity.saturating_add(1);
            return;
        }
        let old_bytes = self.memo.get(key).map_or(0, |entry| memo_entry_payload_bytes(key, entry));
        if let Some(entry) = self.memo.get_mut(key) {
            entry.languages.insert(language, result);
            self.use_clock = self.use_clock.saturating_add(1);
            entry.last_used = self.use_clock;
        }
        let new_bytes = self.memo.get(key).map_or(0, |entry| memo_entry_payload_bytes(key, entry));
        self.memo_payload_bytes = self.memo_payload_bytes.saturating_sub(old_bytes).saturating_add(new_bytes);
        if self.memo_payload_bytes > MAX_MEMO_PAYLOAD_BYTES {
            self.evict_memo(now);
        }
    }

    fn ensure_memo_entry(&mut self, key: &MemoKey) -> bool {
        if self.memo.contains_key(key) {
            return true;
        }
        while self.memo.len() >= MAX_MEMO_ENTRIES
            || self.memo_payload_bytes.saturating_add(key.token.len() + 64) > MAX_MEMO_PAYLOAD_BYTES
        {
            if !self.evict_one_memo() {
                return false;
            }
        }
        self.memo.insert(key.clone(), MemoEntry { languages: HashMap::new(), last_used: self.use_clock });
        self.memo_payload_bytes = self.memo_payload_bytes.saturating_add(key.token.len() + 64);
        true
    }

    fn evict_memo(&mut self, _now: Instant) {
        while self.memo_payload_bytes > MAX_MEMO_PAYLOAD_BYTES {
            if !self.evict_one_memo() {
                break;
            }
        }
    }

    fn evict_one_memo(&mut self) -> bool {
        let candidate = self.memo.iter().filter_map(|(key, entry)| {
            let pending = self.queued_keys.iter().any(|(queued, _)| queued == key)
                || self.in_flight.values().any(|request| &request.key == key);
            (!pending).then_some((key.clone(), entry.last_used))
        }).min_by_key(|(_, used)| *used).map(|(key, _)| key);
        let Some(key) = candidate else {
            return false;
        };
        if let Some(entry) = self.memo.remove(&key) {
            self.memo_payload_bytes = self.memo_payload_bytes.saturating_sub(memo_entry_payload_bytes(&key, &entry));
        }
        true
    }

    fn add_occurrence(&mut self, owner: SourceOwnerId, range: Range<usize>, token: String) -> bool {
        let Some(identity) = IgnoredWordIdentity::from_word(&token).ok() else {
            return true;
        };
        let generation = self.owners.get(&owner).map_or(0, |state| state.snapshot_generation);
        if self.owners.get(&owner).is_some_and(|state| state.tokens.iter().any(|item| item.range == range)) {
            return true;
        }
        let payload = token.len().saturating_add(OCCURRENCE_ACCOUNTING_OVERHEAD);
        if self.occurrences >= MAX_OCCURRENCES
            || self.occurrence_payload_bytes.saturating_add(payload) > MAX_OCCURRENCE_PAYLOAD_BYTES
        {
            if !self.evict_invisible_occurrences(payload) {
                return false;
            }
        }
        if self.occurrences >= MAX_OCCURRENCES
            || self.occurrence_payload_bytes.saturating_add(payload) > MAX_OCCURRENCE_PAYLOAD_BYTES
        {
            return false;
        }
        let occurrence = TokenOccurrence { range, token, identity, snapshot_generation: generation };
        let owner_state = match self.owners.get_mut(&owner) {
            Some(owner) => owner,
            None => return false,
        };
        let position = owner_state.tokens.partition_point(|existing| existing.range.start < occurrence.range.start);
        owner_state.tokens.insert(position, occurrence.clone());
        self.occurrences = self.occurrences.saturating_add(1);
        self.occurrence_payload_bytes = self.occurrence_payload_bytes.saturating_add(payload);
        self.add_occurrence_reverse_index(owner, &occurrence);
        true
    }

    fn evict_invisible_occurrences(&mut self, needed: usize) -> bool {
        let candidates = self.owners.iter().filter_map(|(id, owner)| (!owner.visible && !owner.caret_priority && !owner.tokens.is_empty()).then_some(*id)).collect::<Vec<_>>();
        for id in candidates {
            let Some(removed) = self.owners.get_mut(&id).map(|owner| {
                let removed = std::mem::take(&mut owner.tokens);
                owner.scans.clear();
                owner.scans.push_back(ScanCursor {
                    start: 0,
                    end: owner.text.len(),
                    position: 0,
                    skip_leading_partial: false,
                    skip_trailing_partial: false,
                });
                owner.scan_deferred = false;
                removed
            }) else { continue };
            for occurrence in removed {
                self.remove_occurrence_accounting(id, occurrence);
            }
            if !self.scan_order.contains(&id) {
                self.scan_order.push_back(id);
            }
            if self.occurrences < MAX_OCCURRENCES
                && self.occurrence_payload_bytes.saturating_add(needed) <= MAX_OCCURRENCE_PAYLOAD_BYTES
            {
                self.resume_deferred_scans();
                return true;
            }
        }
        self.occurrences < MAX_OCCURRENCES
            && self.occurrence_payload_bytes.saturating_add(needed) <= MAX_OCCURRENCE_PAYLOAD_BYTES
    }

    fn add_occurrence_reverse_index(&mut self, owner: SourceOwnerId, occurrence: &TokenOccurrence) {
        let reference = OccurrenceRef {
            owner,
            snapshot_generation: occurrence.snapshot_generation,
            start: occurrence.range.start,
        };
        self.reverse_ignore_index.entry(occurrence.identity.clone()).or_default().insert(reference);
    }

    fn remove_occurrence_reverse_index(&mut self, owner: SourceOwnerId, occurrence: &TokenOccurrence) {
        let reference = OccurrenceRef {
            owner,
            snapshot_generation: occurrence.snapshot_generation,
            start: occurrence.range.start,
        };
        let remove_identity = if let Some(entries) = self.reverse_ignore_index.get_mut(&occurrence.identity) {
            entries.remove(&reference);
            entries.is_empty()
        } else {
            false
        };
        if remove_identity {
            self.reverse_ignore_index.remove(&occurrence.identity);
        }
    }

    fn remove_occurrence_accounting(&mut self, owner: SourceOwnerId, occurrence: TokenOccurrence) {
        self.occurrences = self.occurrences.saturating_sub(1);
        self.occurrence_payload_bytes = self.occurrence_payload_bytes.saturating_sub(
            occurrence.token.len().saturating_add(OCCURRENCE_ACCOUNTING_OVERHEAD),
        );
        self.remove_occurrence_reverse_index(owner, &occurrence);
    }

    fn resume_deferred_scans(&mut self) {
        let resumed = self.owners.iter_mut().filter_map(|(id, owner)| {
            if owner.scan_deferred {
                owner.scan_deferred = false;
                Some(*id)
            } else {
                None
            }
        }).collect::<Vec<_>>();
        for id in resumed {
            if !self.scan_order.contains(&id) {
                self.scan_order.push_back(id);
            }
        }
    }

    fn clear_queued_requests(&mut self) {
        for queue in &mut self.queues {
            queue.clear();
        }
        self.queued_keys.clear();
        self.pending_request_bytes = self.in_flight.values().map(|request| {
            request.key.token.len().saturating_add(request.language.0.len())
        }).sum();
    }

    fn clear_memo_and_queues(&mut self) {
        self.memo.clear();
        self.memo_payload_bytes = 0;
        self.clear_queued_requests();
    }

    fn clear_all_transient_state(&mut self) {
        self.clear_memo_and_queues();
        self.in_flight.clear();
        self.pending_request_bytes = 0;
        self.owners.clear();
        self.owner_keys.clear();
        self.scan_order.clear();
        self.owner_snapshot_bytes = 0;
        self.occurrences = 0;
        self.occurrence_payload_bytes = 0;
        self.reverse_ignore_index.clear();
        self.ignored_words.clear();
        self.ignore_available = true;
        self.ignore_generation = self.ignore_generation.saturating_add(1);
    }

    fn owner(&self, handle: SourceOwnerHandle) -> Option<&OwnerState> {
        if handle.document != self.document {
            return None;
        }
        let owner = self.owners.get(&handle.id)?;
        (owner.owner_tenure == handle.owner_tenure
            && owner.snapshot_generation == handle.snapshot_generation)
            .then_some(owner)
    }

    fn owner_mut(&mut self, handle: SourceOwnerHandle) -> Option<&mut OwnerState> {
        if handle.document != self.document {
            return None;
        }
        let owner = self.owners.get_mut(&handle.id)?;
        (owner.owner_tenure == handle.owner_tenure
            && owner.snapshot_generation == handle.snapshot_generation)
            .then_some(owner)
    }

    fn memo_key(&self, token: &str) -> MemoKey {
        MemoKey {
            token: token.to_owned(),
            provider_generation: self.provider_status.generation,
            segmentation_policy: SEGMENTATION_POLICY_VERSION,
        }
    }

    fn has_immediate_work(&self) -> bool {
        self.enabled
            && self.provider_status.capability == ProviderCapability::Available
            && !self.provider_status.effective_languages.is_empty()
            && (!self.queues.iter().all(VecDeque::is_empty)
            || self.owners.values().any(|owner| !owner.scans.is_empty() && !owner.scan_deferred))
    }

    fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let queued = self.has_immediate_work()
            .then(|| now.checked_add(SCHEDULER_BACKPRESSURE_DELAY))
            .flatten();
        let watchdog = self.in_flight.values()
            .filter_map(|request| request.submitted_at.checked_add(REQUEST_WATCHDOG))
            .min();
        let retry = (self.enabled && self.provider_status.capability == ProviderCapability::Available)
            .then(|| self.memo.values().flat_map(|entry| entry.languages.values()).filter_map(|memo| {
                if let LanguageMemo::Unknown { attempts, retry_at: Some(deadline) } = memo {
                    (*attempts < MAX_RETRY_ATTEMPTS && *deadline > now).then_some(*deadline)
                } else {
                    None
                }
            }).min())
            .flatten();
        [queued, watchdog, retry].into_iter().flatten().min()
    }
}

fn combined_verdict(entry: &MemoEntry, languages: &[LanguageId]) -> TokenVerdict {
    if languages.is_empty() {
        return TokenVerdict::Unknown;
    }
    if languages.iter().any(|language| matches!(entry.languages.get(language), Some(LanguageMemo::Accepted))) {
        return TokenVerdict::Accepted;
    }
    if languages.iter().all(|language| matches!(entry.languages.get(language), Some(LanguageMemo::Rejected(_)))) {
        TokenVerdict::Rejected
    } else {
        TokenVerdict::Unknown
    }
}

fn memo_entry_payload_bytes(key: &MemoKey, entry: &MemoEntry) -> usize {
    key.token.len().saturating_add(64).saturating_add(
        entry.languages.iter().map(|(language, memo)| {
            language.0.len().saturating_add(32).saturating_add(match memo {
                LanguageMemo::Rejected(ranges) => ranges.len().saturating_mul(std::mem::size_of::<Range<usize>>()),
                _ => 0,
            })
        }).sum::<usize>(),
    )
}

fn unknown_memo(attempts: u8, now: Instant) -> LanguageMemo {
    let retry_at = if attempts >= MAX_RETRY_ATTEMPTS {
        None
    } else {
        let factor = 1u32.checked_shl(u32::from(attempts.saturating_sub(1)).min(16)).unwrap_or(u32::MAX);
        now.checked_add(RETRY_BASE_DELAY.checked_mul(factor).unwrap_or(RETRY_MAX_DELAY).min(RETRY_MAX_DELAY))
    };
    LanguageMemo::Unknown { attempts, retry_at }
}

fn valid_text_change(old: &str, updated: &str, change: &OwnerTextChange) -> bool {
    change.old_range.start <= change.old_range.end
        && change.new_range.start <= change.new_range.end
        && change.old_range.end <= old.len()
        && change.new_range.end <= updated.len()
        && old.is_char_boundary(change.old_range.start)
        && old.is_char_boundary(change.old_range.end)
        && updated.is_char_boundary(change.new_range.start)
        && updated.is_char_boundary(change.new_range.end)
        && change.old_range.start == change.new_range.start
        && old.get(..change.old_range.start) == updated.get(..change.new_range.start)
        && old.get(change.old_range.end..) == updated.get(change.new_range.end..)
        && change.caret_byte <= updated.len()
        && updated.is_char_boundary(change.caret_byte)
}

fn neighbor_token_window(tokens: &[TokenOccurrence], changed: &Range<usize>) -> (usize, usize, usize) {
    let first_touching = tokens.partition_point(|token| token.range.end < changed.start);
    let first = first_touching.saturating_sub(1);
    let through = tokens.partition_point(|token| token.range.start <= changed.end);
    let end = through.saturating_add(1).min(tokens.len()).max(first);
    let region_end = tokens.get(end.saturating_sub(1)).map_or(changed.end, |token| token.range.end);
    (first, end, region_end)
}

fn signed_delta(old_length: usize, new_length: usize) -> isize {
    if new_length >= old_length {
        isize::try_from(new_length - old_length).unwrap_or(isize::MAX)
    } else {
        -isize::try_from(old_length - new_length).unwrap_or(isize::MAX)
    }
}

fn shift_offset(value: usize, old_end: usize, new_end: usize) -> Option<usize> {
    if value < old_end {
        return Some(value);
    }
    if new_end >= old_end {
        value.checked_add(new_end - old_end)
    } else {
        value.checked_sub(old_end - new_end)
    }
}

fn shift_range(range: &Range<usize>, delta: isize) -> Option<Range<usize>> {
    let shift = |value: usize| {
        if delta >= 0 {
            value.checked_add(usize::try_from(delta).ok()?)
        } else {
            value.checked_sub(usize::try_from(delta.unsigned_abs()).ok()?)
        }
    };
    Some(shift(range.start)?..shift(range.end)?)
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

fn ceil_char_boundary(text: &str, mut offset: usize) -> usize {
    offset = offset.min(text.len());
    while offset < text.len() && !text.is_char_boundary(offset) {
        offset += 1;
    }
    offset
}

fn next_char_boundary(text: &str, offset: usize) -> usize {
    text.get(offset..)
        .and_then(|remaining| remaining.chars().next())
        .and_then(|character| offset.checked_add(character.len_utf8()))
        .unwrap_or(text.len())
}

fn pending_word_at_caret(text: &str, caret: usize) -> Option<PendingEditedWord> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let start = floor_char_boundary(text, caret.saturating_sub(MAX_TOKEN_BYTES));
    let local = text.get(start..caret)?;
    let range = spelling_token_ranges(local).into_iter().rev().find(|range| {
        range.end <= local.len()
            && local[range.end..].chars().all(|character| !character.is_whitespace())
    })?;
    let absolute = start.checked_add(range.start)?..start.checked_add(range.end)?;
    let token = text.get(absolute.clone())?.to_owned();
    (token.len() <= MAX_TOKEN_BYTES).then_some(PendingEditedWord { range: absolute, token })
}

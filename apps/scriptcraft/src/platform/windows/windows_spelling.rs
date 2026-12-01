//! Worker-owned adapter for the Windows native spell-checking COM API.
//!
//! Only owned requests, bounded channel state, and atomics cross the worker
//! boundary. COM interfaces, the WinRT runtime reference, language checkers,
//! enumerators, and event registrations are created, used, and released on the
//! dedicated MTA worker.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use windows::{
    core::HSTRING,
    System::UserProfile::GlobalizationPreferences,
    Win32::{
        Globalization::{
            ISpellChecker, ISpellCheckerChangedEventHandler, ISpellCheckerFactory, ISpellingError,
            SpellCheckerFactory,
        },
        System::{
            Com::CLSCTX_INPROC_SERVER,
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
    },
};

use windows::Win32::System::Com::CoCreateInstance;

use crate::app::spelling::{
    DocumentTenure, LanguageCheckResult, LanguageId, NativeUtf16Range, ProviderCapability,
    ProviderCompletion, ProviderRefreshReason, ProviderRequest, ProviderStatus,
    ProviderSubmitError, ProviderUnavailableReason, RequestId, SpellingProvider,
    MAX_COMPLETION_RANGE_BYTES, MAX_EFFECTIVE_LANGUAGES, MAX_LANGUAGE_ID_BYTES,
    MAX_NATIVE_REQUESTS_IN_FLIGHT, MAX_RANGES_PER_COMPLETION, MAX_TOKEN_BYTES,
};

const CHECK_QUEUE_CAPACITY: usize = MAX_NATIVE_REQUESTS_IN_FLIGHT;
const CONTROL_QUEUE_CAPACITY: usize = 1;
const COMPLETION_QUEUE_CAPACITY: usize = MAX_NATIVE_REQUESTS_IN_FLIGHT + CONTROL_QUEUE_CAPACITY;
const MAX_LANGUAGE_PREFERENCES_SCANNED: u32 = 4_096;
const MAX_CHECKER_ENUMERATION_STEPS: usize = MAX_RANGES_PER_COMPLETION + 1;
const WORKER_POLL_INTERVAL: Duration = Duration::from_millis(25);

fn emit_live_trace(enabled: bool, message: std::fmt::Arguments<'_>) {
    if enabled {
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr().lock(), "SC-SPELL-TRACE {message}");
    }
}
#[derive(Clone)]
struct RequestValidity {
    valid: Arc<AtomicBool>,
    document: DocumentTenure,
    enable_tenure: u64,
    provider_generation: u64,
    notification_revision: u64,
    language: LanguageId,
}

struct InFlight {
    validity: RequestValidity,
}

enum WorkerCommand {
    Check {
        request: ProviderRequest,
        valid: Arc<AtomicBool>,
        notification_revision: u64,
    },
}

enum WorkerControl {
    Refresh,
}

enum WorkerOutput {
    Refreshed {
        kind: RefreshKind,
        generation: u64,
        languages: Vec<String>,
        unavailable: Option<ProviderUnavailableReason>,
    },
    Checked {
        id: RequestId,
        result: Option<LanguageCheckResult>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefreshKind {
    Discover,
    Recheck,
}

#[derive(Clone, Copy)]
struct RecheckTarget {
    generation: u64,
    can_restore: bool,
    fallback: ProviderUnavailableReason,
}

#[derive(Default)]
struct RefreshMailbox {
    discovery: Option<u64>,
    recheck: Option<RecheckTarget>,
}

/// App-side handle. It contains no native interfaces and is safe to drop
/// without joining a worker that may be inside an RPC-backed native call.
pub(crate) struct WindowsSpellingProvider {
    status: ProviderStatus,
    control: Option<SyncSender<WorkerControl>>,
    checks: Option<SyncSender<WorkerCommand>>,
    outputs: Receiver<WorkerOutput>,
    in_flight: HashMap<RequestId, InFlight>,
    notification_revision: Arc<AtomicU64>,
    observed_notification_revision: u64,
    refresh_mailbox: Arc<Mutex<RefreshMailbox>>,
    discovery_generation: Option<u64>,
    development_mode: bool,
    generation_exhausted: bool,
    worker_disconnected: bool,
    _worker: Option<JoinHandle<()>>,
}

impl WindowsSpellingProvider {
    pub(crate) fn new(repaint_context: eframe::egui::Context, development_mode: bool) -> Self {
        let (control_sender, control_receiver) = mpsc::sync_channel(CONTROL_QUEUE_CAPACITY);
        let (check_sender, check_receiver) = mpsc::sync_channel(CHECK_QUEUE_CAPACITY);
        let (output_sender, output_receiver) = mpsc::sync_channel(COMPLETION_QUEUE_CAPACITY);
        let notification_revision = Arc::new(AtomicU64::new(0));
        let worker_revision = Arc::clone(&notification_revision);
        let refresh_mailbox = Arc::new(Mutex::new(RefreshMailbox::default()));
        let worker_mailbox = Arc::clone(&refresh_mailbox);
        let worker_repaint_context = repaint_context.clone();
        let worker = thread::Builder::new()
            .name("scriptcraft-spelling-windows".to_owned())
            .spawn(move || {
                run_worker(
                    control_receiver,
                    check_receiver,
                    output_sender,
                    worker_revision,
                    worker_mailbox,
                    worker_repaint_context,
                );
            });

        let (control, checks, worker) = match worker {
            Ok(worker) => (Some(control_sender), Some(check_sender), Some(worker)),
            Err(_) => (None, None, None),
        };
        let mut provider = Self {
            status: ProviderStatus::unavailable(0, ProviderUnavailableReason::ProviderFailure),
            control,
            checks,
            outputs: output_receiver,
            in_flight: HashMap::new(),
            notification_revision,
            observed_notification_revision: 0,
            refresh_mailbox,
            discovery_generation: None,
            development_mode,
            generation_exhausted: false,
            worker_disconnected: false,
            _worker: worker,
        };
        if provider._worker.is_some() {
            provider.refresh(ProviderRefreshReason::Startup);
        }
        provider
    }

    fn next_generation(&mut self) -> Option<u64> {
        let Some(generation) = self.status.generation.checked_add(1) else {
            self.generation_exhausted = true;
            return None;
        };
        self.status.generation = generation;
        Some(generation)
    }

    fn mark_worker_disconnected(&mut self) {
        if self.worker_disconnected {
            return;
        }
        self.worker_disconnected = true;
        self.invalidate_all();
        self.status = ProviderStatus::unavailable(
            self.status.generation,
            ProviderUnavailableReason::ProviderFailure,
        );
        emit_live_trace(
            self.development_mode,
            format_args!(
                "disconnect generation={} outcome=unavailable reason=provider-failure",
                self.status.generation
            ),
        );
    }

    fn invalidate_all(&mut self) {
        for state in self.in_flight.values() {
            state.validity.valid.store(false, Ordering::Release);
        }
    }

    fn process_outputs(&mut self) -> Option<ProviderCompletion> {
        if self.worker_disconnected {
            return None;
        }
        loop {
            match self.outputs.try_recv() {
                Ok(WorkerOutput::Refreshed {
                    kind,
                    generation,
                    languages,
                    unavailable,
                }) => {
                    if kind == RefreshKind::Discover
                        && self.discovery_generation == Some(generation)
                    {
                        self.discovery_generation = None;
                    }
                    if generation != self.status.generation
                        || self.generation_exhausted
                        || self.worker_disconnected
                    {
                        continue;
                    }
                    let effective_languages = languages
                        .into_iter()
                        .filter_map(LanguageId::new)
                        .take(MAX_EFFECTIVE_LANGUAGES)
                        .collect::<Vec<_>>();
                    self.status = if let Some(reason) = unavailable {
                        ProviderStatus::unavailable(generation, reason)
                    } else if effective_languages.is_empty() {
                        ProviderStatus::unavailable(
                            generation,
                            ProviderUnavailableReason::NoPreferredInstalledLanguage,
                        )
                    } else {
                        ProviderStatus {
                            generation,
                            capability: ProviderCapability::Available,
                            effective_languages,
                        }
                    };
                    let (outcome, reason) = status_live_labels(&self.status);
                    emit_live_trace(
                        self.development_mode,
                        format_args!(
                            "refresh-accepted kind={} generation={generation} outcome={outcome} reason={reason}",
                            refresh_kind_label(kind)
                        ),
                    );
                }
                Ok(WorkerOutput::Checked { id, result }) => {
                    let Some(in_flight) = self.in_flight.remove(&id) else {
                        continue;
                    };
                    let validity = in_flight.validity;
                    if !validity.valid.load(Ordering::Acquire)
                        || validity.provider_generation != self.status.generation
                        || validity.notification_revision != self.notification_revision()
                        || validity.notification_revision == u64::MAX
                        || self.status.capability != ProviderCapability::Available
                    {
                        continue;
                    }
                    let result = result.unwrap_or(LanguageCheckResult::Unknown);
                    return Some(ProviderCompletion {
                        id,
                        document: validity.document,
                        enable_tenure: validity.enable_tenure,
                        provider_generation: validity.provider_generation,
                        notification_revision: validity.notification_revision,
                        language: validity.language,
                        result,
                    });
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    self.mark_worker_disconnected();
                    return None;
                }
            }
        }
    }

    fn refresh_for_checker_change(&mut self) {
        let revision = self.notification_revision.load(Ordering::Acquire);
        if revision != self.observed_notification_revision {
            self.observed_notification_revision = revision;
            self.refresh(ProviderRefreshReason::ProviderInvalidated);
        }
    }
}

impl SpellingProvider for WindowsSpellingProvider {
    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }

    fn notification_revision(&self) -> u64 {
        self.notification_revision.load(Ordering::Acquire)
    }

    fn refresh(&mut self, reason: ProviderRefreshReason) {
        self.invalidate_all();
        let is_recheck = reason == ProviderRefreshReason::ProviderInvalidated;
        let old_capability = self.status.capability.clone();
        let Some(generation) = self.next_generation() else {
            emit_live_trace(
                self.development_mode,
                format_args!(
                    "refresh-request kind={} reason={} generation={} outcome=generation-exhausted",
                    if is_recheck { "recheck" } else { "discover" },
                    refresh_reason_label(reason),
                    self.status.generation
                ),
            );
            self.status = ProviderStatus::unavailable(
                self.status.generation,
                ProviderUnavailableReason::ProviderFailure,
            );
            return;
        };
        emit_live_trace(
            self.development_mode,
            format_args!(
                "refresh-request kind={} reason={} generation={generation}",
                if is_recheck { "recheck" } else { "discover" },
                refresh_reason_label(reason)
            ),
        );
        let fallback = match &old_capability {
            ProviderCapability::Unavailable(reason) => *reason,
            ProviderCapability::Available => ProviderUnavailableReason::ProviderFailure,
        };
        let can_restore = matches!(&old_capability, ProviderCapability::Available)
            || self.discovery_generation.is_some();
        self.status = if is_recheck {
            match &old_capability {
                ProviderCapability::Available => ProviderStatus {
                    generation,
                    capability: ProviderCapability::Available,
                    effective_languages: self.status.effective_languages.clone(),
                },
                ProviderCapability::Unavailable(reason) => {
                    ProviderStatus::unavailable(generation, *reason)
                }
            }
        } else {
            self.discovery_generation = Some(generation);
            ProviderStatus::unavailable(generation, ProviderUnavailableReason::ProviderFailure)
        };
        if self.worker_disconnected {
            return;
        }
        let Some(control) = &self.control else {
            return;
        };
        {
            let mut mailbox = self
                .refresh_mailbox
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if is_recheck {
                mailbox.recheck = Some(RecheckTarget {
                    generation,
                    can_restore,
                    fallback,
                });
            } else {
                mailbox.discovery = Some(generation);
                if mailbox
                    .recheck
                    .is_some_and(|target| target.generation <= generation)
                {
                    mailbox.recheck = None;
                }
            }
        }
        match control.try_send(WorkerControl::Refresh) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => self.mark_worker_disconnected(),
        }
    }

    fn submit(
        &mut self,
        request: ProviderRequest,
    ) -> Result<(), (ProviderSubmitError, ProviderRequest)> {
        if self.status.capability != ProviderCapability::Available
            || request.provider_generation != self.status.generation
            || !self.status.effective_languages.contains(&request.language)
        {
            return Err((ProviderSubmitError::Unavailable, request));
        }
        if request.token.is_empty()
            || request.token.len() > MAX_TOKEN_BYTES
            || request.token.encode_utf16().count() > u32::MAX as usize
            || self.in_flight.len() >= MAX_NATIVE_REQUESTS_IN_FLIGHT
            || self.in_flight.contains_key(&request.id)
        {
            return Err((ProviderSubmitError::Busy, request));
        }
        let Some(checks) = &self.checks else {
            return Err((ProviderSubmitError::Unavailable, request));
        };
        let valid = Arc::new(AtomicBool::new(true));
        let notification_revision = self.notification_revision();
        let command = WorkerCommand::Check {
            request: request.clone(),
            valid: Arc::clone(&valid),
            notification_revision,
        };
        match checks.try_send(command) {
            Ok(()) => {
                self.in_flight.insert(
                    request.id,
                    InFlight {
                        validity: RequestValidity {
                            valid,
                            document: request.document,
                            enable_tenure: request.enable_tenure,
                            provider_generation: request.provider_generation,
                            notification_revision,
                            language: request.language.clone(),
                        },
                    },
                );
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err((ProviderSubmitError::Busy, request)),
            Err(TrySendError::Disconnected(_)) => {
                if let Some(generation) = self.next_generation() {
                    self.status = ProviderStatus::unavailable(
                        generation,
                        ProviderUnavailableReason::ProviderFailure,
                    );
                }
                self.mark_worker_disconnected();
                Err((ProviderSubmitError::Unavailable, request))
            }
        }
    }

    fn poll_completion(&mut self) -> Option<ProviderCompletion> {
        self.refresh_for_checker_change();
        self.process_outputs()
    }

    fn invalidate(
        &mut self,
        document: DocumentTenure,
        enable_tenure: u64,
        provider_generation: u64,
    ) {
        for state in self.in_flight.values() {
            let validity = &state.validity;
            if validity.document == document
                && validity.enable_tenure == enable_tenure
                && validity.provider_generation == provider_generation
            {
                validity.valid.store(false, Ordering::Release);
            }
        }
    }

    fn cancel_request(
        &mut self,
        request: RequestId,
        document: DocumentTenure,
        provider_generation: u64,
    ) {
        let Some(state) = self.in_flight.get(&request) else {
            return;
        };
        if state.validity.document != document
            || state.validity.provider_generation != provider_generation
        {
            return;
        }
        self.invalidate_all();
        let generation = self.next_generation();
        self.status = ProviderStatus::unavailable(
            generation.unwrap_or(self.status.generation),
            if generation.is_some() {
                ProviderUnavailableReason::WatchdogExpired
            } else {
                ProviderUnavailableReason::ProviderFailure
            },
        );
        if generation.is_some() {
            emit_live_trace(
                self.development_mode,
                format_args!(
                    "watchdog generation={} outcome=unavailable reason=watchdog-expired",
                    self.status.generation
                ),
            );
        }
    }

    fn retire_document(&mut self, document: DocumentTenure) {
        for state in self.in_flight.values() {
            if state.validity.document == document {
                state.validity.valid.store(false, Ordering::Release);
            }
        }
    }
}

impl Drop for WindowsSpellingProvider {
    fn drop(&mut self) {
        self.invalidate_all();
        // Dropping the senders and receiver detaches rather than joins. If a
        // native RPC is still running, the worker retains only its bounded
        // request/checker state and retires it on its owning thread when able.
        self.control.take();
        self.checks.take();
        drop(self._worker.take());
    }
}

fn run_worker(
    controls: Receiver<WorkerControl>,
    checks: Receiver<WorkerCommand>,
    outputs: SyncSender<WorkerOutput>,
    notification_revision: Arc<AtomicU64>,
    refresh_mailbox: Arc<Mutex<RefreshMailbox>>,
    repaint_context: eframe::egui::Context,
) {
    let mut native = WorkerNativeState::new(notification_revision, repaint_context);
    loop {
        match controls.try_recv() {
            Ok(WorkerControl::Refresh) => {
                let (discovery, recheck) = {
                    let mut mailbox = refresh_mailbox
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    (mailbox.discovery.take(), mailbox.recheck.take())
                };
                let mut discovery_generation = None;
                if let Some(generation) = discovery {
                    discovery_generation = Some(generation);
                    let (languages, unavailable) = native.discover(generation);
                    if outputs
                        .send(WorkerOutput::Refreshed {
                            kind: RefreshKind::Discover,
                            generation,
                            languages,
                            unavailable,
                        })
                        .is_err()
                    {
                        return;
                    }
                    native.repaint_context.request_repaint();
                }
                if let Some(target) = recheck {
                    let superseded_by_new_discovery = refresh_mailbox
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .discovery
                        .is_some_and(|generation| generation > target.generation);
                    if !superseded_by_new_discovery
                        && discovery_generation
                            .map_or(true, |generation| target.generation > generation)
                    {
                        let (languages, unavailable) =
                            native.recheck(target.generation, target.can_restore, target.fallback);
                        if outputs
                            .send(WorkerOutput::Refreshed {
                                kind: RefreshKind::Recheck,
                                generation: target.generation,
                                languages,
                                unavailable,
                            })
                            .is_err()
                        {
                            return;
                        }
                        native.repaint_context.request_repaint();
                    }
                }
                continue;
            }
            Err(TryRecvError::Disconnected) => {
                return;
            }
            Err(TryRecvError::Empty) => {}
        }

        match checks.recv_timeout(WORKER_POLL_INTERVAL) {
            Ok(WorkerCommand::Check {
                request,
                valid,
                notification_revision,
            }) => {
                let id = request.id;
                let result = if valid.load(Ordering::Acquire)
                    && native.notification_revision.load(Ordering::Acquire) == notification_revision
                {
                    let checked = native.check(&request, &valid);
                    Some(
                        if native.notification_revision.load(Ordering::Acquire)
                            == notification_revision
                        {
                            checked
                        } else {
                            LanguageCheckResult::Unknown
                        },
                    )
                } else {
                    None
                };
                if outputs.send(WorkerOutput::Checked { id, result }).is_err() {
                    return;
                }
                native.repaint_context.request_repaint();
            }
            Err(RecvTimeoutError::Timeout) => {
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                return;
            }
        }
    }
}

struct RegisteredChecker {
    checker: ISpellChecker,
    _changed_handler: ISpellCheckerChangedEventHandler,
    event_cookie: u32,
}

const SIGNAL_RETIRED: u64 = 1 << 63;

struct NotificationSignal {
    gate_revision: AtomicU64,
    global_revision: Arc<AtomicU64>,
    repaint_context: eframe::egui::Context,
}

impl NotificationSignal {
    fn new(global_revision: Arc<AtomicU64>, repaint_context: eframe::egui::Context) -> Self {
        Self {
            gate_revision: AtomicU64::new(0),
            global_revision,
            repaint_context,
        }
    }

    fn accept(&self) {
        // fetch_add linearizes against retire's fetch_or: a callback ordered
        // before retirement is accepted, while one ordered after sees the gate.
        let prior = self.gate_revision.fetch_add(1, Ordering::AcqRel);
        if prior & SIGNAL_RETIRED == 0 {
            let _ = self.global_revision.fetch_update(
                Ordering::AcqRel,
                Ordering::Acquire,
                |revision| revision.checked_add(1),
            );
            self.repaint_context.request_repaint();
        }
    }

    fn retire(&self) {
        self.gate_revision
            .fetch_or(SIGNAL_RETIRED, Ordering::AcqRel);
    }
}

impl Drop for RegisteredChecker {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // The checker and its registration are worker-local. Its discovery
        // signal is retired before this removal; callbacks racing removal are
        // fenced by that signal's atomic retirement gate.
        // SAFETY: This checker and event cookie were created on the same worker,
        // and Drop runs there before the handler and checker are released.
        let _ = unsafe { self.checker.remove_SpellCheckerChanged(self.event_cookie) };
    }
}

struct WorkerNativeState {
    runtime: Option<WinRtMta>,
    factory: Option<ISpellCheckerFactory>,
    checkers: HashMap<String, RegisteredChecker>,
    languages: Vec<String>,
    generation: u64,
    notification_revision: Arc<AtomicU64>,
    signal: Option<Arc<NotificationSignal>>,
    repaint_context: eframe::egui::Context,
}

impl WorkerNativeState {
    fn new(notification_revision: Arc<AtomicU64>, repaint_context: eframe::egui::Context) -> Self {
        Self {
            runtime: None,
            factory: None,
            checkers: HashMap::new(),
            languages: Vec::new(),
            generation: 0,
            notification_revision,
            signal: None,
            repaint_context,
        }
    }

    #[allow(unsafe_code)]
    fn discover(&mut self, generation: u64) -> (Vec<String>, Option<ProviderUnavailableReason>) {
        self.generation = generation;
        if let Some(signal) = self.signal.take() {
            // This closes the callback epoch before Remove is invoked. Events
            // accepted earlier are covered by this full discovery generation.
            signal.retire();
        }
        self.checkers.clear();
        self.languages.clear();
        if self.runtime.is_none() {
            match WinRtMta::initialize() {
                Ok(runtime) => self.runtime = Some(runtime),
                Err(_) => {
                    return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
                }
            }
        }
        if self.factory.is_none() {
            match create_spell_checker_factory() {
                Ok(factory) => self.factory = Some(factory),
                Err(_) => {
                    return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
                }
            }
        }
        let preferences = match GlobalizationPreferences::Languages() {
            Ok(preferences) => preferences,
            Err(_) => {
                return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
            }
        };
        let preference_count = match preferences.Size() {
            Ok(count) => count,
            Err(_) => {
                return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
            }
        };
        let count = preference_count.min(MAX_LANGUAGE_PREFERENCES_SCANNED);
        let signal = Arc::new(NotificationSignal::new(
            Arc::clone(&self.notification_revision),
            self.repaint_context.clone(),
        ));
        // Publish candidate callback state before Add; synchronous callbacks
        // during registration are accepted and remain visible to the UI epoch.
        self.signal = Some(Arc::clone(&signal));
        let mut seen = HashSet::new();
        let mut had_provider_failure = false;
        let mut effective_languages = Vec::new();
        for index in 0..count {
            if self.checkers.len() >= MAX_EFFECTIVE_LANGUAGES {
                break;
            }
            let language = match preferences.GetAt(index) {
                Ok(language) => language,
                Err(_) => {
                    had_provider_failure = true;
                    continue;
                }
            };
            if language.len() == 0 || language.len() as usize > MAX_LANGUAGE_ID_BYTES {
                continue;
            }
            let Some(language) = canonical_language_id(&language.to_string_lossy()) else {
                continue;
            };
            if !seen.insert(language.clone()) {
                continue;
            }
            let Some(factory) = &self.factory else {
                had_provider_failure = true;
                break;
            };
            // SAFETY: The factory is worker-owned and this method runs only on
            // the initialized MTA worker; the language string is valid for the call.
            match unsafe { factory.CreateSpellChecker(&HSTRING::from(language.as_str())) } {
                Ok(checker) => {
                    if let Some(registered) = register_checker(checker, Arc::clone(&signal)) {
                        effective_languages.push(language.clone());
                        self.checkers.insert(language, registered);
                    } else {
                        had_provider_failure = true;
                    }
                }
                Err(error) if is_unsupported_language_error(error.code().0 as u32) => {}
                Err(_) => {
                    had_provider_failure = true;
                }
            }
        }
        if had_provider_failure {
            // Retire before Remove runs, so callbacks after this point cannot
            // impersonate a later active discovery set.
            signal.retire();
            self.checkers.clear();
            self.languages.clear();
            self.signal = None;
            return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
        }
        if self.checkers.is_empty() {
            self.languages.clear();
            signal.retire();
            self.signal = None;
            return (
                Vec::new(),
                Some(ProviderUnavailableReason::NoPreferredInstalledLanguage),
            );
        }
        self.languages = effective_languages.clone();
        (effective_languages, None)
    }

    fn recheck(
        &mut self,
        generation: u64,
        can_restore: bool,
        fallback: ProviderUnavailableReason,
    ) -> (Vec<String>, Option<ProviderUnavailableReason>) {
        self.generation = generation;
        if !can_restore || self.checkers.is_empty() {
            return (Vec::new(), Some(fallback));
        }
        (self.languages.clone(), None)
    }

    fn check(&mut self, request: &ProviderRequest, valid: &AtomicBool) -> LanguageCheckResult {
        if !valid.load(Ordering::Acquire) || request.provider_generation != self.generation {
            return LanguageCheckResult::Unknown;
        }
        let Some(checker) = self.checkers.get(request.language.as_str()) else {
            return LanguageCheckResult::Unknown;
        };
        check_token(&checker.checker, &request.token, valid)
    }
}

impl Drop for WorkerNativeState {
    fn drop(&mut self) {
        // Explicitly retire event registrations and checker/factory interfaces
        // before releasing the worker's COM/WinRT apartment reference.
        if let Some(signal) = self.signal.take() {
            signal.retire();
        }
        self.checkers.clear();
        self.factory.take();
        self.runtime.take();
    }
}

struct WinRtMta {
    owner_thread: thread::ThreadId,
}

impl WinRtMta {
    #[allow(unsafe_code)]
    fn initialize() -> Result<Self, u32> {
        // SAFETY: This runs only on the newly created dedicated worker thread.
        // The matching guard drops on that same thread after all COM objects.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|error| error.code().0 as u32)?;
        Ok(Self {
            owner_thread: thread::current().id(),
        })
    }
}

#[allow(unsafe_code)]
impl Drop for WinRtMta {
    fn drop(&mut self) {
        debug_assert_eq!(self.owner_thread, thread::current().id());
        // SAFETY: Constructed only after successful RoInitialize on this worker;
        // all worker-owned COM interfaces are released before this guard.
        unsafe { RoUninitialize() };
    }
}

#[allow(unsafe_code)]
fn create_spell_checker_factory() -> Result<ISpellCheckerFactory, u32> {
    // SAFETY: Called from the worker after successful MTA/WinRT initialization;
    // the in-process factory is created, used, and released on that worker.
    unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }
        .map_err(|error| error.code().0 as u32)
}

#[allow(unsafe_code)]
fn register_checker(
    checker: ISpellChecker,
    signal: Arc<NotificationSignal>,
) -> Option<RegisteredChecker> {
    let handler = native_callback::checker_changed_handler(signal);
    // SAFETY: Registration occurs on the worker that owns the checker. The
    // handler is retained with the registration until it is explicitly removed.
    let event_cookie = match unsafe { checker.add_SpellCheckerChanged(&handler) } {
        Ok(cookie) => cookie,
        Err(_) => {
            return None;
        }
    };
    Some(RegisteredChecker {
        checker,
        _changed_handler: handler,
        event_cookie,
    })
}

#[allow(unsafe_code)]
mod native_callback {
    use super::*;
    use windows::core::{implement, Ref, Result as WinResult};

    #[implement(ISpellCheckerChangedEventHandler)]
    struct CheckerChangedHandler {
        signal: Arc<NotificationSignal>,
    }

    impl windows::Win32::Globalization::ISpellCheckerChangedEventHandler_Impl
        for CheckerChangedHandler_Impl
    {
        fn Invoke(&self, _sender: Ref<ISpellChecker>) -> WinResult<()> {
            self.signal.accept();
            Ok(())
        }
    }

    pub(super) fn checker_changed_handler(
        signal: Arc<NotificationSignal>,
    ) -> ISpellCheckerChangedEventHandler {
        CheckerChangedHandler { signal }.into()
    }
}

#[allow(unsafe_code)]
fn check_token(checker: &ISpellChecker, token: &str, valid: &AtomicBool) -> LanguageCheckResult {
    if token.is_empty() || token.len() > MAX_TOKEN_BYTES || !valid.load(Ordering::Acquire) {
        return LanguageCheckResult::Unknown;
    }
    let utf16_len = token.encode_utf16().count();
    let text = HSTRING::from(token);
    // SAFETY: `checker` is owned by this worker and is called on its MTA thread;
    // `text` remains alive for the complete synchronous COM call.
    let Ok(errors) = (unsafe { checker.Check(&text) }) else {
        return LanguageCheckResult::Unknown;
    };
    let mut ranges = Vec::new();
    let mut copied_bytes = 0usize;
    for _ in 0..MAX_CHECKER_ENUMERATION_STEPS {
        if !valid.load(Ordering::Acquire) {
            return LanguageCheckResult::Unknown;
        }
        let mut error = None;
        // SAFETY: The enumerator is local to this worker call, and `error` is a
        // valid writable out-parameter for the duration of the COM invocation.
        let status = unsafe { errors.Next(&mut error) };
        if status.0 == 1 {
            return if ranges.is_empty() {
                LanguageCheckResult::Accepted
            } else {
                LanguageCheckResult::Rejected(ranges)
            };
        }
        if status.0 != 0 {
            return LanguageCheckResult::Unknown;
        }
        let Some(error) = error else {
            return LanguageCheckResult::Unknown;
        };
        let Some(range) = copy_error_range(&error, utf16_len) else {
            return LanguageCheckResult::Unknown;
        };
        copied_bytes = match copied_bytes.checked_add(std::mem::size_of::<NativeUtf16Range>()) {
            Some(bytes) if bytes <= MAX_COMPLETION_RANGE_BYTES => bytes,
            _ => return LanguageCheckResult::Unknown,
        };
        if ranges.len() >= MAX_RANGES_PER_COMPLETION {
            return LanguageCheckResult::Unknown;
        }
        ranges.push(range);
    }
    // A still-yielding enumerator after the extra bounded step is malformed or
    // unreasonably large; never truncate it into a false accepted/rejected set.
    LanguageCheckResult::Unknown
}

#[allow(unsafe_code)]
fn copy_error_range(error: &ISpellingError, token_utf16_len: usize) -> Option<NativeUtf16Range> {
    // SAFETY: `error` was returned by the worker-owned spelling enumerator and
    // all three synchronous property calls remain on that same MTA worker.
    let start = unsafe { error.StartIndex() }.ok()?;
    let length = unsafe { error.Length() }.ok()?;
    let action = unsafe { error.CorrectiveAction() }.ok()?;
    if !(0..=3).contains(&action.0) || length == 0 {
        return None;
    }
    let end = start.checked_add(length)?;
    if usize::try_from(end).ok()? > token_utf16_len {
        return None;
    }
    Some(NativeUtf16Range { start, length })
}

fn is_unsupported_language_error(code: u32) -> bool {
    // CreateSpellChecker reports unsupported language tags as invalid argument
    // or not-found. Other HRESULTs remain provider failures, not rejections.
    code == 0x8007_0057 || code == 0x8007_0490
}

fn refresh_reason_label(reason: ProviderRefreshReason) -> &'static str {
    match reason {
        ProviderRefreshReason::Startup => "startup",
        ProviderRefreshReason::Enable => "enable",
        ProviderRefreshReason::DocumentActivation => "document-activation",
        ProviderRefreshReason::ApplicationReactivation => "application-reactivation",
        ProviderRefreshReason::SpellingWindowOpened => "spelling-window-opened",
        ProviderRefreshReason::ProviderInvalidated => "native-invalidated",
    }
}

fn refresh_kind_label(kind: RefreshKind) -> &'static str {
    match kind {
        RefreshKind::Discover => "discover",
        RefreshKind::Recheck => "recheck",
    }
}

fn status_live_labels(status: &ProviderStatus) -> (&'static str, &'static str) {
    match &status.capability {
        ProviderCapability::Available => ("available", "none"),
        ProviderCapability::Unavailable(reason) => (
            "unavailable",
            match *reason {
                ProviderUnavailableReason::UnsupportedPlatform => "unsupported-platform",
                ProviderUnavailableReason::NoPreferredInstalledLanguage => "no-preferred-language",
                ProviderUnavailableReason::ProviderFailure => "provider-failure",
                ProviderUnavailableReason::WatchdogExpired => "watchdog-expired",
            },
        ),
    }
}

fn canonical_language_id(language: &str) -> Option<String> {
    if language.is_empty() || language.len() > MAX_LANGUAGE_ID_BYTES {
        return None;
    }
    let mut subtags = language.split('-');
    let primary = subtags.next()?;
    if !(2..=8).contains(&primary.len()) || !primary.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return None;
    }
    let mut canonical = primary.to_ascii_lowercase();
    for subtag in subtags {
        if subtag.is_empty()
            || subtag.len() > 8
            || !subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
        canonical.push('-');
        if subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            let mut characters = subtag.chars();
            if let Some(first) = characters.next() {
                canonical.push(first.to_ascii_uppercase());
                canonical.extend(characters.map(|character| character.to_ascii_lowercase()));
            }
        } else if (subtag.len() == 2 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()))
            || (subtag.len() == 3 && subtag.bytes().all(|byte| byte.is_ascii_digit()))
        {
            canonical.push_str(&subtag.to_ascii_uppercase());
        } else {
            canonical.push_str(&subtag.to_ascii_lowercase());
        }
    }
    Some(canonical)
}

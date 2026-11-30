//! Worker-owned adapter for the Windows native spell-checking COM API.
//!
//! Only owned requests, bounded channel state, and atomics cross the worker
//! boundary. COM interfaces, the WinRT runtime reference, language checkers,
//! enumerators, and event registrations are created, used, and released on the
//! dedicated MTA worker.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use windows::{
    core::HSTRING,
    System::UserProfile::GlobalizationPreferences,
    Win32::{
        Globalization::{
            ISpellChecker, ISpellCheckerChangedEventHandler, ISpellCheckerFactory,
            ISpellingError, SpellCheckerFactory,
        },
        System::{Com::CLSCTX_INPROC_SERVER, WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED}},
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

#[derive(Clone)]
struct RequestValidity {
    valid: Arc<AtomicBool>,
    document: DocumentTenure,
    enable_tenure: u64,
    provider_generation: u64,
    language: LanguageId,
}

struct InFlight {
    validity: RequestValidity,
}

enum WorkerCommand {
    Check {
        request: ProviderRequest,
        valid: Arc<AtomicBool>,
    },
}

enum WorkerControl {
    Refresh,
}

enum WorkerOutput {
    Refreshed {
        generation: u64,
        languages: Vec<String>,
        unavailable: Option<ProviderUnavailableReason>,
    },
    Checked {
        id: RequestId,
        result: Option<LanguageCheckResult>,
    },
}

/// App-side handle. It contains no native interfaces and is safe to drop
/// without joining a worker that may be inside an RPC-backed native call.
pub(crate) struct WindowsSpellingProvider {
    status: ProviderStatus,
    control: Option<SyncSender<WorkerControl>>,
    checks: Option<SyncSender<WorkerCommand>>,
    outputs: Receiver<WorkerOutput>,
    in_flight: HashMap<RequestId, InFlight>,
    checker_changed: Arc<AtomicBool>,
    requested_generation: Arc<std::sync::atomic::AtomicU64>,
    _worker: Option<JoinHandle<()>>,
}

impl WindowsSpellingProvider {
    pub(crate) fn new(repaint_context: eframe::egui::Context) -> Self {
        let (control_sender, control_receiver) = mpsc::sync_channel(CONTROL_QUEUE_CAPACITY);
        let (check_sender, check_receiver) = mpsc::sync_channel(CHECK_QUEUE_CAPACITY);
        let (output_sender, output_receiver) = mpsc::sync_channel(COMPLETION_QUEUE_CAPACITY);
        let checker_changed = Arc::new(AtomicBool::new(false));
        let worker_changed = Arc::clone(&checker_changed);
        let requested_generation = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let worker_generation = Arc::clone(&requested_generation);
        let worker_repaint_context = repaint_context.clone();
        let worker = thread::Builder::new()
            .name("scriptcraft-spelling-windows".to_owned())
            .spawn(move || {
                run_worker(
                    control_receiver,
                    check_receiver,
                    output_sender,
                    worker_changed,
                    worker_generation,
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
            checker_changed,
            requested_generation,
            _worker: worker,
        };
        if provider._worker.is_some() {
            provider.refresh(ProviderRefreshReason::Startup);
        }
        provider
    }

    fn next_generation(&mut self) -> u64 {
        self.status.generation = self.status.generation.saturating_add(1);
        self.status.generation
    }

    fn invalidate_all(&mut self) {
        for state in self.in_flight.values() {
            state.validity.valid.store(false, Ordering::Release);
        }
    }

    fn process_outputs(&mut self) -> Option<ProviderCompletion> {
        loop {
            match self.outputs.try_recv() {
                Ok(WorkerOutput::Refreshed {
                    generation,
                    languages,
                    unavailable,
                }) => {
                    if generation != self.status.generation {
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
                }
                Ok(WorkerOutput::Checked { id, result }) => {
                    let Some(in_flight) = self.in_flight.remove(&id) else {
                        continue;
                    };
                    let validity = in_flight.validity;
                    if !validity.valid.load(Ordering::Acquire)
                        || validity.provider_generation != self.status.generation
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
                        language: validity.language,
                        result,
                    });
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return None,
            }
        }
    }

    fn refresh_for_checker_change(&mut self) {
        if self.checker_changed.swap(false, Ordering::AcqRel) {
            self.refresh(ProviderRefreshReason::ProviderInvalidated);
        }
    }
}

impl SpellingProvider for WindowsSpellingProvider {
    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }

    fn refresh(&mut self, _reason: ProviderRefreshReason) {
        self.invalidate_all();
        let generation = self.next_generation();
        self.status = ProviderStatus::unavailable(
            generation,
            ProviderUnavailableReason::ProviderFailure,
        );
        let Some(control) = &self.control else {
            return;
        };
        self.requested_generation.store(generation, Ordering::Release);
        if control.try_send(WorkerControl::Refresh).is_err() {
            // A single bounded control request may already be queued. Keep the
            // provider unavailable; a later explicit lifecycle refresh retries.
            return;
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
        let command = WorkerCommand::Check {
            request: request.clone(),
            valid: Arc::clone(&valid),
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
                            language: request.language.clone(),
                        },
                    },
                );
                Ok(())
            }
            Err(TrySendError::Full(_)) => Err((ProviderSubmitError::Busy, request)),
            Err(TrySendError::Disconnected(_)) => {
                let generation = self.next_generation();
                self.invalidate_all();
                self.status = ProviderStatus::unavailable(
                    generation,
                    ProviderUnavailableReason::ProviderFailure,
                );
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
            generation,
            ProviderUnavailableReason::WatchdogExpired,
        );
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
    checker_changed: Arc<AtomicBool>,
    requested_generation: Arc<std::sync::atomic::AtomicU64>,
    repaint_context: eframe::egui::Context,
) {
    let mut native = WorkerNativeState::new(checker_changed, repaint_context);
    loop {
        match controls.try_recv() {
            Ok(WorkerControl::Refresh) => {
                let generation = requested_generation.load(Ordering::Acquire);
                let (languages, unavailable) = native.refresh(generation);
                if outputs
                    .send(WorkerOutput::Refreshed {
                        generation,
                        languages,
                        unavailable,
                    })
                    .is_err()
                {
                    return;
                }
                continue;
            }
            Err(TryRecvError::Disconnected) => return,
            Err(TryRecvError::Empty) => {}
        }

        match checks.recv_timeout(WORKER_POLL_INTERVAL) {
            Ok(WorkerCommand::Check { request, valid }) => {
                let id = request.id;
                let result = if valid.load(Ordering::Acquire) {
                    Some(native.check(&request, &valid))
                } else {
                    None
                };
                if outputs.send(WorkerOutput::Checked { id, result }).is_err() {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

struct RegisteredChecker {
    checker: ISpellChecker,
    _changed_handler: ISpellCheckerChangedEventHandler,
    event_cookie: u32,
}

impl Drop for RegisteredChecker {
    fn drop(&mut self) {
        // The checker and its registration are worker-local. The handler only
        // writes an atomic invalidation bit, so an in-progress callback remains
        // safe while Remove is performed before releasing the handler/checker.
        let _ = self.checker.remove_SpellCheckerChanged(self.event_cookie);
    }
}

struct WorkerNativeState {
    runtime: Option<WinRtMta>,
    factory: Option<ISpellCheckerFactory>,
    checkers: HashMap<String, RegisteredChecker>,
    generation: u64,
    changed: Arc<AtomicBool>,
    repaint_context: eframe::egui::Context,
}

impl WorkerNativeState {
    fn new(changed: Arc<AtomicBool>, repaint_context: eframe::egui::Context) -> Self {
        Self {
            runtime: None,
            factory: None,
            checkers: HashMap::new(),
            generation: 0,
            changed,
            repaint_context,
        }
    }

    fn refresh(
        &mut self,
        generation: u64,
    ) -> (Vec<String>, Option<ProviderUnavailableReason>) {
        self.generation = generation;
        // Clear the signal before replacing registrations. Changes racing the
        // refresh set it again and cause a subsequent explicit refresh.
        self.changed.store(false, Ordering::Release);
        self.checkers.clear();
        if self.runtime.is_none() {
            match WinRtMta::initialize() {
                Ok(runtime) => self.runtime = Some(runtime),
                Err(()) => return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure)),
            }
        }
        if self.factory.is_none() {
            match create_spell_checker_factory() {
                Ok(factory) => self.factory = Some(factory),
                Err(()) => return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure)),
            }
        }
        let preferences = match GlobalizationPreferences::Languages() {
            Ok(preferences) => preferences,
            Err(_) => return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure)),
        };
        let Ok(preference_count) = preferences.Size() else {
            return (Vec::new(), Some(ProviderUnavailableReason::ProviderFailure));
        };
        let count = preference_count.min(MAX_LANGUAGE_PREFERENCES_SCANNED);
        let mut seen = HashSet::new();
        let mut had_provider_failure = false;
        let mut effective_languages = Vec::new();
        for index in 0..count {
            if self.checkers.len() >= MAX_EFFECTIVE_LANGUAGES {
                break;
            }
            let Ok(language) = preferences.GetAt(index) else {
                had_provider_failure = true;
                continue;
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
            match factory.CreateSpellChecker(&HSTRING::from(language.as_str())) {
                Ok(checker) => {
                    if let Some(registered) = register_checker(
                        checker,
                        Arc::clone(&self.changed),
                        self.repaint_context.clone(),
                    ) {
                        effective_languages.push(language.clone());
                        self.checkers.insert(language, registered);
                    } else {
                        had_provider_failure = true;
                    }
                }
                Err(error) if is_unsupported_language_error(error.code().0 as u32) => {}
                Err(_) => had_provider_failure = true,
            }
        }
        if had_provider_failure {
            self.checkers.clear();
            return (
                Vec::new(),
                Some(ProviderUnavailableReason::ProviderFailure),
            );
        }
        if self.checkers.is_empty() {
            return (
                Vec::new(),
                Some(ProviderUnavailableReason::NoPreferredInstalledLanguage),
            );
        }
        (effective_languages, None)
    }

    fn check(&mut self, request: &ProviderRequest, valid: &AtomicBool) -> LanguageCheckResult {
        if !valid.load(Ordering::Acquire)
            || request.provider_generation != self.generation
            || self.changed.load(Ordering::Acquire)
        {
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
    fn initialize() -> Result<Self, ()> {
        // SAFETY: This runs only on the newly created dedicated worker thread.
        // The matching guard drops on that same thread after all COM objects.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| ())?;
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
fn create_spell_checker_factory() -> Result<ISpellCheckerFactory, ()> {
    // SAFETY: Called from the worker after successful MTA/WinRT initialization;
    // the in-process factory is created, used, and released on that worker.
    unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }.map_err(|_| ())
}

fn register_checker(
    checker: ISpellChecker,
    changed: Arc<AtomicBool>,
    repaint_context: eframe::egui::Context,
) -> Option<RegisteredChecker> {
    let handler = native_callback::checker_changed_handler(changed, repaint_context);
    let event_cookie = checker.add_SpellCheckerChanged(&handler).ok()?;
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
        changed: Arc<AtomicBool>,
        repaint_context: eframe::egui::Context,
    }

    impl windows::Win32::Globalization::ISpellCheckerChangedEventHandler_Impl
        for CheckerChangedHandler_Impl
    {
        fn Invoke(&self, _sender: Ref<ISpellChecker>) -> WinResult<()> {
            if !self.changed.swap(true, Ordering::AcqRel) {
                self.repaint_context.request_repaint();
            }
            Ok(())
        }
    }

    pub(super) fn checker_changed_handler(
        changed: Arc<AtomicBool>,
        repaint_context: eframe::egui::Context,
    ) -> ISpellCheckerChangedEventHandler {
        CheckerChangedHandler {
            changed,
            repaint_context,
        }
        .into()
    }
}

fn check_token(
    checker: &ISpellChecker,
    token: &str,
    valid: &AtomicBool,
) -> LanguageCheckResult {
    if token.is_empty() || token.len() > MAX_TOKEN_BYTES || !valid.load(Ordering::Acquire) {
        return LanguageCheckResult::Unknown;
    }
    let utf16_len = token.encode_utf16().count();
    let text = HSTRING::from(token);
    let Ok(errors) = checker.Check(&text) else {
        return LanguageCheckResult::Unknown;
    };
    let mut ranges = Vec::new();
    let mut copied_bytes = 0usize;
    for _ in 0..MAX_CHECKER_ENUMERATION_STEPS {
        if !valid.load(Ordering::Acquire) {
            return LanguageCheckResult::Unknown;
        }
        let error = match errors.Next() {
            Ok(Some(error)) => error,
            Ok(None) => {
                return if ranges.is_empty() {
                    LanguageCheckResult::Accepted
                } else {
                    LanguageCheckResult::Rejected(ranges)
                };
            }
            Err(_) => return LanguageCheckResult::Unknown,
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

fn copy_error_range(error: &ISpellingError, token_utf16_len: usize) -> Option<NativeUtf16Range> {
    let start = error.Get_StartIndex().ok()?;
    let length = error.Get_Length().ok()?;
    let action = error.Get_CorrectiveAction().ok()?;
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

fn canonical_language_id(language: &str) -> Option<String> {
    if language.is_empty() || language.len() > MAX_LANGUAGE_ID_BYTES {
        return None;
    }
    let mut subtags = language.split('-');
    let primary = subtags.next()?;
    if !(2..=8).contains(&primary.len()) || !primary.bytes().all(|byte| byte.is_ascii_alphabetic()) {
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

//! App-thread adapter for Apple's shared Cocoa spelling service.
//!
//! The checker and document tags stay on the application thread. Apple's
//! completion block may run anywhere, so it copies only bounded integer ranges
//! and request tags into a fixed-capacity channel, then requests repaint via a
//! cloned egui context; it never captures mutable app or Session state.

use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject, MainThreadMarker};
use objc2_app_kit::{NSSpellChecker, NSTextCheckingOptionKey, NSTextCheckingOrthographyKey};
use objc2_foundation::{
    NSArray, NSDictionary, NSOrthography, NSRange, NSString, NSTextCheckingResult,
    NSTextCheckingType,
};
use std::{
    collections::{HashMap, HashSet},
    marker::PhantomData,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender, TryRecvError},
        Arc,
    },
};

use crate::app::spelling::{
    DocumentTenure, LanguageCheckResult, LanguageId, NativeUtf16Range, ProviderCapability,
    ProviderCompletion, ProviderRefreshReason, ProviderRequest, ProviderStatus,
    ProviderSubmitError, ProviderUnavailableReason, RequestId, SpellingProvider,
    MAX_COMPLETION_RANGE_BYTES, MAX_EFFECTIVE_LANGUAGES, MAX_LANGUAGE_ID_BYTES,
    MAX_NATIVE_REQUESTS_IN_FLIGHT, MAX_RANGES_PER_COMPLETION, MAX_TOKEN_BYTES,
};

const COMPLETION_QUEUE_CAPACITY: usize = 8;
const MAX_AVAILABLE_LANGUAGE_IDS: usize = 4_096;

struct NativeRequestState {
    // Keep the exact input and immutable orthography options alive through
    // completion/retirement. The framework also owns its asynchronous request.
    _text: Retained<NSString>,
    _options: Retained<NSDictionary<NSTextCheckingOptionKey, AnyObject>>,
    document: DocumentTenure,
    enable_tenure: u64,
    provider_generation: u64,
    valid: Arc<AtomicBool>,
}

/// Cocoa's checker is shared and app-thread-affine. `Rc` in the marker prevents
/// this adapter from being sent to a worker even if a binding later changes its
/// auto-trait implementations.
pub(crate) struct MacOsSpellingProvider {
    checker: Retained<NSSpellChecker>,
    repaint_context: eframe::egui::Context,
    status: ProviderStatus,
    document_tags: HashMap<DocumentTenure, isize>,
    requests: HashMap<RequestId, NativeRequestState>,
    completion_sender: SyncSender<ProviderCompletion>,
    completion_receiver: Receiver<ProviderCompletion>,
    _app_thread_only: PhantomData<Rc<()>>,
}

impl MacOsSpellingProvider {
    pub(crate) fn new(
        _main_thread: MainThreadMarker,
        repaint_context: eframe::egui::Context,
    ) -> Self {
        let checker = NSSpellChecker::sharedSpellChecker();
        let (completion_sender, completion_receiver) =
            mpsc::sync_channel(COMPLETION_QUEUE_CAPACITY);
        Self {
            checker,
            repaint_context,
            status: ProviderStatus::unavailable(
                0,
                ProviderUnavailableReason::NoPreferredInstalledLanguage,
            ),
            document_tags: HashMap::new(),
            requests: HashMap::new(),
            completion_sender,
            completion_receiver,
            _app_thread_only: PhantomData,
        }
    }

    fn next_generation(&mut self) -> u64 {
        self.status.generation = self.status.generation.saturating_add(1);
        self.status.generation
    }

    fn discover_languages(&self) -> Vec<LanguageId> {
        let preferred = self.checker.userPreferredLanguages();
        let available = self.checker.availableLanguages();
        let available_count = available.count().min(MAX_AVAILABLE_LANGUAGE_IDS);
        let mut supported = HashSet::with_capacity(available_count);
        for index in 0..available_count {
            if let Some(language) =
                canonical_language_id(&available.objectAtIndex(index).to_string())
            {
                supported.insert(language);
            }
        }

        let mut effective = Vec::new();
        let mut seen = HashSet::new();
        for index in 0..preferred.count().min(MAX_AVAILABLE_LANGUAGE_IDS) {
            if effective.len() >= MAX_EFFECTIVE_LANGUAGES {
                break;
            }
            let Some(language) = canonical_language_id(&preferred.objectAtIndex(index).to_string())
            else {
                continue;
            };
            if supported.contains(&language) && seen.insert(language.clone()) {
                if let Some(id) = LanguageId::new(language) {
                    effective.push(id);
                }
            }
        }
        effective
    }

    fn ensure_document_tag(&mut self, document: DocumentTenure) -> isize {
        if let Some(tag) = self.document_tags.get(&document) {
            return *tag;
        }
        let tag = NSSpellChecker::uniqueSpellDocumentTag();
        self.document_tags.insert(document, tag);
        tag
    }
}

impl SpellingProvider for MacOsSpellingProvider {
    fn status(&self) -> ProviderStatus {
        self.status.clone()
    }

    fn refresh(&mut self, _reason: ProviderRefreshReason) {
        let generation = self.next_generation();
        let languages = self.discover_languages();
        self.status = if languages.is_empty() {
            ProviderStatus::unavailable(
                generation,
                ProviderUnavailableReason::NoPreferredInstalledLanguage,
            )
        } else {
            ProviderStatus {
                generation,
                capability: ProviderCapability::Available,
                effective_languages: languages,
            }
        };
    }

    #[allow(unsafe_code)]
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
            || request.token.encode_utf16().count() > isize::MAX as usize
            || self.requests.len() >= MAX_NATIVE_REQUESTS_IN_FLIGHT
            || self.requests.contains_key(&request.id)
        {
            return Err((ProviderSubmitError::Busy, request));
        }

        let language = NSString::from_str(request.language.as_str());
        let orthography = NSOrthography::defaultOrthographyForLanguage(&language);
        let orthography_value: &AnyObject = &*orthography;
        // SAFETY: This immutable framework key names an NSOrthography option;
        // the dictionary retains the value for the request lifetime.
        let key = unsafe { NSTextCheckingOrthographyKey };
        let options = NSDictionary::<NSTextCheckingOptionKey, AnyObject>::from_slices(
            &[key],
            &[orthography_value],
        );
        let text = NSString::from_str(&request.token);
        let tag = self.ensure_document_tag(request.document);
        let callback_sender = self.completion_sender.clone();
        let repaint_context = self.repaint_context.clone();
        let request_valid = Arc::new(AtomicBool::new(true));
        let callback_valid = request_valid.clone();
        let completion_tags = ProviderCompletion {
            id: request.id,
            document: request.document,
            enable_tenure: request.enable_tenure,
            provider_generation: request.provider_generation,
            notification_revision: 0,
            language: request.language.clone(),
            result: LanguageCheckResult::Unknown,
        };
        let callback = RcBlock::new(
            move |_sequence: isize,
                  results: std::ptr::NonNull<NSArray<NSTextCheckingResult>>,
                  _returned_orthography: std::ptr::NonNull<NSOrthography>,
                  _word_count: isize| {
                if !callback_valid.load(Ordering::Acquire) {
                    return;
                }
                let mut completion = completion_tags.clone();
                // SAFETY: AppKit supplies a valid retained results array for
                // the duration of this callback. Only primitive ranges escape.
                let native_results = unsafe { results.as_ref() };
                completion.result = copy_spelling_ranges(native_results);
                if callback_valid.load(Ordering::Acquire) {
                    if callback_sender.try_send(completion).is_ok() {
                        repaint_context.request_repaint();
                    }
                }
            },
        );

        self.requests.insert(
            request.id,
            NativeRequestState {
                _text: text.clone(),
                _options: options.clone(),
                document: request.document,
                enable_tenure: request.enable_tenure,
                provider_generation: request.provider_generation,
                valid: request_valid,
            },
        );

        let utf16_length = text.len();
        // SAFETY: The request uses a valid NSString-local range, spelling-only
        // checking type, immutable options containing a valid orthography, and
        // an owning live document tag. The callback captures no native or app
        // state and performs only bounded copy/try_send work.
        unsafe {
            self.checker
                .requestCheckingOfString_range_types_options_inSpellDocumentWithTag_completionHandler(
                    &text,
                    NSRange {
                        location: 0,
                        length: utf16_length,
                    },
                    NSTextCheckingType::Spelling.bits(),
                    Some(&options),
                    tag,
                    Some(&*callback),
                );
        }
        Ok(())
    }

    fn poll_completion(&mut self) -> Option<ProviderCompletion> {
        loop {
            match self.completion_receiver.try_recv() {
                Ok(completion) => {
                    let state = self.requests.remove(&completion.id);
                    if state
                        .as_ref()
                        .is_some_and(|state| state.valid.load(Ordering::Acquire))
                    {
                        return Some(completion);
                    }
                }
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return None,
            }
        }
    }

    fn invalidate(
        &mut self,
        document: DocumentTenure,
        enable_tenure: u64,
        provider_generation: u64,
    ) {
        for state in self.requests.values() {
            if state.document == document
                && state.enable_tenure == enable_tenure
                && state.provider_generation == provider_generation
            {
                state.valid.store(false, Ordering::Release);
            }
        }
        // Cocoa exposes no reliable cancellation; the callback is retired
        // logically and its bounded native ownership remains until completion.
    }

    fn cancel_request(
        &mut self,
        request: RequestId,
        document: DocumentTenure,
        provider_generation: u64,
    ) {
        let Some(state) = self.requests.get(&request) else {
            return;
        };
        if state.document != document || state.provider_generation != provider_generation {
            return;
        }
        state.valid.store(false, Ordering::Release);
        let generation = self.next_generation();
        self.status =
            ProviderStatus::unavailable(generation, ProviderUnavailableReason::WatchdogExpired);
    }

    fn retire_document(&mut self, document: DocumentTenure) {
        for state in self.requests.values() {
            if state.document == document {
                state.valid.store(false, Ordering::Release);
            }
        }
        if let Some(tag) = self.document_tags.remove(&document) {
            self.checker.closeSpellDocumentWithTag(tag);
        }
        // Outstanding callback state remains bounded and retained until its
        // completion or provider drop. Late results retain their old tenure.
    }
}

impl Drop for MacOsSpellingProvider {
    fn drop(&mut self) {
        for state in self.requests.values() {
            state.valid.store(false, Ordering::Release);
        }
        for (_, tag) in self.document_tags.drain() {
            self.checker.closeSpellDocumentWithTag(tag);
        }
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
            let mut chars = subtag.chars();
            if let Some(first) = chars.next() {
                canonical.push(first.to_ascii_uppercase());
                canonical.extend(chars.map(|character| character.to_ascii_lowercase()));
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

fn copy_spelling_ranges(results: &NSArray<NSTextCheckingResult>) -> LanguageCheckResult {
    let count = results.count();
    if count > MAX_RANGES_PER_COMPLETION {
        return LanguageCheckResult::Unknown;
    }
    if count == 0 {
        return LanguageCheckResult::Accepted;
    }

    let mut ranges = Vec::with_capacity(count);
    let mut copied_bytes = 0usize;
    for index in 0..count {
        let result = results.objectAtIndex(index);
        if result.resultType() != NSTextCheckingType::Spelling {
            return LanguageCheckResult::Unknown;
        }
        let range = result.range();
        let Some(end) = range.location.checked_add(range.length) else {
            return LanguageCheckResult::Unknown;
        };
        if range.length == 0
            || end > isize::MAX as usize
            || range.location > u32::MAX as usize
            || range.length > u32::MAX as usize
        {
            return LanguageCheckResult::Unknown;
        }
        copied_bytes = copied_bytes.saturating_add(std::mem::size_of::<NativeUtf16Range>());
        if copied_bytes > MAX_COMPLETION_RANGE_BYTES {
            return LanguageCheckResult::Unknown;
        }
        ranges.push(NativeUtf16Range {
            start: range.location as u32,
            length: range.length as u32,
        });
    }
    LanguageCheckResult::Rejected(ranges)
}

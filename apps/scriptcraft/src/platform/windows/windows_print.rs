//! Native Windows print-session adapter for the shared FilePrint command.
//!
//! The FilePrint source follows Microsoft's Win2D `CanvasPrintDocument` pattern:
//! one immutable Print-layout package is selected for preview and final pages,
//! preview is drawn to the supplied DXGI target, and final pages use Direct2D
//! print control. Both paths share measured-baseline DirectWrite placement:
//! per-scalar no-wrap layouts are translated to the captured canonical baseline,
//! canonical x boundaries are retained, and line-box y is never a text clip.

#[path = "windows_print_document.rs"]
mod document;

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use scriptcraft_model::formatting::FixedPoint;
use windows::core as windows_core;
use windows::core::{
    implement, Error as WindowsError, IUnknownImpl, Interface, Ref, Result as WinResult, HRESULT,
    HSTRING,
};
use windows::Foundation::TypedEventHandler;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Printing::OptionDetails::{
    PrintTaskOptionChangedEventArgs, PrintTaskOptionDetails,
};
use windows::Graphics::Printing::{
    IPrintDocumentSource, IPrintDocumentSource_Impl, IPrintTaskOptionsCore, PrintManager,
    PrintPageDescription, PrintTask, PrintTaskCompletedEventArgs, PrintTaskCompletion,
    PrintTaskOptions, PrintTaskRequestedEventArgs, PrintTaskSourceRequestedHandler,
    StandardPrintTaskOptions,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateDevice, ID2D1Device, ID2D1DeviceContext, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_NONE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_LINE_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::Graphics::Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget};
use windows::Win32::Storage::Xps::Printing::IPrintDocumentPackageTarget;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::WinRT::Printing::{
    IPrintDocumentPageSource, IPrintDocumentPageSource_Impl, IPrintManagerInterop,
    IPrintPreviewPageCollection, IPrintPreviewPageCollection_Impl,
};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

const MAX_FINAL_RUNS_PER_CALLBACK: usize = 65_536;
const MAX_FINAL_TEXT_BYTES_PER_CALLBACK: usize = 8 * 1024 * 1024;
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_PREVIEW_EDGE_DIP: f32 = 16_384.0;
const MAX_PREVIEW_PIXELS: usize = 16 * 1024 * 1024;
const TITLE_PAGE_OPTION_ID: &str = "com.scriptcraft.dev.print.title-page.v1";
const TITLE_PAGE_INCLUDE_VALUE: &str = "include";
const TITLE_PAGE_OMIT_VALUE: &str = "omit";
const MAX_RUNS_PER_CALLBACK_PAGE: usize = 8_192;
const MAX_TEXT_BYTES_PER_CALLBACK_PAGE: usize = 1 * 1024 * 1024;
const MAX_FINAL_PAGES_PER_CALLBACK: usize = 512;
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);

fn next_request_id() -> Option<u64> {
    let mut current = NEXT_REQUEST_ID.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1)?;
        match NEXT_REQUEST_ID.compare_exchange_weak(
            current,
            next,
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return Some(current),
            Err(observed) => current = observed,
        }
    }
}

#[derive(Clone)]
pub(crate) struct PreparedPackages {
    request_id: u64,
    request_revision: u64,
    job_title: String,
    include: Arc<document::WindowsPrintPackage>,
    omit: Arc<document::WindowsPrintPackage>,
}

impl PreparedPackages {
    fn package(&self, include_title_page: bool) -> &Arc<document::WindowsPrintPackage> {
        if include_title_page {
            &self.include
        } else {
            &self.omit
        }
    }

    fn cache_key(&self, include_title_page: bool) -> PackageCacheKey {
        PackageCacheKey {
            request_id: self.request_id,
            include_title_page,
        }
    }

    pub(crate) fn typography_report_summary(&self) -> Option<String> {
        let include = self.include.typography_report().summary();
        let omit = self.omit.typography_report().summary();
        match (include, omit) {
            (None, None) => None,
            (Some(include), Some(omit)) => Some(format!(
                "Prepared title-page variants — included: {include}; omitted: {omit}"
            )),
            (Some(include), None) => Some(format!(
                "Prepared title-page variant included: {include}; omitted variant has no typography fallbacks"
            )),
            (None, Some(omit)) => Some(format!(
                "Prepared title-page variant included has no typography fallbacks; omitted: {omit}"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PackageCacheKey {
    request_id: u64,
    include_title_page: bool,
}

fn title_page_choice(value: &str) -> Option<bool> {
    match value {
        TITLE_PAGE_INCLUDE_VALUE => Some(true),
        TITLE_PAGE_OMIT_VALUE => Some(false),
        _ => None,
    }
}

fn changed_selection(current: (bool, u64), include: bool) -> Option<(bool, u64)> {
    if current.0 == include {
        Some(current)
    } else {
        Some((include, current.1.checked_add(1)?))
    }
}

fn page_cache_is_current(paginated_generation: u64, selected_generation: u64) -> bool {
    paginated_generation == selected_generation
}

/// Builds both immutable title-page variants off the UI/COM callback threads.
/// Each result is scoped to one captured request; later jobs always recapture.
pub(crate) struct PrintPreparation {
    result: Receiver<Result<PreparedPackages, StartFailure>>,
    cancelled: Arc<AtomicBool>,
}

impl PrintPreparation {
    /// Build Include/Omit title variants from one accepted request snapshot.
    /// Each worker package performs one fresh canonical Print composition and
    /// reports bounded preparation categories without exposing document values.
    pub(crate) fn start(
        project: scriptcraft_model::Project,
        inputs: scriptcraft_model::LayoutInputs,
        layout_environment: scriptcraft_layout::LayoutEnvironment,
        request_revision: u64,
        job_title: String,
    ) -> Result<Self, StartFailure> {
        if inputs.page_only() != layout_environment.page {
            return Err(StartFailure::InvalidTypographyEnvironment);
        }
        let request_id = next_request_id().ok_or(StartFailure::PreparationFailed)?;
        let (sender, result) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        std::thread::Builder::new()
            .name("scriptcraft-print-package".to_owned())
            .spawn(move || {
                let include = document::build_package(&project, &inputs, &layout_environment, true)
                    .map_err(start_failure_from_package);
                let prepared = match include {
                    Ok(include) if !worker_cancelled.load(Ordering::Acquire) => {
                        document::build_package(&project, &inputs, &layout_environment, false)
                            .map(|omit| PreparedPackages {
                                request_id,
                                request_revision,
                                job_title,
                                include: Arc::new(include),
                                omit: Arc::new(omit),
                            })
                            .map_err(start_failure_from_package)
                    }
                    Ok(_) => return,
                    Err(error) => Err(error),
                };
                let _ = sender.send(prepared);
            })
            .map_err(|_| StartFailure::PreparationFailed)?;
        Ok(Self { result, cancelled })
    }

    pub(crate) fn take_result(&self) -> Option<Result<PreparedPackages, StartFailure>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(StartFailure::PreparationFailed)),
        }
    }
}

impl Drop for PrintPreparation {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PrintResult {
    Submitted,
    Completed,
    Cancelled,
    Failed,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartFailure {
    UnsupportedWindow,
    ApartmentUnavailable,
    ManagerUnavailable,
    RegistrationFailed,
    UiUnavailable,
    LayoutFailure,
    InvalidTypographyEnvironment,
    InvalidCanonicalGeometry,
    ResourceFailure,
    PreparationFailed,
}

fn start_failure_from_package(error: document::PackageBuildError) -> StartFailure {
    match error {
        document::PackageBuildError::Layout | document::PackageBuildError::EmptyLayout => {
            StartFailure::LayoutFailure
        }
        document::PackageBuildError::InvalidTypographyEnvironment => {
            StartFailure::InvalidTypographyEnvironment
        }
        document::PackageBuildError::InvalidLayoutGeometry => {
            StartFailure::InvalidCanonicalGeometry
        }
        document::PackageBuildError::ResourceLimit | document::PackageBuildError::Allocation => {
            StartFailure::ResourceFailure
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionEvent {
    Submitted,
    TaskCompleted(PrintResult),
    UiCompleted(bool),
    Failed,
}

/// Owns the one event registration, async print UI, result channel, and WinRT
/// apartment reference. The owner window and this value are used only on the
/// eframe UI thread. Async callbacks only send bounded, copyable state events.
pub(crate) struct PrintSession {
    manager: PrintManager,
    requested_token: Option<i64>,
    events: Receiver<SessionEvent>,
    apartment: Option<WinRtApartment>,
    owner_thread: ThreadId,
    completion_started_at: Option<Instant>,
    ui_shown: Option<bool>,
    task_result: Option<PrintResult>,
    submitted: bool,
    submitted_reported: bool,
    terminal_error: bool,
    terminal_reported: bool,
}

impl PrintSession {
    /// Start the modern system print UI for eframe's borrowed owner HWND. This
    /// never waits synchronously: all UI/task completion arrives through events.
    #[allow(unsafe_code)]
    pub(crate) fn start(
        frame: &eframe::Frame,
        packages: PreparedPackages,
    ) -> Result<Self, StartFailure> {
        let handle = frame
            .window_handle()
            .map_err(|_| StartFailure::UnsupportedWindow)?;
        let RawWindowHandle::Win32(owner) = handle.as_raw() else {
            return Err(StartFailure::UnsupportedWindow);
        };
        let hwnd = HWND(owner.hwnd.get() as *mut _);

        let apartment = WinRtApartment::initialize()?;
        // SAFETY: PrintManagerInterop is obtained from the Windows Runtime
        // activation factory on the current UI thread. `hwnd` is copied from
        // eframe's live borrowed Win32 handle and is used before leaving this
        // callback; the session is polled and dropped on that same UI thread.
        let interop: IPrintManagerInterop = unsafe {
            windows::Win32::System::WinRT::RoGetActivationFactory(&HSTRING::from(
                "Windows.Graphics.Printing.PrintManager",
            ))
        }
        .map_err(|_| StartFailure::ManagerUnavailable)?;
        // SAFETY: The HWND is the actual active eframe viewport owner, not an
        // unrelated foreground window. WinRT calls remain on its UI thread.
        let manager: PrintManager =
            unsafe { interop.GetForWindow(hwnd) }.map_err(|_| StartFailure::ManagerUnavailable)?;

        let (sender, events) = mpsc::channel();
        let task_sender = sender.clone();
        let task_packages = packages.clone();
        let requested =
            TypedEventHandler::<PrintManager, PrintTaskRequestedEventArgs>::new(move |_, args| {
                let Some(args) = args.as_ref() else {
                    let _ = task_sender.send(SessionEvent::Failed);
                    return Ok(());
                };
                match create_screenplay_print_task(args, task_sender.clone(), task_packages.clone())
                {
                    Ok(()) => Ok(()),
                    Err(_) => {
                        let _ = task_sender.send(SessionEvent::Failed);
                        Err(callback_error())
                    }
                }
            });
        let requested_token = manager
            .PrintTaskRequested(&requested)
            .map_err(|_| StartFailure::RegistrationFailed)?;

        // SAFETY: The owner HWND remains owned by eframe while this session is
        // active. ShowPrintUIForWindowAsync is observed by a callback; the app
        // event loop is not blocked and no synchronous modal wait is used.
        let operation =
            match unsafe { interop.ShowPrintUIForWindowAsync::<IAsyncOperation<bool>>(hwnd) } {
                Ok(operation) => operation,
                Err(_) => {
                    let _ = manager.RemovePrintTaskRequested(requested_token);
                    return Err(StartFailure::UiUnavailable);
                }
            };
        let completion_sender = sender.clone();
        let completed = AsyncOperationCompletedHandler::<bool>::new(move |operation, _status| {
            let shown = operation
                .as_ref()
                .ok_or_else(callback_error)
                .and_then(|operation| operation.GetResults())
                .unwrap_or(false);
            let _ = completion_sender.send(SessionEvent::UiCompleted(shown));
            Ok(())
        });
        if operation.SetCompleted(&completed).is_err() {
            let _ = manager.RemovePrintTaskRequested(requested_token);
            return Err(StartFailure::UiUnavailable);
        }

        Ok(Self {
            manager,
            requested_token: Some(requested_token),
            events,
            apartment: Some(apartment),
            owner_thread: std::thread::current().id(),
            completion_started_at: None,
            ui_shown: None,
            task_result: None,
            submitted: false,
            submitted_reported: false,
            terminal_error: false,
            terminal_reported: false,
        })
    }

    pub(crate) fn take_submitted(&mut self) -> bool {
        if self.submitted && !self.submitted_reported {
            self.submitted_reported = true;
            true
        } else {
            false
        }
    }

    /// Drain only queued events, never block. Returns exactly one terminal
    /// result; a stalled callback/UI session is bounded by CALLBACK_TIMEOUT.
    pub(crate) fn poll(&mut self) -> Option<PrintResult> {
        debug_assert_eq!(self.owner_thread, std::thread::current().id());
        if self.terminal_reported {
            return None;
        }
        loop {
            match self.events.try_recv() {
                Ok(SessionEvent::Submitted) => {
                    self.submitted = true;
                    self.completion_started_at.get_or_insert_with(Instant::now);
                }
                Ok(SessionEvent::TaskCompleted(result)) => {
                    self.task_result = Some(result);
                    self.completion_started_at.get_or_insert_with(Instant::now);
                }
                Ok(SessionEvent::UiCompleted(shown)) => {
                    self.ui_shown = Some(shown);
                    self.completion_started_at.get_or_insert_with(Instant::now);
                }
                Ok(SessionEvent::Failed) => self.terminal_error = true,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.terminal_error = true;
                    break;
                }
            }
        }

        if self
            .completion_started_at
            .is_some_and(callback_deadline_expired)
            && (self.task_result.is_none() || self.ui_shown.is_none())
        {
            self.terminal_error = true;
        }
        if self.terminal_error {
            self.unregister();
            return take_terminal_result(&mut self.terminal_reported, Some(PrintResult::Failed));
        }
        let result = terminal_result(self.ui_shown, self.task_result);
        if let Some(result) = result {
            self.unregister();
            return take_terminal_result(&mut self.terminal_reported, Some(result));
        }
        None
    }

    fn unregister(&mut self) {
        if let Some(token) = take_registration_token(&mut self.requested_token) {
            let _ = self.manager.RemovePrintTaskRequested(token);
        }
    }
}

impl Drop for PrintSession {
    fn drop(&mut self) {
        debug_assert_eq!(self.owner_thread, std::thread::current().id());
        self.unregister();
    }
}

/// RoInitialize returns success for both S_OK and S_FALSE; each successful
/// increment is paired exactly once with RoUninitialize on the same UI thread.
struct WinRtApartment {
    owner_thread: ThreadId,
}

impl WinRtApartment {
    #[allow(unsafe_code)]
    fn initialize() -> Result<Self, StartFailure> {
        // SAFETY: Called on the eframe UI thread. We accept only a successful
        // single-threaded WinRT initialization; changed-mode and other failures
        // are mapped to a bounded unsupported result and never reconfigured.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }
            .map_err(|_| StartFailure::ApartmentUnavailable)?;
        Ok(Self {
            owner_thread: std::thread::current().id(),
        })
    }
}

#[allow(unsafe_code)]
impl Drop for WinRtApartment {
    fn drop(&mut self) {
        debug_assert_eq!(self.owner_thread, std::thread::current().id());
        // SAFETY: This guard is constructed only after a successful RoInitialize
        // on this thread and is dropped exactly once after session unregistration.
        unsafe { RoUninitialize() };
    }
}

fn create_screenplay_print_task(
    args: &PrintTaskRequestedEventArgs,
    sender: Sender<SessionEvent>,
    packages: PreparedPackages,
) -> WinResult<()> {
    let request = args.Request()?;
    let job_title = packages.job_title.clone();
    let source_state = Arc::new(SourceState::new(packages));
    let option_state = Arc::clone(&source_state);
    let source_requested = PrintTaskSourceRequestedHandler::new(move |args| {
        let args = args.as_ref().ok_or_else(callback_error)?;
        let source_interface: IPrintDocumentSource =
            PrintSource::new(Arc::clone(&source_state)).into();
        args.SetSource(&source_interface)
    });
    let task = request.CreatePrintTask(&HSTRING::from(job_title.as_str()), &source_requested)?;

    let task_options = task.Options()?;
    let option_details = PrintTaskOptionDetails::GetFromPrintTaskOptions(&task_options)?;
    let title_option = option_details.CreateItemListOption(
        &HSTRING::from(TITLE_PAGE_OPTION_ID),
        &HSTRING::from("Title page"),
    )?;
    title_option.AddItem(
        &HSTRING::from(TITLE_PAGE_INCLUDE_VALUE),
        &HSTRING::from("Include"),
    )?;
    title_option.AddItem(
        &HSTRING::from(TITLE_PAGE_OMIT_VALUE),
        &HSTRING::from("Omit"),
    )?;
    let include_value = PropertyValue::CreateString(&HSTRING::from(TITLE_PAGE_INCLUDE_VALUE))?;
    if !title_option.TrySetValue(&include_value)? {
        return Err(callback_error());
    }
    // Display only built-in printer settings plus the one screenplay-specific
    // choice. No second screenplay option is introduced.
    let displayed = option_details.DisplayedOptions()?;
    for option in [
        StandardPrintTaskOptions::Copies()?,
        StandardPrintTaskOptions::Collation()?,
        StandardPrintTaskOptions::ColorMode()?,
        StandardPrintTaskOptions::Duplex()?,
        StandardPrintTaskOptions::MediaSize()?,
        StandardPrintTaskOptions::Orientation()?,
        StandardPrintTaskOptions::PrintQuality()?,
        StandardPrintTaskOptions::CustomPageRanges()?,
    ] {
        displayed.Append(&option)?;
    }
    displayed.Append(&HSTRING::from(TITLE_PAGE_OPTION_ID))?;

    let changed_state = Arc::clone(&option_state);
    let changed_option = title_option.clone();
    let option_changed =
        TypedEventHandler::<PrintTaskOptionDetails, PrintTaskOptionChangedEventArgs>::new(
            move |_, args| {
                let args = args.as_ref().ok_or_else(callback_error)?;
                let changed_id = args.OptionId()?.cast::<IPropertyValue>()?.GetString()?;
                if changed_id == HSTRING::from(TITLE_PAGE_OPTION_ID) {
                    let selected = changed_option
                        .Value()?
                        .cast::<IPropertyValue>()?
                        .GetString()?;
                    let selected_text = selected.to_string_lossy();
                    let include = title_page_choice(&selected_text).ok_or_else(callback_error)?;
                    changed_state.change_title_page_option(include)?;
                }
                Ok(())
            },
        );
    let option_token = option_details.OptionChanged(&option_changed)?;

    let submitted_sender = sender.clone();
    let submitting = TypedEventHandler::new(move |_, _| {
        let _ = submitted_sender.send(SessionEvent::Submitted);
        Ok(())
    });
    if task.Submitting(&submitting).is_err() {
        let _ = option_details.RemoveOptionChanged(option_token);
        return Err(callback_error());
    }
    let completed_details = option_details.clone();
    let completed =
        TypedEventHandler::<PrintTask, PrintTaskCompletedEventArgs>::new(move |_, args| {
            let _ = completed_details.RemoveOptionChanged(option_token);
            let result = args
                .ok()
                .and_then(|args| args.Completion())
                .map(map_task_completion)
                .unwrap_or(PrintResult::Failed);
            let _ = sender.send(SessionEvent::TaskCompleted(result));
            Ok(())
        });
    if task.Completed(&completed).is_err() {
        let _ = option_details.RemoveOptionChanged(option_token);
        return Err(callback_error());
    }
    Ok(())
}

fn map_task_completion(completion: PrintTaskCompletion) -> PrintResult {
    if completion == PrintTaskCompletion::Submitted {
        PrintResult::Completed
    } else if completion == PrintTaskCompletion::Canceled {
        PrintResult::Cancelled
    } else {
        PrintResult::Failed
    }
}

fn callback_error() -> WindowsError {
    WindowsError::from_hresult(HRESULT(0x8000_4005_u32 as i32))
}

fn callback_deadline_expired(started: Instant) -> bool {
    started.elapsed() >= CALLBACK_TIMEOUT
}

fn take_terminal_result(reported: &mut bool, result: Option<PrintResult>) -> Option<PrintResult> {
    if *reported {
        return None;
    }
    let result = result?;
    *reported = true;
    Some(result)
}

fn take_registration_token(token: &mut Option<i64>) -> Option<i64> {
    token.take()
}

fn terminal_result(
    ui_shown: Option<bool>,
    task_result: Option<PrintResult>,
) -> Option<PrintResult> {
    match (ui_shown, task_result) {
        (Some(false), Some(result)) => Some(result),
        (Some(false), None) => Some(PrintResult::Cancelled),
        (Some(true), Some(result)) => Some(result),
        _ => None,
    }
}

struct SourceState {
    packages: PreparedPackages,
    selection: Mutex<(bool, u64)>,
    paginated_generation: AtomicU64,
}

impl SourceState {
    fn new(packages: PreparedPackages) -> Self {
        Self {
            packages,
            selection: Mutex::new((true, 0)),
            paginated_generation: AtomicU64::new(u64::MAX),
        }
    }

    fn selected(&self) -> WinResult<(Arc<document::WindowsPrintPackage>, PackageCacheKey, u64)> {
        let (include, generation) = *self.selection.lock().map_err(|_| callback_error())?;
        Ok((
            Arc::clone(self.packages.package(include)),
            self.packages.cache_key(include),
            generation,
        ))
    }

    fn change_title_page_option(&self, include: bool) -> WinResult<()> {
        let mut selection = self.selection.lock().map_err(|_| callback_error())?;
        let next = changed_selection(*selection, include).ok_or_else(callback_error)?;
        if next != *selection {
            *selection = next;
            self.paginated_generation.store(u64::MAX, Ordering::Release);
        }
        Ok(())
    }
}

// Isolate generated COM ABI glue and native handle operations to this module.
#[allow(unsafe_code)]
mod custom_source {
    use super::*;

    #[implement(
        IPrintDocumentSource,
        IPrintDocumentPageSource,
        IPrintPreviewPageCollection
    )]
    pub(super) struct PrintSource {
        state: Arc<SourceState>,
        preview_target: Mutex<Option<IPrintPreviewDxgiPackageTarget>>,
    }

    impl PrintSource {
        pub(super) fn new(state: Arc<SourceState>) -> Self {
            Self {
                state,
                preview_target: Mutex::new(None),
            }
        }
    }

    impl IPrintDocumentSource_Impl for PrintSource_Impl {}

    impl IPrintDocumentPageSource_Impl for PrintSource_Impl {
        fn GetPreviewPageCollection(
            &self,
            target: Ref<IPrintDocumentPackageTarget>,
        ) -> WinResult<IPrintPreviewPageCollection> {
            let target = target.as_ref().ok_or_else(callback_error)?;
            // SAFETY: The target is the live package target supplied to this source
            // callback. The IID comes from the SDK projection for the exact DXGI
            // preview package-target interface used by Microsoft's Win2D sample.
            let preview = unsafe {
                target.GetPackageTarget::<IPrintPreviewDxgiPackageTarget>(
                    &IPrintPreviewDxgiPackageTarget::IID,
                )
            }?;
            *self.preview_target.lock().map_err(|_| callback_error())? = Some(preview);
            Ok(self.to_interface())
        }

        fn MakeDocument(
            &self,
            options: Ref<windows::core::IInspectable>,
            target: Ref<IPrintDocumentPackageTarget>,
        ) -> WinResult<()> {
            let options_inspectable = options.as_ref().ok_or_else(callback_error)?;
            let options_core = options_inspectable.cast::<IPrintTaskOptionsCore>()?;
            let options_ranges = options_inspectable.cast::<PrintTaskOptions>()?;
            let target = target.as_ref().ok_or_else(callback_error)?;
            let (package, _cache_key, generation) = self.state.selected()?;
            let selected_pages = selected_final_pages(&package, &options_ranges)?;
            write_final_pages(&package, &selected_pages, &options_core, target)?;
            if self.state.selected()?.2 != generation {
                return Err(callback_error());
            }
            Ok(())
        }
    }

    impl IPrintPreviewPageCollection_Impl for PrintSource_Impl {
        fn Paginate(
            &self,
            _current_job_page: u32,
            options: Ref<windows::core::IInspectable>,
        ) -> WinResult<()> {
            let target = self
                .preview_target
                .lock()
                .map_err(|_| callback_error())?
                .clone()
                .ok_or_else(callback_error)?;
            let options = options.as_ref().ok_or_else(callback_error)?;
            let _ = options.cast::<IPrintTaskOptionsCore>()?;
            let (package, _cache_key, generation) = self.state.selected()?;
            let page_count = u32::try_from(package.pages().len()).map_err(|_| callback_error())?;
            if page_count == 0 || page_count as usize != package.pages().len() {
                return Err(callback_error());
            }
            // Package preparation completed before UI launch, so this request
            // reports a final count rather than publishing a speculative count.
            self.state
                .paginated_generation
                .store(generation, Ordering::Release);
            if let Err(error) = unsafe { target.SetJobPageCount(FinalPageCount, page_count) } {
                self.state
                    .paginated_generation
                    .store(u64::MAX, Ordering::Release);
                return Err(error);
            }
            Ok(())
        }

        fn MakePage(&self, page: u32, width: f32, height: f32) -> WinResult<()> {
            if page == 0
                || !width.is_finite()
                || !height.is_finite()
                || width <= 0.0
                || height <= 0.0
                || width > MAX_PREVIEW_EDGE_DIP
                || height > MAX_PREVIEW_EDGE_DIP
            {
                return Err(callback_error());
            }
            let (package, _cache_key, generation) = self.state.selected()?;
            if !page_cache_is_current(
                self.state.paginated_generation.load(Ordering::Acquire),
                generation,
            ) {
                return Err(callback_error());
            }
            let page_model = package
                .pages()
                .get(usize::try_from(page - 1).map_err(|_| callback_error())?)
                .ok_or_else(callback_error)?;
            let target = self
                .preview_target
                .lock()
                .map_err(|_| callback_error())?
                .clone()
                .ok_or_else(callback_error)?;
            draw_preview_page(
                page,
                page_model,
                &target,
                &self.state,
                generation,
                width,
                height,
            )
        }
    }
}

use custom_source::PrintSource;

#[allow(unsafe_code)]
fn selected_final_pages(
    package: &document::WindowsPrintPackage,
    options: &PrintTaskOptions,
) -> WinResult<Vec<usize>> {
    let ranges = options.CustomPageRanges()?;
    let mut page_ranges = Vec::new();
    for range in ranges {
        page_ranges.push((range.FirstPageNumber()?, range.LastPageNumber()?));
    }
    normalize_page_ranges(package.pages().len(), &page_ranges).ok_or_else(callback_error)
}

fn normalize_page_ranges(page_count: usize, ranges: &[(i32, i32)]) -> Option<Vec<usize>> {
    if page_count == 0 || page_count > MAX_FINAL_PAGES_PER_CALLBACK {
        return None;
    }
    if ranges.is_empty() {
        return Some((0..page_count).collect());
    }
    if ranges.len() > MAX_FINAL_PAGES_PER_CALLBACK {
        return None;
    }
    let page_count = i32::try_from(page_count).ok()?;
    let mut selected = Vec::new();
    for &(first, last) in ranges {
        if first < 1 || last < first || last > page_count {
            return None;
        }
        let range_len = usize::try_from(last - first + 1).ok()?;
        if selected.len().checked_add(range_len)? > MAX_FINAL_PAGES_PER_CALLBACK {
            return None;
        }
        selected.extend((first..=last).map(|page| (page - 1) as usize));
    }
    (!selected.is_empty()).then_some(selected)
}

#[allow(unsafe_code)]
fn write_final_pages(
    package: &document::WindowsPrintPackage,
    selected_pages: &[usize],
    options: &IPrintTaskOptionsCore,
    target: &IPrintDocumentPackageTarget,
) -> WinResult<()> {
    let started = Instant::now();
    let mut total_runs = 0usize;
    let mut total_text_bytes = 0usize;
    for &page_index in selected_pages {
        if callback_deadline_expired(started) {
            return Err(callback_error());
        }
        let page = package.pages().get(page_index).ok_or_else(callback_error)?;
        total_runs = total_runs
            .checked_add(page.runs().len())
            .ok_or_else(callback_error)?;
        total_text_bytes = page
            .runs()
            .iter()
            .try_fold(total_text_bytes, |total, run| {
                total.checked_add(run.text().len())
            })
            .ok_or_else(callback_error)?;
        if total_runs > MAX_FINAL_RUNS_PER_CALLBACK
            || total_text_bytes > MAX_FINAL_TEXT_BYTES_PER_CALLBACK
        {
            return Err(callback_error());
        }
    }
    let device = create_d2d_device()?;
    let context = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
    let wic: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }?;
    // SAFETY: The print control is created with this callback's live package
    // target and its owned D2D device. The WIC factory and command list outlive
    // page addition and Close; no package stream or printer is opened directly.
    let print_control = unsafe { device.CreatePrintControl(&wic, target, None) }?;
    for (job_index, &page_index) in selected_pages.iter().enumerate() {
        if job_index >= MAX_FINAL_PAGES_PER_CALLBACK || callback_deadline_expired(started) {
            return Err(callback_error());
        }
        let page = package.pages().get(page_index).ok_or_else(callback_error)?;
        let job_page_number = u32::try_from(job_index + 1).map_err(|_| callback_error())?;
        let description: PrintPageDescription =
            unsafe { options.GetPageDescription(job_page_number) }?;
        let page_size = D2D_SIZE_F {
            width: description.PageSize.Width,
            height: description.PageSize.Height,
        };
        let imageable = description.ImageableRect;
        let transform = page_transform(
            page,
            page_size.width,
            page_size.height,
            Some((imageable.X, imageable.Y, imageable.Width, imageable.Height)),
        )
        .ok_or_else(callback_error)?;
        let command_list = unsafe { context.CreateCommandList() }?;
        unsafe { context.SetTarget(&command_list) };
        unsafe { context.BeginDraw() };
        unsafe {
            context.Clear(Some(&D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }))
        };
        draw_vector_page(&context, page, transform)?;
        if callback_deadline_expired(started) {
            return Err(callback_error());
        }
        unsafe { context.EndDraw(None, None) }?;
        unsafe { command_list.Close() }?;
        // Each selected source page is added once, in selected range order, at
        // the current system job page description. Direct2D consumes the vector
        // command list and page-size description; no second layout/pagination.
        unsafe { print_control.AddPage(&command_list, page_size, None, None, None)? };
    }
    unsafe { print_control.Close() }?;
    if callback_deadline_expired(started) {
        return Err(callback_error());
    }
    Ok(())
}

#[allow(unsafe_code)]
fn draw_preview_page(
    page_number: u32,
    page: &document::VectorPage,
    target: &IPrintPreviewDxgiPackageTarget,
    state: &SourceState,
    generation: u64,
    width: f32,
    height: f32,
) -> WinResult<()> {
    let started = Instant::now();
    let (pixel_width, pixel_height) =
        preview_bitmap_dimensions(width, height).ok_or_else(callback_error)?;
    let device = create_d2d_device()?;
    let context = unsafe { device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE) }?;
    let properties = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_IGNORE,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        colorContext: ManuallyDrop::new(None),
    };
    let bitmap = unsafe {
        context.CreateBitmap(
            D2D_SIZE_U {
                width: pixel_width,
                height: pixel_height,
            },
            None,
            0,
            &properties,
        )
    }?;
    if callback_deadline_expired(started) {
        return Err(callback_error());
    }
    unsafe { context.SetTarget(&bitmap) };
    unsafe { context.BeginDraw() };
    unsafe {
        context.Clear(Some(&D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        }))
    };
    let transform = page_transform(page, width, height, None).ok_or_else(callback_error)?;
    draw_vector_page(&context, page, transform)?;
    unsafe { context.EndDraw(None, None) }?;
    if callback_deadline_expired(started) || state.selected()?.2 != generation {
        return Err(callback_error());
    }
    // SAFETY: The bitmap is a D2D target bitmap backed by a DXGI surface and is
    // retained through DrawPage. The preview target belongs to the supplied
    // package-target bridge and consumes this page's single rendered surface.
    let surface = unsafe { bitmap.GetSurface() }?;
    unsafe { target.DrawPage(page_number, &surface, 96.0, 96.0) }
}

#[allow(unsafe_code)]
fn create_d2d_device() -> WinResult<ID2D1Device> {
    let mut d3d_device: Option<ID3D11Device> = None;
    let mut feature_level = D3D_FEATURE_LEVEL_11_0;
    // SAFETY: D3D11 receives output slots initialized to None, requests only a
    // BGRA-capable hardware device for Direct2D, and retains the returned device.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            windows::Win32::Foundation::HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut d3d_device),
            Some(&mut feature_level),
            None,
        )
    }?;
    let dxgi_device = d3d_device
        .ok_or_else(callback_error)?
        .cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice>()?;
    // SAFETY: DXGI device is a retained D3D11 device queried for the exact
    // IDXGIDevice interface expected by Direct2D; no raw pointer escapes.
    unsafe { D2D1CreateDevice(&dxgi_device, None) }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct PageTransform {
    scale: f32,
    offset_x: f32,
    offset_y: f32,
}

/// Fit the canonical page into the supplied page/imageable rectangle once.
/// Source dimensions and coordinates are converted from hundredths-of-a-point
/// to DIPs here; final AddPage receives the printer's native page size without
/// a second application-side scale.
fn page_transform(
    page: &document::VectorPage,
    target_width: f32,
    target_height: f32,
    imageable: Option<(f32, f32, f32, f32)>,
) -> Option<PageTransform> {
    let (page_width, page_height) = page.size();
    let source_width = page_width.to_points_f32() * (96.0 / 72.0);
    let source_height = page_height.to_points_f32() * (96.0 / 72.0);
    fit_page_transform(
        source_width,
        source_height,
        target_width,
        target_height,
        imageable,
    )
}

fn fit_page_transform(
    source_width: f32,
    source_height: f32,
    target_width: f32,
    target_height: f32,
    imageable: Option<(f32, f32, f32, f32)>,
) -> Option<PageTransform> {
    let (x, y, width, height) = imageable.unwrap_or((0.0, 0.0, target_width, target_height));
    if ![x, y, width, height, source_width, source_height]
        .into_iter()
        .all(f32::is_finite)
        || target_width <= 0.0
        || target_height <= 0.0
        || target_width > MAX_PREVIEW_EDGE_DIP
        || target_height > MAX_PREVIEW_EDGE_DIP
        || width <= 0.0
        || height <= 0.0
        || source_width <= 0.0
        || source_height <= 0.0
    {
        return None;
    }
    let scale = (width / source_width).min(height / source_height);
    let transform = PageTransform {
        scale,
        offset_x: x + (width - source_width * scale) / 2.0,
        offset_y: y + (height - source_height * scale) / 2.0,
    };
    [transform.scale, transform.offset_x, transform.offset_y]
        .into_iter()
        .all(f32::is_finite)
        .then_some(transform)
}

fn preview_bitmap_dimensions(width: f32, height: f32) -> Option<(u32, u32)> {
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || width > MAX_PREVIEW_EDGE_DIP
        || height > MAX_PREVIEW_EDGE_DIP
    {
        return None;
    }
    let pixel_width = width.ceil().max(1.0) as u32;
    let pixel_height = height.ceil().max(1.0) as u32;
    let pixels = usize::try_from(pixel_width)
        .ok()?
        .checked_mul(usize::try_from(pixel_height).ok()?)?;
    (pixels <= MAX_PREVIEW_PIXELS).then_some((pixel_width, pixel_height))
}

#[allow(unsafe_code)]
/// Draw either preview or final page from the selected immutable package. The
/// measured DirectWrite baseline only cancels DirectWrite's natural row offset;
/// its row height/metrics never replace canonical leading, and no line-box y
/// clip is installed. Natural extents are package-time font-table observations.
fn draw_vector_page(
    context: &ID2D1DeviceContext,
    page: &document::VectorPage,
    transform: PageTransform,
) -> WinResult<()> {
    let started = Instant::now();
    let mut text_bytes = 0usize;
    if page.runs().len() > MAX_RUNS_PER_CALLBACK_PAGE {
        return Err(callback_error());
    }
    let mut total_runs = 0usize;
    for run in page.runs() {
        text_bytes = text_bytes
            .checked_add(run.text().len())
            .ok_or_else(callback_error)?;
        if text_bytes > MAX_TEXT_BYTES_PER_CALLBACK_PAGE {
            return Err(callback_error());
        }
        total_runs = total_runs.checked_add(1).ok_or_else(callback_error)?;
    }

    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }?;
    let locale = HSTRING::from("en-us");
    let mut drawn_scalars = 0usize;

    for (index, run) in page.runs().iter().enumerate() {
        if index.is_multiple_of(64) && callback_deadline_expired(started) {
            return Err(callback_error());
        }
        if run.text().is_empty() {
            continue;
        }
        let geometry = scaled_run_geometry(run, transform).ok_or_else(callback_error)?;
        if ![
            geometry.left,
            geometry.right,
            geometry.top,
            geometry.baseline,
            geometry.leading,
        ]
        .into_iter()
        .all(f32::is_finite)
            || geometry.right < geometry.left
            || geometry.leading <= 0.0
        {
            return Err(callback_error());
        }
        let face = HSTRING::from(run.family_name());
        let font_size_pt = run.font_size_pt();
        let font_size_dip = (font_size_pt.raw() as f64 / FixedPoint::SCALE as f64)
            * (96.0_f64 / 72.0_f64)
            * f64::from(transform.scale);
        let font_size_dip = finite_native_value(font_size_dip).ok_or_else(callback_error)?;
        if font_size_dip <= 0.0 || font_size_dip > MAX_PREVIEW_EDGE_DIP {
            return Err(callback_error());
        }
        let format = unsafe {
            factory.CreateTextFormat(
                windows::core::PCWSTR(face.as_ptr()),
                None,
                if run.bold() {
                    DWRITE_FONT_WEIGHT_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                if run.italic() {
                    DWRITE_FONT_STYLE_ITALIC
                } else {
                    DWRITE_FONT_STYLE_NORMAL
                },
                DWRITE_FONT_STRETCH_NORMAL,
                font_size_dip,
                windows::core::PCWSTR(locale.as_ptr()),
            )
        }?;
        // SAFETY: The format is a live DirectWrite object created on this
        // callback thread and the enum is a valid SDK word-wrapping value.
        unsafe { format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP) }?;
        let [red, green, blue] = run.color_rgb();
        let ink = D2D1_COLOR_F {
            r: f32::from(red) / 255.0,
            g: f32::from(green) / 255.0,
            b: f32::from(blue) / 255.0,
            a: 1.0,
        };
        // Per-run brushes are intentionally not cached: native resources are
        // bounded by the existing per-page run limit and released with a run.
        let brush = unsafe { context.CreateSolidColorBrush(&ink, None) }?;
        let offsets = run.display_boundary_offsets();
        for (scalar_index, scalar) in run.text().chars().enumerate() {
            if scalar_index.is_multiple_of(256) && callback_deadline_expired(started) {
                return Err(callback_error());
            }
            let boundary = offsets.get(scalar_index).ok_or_else(callback_error)?;
            let scalar_x = scaled_scalar_x(run.geometry().x, *boundary, transform)
                .ok_or_else(callback_error)?;
            let mut utf16 = [0u16; 2];
            let scalar_text = scalar.encode_utf16(&mut utf16);
            let utf16_length = u32::try_from(scalar_text.len()).map_err(|_| callback_error())?;
            let text_layout = unsafe {
                factory.CreateTextLayout(
                    scalar_text,
                    &format,
                    MAX_PREVIEW_EDGE_DIP,
                    MAX_PREVIEW_EDGE_DIP,
                )
            }?;
            let mut line_metrics = [DWRITE_LINE_METRICS::default()];
            let mut line_count = 0u32;
            unsafe { text_layout.GetLineMetrics(Some(&mut line_metrics[..]), &mut line_count) }?;
            let measured = &line_metrics[0];
            if line_count != 1
                || measured.length != utf16_length
                || measured.newlineLength != 0
                || measured.isTrimmed.as_bool()
                || !measured.baseline.is_finite()
            {
                return Err(callback_error());
            }
            let draw_y =
                finite_native_value(f64::from(geometry.baseline) - f64::from(measured.baseline))
                    .ok_or_else(callback_error)?;
            let origin = windows_numerics::Vector2 {
                X: scalar_x,
                Y: draw_y,
            };
            unsafe {
                context.DrawTextLayout(origin, &text_layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE)
            };
            drawn_scalars = drawn_scalars.checked_add(1).ok_or_else(callback_error)?;
        }

        let (underline, strikethrough) =
            decoration_rects(run, geometry, transform.scale).ok_or_else(callback_error)?;
        if let Some(line) = underline {
            unsafe { context.FillRectangle(&line, &brush) };
        }
        if let Some(line) = strikethrough {
            unsafe { context.FillRectangle(&line, &brush) };
        }
    }
    if total_runs > MAX_RUNS_PER_CALLBACK_PAGE
        || text_bytes > MAX_TEXT_BYTES_PER_CALLBACK_PAGE
        || drawn_scalars > MAX_TEXT_BYTES_PER_CALLBACK_PAGE
    {
        return Err(callback_error());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct ScaledRunGeometry {
    left: f32,
    right: f32,
    top: f32,
    baseline: f32,
    leading: f32,
}

fn finite_native_value(value: f64) -> Option<f32> {
    if !value.is_finite() || value < f64::from(f32::MIN) || value > f64::from(f32::MAX) {
        return None;
    }
    let value = value as f32;
    value.is_finite().then_some(value)
}

fn scaled_document_coordinate(raw: i64, offset: f32, scale: f32) -> Option<f32> {
    finite_native_value(scaled_document_coordinate_f64(raw, offset, scale)?)
}

fn scaled_document_coordinate_f64(raw: i64, offset: f32, scale: f32) -> Option<f64> {
    if !offset.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let value = f64::from(offset)
        + (raw as f64 / scriptcraft_model::formatting::FixedPoint::SCALE as f64)
            * (96.0_f64 / 72.0_f64)
            * f64::from(scale);
    value.is_finite().then_some(value)
}

fn scaled_document_length(raw: i64, scale: f32) -> Option<f64> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let value = (raw as f64 / scriptcraft_model::formatting::FixedPoint::SCALE as f64)
        * (96.0_f64 / 72.0_f64)
        * f64::from(scale);
    value.is_finite().then_some(value)
}

fn scaled_run_geometry(
    run: &document::VectorTextRun,
    transform: PageTransform,
) -> Option<ScaledRunGeometry> {
    let source = run.geometry();
    let right_raw = source.x.raw().checked_add(source.width.raw())?;
    let baseline_raw = source.y.raw().checked_add(run.baseline_offset().raw())?;
    let _line_box_bottom_raw = source.y.raw().checked_add(source.height.raw())?;
    if run.baseline_y().raw() != baseline_raw || run.line_leading() != source.height {
        return None;
    }
    // Retained natural font-table extents are observations only; they cannot
    // substitute for the canonical baseline or affect native placement.
    let _natural_top = run
        .baseline_y()
        .raw()
        .checked_sub(run.natural_ascent().raw())?;
    let _natural_bottom = run
        .baseline_y()
        .raw()
        .checked_sub(run.natural_descent().raw())?;
    let geometry = ScaledRunGeometry {
        left: scaled_document_coordinate(source.x.raw(), transform.offset_x, transform.scale)?,
        right: scaled_document_coordinate(right_raw, transform.offset_x, transform.scale)?,
        top: scaled_document_coordinate(source.y.raw(), transform.offset_y, transform.scale)?,
        baseline: scaled_document_coordinate(
            run.baseline_y().raw(),
            transform.offset_y,
            transform.scale,
        )?,
        leading: finite_native_value(scaled_document_length(
            run.line_leading().raw(),
            transform.scale,
        )?)?,
    };
    (geometry.right >= geometry.left && geometry.leading > 0.0).then_some(geometry)
}

fn scaled_scalar_x(
    run_left: scriptcraft_model::formatting::FixedPoint,
    boundary: scriptcraft_model::formatting::FixedPoint,
    transform: PageTransform,
) -> Option<f32> {
    let scaled_run_left =
        scaled_document_coordinate_f64(run_left.raw(), transform.offset_x, transform.scale)?;
    finite_native_value(scaled_run_left + scaled_document_length(boundary.raw(), transform.scale)?)
}

fn decoration_rects(
    run: &document::VectorTextRun,
    geometry: ScaledRunGeometry,
    scale: f32,
) -> Option<(Option<D2D_RECT_F>, Option<D2D_RECT_F>)> {
    if run.text().is_empty() || geometry.right == geometry.left {
        return Some((None, None));
    }
    if ![geometry.left, geometry.right, geometry.baseline, scale]
        .into_iter()
        .all(f32::is_finite)
        || geometry.right < geometry.left
        || scale <= 0.0
    {
        return None;
    }
    let make_decoration =
        |enabled: bool,
         canonical: Option<scriptcraft_model::typography::ScaledDecorationGeometry>|
         -> Option<Option<D2D_RECT_F>> {
            match (enabled, canonical) {
                (false, None) => Some(None),
                (true, Some(canonical)) => {
                    if canonical.font_top <= canonical.font_bottom {
                        return None;
                    }
                    let top = f64::from(geometry.baseline)
                        - scaled_document_length(canonical.font_top.raw(), scale)?;
                    let bottom = f64::from(geometry.baseline)
                        - scaled_document_length(canonical.font_bottom.raw(), scale)?;
                    let rectangle = D2D_RECT_F {
                        left: geometry.left,
                        top: finite_native_value(top)?,
                        right: geometry.right,
                        bottom: finite_native_value(bottom)?,
                    };
                    ([
                        rectangle.left,
                        rectangle.top,
                        rectangle.right,
                        rectangle.bottom,
                    ]
                    .into_iter()
                    .all(f32::is_finite)
                        && rectangle.right >= rectangle.left
                        && rectangle.bottom >= rectangle.top)
                        .then_some(Some(rectangle))
                }
                // Package construction rejects incoherent flags and geometry; keep
                // callback drawing defensive rather than dropping a requested line.
                _ => None,
            }
        };
    let underline = make_decoration(run.underline(), run.underline_geometry())?;
    let strikethrough = make_decoration(run.strikethrough(), run.strikethrough_geometry())?;
    Some((underline, strikethrough))
}

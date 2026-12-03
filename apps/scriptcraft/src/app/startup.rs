//! Process startup parsing, presentation, and native launch orchestration.

use crate::documents::{replacement_protocol, save::fresh_document_title_for_builtin_template};
use crate::{
    app::ScriptCraftApp,
    chrome::{gallery, menu, theme},
    presentation::{document_font, material_font, runtime_icon},
    settings::{SettingsStore, ThemeChoice},
    StartupFailureKind,
};
use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
use crate::platform::macos::{
    macos_document_open, macos_lifecycle, macos_menu, macos_open_documents,
};

use scriptcraft_commands::DocumentPath;
use scriptcraft_fdx::BuiltinTemplateId;

// Native argument boundaries are authoritative: shell quoting has already
// produced one argument, so paths are never split or reparsed here. Ordinary
// shell associations should pass the selected path as one quoted native path.
// `--open-handoff=<id>` is internal and only accompanies the custom option.
pub(crate) const STARTUP_USAGE: &str = "usage: scriptcraft [--dev] [--reset-settings] [--gallery] [--menu-platform=auto|macos|windows] [--new-template=screenplay|stageplay|dramatists-guild-musical (internal; exclusive of document paths) | <UTF-8 FDX or FDXT path> | --document-path=<UTF-8 FDX or FDXT path> [--open-handoff=<id> (internal)]]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartupDocumentSource {
    CustomOption,
    PositionalArgument,
    NativeOpenDocuments,
}

/// Startup document and its optional replacement acknowledgement identity.
/// Keeping these values together prevents ordinary document launches from
/// being mistaken for acknowledged replacement children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupDocumentInput {
    pub(crate) path: PathBuf,
    pub(crate) source: StartupDocumentSource,
    pub(crate) handoff_id: Option<replacement_protocol::HandoffId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StartupConfig {
    development: bool,
    menu_platform: menu::MenuPlatformChoice,
    startup_document: Option<StartupDocumentInput>,
    startup_template: Option<BuiltinTemplateId>,
    reset_settings: bool,
    gallery: bool,
}

fn parse_startup_args(args: impl IntoIterator<Item = OsString>) -> Result<StartupConfig, String> {
    let mut seen: Vec<String> = Vec::new();
    let mut development = false;
    let mut menu_platform = menu::MenuPlatformChoice::Auto;
    let mut document_input: Option<(PathBuf, StartupDocumentSource)> = None;
    let mut handoff_id = None;
    let mut startup_template = None;
    let mut reset_settings = false;
    let mut gallery = false;

    for argument in args {
        let Some(argument) = argument.to_str() else {
            return fail("arguments must be valid UTF-8");
        };
        if argument == "--dev" {
            once(&mut seen, "--dev")?;
            development = true;
        } else if argument.starts_with("--dev=") {
            return fail("--dev does not accept a value");
        } else if argument == "--reset-settings" {
            once(&mut seen, "--reset-settings")?;
            reset_settings = true;
        } else if argument.starts_with("--reset-settings=") {
            return fail("--reset-settings does not accept a value");
        } else if argument == "--gallery" {
            once(&mut seen, "--gallery")?;
            gallery = true;
        } else if argument.starts_with("--gallery=") {
            return fail("--gallery does not accept a value");
        } else if matches!(
            argument,
            "--menu-platform" | "--new-template" | "--document-path" | "--open-handoff"
        ) {
            if argument != "--new-template" {
                once(&mut seen, argument)?;
            }
            if argument == "--document-path" {
                reject_document_conflict(&document_input, startup_template)?;
            }
            return fail(&format!("{argument} requires an equals-form value"));
        } else if let Some(value) = argument.strip_prefix("--menu-platform=") {
            once(&mut seen, "--menu-platform")?;
            let Ok(choice) = value.parse() else {
                return fail("invalid --menu-platform value; expected auto, macos, or windows");
            };
            menu_platform = choice;
        } else if let Some(value) = argument.strip_prefix("--new-template=") {
            once(&mut seen, "--new-template")?;
            startup_template = BuiltinTemplateId::from_stable_id(value);
            if startup_template.is_none() {
                return fail("invalid --new-template value");
            }
        } else if let Some(value) = argument.strip_prefix("--document-path=") {
            once(&mut seen, "--document-path")?;
            reject_document_conflict(&document_input, startup_template)?;
            let Ok(path) = DocumentPath::new(value.to_owned()) else {
                return fail(if value.is_empty() {
                    "--document-path value must not be empty"
                } else {
                    "invalid --document-path value"
                });
            };
            document_input = Some((
                path.as_path().to_path_buf(),
                StartupDocumentSource::CustomOption,
            ));
        } else if let Some(value) = argument.strip_prefix("--open-handoff=") {
            once(&mut seen, "--open-handoff")?;
            let Ok(id) = replacement_protocol::HandoffId::parse_decimal(value) else {
                return fail("invalid --open-handoff identity");
            };
            handoff_id = Some(id);
        } else {
            if argument.starts_with('-') {
                return fail("unknown option");
            }
            if startup_template.is_some() {
                return fail("--new-template cannot be combined with a document path");
            }
            match document_input.as_ref().map(|(_, source)| source) {
                Some(StartupDocumentSource::CustomOption) => return fail(AMBIGUOUS_SOURCES),
                Some(StartupDocumentSource::PositionalArgument) => {
                    return fail("multiple positional document paths are not supported");
                }
                Some(StartupDocumentSource::NativeOpenDocuments) | None => {}
            }
            let Ok(path) = DocumentPath::new(argument.to_owned()) else {
                return fail("invalid positional document path");
            };
            document_input = Some((
                path.as_path().to_path_buf(),
                StartupDocumentSource::PositionalArgument,
            ));
        };
    }

    if handoff_id.is_some()
        && !document_input
            .as_ref()
            .is_some_and(|(_, source)| *source == StartupDocumentSource::CustomOption)
    {
        return fail("--open-handoff requires --document-path");
    }
    if startup_template.is_some() && document_input.is_some() {
        return fail("--new-template cannot be combined with a document path");
    }

    Ok(StartupConfig {
        development,
        menu_platform,
        startup_document: document_input.map(|(path, source)| StartupDocumentInput {
            path,
            source,
            handoff_id,
        }),
        startup_template,
        reset_settings,
        gallery,
    })
}

const AMBIGUOUS_SOURCES: &str =
    "ambiguous document sources: use one positional path or --document-path, not both";

fn fail<T>(message: &str) -> Result<T, String> {
    Err(format!("{message}\n{STARTUP_USAGE}"))
}

fn once(seen: &mut Vec<String>, name: &str) -> Result<(), String> {
    if seen.iter().any(|seen| seen == name) {
        return fail(&format!("duplicate {name} option"));
    }
    seen.push(name.to_owned());
    Ok(())
}

fn reject_document_conflict(
    document_input: &Option<(PathBuf, StartupDocumentSource)>,
    startup_template: Option<BuiltinTemplateId>,
) -> Result<(), String> {
    if document_input
        .as_ref()
        .is_some_and(|(_, source)| *source == StartupDocumentSource::PositionalArgument)
    {
        return fail(AMBIGUOUS_SOURCES);
    }
    if startup_template.is_some() {
        return fail("--new-template cannot be combined with a document path");
    }
    Ok(())
}

impl From<ThemeChoice> for theme::AppearanceMode {
    fn from(choice: ThemeChoice) -> Self {
        match choice {
            ThemeChoice::System => Self::System,
            ThemeChoice::Day => Self::Day,
            ThemeChoice::Night => Self::Night,
            ThemeChoice::Midnight => Self::Midnight,
        }
    }
}

impl menu::MenuPlatformChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::MacOS => "macos",
            Self::Windows => "windows",
        }
    }
}

impl std::str::FromStr for menu::MenuPlatformChoice {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, ()> {
        [Self::Auto, Self::MacOS, Self::Windows]
            .into_iter()
            .find(|choice| choice.as_str() == value)
            .ok_or(())
    }
}

pub(crate) fn menu_platform_argument(choice: menu::MenuPlatformChoice) -> OsString {
    OsString::from(format!("--menu-platform={}", choice.as_str()))
}

fn native_options(initial_title: &str) -> Result<eframe::NativeOptions, String> {
    let window_state = scriptcraft_fdx::WindowState::DEFAULT;
    let icon = runtime_icon::egui_icon()?;
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(initial_title)
            .with_icon(std::sync::Arc::new(icon))
            .with_inner_size(eframe::egui::vec2(
                window_state.width as f32,
                window_state.height as f32,
            ))
            .with_position(eframe::egui::pos2(
                window_state.left as f32,
                window_state.top as f32,
            ))
            .with_decorations(true)
            .with_transparent(true)
            .with_title_shown(true)
            .with_titlebar_shown(true)
            .with_fullsize_content_view(false)
            .with_titlebar_buttons_shown(true),
        // Keep shared renderer alpha support enabled while the hooked root
        // native window builder keeps the root chrome opaque.
        window_builder: Some(Box::new(|viewport| viewport.with_transparent(false))),
        ..Default::default()
    };

    #[cfg(target_os = "windows")]
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        // Use an alpha-capable visual for off-root children; the root builder remains opaque.
        setup
            .instance_descriptor
            .backend_options
            .dx12
            .presentation_system = eframe::wgpu::Dx12SwapchainKind::DxgiFromVisual;
    }

    Ok(options)
}

struct StartupPresentation {
    options: eframe::NativeOptions,
    menu_policy: menu::RuntimeMenuPolicy,
}

fn current_menu_host() -> menu::MenuHostPlatform {
    if cfg!(target_os = "macos") {
        menu::MenuHostPlatform::MacOS
    } else if cfg!(windows) {
        menu::MenuHostPlatform::Windows
    } else {
        menu::MenuHostPlatform::Other
    }
}

fn resolve_startup_menu_policy(
    host: menu::MenuHostPlatform,
    requested: menu::MenuPlatformChoice,
) -> Result<menu::RuntimeMenuPolicy, String> {
    menu::RuntimeMenuPolicy::resolve(host, requested).map_err(|unsupported| {
        let requested = unsupported.requested.as_str();
        let host = match unsupported.host {
            menu::MenuHostPlatform::MacOS => "macOS",
            menu::MenuHostPlatform::Windows => "Windows",
            menu::MenuHostPlatform::Other => "this target",
        };
        format!("--menu-platform={requested} is unsupported on {host}\n{STARTUP_USAGE}")
    })
}

fn startup_presentation(
    requested: menu::MenuPlatformChoice,
    initial_title: &str,
) -> Result<StartupPresentation, String> {
    let menu_policy = resolve_startup_menu_policy(current_menu_host(), requested)?;
    Ok(StartupPresentation {
        options: native_options(initial_title)?,
        menu_policy,
    })
}

// Windows GUI-subsystem startup failures need native feedback before exit;
// neither failure path retries nor falls back to constructing a blank document.
pub(crate) fn run() -> eframe::Result {
    let startup = match parse_startup_args(std::env::args_os().skip(1)) {
        Ok(startup) => startup,
        Err(error) => {
            crate::exit_for_startup_failure(StartupFailureKind::InvalidInvocation, &error);
        }
    };
    let mut settings_store = SettingsStore::load();
    if startup.reset_settings {
        settings_store.reset_to_defaults();
    }
    let appearance_mode = settings_store.theme().into();
    let effective_template = startup.startup_template.unwrap_or_else(|| {
        if startup.startup_document.is_some() {
            scriptcraft_fdx::DEFAULT_BUILTIN_TEMPLATE_ID
        } else {
            settings_store.effective_template()
        }
    });
    let initial_native_title = fresh_document_title_for_builtin_template(effective_template);
    let StartupPresentation {
        options,
        menu_policy,
    } = match startup_presentation(startup.menu_platform, &initial_native_title) {
        Ok(presentation) => presentation,
        Err(error) => {
            crate::exit_for_startup_failure(StartupFailureKind::PresentationUnavailable, &error);
        }
    };
    #[cfg(target_os = "macos")]
    let native_open_documents = {
        let inbox = macos_document_open::MacOsDocumentOpenInbox::new();
        match macos_open_documents::NativeOpenDocumentsController::install(inbox) {
            Ok(controller) => controller,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        }
    };
    eframe::run_native(
        &initial_native_title,
        options,
        Box::new(move |cc| {
            let startup_document = startup.startup_document;
            let startup_template = startup.startup_template;
            let gallery_requested = startup.gallery;

            // ScriptCraft owns page-zoom commands; document Ctrl+Shift+0 must
            // not also match egui's global Ctrl+0 reset.
            cc.egui_ctx.options_mut(|options| {
                options.zoom_with_keyboard = false;
            });

            let document_font_store = document_font::install(&cc.egui_ctx);
            material_font::install(&cc.egui_ctx);
            ScriptCraftApp::new_with_startup(
                menu_policy,
                startup.menu_platform,
                startup_document,
                startup_template,
                effective_template,
                appearance_mode,
                settings_store,
                startup.development,
            )
                .and_then(|mut app| {
                    let (_, applied, palette) = theme::configure_appearance(
                        &cc.egui_ctx,
                        app.appearance_mode,
                        None,
                    );
                    app.appearance_applications
                        .set(theme::AppearanceContext::Root, applied);
                    app.theme_palette = palette;
                    if gallery_requested {
                        app.gallery = Some(gallery::GalleryState::new(&cc.egui_ctx));
                    }
                    app.document_font_store = document_font_store;
                    #[cfg(target_os = "macos")]
                    {
                        native_open_documents.attach_repaint_context(cc.egui_ctx.clone());
                        app.native_open_documents = Some(native_open_documents);
                        app.native_lifecycle = Some(
                            macos_lifecycle::NativeLifecycleController::install(
                                cc.egui_ctx.clone(),
                            )
                            .map_err(|_| {
                                "native macOS Quit handler installation failed; startup aborted"
                                    .to_owned()
                            })?,
                        );
                    }
                    #[cfg(target_os = "macos")]
                    if app.menu_policy.installs_native_macos() {
                        let availability = app.app_command_availability();
                        let dynamic_elements = app.dynamic_element_menu_projection();
                        let formatting = crate::chrome::formatting_menu::project_for_target(
                            &app.session,
                            app.active_editor_surface,
                            app.root_document_view == crate::app::RootDocumentView::BeatBoard,
                            app.script_note_body_owns_input(),
                        );
                        app.native_menu = Some(
                            macos_menu::NativeMenuController::install(
                                availability,
                                app.script_view_mode,
                                &dynamic_elements,
                                &formatting,
                                cc.egui_ctx.clone(),
                            )
                            .map_err(|error| {
                                format!(
                                    "native macOS menu installation failed; startup aborted rather than showing a menu-less or duplicate-accelerator UI: {error}"
                                )
                            })?,
                        );
                    }
                    Ok(app)
                })
                .map(|app| Box::new(app) as Box<dyn eframe::App>)
                .map_err(|error| error.into())
        }),
    )
}

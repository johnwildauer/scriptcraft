//! Native Save/Save As coordination and document identity projection.

use crate::app::ScriptCraftApp;
use crate::commands::{self, CommandInvocation};
use crate::documents::lifecycle::SaveOutcome;
use crate::views::title_page;
use eframe::egui;
use scriptcraft_commands::{Command, CommandOrigin, DocumentPath};
use scriptcraft_fdx as fdx;
use scriptcraft_layout::LayoutCache;
use scriptcraft_session::storage::{
    self as fdx_storage, FdxBaseline, FdxSaveMode, FdxSaveTarget, StdFdxStorageFileSystem,
};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub(crate) const UNTITLED_DOCUMENT_TITLE: &str = "Untitled Screenplay";

pub(crate) fn fresh_document_title_for_template(template_display_name: &str) -> String {
    if template_display_name.is_empty() {
        UNTITLED_DOCUMENT_TITLE.to_owned()
    } else {
        format!("Untitled {template_display_name}")
    }
}

pub(crate) fn fresh_document_title_for_builtin_template(
    template_id: fdx::BuiltinTemplateId,
) -> String {
    fresh_document_title_for_template(fdx::builtin_template_metadata(template_id).display_name)
}

/// Converts an optional Save As picker result into its typed save result.
/// Picker cancellation is not a dispatched save and is never reported as Saved.
fn save_picker_outcome<T>(
    selection: Option<T>,
    save: impl FnOnce(T) -> SaveOutcome,
) -> SaveOutcome {
    match selection {
        Some(selection) => save(selection),
        None => SaveOutcome::Cancelled,
    }
}

fn native_document_title(path: Option<&Path>, fresh_document_title: &str) -> String {
    path.and_then(Path::file_name)
        .and_then(std::ffi::OsStr::to_str)
        .filter(|file_name| !file_name.is_empty())
        .unwrap_or(fresh_document_title)
        .to_owned()
}

fn changed_native_document_title(
    current: &str,
    path: Option<&Path>,
    fresh_document_title: &str,
) -> Option<String> {
    let next = native_document_title(path, fresh_document_title);
    (next != current).then_some(next)
}

fn has_extension(path: &std::path::Path, expected: &str) -> bool {
    path.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

fn is_fdxt_source_path(path: &Path) -> bool {
    has_extension(path, "fdxt")
}

fn current_native_save_target<'a>(
    native_path: Option<&'a Path>,
    baseline: Option<&'a FdxBaseline>,
) -> Option<&'a Path> {
    let (Some(path), Some(baseline)) = (native_path, baseline) else {
        return None;
    };
    (baseline.path() == path).then_some(path)
}

impl ScriptCraftApp {
    /// Returns Saved only after the FDX storage transaction publishes; picker
    /// cancellation is Cancelled, and all rejected or failed paths are Failed.
    pub(crate) fn save_native(&mut self, ctx: &egui::Context) -> SaveOutcome {
        let Some(path) =
            current_native_save_target(self.native_path.as_deref(), self.fdx_baseline.as_ref())
                .map(Path::to_path_buf)
        else {
            // Untitled Save must return the actual picker/save result rather
            // than treating dispatch of Save As as successful publication. A
            // path without its matching baseline is not a writable Save target.
            return self.save_as_native(ctx);
        };
        self.save_native_at(&path)
    }

    fn save_native_at(&mut self, path: &std::path::Path) -> SaveOutcome {
        if has_extension(path, "json") {
            self.show_error(
                "LEGACY_JSON_SAVE_REJECTED: destination and current document unchanged",
            );
            return SaveOutcome::Failed;
        }

        if current_native_save_target(Some(path), self.fdx_baseline.as_ref()).is_none() {
            self.show_error(
                "FDX_SAVE_REQUIRES_BASELINE: use Save As; destination and document unchanged",
            );
            return SaveOutcome::Failed;
        }
        self.save_fdx_mode_at(path, FdxSaveMode::Save)
    }

    pub(crate) fn save_fdx_as_at(
        &mut self,
        path: &std::path::Path,
        overwrite: bool,
    ) -> SaveOutcome {
        if !has_extension(path, "fdx") {
            self.show_error(
                "SAVE_AS_EXTENSION_REJECTED: .fdx required; destination and document unchanged",
            );
            return SaveOutcome::Failed;
        }
        let mode = if overwrite {
            FdxSaveMode::SaveAsOverwrite(path.to_owned())
        } else {
            FdxSaveMode::SaveAs(path.to_owned())
        };
        self.save_fdx_mode_at(path, mode)
    }

    /// Save errors and preflight rejections map to Failed. A completed durable
    /// publication maps to Saved even when temporary cleanup only warns.
    fn save_fdx_mode_at(&mut self, path: &std::path::Path, mode: FdxSaveMode) -> SaveOutcome {
        if matches!(&mode, FdxSaveMode::Save) && is_fdxt_source_path(path) {
            self.show_error(
                "FDXT_SAVE_SOURCE_REJECTED: template source is not writable; destination and document unchanged",
            );
            return SaveOutcome::Failed;
        }
        if matches!(
            &mode,
            FdxSaveMode::SaveAs(_) | FdxSaveMode::SaveAsOverwrite(_)
        ) && !has_extension(path, "fdx")
        {
            self.show_error(
                "SAVE_AS_EXTENSION_REJECTED: .fdx required; destination and document unchanged",
            );
            return SaveOutcome::Failed;
        }
        if self.fdx_baseline.is_none()
            && self
                .native_path
                .as_deref()
                .is_some_and(|source_path| has_extension(source_path, "json"))
        {
            self.show_error(
                "FDX_SAVE_REFUSED_LEGACY_SOURCE: no FDX mapping; source, destination, and live document unchanged",
            );
            return SaveOutcome::Failed;
        }
        let mut target = self
            .fdx_baseline
            .clone()
            .map(FdxSaveTarget::from_baseline)
            .unwrap_or_else(FdxSaveTarget::new_unsaved);
        let before_save_project = self.session.project().clone();
        let gesture_compatibility = self
            .story_map_beat_interaction
            .capture_save_compatibility(&before_save_project, &self.beat_drag_coordinator);
        let active_before_save = self.active_body_dual_dialogue_group.clone();
        let text_state = self.root_text_state();
        match fdx_storage::save_session_with_view_state(
            &StdFdxStorageFileSystem,
            &mut self.session,
            &mut target,
            mode,
            self.latest_window_state
                .unwrap_or(fdx::WindowState::DEFAULT),
            text_state,
            self.invisibles,
            Self::fdx_display_mode_from_script_view_mode(self.script_view_mode),
            self.beat_board_view_state,
            self.story_map_view_state,
        ) {
            Ok(outcome) => {
                self.native_path = target.path().map(PathBuf::from);
                self.fdx_baseline = target.baseline().cloned();
                let rebased_active = active_before_save.and_then(|old_id| {
                    let new_id = scriptcraft_model::dual_dialogue::map_group_identity(
                        &before_save_project,
                        self.session.project(),
                        &old_id,
                    )?;
                    let focused_group = scriptcraft_model::dual_dialogue::group_at_element_index(
                        self.session.project(),
                        self.session.selection().focus.element,
                    )?;
                    (focused_group.id == new_id).then_some(new_id)
                });
                self.set_active_body_group(rebased_active);
                let primary_down = self.story_map_beat_interaction.last_primary_down();
                self.story_map_beat_interaction
                    .reconcile_after_successful_save(
                        gesture_compatibility,
                        self.session.project(),
                        self.session.project().layout_identity().clone(),
                        self.session.mutation_token(),
                        primary_down,
                        &mut self.beat_drag_coordinator,
                        &mut self.beat_interaction,
                    );
                // Save preflight always prepares and publishes complete derived
                // data. The session's pending-work state, not a revision marker,
                // keeps the timer from repeating that work.
                self.synchronize_cast_list_scheduler(Instant::now());
                self.invalidate_after_save_rebase();
                if outcome.temporary_cleanup_warning {
                    self.show_error(
                        "FDX_SAVE_CLEANUP_WARNING: save completed, but temporary-file cleanup failed; the document is saved",
                    );
                } else {
                    self.clear_error();
                }
                SaveOutcome::Saved
            }
            Err(error) => {
                self.show_fdx_save_error(error);
                SaveOutcome::Failed
            }
        }
    }

    fn root_text_state(&self) -> fdx::TextState {
        // The immediate title viewport temporarily swaps child-local renderer
        // state into the root fields. Persist the body's zoom in either phase.
        let body_zoom = if self.title_view_state_swapped {
            self.title_view.view.zoom_percent
        } else {
            self.view.zoom_percent
        };
        fdx::TextState {
            scaling: body_zoom.clamp(
                scriptcraft_fdx::MIN_TEXT_SCALING,
                scriptcraft_fdx::MAX_TEXT_SCALING,
            ),
            selection: self.session.selection(),
        }
    }

    fn invalidate_after_save_rebase(&mut self) {
        self.layout_cache = LayoutCache::default();
        self.title_layout_cache = LayoutCache::default();
        self.view.page_geometry.invalidate();
        self.view.rendered_revision = None;
        self.view.preferred_vertical_x = None;
        self.view.page_scale = None;
        self.view.effective_pixels_per_point = None;
        self.title_view.view.page_geometry.invalidate();
        self.title_view.view.rendered_revision = None;
        self.title_view.view.pending_zoom_anchor = None;
        self.title_view.view.preferred_vertical_x = None;
        self.title_view.view.page_scale = None;
        self.title_view.view.effective_pixels_per_point = None;
    }

    fn show_fdx_save_error(&mut self, error: fdx_storage::TransactionalSaveError) {
        self.show_error(format!(
            "FDX_SAVE_FAILED: {}; destination and live document unchanged",
            error
        ));
    }

    pub(crate) fn save_as_native(
        &mut self,
        #[cfg_attr(target_os = "macos", allow(unused_variables))] ctx: &egui::Context,
    ) -> SaveOutcome {
        #[cfg(target_os = "macos")]
        {
            use crate::platform::macos::macos_native_dialogs::{
                NativeFilePanelContinuation, NativeFilePanelRequest,
            };
            let result =
                self.native_operation_coordinator
                    .present_file_panel(NativeFilePanelRequest {
                        continuation: NativeFilePanelContinuation::SaveAs,
                        title: "Save As",
                        default_filename: "Untitled Screenplay.fdx",
                        allowed_extensions: &["fdx"],
                        include_title_page: false,
                    });
            return if result.is_ok() {
                SaveOutcome::Pending
            } else {
                self.show_error("SAVE_AS_PICKER_UNAVAILABLE: destination picker could not be presented; document unchanged");
                SaveOutcome::Failed
            };
        }
        #[cfg(not(target_os = "macos"))]
        {
            let picker_result = rfd::FileDialog::new()
                .add_filter("Final Draft document", &["fdx"])
                .set_file_name("Untitled Screenplay.fdx")
                .save_file();
            save_picker_outcome(picker_result, |path| {
                self.dispatch_save_as_path(&path, true, ctx)
            })
        }
    }

    /// Save As has a typed follow-up boundary so accepted picker destinations
    /// preserve the durable save result; path routing itself is not success.
    pub(crate) fn dispatch_save_as_path(
        &mut self,
        path: &std::path::Path,
        overwrite: bool,
        ctx: &egui::Context,
    ) -> SaveOutcome {
        let Some(path) = path.to_str().and_then(|path| DocumentPath::new(path).ok()) else {
            self.show_error("DOCUMENT_PATH_REJECTED: selected path is not valid UTF-8; active document unchanged");
            return SaveOutcome::Failed;
        };
        let result = self.dispatch_command(
            CommandInvocation::new(
                Command::FileSaveAs { path, overwrite },
                CommandOrigin::InternalFollowUp,
            ),
            ctx,
        );
        match result.outcome {
            commands::DesktopCommandOutcome::SaveCompleted(outcome) => outcome,
            // A non-save outcome is a dispatch failure, never evidence that the
            // destination was durably published.
            _ => SaveOutcome::Failed,
        }
    }

    pub(crate) fn sync_native_title(&mut self, ctx: &egui::Context) {
        if let Some(title) = changed_native_document_title(
            &self.native_title,
            self.native_path.as_deref(),
            &self.fresh_document_title,
        ) {
            commands::DesktopViewportEffects::title(ctx, title.clone());
            ctx.send_viewport_cmd_to(
                title_page::viewport_id(),
                egui::ViewportCommand::Title(title_page::native_title(&title)),
            );
            self.native_title = title;
        }
    }
}

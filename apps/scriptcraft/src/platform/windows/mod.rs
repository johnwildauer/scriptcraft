pub(crate) mod windows_pdf_dialog;
pub(crate) mod windows_print;
pub(crate) mod windows_script_note_viewports;
pub(crate) mod windows_spelling;
pub(crate) mod windows_unsaved_changes_prompt;
pub(crate) mod windows_work_area;

pub(super) fn wide_null_terminated(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

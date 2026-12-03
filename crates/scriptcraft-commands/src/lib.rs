#![forbid(unsafe_code)]

mod values;
pub use values::{
    Appearance, BeatCardContentValue, BeatCardIdValue, BeatNavigationValue, BeatPointValue,
    BeatRectValue, BeatSelectionValue, BeatTextEditValue, BeatTextFieldValue,
    BeatTextPositionValue, BodyFragmentValue, BuiltinTemplateValue,
    DialogueContinuationSettingsSetValue, DialogueContinuationSettingsValue, EditorSurface,
    ElementDefinitionsSetValue, ElementTypeValue, HorizontalDirection, IgnoredWordValue,
    ImportResolution, InlineColorValue, InlineFontValue, InlineSizeValue,
    InvalidDialogueContinuationSettingsValue, InvalidIgnoredWordValue, InvalidScriptNoteTimestamp,
    InvalidSmartTypeAcceptance, InvalidStoryMapLaneId, LineEdge, MacroSettingsSetValue,
    MacroSlotValue, ParagraphAlignmentValue, ParagraphFormattingPatchValue, ParagraphLeadingValue,
    ParagraphSpacingValue, PdfExportOptions, PointerPhase, RunFormattingPatchValue,
    ScriptNoteColorValue, ScriptNoteCreateValue, ScriptNoteFieldValue, ScriptNoteIdValue,
    ScriptNoteNavigationValue, ScriptNotePresentValue, ScriptNotePropertiesValue,
    ScriptNoteSelectionValue, ScriptNoteTextEditValue, ScriptNoteTextOperationValue,
    ScriptNoteTextPositionValue, ScriptNoteTimestampValue, ScriptViewMode,
    SmartTypeAcceptanceValue, SmartTypeCategoryValue, SmartTypeOwnerIdValue, SpaceBeforeLines,
    SprintTimerMode, StoryMapLaneIdValue, StoryMapLengthEighthsValue, StoryMapStartEighthsValue,
    StoryMapTargetPagesValue, TitleTextStyle, VerticalDirection, MAX_SCRIPT_NOTE_TEXT_BYTES,
    MAX_SCRIPT_NOTE_TYPE_BYTES,
};

mod conversions;
pub use conversions::{
    beat_navigation_to_core, beat_selection_to_core, beat_text_edit_to_core, builtin_template_id,
    builtin_template_value, pointer_selection, script_note_navigation_to_core,
    script_note_selection_to_core, script_note_text_operation_to_core, story_map_placement_to_core,
    DiagnosticMessage, DocumentPath, InvalidDiagnosticMessage, InvalidDocumentPath,
    InvalidZoomFactor, InvalidZoomPercent, Position, PositionError, Selection, SelectionError,
    ZoomFactor, ZoomPercent, MAX_DIAGNOSTIC_MESSAGE_BYTES,
};

mod command;
pub use command::{Command, CommandId, CommandOrigin};

pub mod executor;
pub use executor::{
    execute_editor_command, execute_editor_command_on_surface, CommandOutcome, CommandRejection,
    UnavailableReason,
};

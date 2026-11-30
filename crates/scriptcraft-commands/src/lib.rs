//! UI-independent command vocabulary, versioned wire envelope, and headless editor executor.
//!
//! The crate contains no desktop state. Its semantic editor executor operates
//! on the real session EditingSession; other commands remain descriptions for host
//! adapters. Serde's data model is the serialization boundary so hosts may
//! select a concrete transport format without coupling this crate to a codec.

#![forbid(unsafe_code)]

mod values;
pub use values::{
    Appearance, BuiltinTemplateValue, EditorSurface, ElementTypeValue, HorizontalDirection,
    ImportResolution, LineEdge, ParagraphAlignmentValue, PdfExportOptions, PointerPhase,
    ScriptViewMode, SprintTimerMode, TitleTextStyle, VerticalDirection, InlineFontValue,
    InlineSizeValue, InlineColorValue, RunFormattingPatchValue, ParagraphSpacingValue,
    ParagraphLeadingValue, SpaceBeforeLines, ParagraphFormattingPatchValue,
    BeatCardIdValue, BeatPointValue, BeatRectValue, BeatSelectionValue, BeatTextFieldValue,
    BeatTextPositionValue, BeatTextEditValue, BeatNavigationValue,
    StoryMapLaneIdValue, StoryMapStartEighthsValue, StoryMapLengthEighthsValue,
    StoryMapTargetPagesValue,
    InvalidStoryMapLaneId,
    ScriptNoteIdValue, ScriptNoteColorValue, ScriptNoteTimestampValue,
    ScriptNoteCreateValue, ScriptNotePropertiesValue, ScriptNoteTextPositionValue,
    ScriptNoteFieldValue, ScriptNoteSelectionValue, ScriptNoteTextOperationValue,
    ScriptNoteTextEditValue, ScriptNoteNavigationValue, ScriptNotePresentValue,
    InvalidScriptNoteTimestamp, MAX_SCRIPT_NOTE_TYPE_BYTES, MAX_SCRIPT_NOTE_TEXT_BYTES,
    SmartTypeCategoryValue, SmartTypeOwnerIdValue, SmartTypeAcceptanceValue,
    DialogueContinuationSettingsValue, DialogueContinuationSettingsSetValue,
    InvalidDialogueContinuationSettingsValue,
    InvalidSmartTypeAcceptance,
    IgnoredWordValue, InvalidIgnoredWordValue,
};

mod conversions;
pub use conversions::{
    builtin_template_id, builtin_template_value, beat_selection_to_core, beat_selection_from_core,
    beat_text_edit_to_core, beat_navigation_to_core, pointer_selection, DiagnosticMessage,
    script_note_selection_to_core, script_note_text_operation_to_core,
    script_note_navigation_to_core,
    story_map_placement_to_core,
    DocumentPath, InvalidDiagnosticMessage, InvalidDocumentPath, InvalidZoomFactor,
    InvalidZoomPercent, Position, PositionError, Selection, SelectionError, ZoomFactor,
    ZoomPercent, MAX_DIAGNOSTIC_MESSAGE_BYTES,
};

mod command;
pub use command::{Command, CommandId, HostEffectDescription, UnknownCommandId};

mod wire;
pub use wire::{
    CommandEnvelope, CommandOrigin, EnvelopeError, COMMAND_WIRE_VERSION, COMMAND_WIRE_VERSION_1,
};

mod catalog;
pub use catalog::{
    descriptor_for, validate_descriptor_catalog, AvailabilityPolicy, CatalogError,
    CommandDescriptor, COMMAND_DESCRIPTORS,
};

pub mod executor;
pub use executor::{
    execute_editor_command, execute_editor_command_on_surface, CommandOutcome, CommandRejection,
    UnavailableReason,
};

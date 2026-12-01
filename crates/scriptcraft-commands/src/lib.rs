//! UI-independent command vocabulary, versioned wire envelope, and headless editor executor.
//!
//! The crate contains no desktop state. Its semantic editor executor operates
//! on the real session EditingSession; other commands remain descriptions for host
//! adapters. Serde's data model is the serialization boundary so hosts may
//! select a concrete transport format without coupling this crate to a codec.

#![forbid(unsafe_code)]

mod values;
pub use values::{
    Appearance, BeatCardIdValue, BeatNavigationValue, BeatPointValue, BeatRectValue,
    BeatSelectionValue, BeatTextEditValue, BeatTextFieldValue, BeatTextPositionValue,
    BuiltinTemplateValue, DialogueContinuationSettingsSetValue, DialogueContinuationSettingsValue,
    EditorSurface, ElementTypeValue, HorizontalDirection, IgnoredWordValue, ImportResolution,
    InlineColorValue, InlineFontValue, InlineSizeValue, InvalidDialogueContinuationSettingsValue,
    InvalidIgnoredWordValue, InvalidScriptNoteTimestamp, InvalidSmartTypeAcceptance,
    InvalidStoryMapLaneId, LineEdge, ParagraphAlignmentValue, ParagraphFormattingPatchValue,
    ParagraphLeadingValue, ParagraphSpacingValue, PdfExportOptions, PointerPhase,
    RunFormattingPatchValue, ScriptNoteColorValue, ScriptNoteCreateValue, ScriptNoteFieldValue,
    ScriptNoteIdValue, ScriptNoteNavigationValue, ScriptNotePresentValue,
    ScriptNotePropertiesValue, ScriptNoteSelectionValue, ScriptNoteTextEditValue,
    ScriptNoteTextOperationValue, ScriptNoteTextPositionValue, ScriptNoteTimestampValue,
    ScriptViewMode, SmartTypeAcceptanceValue, SmartTypeCategoryValue, SmartTypeOwnerIdValue,
    SpaceBeforeLines, SprintTimerMode, StoryMapLaneIdValue, StoryMapLengthEighthsValue,
    StoryMapStartEighthsValue, StoryMapTargetPagesValue, TitleTextStyle, VerticalDirection,
    MAX_SCRIPT_NOTE_TEXT_BYTES, MAX_SCRIPT_NOTE_TYPE_BYTES,
};

mod conversions;
pub use conversions::{
    beat_navigation_to_core, beat_selection_from_core, beat_selection_to_core,
    beat_text_edit_to_core, builtin_template_id, builtin_template_value, pointer_selection,
    script_note_navigation_to_core, script_note_selection_to_core,
    script_note_text_operation_to_core, story_map_placement_to_core, DiagnosticMessage,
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

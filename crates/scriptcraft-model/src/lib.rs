#![forbid(unsafe_code)]
#![deny(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

//! Canonical screenplay values shared by document and codec packages.

pub mod beat_board;
pub mod body_offsets;
pub mod cast_list;
pub mod cue_heading_parser;
pub mod dialogue_continuation;
pub mod dialogue_alts;
pub mod dual_dialogue;
pub mod element;
pub mod element_definition;
pub mod element_definitions;
pub mod element_semantics;
pub mod element_type;
pub mod error;
pub mod formatted_text;
pub mod formatting;
pub mod identity;
pub mod layout_inputs;
pub mod paragraph_id;
pub mod position;
pub mod preservation;
pub mod project;
pub mod scene_metadata;
pub mod script_notes;
pub mod speech_relationship;
pub mod smart_type;
pub mod smart_type_components;
pub mod spelling;
pub mod story_map;
pub mod title_page;
pub mod typography;
pub mod validation;

pub use beat_board::{
    BeatBoard, BeatCard, BeatParagraph, BeatPoint, BeatRect, BoardFixed, BOARD_SNAP_INCREMENT,
    DEFAULT_BOARD_HEIGHT, DEFAULT_BOARD_WIDTH, DEFAULT_CARD_HEIGHT, DEFAULT_CARD_WIDTH,
    MAX_BOARD_DIMENSION, MAX_CARD_HEIGHT, MAX_CARD_WIDTH, MIN_CARD_HEIGHT, MIN_CARD_WIDTH,
};
pub use cue_heading_parser::{
    parse_cue_identity, parse_scene_heading, parse_scene_heading_with_values, CueIdentity,
    ParserLimit, SceneHeadingComponents, SceneHeadingParse, MAX_PARSER_INPUT_BYTES,
    MAX_PARSER_LIST_BYTES, MAX_PARSER_LIST_ENTRIES,
};
pub use body_offsets::{
    flat_document_len, flat_offset_to_position, paragraph_flat_start, position_to_flat_offset,
    selection_to_flat_offsets,
};
pub use dual_dialogue::DualDialogueError;
pub use dialogue_continuation::{
    DialogueContinuationSettings, DialogueContinuationSourceSupport, DialogueMarkerTypography,
    DialogueMarkerValueStatus, MAX_DIALOGUE_MARKER_FONT_BYTES, MAX_DIALOGUE_MARKER_STYLE_BYTES,
    MAX_DIALOGUE_MARKER_TEXT_BYTES,
};
pub use dialogue_alts::{
    DialogueAltAddIds, DialogueAltDirection, DialogueAltEdit, DialogueAltError, DialogueAltId,
    DialogueAltIdParseError, DialogueAlternative, DialogueAlternatives,
};
pub use element::{
    BodyOwner, RunAttribute, ScreenplayElement, SourceFormat, SourceProvenance, SourceSection,
    TextRun,
};
pub use element_definition::{
    ElementBehavior, ElementDefinition, ElementFontSpec, ElementOutline, ElementParagraphSpec,
    SemanticCapabilities, MAX_ELEMENT_DEFINITION_STRING_BYTES,
};
pub use element_definitions::{DocumentElementDefinitions, MAX_DOCUMENT_ELEMENT_DEFINITIONS};
pub use element_semantics::{BehaviorTargetResolution, ElementSemantics, ParagraphBehaviorKey};
pub use element_type::{ElementTypeKey, MAX_ELEMENT_TYPE_KEY_BYTES};
pub use error::ModelError;
pub use formatting::{ParagraphFormattingPatch, ParagraphLeading, ParagraphSpacing};
pub use identity::{StableId, StableIdAllocator};
pub use layout_inputs::{DocumentLeading, DocumentPageLayout, LayoutInputs, PageLayoutInputs};
pub use position::{Position, Selection};
pub use project::Project;
pub use script_notes::{
    ScriptNote, ScriptNoteIdentity, ScriptNoteParagraph, ScriptNoteRange, ScriptNotes,
    DEFAULT_SCRIPT_NOTE_COLOR_RAW,
};
pub use speech_relationship::{
    derive_speech_relationships, unchanged_speech_scenes,
    AutomaticCharacterContinuation, SpeechGroup, SpeechRelationshipProjection,
    SpeechRelationshipProjectionError,
};
pub use smart_type::{
    SmartTypeAvailability, SmartTypeCategory, SmartTypeIdentity, SmartTypeList, SmartTypeSettings,
    SmartTypeSuppression, SmartTypeSuppressionAvailability, MAX_SMARTTYPE_ENTRIES_PER_CATEGORY,
    MAX_SMARTTYPE_ENTRY_BYTES, MAX_SMARTTYPE_IDENTITY_BYTES,
    MAX_SMARTTYPE_SEPARATOR_BYTES, MAX_SMARTTYPE_SUPPRESSED_IDENTITIES_PER_CATEGORY,
    MAX_SMARTTYPE_SUPPRESSION_TEXT_BYTES, MAX_SMARTTYPE_TEXT_BYTES, SMARTTYPE_CATEGORY_COUNT,
};
pub use smart_type_components::{
    classify_smart_type_heading, smart_type_completion_component,
    smart_type_location_candidate, SmartTypeComponent, SmartTypeComponentError,
    SmartTypeHeadingContext, SmartTypeHeadingKind, SmartTypeLocationCandidate,
    SmartTypeSeparatorProgress,
};
pub use spelling::{
    spelling_token_ranges, validate_added_ignored_word, validate_imported_ignored_word,
    IgnoredWordIdentity, IgnoredWords, IgnoredWordsAvailability, MAX_IGNORED_WORD_BYTES,
    MAX_IGNORED_WORD_IDENTITIES, MAX_IGNORED_WORD_TOTAL_BYTES,
};
pub use story_map::{
    StoryMap, StoryMapLane, StoryMapPlacement, DEFAULT_STORY_MAP_TARGET_PAGES,
    MAX_STORY_MAP_LANES, MAX_STORY_MAP_STRING_BYTES, MAX_STORY_MAP_TARGET_PAGES,
    STORY_MAP_EIGHTHS_PER_PAGE,
};
pub use title_page::{TitlePageAlignment, TitlePageParagraph, TitlePageParagraphFormatting};
pub use typography::{
    DocumentFontEnvironment, EffectiveTextColor, EffectiveTextStyle, FaceStyle, FontResolutionKind,
    RequestedFontResolution, ResolvedDecorationMetrics, ResolvedFaceMetrics, ResolvedFontFace,
    ResolvedFontId, ResolvedFontSourceKind, ScalarAdvance, ScaledDecorationGeometry,
};
pub use validation::{validate_layout_inputs, MAX_ELEMENTS};

pub const MAX_TEXT_BYTES: usize = 262_144;

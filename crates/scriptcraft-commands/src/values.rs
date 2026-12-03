use scriptcraft_model::{
    element_type::ElementTypeKey,
    formatted_text::{InlineColor, InlineFont, InlineSize, RunStyle},
    formatting::{
        ParagraphAlignment, ParagraphFormattingPatch, ParagraphLeading, ParagraphSpacing,
    },
    ModelError,
};
use std::sync::Arc;

/// Bounded, validated spelling value used by document ignore commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredWordValue(String);

impl IgnoredWordValue {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidIgnoredWordValue> {
        let value = value.into();
        scriptcraft_model::validate_added_ignored_word(&value)
            .map(Self)
            .map_err(|_| InvalidIgnoredWordValue)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidIgnoredWordValue;

impl std::fmt::Display for InvalidIgnoredWordValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ignored word must be one bounded XML-safe spelling token")
    }
}

impl std::error::Error for InvalidIgnoredWordValue {}

/// Closed command-boundary representation of a SmartType category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartTypeCategoryValue {
    Characters,
    Extensions,
    SceneIntros,
    Locations,
    Times,
    Transitions,
}

impl SmartTypeCategoryValue {
    pub const fn as_core(self) -> scriptcraft_model::SmartTypeCategory {
        match self {
            Self::Characters => scriptcraft_model::SmartTypeCategory::Characters,
            Self::Extensions => scriptcraft_model::SmartTypeCategory::Extensions,
            Self::SceneIntros => scriptcraft_model::SmartTypeCategory::SceneIntros,
            Self::Locations => scriptcraft_model::SmartTypeCategory::Locations,
            Self::Times => scriptcraft_model::SmartTypeCategory::Times,
            Self::Transitions => scriptcraft_model::SmartTypeCategory::Transitions,
        }
    }

    pub const fn from_core(value: scriptcraft_model::SmartTypeCategory) -> Self {
        match value {
            scriptcraft_model::SmartTypeCategory::Characters => Self::Characters,
            scriptcraft_model::SmartTypeCategory::Extensions => Self::Extensions,
            scriptcraft_model::SmartTypeCategory::SceneIntros => Self::SceneIntros,
            scriptcraft_model::SmartTypeCategory::Locations => Self::Locations,
            scriptcraft_model::SmartTypeCategory::Times => Self::Times,
            scriptcraft_model::SmartTypeCategory::Transitions => Self::Transitions,
        }
    }
}

/// Stable Body-owner identity accepted by a SmartType completion command.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SmartTypeOwnerIdValue(scriptcraft_model::StableId);

impl SmartTypeOwnerIdValue {
    pub fn new(value: impl Into<String>) -> Result<Self, scriptcraft_model::ModelError> {
        scriptcraft_model::StableId::new(value).map(Self)
    }

    pub fn from_core(value: scriptcraft_model::StableId) -> Self {
        Self(value)
    }

    pub fn as_core(&self) -> &scriptcraft_model::StableId {
        &self.0
    }
}

/// Strict, bounded semantic evidence carried by `editor.smarttype.accept`.
/// The host supplies the clone-stable identity at execution; it is never put on
/// the wire or represented by a GUI pointer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeAcceptanceValue {
    expected_mutation_token: u64,
    expected_projection_generation: u64,
    expected_owner_id: SmartTypeOwnerIdValue,
    expected_owner_text: String,
    expected_caret_offset: u32,
    component_start: u32,
    component_end: u32,
    category: SmartTypeCategoryValue,
    selected_item: String,
}

impl SmartTypeAcceptanceValue {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        expected_mutation_token: u64,
        expected_projection_generation: u64,
        expected_owner_id: SmartTypeOwnerIdValue,
        expected_owner_text: String,
        expected_caret_offset: u32,
        component_start: u32,
        component_end: u32,
        category: SmartTypeCategoryValue,
        selected_item: String,
    ) -> Result<Self, InvalidSmartTypeAcceptance> {
        let value = Self {
            expected_mutation_token,
            expected_projection_generation,
            expected_owner_id,
            expected_owner_text,
            expected_caret_offset,
            component_start,
            component_end,
            category,
            selected_item,
        };
        if value.expected_owner_text.len() > scriptcraft_model::MAX_TEXT_BYTES
            || value.selected_item.len() > scriptcraft_model::MAX_SMARTTYPE_ENTRY_BYTES
            || value
                .expected_owner_text
                .chars()
                .any(|character| matches!(character, '\n' | '\r'))
            || value
                .selected_item
                .chars()
                .any(|character| matches!(character, '\n' | '\r'))
            || value.component_start > value.component_end
            || value.component_end != value.expected_caret_offset
            || value.expected_caret_offset as usize > value.expected_owner_text.len()
            || !value
                .expected_owner_text
                .is_char_boundary(value.component_start as usize)
            || !value
                .expected_owner_text
                .is_char_boundary(value.component_end as usize)
        {
            return Err(InvalidSmartTypeAcceptance);
        }
        Ok(value)
    }

    pub const fn category(&self) -> SmartTypeCategoryValue {
        self.category
    }
    pub fn selected_item(&self) -> &str {
        &self.selected_item
    }

    pub fn to_session_request(
        &self,
        document_identity: Arc<()>,
    ) -> Result<
        scriptcraft_session::editing::SmartTypeAcceptanceRequest,
        scriptcraft_session::editing::EditError,
    > {
        scriptcraft_session::editing::SmartTypeAcceptanceRequest::new(
            document_identity,
            self.expected_mutation_token,
            self.expected_projection_generation,
            self.expected_owner_id.as_core().clone(),
            self.expected_owner_text.clone(),
            self.expected_caret_offset as usize,
            self.component_start as usize..self.component_end as usize,
            self.category.as_core(),
            self.selected_item.clone(),
        )
    }

    pub fn validate_for_project(&self, project: &scriptcraft_model::Project) -> bool {
        let mut owners = project
            .elements
            .iter()
            .filter(|owner| &owner.id == self.expected_owner_id.as_core());
        owners
            .next()
            .is_some_and(|owner| owner.text == self.expected_owner_text)
            && owners.next().is_none()
    }
}

/// Bounded complete value for the five editable dialogue-continuation fields.
/// Marker typography is intentionally absent and remains Project-owned/read-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueContinuationSettingsValue {
    automatic_character_continueds: bool,
    bottom_of_page: bool,
    top_of_next: bool,
    dialogue_bottom: String,
    dialogue_top: String,
}

impl DialogueContinuationSettingsValue {
    pub fn new(
        automatic_character_continueds: bool,
        bottom_of_page: bool,
        top_of_next: bool,
        dialogue_bottom: String,
        dialogue_top: String,
    ) -> Result<Self, InvalidDialogueContinuationSettingsValue> {
        let value = Self {
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom,
            dialogue_top,
        };
        value.validate()?;
        Ok(value)
    }

    pub fn from_core(value: &scriptcraft_model::DialogueContinuationSettings) -> Self {
        Self {
            automatic_character_continueds: value.automatic_character_continueds(),
            bottom_of_page: value.bottom_of_page(),
            top_of_next: value.top_of_next(),
            dialogue_bottom: value.dialogue_bottom().to_owned(),
            dialogue_top: value.dialogue_top().to_owned(),
        }
    }

    pub const fn automatic_character_continueds(&self) -> bool {
        self.automatic_character_continueds
    }
    pub const fn bottom_of_page(&self) -> bool {
        self.bottom_of_page
    }
    pub const fn top_of_next(&self) -> bool {
        self.top_of_next
    }
    pub fn dialogue_bottom(&self) -> &str {
        &self.dialogue_bottom
    }
    pub fn dialogue_top(&self) -> &str {
        &self.dialogue_top
    }

    pub fn validate(&self) -> Result<(), InvalidDialogueContinuationSettingsValue> {
        scriptcraft_model::DialogueContinuationSettings::new(
            self.automatic_character_continueds,
            self.bottom_of_page,
            self.top_of_next,
            self.dialogue_bottom.clone(),
            self.dialogue_top.clone(),
            scriptcraft_model::DialogueMarkerTypography::default(),
        )
        .map(|_| ())
        .map_err(|_| InvalidDialogueContinuationSettingsValue)
    }

    fn to_session_values(
        &self,
    ) -> Result<
        scriptcraft_session::editing::DialogueContinuationSettingsValues,
        scriptcraft_model::ModelError,
    > {
        scriptcraft_session::editing::DialogueContinuationSettingsValues::new(
            self.automatic_character_continueds,
            self.bottom_of_page,
            self.top_of_next,
            self.dialogue_bottom.clone(),
            self.dialogue_top.clone(),
        )
    }
}

/// Expected settings plus a complete replacement, so stale drafts cannot apply
/// over a newer settings value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueContinuationSettingsSetValue {
    expected: DialogueContinuationSettingsValue,
    updated: DialogueContinuationSettingsValue,
}

impl DialogueContinuationSettingsSetValue {
    pub fn new(
        expected: DialogueContinuationSettingsValue,
        updated: DialogueContinuationSettingsValue,
    ) -> Self {
        Self { expected, updated }
    }

    pub fn expected(&self) -> &DialogueContinuationSettingsValue {
        &self.expected
    }
    pub fn updated(&self) -> &DialogueContinuationSettingsValue {
        &self.updated
    }

    pub fn validate_for_project(&self, project: &scriptcraft_model::Project) -> bool {
        self.expected
            == DialogueContinuationSettingsValue::from_core(project.dialogue_continuation())
    }

    pub fn to_session_request(
        &self,
        document_identity: Arc<()>,
    ) -> Result<
        scriptcraft_session::editing::DialogueContinuationSettingsRequest,
        scriptcraft_model::ModelError,
    > {
        Ok(
            scriptcraft_session::editing::DialogueContinuationSettingsRequest::new(
                document_identity,
                self.expected.to_session_values()?,
                self.updated.to_session_values()?,
            ),
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementDefinitionsSetValue {
    expected: Vec<scriptcraft_model::ElementDefinition>,
    updated: Vec<scriptcraft_model::ElementDefinition>,
    remappings: Vec<scriptcraft_session::editing::ElementTypeRemapping>,
}

impl ElementDefinitionsSetValue {
    pub fn new(
        expected: Vec<scriptcraft_model::ElementDefinition>,
        updated: Vec<scriptcraft_model::ElementDefinition>,
        remappings: Vec<scriptcraft_session::editing::ElementTypeRemapping>,
    ) -> Self {
        Self {
            expected,
            updated,
            remappings,
        }
    }

    pub fn expected(&self) -> &[scriptcraft_model::ElementDefinition] {
        &self.expected
    }

    pub fn updated(&self) -> &[scriptcraft_model::ElementDefinition] {
        &self.updated
    }

    pub fn remappings(&self) -> &[scriptcraft_session::editing::ElementTypeRemapping] {
        &self.remappings
    }

    pub fn validate_for_project(&self, project: &scriptcraft_model::Project) -> bool {
        project
            .element_definitions()
            .iter()
            .eq(self.expected.iter())
            && self
                .updated
                .iter()
                .all(|definition| definition.validate().is_ok())
    }

    pub fn to_session_request(
        &self,
        document_identity: Arc<()>,
    ) -> scriptcraft_session::editing::ElementDefinitionsRequest {
        scriptcraft_session::editing::ElementDefinitionsRequest::new(
            document_identity,
            self.expected.clone(),
            self.updated.clone(),
            self.remappings.clone(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MacroSlotValue(u8);

impl MacroSlotValue {
    pub const fn new(value: u8) -> Option<Self> {
        if (value as usize) < scriptcraft_model::MACRO_SLOT_COUNT {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroSettingsSetValue {
    expected: scriptcraft_model::MacroSettings,
    updated: scriptcraft_model::MacroSettings,
}

impl MacroSettingsSetValue {
    pub fn new(
        expected: scriptcraft_model::MacroSettings,
        updated: scriptcraft_model::MacroSettings,
    ) -> Self {
        Self { expected, updated }
    }

    pub fn expected(&self) -> &scriptcraft_model::MacroSettings {
        &self.expected
    }

    pub fn updated(&self) -> &scriptcraft_model::MacroSettings {
        &self.updated
    }

    pub fn validate_for_project(&self, project: &scriptcraft_model::Project) -> bool {
        self.expected == *project.macros()
    }

    pub fn to_session_request(
        &self,
        document_identity: Arc<()>,
    ) -> scriptcraft_session::editing::MacroSettingsRequest {
        scriptcraft_session::editing::MacroSettingsRequest::new(
            document_identity,
            self.expected.clone(),
            self.updated.clone(),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDialogueContinuationSettingsValue;

impl std::fmt::Display for InvalidDialogueContinuationSettingsValue {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("dialogue continuation settings value is invalid or exceeds its bound")
    }
}

impl std::error::Error for InvalidDialogueContinuationSettingsValue {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidSmartTypeAcceptance;

impl std::fmt::Display for InvalidSmartTypeAcceptance {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SmartType acceptance evidence is outside its bounds")
    }
}

impl std::error::Error for InvalidSmartTypeAcceptance {}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BeatCardIdValue(scriptcraft_model::StableId);
impl BeatCardIdValue {
    pub fn new(value: impl Into<String>) -> Result<Self, ModelError> {
        scriptcraft_model::StableId::new(value).map(Self)
    }
    pub fn from_core(value: scriptcraft_model::StableId) -> Self {
        Self(value)
    }
    pub fn as_core(&self) -> &scriptcraft_model::StableId {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatCardContentValue(Box<scriptcraft_model::BeatCard>);
impl BeatCardContentValue {
    pub fn from_core(value: scriptcraft_model::BeatCard) -> Self {
        Self(Box::new(value))
    }
    pub fn as_core(&self) -> &scriptcraft_model::BeatCard {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyFragmentValue(Box<scriptcraft_session::editing::BodyFragment>);
impl BodyFragmentValue {
    pub fn from_core(value: scriptcraft_session::editing::BodyFragment) -> Self {
        Self(Box::new(value))
    }
    pub fn as_core(&self) -> &scriptcraft_session::editing::BodyFragment {
        &self.0
    }
}

/// Durable Story Map lane identity accepted by the command boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StoryMapLaneIdValue(String);

impl StoryMapLaneIdValue {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidStoryMapLaneId> {
        let value = value.into();
        if value.is_empty()
            || value.len() > scriptcraft_model::MAX_STORY_MAP_STRING_BYTES
            || !value.chars().all(is_xml_compatible_story_map_character)
        {
            return Err(InvalidStoryMapLaneId);
        }
        Ok(Self(value))
    }

    pub fn from_core(value: &str) -> Result<Self, InvalidStoryMapLaneId> {
        Self::new(value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidStoryMapLaneId;

impl std::fmt::Display for InvalidStoryMapLaneId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Story Map lane ID must be nonempty, bounded, and XML-compatible")
    }
}

impl std::error::Error for InvalidStoryMapLaneId {}

fn is_xml_compatible_story_map_character(character: char) -> bool {
    matches!(character, '\u{9}' | '\u{A}' | '\u{D}')
        || ('\u{20}'..='\u{D7FF}').contains(&character)
        || ('\u{E000}'..='\u{FFFD}').contains(&character)
        || ('\u{10000}'..='\u{10FFFF}').contains(&character)
}

const MAX_STORY_MAP_COMMAND_EIGHTHS: u32 = (scriptcraft_model::MAX_STORY_MAP_TARGET_PAGES as u64
    * scriptcraft_model::STORY_MAP_EIGHTHS_PER_PAGE)
    as u32;

/// Nonnegative, target-bounded primary start position in exact eighths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryMapStartEighthsValue(u32);

impl StoryMapStartEighthsValue {
    pub const fn new(value: u32) -> Option<Self> {
        if value <= MAX_STORY_MAP_COMMAND_EIGHTHS {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Positive, target-bounded primary length in exact eighths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryMapLengthEighthsValue(u32);

impl StoryMapLengthEighthsValue {
    pub const fn new(value: u32) -> Option<Self> {
        if value > 0 && value <= MAX_STORY_MAP_COMMAND_EIGHTHS {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Positive whole-page Story Map target bounded by the model's supported maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoryMapTargetPagesValue(u32);

impl StoryMapTargetPagesValue {
    pub const fn new(value: u32) -> Option<Self> {
        if value > 0 && value <= scriptcraft_model::MAX_STORY_MAP_TARGET_PAGES {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Stable ScriptNote identity accepted by the command wire format.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScriptNoteIdValue(scriptcraft_model::StableId);

impl ScriptNoteIdValue {
    pub fn new(value: impl Into<String>) -> Result<Self, ModelError> {
        scriptcraft_model::StableId::new(value).map(Self)
    }

    pub fn from_core(value: scriptcraft_model::StableId) -> Self {
        Self(value)
    }
    pub fn as_core(&self) -> &scriptcraft_model::StableId {
        &self.0
    }
}

/// ScriptNote property colors, plus the wire-only theme-default sentinel.
/// White and ElementDefault remain intentionally excluded from explicit colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptNoteColorValue {
    Black,
    Pink,
    Red,
    Orange,
    Yellow,
    Olive,
    Green,
    Mint,
    Blue,
    Violet,
    Purple,
    Brown,
    Gray,
    ThemeDefault,
}

impl ScriptNoteColorValue {
    pub const fn as_core(self) -> Option<InlineColor> {
        match self {
            Self::Black => Some(InlineColor::Black),
            Self::Pink => Some(InlineColor::Pink),
            Self::Red => Some(InlineColor::Red),
            Self::Orange => Some(InlineColor::Orange),
            Self::Yellow => Some(InlineColor::Yellow),
            Self::Olive => Some(InlineColor::Olive),
            Self::Green => Some(InlineColor::Green),
            Self::Mint => Some(InlineColor::Mint),
            Self::Blue => Some(InlineColor::Blue),
            Self::Violet => Some(InlineColor::Violet),
            Self::Purple => Some(InlineColor::Purple),
            Self::Brown => Some(InlineColor::Brown),
            Self::Gray => Some(InlineColor::Gray),
            Self::ThemeDefault => None,
        }
    }

    pub const fn from_core(color: InlineColor) -> Option<Self> {
        match color {
            InlineColor::Black => Some(Self::Black),
            InlineColor::Pink => Some(Self::Pink),
            InlineColor::Red => Some(Self::Red),
            InlineColor::Orange => Some(Self::Orange),
            InlineColor::Yellow => Some(Self::Yellow),
            InlineColor::Olive => Some(Self::Olive),
            InlineColor::Green => Some(Self::Green),
            InlineColor::Mint => Some(Self::Mint),
            InlineColor::Blue => Some(Self::Blue),
            InlineColor::Violet => Some(Self::Violet),
            InlineColor::Purple => Some(Self::Purple),
            InlineColor::Brown => Some(Self::Brown),
            InlineColor::Gray => Some(Self::Gray),
            InlineColor::White => None,
        }
    }
}

/// Maximum Type string accepted at the command boundary.
pub const MAX_SCRIPT_NOTE_TYPE_BYTES: usize = 1024;
/// Maximum text payload accepted by a single ScriptNote text command.
pub const MAX_SCRIPT_NOTE_TEXT_BYTES: usize = 1_048_576;

fn validate_script_note_type(value: Option<String>) -> Result<Option<String>, &'static str> {
    if let Some(value) = &value {
        if value.is_empty()
            || value.len() > MAX_SCRIPT_NOTE_TYPE_BYTES
            || value.chars().any(char::is_control)
        {
            return Err(
                "ScriptNote Type must be nonempty, bounded, and contain no control characters",
            );
        }
    }
    Ok(value)
}

/// A bounded local-wall-clock timestamp in YYYYMMDDTHHMMSS form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNoteTimestampValue(String);

impl ScriptNoteTimestampValue {
    pub fn new(value: impl Into<String>) -> Result<Self, InvalidScriptNoteTimestamp> {
        let value = value.into();
        let bytes = value.as_bytes();
        let digits = |range: std::ops::Range<usize>| -> Option<u32> {
            bytes.get(range)?.iter().try_fold(0_u32, |number, byte| {
                byte.is_ascii_digit()
                    .then(|| number * 10 + u32::from(*byte - b'0'))
            })
        };
        let valid = bytes.len() == 15
            && bytes.get(8) == Some(&b'T')
            && bytes
                .iter()
                .enumerate()
                .all(|(index, byte)| index == 8 || byte.is_ascii_digit())
            && digits(4..6).is_some_and(|month| (1..=12).contains(&month))
            && digits(6..8).is_some_and(|day| (1..=31).contains(&day))
            && digits(9..11).is_some_and(|hour| hour <= 23)
            && digits(11..13).is_some_and(|minute| minute <= 59)
            && digits(13..15).is_some_and(|second| second <= 59);
        valid
            .then_some(Self(value))
            .ok_or(InvalidScriptNoteTimestamp)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidScriptNoteTimestamp;

impl std::fmt::Display for InvalidScriptNoteTimestamp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("timestamp must have bounded YYYYMMDDTHHMMSS fields")
    }
}
impl std::error::Error for InvalidScriptNoteTimestamp {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNoteCreateValue {
    pub color: Option<ScriptNoteColorValue>,
    pub note_type: Option<String>,
    pub timestamp: ScriptNoteTimestampValue,
}

impl ScriptNoteCreateValue {
    pub fn validate(&self) -> Result<(), &'static str> {
        validate_script_note_type(self.note_type.clone()).map(|_| ())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNotePropertiesValue {
    pub note: ScriptNoteIdValue,
    pub color: Option<ScriptNoteColorValue>,
    pub note_type: Option<String>,
    pub modified: ScriptNoteTimestampValue,
}

impl ScriptNotePropertiesValue {
    pub fn validate(&self) -> Result<(), &'static str> {
        validate_script_note_type(self.note_type.clone()).map(|_| ())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptNoteTextPositionValue {
    pub paragraph: u32,
    pub offset: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptNoteFieldValue {
    Title,
    Body,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptNoteSelectionValue {
    None,
    Text {
        note: ScriptNoteIdValue,
        field: ScriptNoteFieldValue,
        anchor: ScriptNoteTextPositionValue,
        focus: ScriptNoteTextPositionValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptNoteTextOperationValue {
    Insert { text: String },
    Paste { text: String },
    DeleteBackward,
    DeleteForward,
    Enter,
}

impl ScriptNoteTextOperationValue {
    pub fn validate(&self) -> Result<(), &'static str> {
        let text = match self {
            Self::Insert { text } | Self::Paste { text } => text,
            _ => return Ok(()),
        };
        if text.len() > MAX_SCRIPT_NOTE_TEXT_BYTES {
            Err("ScriptNote text payload exceeds its byte bound")
        } else {
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptNoteNavigationValue {
    Horizontal { direction: HorizontalDirection },
    LineEdge { edge: LineEdge },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNoteTextEditValue {
    pub operation: ScriptNoteTextOperationValue,
    pub modified: ScriptNoteTimestampValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptNotePresentValue {
    pub note: ScriptNoteIdValue,
    pub move_caret: bool,
    pub focus_body: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeatPointValue {
    pub x: i64,
    pub y: i64,
}
impl BeatPointValue {
    pub fn to_core(self) -> scriptcraft_model::BeatPoint {
        scriptcraft_model::BeatPoint {
            x: scriptcraft_model::BoardFixed::from_milli_pixels(self.x),
            y: scriptcraft_model::BoardFixed::from_milli_pixels(self.y),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeatRectValue {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}
impl BeatRectValue {
    pub fn to_core(self) -> scriptcraft_model::BeatRect {
        scriptcraft_model::BeatRect {
            left: scriptcraft_model::BoardFixed::from_milli_pixels(self.left),
            top: scriptcraft_model::BoardFixed::from_milli_pixels(self.top),
            width: scriptcraft_model::BoardFixed::from_milli_pixels(self.width),
            height: scriptcraft_model::BoardFixed::from_milli_pixels(self.height),
        }
    }
    pub fn from_core(rect: scriptcraft_model::BeatRect) -> Self {
        Self {
            left: rect.left.raw(),
            top: rect.top.raw(),
            width: rect.width.raw(),
            height: rect.height.raw(),
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeatSelectionValue {
    None,
    Card {
        card: BeatCardIdValue,
    },
    Text {
        card: BeatCardIdValue,
        field: BeatTextFieldValue,
        anchor: BeatTextPositionValue,
        focus: BeatTextPositionValue,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeatTextFieldValue {
    Title,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeatTextPositionValue {
    pub paragraph: u32,
    pub offset: u32,
}

impl BeatTextPositionValue {
    pub fn to_core(
        self,
    ) -> Result<scriptcraft_session::editing::BeatTextPosition, crate::PositionError> {
        Ok(scriptcraft_session::editing::BeatTextPosition {
            paragraph: usize::try_from(self.paragraph)
                .map_err(|_| crate::PositionError::IndexOutOfRange)?,
            offset: usize::try_from(self.offset)
                .map_err(|_| crate::PositionError::IndexOutOfRange)?,
        })
    }
    pub fn from_core(
        value: scriptcraft_session::editing::BeatTextPosition,
    ) -> Result<Self, crate::PositionError> {
        Ok(Self {
            paragraph: u32::try_from(value.paragraph)
                .map_err(|_| crate::PositionError::IndexOutOfRange)?,
            offset: u32::try_from(value.offset)
                .map_err(|_| crate::PositionError::IndexOutOfRange)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BeatTextEditValue {
    Insert { text: String },
    Paste { text: String },
    DeleteBackward,
    DeleteForward,
    Enter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeatNavigationValue {
    Horizontal { direction: HorizontalDirection },
    LineEdge { edge: LineEdge },
}

/// Owned, exact element-type key carried by command 22.
///
/// This value is open: it preserves arbitrary labels and case distinctions and
/// never normalizes or interprets a key through a closed vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementTypeValue(ElementTypeKey);

impl ElementTypeValue {
    pub fn new(value: impl Into<String>) -> Result<Self, ModelError> {
        ElementTypeKey::new(value).map(Self)
    }

    pub fn from_key(key: ElementTypeKey) -> Self {
        Self(key)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn as_key(&self) -> &ElementTypeKey {
        &self.0
    }

    pub fn into_key(self) -> ElementTypeKey {
        self.0
    }
}

/// Closed identity for the packaged built-in template catalog. This value is
/// deliberately distinct from open document element-type keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinTemplateValue {
    Screenplay,
    Stageplay,
    DramatistsGuildMusical,
}

impl BuiltinTemplateValue {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Screenplay => "screenplay",
            Self::Stageplay => "stageplay",
            Self::DramatistsGuildMusical => "dramatists-guild-musical",
        }
    }
}

/// Semantic editing surface. Body is the compatibility default for payloads
/// written before surface-aware commands were introduced.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum EditorSurface {
    #[default]
    Body,
    TitlePage,
}

impl EditorSurface {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Body => "body",
            Self::TitlePage => "title_page",
        }
    }
}

/// Bounded, typed inline Text style accepted by title and body commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleTextStyle {
    Bold,
    Italics,
    Underline,
    AllCaps,
    Strikethrough,
}

impl TitleTextStyle {
    pub const fn as_core(self) -> RunStyle {
        match self {
            Self::Bold => RunStyle::Bold,
            Self::Italics => RunStyle::Italics,
            Self::Underline => RunStyle::Underline,
            Self::AllCaps => RunStyle::AllCaps,
            Self::Strikethrough => RunStyle::Strikethrough,
        }
    }
}

/// Bounded direct paragraph alignment value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParagraphAlignmentValue {
    Left,
    Right,
    Center,
    Justified,
}

impl ParagraphAlignmentValue {
    pub const fn as_core(self) -> ParagraphAlignment {
        match self {
            Self::Left => ParagraphAlignment::Left,
            Self::Right => ParagraphAlignment::Right,
            Self::Center => ParagraphAlignment::Center,
            Self::Justified => ParagraphAlignment::Justified,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineFontValue {
    ElementDefault,
    Family(&'static str),
}

impl InlineFontValue {
    pub const fn as_core(self) -> Option<InlineFont> {
        match self {
            Self::ElementDefault => None,
            Self::Family(name) => Some(InlineFont::Family(name)),
        }
    }

    pub fn family(name: &'static str) -> Option<Self> {
        (!name.is_empty() && name.len() <= 128 && !name.chars().any(char::is_control))
            .then_some(Self::Family(name))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineSizeValue {
    Seven,
    Eight,
    Nine,
    Ten,
    Twelve,
    Fourteen,
    Eighteen,
    TwentyFour,
}

impl InlineSizeValue {
    pub const fn as_core(self) -> InlineSize {
        match self {
            Self::Seven => InlineSize::Seven,
            Self::Eight => InlineSize::Eight,
            Self::Nine => InlineSize::Nine,
            Self::Ten => InlineSize::Ten,
            Self::Twelve => InlineSize::Twelve,
            Self::Fourteen => InlineSize::Fourteen,
            Self::Eighteen => InlineSize::Eighteen,
            Self::TwentyFour => InlineSize::TwentyFour,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InlineColorValue {
    ElementDefault,
    Black,
    White,
    Pink,
    Red,
    Orange,
    Yellow,
    Olive,
    Green,
    Mint,
    Blue,
    Violet,
    Purple,
    Brown,
    Gray,
}

impl InlineColorValue {
    pub const fn as_core(self) -> Option<InlineColor> {
        match self {
            Self::ElementDefault => None,
            Self::Black => Some(InlineColor::Black),
            Self::White => Some(InlineColor::White),
            Self::Pink => Some(InlineColor::Pink),
            Self::Red => Some(InlineColor::Red),
            Self::Orange => Some(InlineColor::Orange),
            Self::Yellow => Some(InlineColor::Yellow),
            Self::Olive => Some(InlineColor::Olive),
            Self::Green => Some(InlineColor::Green),
            Self::Mint => Some(InlineColor::Mint),
            Self::Blue => Some(InlineColor::Blue),
            Self::Violet => Some(InlineColor::Violet),
            Self::Purple => Some(InlineColor::Purple),
            Self::Brown => Some(InlineColor::Brown),
            Self::Gray => Some(InlineColor::Gray),
        }
    }

    pub const fn from_core(color: InlineColor) -> Self {
        match color {
            InlineColor::Black => Self::Black,
            InlineColor::White => Self::White,
            InlineColor::Pink => Self::Pink,
            InlineColor::Red => Self::Red,
            InlineColor::Orange => Self::Orange,
            InlineColor::Yellow => Self::Yellow,
            InlineColor::Olive => Self::Olive,
            InlineColor::Green => Self::Green,
            InlineColor::Mint => Self::Mint,
            InlineColor::Blue => Self::Blue,
            InlineColor::Violet => Self::Violet,
            InlineColor::Purple => Self::Purple,
            InlineColor::Brown => Self::Brown,
            InlineColor::Gray => Self::Gray,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunFormattingPatchValue {
    pub font: Option<InlineFontValue>,
    pub size: Option<InlineSizeValue>,
    pub color: Option<InlineColorValue>,
    pub background: Option<InlineColorValue>,
    pub clear_size: bool,
}

impl RunFormattingPatchValue {
    pub const fn as_core(self) -> scriptcraft_model::formatted_text::InlineRunFormattingPatch {
        scriptcraft_model::formatted_text::InlineRunFormattingPatch {
            font: match self.font {
                Some(value) => Some(value.as_core()),
                None => None,
            },
            size: if self.clear_size {
                Some(None)
            } else {
                match self.size {
                    Some(value) => Some(Some(value.as_core())),
                    None => None,
                }
            },
            color: match self.color {
                Some(value) => Some(value.as_core()),
                None => None,
            },
            background: match self.background {
                Some(value) => Some(value.as_core()),
                None => None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParagraphSpacingValue {
    Single,
    OneAndHalf,
    Double,
}
impl ParagraphSpacingValue {
    pub const fn as_core(self) -> ParagraphSpacing {
        match self {
            Self::Single => ParagraphSpacing::Single,
            Self::OneAndHalf => ParagraphSpacing::OneAndHalf,
            Self::Double => ParagraphSpacing::Double,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParagraphLeadingValue {
    VeryTight,
    Regular,
    Tight,
    Loose,
}
impl ParagraphLeadingValue {
    pub const fn as_core(self) -> ParagraphLeading {
        match self {
            Self::VeryTight => ParagraphLeading::VeryTight,
            Self::Regular => ParagraphLeading::Regular,
            Self::Tight => ParagraphLeading::Tight,
            Self::Loose => ParagraphLeading::Loose,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceBeforeLines(u8);
impl SpaceBeforeLines {
    pub const fn new(value: u8) -> Option<Self> {
        if value <= 3 {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ParagraphFormattingPatchValue {
    pub spacing: Option<ParagraphSpacingValue>,
    pub space_before_lines: Option<SpaceBeforeLines>,
    pub leading: Option<ParagraphLeadingValue>,
}
impl ParagraphFormattingPatchValue {
    pub fn as_core(self) -> ParagraphFormattingPatch {
        ParagraphFormattingPatch {
            spacing: self.spacing.map(|value| value.as_core()),
            space_before_lines: self.space_before_lines.map(|value| value.get()),
            leading: self.leading.map(|value| value.as_core()),
            ..ParagraphFormattingPatch::default()
        }
    }
}

/// Transient PDF request options; never serialized into a native document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfExportOptions {
    pub include_title_page: bool,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            include_title_page: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportResolution {
    Continue,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    Press,
    Drag,
    Release,
    DoubleClick,
    TripleClick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalDirection {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalDirection {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEdge {
    Start,
    End,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    System,
    Day,
    Night,
    Midnight,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScriptViewMode {
    Normal,
    #[default]
    Page,
    Speed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SprintTimerMode {
    Countdown,
    Stopwatch,
}

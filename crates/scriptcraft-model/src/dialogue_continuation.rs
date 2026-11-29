//! Effective dialogue continuation settings and bounded marker typography.

use crate::ModelError;

pub const MAX_DIALOGUE_MARKER_TEXT_BYTES: usize = 128;
pub const MAX_DIALOGUE_MARKER_FONT_BYTES: usize = 128;
pub const MAX_DIALOGUE_MARKER_STYLE_BYTES: usize = 128;

/// Availability of one imported literal marker component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogueMarkerValueStatus {
    Available,
    Unavailable,
}

/// Whether the winning source representation can safely support later owned-field edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogueContinuationSourceSupport {
    Supported,
    Incompatible,
}

/// Read-only marker typography projection. `None` for an individual field means
/// that imported field was unusable and consumers should use the owning Character
/// style; source spelling remains in the preservation tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueMarkerTypography {
    font_family: Option<String>,
    size: Option<u8>,
    style: Option<String>,
    adornment_style: Option<u8>,
}

impl DialogueMarkerTypography {
    pub fn new(
        font_family: Option<String>,
        size: Option<u8>,
        style: Option<String>,
        adornment_style: Option<u8>,
    ) -> Result<Self, ModelError> {
        let typography = Self {
            font_family,
            size,
            style,
            adornment_style,
        };
        typography.validate()?;
        Ok(typography)
    }

    pub fn font_family(&self) -> Option<&str> {
        self.font_family.as_deref()
    }

    pub fn size(&self) -> Option<u8> {
        self.size
    }

    /// The supported FDX `Style` spelling, retained literally for downstream
    /// resolution of Bold/Italic/Underline/AllCaps/HiddenText tokens.
    pub fn style(&self) -> Option<&str> {
        self.style.as_deref()
    }

    pub fn adornment_style(&self) -> Option<u8> {
        self.adornment_style
    }

    fn validate(&self) -> Result<(), ModelError> {
        if self.font_family.as_ref().is_some_and(|family| {
            family.is_empty()
                || family.len() > MAX_DIALOGUE_MARKER_FONT_BYTES
                || !valid_single_line_xml_text(family)
        }) || self
            .style
            .as_ref()
            .is_some_and(|style| {
                style.len() > MAX_DIALOGUE_MARKER_STYLE_BYTES
                    || !valid_single_line_xml_text(style)
            })
            || self.size.is_some_and(|size| !(1..=72).contains(&size))
        {
            return Err(ModelError::InvalidDialogueContinuationValue);
        }
        Ok(())
    }
}

impl Default for DialogueMarkerTypography {
    fn default() -> Self {
        Self {
            font_family: None,
            size: None,
            style: None,
            adornment_style: None,
        }
    }
}

/// Effective document-owned continuation flags and literal marker components.
/// Projection status and source-edit support are retained for import/save seams,
/// but do not participate in semantic equality.
#[derive(Debug, Clone)]
pub struct DialogueContinuationSettings {
    automatic_character_continueds: bool,
    bottom_of_page: bool,
    top_of_next: bool,
    dialogue_bottom: String,
    dialogue_top: String,
    marker_typography: DialogueMarkerTypography,
    dialogue_bottom_status: DialogueMarkerValueStatus,
    dialogue_top_status: DialogueMarkerValueStatus,
    source_support: DialogueContinuationSourceSupport,
}

impl DialogueContinuationSettings {
    pub fn new(
        automatic_character_continueds: bool,
        bottom_of_page: bool,
        top_of_next: bool,
        dialogue_bottom: String,
        dialogue_top: String,
        marker_typography: DialogueMarkerTypography,
    ) -> Result<Self, ModelError> {
        Self::projected(
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom,
            dialogue_top,
            marker_typography,
            DialogueMarkerValueStatus::Available,
            DialogueMarkerValueStatus::Available,
            DialogueContinuationSourceSupport::Supported,
        )
    }

    /// Constructs imported effective values with bounded source-projection facts.
    /// This is also the detached validated boundary used by the FDX importer.
    #[allow(clippy::too_many_arguments)]
    pub fn projected(
        automatic_character_continueds: bool,
        bottom_of_page: bool,
        top_of_next: bool,
        dialogue_bottom: String,
        dialogue_top: String,
        marker_typography: DialogueMarkerTypography,
        dialogue_bottom_status: DialogueMarkerValueStatus,
        dialogue_top_status: DialogueMarkerValueStatus,
        source_support: DialogueContinuationSourceSupport,
    ) -> Result<Self, ModelError> {
        let settings = Self {
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom,
            dialogue_top,
            marker_typography,
            dialogue_bottom_status,
            dialogue_top_status,
            source_support,
        };
        settings.validate()?;
        Ok(settings)
    }

    pub fn automatic_character_continueds(&self) -> bool {
        self.automatic_character_continueds
    }

    pub fn bottom_of_page(&self) -> bool {
        self.bottom_of_page
    }

    pub fn top_of_next(&self) -> bool {
        self.top_of_next
    }

    pub fn dialogue_bottom(&self) -> &str {
        &self.dialogue_bottom
    }

    pub fn dialogue_top(&self) -> &str {
        &self.dialogue_top
    }

    /// Literal generated lower marker, omitted when disabled or visually empty.
    pub fn dialogue_bottom_marker_text(&self) -> Option<String> {
        (self.bottom_of_page && !self.dialogue_bottom.trim().is_empty())
            .then(|| self.dialogue_bottom.clone())
    }

    /// Literal generated top combination. Bottom contributes here regardless
    /// of the lower-row checkbox; only the top checkbox controls this row.
    pub fn dialogue_top_marker_text(&self) -> Option<String> {
        if !self.top_of_next {
            return None;
        }
        let mut components = Vec::with_capacity(2);
        if !self.dialogue_bottom.trim().is_empty() {
            components.push(self.dialogue_bottom.as_str());
        }
        if !self.dialogue_top.trim().is_empty() {
            components.push(self.dialogue_top.as_str());
        }
        (!components.is_empty()).then(|| components.join(" "))
    }

    pub fn marker_typography(&self) -> &DialogueMarkerTypography {
        &self.marker_typography
    }

    pub fn dialogue_bottom_status(&self) -> DialogueMarkerValueStatus {
        self.dialogue_bottom_status
    }

    pub fn dialogue_top_status(&self) -> DialogueMarkerValueStatus {
        self.dialogue_top_status
    }

    pub fn source_support(&self) -> DialogueContinuationSourceSupport {
        self.source_support
    }

    /// Creates an edited value candidate while retaining imported marker font
    /// and source compatibility facts. Font editing is deliberately not exposed.
    pub fn with_values(
        &self,
        automatic_character_continueds: bool,
        bottom_of_page: bool,
        top_of_next: bool,
        dialogue_bottom: String,
        dialogue_top: String,
    ) -> Result<Self, ModelError> {
        Self::projected(
            automatic_character_continueds,
            bottom_of_page,
            top_of_next,
            dialogue_bottom,
            dialogue_top,
            self.marker_typography.clone(),
            DialogueMarkerValueStatus::Available,
            DialogueMarkerValueStatus::Available,
            self.source_support,
        )
    }

    /// Strict equality for scoped validation, including nonsemantic import facts.
    pub(crate) fn same_projection_as(&self, other: &Self) -> bool {
        self == other
            && self.dialogue_bottom_status == other.dialogue_bottom_status
            && self.dialogue_top_status == other.dialogue_top_status
            && self.source_support == other.source_support
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if !valid_marker_component(&self.dialogue_bottom)
            || !valid_marker_component(&self.dialogue_top)
            || (self.dialogue_bottom_status == DialogueMarkerValueStatus::Unavailable
                && !self.dialogue_bottom.is_empty())
            || (self.dialogue_top_status == DialogueMarkerValueStatus::Unavailable
                && !self.dialogue_top.is_empty())
        {
            return Err(ModelError::InvalidDialogueContinuationValue);
        }
        self.marker_typography.validate()
    }
}

impl Default for DialogueContinuationSettings {
    fn default() -> Self {
        Self {
            automatic_character_continueds: false,
            bottom_of_page: false,
            top_of_next: false,
            dialogue_bottom: "(MORE)".to_owned(),
            dialogue_top: "(CONT'D)".to_owned(),
            marker_typography: DialogueMarkerTypography::default(),
            dialogue_bottom_status: DialogueMarkerValueStatus::Available,
            dialogue_top_status: DialogueMarkerValueStatus::Available,
            source_support: DialogueContinuationSourceSupport::Supported,
        }
    }
}

impl PartialEq for DialogueContinuationSettings {
    fn eq(&self, other: &Self) -> bool {
        self.automatic_character_continueds == other.automatic_character_continueds
            && self.bottom_of_page == other.bottom_of_page
            && self.top_of_next == other.top_of_next
            && self.dialogue_bottom == other.dialogue_bottom
            && self.dialogue_top == other.dialogue_top
            && self.marker_typography == other.marker_typography
    }
}

impl Eq for DialogueContinuationSettings {}

fn valid_marker_component(value: &str) -> bool {
    value.len() <= MAX_DIALOGUE_MARKER_TEXT_BYTES && valid_single_line_xml_text(value)
}

fn valid_single_line_xml_text(value: &str) -> bool {
    value.chars().all(|character| {
        !character.is_control()
            && (('\u{20}'..='\u{d7ff}').contains(&character)
                || ('\u{e000}'..='\u{fffd}').contains(&character)
                || ('\u{10000}'..='\u{10ffff}').contains(&character))
    })
}

//! Bounded, document-owned effective SmartType values.

use std::collections::BTreeSet;

use crate::ModelError;

pub const SMARTTYPE_CATEGORY_COUNT: usize = 6;
pub const MAX_SMARTTYPE_ENTRIES_PER_CATEGORY: usize = 4_096;
pub const MAX_SMARTTYPE_ENTRY_BYTES: usize = 1_024;
pub const MAX_SMARTTYPE_TEXT_BYTES: usize = 1_048_576;
pub const MAX_SMARTTYPE_SEPARATOR_BYTES: usize = 32;
pub const MAX_SMARTTYPE_SUPPRESSED_IDENTITIES_PER_CATEGORY: usize = 4_096;
pub const MAX_SMARTTYPE_IDENTITY_BYTES: usize = 1_024;
pub const MAX_SMARTTYPE_SUPPRESSION_TEXT_BYTES: usize = 1_048_576;

/// Stable category-plus-value identity for a usable SmartType entry.
///
/// Identity normalization is trim followed by Unicode lowercase. Imported list
/// strings remain unchanged even when they cannot produce an identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SmartTypeIdentity(String);

impl SmartTypeIdentity {
    /// Constructs an identity from an entry using normalization v1.
    pub fn from_entry(value: &str) -> Result<Self, ModelError> {
        if value.len() > MAX_SMARTTYPE_IDENTITY_BYTES || !is_xml_safe(value) {
            return Err(ModelError::InvalidSmartTypeValue);
        }
        let normalized = normalize_identity(value);
        if normalized.is_empty()
            || normalized.len() > MAX_SMARTTYPE_IDENTITY_BYTES
            || !is_xml_safe(&normalized)
        {
            return Err(ModelError::InvalidSmartTypeValue);
        }
        Ok(Self(normalized))
    }

    /// Constructs an identity only when the supplied value is already normalized.
    pub fn from_normalized(value: String) -> Result<Self, ModelError> {
        if value.is_empty()
            || value.len() > MAX_SMARTTYPE_IDENTITY_BYTES
            || !is_xml_safe(&value)
            || normalize_identity(&value) != value
        {
            return Err(ModelError::InvalidSmartTypeValue);
        }
        Ok(Self(value))
    }

    /// Borrows the exact normalized identity.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn normalize_identity(value: &str) -> String {
    value.trim().to_lowercase()
}

fn is_xml_safe(value: &str) -> bool {
    value.chars().all(|character| {
        matches!(
            character,
            '\t' | '\n' | '\r' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
        )
    })
}

/// The stable order used by SmartType Lists and the supported model projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SmartTypeCategory {
    Characters,
    Extensions,
    SceneIntros,
    Locations,
    Times,
    Transitions,
}

impl SmartTypeCategory {
    pub const ALL: [Self; SMARTTYPE_CATEGORY_COUNT] = [
        Self::Characters,
        Self::Extensions,
        Self::SceneIntros,
        Self::Locations,
        Self::Times,
        Self::Transitions,
    ];

    const fn index(self) -> usize {
        match self {
            Self::Characters => 0,
            Self::Extensions => 1,
            Self::SceneIntros => 2,
            Self::Locations => 3,
            Self::Times => 4,
            Self::Transitions => 5,
        }
    }
}

/// Availability of one bounded source projection. Omitted counts are capped by
/// `MAX_SMARTTYPE_ENTRIES_PER_CATEGORY`; unavailable lists expose no entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmartTypeAvailability {
    Available,
    Unavailable { omitted_entries: usize },
}

/// Ordered, document-owned values for one SmartType category. All six
/// categories retain imported, template, and manually managed values; live
/// extraction is a disposable input rather than another saved list authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeList {
    entries: Vec<String>,
    availability: SmartTypeAvailability,
}

impl SmartTypeList {
    pub fn available(entries: Vec<String>) -> Result<Self, ModelError> {
        let list = Self {
            entries,
            availability: SmartTypeAvailability::Available,
        };
        list.validate()?;
        Ok(list)
    }

    pub fn unavailable(omitted_entries: usize) -> Result<Self, ModelError> {
        let list = Self {
            entries: Vec::new(),
            availability: SmartTypeAvailability::Unavailable { omitted_entries },
        };
        list.validate()?;
        Ok(list)
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    pub fn availability(&self) -> &SmartTypeAvailability {
        &self.availability
    }

    fn validate(&self) -> Result<(), ModelError> {
        if self.entries.len() > MAX_SMARTTYPE_ENTRIES_PER_CATEGORY
            || self
                .entries
                .iter()
                .any(|entry| entry.len() > MAX_SMARTTYPE_ENTRY_BYTES || !is_xml_safe(entry))
        {
            return Err(ModelError::InvalidSmartTypeValue);
        }
        match &self.availability {
            SmartTypeAvailability::Available => {}
            SmartTypeAvailability::Unavailable { omitted_entries }
                if self.entries.is_empty()
                    && *omitted_entries <= MAX_SMARTTYPE_ENTRIES_PER_CATEGORY => {}
            SmartTypeAvailability::Unavailable { .. } => {
                return Err(ModelError::InvalidSmartTypeValue);
            }
        }
        Ok(())
    }
}

/// Whether the complete suppression projection is supported by its source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmartTypeSuppressionAvailability {
    Available,
    Unavailable,
}

/// Bounded per-category suppression identities, in deterministic set order.
///
/// An unavailable snapshot is always empty; it never exposes a partially
/// trusted prefix of source metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartTypeSuppression {
    identities: [BTreeSet<SmartTypeIdentity>; SMARTTYPE_CATEGORY_COUNT],
    availability: SmartTypeSuppressionAvailability,
}

impl SmartTypeSuppression {
    /// Constructs and validates a complete available suppression snapshot.
    pub fn available(
        identities: [BTreeSet<SmartTypeIdentity>; SMARTTYPE_CATEGORY_COUNT],
    ) -> Result<Self, ModelError> {
        let suppression = Self {
            identities,
            availability: SmartTypeSuppressionAvailability::Available,
        };
        suppression.validate()?;
        Ok(suppression)
    }

    /// Constructs an unavailable projection with no exposed identities.
    pub fn unavailable() -> Self {
        Self {
            identities: std::array::from_fn(|_| BTreeSet::new()),
            availability: SmartTypeSuppressionAvailability::Unavailable,
        }
    }

    /// Returns the read-only suppression set for one category.
    pub fn identities(&self, category: SmartTypeCategory) -> &BTreeSet<SmartTypeIdentity> {
        &self.identities[category.index()]
    }

    /// Reports whether the complete source projection is supported.
    pub fn availability(&self) -> SmartTypeSuppressionAvailability {
        self.availability
    }

    fn validate(&self) -> Result<(), ModelError> {
        if self.availability == SmartTypeSuppressionAvailability::Unavailable
            && self.identities.iter().any(|category| !category.is_empty())
        {
            return Err(ModelError::InvalidSmartTypeValue);
        }

        let mut total_bytes = 0usize;
        for category in &self.identities {
            if category.len() > MAX_SMARTTYPE_SUPPRESSED_IDENTITIES_PER_CATEGORY {
                return Err(ModelError::InvalidSmartTypeValue);
            }
            for identity in category {
                if SmartTypeIdentity::from_normalized(identity.0.clone()).is_err() {
                    return Err(ModelError::InvalidSmartTypeValue);
                }
                total_bytes = total_bytes
                    .checked_add(identity.as_str().len())
                    .filter(|total| *total <= MAX_SMARTTYPE_SUPPRESSION_TEXT_BYTES)
                    .ok_or(ModelError::InvalidSmartTypeValue)?;
            }
        }
        Ok(())
    }
}

impl Default for SmartTypeSuppression {
    fn default() -> Self {
        Self {
            identities: std::array::from_fn(|_| BTreeSet::new()),
            availability: SmartTypeSuppressionAvailability::Available,
        }
    }
}

/// Durable ordered SmartType lists, literal heading separators, and suppression.
///
/// Lists are the sole persistent authority for all six categories. Availability
/// is projection metadata, not save-semantic value: equality compares exact
/// ordered entries, literal separators, and suppression membership. Source
/// provenance remains owned by the FDX preservation layer.
#[derive(Debug, Clone)]
pub struct SmartTypeSettings {
    lists: [SmartTypeList; SMARTTYPE_CATEGORY_COUNT],
    scene_intro_separator: String,
    time_separator: String,
    suppression: SmartTypeSuppression,
}

impl SmartTypeSettings {
    pub fn new(
        lists: [SmartTypeList; SMARTTYPE_CATEGORY_COUNT],
        scene_intro_separator: String,
        time_separator: String,
    ) -> Result<Self, ModelError> {
        Self::new_with_suppression(
            lists,
            scene_intro_separator,
            time_separator,
            SmartTypeSuppression::default(),
        )
    }

    /// Constructs one complete immutable SmartType snapshot.
    pub fn new_with_suppression(
        lists: [SmartTypeList; SMARTTYPE_CATEGORY_COUNT],
        scene_intro_separator: String,
        time_separator: String,
        suppression: SmartTypeSuppression,
    ) -> Result<Self, ModelError> {
        let settings = Self {
            lists,
            scene_intro_separator,
            time_separator,
            suppression,
        };
        settings.validate()?;
        Ok(settings)
    }

    pub fn list(&self, category: SmartTypeCategory) -> &SmartTypeList {
        &self.lists[category.index()]
    }

    pub fn scene_intro_separator(&self) -> &str {
        &self.scene_intro_separator
    }

    pub fn time_separator(&self) -> &str {
        &self.time_separator
    }

    /// Borrows the complete per-category suppression projection.
    pub fn suppression(&self) -> &SmartTypeSuppression {
        &self.suppression
    }

    /// Strict projection comparison for scoped validation, including availability.
    pub fn same_projection_as(&self, other: &Self) -> bool {
        self.lists == other.lists
            && self.scene_intro_separator == other.scene_intro_separator
            && self.time_separator == other.time_separator
            && self.suppression == other.suppression
    }

    pub fn with_separator(
        &self,
        category: SmartTypeCategory,
        separator: String,
    ) -> Result<Self, ModelError> {
        let mut settings = self.clone();
        match category {
            SmartTypeCategory::SceneIntros => settings.scene_intro_separator = separator,
            SmartTypeCategory::Times => settings.time_separator = separator,
            _ => return Err(ModelError::InvalidSmartTypeValue),
        }
        settings.validate()?;
        Ok(settings)
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if self.scene_intro_separator.len() > MAX_SMARTTYPE_SEPARATOR_BYTES
            || self.time_separator.len() > MAX_SMARTTYPE_SEPARATOR_BYTES
            || !is_xml_safe(&self.scene_intro_separator)
            || !is_xml_safe(&self.time_separator)
        {
            return Err(ModelError::InvalidSmartTypeValue);
        }

        let mut total_bytes = self
            .scene_intro_separator
            .len()
            .checked_add(self.time_separator.len())
            .ok_or(ModelError::InvalidSmartTypeValue)?;
        for list in &self.lists {
            list.validate()?;
            for entry in &list.entries {
                total_bytes = total_bytes
                    .checked_add(entry.len())
                    .filter(|total| *total <= MAX_SMARTTYPE_TEXT_BYTES)
                    .ok_or(ModelError::InvalidSmartTypeValue)?;
            }
        }
        self.suppression.validate()?;
        if total_bytes > MAX_SMARTTYPE_TEXT_BYTES {
            return Err(ModelError::InvalidSmartTypeValue);
        }
        Ok(())
    }
}

impl Default for SmartTypeSettings {
    fn default() -> Self {
        Self {
            lists: std::array::from_fn(|_| SmartTypeList {
                entries: Vec::new(),
                availability: SmartTypeAvailability::Available,
            }),
            scene_intro_separator: String::new(),
            time_separator: String::new(),
            suppression: SmartTypeSuppression::default(),
        }
    }
}

impl PartialEq for SmartTypeSettings {
    fn eq(&self, other: &Self) -> bool {
        self.lists
            .iter()
            .zip(&other.lists)
            .all(|(left, right)| left.entries == right.entries)
            && self.scene_intro_separator == other.scene_intro_separator
            && self.time_separator == other.time_separator
            && SmartTypeCategory::ALL.iter().all(|category| {
                self.suppression.identities(*category) == other.suppression.identities(*category)
            })
    }
}

impl Eq for SmartTypeSettings {}

//! Bounded, document-owned effective SmartType values.

use crate::ModelError;

pub const SMARTTYPE_CATEGORY_COUNT: usize = 6;
pub const MAX_SMARTTYPE_ENTRIES_PER_CATEGORY: usize = 4_096;
pub const MAX_SMARTTYPE_ENTRY_BYTES: usize = 1_024;
pub const MAX_SMARTTYPE_TEXT_BYTES: usize = 1_048_576;
pub const MAX_SMARTTYPE_SEPARATOR_BYTES: usize = 32;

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

/// Values projected for one category. Characters and Locations here represent
/// imported stored values only; live suggestions for those categories are
/// derived separately from current Body content.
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
                .any(|entry| entry.len() > MAX_SMARTTYPE_ENTRY_BYTES)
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

/// Effective supported SmartType lists and literal heading separators.
///
/// Availability is projection metadata, not save-semantic value: equality
/// compares only effective entries and separators. Preservation/source details
/// remain owned by the FDX preservation layer.
#[derive(Debug, Clone)]
pub struct SmartTypeSettings {
    lists: [SmartTypeList; SMARTTYPE_CATEGORY_COUNT],
    scene_intro_separator: String,
    time_separator: String,
}

impl SmartTypeSettings {
    pub fn new(
        lists: [SmartTypeList; SMARTTYPE_CATEGORY_COUNT],
        scene_intro_separator: String,
        time_separator: String,
    ) -> Result<Self, ModelError> {
        let settings = Self {
            lists,
            scene_intro_separator,
            time_separator,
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

    /// Strict projection comparison for scoped validation, including availability.
    pub(crate) fn same_projection_as(&self, other: &Self) -> bool {
        self.lists == other.lists
            && self.scene_intro_separator == other.scene_intro_separator
            && self.time_separator == other.time_separator
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        if self.scene_intro_separator.len() > MAX_SMARTTYPE_SEPARATOR_BYTES
            || self.time_separator.len() > MAX_SMARTTYPE_SEPARATOR_BYTES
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
    }
}

impl Eq for SmartTypeSettings {}

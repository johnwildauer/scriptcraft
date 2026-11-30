//! Bounded document ignored words and shared Unicode spelling policy.

use std::collections::BTreeSet;
use std::ops::Range;

use icu_casemap::CaseMapper;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use crate::ModelError;

pub const MAX_IGNORED_WORD_IDENTITIES: usize = 4_096;
pub const MAX_IGNORED_WORD_BYTES: usize = 1_024;
pub const MAX_IGNORED_WORD_TOTAL_BYTES: usize = 1_048_576;

/// Availability of the complete imported document ignored-word projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IgnoredWordsAvailability {
    Available,
    Unavailable,
}

/// Locale-independent full-caseless identity for one authored ignored word.
///
/// Identity v1 is canonical decomposition, Unicode full default (non-Turkic)
/// case folding, then canonical decomposition again. Authored text is retained
/// separately and is never replaced by this comparison key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IgnoredWordIdentity(String);

impl IgnoredWordIdentity {
    /// Derives the v1 identity from an authored spelling token.
    pub fn from_word(word: &str) -> Result<Self, ModelError> {
        validate_imported_ignored_word(word)?;
        Ok(Self(normalize_ignored_word_identity(word)))
    }

    /// Borrows the canonical identity value.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Ordered authored ignored words and their all-or-nothing source availability.
///
/// Source XML remains owned by the preservation layer. Available snapshots may
/// retain equivalent imported occurrences; `identities()` exposes their unique
/// logical set. Unavailable snapshots expose no partial values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredWords {
    words: Vec<String>,
    availability: IgnoredWordsAvailability,
}

impl IgnoredWords {
    /// Constructs a supported imported projection without rewriting its values.
    pub fn available(words: Vec<String>) -> Result<Self, ModelError> {
        let value = Self {
            words,
            availability: IgnoredWordsAvailability::Available,
        };
        value.validate()?;
        Ok(value)
    }

    /// Constructs an unavailable projection without exposing a supported prefix.
    pub fn unavailable() -> Self {
        Self {
            words: Vec::new(),
            availability: IgnoredWordsAvailability::Unavailable,
        }
    }

    /// Returns exact authored occurrences in source order.
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Returns the complete projection availability.
    pub fn availability(&self) -> IgnoredWordsAvailability {
        self.availability
    }

    /// Returns one identity per logical word, collapsing imported duplicates.
    pub fn identities(&self) -> BTreeSet<IgnoredWordIdentity> {
        self.words
            .iter()
            .map(|word| IgnoredWordIdentity(normalize_ignored_word_identity(word)))
            .collect()
    }

    /// Adds one trimmed authored word, preserving the snapshot on duplicate.
    pub fn with_added_word(&self, input: &str) -> Result<Self, ModelError> {
        if self.availability != IgnoredWordsAvailability::Available {
            return Err(ModelError::InvalidSpellingValue);
        }
        let word = validate_added_ignored_word(input)?;
        let identity = IgnoredWordIdentity(normalize_ignored_word_identity(&word));
        if self.identities().contains(&identity) {
            return Ok(self.clone());
        }
        let mut words = self.words.clone();
        words.push(word);
        Self::available(words)
    }

    /// Removes every authored occurrence of one caseless identity.
    pub fn without_identity(&self, identity: &IgnoredWordIdentity) -> Result<Self, ModelError> {
        if self.availability != IgnoredWordsAvailability::Available {
            return Err(ModelError::InvalidSpellingValue);
        }
        Self::available(
            self.words
                .iter()
                .filter(|word| normalize_ignored_word_identity(word) != identity.0)
                .cloned()
                .collect(),
        )
    }

    pub(crate) fn validate(&self) -> Result<(), ModelError> {
        match self.availability {
            IgnoredWordsAvailability::Unavailable if self.words.is_empty() => return Ok(()),
            IgnoredWordsAvailability::Unavailable => return Err(ModelError::InvalidSpellingValue),
            IgnoredWordsAvailability::Available => {}
        }

        let mut identities = BTreeSet::new();
        let mut total_bytes = 0usize;
        for word in &self.words {
            validate_imported_ignored_word(word)?;
            total_bytes = total_bytes
                .checked_add(word.len())
                .filter(|total| *total <= MAX_IGNORED_WORD_TOTAL_BYTES)
                .ok_or(ModelError::InvalidSpellingValue)?;
            identities.insert(normalize_ignored_word_identity(word));
            if identities.len() > MAX_IGNORED_WORD_IDENTITIES {
                return Err(ModelError::InvalidSpellingValue);
            }
        }
        Ok(())
    }
}

impl Default for IgnoredWords {
    fn default() -> Self {
        Self {
            words: Vec::new(),
            availability: IgnoredWordsAvailability::Available,
        }
    }
}

/// Trims outer Unicode whitespace and validates one newly authored token.
pub fn validate_added_ignored_word(input: &str) -> Result<String, ModelError> {
    let word = input.trim();
    validate_imported_ignored_word(word)?;
    Ok(word.to_owned())
}

/// Validates an imported spelling value exactly as stored, without trimming it.
pub fn validate_imported_ignored_word(word: &str) -> Result<(), ModelError> {
    if word.is_empty()
        || word.len() > MAX_IGNORED_WORD_BYTES
        || !is_xml_safe_single_line(word)
    {
        return Err(ModelError::InvalidSpellingValue);
    }
    let mut ranges = spelling_token_ranges(word).into_iter();
    if !matches!(ranges.next(), Some(range) if range == (0..word.len())) || ranges.next().is_some() {
        return Err(ModelError::InvalidSpellingValue);
    }
    Ok(())
}

/// Returns UTF-8 byte ranges for alphabetic UAX #29 word segments.
///
/// The pinned `unicode-segmentation` implementation retains combining marks and
/// recognizes internal straight/curly apostrophes per its UAX #29 word rules.
/// Hyphens are boundaries, so compound components are returned independently;
/// number-only and punctuation-only segments are omitted.
pub fn spelling_token_ranges(text: &str) -> Vec<Range<usize>> {
    text.unicode_word_indices()
        .filter_map(|(start, token)| {
            token
                .chars()
                .any(char::is_alphabetic)
                .then_some(start..start + token.len())
        })
        .collect()
}

fn normalize_ignored_word_identity(word: &str) -> String {
    let canonical_input = word.nfd().collect::<String>();
    CaseMapper::new()
        .fold_string(&canonical_input)
        .nfd()
        .collect()
}

fn is_xml_safe_single_line(value: &str) -> bool {
    value.chars().all(|character| {
        matches!(
            character,
            '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}'
        )
    })
}

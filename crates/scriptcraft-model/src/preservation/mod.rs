pub mod identity;
pub mod shared;
pub mod tree;

mod dialogue_alts;
mod dual_dialogue;
mod indexes;
mod navigation;
mod reconciliation;
mod text;
mod title;
mod validation;

pub use identity::{
    AnchorRelation, AnchorTarget, BoardEntity, BoardEntityKind, BoardGraph, ForeignIdDomain,
    ForeignIdentity, ForeignReference, ReferencePolicy, SourceAnchor, SourceAnchorId,
};
pub use reconciliation::plain_source_name;
pub use shared::{SharedBytes, SharedText, SharedVec};
pub use tree::{
    is_user_paragraph_data_lookalike, is_user_paragraph_data_name, DependencyConfidence,
    NamespaceBinding, PreservedAttribute, PreservedElement, PreservedNode, PreservedSection,
    SectionKind, SourceEncoding, SourceName, SourceOwnership, SourceSnapshot,
    MAX_ATTRIBUTES_PER_ELEMENT, MAX_IMAGE_BYTES, MAX_SOURCE_BYTES, MAX_SOURCE_DEPTH,
    MAX_SOURCE_EVENTS, MAX_SOURCE_NAME_OR_VALUE_BYTES, MAX_SOURCE_TEXT_BYTES,
    MAX_TOTAL_IMAGE_BYTES,
};

use crate::formatting::SourceLayoutSettings;
use crate::StableId;
use indexes::SourceIdentityUseIndex;
use std::collections::BTreeMap;

/// Attach a stable call-site category to managed-text mismatch errors.
pub(super) fn categorize_managed_text_mismatch(
    error: PreservationError,
    site: ManagedTextMismatchSite,
) -> PreservationError {
    match error {
        PreservationError::ManagedTextMismatch => PreservationError::ManagedTextMismatchAt(site),
        other => other,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreservationError {
    SourceTooLarge,
    InvalidEncoding,
    TooManyEvents,
    ExcessiveDepth,
    TooManyAttributes,
    FieldTooLarge,
    TextTooLarge,
    ImageTooLarge,
    TotalImageBytesTooLarge,
    DuplicateSourceOrder,
    InvalidSourceName,
    InvalidAnchor,
    DuplicateAnchor,
    UnboundAnchor,
    AnchorTargetMissing,
    DuplicateIdentity,
    MissingReferenceSource,
    DanglingReference,
    ImageLengthMismatch,
    ManagedAnchorMissing,
    ManagedAnchorAmbiguous,
    ManagedTextMismatch,
    ManagedTextMismatchAt(ManagedTextMismatchSite),
    UnsupportedTextMapping,
    UnsupportedRunTopology,
    AmbiguousDirectAttribute,
    UnsupportedRoleMapping,
    StructuralAttachmentConflict,
    PotentialReferenceConflict,
    ParagraphIdentityEntropyUnavailable,
    ParagraphIdentityCollisionLimit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedTextMismatchSite {
    ScopedEditValidation,
    TextReplacement,
    TextElementsReplacement,
    ParagraphRemoval,
}

impl ManagedTextMismatchSite {
    pub const fn diagnostic_name(self) -> &'static str {
        match self {
            Self::ScopedEditValidation => "scoped-edit-validation",
            Self::TextReplacement => "text-replacement",
            Self::TextElementsReplacement => "text-elements-replacement",
            Self::ParagraphRemoval => "paragraph-removal",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PreservationState {
    pub source: SourceSnapshot,
    source_layout_settings: SourceLayoutSettings,
    pub sections: SharedVec<PreservedSection>,
    pub anchors: Vec<SourceAnchor>,
    pub identities: Vec<ForeignIdentity>,
    pub references: Vec<ForeignReference>,
    pub board_graph: BoardGraph,
    managed_paragraph_index: Option<BTreeMap<StableId, Vec<ManagedParagraphLocation>>>,
    source_identity_use_index: Option<SourceIdentityUseIndex>,
    source_text_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ManagedParagraphLocation {
    section_index: usize,
    node_path: Vec<usize>,
}

impl PartialEq for PreservationState {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source
            && self.source_layout_settings == other.source_layout_settings
            && self.sections == other.sections
            && self.anchors == other.anchors
            && self.identities == other.identities
            && self.references == other.references
            && self.board_graph == other.board_graph
    }
}

impl Eq for PreservationState {}

impl PreservationState {
    pub fn from_source_parts(
        source: SourceSnapshot,
        source_layout_settings: SourceLayoutSettings,
        sections: Vec<PreservedSection>,
        anchors: Vec<SourceAnchor>,
        identities: Vec<ForeignIdentity>,
        references: Vec<ForeignReference>,
        board_graph: BoardGraph,
    ) -> Self {
        Self {
            source,
            source_layout_settings,
            sections: sections.into(),
            anchors,
            identities,
            references,
            board_graph,
            managed_paragraph_index: None,
            source_identity_use_index: None,
            source_text_bytes: 0,
        }
    }

    pub fn source_layout_settings(&self) -> &SourceLayoutSettings {
        &self.source_layout_settings
    }
}

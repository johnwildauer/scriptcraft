#![forbid(unsafe_code)]
#![deny(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

//! Deterministic, backend-neutral screenplay layout.
//!
//! Layout uses explicit effective inputs and fixed-point geometry rather than a
//! platform font or viewport. Courier leading is 1.0× effective style size and
//! Proportional leading is 1.2× size, selected by exact resolved-face category;
//! DocumentLeading adjusts candidates before each wrapped line's style maximum.
//! Each canonical baseline is its line-box top plus that line's natural ascent
//! and document-leading adjustment; line tops advance by full effective leading.
//! Candidate fit uses the final line's baseline minus signed natural descent;
//! full effective leading remains the line-top advance. Natural extents do not
//! clip glyphs to line boxes, and oversized forward progress remains bounded.

mod beat_board;
mod cache;
mod dual_dialogue;
mod generated;
mod geometry;
mod inputs;
mod interaction;
mod paginate;
mod script_note;
mod spans;
mod speech_pagination;
mod story_map;
mod title_page;
mod wrap;

pub use beat_board::{
    BeatCardLayout, BeatCardMetrics, BeatGoalIndicator, BEAT_BODY_PLACEHOLDER,
    BEAT_TITLE_PLACEHOLDER,
};
pub use cache::LayoutCache;
pub use geometry::{
    Caret, DisplaySourceSegment, FixedRect, GeneratedVisualItemRef, LayoutError, LayoutErrorKind,
    LayoutLine, LayoutPage, LineVerticalMetrics, LocatedLayoutLine, MeasuredStyledSpan,
    MeasuredTextLine, PositionedStyledSpan, Rect, ScreenplayLayout, SourceRange, POINTS_PER_INCH,
};
pub use inputs::{BodyEditorPresentation, LayoutComposition, LayoutEnvironment, LayoutPurpose};
pub use script_note::{
    ScriptNoteLayout, ScriptNoteMetrics, ScriptNoteTitleProjection, SCRIPT_NOTE_BODY_PLACEHOLDER,
    SCRIPT_NOTE_TITLE_PLACEHOLDER,
};
pub use scriptcraft_model::layout_inputs::DocumentLeading;
pub use story_map::{
    body_page_extent, measure_scene_preview, project_story_map, SceneProjection,
    StoryMapPreviewLayout, StoryMapPreviewMetrics, StoryMapProjection, StoryMapProjectionError,
};

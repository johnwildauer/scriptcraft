use crate::{
    diagnostics::{FdxError, SaveDiagnosticCode},
    document::{
        BeatBoardViewState, InvisiblesState, ScriptPanelDisplayMode, StoryMapViewState, WindowState,
    },
    text_state::TextState,
};
use std::collections::BTreeSet;
use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOperation {
    DirectSerialization,
    Save,
    SaveAs,
}

/// Save-scoped writer authority. Direct serialization has no lineage side
/// effects; transactional saves capture one timestamp before candidate work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveContext {
    pub operation: SaveOperation,
    pub timestamp: String,
    pub session_open_timestamp: Option<String>,
    pub window_state: WindowState,
    pub text_state: TextState,
    pub display_mode: ScriptPanelDisplayMode,
    pub invisibles_state: InvisiblesState,
    pub beat_board_view_state: BeatBoardViewState,
    pub story_map_view_state: StoryMapViewState,
}

impl SaveContext {
    pub fn new(operation: SaveOperation) -> Self {
        Self {
            operation,
            timestamp: current_timestamp(),
            session_open_timestamp: None,
            window_state: WindowState::DEFAULT,
            text_state: TextState::DEFAULT,
            display_mode: ScriptPanelDisplayMode::Page,
            invisibles_state: InvisiblesState::default(),
            beat_board_view_state: BeatBoardViewState::default(),
            story_map_view_state: StoryMapViewState::default(),
        }
    }

    pub(crate) fn allocate_lineage_id(
        &mut self,
        reserved: &mut BTreeSet<String>,
    ) -> Result<String, FdxError> {
        allocate_uuid_v4(
            reserved,
            SaveDiagnosticCode::LineageIdentityEntropyUnavailable.error(),
            SaveDiagnosticCode::LineageIdentityCollisionLimit.error(),
        )
    }
}

pub(crate) fn valid_document_ref_datetime(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 15
        || bytes[8] != b'T'
        || !bytes[..8].iter().all(u8::is_ascii_digit)
        || !bytes[9..].iter().all(u8::is_ascii_digit)
    {
        return false;
    }
    let number = |range: std::ops::Range<usize>| value.get(range)?.parse::<u32>().ok();
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) = (
        number(0..4),
        number(4..6),
        number(6..8),
        number(9..11),
        number(11..13),
        number(13..15),
    ) else {
        return false;
    };
    if year == 0 || !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return false;
    }
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (1..=days_in_month).contains(&day)
}

pub fn current_timestamp() -> String {
    let local = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    )
}

pub(crate) fn allocate_uuid_v4(
    reserved: &mut BTreeSet<String>,
    entropy: FdxError,
    collision: FdxError,
) -> Result<String, FdxError> {
    for _ in 0..16 {
        let mut bytes = [0_u8; 16];
        if getrandom::fill(&mut bytes).is_err() {
            return Err(entropy);
        }
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let candidate = uuid::Uuid::from_bytes(bytes).hyphenated().to_string();
        if reserved.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
    Err(collision)
}

//! Shared filesystem access for native storage and export adapters.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistenceError {
    Io(String),
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<(), PersistenceError> {
    std::fs::write(path, bytes).map_err(|e| PersistenceError::Io(e.to_string()))
}

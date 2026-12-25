//! Versioned deterministic JSON file format for `DesignDocument`.

use crate::document::{DesignDocument, CURRENT_SCHEMA_VERSION};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error(
        "Unsupported design schema version {found} (this IDE supports versions 1..={max_supported})"
    )]
    UnsupportedSchemaVersion { found: u32, max_supported: u32 },
    #[error("Failed to serialize or deserialize design document: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("I/O error accessing design file: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(serde::Deserialize)]
struct SchemaVersionHeader {
    schema_version: u32,
}

impl DesignDocument {
    /// Serialize to deterministic pretty-printed JSON (sorted maps ensure clean git diffs).
    pub fn to_json_pretty(&self) -> Result<String, StorageError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parse and validate a versioned `DesignDocument` from JSON.
    pub fn from_json_str(json: &str) -> Result<Self, StorageError> {
        let header: SchemaVersionHeader = serde_json::from_str(json)?;
        if header.schema_version == 0 || header.schema_version > CURRENT_SCHEMA_VERSION {
            return Err(StorageError::UnsupportedSchemaVersion {
                found: header.schema_version,
                max_supported: CURRENT_SCHEMA_VERSION,
            });
        }
        let doc: Self = serde_json::from_str(json)?;
        Ok(doc)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), StorageError> {
        let json = self.to_json_pretty()?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, json)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> Result<Self, StorageError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json_str(&json)
    }
}

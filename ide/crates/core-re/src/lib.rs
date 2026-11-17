//! `core-re`: Reverse-engineering workspace, Ghidra headless bridge, and native firmware analysis.

pub mod decompiler;
pub mod entropy;
pub mod flirt;
pub mod ghidra_bridge;
pub mod prologue_scanner;
pub mod vector_table;

pub use decompiler::{DecompiledFunction, DecompilerEngine};
pub use entropy::{EntropyAnalyzer, EntropyBlock, EntropyProfile};
pub use flirt::{FlirtMatcher, MatchedSymbol};
pub use ghidra_bridge::{GhidraAnalysisResult, GhidraHeadlessBridge};
pub use prologue_scanner::{DiscoveredFunction, FunctionPrologueScanner};
pub use vector_table::{CortexMVectorTable, VectorEntry, VectorTableParser};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ReError {
    #[error("Failed to parse vector table: {0}")]
    VectorTable(String),
    #[error("Ghidra bridge execution failed: {0}")]
    Ghidra(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractedString {
    pub offset: u64,
    pub value: String,
    pub is_ascii: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhidraBridgeConfig {
    pub ghidra_install_path: PathBuf,
    pub java_home: Option<PathBuf>,
    pub project_path: PathBuf,
    pub language_id: String, // e.g. "ARM:LE:32:Cortex"
}

pub struct NativeAnalyzer;

impl NativeAnalyzer {
    /// Parses Cortex-M vector table from the first bytes of firmware image
    pub fn parse_cortex_m_vectors(bytes: &[u8]) -> Result<CortexMVectorTable, ReError> {
        VectorTableParser::parse(bytes)
    }

    /// Calculates Shannon Entropy across sliding chunks of firmware
    pub fn calculate_entropy(bytes: &[u8]) -> f64 {
        EntropyAnalyzer::calculate_chunk_entropy(bytes)
    }

    /// Extracts printable ASCII strings (minimum length 4)
    pub fn extract_strings(bytes: &[u8], min_length: usize) -> Vec<ExtractedString> {
        let mut strings = Vec::new();
        let mut current = Vec::new();
        let mut start_offset = 0;

        for (i, &b) in bytes.iter().enumerate() {
            if (0x20..=0x7E).contains(&b) {
                if current.is_empty() {
                    start_offset = i as u64;
                }
                current.push(b);
            } else {
                if current.len() >= min_length {
                    if let Ok(s) = String::from_utf8(current.clone()) {
                        strings.push(ExtractedString {
                            offset: start_offset,
                            value: s,
                            is_ascii: true,
                        });
                    }
                }
                current.clear();
            }
        }

        if current.len() >= min_length {
            if let Ok(s) = String::from_utf8(current) {
                strings.push(ExtractedString {
                    offset: start_offset,
                    value: s,
                    is_ascii: true,
                });
            }
        }

        strings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_cortex_m_vector_table() {
        let mut dummy = vec![0u8; 64];
        dummy[0..4].copy_from_slice(&0x20010000u32.to_le_bytes());
        dummy[4..8].copy_from_slice(&0x08000101u32.to_le_bytes());

        let table = NativeAnalyzer::parse_cortex_m_vectors(&dummy).expect("parse vectors");
        assert_eq!(table.initial_sp, 0x20010000);
        assert_eq!(table.reset_handler, 0x08000101);
    }

    #[test]
    fn test_extract_strings() {
        let data = b"\x00\x00Hello Embedded IDE!\x00\xFF\xAA";
        let strings = NativeAnalyzer::extract_strings(data, 4);
        assert_eq!(strings.len(), 1);
        assert_eq!(strings[0].value, "Hello Embedded IDE!");
    }

    #[test]
    fn test_entropy_uniform_vs_constant() {
        let zeroes = vec![0u8; 1024];
        let ent_zero = NativeAnalyzer::calculate_entropy(&zeroes);
        assert_eq!(ent_zero, 0.0);

        let mut uniform = Vec::new();
        for _ in 0..4 {
            for b in 0..=255u8 {
                uniform.push(b);
            }
        }
        let ent_uniform = NativeAnalyzer::calculate_entropy(&uniform);
        assert!((ent_uniform - 8.0).abs() < 0.01);
    }
}

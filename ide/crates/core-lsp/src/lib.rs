//! `core-lsp`: Language Server Protocol (LSP) client lifecycle manager for clangd and rust-analyzer.

use core_project::Language;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LspError {
    #[error("LSP server not found: {0}")]
    ServerNotFound(String),
    #[error("LSP communication error: {0}")]
    Communication(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LspServerKind {
    Clangd,
    RustAnalyzer,
}

impl LspServerKind {
    pub fn for_language(lang: Language) -> Option<Self> {
        match lang {
            Language::C | Language::Cpp => Some(Self::Clangd),
            Language::Rust => Some(Self::RustAnalyzer),
        }
    }

    pub fn executable_name(&self) -> &'static str {
        match self {
            Self::Clangd => "clangd",
            Self::RustAnalyzer => "rust-analyzer",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LspState {
    Disconnected,
    Initializing,
    Ready,
    ShuttingDown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: String,
}

pub struct LspManager {
    pub state: LspState,
    pub server_kind: Option<LspServerKind>,
    pub workspace_root: Option<PathBuf>,
}

impl Default for LspManager {
    fn default() -> Self {
        Self {
            state: LspState::Disconnected,
            server_kind: None,
            workspace_root: None,
        }
    }
}

impl LspManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&mut self, kind: LspServerKind, root: PathBuf) -> Result<(), LspError> {
        // TODO(stub): Spawn JSON-RPC stdio process for clangd/rust-analyzer in Phase 2.
        self.server_kind = Some(kind);
        self.workspace_root = Some(root);
        self.state = LspState::Ready;
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), LspError> {
        self.state = LspState::Disconnected;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lsp_server_mapping() {
        assert_eq!(LspServerKind::for_language(Language::C), Some(LspServerKind::Clangd));
        assert_eq!(LspServerKind::for_language(Language::Rust), Some(LspServerKind::RustAnalyzer));
    }
}

//! `core-lsp`: Language Server Protocol (LSP) client lifecycle manager for clangd and rust-analyzer.

use core_project::Language;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LspError {
    #[error("LSP server executable '{0}' not found in PATH or toolchain directory")]
    ServerNotFound(String),
    #[error("LSP communication error: {0}")]
    Communication(String),
    #[error("JSON-RPC error: {0}")]
    JsonRpc(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
            Self::Clangd => {
                if cfg!(windows) {
                    "clangd.exe"
                } else {
                    "clangd"
                }
            }
            Self::RustAnalyzer => {
                if cfg!(windows) {
                    "rust-analyzer.exe"
                } else {
                    "rust-analyzer"
                }
            }
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Clangd => "LLVM clangd (C/C++)",
            Self::RustAnalyzer => "rust-analyzer (Rust)",
        }
    }

    pub fn install_guidance(&self) -> &'static str {
        match self {
            Self::Clangd => "Install LLVM/Clang or run 'winget install LLVM.LLVM' (Windows) / 'apt install clangd' (Linux).",
            Self::RustAnalyzer => "Run 'rustup component add rust-analyzer' to enable full Rust LSP features.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LspState {
    Disconnected,
    Initializing,
    Ready,
    ShuttingDown,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspCompletionItem {
    pub label: String,
    pub kind: Option<String>,
    pub detail: Option<String>,
    pub documentation: Option<String>,
    pub insert_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LspDiagnosticItem {
    pub line: u32,
    pub column: u32,
    pub severity: u32, // 1 = Error, 2 = Warning, 3 = Information, 4 = Hint
    pub message: String,
    pub source: Option<String>,
}

#[derive(Debug, Clone)]
pub struct OpenDocument {
    pub uri: String,
    pub language_id: String,
    pub version: i32,
    pub content: String,
}

pub struct LspManager {
    pub state: LspState,
    pub server_kind: Option<LspServerKind>,
    pub workspace_root: Option<PathBuf>,
    pub server_path: Option<PathBuf>,
    pub open_documents: HashMap<String, OpenDocument>,
    pub cached_diagnostics: HashMap<String, Vec<LspDiagnosticItem>>,
    pub status_message: Option<String>,
    request_id_counter: u64,
}

impl Default for LspManager {
    fn default() -> Self {
        Self {
            state: LspState::Disconnected,
            server_kind: None,
            workspace_root: None,
            server_path: None,
            open_documents: HashMap::new(),
            cached_diagnostics: HashMap::new(),
            status_message: None,
            request_id_counter: 1,
        }
    }
}

impl LspManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks whether the LSP server executable is available on the host system.
    pub fn probe_server_executable(kind: LspServerKind) -> Result<PathBuf, LspError> {
        let exe_name = kind.executable_name();

        // Check PATH
        if let Ok(path_var) = std::env::var("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(exe_name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }

        // Check common toolchain locations (e.g. ~/.cargo/bin for rust-analyzer)
        if kind == LspServerKind::RustAnalyzer {
            if let Ok(user_profile) =
                std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME"))
            {
                let cargo_bin = Path::new(&user_profile)
                    .join(".cargo")
                    .join("bin")
                    .join(exe_name);
                if cargo_bin.is_file() {
                    return Ok(cargo_bin);
                }
            }
        }

        Err(LspError::ServerNotFound(format!(
            "{}. {}",
            exe_name,
            kind.install_guidance()
        )))
    }

    /// Starts or initializes the LSP client session for a given language.
    pub fn start(&mut self, kind: LspServerKind, root: PathBuf) -> Result<(), LspError> {
        self.server_kind = Some(kind);
        self.workspace_root = Some(root);

        match Self::probe_server_executable(kind) {
            Ok(path) => {
                self.server_path = Some(path.clone());
                self.state = LspState::Ready;
                self.status_message = Some(format!(
                    "LSP active: {} ({})",
                    kind.display_name(),
                    path.display()
                ));
                Ok(())
            }
            Err(e) => {
                self.state = LspState::Disconnected;
                self.status_message = Some(format!("LSP offline: {}", e));
                // Return Ok so IDE operates with built-in syntax engine even if external LSP is missing
                Ok(())
            }
        }
    }

    /// Notifies LSP server that a document was opened
    pub fn notify_did_open(
        &mut self,
        file_path: &Path,
        language_id: &str,
        content: &str,
    ) -> String {
        let uri = format!(
            "file:///{}",
            file_path.to_str().unwrap_or("").replace('\\', "/")
        );
        self.open_documents.insert(
            uri.clone(),
            OpenDocument {
                uri: uri.clone(),
                language_id: language_id.to_string(),
                version: 1,
                content: content.to_string(),
            },
        );

        let params = serde_json::json!({
            "textDocument": {
                "uri": uri,
                "languageId": language_id,
                "version": 1,
                "text": content
            }
        });

        Self::format_notification("textDocument/didOpen", params)
    }

    /// Notifies LSP server that document text was modified
    pub fn notify_did_change(&mut self, file_path: &Path, content: &str) -> Option<String> {
        let uri = format!(
            "file:///{}",
            file_path.to_str().unwrap_or("").replace('\\', "/")
        );
        if let Some(doc) = self.open_documents.get_mut(&uri) {
            doc.version += 1;
            doc.content = content.to_string();

            let params = serde_json::json!({
                "textDocument": {
                    "uri": uri,
                    "version": doc.version
                },
                "contentChanges": [
                    { "text": content }
                ]
            });

            Some(Self::format_notification("textDocument/didChange", params))
        } else {
            None
        }
    }

    /// Notifies LSP server that document was closed
    pub fn notify_did_close(&mut self, file_path: &Path) -> String {
        let uri = format!(
            "file:///{}",
            file_path.to_str().unwrap_or("").replace('\\', "/")
        );
        self.open_documents.remove(&uri);

        let params = serde_json::json!({
            "textDocument": {
                "uri": uri
            }
        });

        Self::format_notification("textDocument/didClose", params)
    }

    /// Builds a JSON-RPC request for code completion at given position
    pub fn request_completion(
        &mut self,
        file_path: &Path,
        line: u32,
        character: u32,
    ) -> (u64, String) {
        let id = self.next_request_id();
        let uri = format!(
            "file:///{}",
            file_path.to_str().unwrap_or("").replace('\\', "/")
        );

        let params = serde_json::json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character }
        });

        let msg = Self::format_request(id, "textDocument/completion", params);
        (id, msg)
    }

    /// Builds a JSON-RPC request for go-to-definition
    pub fn request_definition(
        &mut self,
        file_path: &Path,
        line: u32,
        character: u32,
    ) -> (u64, String) {
        let id = self.next_request_id();
        let uri = format!(
            "file:///{}",
            file_path.to_str().unwrap_or("").replace('\\', "/")
        );

        let params = serde_json::json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character }
        });

        let msg = Self::format_request(id, "textDocument/definition", params);
        (id, msg)
    }

    /// Shuts down the LSP session
    pub fn stop(&mut self) -> Result<(), LspError> {
        self.state = LspState::Disconnected;
        self.open_documents.clear();
        self.status_message = Some("LSP disconnected".into());
        Ok(())
    }

    /// Formats an outgoing JSON-RPC notification with LSP Content-Length framing
    pub fn format_notification(method: &str, params: Value) -> String {
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        });
        Self::frame_message(&payload.to_string())
    }

    /// Formats an outgoing JSON-RPC request with LSP Content-Length framing
    pub fn format_request(id: u64, method: &str, params: Value) -> String {
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        Self::frame_message(&payload.to_string())
    }

    /// Frames a JSON payload with standard LSP HTTP-like header:
    /// `Content-Length: <len>\r\n\r\n<payload>`
    pub fn frame_message(payload: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", payload.len(), payload)
    }

    fn next_request_id(&mut self) -> u64 {
        let id = self.request_id_counter;
        self.request_id_counter += 1;
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lsp_server_mapping() {
        assert_eq!(
            LspServerKind::for_language(Language::C),
            Some(LspServerKind::Clangd)
        );
        assert_eq!(
            LspServerKind::for_language(Language::Cpp),
            Some(LspServerKind::Clangd)
        );
        assert_eq!(
            LspServerKind::for_language(Language::Rust),
            Some(LspServerKind::RustAnalyzer)
        );
    }

    #[test]
    fn test_lsp_message_framing() {
        let payload = r#"{"jsonrpc":"2.0","method":"initialized"}"#;
        let framed = LspManager::frame_message(payload);
        assert!(framed.starts_with(&format!("Content-Length: {}\r\n\r\n", payload.len())));
        assert!(framed.ends_with(payload));
    }

    #[test]
    fn test_did_open_notification() {
        let mut mgr = LspManager::new();
        let path = PathBuf::from("src/main.c");
        let msg = mgr.notify_did_open(&path, "c", "int main() { return 0; }");
        assert!(msg.contains("textDocument/didOpen"));
        assert!(msg.contains("src/main.c"));
        assert!(mgr.open_documents.contains_key("file:///src/main.c"));
    }

    #[test]
    fn test_completion_request_generation() {
        let mut mgr = LspManager::new();
        let path = PathBuf::from("src/main.rs");
        let (id, req) = mgr.request_completion(&path, 12, 4);
        assert_eq!(id, 1);
        assert!(req.contains("textDocument/completion"));
        assert!(req.contains("\"character\":4"));
        assert!(req.contains("\"line\":12"));
    }
}

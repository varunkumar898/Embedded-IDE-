//! `core-build`: Compilation runner, diagnostic parsing, build footprint analyzer, and linker map viewer.

pub mod backend;
pub mod cmake;
pub mod complexity;
pub mod map_parser;
pub mod runner;
pub mod stack_usage;

use regex::Regex;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use cmake::{CMakeGenerator, CMakeOrchestrator};

pub use backend::{
    check_server_health, detect_build_server_status, detect_local_gcc_version,
    evaluate_build_server_status, evaluate_health_response, BuildBackend, BuildBackendDispatcher,
    BuildBackendError, BuildBackendMode, BuildServerDetector, BuildServerStatus, LocalBuildBackend,
    RemoteBuildBackend, RemoteBuildConfig, ServerHealthResponse,
};
pub use complexity::{ComplexityRisk, CyclomaticAnalyzer, FunctionComplexity};
pub use map_parser::{
    LinkerMapParser, LinkerMapReport, MemoryRegionUsage, ObjectContribution, SymbolFootprint,
};
#[cfg(test)]
pub use runner::SimulatedBuildRunner;
pub use runner::{
    core_to_cpu_flags, core_to_target_triple, generate_arm_toolchain_file, verify_embedded_binary,
    BuildLogEntry, BuildLogKind, BuildResult, BuildRunner, CMakeBuildRunner, CargoBuildRunner,
};
pub use stack_usage::{StackUsageParser, StackUsageRecord};

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("Build tool execution failed: {0}")]
    Process(String),
    #[error("Build failed with exit code: {0}")]
    ExitCode(i32),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
    pub rule: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MemorySection {
    pub name: String,
    pub size_bytes: u64,
    pub vma: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BuildFootprint {
    pub text_bytes: u64,
    pub data_bytes: u64,
    pub bss_bytes: u64,
    pub total_flash_bytes: u64,
    pub total_ram_bytes: u64,
    pub sections: Vec<MemorySection>,
}

impl BuildFootprint {
    pub fn calculate(sections: Vec<MemorySection>) -> Self {
        let mut text = 0;
        let mut data = 0;
        let mut bss = 0;

        for s in &sections {
            match s.name.as_str() {
                ".text" | ".rodata" | ".isr_vector" => text += s.size_bytes,
                ".data" => data += s.size_bytes,
                ".bss" | ".common" => bss += s.size_bytes,
                _ => {}
            }
        }

        Self {
            text_bytes: text,
            data_bytes: data,
            bss_bytes: bss,
            total_flash_bytes: text + data,
            total_ram_bytes: data + bss,
            sections,
        }
    }
}

pub struct DiagnosticParser;

impl DiagnosticParser {
    /// Parses GCC/Clang diagnostic output lines
    /// Format: `path/to/file.c:42:10: error: message [-Wsome-flag]`
    pub fn parse_gcc_clang(output: &str) -> Vec<Diagnostic> {
        let re =
            Regex::new(r"^(.*?):(\d+):(\d+):\s+(error|warning|note):\s+(.*?)(?:\s+\[(.*?)\])?$")
                .unwrap();
        let mut diagnostics = Vec::new();

        for line in output.lines() {
            let trimmed = line.trim();
            if let Some(caps) = re.captures(trimmed) {
                let file = caps.get(1).map_or("", |m| m.as_str()).to_string();
                let line_num: u32 = caps
                    .get(2)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(1);
                let col_num: u32 = caps
                    .get(3)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(1);
                let sev_str = caps.get(4).map_or("error", |m| m.as_str());
                let message = caps.get(5).map_or("", |m| m.as_str()).to_string();
                let rule = caps.get(6).map(|m| m.as_str().to_string());

                let severity = match sev_str {
                    "warning" => DiagnosticSeverity::Warning,
                    "note" => DiagnosticSeverity::Note,
                    _ => DiagnosticSeverity::Error,
                };

                diagnostics.push(Diagnostic {
                    severity,
                    file,
                    line: line_num,
                    column: col_num,
                    message,
                    rule,
                });
            }
        }

        diagnostics
    }

    /// Parses Rustc human-readable diagnostic output lines
    /// Format: `error[E0425]: cannot find value ... --> src/main.rs:14:5`
    pub fn parse_rustc(output: &str) -> Vec<Diagnostic> {
        let err_re = Regex::new(r"^(error|warning)(?:\[(.*?)\])?:\s+(.*)$").unwrap();
        let loc_re = Regex::new(r"^-->\s+(.*?):(\d+):(\d+)").unwrap();

        let mut diagnostics = Vec::new();
        let lines: Vec<&str> = output.lines().collect();
        let mut i = 0;

        while i < lines.len() {
            let line = lines[i].trim();
            if let Some(err_caps) = err_re.captures(line) {
                let sev_str = err_caps.get(1).map_or("error", |m| m.as_str());
                let code = err_caps.get(2).map(|m| m.as_str().to_string());
                let msg = err_caps.get(3).map_or("", |m| m.as_str()).to_string();

                let severity = if sev_str == "warning" {
                    DiagnosticSeverity::Warning
                } else {
                    DiagnosticSeverity::Error
                };

                // Look ahead for `--> file:line:col`
                let mut file = "unknown".to_string();
                let mut line_num = 1;
                let mut col_num = 1;

                if i + 1 < lines.len() {
                    let next_line = lines[i + 1].trim();
                    if let Some(loc_caps) = loc_re.captures(next_line) {
                        file = loc_caps
                            .get(1)
                            .map_or("unknown", |m| m.as_str())
                            .to_string();
                        line_num = loc_caps
                            .get(2)
                            .and_then(|m| m.as_str().parse().ok())
                            .unwrap_or(1);
                        col_num = loc_caps
                            .get(3)
                            .and_then(|m| m.as_str().parse().ok())
                            .unwrap_or(1);
                        i += 1;
                    }
                }

                diagnostics.push(Diagnostic {
                    severity,
                    file,
                    line: line_num,
                    column: col_num,
                    message: msg,
                    rule: code,
                });
            }
            i += 1;
        }

        diagnostics
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gcc_diagnostics() {
        let output = r#"
src/main.c:15:5: error: expected ';' before 'return' [-Werror]
src/main.c:22:12: warning: unused variable 'foo' [-Wunused-variable]
"#;
        let diags = DiagnosticParser::parse_gcc_clang(output);
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[0].file, "src/main.c");
        assert_eq!(diags[0].line, 15);
        assert_eq!(diags[0].column, 5);
        assert_eq!(diags[0].rule.as_deref(), Some("-Werror"));

        assert_eq!(diags[1].severity, DiagnosticSeverity::Warning);
        assert_eq!(diags[1].rule.as_deref(), Some("-Wunused-variable"));
    }

    #[test]
    fn test_parse_rustc_diagnostics() {
        let output = r#"
error[E0425]: cannot find value `foo` in this scope
  --> src/main.rs:18:9
   |
18 |         foo += 1;
   |         ^^^ not found in this scope
"#;
        let diags = DiagnosticParser::parse_rustc(output);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].severity, DiagnosticSeverity::Error);
        assert_eq!(diags[0].file, "src/main.rs");
        assert_eq!(diags[0].line, 18);
        assert_eq!(diags[0].column, 9);
        assert_eq!(diags[0].rule.as_deref(), Some("E0425"));
    }

    #[test]
    fn test_build_footprint_calculation() {
        let sections = vec![
            MemorySection {
                name: ".text".into(),
                size_bytes: 4096,
                vma: 0x08000000,
            },
            MemorySection {
                name: ".rodata".into(),
                size_bytes: 512,
                vma: 0x08001000,
            },
            MemorySection {
                name: ".data".into(),
                size_bytes: 256,
                vma: 0x20000000,
            },
            MemorySection {
                name: ".bss".into(),
                size_bytes: 1024,
                vma: 0x20000100,
            },
        ];

        let fp = BuildFootprint::calculate(sections);
        assert_eq!(fp.total_flash_bytes, 4096 + 512 + 256);
        assert_eq!(fp.total_ram_bytes, 256 + 1024);
    }
}

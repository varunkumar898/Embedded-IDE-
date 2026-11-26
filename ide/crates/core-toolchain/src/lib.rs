//! `core-toolchain`: Discovery, version checking, and management of cross-compilers, utilities, and build tools.

pub mod bundled;
pub use bundled::{BundledToolchainManager, ToolchainVerificationResult};

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ToolchainError {
    #[error("Tool not found: {0}")]
    NotFound(String),
    #[error("Execution error for {0}: {1}")]
    Execution(String, String),
    #[error("Failed to parse version: {0}")]
    VersionParse(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ToolchainKind {
    // ARM GNU Toolchain (STM32 & ARM Cortex-M)
    ArmNoneEabiGcc,
    ArmNoneEabiGxx,
    ArmNoneEabiSize,
    ArmNoneEabiObjdump,
    ArmNoneEabiObjcopy,
    ArmNoneEabiGdb,

    // Build Systems
    CMake,
    Ninja,
    Make,

    // Rust Toolchain
    Rustc,
    Cargo,
    Rustup,

    // Additional Embedded Compilers & Probes
    Clang,
    RiscvNoneElfGcc,
    XtensaEsp32ElfGcc,
    OpenOcd,
}

impl ToolchainKind {
    pub fn executable_name(&self) -> &'static str {
        match self {
            Self::ArmNoneEabiGcc => "arm-none-eabi-gcc",
            Self::ArmNoneEabiGxx => "arm-none-eabi-g++",
            Self::ArmNoneEabiSize => "arm-none-eabi-size",
            Self::ArmNoneEabiObjdump => "arm-none-eabi-objdump",
            Self::ArmNoneEabiObjcopy => "arm-none-eabi-objcopy",
            Self::ArmNoneEabiGdb => "arm-none-eabi-gdb",
            Self::CMake => "cmake",
            Self::Ninja => "ninja",
            Self::Make => "make",
            Self::Rustc => "rustc",
            Self::Cargo => "cargo",
            Self::Rustup => "rustup",
            Self::Clang => "clang",
            Self::RiscvNoneElfGcc => "riscv-none-elf-gcc",
            Self::XtensaEsp32ElfGcc => "xtensa-esp32-elf-gcc",
            Self::OpenOcd => "openocd",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::ArmNoneEabiGcc => "ARM GCC Compiler (arm-none-eabi-gcc)",
            Self::ArmNoneEabiGxx => "ARM G++ Compiler (arm-none-eabi-g++)",
            Self::ArmNoneEabiSize => "ARM Size Utility (arm-none-eabi-size)",
            Self::ArmNoneEabiObjdump => "ARM Disassembler (arm-none-eabi-objdump)",
            Self::ArmNoneEabiObjcopy => "ARM Binary Utility (arm-none-eabi-objcopy)",
            Self::ArmNoneEabiGdb => "ARM GDB Debugger (arm-none-eabi-gdb)",
            Self::CMake => "CMake Build Generator",
            Self::Ninja => "Ninja Build System",
            Self::Make => "GNU Make",
            Self::Rustc => "Rust Compiler (rustc)",
            Self::Cargo => "Cargo Package Manager",
            Self::Rustup => "Rustup Toolchain Manager",
            Self::Clang => "LLVM / Clang",
            Self::RiscvNoneElfGcc => "RISC-V GCC (riscv-none-elf-gcc)",
            Self::XtensaEsp32ElfGcc => "Xtensa GCC (xtensa-esp32-elf-gcc)",
            Self::OpenOcd => "OpenOCD On-Chip Debugger",
        }
    }

    pub fn is_arm_toolchain(&self) -> bool {
        matches!(
            self,
            Self::ArmNoneEabiGcc
                | Self::ArmNoneEabiGxx
                | Self::ArmNoneEabiSize
                | Self::ArmNoneEabiObjdump
                | Self::ArmNoneEabiObjcopy
                | Self::ArmNoneEabiGdb
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RustTargetInfo {
    pub triple: String,
    pub description: String,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainInfo {
    pub kind: ToolchainKind,
    pub path: PathBuf,
    pub version: String,
    pub available: bool,
}

/// Download specification for offline or pinned toolchain management
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolchainDownloadSpec {
    pub name: String,
    pub version: String,
    pub target_os: String,
    pub url: String,
    pub sha256: String,
    pub bin_rel_path: String,
}

pub struct ToolchainManager;

impl ToolchainManager {
    /// Detects a specific tool in system PATH
    pub fn detect_tool(kind: ToolchainKind) -> Result<ToolchainInfo, ToolchainError> {
        let exe_name = kind.executable_name();
        let path =
            which::which(exe_name).map_err(|_| ToolchainError::NotFound(exe_name.to_string()))?;

        let version = Self::probe_version(&path, kind).unwrap_or_else(|_| "Unknown version".into());

        Ok(ToolchainInfo {
            kind,
            path,
            version,
            available: true,
        })
    }

    /// Scans for all supported toolchains across ARM GCC, Rust, CMake, Ninja, and OpenOCD
    pub fn scan_all() -> Vec<ToolchainInfo> {
        let all_kinds = [
            // ARM GNU Toolchain for STM32
            ToolchainKind::ArmNoneEabiGcc,
            ToolchainKind::ArmNoneEabiGxx,
            ToolchainKind::ArmNoneEabiSize,
            ToolchainKind::ArmNoneEabiObjdump,
            ToolchainKind::ArmNoneEabiObjcopy,
            ToolchainKind::ArmNoneEabiGdb,
            // Build Tools
            ToolchainKind::CMake,
            ToolchainKind::Ninja,
            ToolchainKind::Make,
            // Rust
            ToolchainKind::Rustc,
            ToolchainKind::Cargo,
            ToolchainKind::Rustup,
            // Probes & Alt Toolchains
            ToolchainKind::OpenOcd,
            ToolchainKind::Clang,
            ToolchainKind::RiscvNoneElfGcc,
            ToolchainKind::XtensaEsp32ElfGcc,
        ];

        all_kinds
            .iter()
            .map(|&kind| match Self::detect_tool(kind) {
                Ok(info) => info,
                Err(_) => ToolchainInfo {
                    kind,
                    path: PathBuf::new(),
                    version: "Not found".into(),
                    available: false,
                },
            })
            .collect()
    }

    /// Lists standard embedded Rust targets and checks if they are installed via rustup
    pub fn scan_rust_targets() -> Vec<RustTargetInfo> {
        let installed_targets = Self::get_installed_rust_targets();

        let standard_targets = [
            (
                "thumbv6m-none-eabi",
                "ARM Cortex-M0 / M0+ (e.g. STM32G0/C0, RP2040)",
            ),
            ("thumbv7m-none-eabi", "ARM Cortex-M3 (e.g. STM32F103)"),
            ("thumbv7em-none-eabi", "ARM Cortex-M4 / M7 without FPU"),
            (
                "thumbv7em-none-eabihf",
                "ARM Cortex-M4F / M7F with Hardware FPU (e.g. STM32F4, STM32F7, STM32H7, STM32G4)",
            ),
            (
                "thumbv8m.main-none-eabihf",
                "ARM Cortex-M33 with FPU (e.g. STM32H5, STM32U5, LPC55S69, MCXN)",
            ),
            (
                "riscv32imc-unknown-none-elf",
                "RISC-V 32-bit (e.g. ESP32-C3)",
            ),
        ];

        standard_targets
            .iter()
            .map(|(triple, desc)| {
                let is_installed = installed_targets.iter().any(|t| t == triple);
                RustTargetInfo {
                    triple: triple.to_string(),
                    description: desc.to_string(),
                    installed: is_installed,
                }
            })
            .collect()
    }

    fn get_installed_rust_targets() -> Vec<String> {
        if let Ok(output) = Command::new("rustup")
            .args(["target", "list", "--installed"])
            .output()
        {
            if output.status.success() {
                return String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
            }
        }
        Vec::new()
    }

    fn probe_version(path: &Path, kind: ToolchainKind) -> Result<String, ToolchainError> {
        let arg = match kind {
            ToolchainKind::ArmNoneEabiSize
            | ToolchainKind::ArmNoneEabiObjdump
            | ToolchainKind::ArmNoneEabiObjcopy => "-v",
            _ => "--version",
        };

        let output = Command::new(path)
            .arg(arg)
            .output()
            .map_err(|e| ToolchainError::Execution(kind.executable_name().into(), e.to_string()))?;

        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        let re = Regex::new(r"(\d+\.\d+(\.\d+)?)").unwrap();
        if let Some(captures) = re.captures(&combined) {
            if let Some(ver) = captures.get(1) {
                return Ok(ver.as_str().to_string());
            }
        }

        Ok(combined
            .lines()
            .next()
            .unwrap_or("Detected")
            .trim()
            .to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_finds_cargo_and_rustc() {
        let tools = ToolchainManager::scan_all();
        let cargo = tools.iter().find(|t| t.kind == ToolchainKind::Cargo);
        assert!(cargo.is_some());
        assert!(cargo.unwrap().available);
    }

    #[test]
    fn test_arm_toolchain_classification() {
        assert!(ToolchainKind::ArmNoneEabiGcc.is_arm_toolchain());
        assert!(ToolchainKind::ArmNoneEabiSize.is_arm_toolchain());
        assert!(!ToolchainKind::Cargo.is_arm_toolchain());
    }

    #[test]
    fn test_rust_target_scan() {
        let targets = ToolchainManager::scan_rust_targets();
        assert!(!targets.is_empty());
        assert!(targets.iter().any(|t| t.triple == "thumbv7em-none-eabihf"));
    }
}

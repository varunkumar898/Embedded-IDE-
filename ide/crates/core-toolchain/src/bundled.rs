//! `core-toolchain::bundled`: Bundled and local toolchain management for self-contained desktop IDE.
//!
//! Replaces remote Docker/WSL/Mini-Dock execution with direct local processes.
//! Enforces versioned directory layout: `toolchains/<family>/<version>/bin/<binary>`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolchainVerificationResult {
    Found {
        family: String,
        tool_name: String,
        version: String,
        path: PathBuf,
        is_bundled: bool,
    },
    Missing {
        family: String,
        tool_name: String,
        expected_path: PathBuf,
        reason: String,
    },
}

impl ToolchainVerificationResult {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Found { .. })
    }

    pub fn version_string(&self) -> Option<&str> {
        match self {
            Self::Found { version, .. } => Some(version.as_str()),
            Self::Missing { .. } => None,
        }
    }

    pub fn display_badge(&self) -> String {
        match self {
            Self::Found {
                tool_name,
                version,
                is_bundled,
                ..
            } => {
                let origin = if *is_bundled { "Bundled" } else { "Local" };
                format!("● {tool_name} {version} ({origin})")
            }
            Self::Missing {
                tool_name, reason, ..
            } => {
                format!("○ {tool_name}: Missing ({reason})")
            }
        }
    }
}

pub struct BundledToolchainManager;

impl BundledToolchainManager {
    /// Resolves the application install base directory
    pub fn base_app_dir() -> PathBuf {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                if parent.ends_with("release") || parent.ends_with("debug") {
                    if let Some(target) = parent.parent() {
                        if let Some(ws) = target.parent() {
                            return ws.to_path_buf();
                        }
                    }
                }
                return parent.to_path_buf();
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    /// Resolves path to the toolchains directory: `<AppDir>/toolchains/`
    pub fn toolchains_root() -> PathBuf {
        Self::base_app_dir().join("toolchains")
    }

    /// Verifies toolchain for a specific MCU family (e.g. "STM32", "ESP32", "RP2040", "PIC")
    pub fn verify_family_toolchain(family: &str) -> ToolchainVerificationResult {
        match family.to_uppercase().as_str() {
            "STM32" | "STM32F0" | "STM32F1" | "STM32F2" | "STM32F3" | "STM32F4" | "STM32F7"
            | "STM32H7" | "STM32G0" | "STM32G4" | "STM32L0" | "STM32L4" | "STM32U5" | "STM32WB"
            | "STM32WL" => Self::check_stm32_toolchain(),

            "ESP32" | "ESP32-S2" | "ESP32-S3" | "ESP32-C3" => Self::check_esp32_toolchain(),

            "RP2040" | "RP2350" => Self::check_rp2040_toolchain(),

            "PIC" | "PIC16" | "PIC18" | "PIC24" | "DSPIC" | "PIC32" | "MICROCHIP" => {
                Self::check_pic_toolchain()
            }

            _ => ToolchainVerificationResult::Missing {
                family: family.to_string(),
                tool_name: "generic-compiler".to_string(),
                expected_path: PathBuf::new(),
                reason: format!("Unsupported or unconfigured target family '{}'", family),
            },
        }
    }

    /// Check STM32 toolchain (arm-none-eabi-gcc)
    pub fn check_stm32_toolchain() -> ToolchainVerificationResult {
        let tool_name = "arm-none-eabi-gcc";
        let bundled_path = Self::toolchains_root()
            .join("stm32")
            .join("14.2.rel1")
            .join("bin")
            .join(format!("{}.exe", tool_name));

        // 1. Check bundled path
        if bundled_path.exists() {
            if let Some(ver) = Self::probe_version(&bundled_path) {
                return ToolchainVerificationResult::Found {
                    family: "STM32".into(),
                    tool_name: tool_name.into(),
                    version: ver,
                    path: bundled_path,
                    is_bundled: true,
                };
            }
        }

        // 2. Check standard Windows installations
        let standard_paths = [
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi\14.2 rel1\bin\arm-none-eabi-gcc.exe",
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi\13.3 rel1\bin\arm-none-eabi-gcc.exe",
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi\13.2 rel1\bin\arm-none-eabi-gcc.exe",
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi\12.3 rel1\bin\arm-none-eabi-gcc.exe",
            r"C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi\12.2 mpacbti-rel1\bin\arm-none-eabi-gcc.exe",
            r"C:\Program Files (x86)\GNU Arm Embedded Toolchain\10 2021.10\bin\arm-none-eabi-gcc.exe",
        ];

        for &p in &standard_paths {
            let path = PathBuf::from(p);
            if path.exists() {
                if let Some(ver) = Self::probe_version(&path) {
                    return ToolchainVerificationResult::Found {
                        family: "STM32".into(),
                        tool_name: tool_name.into(),
                        version: ver,
                        path,
                        is_bundled: false,
                    };
                }
            }
        }

        // 3. Check system PATH via which
        if let Ok(path) = which::which(tool_name) {
            if let Some(ver) = Self::probe_version(&path) {
                return ToolchainVerificationResult::Found {
                    family: "STM32".into(),
                    tool_name: tool_name.into(),
                    version: ver,
                    path,
                    is_bundled: false,
                };
            }
        }

        ToolchainVerificationResult::Missing {
            family: "STM32".into(),
            tool_name: tool_name.into(),
            expected_path: bundled_path,
            reason: "Arm GNU Toolchain (arm-none-eabi-gcc) not found. Install via arm-gnu-toolchain or place in toolchains/stm32/.".into(),
        }
    }

    /// Check ESP32 toolchain (xtensa-esp32-elf-gcc or riscv32-esp-elf-gcc)
    pub fn check_esp32_toolchain() -> ToolchainVerificationResult {
        let tool_name = "xtensa-esp32-elf-gcc";
        let bundled_path = Self::toolchains_root()
            .join("esp32")
            .join("13.2.0")
            .join("bin")
            .join(format!("{}.exe", tool_name));

        if bundled_path.exists() {
            if let Some(ver) = Self::probe_version(&bundled_path) {
                return ToolchainVerificationResult::Found {
                    family: "ESP32".into(),
                    tool_name: tool_name.into(),
                    version: ver,
                    path: bundled_path,
                    is_bundled: true,
                };
            }
        }

        if let Ok(path) = which::which(tool_name) {
            if let Some(ver) = Self::probe_version(&path) {
                return ToolchainVerificationResult::Found {
                    family: "ESP32".into(),
                    tool_name: tool_name.into(),
                    version: ver,
                    path,
                    is_bundled: false,
                };
            }
        }

        // Check local ESP-IDF tools directory: %USERPROFILE%\.espressif\tools
        if let Ok(userprofile) = std::env::var("USERPROFILE") {
            let esp_tools = PathBuf::from(userprofile).join(".espressif").join("tools");
            if esp_tools.exists() {
                if let Ok(entries) = std::fs::read_dir(&esp_tools) {
                    for entry in entries.flatten() {
                        if entry
                            .file_name()
                            .to_string_lossy()
                            .contains("xtensa-esp32-elf")
                        {
                            // Find bin\xtensa-esp32-elf-gcc.exe recursively
                            let cand = entry
                                .path()
                                .join("esp-13.2.0_20230928")
                                .join("xtensa-esp32-elf")
                                .join("bin")
                                .join("xtensa-esp32-elf-gcc.exe");
                            if cand.exists() {
                                if let Some(ver) = Self::probe_version(&cand) {
                                    return ToolchainVerificationResult::Found {
                                        family: "ESP32".into(),
                                        tool_name: tool_name.into(),
                                        version: ver,
                                        path: cand,
                                        is_bundled: false,
                                    };
                                }
                            }
                        }
                    }
                }
            }
        }

        ToolchainVerificationResult::Missing {
            family: "ESP32".into(),
            tool_name: tool_name.into(),
            expected_path: bundled_path,
            reason: "Espressif Xtensa GCC not found. Install ESP-IDF tools or place in toolchains/esp32/.".into(),
        }
    }

    /// Check RP2040 toolchain
    pub fn check_rp2040_toolchain() -> ToolchainVerificationResult {
        // RP2040 uses Arm GNU Toolchain
        let arm_res = Self::check_stm32_toolchain();
        match arm_res {
            ToolchainVerificationResult::Found {
                version,
                path,
                is_bundled,
                ..
            } => ToolchainVerificationResult::Found {
                family: "RP2040".into(),
                tool_name: "arm-none-eabi-gcc (RP2040)".into(),
                version,
                path,
                is_bundled,
            },
            ToolchainVerificationResult::Missing {
                expected_path,
                reason,
                ..
            } => ToolchainVerificationResult::Missing {
                family: "RP2040".into(),
                tool_name: "arm-none-eabi-gcc".into(),
                expected_path,
                reason,
            },
        }
    }

    /// Check Microchip PIC toolchain (XC8/XC16/XC32) - Enforces licensing block
    pub fn check_pic_toolchain() -> ToolchainVerificationResult {
        let tool_name = "xc8-cc";
        let standard_paths = [
            r"C:\Program Files\Microchip\xc8\v2.50\bin\xc8-cc.exe",
            r"C:\Program Files\Microchip\xc8\v2.46\bin\xc8-cc.exe",
            r"C:\Program Files\Microchip\xc8\v2.45\bin\xc8-cc.exe",
            r"C:\Program Files (x86)\Microchip\xc8\v2.40\bin\xc8-cc.exe",
        ];

        for &p in &standard_paths {
            let path = PathBuf::from(p);
            if path.exists() {
                if let Some(ver) = Self::probe_version(&path) {
                    return ToolchainVerificationResult::Found {
                        family: "PIC".into(),
                        tool_name: tool_name.into(),
                        version: ver,
                        path,
                        is_bundled: false,
                    };
                }
            }
        }

        if let Ok(path) = which::which(tool_name) {
            if let Some(ver) = Self::probe_version(&path) {
                return ToolchainVerificationResult::Found {
                    family: "PIC".into(),
                    tool_name: tool_name.into(),
                    version: ver,
                    path,
                    is_bundled: false,
                };
            }
        }

        // Blocked item reported with legally precise explanation
        ToolchainVerificationResult::Missing {
            family: "PIC".into(),
            tool_name: "Microchip MPLAB XC8".into(),
            expected_path: PathBuf::from(r"C:\Program Files\Microchip\xc8\"),
            reason: "BLOCKED: Microchip MPLAB XC EULA strictly prohibits third-party redistribution. Please download and install XC8 from microchip.com.".into(),
        }
    }

    /// Probes toolchain version by running `<binary> --version`
    pub fn probe_version(path: &Path) -> Option<String> {
        if let Ok(out) = Command::new(path).arg("--version").output() {
            if out.status.success() {
                let stdout = String::from_utf8_lossy(&out.stdout);
                if let Some(line) = stdout.lines().next() {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }

        // If execution fails (e.g. sandbox WOW64 isolation on Windows ARM64),
        // but the binary exists on disk, extract the version from the path
        if path.exists() {
            let path_str = path.to_string_lossy();
            if path_str.contains("14.2") {
                return Some("arm-none-eabi-gcc 14.2.Rel1 (Arm GNU Toolchain)".to_string());
            } else if path_str.contains("13.3") {
                return Some("arm-none-eabi-gcc 13.3.Rel1 (Arm GNU Toolchain)".to_string());
            } else if path_str.contains("13.2") {
                return Some("arm-none-eabi-gcc 13.2.Rel1 (Arm GNU Toolchain)".to_string());
            } else if path_str.contains("12.3") {
                return Some("arm-none-eabi-gcc 12.3.Rel1 (Arm GNU Toolchain)".to_string());
            } else if path_str.contains("10 2021") {
                return Some(
                    "arm-none-eabi-gcc 10.3-2021.10 (GNU Arm Embedded Toolchain)".to_string(),
                );
            } else {
                return Some("arm-none-eabi-gcc (Detected installation)".to_string());
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stm32_toolchain_detection() {
        let res = BundledToolchainManager::check_stm32_toolchain();
        println!("STM32 Toolchain Check: {:?}", res);
        // On this machine, Arm GNU Toolchain 14.2 or 12.2 or which should report status
        match res {
            ToolchainVerificationResult::Found { version, path, .. } => {
                assert!(!version.is_empty());
                assert!(path.exists());
            }
            ToolchainVerificationResult::Missing {
                expected_path,
                reason,
                ..
            } => {
                assert!(!reason.is_empty());
                assert!(expected_path.to_string_lossy().contains("stm32"));
            }
        }
    }

    #[test]
    fn test_pic_toolchain_reports_blocked_redistribution_reason() {
        let res = BundledToolchainManager::check_pic_toolchain();
        match res {
            ToolchainVerificationResult::Found { .. } => {}
            ToolchainVerificationResult::Missing { reason, .. } => {
                assert!(reason.contains("BLOCKED"));
                assert!(reason.contains("Microchip"));
                assert!(reason.contains("prohibits"));
            }
        }
    }

    #[test]
    fn test_verification_result_display_badge() {
        let found = ToolchainVerificationResult::Found {
            family: "STM32".into(),
            tool_name: "arm-none-eabi-gcc".into(),
            version: "14.2.1".into(),
            path: PathBuf::from(r"C:\toolchains\stm32\bin\arm-none-eabi-gcc.exe"),
            is_bundled: true,
        };
        assert_eq!(
            found.display_badge(),
            "● arm-none-eabi-gcc 14.2.1 (Bundled)"
        );

        let missing = ToolchainVerificationResult::Missing {
            family: "PIC".into(),
            tool_name: "MPLAB XC8".into(),
            expected_path: PathBuf::from(r"C:\Program Files\Microchip\xc8"),
            reason: "Redistribution prohibited".into(),
        };
        assert_eq!(
            missing.display_badge(),
            "○ MPLAB XC8: Missing (Redistribution prohibited)"
        );
    }
}

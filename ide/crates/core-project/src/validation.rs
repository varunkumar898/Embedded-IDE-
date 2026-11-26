use crate::config::{ProjectConfig, TargetMcu};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetMismatch {
    pub configured_target: String,
    pub active_target: String,
    pub conflicting_file: PathBuf,
    pub reason: String,
    pub user_message: String,
}

impl std::fmt::Display for TargetMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}\nFile: {}\nReason: {}",
            self.user_message,
            self.conflicting_file.display(),
            self.reason
        )
    }
}

impl std::error::Error for TargetMismatch {}

pub struct TargetValidator;

impl TargetValidator {
    /// Normalizes STM32 family / part string to a common prefix for comparison (e.g. "STM32F401RE" -> "STM32F401", "STM32F4" -> "STM32F4")
    pub fn extract_family_prefix(name: &str) -> String {
        let upper = name.to_uppercase();
        if let Some(pos) = upper.find("STM32") {
            let rest = &upper[pos..];
            // Take up to family or sub-family (e.g. STM32F4 or STM32F0 or STM32F401)
            let chars: Vec<char> = rest.chars().collect();
            let mut end = 5; // "STM32"
            while end < chars.len() && (chars[end].is_ascii_alphanumeric()) {
                end += 1;
            }
            return chars[..end].iter().collect();
        }
        upper
    }

    /// Checks if a file or content references a family incompatible with the active target
    pub fn detect_family_in_text(text: &str) -> Option<&'static str> {
        let lower = text.to_lowercase();
        if lower.contains("stm32f4")
            || lower.contains("f401")
            || lower.contains("f411")
            || lower.contains("f429")
        {
            Some("STM32F4")
        } else if lower.contains("stm32f0")
            || lower.contains("f030")
            || lower.contains("f051")
            || lower.contains("f072")
        {
            Some("STM32F0")
        } else if lower.contains("stm32f1") || lower.contains("f103") || lower.contains("f101") {
            Some("STM32F1")
        } else if lower.contains("stm32f3") || lower.contains("f303") {
            Some("STM32F3")
        } else if lower.contains("stm32f7") || lower.contains("f746") || lower.contains("f767") {
            Some("STM32F7")
        } else if lower.contains("stm32h7") || lower.contains("h743") || lower.contains("h750") {
            Some("STM32H7")
        } else if lower.contains("stm32g0") || lower.contains("g030") || lower.contains("g071") {
            Some("STM32G0")
        } else if lower.contains("stm32g4") || lower.contains("g431") || lower.contains("g474") {
            Some("STM32G4")
        } else if lower.contains("stm32l0") || lower.contains("l031") || lower.contains("l053") {
            Some("STM32L0")
        } else if lower.contains("stm32l4") || lower.contains("l476") || lower.contains("l432") {
            Some("STM32L4")
        } else {
            None
        }
    }

    /// Validates that project configuration and project files match the active target before building
    #[allow(clippy::result_large_err)]
    pub fn validate_project_target(
        project: &ProjectConfig,
        active_target: &TargetMcu,
        project_dir: &Path,
    ) -> Result<(), TargetMismatch> {
        let configured_part = &project.target.part_number;
        let configured_family = &project.target.family;
        let active_part = &active_target.part_number;
        let active_family = &active_target.family;

        let configured_family_short = Self::detect_family_in_text(configured_part)
            .or_else(|| Self::detect_family_in_text(configured_family))
            .unwrap_or(configured_family);

        let active_family_short = Self::detect_family_in_text(active_part)
            .or_else(|| Self::detect_family_in_text(active_family))
            .unwrap_or(active_family);

        // 1. Validate configured project target vs active target
        if configured_family_short != active_family_short {
            // Find which project file defines or causes the mismatch
            let ide_toml = project_dir.join(format!("{}.ide.toml", project.name));
            let conflicting_file = if ide_toml.exists() {
                ide_toml
            } else {
                project_dir.join("CMakeLists.txt")
            };

            let conf_display = if configured_part.is_empty() {
                configured_family.as_str()
            } else {
                configured_part.as_str()
            };

            return Err(TargetMismatch {
                configured_target: conf_display.to_string(),
                active_target: active_part.clone(),
                conflicting_file,
                reason: format!(
                    "Project configuration specifies family {} ({}) but active target is {} ({})",
                    configured_family, configured_part, active_family, active_part
                ),
                user_message: format!(
                    "Target mismatch: Project is configured for {} but the connected/selected target is {}. Fix the project configuration or select the matching target before building.",
                    conf_display, active_part
                ),
            });
        }

        // 2. Validate CMakeLists.txt on disk
        let cmakelists = project_dir.join("CMakeLists.txt");
        if cmakelists.exists() {
            if let Ok(content) = std::fs::read_to_string(&cmakelists) {
                if let Some(detected_fam) = Self::detect_family_in_text(&content) {
                    if detected_fam != active_family_short {
                        return Err(TargetMismatch {
                            configured_target: detected_fam.to_string(),
                            active_target: active_part.clone(),
                            conflicting_file: cmakelists,
                            reason: format!(
                                "CMakeLists.txt references {} sources/flags while active target is {}",
                                detected_fam, active_part
                            ),
                            user_message: format!(
                                "Target mismatch: Project is configured for {} but the connected/selected target is {}. Fix the project configuration or select the matching target before building.",
                                detected_fam, active_part
                            ),
                        });
                    }
                }
            }
        }

        // 3. Validate startup files (.s / .S)
        let candidate_dirs = [
            project_dir.to_path_buf(),
            project_dir.join("src"),
            project_dir.join("Core").join("Src"),
        ];
        for dir in &candidate_dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let file_name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    let is_asm = path.extension().is_some_and(|ext| ext == "s" || ext == "S");
                    if is_asm || file_name.to_lowercase().starts_with("startup_") {
                        if let Some(detected_fam) = Self::detect_family_in_text(&file_name) {
                            if detected_fam != active_family_short {
                                return Err(TargetMismatch {
                                    configured_target: detected_fam.to_string(),
                                    active_target: active_part.clone(),
                                    conflicting_file: path,
                                    reason: format!(
                                        "Startup assembly file '{}' is for {} while active target is {}",
                                        file_name, detected_fam, active_part
                                    ),
                                    user_message: format!(
                                        "Target mismatch: Project is configured for {} but the connected/selected target is {}. Fix the project configuration or select the matching target before building.",
                                        detected_fam, active_part
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }

        // 4. Validate linker scripts (.ld)
        for dir in &candidate_dirs {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().is_some_and(|ext| ext == "ld") {
                        let file_name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        if let Some(detected_fam) = Self::detect_family_in_text(&file_name) {
                            if detected_fam != active_family_short {
                                return Err(TargetMismatch {
                                    configured_target: detected_fam.to_string(),
                                    active_target: active_part.clone(),
                                    conflicting_file: path,
                                    reason: format!(
                                        "Linker script '{}' is for {} while active target is {}",
                                        file_name, detected_fam, active_part
                                    ),
                                    user_message: format!(
                                        "Target mismatch: Project is configured for {} but the connected/selected target is {}. Fix the project configuration or select the matching target before building.",
                                        detected_fam, active_part
                                    ),
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    /// Validates that a connected hardware probe's detected chip ID matches the project target
    #[allow(clippy::result_large_err)]
    pub fn validate_probe_chip(
        detected_dev_id: u32,
        detected_part: &str,
        project_target: &TargetMcu,
    ) -> Result<(), TargetMismatch> {
        let proj_fam = Self::detect_family_in_text(&project_target.part_number)
            .or_else(|| Self::detect_family_in_text(&project_target.family))
            .unwrap_or(&project_target.family);

        let det_fam = Self::detect_family_in_text(detected_part).unwrap_or(detected_part);

        if proj_fam != det_fam {
            return Err(TargetMismatch {
                configured_target: project_target.part_number.clone(),
                active_target: detected_part.to_string(),
                conflicting_file: PathBuf::from("HARDWARE_PROBE"),
                reason: format!(
                    "Probe detected chip ID 0x{:03X} ({}) which belongs to {} family, but project is configured for {} ({})",
                    detected_dev_id, detected_part, det_fam, project_target.part_number, proj_fam
                ),
                user_message: format!(
                    "Connected probe detected chip ID 0x{:03X} ({}) but project is configured for {}. Fix the project configuration or connect the matching target before flashing/debugging.",
                    detected_dev_id, detected_part, project_target.part_number
                ),
            });
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BuildConfig, ProbeConfig, TargetVendor};
    use std::collections::BTreeMap;

    fn sample_f401_project(dir: &Path) -> ProjectConfig {
        let mut configs = BTreeMap::new();
        configs.insert("Debug".into(), BuildConfig::default());
        ProjectConfig {
            schema_version: 2,
            name: "test_blink".into(),
            language: crate::config::Language::C,
            framework: crate::config::Framework::Stm32CubeHal,
            target: TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            },
            active_config: "Debug".into(),
            configs,
            probe: ProbeConfig::default(),
            project_dir: Some(camino::Utf8PathBuf::from_path_buf(dir.to_path_buf()).unwrap()),
            workspace_mode: crate::config::WorkspaceMode::default(),
        }
    }

    #[test]
    fn test_mismatch_f401_project_with_f030_active_target_blocks_build() {
        let temp_dir = std::env::temp_dir().join("test_target_mismatch_f401_f030");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = std::fs::create_dir_all(temp_dir.join("src"));

        let proj = sample_f401_project(&temp_dir);
        let active_target = TargetMcu {
            device_key: Some("stm32f030r8".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F0".into(),
            part_number: "STM32F030R8".into(),
            core: "Cortex-M0".into(),
            flash_bytes: 64 * 1024,
            ram_bytes: 8 * 1024,
            svd_file: None,
        };

        let result = TargetValidator::validate_project_target(&proj, &active_target, &temp_dir);
        assert!(
            result.is_err(),
            "TargetValidator should have blocked build on mismatch"
        );
        let err = result.unwrap_err();

        assert_eq!(
            err.user_message,
            "Target mismatch: Project is configured for STM32F401RE but the connected/selected target is STM32F030R8. Fix the project configuration or select the matching target before building."
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_mismatch_detected_in_startup_file() {
        let temp_dir = std::env::temp_dir().join("test_target_mismatch_startup");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let src_dir = temp_dir.join("src");
        let _ = std::fs::create_dir_all(&src_dir);

        // Put an F4 startup file in the project
        let startup_file = src_dir.join("startup_stm32f401xe.s");
        std::fs::write(&startup_file, "; STM32F401xe vector table\n").unwrap();

        // Project configured as F0
        let mut configs = BTreeMap::new();
        configs.insert("Debug".into(), BuildConfig::default());
        let proj = ProjectConfig {
            schema_version: 2,
            name: "test_f0".into(),
            language: crate::config::Language::C,
            framework: crate::config::Framework::Stm32CubeHal,
            target: TargetMcu {
                device_key: Some("stm32f030r8".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F0".into(),
                part_number: "STM32F030R8".into(),
                core: "Cortex-M0".into(),
                flash_bytes: 64 * 1024,
                ram_bytes: 8 * 1024,
                svd_file: None,
            },
            active_config: "Debug".into(),
            configs,
            probe: ProbeConfig::default(),
            project_dir: Some(camino::Utf8PathBuf::from_path_buf(temp_dir.clone()).unwrap()),
            workspace_mode: crate::config::WorkspaceMode::default(),
        };

        let active_target = proj.target.clone();

        let result = TargetValidator::validate_project_target(&proj, &active_target, &temp_dir);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.conflicting_file.ends_with("startup_stm32f401xe.s"));
        assert!(err.user_message.contains(
            "Project is configured for STM32F4 but the connected/selected target is STM32F030R8"
        ));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_probe_chip_id_mismatch_blocks_flash_or_debug() {
        let f401_target = TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        };

        // Probe detects F030R8 (chip ID 0x440)
        let res = TargetValidator::validate_probe_chip(0x440, "STM32F030R8", &f401_target);
        assert!(res.is_err());
        let err = res.unwrap_err();
        assert!(err.user_message.contains("Connected probe detected chip ID 0x440 (STM32F030R8) but project is configured for STM32F401RE"));
    }

    #[test]
    fn test_matching_target_passes_validation() {
        let temp_dir = std::env::temp_dir().join("test_target_matching");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let src_dir = temp_dir.join("src");
        let _ = std::fs::create_dir_all(&src_dir);
        std::fs::write(src_dir.join("main.c"), "int main() { return 0; }").unwrap();

        let proj = sample_f401_project(&temp_dir);
        let active_target = proj.target.clone();

        let result = TargetValidator::validate_project_target(&proj, &active_target, &temp_dir);
        assert!(
            result.is_ok(),
            "Matching target should pass validation cleanly"
        );
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

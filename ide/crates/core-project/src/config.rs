use camino::Utf8PathBuf;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Failed to serialize/deserialize TOML: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("Failed to serialize TOML: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("Target MCU not found: {0}")]
    TargetNotFound(String),
    #[error("Unsupported configuration: {0}")]
    Unsupported(String),
    #[error("Validation error on field '{field}': {message}")]
    Validation { field: String, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetVendor {
    Stm32,
    Nxp,
    Espressif,
    Nordic,
    RaspberryPi,
    Microchip,
    TexasInstruments,
    Renesas,
    GigaDevice,
    Wch,
    SiliconLabs,
    Infineon,
    GenericArm,
    GenericRiscV,
    Generic,
}

fn default_stm32_vendor() -> TargetVendor {
    TargetVendor::Stm32
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetMcu {
    #[serde(default)]
    pub device_key: Option<String>,
    #[serde(default = "default_stm32_vendor")]
    pub vendor: TargetVendor,
    pub family: String,
    pub part_number: String,
    #[serde(default)]
    pub core: String,
    #[serde(default)]
    pub flash_bytes: u64,
    #[serde(default)]
    pub ram_bytes: u64,
    #[serde(default)]
    pub svd_file: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    C,
    Cpp,
    Rust,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Framework {
    Baremetal,
    Stm32CubeHal,
    Stm32CubeLl,
    EspIdf,
    PicoSdk,
    Arduino,
    MicroPython,
    NxpMcuxpresso,
    EmbeddedHal,
    Embassy,
    FreeRtos,
    Zephyr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OptimizationLevel {
    O0,
    O1,
    O2,
    O3,
    Os,
    Oz,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildConfig {
    pub name: String,
    pub optimization: OptimizationLevel,
    pub defines: Vec<String>,
    pub compiler_flags: Vec<String>,
    pub linker_flags: Vec<String>,
    pub generate_map: bool,
    pub emit_assembly: bool,
    pub output_dir: Utf8PathBuf,
}

impl Default for BuildConfig {
    fn default() -> Self {
        Self {
            name: "Debug".into(),
            optimization: OptimizationLevel::O0,
            defines: vec!["DEBUG=1".into()],
            compiler_flags: vec!["-g".into(), "-Wall".into()],
            linker_flags: vec!["-Wl,--gc-sections".into()],
            generate_map: true,
            emit_assembly: true,
            output_dir: "build/debug".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProbeBackendKind {
    ProbeRs,
    OpenOcd,
    StlinkGdbServer,
    ExternalGdb,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeConfig {
    pub backend: ProbeBackendKind,
    pub protocol: String, // "swd", "jtag"
    pub speed_khz: u32,
    pub auto_reset: bool,
    pub connect_under_reset: bool,
}

impl Default for ProbeConfig {
    fn default() -> Self {
        Self {
            backend: ProbeBackendKind::ProbeRs,
            protocol: "swd".into(),
            speed_khz: 4000,
            auto_reset: true,
            connect_under_reset: false,
        }
    }
}

fn default_schema_version() -> u32 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WorkspaceMode {
    Simulation,
    #[default]
    Ide,
    PcbDesign,
}

impl WorkspaceMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Simulation => "Circuit Simulation",
            Self::Ide => "Embedded Firmware (IDE)",
            Self::PcbDesign => "PCB Design & Layout",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    pub name: String,
    pub language: Language,
    pub framework: Framework,
    pub target: TargetMcu,
    pub active_config: String,
    pub configs: BTreeMap<String, BuildConfig>,
    pub probe: ProbeConfig,
    #[serde(default)]
    pub project_dir: Option<Utf8PathBuf>,
    #[serde(default)]
    pub workspace_mode: WorkspaceMode,
}

impl ProjectConfig {
    pub const SCHEMA_VERSION: u32 = 2;

    pub fn to_toml(&self) -> Result<String, ProjectError> {
        toml::to_string_pretty(self).map_err(ProjectError::TomlSer)
    }

    pub fn migrate(&mut self) -> bool {
        let mut migrated = false;
        if self.schema_version < 2 {
            self.schema_version = 2;
            if self.target.device_key.is_none() {
                self.target.device_key = Some(self.target.part_number.to_lowercase());
            }
            migrated = true;
        }
        migrated
    }

    pub fn from_toml(content: &str) -> Result<Self, ProjectError> {
        let mut config: ProjectConfig = toml::from_str(content)?;
        config.migrate();
        Ok(config)
    }

    /// Resolve project_dir relative to the given .ide.toml path.
    pub fn resolve_project_dir(&self, toml_path: &std::path::Path) -> std::path::PathBuf {
        if let Some(ref dir) = self.project_dir {
            let p = dir.as_std_path();
            if p.is_absolute() {
                p.to_path_buf()
            } else {
                toml_path
                    .parent()
                    .unwrap_or(std::path::Path::new("."))
                    .join(p)
            }
        } else {
            toml_path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf()
        }
    }

    pub fn default_for(
        name: &str,
        target: TargetMcu,
        language: Language,
        framework: Framework,
    ) -> Self {
        let mut configs = BTreeMap::new();
        configs.insert("Debug".into(), BuildConfig::default());
        configs.insert(
            "Release".into(),
            BuildConfig {
                name: "Release".into(),
                optimization: OptimizationLevel::Os,
                defines: vec!["NDEBUG=1".into()],
                compiler_flags: vec!["-Os".into()],
                linker_flags: vec!["-Wl,--gc-sections".into()],
                generate_map: true,
                emit_assembly: true,
                output_dir: "build/release".into(),
            },
        );

        Self {
            schema_version: Self::SCHEMA_VERSION,
            name: name.to_string(),
            language,
            framework,
            target,
            active_config: "Debug".into(),
            configs,
            probe: ProbeConfig::default(),
            project_dir: None,
            workspace_mode: WorkspaceMode::default(),
        }
    }

    pub fn with_workspace_mode(mut self, mode: WorkspaceMode) -> Self {
        self.workspace_mode = mode;
        self
    }

    /// Validates that `part_number` belongs to `family` and `framework` supports the family.
    /// Returns `Err(ProjectError::Validation { field, message })` with the offending field named.
    pub fn validate_combination(&self) -> Result<(), ProjectError> {
        let fam = self.target.family.to_uppercase();
        let part = self.target.part_number.to_uppercase();

        // 1. Validate that part number belongs to family
        if fam.starts_with("STM32") && !part.starts_with("STM32") {
            return Err(ProjectError::Validation {
                field: "part_number".into(),
                message: format!(
                    "Part number '{}' does not belong to family '{}'",
                    self.target.part_number, self.target.family
                ),
            });
        }
        if fam.starts_with("ESP32") && !part.starts_with("ESP32") {
            return Err(ProjectError::Validation {
                field: "part_number".into(),
                message: format!(
                    "Part number '{}' does not belong to family '{}'",
                    self.target.part_number, self.target.family
                ),
            });
        }
        if fam.starts_with("RP2040") && !part.starts_with("RP") {
            return Err(ProjectError::Validation {
                field: "part_number".into(),
                message: format!(
                    "Part number '{}' does not belong to family '{}'",
                    self.target.part_number, self.target.family
                ),
            });
        }

        // 2. Validate that framework supports the family
        match self.framework {
            Framework::Stm32CubeHal | Framework::Stm32CubeLl => {
                if !fam.starts_with("STM32") {
                    return Err(ProjectError::Validation {
                        field: "framework".into(),
                        message: format!(
                            "Framework '{:?}' does not support family '{}'",
                            self.framework, self.target.family
                        ),
                    });
                }
            }
            Framework::EspIdf => {
                if !fam.starts_with("ESP32") {
                    return Err(ProjectError::Validation {
                        field: "framework".into(),
                        message: format!(
                            "Framework 'EspIdf' does not support family '{}'",
                            self.target.family
                        ),
                    });
                }
            }
            Framework::PicoSdk => {
                if !fam.starts_with("RP") {
                    return Err(ProjectError::Validation {
                        field: "framework".into(),
                        message: format!(
                            "Framework 'PicoSdk' does not support family '{}'",
                            self.target.family
                        ),
                    });
                }
            }
            Framework::Baremetal => {
                if fam.starts_with("ESP32") {
                    return Err(ProjectError::Validation {
                        field: "framework".into(),
                        message: format!(
                            "Framework 'Baremetal' (CMSIS) does not support Xtensa/RISC-V family '{}'",
                            self.target.family
                        ),
                    });
                }
            }
            Framework::NxpMcuxpresso
                if !fam.starts_with("MIMXRT")
                    && !fam.starts_with("LPC")
                    && !fam.starts_with("MCX") =>
            {
                return Err(ProjectError::Validation {
                    field: "framework".into(),
                    message: format!(
                        "Framework 'NxpMcuxpresso' does not support family '{}'",
                        self.target.family
                    ),
                });
            }
            _ => {}
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_config_roundtrip() {
        let target = TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: Some("STM32F401.svd".into()),
        };

        let cfg =
            ProjectConfig::default_for("stm32-blink", target, Language::C, Framework::Stm32CubeHal);
        let toml_str = cfg.to_toml().expect("serialize TOML");
        assert!(toml_str.contains("STM32F401RE"));
        let parsed = ProjectConfig::from_toml(&toml_str).expect("deserialize TOML");
        assert_eq!(cfg, parsed);
    }

    #[test]
    fn test_invalid_combination_rejected_with_named_field() {
        // Case 1: Part number from ESP32 family, but family set to STM32F4
        let invalid_part_cfg = ProjectConfig::default_for(
            "mismatch-part",
            TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "STM32F4".into(),
                part_number: "ESP32".into(),
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::Stm32CubeHal,
        );
        let err = invalid_part_cfg.validate_combination().unwrap_err();
        match err {
            ProjectError::Validation { field, message } => {
                assert_eq!(field, "part_number");
                assert!(message.contains("ESP32"));
            }
            _ => panic!("Expected Validation error on part_number, got {:?}", err),
        }

        // Case 2: STM32F4 part with ESP-IDF framework
        let invalid_fw_cfg = ProjectConfig::default_for(
            "mismatch-fw",
            TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::EspIdf,
        );
        let err2 = invalid_fw_cfg.validate_combination().unwrap_err();
        match err2 {
            ProjectError::Validation { field, message } => {
                assert_eq!(field, "framework");
                assert!(message.contains("EspIdf"));
            }
            _ => panic!("Expected Validation error on framework, got {:?}", err2),
        }

        // Case 3: Valid ESP32 + EspIdf combination
        let valid_esp_cfg = ProjectConfig::default_for(
            "valid-esp",
            TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "ESP32".into(),
                part_number: "ESP32".into(),
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::EspIdf,
        );
        assert!(valid_esp_cfg.validate_combination().is_ok());
    }
}

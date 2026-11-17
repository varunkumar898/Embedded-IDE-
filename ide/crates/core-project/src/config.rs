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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetMcu {
    pub vendor: TargetVendor,
    pub family: String,
    pub part_number: String,
    pub core: String,
    pub flash_bytes: u64,
    pub ram_bytes: u64,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectConfig {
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
}

impl ProjectConfig {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn to_toml(&self) -> Result<String, ProjectError> {
        toml::to_string_pretty(self).map_err(ProjectError::TomlSer)
    }

    pub fn from_toml(content: &str) -> Result<Self, ProjectError> {
        let config: ProjectConfig = toml::from_str(content)?;
        Ok(config)
    }

    pub fn default_for(name: &str, target: TargetMcu, language: Language, framework: Framework) -> Self {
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_project_config_roundtrip() {
        let target = TargetMcu {
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: Some("STM32F401.svd".into()),
        };

        let cfg = ProjectConfig::default_for("stm32-blink", target, Language::C, Framework::Stm32CubeHal);
        let toml_str = cfg.to_toml().expect("serialize TOML");
        assert!(toml_str.contains("STM32F401RE"));
        let parsed = ProjectConfig::from_toml(&toml_str).expect("deserialize TOML");
        assert_eq!(cfg, parsed);
    }
}

use crate::config::{Framework, Language, ProjectConfig, ProjectError, TargetMcu, TargetVendor};
use camino::Utf8Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectSourceKind {
    CubeMx,
    PlatformIo,
    CMake,
    Cargo,
}

/// Imports an existing project from external configurations.
/// Note: External format parsers are stubbed in initial Phase 1 foundation.
pub fn import_project(
    source_kind: ProjectSourceKind,
    path: &Utf8Path,
) -> Result<ProjectConfig, ProjectError> {
    match source_kind {
        ProjectSourceKind::CubeMx => {
            // TODO(stub): Parse STM32CubeMX .ioc and .cproject files to extract MCU target and clock configurations.
            let target = TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            };
            let proj_name = path.file_stem().unwrap_or("cubemx-imported").to_string();
            Ok(ProjectConfig::default_for(
                &proj_name,
                target,
                Language::C,
                Framework::Stm32CubeHal,
            ))
        }
        ProjectSourceKind::PlatformIo => {
            // TODO(stub): Parse platformio.ini to extract board, framework, platform, and build flags.
            let target = TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "ESP32".into(),
                part_number: "ESP32-WROOM-32".into(),
                core: "Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 520 * 1024,
                svd_file: None,
            };
            let proj_name = "platformio-imported".to_string();
            Ok(ProjectConfig::default_for(
                &proj_name,
                target,
                Language::Cpp,
                Framework::Baremetal,
            ))
        }
        ProjectSourceKind::CMake => {
            // TODO(stub): Inspect CMakeLists.txt to detect embedded toolchain and target definitions.
            let target = TargetMcu {
                device_key: Some("generic-m4".into()),
                vendor: TargetVendor::GenericArm,
                family: "Generic Cortex-M".into(),
                part_number: "Generic-M4".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 128 * 1024,
                svd_file: None,
            };
            let proj_name = "cmake-imported".to_string();
            Ok(ProjectConfig::default_for(
                &proj_name,
                target,
                Language::C,
                Framework::Baremetal,
            ))
        }
        ProjectSourceKind::Cargo => {
            // TODO(stub): Inspect Cargo.toml and memory.x to detect Rust embedded target architecture.
            let target = TargetMcu {
                device_key: Some("thumbv7em".into()),
                vendor: TargetVendor::GenericArm,
                family: "Cortex-M".into(),
                part_number: "thumbv7em".into(),
                core: "Cortex-M4F".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 128 * 1024,
                svd_file: None,
            };
            let proj_name = "cargo-imported".to_string();
            Ok(ProjectConfig::default_for(
                &proj_name,
                target,
                Language::Rust,
                Framework::EmbeddedHal,
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_import_stub_cubemx() {
        let p = Utf8Path::new("my_board.ioc");
        let cfg = import_project(ProjectSourceKind::CubeMx, p).expect("import stub");
        assert_eq!(cfg.target.vendor, TargetVendor::Stm32);
        assert_eq!(cfg.language, Language::C);
    }
}

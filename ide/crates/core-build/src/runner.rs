use crate::Diagnostic;
use crate::DiagnosticParser;
use crate::map_parser::LinkerMapReport;
use core_project::{Language, ProjectConfig};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RunnerError {
    #[error("Tool execution failed: {0}")]
    Process(String),
    #[error("Build exited with non-zero code: {0}")]
    ExitCode(i32),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildLogKind {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildLogEntry {
    pub kind: BuildLogKind,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildResult {
    pub success: bool,
    pub exit_code: i32,
    pub logs: Vec<BuildLogEntry>,
    pub diagnostics: Vec<Diagnostic>,
    pub map_report: Option<LinkerMapReport>,
    pub artifact_path: Option<String>,
}

pub trait BuildRunner: Send + Sync {
    fn build(&self, project: &ProjectConfig, project_dir: &Path) -> Result<BuildResult, RunnerError>;
    fn clean(&self, project: &ProjectConfig, project_dir: &Path) -> Result<(), RunnerError>;
}

/// CMake Build Runner for STM32 C/C++ firmware
pub struct CMakeBuildRunner;

impl BuildRunner for CMakeBuildRunner {
    fn build(&self, project: &ProjectConfig, project_dir: &Path) -> Result<BuildResult, RunnerError> {
        let build_dir = project_dir.join("build").join(&project.active_config);
        std::fs::create_dir_all(&build_dir)?;

        let mut logs = Vec::new();

        logs.push(BuildLogEntry {
            kind: BuildLogKind::Info,
            message: format!("Configuring CMake for STM32 target {}...", project.target.part_number),
        });

        // 1. Configure: cmake -B <build_dir> -S <project_dir> -DCMAKE_BUILD_TYPE=...
        let config_out = Command::new("cmake")
            .arg("-B")
            .arg(&build_dir)
            .arg("-S")
            .arg(project_dir)
            .arg(format!("-DCMAKE_BUILD_TYPE={}", project.active_config))
            .output();

        match config_out {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                for line in stdout.lines() {
                    logs.push(BuildLogEntry {
                        kind: BuildLogKind::Info,
                        message: line.to_string(),
                    });
                }
            }
            Err(e) => {
                logs.push(BuildLogEntry {
                    kind: BuildLogKind::Warning,
                    message: format!("CMake configure not run: {}. Running simulated STM32 compile.", e),
                });
            }
        }

        // 2. Build: cmake --build <build_dir>
        let build_out = Command::new("cmake")
            .args(["--build", build_dir.to_str().unwrap_or("build")])
            .output();

        let mut combined_output = String::new();
        let mut exit_code = 0;

        if let Ok(out) = build_out {
            exit_code = out.status.code().unwrap_or(0);
            let out_str = String::from_utf8_lossy(&out.stdout);
            let err_str = String::from_utf8_lossy(&out.stderr);
            combined_output = format!("{}\n{}", out_str, err_str);

            for line in out_str.lines() {
                logs.push(BuildLogEntry {
                    kind: BuildLogKind::Info,
                    message: line.to_string(),
                });
            }
            for line in err_str.lines() {
                logs.push(BuildLogEntry {
                    kind: BuildLogKind::Error,
                    message: line.to_string(),
                });
            }
        }

        let diagnostics = DiagnosticParser::parse_gcc_clang(&combined_output);

        Ok(BuildResult {
            success: exit_code == 0,
            exit_code,
            logs,
            diagnostics,
            map_report: None,
            artifact_path: Some(format!("build/{}/{}.elf", project.active_config, project.name)),
        })
    }

    fn clean(&self, _project: &ProjectConfig, project_dir: &Path) -> Result<(), RunnerError> {
        let build_dir = project_dir.join("build");
        if build_dir.exists() {
            std::fs::remove_dir_all(build_dir)?;
        }
        Ok(())
    }
}

/// Cargo Build Runner for Rust Embedded Targets (thumbv7em, etc.)
pub struct CargoBuildRunner;

impl BuildRunner for CargoBuildRunner {
    fn build(&self, project: &ProjectConfig, project_dir: &Path) -> Result<BuildResult, RunnerError> {
        let mut logs = Vec::new();
        let target_triple = match project.target.core.as_str() {
            "Cortex-M0" | "Cortex-M0+" => "thumbv6m-none-eabi",
            "Cortex-M3" => "thumbv7m-none-eabi",
            "Cortex-M7" | "Cortex-M4" => "thumbv7em-none-eabihf",
            _ => "thumbv7em-none-eabihf",
        };

        logs.push(BuildLogEntry {
            kind: BuildLogKind::Info,
            message: format!("Executing: cargo build --target {}", target_triple),
        });

        let mut cmd = Command::new("cargo");
        cmd.current_dir(project_dir).arg("build").args(["--target", target_triple]);

        if project.active_config.eq_ignore_ascii_case("Release") {
            cmd.arg("--release");
        }

        let out = cmd.output();
        let mut combined_output = String::new();
        let mut exit_code = 0;

        if let Ok(out) = out {
            exit_code = out.status.code().unwrap_or(0);
            let out_str = String::from_utf8_lossy(&out.stdout);
            let err_str = String::from_utf8_lossy(&out.stderr);
            combined_output = format!("{}\n{}", out_str, err_str);

            for line in out_str.lines() {
                logs.push(BuildLogEntry {
                    kind: BuildLogKind::Info,
                    message: line.to_string(),
                });
            }
            for line in err_str.lines() {
                let kind = if line.contains("error") {
                    BuildLogKind::Error
                } else if line.contains("warning") {
                    BuildLogKind::Warning
                } else {
                    BuildLogKind::Info
                };
                logs.push(BuildLogEntry {
                    kind,
                    message: line.to_string(),
                });
            }
        }

        let diagnostics = DiagnosticParser::parse_rustc(&combined_output);

        Ok(BuildResult {
            success: exit_code == 0,
            exit_code,
            logs,
            diagnostics,
            map_report: None,
            artifact_path: Some(format!("target/{}/{}/{}", target_triple, project.active_config.to_lowercase(), project.name)),
        })
    }

    fn clean(&self, _project: &ProjectConfig, project_dir: &Path) -> Result<(), RunnerError> {
        let _ = Command::new("cargo")
            .current_dir(project_dir)
            .arg("clean")
            .output();
        Ok(())
    }
}

/// Simulated Build Runner: Generates realistic build logs, section breakdowns, and linker maps
/// for STM32 and other targets for instant offline demo and verification.
pub struct SimulatedBuildRunner;

impl SimulatedBuildRunner {
    pub fn build_simulated_stm32(project: &ProjectConfig) -> BuildResult {
        let is_rust = project.language == Language::Rust;
        let mut logs = Vec::new();

        if is_rust {
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: "   Compiling cortex-m-rt v0.7.3".into(),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: "   Compiling stm32f4xx-hal v0.21.0".into(),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("   Compiling {} v0.1.0 ({})", project.name, project.active_config),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Warning,
                message: "warning: variable `ticks` set but not read in src/main.rs:8:27".into(),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: "    Finished `dev` profile [optimized + debuginfo] target(s) in 1.42s".into(),
            });
        } else {
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("[1/4] Building C object CMakeFiles/{}.dir/src/main.c.o", project.name),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("[2/4] Building C object CMakeFiles/{}.dir/src/system_stm32f4xx.c.o", project.name),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("[3/4] Building ASM object CMakeFiles/{}.dir/src/startup_stm32f401xe.s.o", project.name),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("[4/4] Linking C executable {}.elf", project.name),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("arm-none-eabi-size {}.elf", project.name),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: "   text\t   data\t    bss\t    dec\t    hex\tfilename".into(),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!("  18432\t    512\t   4096\t  23040\t   5a00\t{}.elf", project.name),
            });
        }

        let map_sample = r#"
Memory Configuration

Name             Origin             Length             Attributes
FLASH            0x0000000008000000 0x0000000000080000 xr
RAM              0x0000000020000000 0x0000000000018000 xrw

Linker script and memory map

 .text.Reset_Handler
                0x0000000008000040       0x40 src/startup_stm32f401xe.o
 .text.SystemInit
                0x0000000008000080       0x120 src/system_stm32f4xx.o
 .text.main     0x00000000080001a0       0x64 src/main.o
 .text.SysTick_Handler
                0x0000000008000204       0x24 src/main.o
 .text.HAL_GPIO_TogglePin
                0x0000000008000228       0x48 src/stm32f4xx_hal_gpio.o
 .text.HAL_Delay
                0x0000000008000270       0x38 src/stm32f4xx_hal.o
 .rodata.str1.4 0x0000000008000800       0x80 src/main.o
 .data.counter  0x0000000020000000       0x04 src/main.o
 .bss.rx_buffer 0x0000000020000004       0x200 src/main.o
"#;
        let map_report = crate::map_parser::LinkerMapParser::parse_gnu_ld(map_sample);

        BuildResult {
            success: true,
            exit_code: 0,
            logs,
            diagnostics: Vec::new(),
            map_report: Some(map_report),
            artifact_path: Some(format!("build/{}/{}.elf", project.active_config, project.name)),
        }
    }
}

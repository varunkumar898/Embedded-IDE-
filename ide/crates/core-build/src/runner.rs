use crate::map_parser::LinkerMapReport;
use crate::Diagnostic;
use crate::DiagnosticParser;
use core_project::ProjectConfig;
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

impl BuildLogEntry {
    pub fn info(message: impl Into<String>) -> Self {
        Self {
            kind: BuildLogKind::Info,
            message: message.into(),
        }
    }
    pub fn error(message: impl Into<String>) -> Self {
        Self {
            kind: BuildLogKind::Error,
            message: message.into(),
        }
    }
    pub fn warning(message: impl Into<String>) -> Self {
        Self {
            kind: BuildLogKind::Warning,
            message: message.into(),
        }
    }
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
    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, RunnerError>;
    fn clean(&self, project: &ProjectConfig, project_dir: &Path) -> Result<(), RunnerError>;
}

/// CMake Build Runner for STM32 C/C++ firmware
pub struct CMakeBuildRunner;

impl CMakeBuildRunner {
    pub fn build_with_options<F>(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
        cancel_token: std::sync::Arc<std::sync::atomic::AtomicBool>,
        timeout: std::time::Duration,
        mut line_callback: F,
    ) -> Result<BuildResult, RunnerError>
    where
        F: FnMut(BuildLogEntry),
    {
        // CMake resolves a relative CMAKE_TOOLCHAIN_FILE against the build
        // directory, not against the process working directory. Anchor the
        // project path before deriving the build and toolchain paths so a
        // workspace-relative project_dir cannot produce a missing file.
        let project_dir = std::path::absolute(project_dir)?;
        let build_dir = project_dir.join("build").join(&project.active_config);
        std::fs::create_dir_all(&build_dir)?;

        let mut logs = Vec::new();

        // 1. Prepare directory and detect generator with explicit diagnostic logging
        let (generator, init_logs) =
            match crate::cmake::CMakeOrchestrator::prepare_build_directory_with_logs(
                &build_dir,
                &project.target.part_number,
                &project.target.family,
            ) {
                Ok(res) => res,
                Err(e) => {
                    let err_entry = BuildLogEntry::error(e.clone());
                    line_callback(err_entry.clone());
                    logs.push(err_entry);
                    return Ok(BuildResult {
                        success: false,
                        exit_code: -1,
                        logs,
                        diagnostics: Vec::new(),
                        map_report: None,
                        artifact_path: None,
                    });
                }
            };

        for msg in init_logs {
            let entry = if msg.contains("clean_stale_cache") {
                BuildLogEntry::warning(msg)
            } else {
                BuildLogEntry::info(msg)
            };
            line_callback(entry.clone());
            logs.push(entry);
        }

        let ninja_info = crate::cmake::CMakeOrchestrator::find_ninja_executable();

        // 2. Resolve cross-compiler for target MCU family
        let toolchain_info = core_toolchain::BundledToolchainManager::verify_family_toolchain(
            &project.target.family,
        );
        let gcc_path = match toolchain_info {
            core_toolchain::ToolchainVerificationResult::Found {
                path,
                tool_name,
                version,
                is_bundled,
                ..
            } => {
                let origin = if is_bundled { "Bundled" } else { "Local" };
                let msg = format!(
                    "[TOOLCHAIN] Verified {} {} ({}) at {}",
                    tool_name,
                    version,
                    origin,
                    path.display()
                );
                let entry = BuildLogEntry::info(msg);
                line_callback(entry.clone());
                logs.push(entry);
                path
            }
            core_toolchain::ToolchainVerificationResult::Missing {
                tool_name, reason, ..
            } => {
                let err_msg = format!(
                    "[TOOLCHAIN ERROR] Embedded cross-compiler '{}' is missing for target family '{}': {}. Refusing to fall back to host compiler.",
                    tool_name, project.target.family, reason
                );
                let entry = BuildLogEntry::error(err_msg);
                line_callback(entry.clone());
                logs.push(entry);
                return Ok(BuildResult {
                    success: false,
                    exit_code: -1,
                    logs,
                    diagnostics: Vec::new(),
                    map_report: None,
                    artifact_path: None,
                });
            }
        };

        // 3. Generate explicit CMake toolchain file forcing embedded cross-compilation
        let toolchain_file = build_dir.join("arm-none-eabi-toolchain.cmake");
        if let Err(e) =
            generate_arm_toolchain_file(&toolchain_file, &gcc_path, &project.target.core)
        {
            let err_entry =
                BuildLogEntry::error(format!("Failed to write CMake toolchain file: {e}"));
            line_callback(err_entry.clone());
            logs.push(err_entry);
            return Ok(BuildResult {
                success: false,
                exit_code: -1,
                logs,
                diagnostics: Vec::new(),
                map_report: None,
                artifact_path: None,
            });
        }

        // CMake keeps the cached compiler even when the toolchain file changes.
        // If a previous build used a host compiler (for example cc.exe), drop the
        // cache so this configure actually uses arm-none-eabi-gcc.
        if let Some(clean_msg) =
            crate::cmake::CMakeOrchestrator::clean_cache_if_compiler_mismatch(&build_dir, &gcc_path)
        {
            let clean_entry = BuildLogEntry::warning(clean_msg);
            line_callback(clean_entry.clone());
            logs.push(clean_entry);
        }

        let info_entry = BuildLogEntry::info(format!(
            "Configuring CMake with generator '{}' for STM32 target {} ({}) using toolchain file '{}'...",
            generator.name(),
            project.target.part_number,
            project.target.family,
            toolchain_file.display()
        ));
        line_callback(info_entry.clone());
        logs.push(info_entry);

        // 4. Configure: cmake -B <build_dir> -S <project_dir> -G <generator> -DCMAKE_TOOLCHAIN_FILE=...
        let toolchain_file_str = toolchain_file.to_string_lossy().replace('\\', "/");
        let mut config_cmd = Command::new("cmake");
        config_cmd
            .arg("-B")
            .arg(&build_dir)
            .arg("-S")
            .arg(&project_dir)
            .arg("-G")
            .arg(generator.name())
            .arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain_file_str))
            .arg(format!("-DCMAKE_BUILD_TYPE={}", project.active_config))
            .arg(format!(
                "-DEMBEDDED_IDE_TARGET_PART={}",
                project.target.part_number
            ))
            .arg(format!(
                "-DEMBEDDED_IDE_TARGET_FAMILY={}",
                project.target.family
            ))
            .arg("-DCMAKE_EXPORT_COMPILE_COMMANDS=ON");

        let mut extra_path_prefix = String::new();
        if let Some((ref ninja_path, _)) = ninja_info {
            config_cmd.arg(format!("-DCMAKE_MAKE_PROGRAM={}", ninja_path.display()));
            if let Some(parent) = ninja_path.parent() {
                extra_path_prefix.push_str(&format!("{};", parent.display()));
            }
        }
        if let Some(gcc_bin) = gcc_path.parent() {
            extra_path_prefix.push_str(&format!("{};", gcc_bin.display()));
        }
        if let Ok(rc_val) = std::env::var("RC") {
            if !std::path::Path::new(&rc_val).exists() {
                config_cmd.env_remove("RC");
            }
        }
        if !extra_path_prefix.is_empty() {
            let cur_path = std::env::var("PATH").unwrap_or_default();
            config_cmd.env("PATH", format!("{}{}", extra_path_prefix, cur_path));
        }

        let (config_code, config_logs, config_timed_out) =
            crate::cmake::CMakeOrchestrator::run_streaming(
                config_cmd,
                timeout,
                cancel_token.clone(),
                &mut line_callback,
            );

        logs.extend(config_logs);

        if config_code != 0 || config_timed_out {
            let err_msg = if config_timed_out {
                format!(
                    "CMake configuration timed out after {}s.",
                    timeout.as_secs()
                )
            } else {
                "CMake configuration failed. See logs above.".to_string()
            };
            let err_entry = BuildLogEntry::error(err_msg);
            line_callback(err_entry.clone());
            logs.push(err_entry);
            return Ok(BuildResult {
                success: false,
                exit_code: config_code,
                logs,
                diagnostics: Vec::new(),
                map_report: None,
                artifact_path: None,
            });
        }

        // 5. Build: cmake --build <build_dir>
        let build_start_entry = BuildLogEntry::info(format!(
            "Building target {} with '{}'...",
            project.target.part_number,
            generator.name()
        ));
        line_callback(build_start_entry.clone());
        logs.push(build_start_entry);

        let mut build_cmd = Command::new("cmake");
        build_cmd.args(["--build", build_dir.to_str().unwrap_or("build")]);
        if !extra_path_prefix.is_empty() {
            let cur_path = std::env::var("PATH").unwrap_or_default();
            build_cmd.env("PATH", format!("{}{}", extra_path_prefix, cur_path));
        }

        let (build_code, build_logs, build_timed_out) =
            crate::cmake::CMakeOrchestrator::run_streaming(
                build_cmd,
                timeout,
                cancel_token,
                &mut line_callback,
            );

        let mut combined_output = String::new();
        for l in &build_logs {
            combined_output.push_str(&l.message);
            combined_output.push('\n');
        }

        logs.extend(build_logs);

        let diagnostics = DiagnosticParser::parse_gcc_clang(&combined_output);

        // 6. Hard post-build architecture validation check
        let mut validation_success = build_code == 0 && !build_timed_out;
        let mut final_artifact_rel = None;

        if validation_success {
            let mut candidate_paths = vec![
                build_dir.join(format!("{}.elf", project.name)),
                build_dir.join(format!("{}.elf.exe", project.name)),
                build_dir.join(format!("{}.exe", project.name)),
                build_dir.join(&project.name),
            ];

            if let Some(cfg) = project.configs.get(&project.active_config) {
                let out_dir = project_dir.join(&cfg.output_dir);
                candidate_paths.push(out_dir.join(format!("{}.elf", project.name)));
                candidate_paths.push(out_dir.join(format!("{}.exe", project.name)));
            }

            let mut found_artifact = None;
            for cand in &candidate_paths {
                if cand.exists() && cand.is_file() {
                    found_artifact = Some(cand.clone());
                    break;
                }
            }

            if found_artifact.is_none() {
                if let Ok(entries) = std::fs::read_dir(&build_dir) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_file() {
                            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("");
                            if ext == "elf" || ext == "exe" {
                                found_artifact = Some(p);
                                break;
                            }
                        }
                    }
                }
            }

            if let Some(ref art_path) = found_artifact {
                match verify_embedded_binary(art_path) {
                    Ok(proof_msg) => {
                        let proof_entry =
                            BuildLogEntry::info(format!("[VALIDATION] {}", proof_msg));
                        line_callback(proof_entry.clone());
                        logs.push(proof_entry);
                        let rel = art_path.strip_prefix(&project_dir).unwrap_or(art_path);
                        final_artifact_rel = Some(rel.to_string_lossy().replace('\\', "/"));
                    }
                    Err(fail_msg) => {
                        let err_entry =
                            BuildLogEntry::error(format!("[VALIDATION ERROR] {}", fail_msg));
                        line_callback(err_entry.clone());
                        logs.push(err_entry);
                        validation_success = false;
                    }
                }
            } else {
                let note_entry = BuildLogEntry::info(format!(
                    "[BUILD] No executable binary found in {} (target may be library or custom command)",
                    build_dir.display()
                ));
                line_callback(note_entry.clone());
                logs.push(note_entry);
            }
        }

        let effective_exit_code = if validation_success {
            build_code
        } else if build_code == 0 {
            1
        } else {
            build_code
        };

        Ok(BuildResult {
            success: validation_success,
            exit_code: effective_exit_code,
            logs,
            diagnostics,
            map_report: None,
            artifact_path: final_artifact_rel,
        })
    }
}

impl BuildRunner for CMakeBuildRunner {
    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, RunnerError> {
        self.build_with_options(
            project,
            project_dir,
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            std::time::Duration::from_secs(120),
            |_| {},
        )
    }

    fn clean(&self, _project: &ProjectConfig, project_dir: &Path) -> Result<(), RunnerError> {
        let build_dir = project_dir.join("build");
        if build_dir.exists() {
            std::fs::remove_dir_all(build_dir)?;
        }
        Ok(())
    }
}

pub fn core_to_target_triple(core: &str) -> &'static str {
    let core_lower = core.to_lowercase();
    if core_lower.contains("m0") || core_lower.contains("m0+") {
        "thumbv6m-none-eabi"
    } else if core_lower.contains("m33") || core_lower.contains("m35") {
        "thumbv8m.main-none-eabihf"
    } else if core_lower.contains("m3") {
        "thumbv7m-none-eabi"
    } else if core_lower.contains("m4") || core_lower.contains("m7") {
        "thumbv7em-none-eabihf"
    } else {
        "thumbv7em-none-eabi"
    }
}

pub fn core_to_cpu_flags(core: &str) -> &'static str {
    let core_lower = core.to_lowercase();
    if core_lower.contains("m0+") || core_lower.contains("m0plus") {
        "-mcpu=cortex-m0plus -mthumb"
    } else if core_lower.contains("m0") {
        "-mcpu=cortex-m0 -mthumb"
    } else if core_lower.contains("m1") {
        "-mcpu=cortex-m1 -mthumb"
    } else if core_lower.contains("m33") {
        "-mcpu=cortex-m33 -mthumb"
    } else if core_lower.contains("m3") {
        "-mcpu=cortex-m3 -mthumb"
    } else if core_lower.contains("m4") {
        "-mcpu=cortex-m4 -mthumb"
    } else if core_lower.contains("m7") {
        "-mcpu=cortex-m7 -mthumb"
    } else {
        "-mcpu=cortex-m0 -mthumb"
    }
}

pub fn generate_arm_toolchain_file(
    toolchain_file_path: &Path,
    gcc_path: &Path,
    core: &str,
) -> Result<(), std::io::Error> {
    let bin_dir = gcc_path.parent().unwrap_or(Path::new("."));
    let bin_dir_str = bin_dir.to_string_lossy().replace('\\', "/");
    let cpu_flags = core_to_cpu_flags(core);
    let exe_suffix = std::env::consts::EXE_SUFFIX;

    let content = format!(
        r#"# Antigravity Embedded IDE - Auto-generated ARM Toolchain
set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_SYSTEM_PROCESSOR arm)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)

set(TOOLCHAIN_BIN_DIR "{bin_dir_str}")
set(CMAKE_C_COMPILER "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-gcc{exe_suffix}")
set(CMAKE_CXX_COMPILER "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-g++{exe_suffix}")
set(CMAKE_ASM_COMPILER "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-gcc{exe_suffix}")
set(CMAKE_OBJCOPY "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-objcopy{exe_suffix}" CACHE INTERNAL "objcopy")
set(CMAKE_OBJDUMP "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-objdump{exe_suffix}" CACHE INTERNAL "objdump")
set(CMAKE_SIZE "${{TOOLCHAIN_BIN_DIR}}/arm-none-eabi-size{exe_suffix}" CACHE INTERNAL "size")

set(CMAKE_EXECUTABLE_SUFFIX ".elf")
set(CMAKE_EXECUTABLE_SUFFIX_C ".elf")
set(CMAKE_EXECUTABLE_SUFFIX_CXX ".elf")
set(CMAKE_EXECUTABLE_SUFFIX_ASM ".elf")

set(CMAKE_C_FLAGS_INIT "{cpu_flags}")
set(CMAKE_CXX_FLAGS_INIT "{cpu_flags}")
set(CMAKE_ASM_FLAGS_INIT "{cpu_flags}")
set(CMAKE_EXE_LINKER_FLAGS_INIT "{cpu_flags} --specs=nano.specs --specs=nosys.specs -Wl,--gc-sections")

set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)
"#
    );

    if let Some(parent) = toolchain_file_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(toolchain_file_path, content)?;
    Ok(())
}

pub fn verify_embedded_binary(path: &Path) -> Result<String, String> {
    if !path.exists() {
        return Err(format!(
            "Artifact file does not exist at '{}'",
            path.display()
        ));
    }
    let metadata = std::fs::metadata(path)
        .map_err(|e| format!("Failed to read metadata for '{}': {e}", path.display()))?;
    if metadata.len() < 52 {
        return Err(format!(
            "Artifact '{}' is too small ({} bytes) to be a valid binary header",
            path.display(),
            metadata.len()
        ));
    }

    let bytes = std::fs::read(path).map_err(|e| {
        format!(
            "Failed to read artifact bytes from '{}': {e}",
            path.display()
        )
    })?;

    // 1. Hard check: Reject Windows PE executables (MZ header)
    if bytes.starts_with(b"MZ") {
        return Err(format!(
            "Architecture validation FAILED: Artifact '{}' is a Windows PE executable (MZ header). It was linked against the host OS runtime instead of targeting the bare-metal ARM Cortex-M MCU.",
            path.display()
        ));
    }

    // 2. Hard check: Must have ELF magic bytes (0x7F, 'E', 'L', 'F')
    if !bytes.starts_with(b"\x7FELF") {
        return Err(format!(
            "Architecture validation FAILED: Artifact '{}' does not have ELF magic bytes (found {:02x?}).",
            path.display(),
            &bytes[..4.min(bytes.len())]
        ));
    }

    // 3. Check ELF class: 1 = ELF32 (ARM Cortex-M is 32-bit architecture)
    if bytes[4] != 1 {
        return Err(format!(
            "Architecture validation FAILED: ELF class is {} (expected 1 for ELFCLASS32 on Cortex-M).",
            bytes[4]
        ));
    }

    // 4. Check ELF data encoding: 1 = 2's complement little-endian
    if bytes[5] != 1 {
        return Err(format!(
            "Architecture validation FAILED: ELF data encoding is {} (expected 1 for ELFDATA2LSB).",
            bytes[5]
        ));
    }

    // 5. Check e_machine (offset 18-19 in 32-bit ELF)
    // 0x28 (40 decimal) = EM_ARM
    let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    if machine != 0x0028 {
        return Err(format!(
            "Architecture validation FAILED: ELF machine architecture is 0x{:04x} ({}), expected 0x0028 (EM_ARM).",
            machine,
            match machine {
                0x03 => "x86",
                0x3e => "x86_64",
                0xb7 => "AArch64",
                0xf3 => "RISC-V",
                _ => "Unknown",
            }
        ));
    }

    // 6. Check for Windows DLL imports or strings (kernel32.dll, user32.dll, etc.)
    let dll_indicators = [
        b"KERNEL32" as &[u8],
        b"kernel32" as &[u8],
        b"USER32",
        b"user32",
        b"ADVAPI32",
        b"advapi32",
        b"msvcrt",
        b"ucrtbase",
    ];
    for ind in &dll_indicators {
        if bytes
            .windows(ind.len())
            .any(|w| w.eq_ignore_ascii_case(ind))
        {
            return Err(format!(
                "Architecture validation FAILED: Artifact '{}' contains references to Windows host DLL '{}'. It is not a clean bare-metal firmware image.",
                path.display(),
                String::from_utf8_lossy(ind)
            ));
        }
    }

    Ok(format!(
        "Verified ARM Cortex-M ELF32 little-endian executable (EM_ARM 0x0028, size: {} bytes, 0 Win32 imports)",
        bytes.len()
    ))
}

/// Cargo Build Runner for Rust Embedded Targets (thumbv7em, etc.)
pub struct CargoBuildRunner;

impl BuildRunner for CargoBuildRunner {
    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, RunnerError> {
        let mut logs = Vec::new();
        // Correctly derive target triple for all Cortex-M cores.
        // Cortex-M3 must NOT use the hf (hard-float) suffix — it has no FPU.
        let target_triple = core_to_target_triple(&project.target.core);

        logs.push(BuildLogEntry {
            kind: BuildLogKind::Info,
            message: format!("Executing: cargo build --target {}", target_triple),
        });

        let mut cmd = Command::new("cargo");
        cmd.current_dir(project_dir)
            .arg("build")
            .args(["--target", target_triple]);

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
            artifact_path: Some(format!(
                "target/{}/{}/{}",
                target_triple,
                project.active_config.to_lowercase(),
                project.name
            )),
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
/// for STM32 and other targets strictly in unit tests and automated verification.
#[cfg(test)]
use core_project::Language;

#[cfg(test)]
pub struct SimulatedBuildRunner;

#[cfg(test)]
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
                message: format!(
                    "   Compiling {} v0.1.0 ({})",
                    project.name, project.active_config
                ),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Warning,
                message: "warning: variable `ticks` set but not read in src/main.rs:8:27".into(),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: "    Finished `dev` profile [optimized + debuginfo] target(s) in 1.42s"
                    .into(),
            });
        } else {
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!(
                    "[1/4] Building C object CMakeFiles/{}.dir/src/main.c.o",
                    project.name
                ),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!(
                    "[2/4] Building C object CMakeFiles/{}.dir/src/system_stm32f4xx.c.o",
                    project.name
                ),
            });
            logs.push(BuildLogEntry {
                kind: BuildLogKind::Info,
                message: format!(
                    "[3/4] Building ASM object CMakeFiles/{}.dir/src/startup_stm32f401xe.s.o",
                    project.name
                ),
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
                message: format!(
                    "  18432\t    512\t   4096\t  23040\t   5a00\t{}.elf",
                    project.name
                ),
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
            artifact_path: Some(format!(
                "build/{}/{}.elf",
                project.active_config, project.name
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_core_to_target_triple_mapping() {
        // M0 / M0+
        assert_eq!(core_to_target_triple("Cortex-M0"), "thumbv6m-none-eabi");
        assert_eq!(core_to_target_triple("Cortex-M0+"), "thumbv6m-none-eabi");
        assert_eq!(core_to_target_triple("m0"), "thumbv6m-none-eabi");

        // M3 (must NOT have hf)
        assert_eq!(core_to_target_triple("Cortex-M3"), "thumbv7m-none-eabi");
        assert_eq!(core_to_target_triple("cortex-m3"), "thumbv7m-none-eabi");

        // M4 / M7
        assert_eq!(core_to_target_triple("Cortex-M4"), "thumbv7em-none-eabihf");
        assert_eq!(core_to_target_triple("Cortex-M4F"), "thumbv7em-none-eabihf");
        assert_eq!(core_to_target_triple("Cortex-M7"), "thumbv7em-none-eabihf");

        // M33 / M35
        assert_eq!(
            core_to_target_triple("Cortex-M33"),
            "thumbv8m.main-none-eabihf"
        );
        assert_eq!(
            core_to_target_triple("Cortex-M35P"),
            "thumbv8m.main-none-eabihf"
        );
    }

    #[test]
    fn test_core_to_cpu_flags_mapping() {
        assert_eq!(core_to_cpu_flags("Cortex-M0"), "-mcpu=cortex-m0 -mthumb");
        assert_eq!(
            core_to_cpu_flags("Cortex-M0+"),
            "-mcpu=cortex-m0plus -mthumb"
        );
        assert_eq!(core_to_cpu_flags("Cortex-M3"), "-mcpu=cortex-m3 -mthumb");
        assert_eq!(core_to_cpu_flags("Cortex-M4"), "-mcpu=cortex-m4 -mthumb");
        assert_eq!(core_to_cpu_flags("Cortex-M7"), "-mcpu=cortex-m7 -mthumb");
        assert_eq!(core_to_cpu_flags("Cortex-M33"), "-mcpu=cortex-m33 -mthumb");
    }

    #[test]
    fn test_generate_arm_toolchain_file_contents() {
        let temp_dir = std::env::temp_dir().join(format!("test_tc_gen_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        let tc_path = temp_dir.join("arm-none-eabi-toolchain.cmake");
        #[cfg(windows)]
        let (fake_gcc, expected_bin_dir, expected_c_compiler) = (
            std::path::PathBuf::from(r"C:\fake\toolchain\bin\arm-none-eabi-gcc.exe"),
            r#"set(TOOLCHAIN_BIN_DIR "C:/fake/toolchain/bin")"#,
            r#"set(CMAKE_C_COMPILER "${TOOLCHAIN_BIN_DIR}/arm-none-eabi-gcc.exe")"#,
        );
        #[cfg(not(windows))]
        let (fake_gcc, expected_bin_dir, expected_c_compiler) = (
            std::path::PathBuf::from("/fake/toolchain/bin/arm-none-eabi-gcc"),
            r#"set(TOOLCHAIN_BIN_DIR "/fake/toolchain/bin")"#,
            r#"set(CMAKE_C_COMPILER "${TOOLCHAIN_BIN_DIR}/arm-none-eabi-gcc")"#,
        );

        generate_arm_toolchain_file(&tc_path, &fake_gcc, "Cortex-M0")
            .expect("Failed to write toolchain file");
        assert!(tc_path.exists());

        let content = std::fs::read_to_string(&tc_path).expect("Failed to read toolchain file");
        assert!(content.contains("set(CMAKE_SYSTEM_NAME Generic)"));
        assert!(content.contains("set(CMAKE_SYSTEM_PROCESSOR arm)"));
        assert!(content.contains("set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)"));
        assert!(content.contains(expected_bin_dir));
        assert!(content.contains(expected_c_compiler));
        assert!(content.contains("-mcpu=cortex-m0 -mthumb"));
        assert!(content.contains("--specs=nano.specs --specs=nosys.specs"));
        assert!(content.contains("set(CMAKE_EXECUTABLE_SUFFIX \".elf\")"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_verify_embedded_binary_rejects_pe_windows_executable() {
        let temp_dir = std::env::temp_dir().join(format!("test_pe_rej_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let pe_path = temp_dir.join("fake_win32.exe");

        // Write a fake PE file: MZ header with KERNEL32.dll import
        let mut fake_pe = vec![0u8; 512];
        fake_pe[0] = b'M';
        fake_pe[1] = b'Z';
        fake_pe
            .extend_from_slice(b"This program cannot be run in DOS mode. KERNEL32.dll ExitProcess");
        std::fs::write(&pe_path, fake_pe).unwrap();

        let res = verify_embedded_binary(&pe_path);
        assert!(
            res.is_err(),
            "verify_embedded_binary must reject Windows PE executable"
        );
        let err = res.unwrap_err();
        assert!(err.contains("Windows PE executable (MZ header)"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_verify_embedded_binary_validates_arm_elf() {
        let temp_dir = std::env::temp_dir().join(format!("test_elf_val_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let elf_path = temp_dir.join("valid_firmware.elf");

        // Write a valid ARM ELF32 Little-Endian header (52 bytes minimum)
        let mut elf_header = vec![0u8; 128];
        elf_header[0] = 0x7F;
        elf_header[1] = b'E';
        elf_header[2] = b'L';
        elf_header[3] = b'F';
        elf_header[4] = 1; // ELFCLASS32
        elf_header[5] = 1; // ELFDATA2LSB (little endian)
        elf_header[6] = 1; // EV_CURRENT
        elf_header[16] = 2; // ET_EXEC
        elf_header[18] = 0x28; // e_machine = 0x0028 (EM_ARM)
        elf_header[19] = 0x00;

        std::fs::write(&elf_path, elf_header).unwrap();

        let res = verify_embedded_binary(&elf_path);
        assert!(
            res.is_ok(),
            "verify_embedded_binary must accept valid ARM ELF. Got error: {:?}",
            res.err()
        );
        let proof = res.unwrap();
        assert!(proof.contains("ARM Cortex-M ELF32 little-endian"));
        assert!(proof.contains("EM_ARM 0x0028"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_verify_embedded_binary_rejects_x86_64_elf() {
        let temp_dir = std::env::temp_dir().join(format!("test_elf_x64_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        let elf_path = temp_dir.join("x86_64_binary.elf");

        // Write an x86_64 ELF header: e_machine = 0x3E (62 decimal)
        let mut elf_header = vec![0u8; 128];
        elf_header[0] = 0x7F;
        elf_header[1] = b'E';
        elf_header[2] = b'L';
        elf_header[3] = b'F';
        elf_header[4] = 1; // ELFCLASS32
        elf_header[5] = 1; // ELFDATA2LSB
        elf_header[18] = 0x3E; // e_machine = 0x003e (x86_64)
        elf_header[19] = 0x00;

        std::fs::write(&elf_path, elf_header).unwrap();

        let res = verify_embedded_binary(&elf_path);
        assert!(
            res.is_err(),
            "verify_embedded_binary must reject non-ARM machine type"
        );
        let err = res.unwrap_err();
        assert!(
            err.contains("ELF machine architecture is 0x003e (x86_64), expected 0x0028 (EM_ARM)")
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

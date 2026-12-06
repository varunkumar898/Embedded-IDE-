use crate::runner::{BuildLogEntry, BuildLogKind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CMakeGenerator {
    Ninja,
    NMakeMakefiles,
    MinGWMakefiles,
    UnixMakefiles,
}

impl CMakeGenerator {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Ninja => "Ninja",
            Self::NMakeMakefiles => "NMake Makefiles",
            Self::MinGWMakefiles => "MinGW Makefiles",
            Self::UnixMakefiles => "Unix Makefiles",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheInspectionResult {
    Valid,
    NoCache,
    StaleGenerator { cached: String, expected: String },
    StaleTarget { cached: String, expected: String },
    StaleMissingPath(PathBuf),
}

pub struct CMakeOrchestrator;

impl CMakeOrchestrator {
    /// Checks if a command is executable on PATH
    pub fn is_command_available(cmd: &str) -> bool {
        #[cfg(target_os = "windows")]
        {
            Command::new("where.exe")
                .arg(cmd)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Command::new("which")
                .arg(cmd)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        }
    }

    /// Finds Ninja executable on PATH, bundled with app, or in well-known system directories
    pub fn find_ninja_executable() -> Option<(PathBuf, String)> {
        // 1. Check next to running executable (bundled copy)
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(parent) = exe_path.parent() {
                let bundled = parent.join("ninja.exe");
                if bundled.exists() {
                    return Some((bundled, "bundled next to IDE executable".to_string()));
                }
            }
        }

        // 2. Check PATH via where.exe / which
        #[cfg(target_os = "windows")]
        {
            if let Ok(output) = Command::new("where.exe").arg("ninja").output() {
                if output.status.success() {
                    if let Ok(s) = String::from_utf8(output.stdout) {
                        if let Some(first_line) = s.lines().next() {
                            let p = PathBuf::from(first_line.trim());
                            if p.exists() {
                                return Some((p, "found on PATH".to_string()));
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Ok(output) = Command::new("which").arg("ninja").output() {
                if output.status.success() {
                    if let Ok(s) = String::from_utf8(output.stdout) {
                        let p = PathBuf::from(s.trim());
                        if p.exists() {
                            return Some((p, "found on PATH".to_string()));
                        }
                    }
                }
            }
        }

        // 3. Search well-known install locations on Windows
        #[cfg(target_os = "windows")]
        {
            let mut candidates: Vec<PathBuf> = Vec::new();

            if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
                let py_base = PathBuf::from(&local_app_data)
                    .join("Programs")
                    .join("Python");
                if let Ok(entries) = std::fs::read_dir(&py_base) {
                    for entry in entries.flatten() {
                        let scripts_ninja = entry.path().join("Scripts").join("ninja.exe");
                        if scripts_ninja.exists() {
                            candidates.push(scripts_ninja);
                        }
                    }
                }
                candidates.push(PathBuf::from(&local_app_data).join("bin").join("ninja.exe"));
            }

            if let Ok(app_data) = std::env::var("APPDATA") {
                let py_base = PathBuf::from(&app_data).join("Python");
                if let Ok(entries) = std::fs::read_dir(&py_base) {
                    for entry in entries.flatten() {
                        let scripts_ninja = entry.path().join("Scripts").join("ninja.exe");
                        if scripts_ninja.exists() {
                            candidates.push(scripts_ninja);
                        }
                    }
                }
            }

            if let Ok(user_profile) = std::env::var("USERPROFILE") {
                candidates.push(
                    PathBuf::from(&user_profile)
                        .join(".cargo")
                        .join("bin")
                        .join("ninja.exe"),
                );
                candidates.push(PathBuf::from(&user_profile).join("bin").join("ninja.exe"));
            }

            candidates.push(PathBuf::from(r"C:\ninja\ninja.exe"));
            candidates.push(PathBuf::from(r"C:\Program Files\Ninja\ninja.exe"));
            candidates.push(PathBuf::from(r"C:\Program Files (x86)\Ninja\ninja.exe"));

            for cand in candidates {
                if cand.exists() {
                    let reason = format!("found at fixed location '{}'", cand.display());
                    return Some((cand, reason));
                }
            }
        }

        None
    }

    /// Selects the best available CMake generator with explicit reason
    pub fn detect_generator_with_reason() -> Result<(CMakeGenerator, String), String> {
        // 1. Prefer Ninja (recommended for cross-compiling on all platforms including Windows ARM64)
        if let Some((path, reason)) = Self::find_ninja_executable() {
            return Ok((
                CMakeGenerator::Ninja,
                format!("Ninja because {} ({})", reason, path.display()),
            ));
        }

        // 2. Check NMake (only valid if inside active Visual Studio developer environment)
        #[cfg(target_os = "windows")]
        {
            let has_vs_env = std::env::var("VCINSTALLDIR").is_ok()
                || std::env::var("VSINSTALLDIR").is_ok()
                || std::env::var("DevEnvDir").is_ok();

            if has_vs_env && Self::is_command_available("nmake") {
                return Ok((CMakeGenerator::NMakeMakefiles, "NMake because active Visual Studio developer environment (VCINSTALLDIR) detected and nmake is on PATH".to_string()));
            }
        }

        // 3. Fallback to MinGW / Unix Makefiles if available
        if Self::is_command_available("mingw32-make") {
            return Ok((
                CMakeGenerator::MinGWMakefiles,
                "MinGW Makefiles because mingw32-make found on PATH".to_string(),
            ));
        }
        if Self::is_command_available("make") {
            return Ok((
                CMakeGenerator::UnixMakefiles,
                "Unix Makefiles because make found on PATH".to_string(),
            ));
        }

        Err(
            "No suitable CMake build generator found on PATH or fixed install locations. Ninja is required for cross-compiling on Windows without Visual Studio. Please install Ninja ('pip install ninja' or via your package manager) or run from a Visual Studio Command Prompt."
                .into(),
        )
    }

    /// Selects the best available CMake generator, preferring Ninja
    pub fn detect_generator() -> Result<CMakeGenerator, String> {
        Self::detect_generator_with_reason().map(|(g, _)| g)
    }

    /// Inspects CMakeCache.txt and produces detailed diagnostic log lines
    pub fn inspect_cache_detailed(
        build_dir: &Path,
        expected_generator: CMakeGenerator,
        expected_part: &str,
        expected_family: &str,
    ) -> (CacheInspectionResult, String) {
        let cache_path = build_dir.join("CMakeCache.txt");
        if !cache_path.exists() {
            let log = format!(
                "[BUILD] inspect_cache: no existing cache at {}",
                cache_path.display()
            );
            return (CacheInspectionResult::NoCache, log);
        }

        let content = match std::fs::read_to_string(&cache_path) {
            Ok(c) => c,
            Err(_) => {
                let log = format!(
                    "[BUILD] inspect_cache: unreadable cache at {}",
                    cache_path.display()
                );
                return (CacheInspectionResult::NoCache, log);
            }
        };

        let mut cached_gen = None;
        let mut cached_part = None;
        let mut cached_family = None;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.is_empty() {
                continue;
            }

            if let Some(val) = trimmed.strip_prefix("CMAKE_GENERATOR:INTERNAL=") {
                cached_gen = Some(val.trim().to_string());
            } else if let Some(val) = trimmed.strip_prefix("EMBEDDED_IDE_TARGET_PART:INTERNAL=") {
                cached_part = Some(val.trim().to_string());
            } else if let Some(val) = trimmed.strip_prefix("EMBEDDED_IDE_TARGET_FAMILY:INTERNAL=") {
                cached_family = Some(val.trim().to_string());
            }

            // Check if cached tool paths still exist on disk (catch "no such file or directory" bugs)
            if trimmed.starts_with("CMAKE_MAKE_PROGRAM:FILEPATH=")
                || trimmed.starts_with("CMAKE_C_COMPILER:FILEPATH=")
                || trimmed.starts_with("CMAKE_COMMAND:INTERNAL=")
            {
                if let Some((_, path_str)) = trimmed.split_once('=') {
                    let path = PathBuf::from(path_str.trim());
                    if !path.as_os_str().is_empty() && !path.exists() {
                        let log = format!(
                            "[BUILD] inspect_cache: found stale missing tool path '{}' in {}",
                            path.display(),
                            cache_path.display()
                        );
                        return (CacheInspectionResult::StaleMissingPath(path), log);
                    }
                }
            }
        }

        let gen_str = cached_gen.as_deref().unwrap_or("unknown");
        let log = format!(
            "[BUILD] inspect_cache: found generator={} at {}",
            gen_str,
            cache_path.display()
        );

        // 1. Generator check
        if let Some(ref gen) = cached_gen {
            if gen != expected_generator.name() {
                return (
                    CacheInspectionResult::StaleGenerator {
                        cached: gen.clone(),
                        expected: expected_generator.name().to_string(),
                    },
                    log,
                );
            }
        }

        // 2. Target Part / Family check
        if let Some(ref part) = cached_part {
            if !part.eq_ignore_ascii_case(expected_part) {
                return (
                    CacheInspectionResult::StaleTarget {
                        cached: part.clone(),
                        expected: expected_part.to_string(),
                    },
                    log,
                );
            }
        }

        if let Some(ref fam) = cached_family {
            if !fam.eq_ignore_ascii_case(expected_family) {
                return (
                    CacheInspectionResult::StaleTarget {
                        cached: fam.clone(),
                        expected: expected_family.to_string(),
                    },
                    log,
                );
            }
        }

        (CacheInspectionResult::Valid, log)
    }

    /// Inspects CMakeCache.txt to detect stale generator, mismatched target, or missing file paths
    pub fn inspect_cache(
        build_dir: &Path,
        expected_generator: CMakeGenerator,
        expected_part: &str,
        expected_family: &str,
    ) -> CacheInspectionResult {
        Self::inspect_cache_detailed(
            build_dir,
            expected_generator,
            expected_part,
            expected_family,
        )
        .0
    }

    /// Cleans stale CMakeCache.txt and CMakeFiles directory, explaining why
    pub fn clean_stale_cache(build_dir: &Path, reason: &str) -> Result<String, std::io::Error> {
        let cache_file = build_dir.join("CMakeCache.txt");
        if cache_file.exists() {
            std::fs::remove_file(&cache_file)?;
        }
        let cmake_files = build_dir.join("CMakeFiles");
        if cmake_files.exists() {
            std::fs::remove_dir_all(&cmake_files)?;
        }
        Ok(format!(
            "[BUILD] clean_stale_cache: Cleaned stale CMake cache at {} (reason: {reason})",
            cache_file.display()
        ))
    }

    /// Reads the C compiler pinned by an existing CMakeCache.txt, if present.
    pub fn cached_c_compiler(build_dir: &Path) -> Option<String> {
        let content = std::fs::read_to_string(build_dir.join("CMakeCache.txt")).ok()?;
        content.lines().find_map(|line| {
            line.trim()
                .strip_prefix("CMAKE_C_COMPILER:")
                .and_then(|rest| rest.split_once('='))
                .map(|(_, value)| value.trim().to_string())
        })
    }

    /// Cleans the cache when it pins a different C compiler than the one the
    /// generated toolchain file specifies. CMake keeps the cached compiler even
    /// when CMAKE_TOOLCHAIN_FILE changes, which silently builds with a host
    /// compiler such as cc.exe instead of arm-none-eabi-gcc.
    pub fn clean_cache_if_compiler_mismatch(build_dir: &Path, expected: &Path) -> Option<String> {
        let cached = Self::cached_c_compiler(build_dir)?;
        if Self::same_tool_path(Path::new(&cached), expected) {
            return None;
        }
        Self::clean_stale_cache(
            build_dir,
            &format!(
                "C compiler mismatch: cached '{cached}', expected '{}'",
                expected.display()
            ),
        )
        .ok()
    }

    fn same_tool_path(a: &Path, b: &Path) -> bool {
        if let (Ok(canonical_a), Ok(canonical_b)) =
            (std::fs::canonicalize(a), std::fs::canonicalize(b))
        {
            return canonical_a == canonical_b;
        }
        a.to_string_lossy()
            .replace('\\', "/")
            .eq_ignore_ascii_case(&b.to_string_lossy().replace('\\', "/"))
    }

    /// Prepares build directory: verifies generator, auto-regenerates if cache is stale, and returns log messages
    pub fn prepare_build_directory_with_logs(
        build_dir: &Path,
        expected_part: &str,
        expected_family: &str,
    ) -> Result<(CMakeGenerator, Vec<String>), String> {
        let (generator, gen_reason) = Self::detect_generator_with_reason()?;
        let mut logs = Vec::new();
        logs.push(format!("[BUILD] generator selected: {gen_reason}"));

        std::fs::create_dir_all(build_dir)
            .map_err(|e| format!("Failed to create build dir: {e}"))?;

        let (inspection, inspect_log) =
            Self::inspect_cache_detailed(build_dir, generator, expected_part, expected_family);
        logs.push(inspect_log);

        match inspection {
            CacheInspectionResult::Valid | CacheInspectionResult::NoCache => {}
            CacheInspectionResult::StaleGenerator { cached, expected } => {
                let reason =
                    format!("generator mismatch: cached '{cached}', expected '{expected}'");
                if let Ok(clean_msg) = Self::clean_stale_cache(build_dir, &reason) {
                    logs.push(clean_msg);
                }
            }
            CacheInspectionResult::StaleTarget { cached, expected } => {
                let reason = format!("target mismatch: cached '{cached}', expected '{expected}'");
                if let Ok(clean_msg) = Self::clean_stale_cache(build_dir, &reason) {
                    logs.push(clean_msg);
                }
            }
            CacheInspectionResult::StaleMissingPath(p) => {
                let reason = format!("cached path '{}' does not exist", p.display());
                if let Ok(clean_msg) = Self::clean_stale_cache(build_dir, &reason) {
                    logs.push(clean_msg);
                }
            }
        }

        Ok((generator, logs))
    }

    /// Prepares build directory: verifies generator and auto-regenerates if cache is stale
    pub fn prepare_build_directory(
        build_dir: &Path,
        expected_part: &str,
        expected_family: &str,
    ) -> Result<(CMakeGenerator, Option<String>), String> {
        let (gen, logs) =
            Self::prepare_build_directory_with_logs(build_dir, expected_part, expected_family)?;
        let clean_msg = logs
            .into_iter()
            .find(|l| l.contains("clean_stale_cache: removing"));
        Ok((gen, clean_msg))
    }

    /// Kills a process tree completely
    pub fn kill_process_tree(pid: u32) {
        #[cfg(target_os = "windows")]
        {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = Command::new("kill")
                .args(["-9", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }

    /// Executes a command with line-by-line streaming, cancellation, and timeout protection
    pub fn run_streaming<F>(
        mut cmd: Command,
        timeout: Duration,
        cancel_token: Arc<AtomicBool>,
        mut line_callback: F,
    ) -> (i32, Vec<BuildLogEntry>, bool)
    where
        F: FnMut(BuildLogEntry),
    {
        use std::io::{BufRead, BufReader};

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child: Child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let entry = BuildLogEntry::error(format!("Failed to spawn process: {e}"));
                line_callback(entry.clone());
                return (-1, vec![entry], false);
            }
        };

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();

        let (tx, rx) = std::sync::mpsc::channel::<BuildLogEntry>();

        // Stdout reader thread
        if let Some(out) = stdout {
            let tx_out = tx.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx_out.send(BuildLogEntry::info(line));
                }
            });
        }

        // Stderr reader thread
        if let Some(err) = stderr {
            let tx_err = tx.clone();
            std::thread::spawn(move || {
                let reader = BufReader::new(err);
                for line in reader.lines().map_while(Result::ok) {
                    let kind = if line.contains("error") || line.contains("Error") {
                        BuildLogKind::Error
                    } else if line.contains("warning") || line.contains("Warning") {
                        BuildLogKind::Warning
                    } else {
                        BuildLogKind::Info
                    };
                    let _ = tx_err.send(BuildLogEntry {
                        kind,
                        message: line,
                    });
                }
            });
        }

        drop(tx);

        let mut all_logs = Vec::new();
        let start_time = Instant::now();
        let mut exit_code = -1;

        loop {
            // Drain incoming lines
            while let Ok(entry) = rx.try_recv() {
                line_callback(entry.clone());
                all_logs.push(entry);
            }

            // Check cancellation
            if cancel_token.load(Ordering::Relaxed) {
                let _ = child.kill();
                Self::kill_process_tree(pid);
                let entry = BuildLogEntry::error(
                    "[CANCEL] Operation cancelled by user. Terminated process tree.",
                );
                line_callback(entry.clone());
                all_logs.push(entry);
                let _ = child.wait();
                return (-2, all_logs, false);
            }

            // Check timeout
            if start_time.elapsed() >= timeout {
                let _ = child.kill();
                Self::kill_process_tree(pid);
                let entry = BuildLogEntry::error(format!(
                    "[TIMEOUT] Operation timed out after {}s. Terminated process tree.",
                    timeout.as_secs()
                ));
                line_callback(entry.clone());
                all_logs.push(entry);
                let _ = child.wait();
                return (-3, all_logs, true);
            }

            // Check process completion
            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_code = status.code().unwrap_or(0);
                    // Drain remaining lines
                    while let Ok(entry) = rx.recv_timeout(Duration::from_millis(50)) {
                        line_callback(entry.clone());
                        all_logs.push(entry);
                    }
                    break;
                }
                Ok(None) => {
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => {
                    let entry =
                        BuildLogEntry::error(format!("Error waiting on child process: {e}"));
                    line_callback(entry.clone());
                    all_logs.push(entry);
                    break;
                }
            }
        }

        (exit_code, all_logs, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generator_detection_finds_valid_or_explains() {
        let res = CMakeOrchestrator::detect_generator();
        match res {
            Ok(gen) => {
                assert!(
                    gen == CMakeGenerator::Ninja
                        || gen == CMakeGenerator::NMakeMakefiles
                        || gen == CMakeGenerator::MinGWMakefiles
                        || gen == CMakeGenerator::UnixMakefiles
                );
            }
            Err(e) => {
                assert!(e.contains("Ninja is required") || e.contains("No suitable CMake"));
            }
        }
    }

    #[test]
    fn test_stale_cmake_cache_detected_on_generator_mismatch() {
        let temp_dir = std::env::temp_dir().join("test_stale_cache_gen");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let cache_file = temp_dir.join("CMakeCache.txt");
        let fake_cache = "CMAKE_GENERATOR:INTERNAL=NMake Makefiles\nEMBEDDED_IDE_TARGET_PART:INTERNAL=STM32F401RE\n";
        std::fs::write(&cache_file, fake_cache).unwrap();

        // Expect Ninja generator
        let res = CMakeOrchestrator::inspect_cache(
            &temp_dir,
            CMakeGenerator::Ninja,
            "STM32F401RE",
            "STM32F4",
        );
        assert_eq!(
            res,
            CacheInspectionResult::StaleGenerator {
                cached: "NMake Makefiles".into(),
                expected: "Ninja".into(),
            }
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_stale_cmake_cache_detected_on_target_part_switch() {
        let temp_dir = std::env::temp_dir().join("test_stale_cache_target");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let cache_file = temp_dir.join("CMakeCache.txt");
        let fake_cache =
            "CMAKE_GENERATOR:INTERNAL=Ninja\nEMBEDDED_IDE_TARGET_PART:INTERNAL=STM32F401RE\n";
        std::fs::write(&cache_file, fake_cache).unwrap();

        // User switches target to STM32F030R8
        let res = CMakeOrchestrator::inspect_cache(
            &temp_dir,
            CMakeGenerator::Ninja,
            "STM32F030R8",
            "STM32F0",
        );
        assert_eq!(
            res,
            CacheInspectionResult::StaleTarget {
                cached: "STM32F401RE".into(),
                expected: "STM32F030R8".into(),
            }
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_stale_cmake_cache_detected_on_missing_referenced_path() {
        let temp_dir = std::env::temp_dir().join("test_stale_cache_missing_path");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let cache_file = temp_dir.join("CMakeCache.txt");
        let missing_path = temp_dir.join("nonexistent_compiler.exe");
        let fake_cache = format!(
            "CMAKE_GENERATOR:INTERNAL=Ninja\nCMAKE_C_COMPILER:FILEPATH={}\n",
            missing_path.display()
        );
        std::fs::write(&cache_file, fake_cache).unwrap();

        let res = CMakeOrchestrator::inspect_cache(
            &temp_dir,
            CMakeGenerator::Ninja,
            "STM32F401RE",
            "STM32F4",
        );
        assert_eq!(res, CacheInspectionResult::StaleMissingPath(missing_path));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_stale_cache_clean_and_regeneration() {
        let temp_dir = std::env::temp_dir().join("test_stale_clean");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let cmake_files = temp_dir.join("CMakeFiles");
        std::fs::create_dir_all(&cmake_files).unwrap();
        let cache_file = temp_dir.join("CMakeCache.txt");
        std::fs::write(&cache_file, "CMAKE_GENERATOR:INTERNAL=NMake Makefiles\n").unwrap();

        assert!(cache_file.exists());
        assert!(cmake_files.exists());

        let msg = CMakeOrchestrator::clean_stale_cache(&temp_dir, "generator changed").unwrap();
        assert!(!cache_file.exists(), "CMakeCache.txt must be deleted");
        assert!(
            !cmake_files.exists(),
            "CMakeFiles directory must be deleted"
        );
        assert!(msg.contains("Cleaned stale CMake cache"));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_clean_cache_if_compiler_mismatch() {
        let temp_dir = std::env::temp_dir().join("test_compiler_mismatch_cache");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(temp_dir.join("CMakeFiles")).unwrap();
        let cache_file = temp_dir.join("CMakeCache.txt");
        std::fs::write(
            &cache_file,
            "CMAKE_GENERATOR:INTERNAL=Ninja\nCMAKE_C_COMPILER:STRING=C:/msys64/ucrt64/bin/cc.exe\n",
        )
        .unwrap();

        let expected = PathBuf::from(
            "C:/Program Files (x86)/Arm GNU Toolchain arm-none-eabi/14.2 rel1/bin/arm-none-eabi-gcc.exe",
        );
        let msg = CMakeOrchestrator::clean_cache_if_compiler_mismatch(&temp_dir, &expected);
        assert!(
            msg.is_some(),
            "A host-compiler cache must be cleaned before configure"
        );
        assert!(!cache_file.exists(), "CMakeCache.txt must be deleted");
        assert!(
            !temp_dir.join("CMakeFiles").exists(),
            "CMakeFiles directory must be deleted"
        );

        // A matching compiler with different slash direction must be preserved.
        std::fs::create_dir_all(temp_dir.join("CMakeFiles")).unwrap();
        std::fs::write(
            &cache_file,
            format!(
                "CMAKE_C_COMPILER:STRING={}\n",
                expected.display().to_string().replace('/', "\\")
            ),
        )
        .unwrap();
        let msg = CMakeOrchestrator::clean_cache_if_compiler_mismatch(&temp_dir, &expected);
        assert!(
            msg.is_none(),
            "A matching compiler must not clean the cache"
        );
        assert!(cache_file.exists());

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_run_streaming_cancellation() {
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancel.clone();

        // Spawn a command that runs for 10s using cmake -E sleep
        let mut cmd = Command::new("cmake");
        cmd.args(["-E", "sleep", "10"]);

        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            cancel_clone.store(true, Ordering::Relaxed);
        });

        let (code, logs, timed_out) =
            CMakeOrchestrator::run_streaming(cmd, Duration::from_secs(5), cancel, |_| {});

        assert_eq!(code, -2, "Cancelled command should return -2");
        assert!(!timed_out);
        assert!(logs.iter().any(|l| l.message.contains("cancelled by user")));
    }
}

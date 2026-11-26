use crate::runner::{
    BuildLogEntry, BuildLogKind, BuildResult, BuildRunner, CMakeBuildRunner, CargoBuildRunner,
};
use crate::Diagnostic;
use core_project::{Language, ProjectConfig};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BuildBackendError {
    #[error("Local execution failed: {0}")]
    LocalExecution(String),
    #[error("Remote server communication failed: {0}")]
    RemoteNetwork(String),
    #[error("Build server not running. Start Docker Desktop, then click Retry.")]
    ServerUnavailable,
    #[error("Remote build failed with status {0}: {1}")]
    RemoteBuildFailure(i32, String),
    #[error("Authentication failed: invalid or missing API token")]
    Unauthorized,
    #[error("Project packaging error: {0}")]
    Packaging(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildBackendMode {
    Auto,
    Local,
    Remote,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteBuildConfig {
    pub server_url: String,
    pub auth_token: Option<String>,
    pub timeout_seconds: u32,
    pub active_mode: BuildBackendMode,
}

impl Default for RemoteBuildConfig {
    fn default() -> Self {
        let env_token = std::env::var("EMBEDDED_IDE_BUILD_TOKEN").ok();
        let env_url = std::env::var("EMBEDDED_IDE_SERVER_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());

        Self {
            server_url: env_url,
            auth_token: env_token,
            timeout_seconds: 90,
            active_mode: BuildBackendMode::Auto,
        }
    }
}

pub trait BuildBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, BuildBackendError>;
}

/// Local compilation backend (executes CMake, Ninja, Cargo, or simulated compiler)
pub struct LocalBuildBackend;

impl LocalBuildBackend {
    pub fn build_with_options<F>(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
        cancel_token: std::sync::Arc<std::sync::atomic::AtomicBool>,
        timeout: std::time::Duration,
        line_callback: F,
    ) -> Result<BuildResult, BuildBackendError>
    where
        F: FnMut(BuildLogEntry) + Send + 'static,
    {
        let runner_res = match project.language {
            Language::Rust => CargoBuildRunner.build(project, project_dir),
            Language::C | Language::Cpp => {
                if project_dir.join("CMakeLists.txt").exists() {
                    CMakeBuildRunner.build_with_options(
                        project,
                        project_dir,
                        cancel_token,
                        timeout,
                        line_callback,
                    )
                } else {
                    Err(crate::runner::RunnerError::Process(
                        "No CMakeLists.txt found for local C/C++ compilation. Use Remote build or create CMakeLists.txt.".into(),
                    ))
                }
            }
        };

        runner_res.map_err(|e| BuildBackendError::LocalExecution(e.to_string()))
    }
}

impl BuildBackend for LocalBuildBackend {
    fn name(&self) -> &'static str {
        "Local"
    }

    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, BuildBackendError> {
        let runner_res = match project.language {
            Language::Rust => CargoBuildRunner.build(project, project_dir),
            Language::C | Language::Cpp => {
                if project_dir.join("CMakeLists.txt").exists() {
                    CMakeBuildRunner.build(project, project_dir)
                } else {
                    Err(crate::runner::RunnerError::Process(
                        "No CMakeLists.txt found for local C/C++ compilation. Use Remote build or create CMakeLists.txt.".into(),
                    ))
                }
            }
        };

        runner_res.map_err(|e| BuildBackendError::LocalExecution(e.to_string()))
    }
}

/// Remote compilation backend (packages project, checks hash cache, sends to containerized server)
pub struct RemoteBuildBackend {
    pub config: RemoteBuildConfig,
}

impl RemoteBuildBackend {
    pub fn new(config: RemoteBuildConfig) -> Self {
        Self { config }
    }

    /// Compute cryptographic/deterministic hash across all source files and project config
    pub fn compute_source_hash(project_dir: &Path) -> Result<String, std::io::Error> {
        let mut hasher = DefaultHasher::new();
        let mut file_entries = Vec::new();

        collect_source_files(project_dir, project_dir, &mut file_entries)?;
        file_entries.sort_by(|a, b| a.0.cmp(&b.0));

        for (rel_path, content) in &file_entries {
            rel_path.hash(&mut hasher);
            content.hash(&mut hasher);
        }

        Ok(format!("{:016x}", hasher.finish()))
    }
}

fn collect_source_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), std::io::Error> {
    if current.is_dir() {
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();

            // Skip build output, version control, and temporary folders
            if name.starts_with('.') || name == "target" || name == "build" {
                continue;
            }

            if path.is_dir() {
                collect_source_files(root, &path, out)?;
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .map_err(|_| std::io::Error::other("Prefix error"))?
                    .to_string_lossy()
                    .replace('\\', "/");

                // Only include project configuration and source files
                let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                if matches!(
                    ext,
                    "c" | "h" | "cpp" | "hpp" | "s" | "S" | "rs" | "ld" | "toml" | "txt" | "mk"
                ) || name == "Makefile"
                    || name == "CMakeLists.txt"
                    || name == "Cargo.toml"
                {
                    if let Ok(bytes) = fs::read(&path) {
                        out.push((rel, bytes));
                    }
                }
            }
        }
    }
    Ok(())
}

impl BuildBackend for RemoteBuildBackend {
    fn name(&self) -> &'static str {
        "Remote"
    }

    fn build(
        &self,
        project: &ProjectConfig,
        project_dir: &Path,
    ) -> Result<BuildResult, BuildBackendError> {
        let source_hash = Self::compute_source_hash(project_dir)
            .map_err(|e| BuildBackendError::Packaging(e.to_string()))?;

        // 1. Check local artifact cache to avoid redundant builds
        let cache_dir = project_dir
            .join("build")
            .join("remote_cache")
            .join(&source_hash);
        let cached_artifact = cache_dir.join("firmware.elf");
        let cached_meta = cache_dir.join("meta.json");

        if cached_artifact.exists() && cached_meta.exists() {
            if let Ok(meta_bytes) = fs::read(&cached_meta) {
                if let Ok(mut res) = serde_json::from_slice::<BuildResult>(&meta_bytes) {
                    res.logs.insert(
                        0,
                        BuildLogEntry {
                            kind: BuildLogKind::Info,
                            message: format!(
                                "Cached build hit (hash: {}). Skipped remote compilation.",
                                &source_hash[..8]
                            ),
                        },
                    );
                    return Ok(res);
                }
            }
        }

        // 2. Package source files
        let mut files_map = HashMap::new();
        let mut collected = Vec::new();
        collect_source_files(project_dir, project_dir, &mut collected)
            .map_err(|e| BuildBackendError::Packaging(e.to_string()))?;

        for (rel, bytes) in collected {
            if let Ok(text) = String::from_utf8(bytes) {
                files_map.insert(rel, text);
            }
        }

        let build_system = match project.language {
            Language::Rust => "cargo",
            Language::C | Language::Cpp => {
                if project_dir.join("CMakeLists.txt").exists() {
                    "cmake"
                } else if project_dir.join("Makefile").exists() {
                    "makefile"
                } else {
                    "gcc"
                }
            }
        };

        let target_triple = crate::runner::core_to_target_triple(&project.target.core);

        let payload = serde_json::json!({
            "manifest": {
                "project_name": project.name,
                "target_mcu": project.target.part_number,
                "language": match project.language {
                    Language::C => "c",
                    Language::Cpp => "cpp",
                    Language::Rust => "rust",
                },
                "build_system": build_system,
                "build_type": project.active_config,
                "source_hash": source_hash,
                "target_triple": target_triple,
            },
            "files": files_map,
        });

        let payload_str = serde_json::to_string(&payload)
            .map_err(|e| BuildBackendError::Packaging(e.to_string()))?;

        let temp_payload_file = project_dir.join("build").join("remote_request.json");
        fs::create_dir_all(temp_payload_file.parent().unwrap())?;
        fs::write(&temp_payload_file, &payload_str)?;

        // 3. Dispatch to server via native Windows HTTP transport (curl with Schannel)
        let endpoint = format!(
            "{}/api/v1/build",
            self.config.server_url.trim_end_matches('/')
        );
        let mut curl_cmd = Command::new("curl.exe");
        curl_cmd.args([
            "-s",
            "-S",
            "-X",
            "POST",
            &endpoint,
            "-H",
            "Content-Type: application/json",
            "--max-time",
            &self.config.timeout_seconds.to_string(),
        ]);

        if let Some(ref token) = self.config.auth_token {
            curl_cmd.args(["-H", &format!("Authorization: Bearer {}", token)]);
        }

        curl_cmd.args([
            "--data-binary",
            &format!("@{}", temp_payload_file.display()),
        ]);

        let mut output = curl_cmd.output();
        if let Ok(ref out) = output {
            if (!out.status.success() || out.stdout.is_empty()) && endpoint.contains("localhost") {
                let alt_endpoint = endpoint.replace("localhost", "127.0.0.1");
                let mut alt_cmd = Command::new("curl.exe");
                alt_cmd.args([
                    "-s",
                    "-S",
                    "-X",
                    "POST",
                    &alt_endpoint,
                    "-H",
                    "Content-Type: application/json",
                    "--max-time",
                    &self.config.timeout_seconds.to_string(),
                ]);
                if let Some(ref token) = self.config.auth_token {
                    alt_cmd.args(["-H", &format!("Authorization: Bearer {}", token)]);
                }
                alt_cmd.args([
                    "--data-binary",
                    &format!("@{}", temp_payload_file.display()),
                ]);
                if let Ok(alt_out) = alt_cmd.output() {
                    if alt_out.status.success() && !alt_out.stdout.is_empty() {
                        output = Ok(alt_out);
                    }
                }
            }
        }
        let _ = fs::remove_file(&temp_payload_file);

        let out = match output {
            Ok(o) => o,
            Err(_) => {
                return Err(BuildBackendError::ServerUnavailable);
            }
        };

        let response_str = String::from_utf8_lossy(&out.stdout).to_string();

        if !out.status.success() || response_str.is_empty() {
            let err_msg = String::from_utf8_lossy(&out.stderr);
            if out.status.code() == Some(7)
                || err_msg.contains("Failed to connect")
                || err_msg.contains("Connection refused")
                || err_msg.contains("Could not resolve")
                || err_msg.contains("connection was refused")
            {
                return Err(BuildBackendError::ServerUnavailable);
            }
            return Err(BuildBackendError::RemoteNetwork(format!(
                "Remote build server communication failed: {}. Response: {}",
                err_msg, response_str
            )));
        }

        // 4. Parse server response
        let resp_json: serde_json::Value = serde_json::from_str(&response_str).map_err(|e| {
            BuildBackendError::RemoteNetwork(format!(
                "Invalid response JSON: {}. Raw: {}",
                e, response_str
            ))
        })?;

        let success = resp_json
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let exit_code = resp_json
            .get("exit_code")
            .and_then(|v| v.as_i64())
            .unwrap_or(1) as i32;

        let mut logs = Vec::new();
        if let Some(raw_logs) = resp_json.get("logs").and_then(|v| v.as_array()) {
            for l in raw_logs {
                let kind_str = l.get("kind").and_then(|v| v.as_str()).unwrap_or("Info");
                let msg = l.get("message").and_then(|v| v.as_str()).unwrap_or("");
                let kind = match kind_str {
                    "Error" => BuildLogKind::Error,
                    "Warning" => BuildLogKind::Warning,
                    _ => BuildLogKind::Info,
                };
                logs.push(BuildLogEntry {
                    kind,
                    message: msg.to_string(),
                });
            }
        }

        let mut diagnostics = Vec::new();
        if let Some(raw_diags) = resp_json.get("diagnostics").and_then(|v| v.as_array()) {
            for d in raw_diags {
                let file = d
                    .get("file")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let line = d.get("line").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let col = d.get("column").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
                let msg = d
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let sev_str = d
                    .get("severity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Error");
                let sev = match sev_str {
                    "Warning" => crate::DiagnosticSeverity::Warning,
                    "Note" => crate::DiagnosticSeverity::Note,
                    _ => crate::DiagnosticSeverity::Error,
                };
                let rule = d
                    .get("rule")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                diagnostics.push(Diagnostic {
                    severity: sev,
                    file,
                    line,
                    column: col,
                    message: msg,
                    rule,
                });
            }
        }

        // 5. Store binary artifact and cache
        let mut artifact_path = None;
        if success {
            fs::create_dir_all(&cache_dir)?;
            if let Some(b64) = resp_json.get("artifact_base64").and_then(|v| v.as_str()) {
                if !b64.is_empty() {
                    let name = resp_json
                        .get("artifact_name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("firmware.elf");
                    let dest = cache_dir.join(name);
                    let project_out = project_dir.join("build").join(name);

                    // Decode base64
                    let decoded = decode_simple_base64(b64);
                    if let Ok(ref bytes) = decoded {
                        let _ = fs::write(&dest, bytes);
                        let _ = fs::write(&project_out, bytes);
                        artifact_path = Some(project_out.to_string_lossy().to_string());
                    }
                }
            }

            // Also unpack .bin if returned
            if let Some(b64_bin) = resp_json.get("bin_base64").and_then(|v| v.as_str()) {
                if !b64_bin.is_empty() {
                    if let Ok(ref bytes) = decode_simple_base64(b64_bin) {
                        let _ = fs::write(project_dir.join("build").join("firmware.bin"), bytes);
                        let _ = fs::write(cache_dir.join("firmware.bin"), bytes);
                    }
                }
            }

            // Also unpack .hex if returned
            if let Some(b64_hex) = resp_json.get("hex_base64").and_then(|v| v.as_str()) {
                if !b64_hex.is_empty() {
                    if let Ok(ref bytes) = decode_simple_base64(b64_hex) {
                        let _ = fs::write(project_dir.join("build").join("firmware.hex"), bytes);
                        let _ = fs::write(cache_dir.join("firmware.hex"), bytes);
                    }
                }
            }
        }

        let res = BuildResult {
            success,
            exit_code,
            logs,
            diagnostics,
            map_report: None,
            artifact_path,
        };

        // Cache result
        if success {
            if let Ok(meta_json) = serde_json::to_vec(&res) {
                let _ = fs::write(cache_dir.join("meta.json"), meta_json);
            }
        }

        Ok(res)
    }
}

/// Fallback base64 decoder using simple alphabet lookup
fn decode_simple_base64(input: &str) -> Result<Vec<u8>, ()> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0;

    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return Err(()),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

/// Dynamic backend dispatcher
pub struct BuildBackendDispatcher;

impl BuildBackendDispatcher {
    pub fn select_backend(
        _config: &RemoteBuildConfig,
        _has_local_toolchain: bool,
    ) -> Box<dyn BuildBackend> {
        // Fully self-contained local compilation (Docker / Mini-Dock dependency eliminated)
        Box::new(LocalBuildBackend)
    }
}

/// Server health response JSON schema
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerHealthResponse {
    pub status: String,
    pub arch: Option<String>,
    pub auth_configured: Option<bool>,
    pub gcc_version: Option<String>,
    pub rust_version: Option<String>,
    pub cmake_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildServerStatus {
    Ready,
    ToolchainMissing,
    ToolchainFound,
    Scanning,
}

impl BuildServerStatus {
    pub fn banner_message(&self) -> Option<&'static str> {
        match self {
            Self::ToolchainMissing => Some("Required toolchain (arm-none-eabi-gcc, CMake, or Ninja) is missing. Check toolchains/ directory or install locally."),
            _ => None,
        }
    }
}

/// Evaluation function checking local/bundled toolchain readiness
pub fn evaluate_health_response(
    _http_status_code: Option<u16>,
    response_body: &str,
    toolchain_ok: bool,
) -> BuildServerStatus {
    if !toolchain_ok {
        return BuildServerStatus::ToolchainMissing;
    }
    if response_body.contains("not installed") || response_body.contains("missing") {
        return BuildServerStatus::ToolchainMissing;
    }
    BuildServerStatus::Ready
}

/// Pure local toolchain self-check (Docker / WSL / Mini-Dock dependency eliminated)
pub fn check_server_health(_server_url: &str, _auth_token: Option<&str>) -> BuildServerStatus {
    let check = core_toolchain::BundledToolchainManager::check_stm32_toolchain();
    if check.is_ready() {
        BuildServerStatus::Ready
    } else {
        BuildServerStatus::ToolchainMissing
    }
}

/// Compatibility wrapper
pub fn evaluate_build_server_status(
    health_ok: bool,
    _docker_installed: bool,
    _docker_running: bool,
) -> BuildServerStatus {
    if health_ok {
        BuildServerStatus::Ready
    } else {
        BuildServerStatus::ToolchainMissing
    }
}

/// Detect real toolchain status natively without shelling out to WSL or Docker
pub fn detect_build_server_status(server_url: &str, auth_token: Option<&str>) -> BuildServerStatus {
    check_server_health(server_url, auth_token)
}

/// Detects if arm-none-eabi-gcc is available on PATH.
/// Returns the version string (e.g. "arm-none-eabi-gcc (Arm GNU Toolchain 13.2.rel1) 13.2.1").
pub fn detect_local_gcc_version() -> Option<String> {
    let out = Command::new("arm-none-eabi-gcc")
        .arg("--version")
        .output()
        .ok()?;

    if out.status.success() {
        let stdout = String::from_utf8_lossy(&out.stdout);
        if let Some(first_line) = stdout.lines().next() {
            let trimmed = first_line.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Rate-limiting status tracker ensuring health checks run at most once per interval (10s)
#[derive(Debug, Clone)]
pub struct BuildServerDetector {
    pub status: BuildServerStatus,
    pub last_checked: Option<std::time::Instant>,
    pub check_interval: std::time::Duration,
    pub check_count: usize,
}

impl Default for BuildServerDetector {
    fn default() -> Self {
        Self::new(10)
    }
}

impl BuildServerDetector {
    pub fn new(interval_secs: u64) -> Self {
        Self {
            status: BuildServerStatus::Scanning,
            last_checked: None,
            check_interval: std::time::Duration::from_secs(interval_secs),
            check_count: 0,
        }
    }

    /// Check status if needed. Returns cached status if within check_interval. Never runs per frame.
    pub fn check_if_needed<F>(&mut self, checker: F) -> BuildServerStatus
    where
        F: FnOnce() -> BuildServerStatus,
    {
        let now = std::time::Instant::now();
        if let Some(last) = self.last_checked {
            if now.duration_since(last) < self.check_interval
                && self.status != BuildServerStatus::Scanning
            {
                return self.status;
            }
        }
        self.force_check(checker)
    }

    /// Force immediate check (startup or Retry button)
    pub fn force_check<F>(&mut self, checker: F) -> BuildServerStatus
    where
        F: FnOnce() -> BuildServerStatus,
    {
        self.last_checked = Some(std::time::Instant::now());
        self.check_count += 1;
        self.status = checker();
        self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base64_decode() {
        let data = "SGVsbG8gRW1iZWRkZWQgV29ybGQ=";
        let dec = decode_simple_base64(data).unwrap();
        assert_eq!(String::from_utf8(dec).unwrap(), "Hello Embedded World");
    }

    #[test]
    fn test_remote_build_config_defaults() {
        let cfg = RemoteBuildConfig::default();
        assert_eq!(cfg.active_mode, BuildBackendMode::Auto);
        assert!(!cfg.server_url.is_empty());
    }

    #[test]
    fn test_backend_dispatcher_always_local() {
        let cfg = RemoteBuildConfig::default();
        let b1 = BuildBackendDispatcher::select_backend(&cfg, true);
        assert_eq!(b1.name(), "Local");

        let b2 = BuildBackendDispatcher::select_backend(&cfg, false);
        assert_eq!(b2.name(), "Local");
    }

    #[test]
    fn test_build_server_status_evaluation_all_states() {
        // Ready
        assert_eq!(
            evaluate_health_response(Some(200), "{\"status\": \"ready\"}", true),
            BuildServerStatus::Ready
        );
        assert_eq!(BuildServerStatus::Ready.banner_message(), None);

        // ToolchainMissing
        assert_eq!(
            evaluate_health_response(Some(200), "{\"status\": \"missing\"}", true),
            BuildServerStatus::ToolchainMissing
        );
        assert_eq!(
            BuildServerStatus::ToolchainMissing.banner_message(),
            Some("Required toolchain (arm-none-eabi-gcc, CMake, or Ninja) is missing. Check toolchains/ directory or install locally.")
        );

        // Not OK toolchain
        assert_eq!(
            evaluate_health_response(None, "", false),
            BuildServerStatus::ToolchainMissing
        );
    }

    #[test]
    fn test_detector_rate_limiting_runs_at_most_once_per_interval() {
        let mut detector = BuildServerDetector::new(10);
        assert_eq!(detector.check_count, 0);

        // First check runs
        let s1 = detector.check_if_needed(|| BuildServerStatus::Ready);
        assert_eq!(s1, BuildServerStatus::Ready);
        assert_eq!(detector.check_count, 1);

        // Immediate subsequent checks within 10s interval do NOT trigger the closure
        let s2 = detector.check_if_needed(|| panic!("Should not be called within interval"));
        assert_eq!(s2, BuildServerStatus::Ready);
        assert_eq!(detector.check_count, 1);

        // Force check (e.g. Retry button) DOES trigger check
        let s3 = detector.force_check(|| BuildServerStatus::ToolchainMissing);
        assert_eq!(s3, BuildServerStatus::ToolchainMissing);
        assert_eq!(detector.check_count, 2);
    }
}

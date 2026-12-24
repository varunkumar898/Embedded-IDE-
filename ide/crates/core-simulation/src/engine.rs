//! ngspice execution engine, version detection, and simulation results parser.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NgspiceStatus {
    Found {
        version: String,
        path: PathBuf,
        is_bundled: bool,
    },
    Missing {
        reason: String,
    },
}

impl NgspiceStatus {
    pub fn is_available(&self) -> bool {
        matches!(self, NgspiceStatus::Found { .. })
    }

    pub fn display_badge(&self) -> String {
        match self {
            NgspiceStatus::Found {
                version,
                is_bundled,
                ..
            } => {
                let tag = if *is_bundled { "Bundled" } else { "System" };
                let clean_ver = version.strip_prefix("ngspice-").unwrap_or(version.as_str());
                format!("ngspice-{} ({})", clean_ver, tag)
            }
            NgspiceStatus::Missing { reason } => {
                format!("ngspice (Missing: {})", reason)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DcOperatingPointResult {
    pub node_voltages: HashMap<String, f64>,
    pub branch_currents: HashMap<String, f64>,
    pub raw_stdout: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WaveformTrace {
    pub name: String,
    pub unit: String,
    pub points: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TransientResult {
    pub time_points: Vec<f64>,
    pub traces: HashMap<String, Vec<f64>>,
    pub raw_stdout: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AcSweepResult {
    pub freq_points: Vec<f64>,
    pub traces: HashMap<String, Vec<f64>>,
    pub raw_stdout: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SimulationOutput {
    DcOp(DcOperatingPointResult),
    Transient(TransientResult),
    AcSweep(AcSweepResult),
}

pub struct NgspiceEngine;

impl NgspiceEngine {
    /// Resolves the application install base directory
    pub fn base_app_dir() -> PathBuf {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        if cwd.join("toolchains").exists() {
            return cwd;
        }
        if let Ok(exe) = std::env::current_exe() {
            let mut curr = exe.as_path();
            while let Some(parent) = curr.parent() {
                if parent.join("toolchains").exists() {
                    return parent.to_path_buf();
                }
                curr = parent;
            }
        }
        cwd
    }

    /// Bundled toolchains directory: `<AppDir>/toolchains/`
    pub fn toolchains_root() -> PathBuf {
        Self::base_app_dir().join("toolchains")
    }

    /// Check and detect ngspice binary (bundled or system)
    pub fn detect() -> NgspiceStatus {
        let bundled_con = Self::toolchains_root()
            .join("ngspice")
            .join("44")
            .join("bin")
            .join("ngspice_con.exe");
        if bundled_con.exists() {
            if let Some(ver) = Self::probe_version(&bundled_con) {
                return NgspiceStatus::Found {
                    version: ver,
                    path: bundled_con,
                    is_bundled: true,
                };
            }
        }

        let bundled_gui = Self::toolchains_root()
            .join("ngspice")
            .join("44")
            .join("bin")
            .join("ngspice.exe");
        if bundled_gui.exists() {
            if let Some(ver) = Self::probe_version(&bundled_gui) {
                return NgspiceStatus::Found {
                    version: ver,
                    path: bundled_gui,
                    is_bundled: true,
                };
            }
        }

        // Prefer console binaries for batch/probe execution. On Windows the
        // GUI `ngspice.exe` can stay open indefinitely when invoked with `-v`.
        let standard_paths = [
            r"C:\ProgramData\chocolatey\bin\ngspice_con.exe",
            r"C:\ProgramData\chocolatey\lib\ngspice\tools\Spice64\bin\ngspice_con.exe",
            r"C:\Spice64\bin\ngspice_con.exe",
            r"C:\Program Files\KiCad\8.0\bin\ngspice.exe",
            r"C:\Program Files\KiCad\7.0\bin\ngspice.exe",
            r"C:\Spice64\bin\ngspice.exe",
        ];
        for p_str in standard_paths {
            let p = PathBuf::from(p_str);
            if p.exists() {
                if let Some(ver) = Self::probe_version(&p) {
                    return NgspiceStatus::Found {
                        version: ver,
                        path: p,
                        is_bundled: false,
                    };
                }
            }
        }

        // Check system PATH
        if let Ok(path) = which::which("ngspice_con") {
            if let Some(ver) = Self::probe_version(&path) {
                return NgspiceStatus::Found {
                    version: ver,
                    path,
                    is_bundled: false,
                };
            }
        }
        if let Ok(path) = which::which("ngspice") {
            if let Some(ver) = Self::probe_version(&path) {
                return NgspiceStatus::Found {
                    version: ver,
                    path,
                    is_bundled: false,
                };
            }
        }

        NgspiceStatus::Missing {
            reason: "ngspice executable not found in bundled toolchains, standard install locations, or PATH.".into(),
        }
    }

    /// Probe ngspice version by running `-v`, bounded so a GUI build cannot hang.
    pub fn probe_version(exe_path: &Path) -> Option<String> {
        use std::io::Read;
        use std::process::Stdio;
        use std::time::{Duration, Instant};

        let mut child = Command::new(exe_path)
            .arg("-v")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;

        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Ok(None) | Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }

        let mut stdout = String::new();
        let mut stderr = String::new();
        if let Some(mut out) = child.stdout.take() {
            let _ = out.read_to_string(&mut stdout);
        }
        if let Some(mut err) = child.stderr.take() {
            let _ = err.read_to_string(&mut stderr);
        }
        let text = format!("{stdout}\n{stderr}");

        for line in text.lines() {
            if line.contains("ngspice-") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                for p in parts {
                    if p.starts_with("ngspice-") {
                        return Some(p.trim_matches(':').to_string());
                    }
                }
                return Some("ngspice".to_string());
            }
        }
        Some("ngspice".to_string())
    }

    /// Execute SPICE netlist in batch mode and parse results
    pub fn run_simulation(
        netlist: &str,
        is_tran: bool,
        is_ac: bool,
    ) -> Result<SimulationOutput, String> {
        let status = Self::detect();
        let exe_path = match status {
            NgspiceStatus::Found { path, .. } => path,
            NgspiceStatus::Missing { reason } => {
                return Err(format!("Cannot run simulation: {reason}"))
            }
        };

        let temp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create tempdir: {e}"))?;
        let netlist_path = temp_dir.path().join("circuit.cir");
        std::fs::write(&netlist_path, netlist)
            .map_err(|e| format!("Failed to write netlist file: {e}"))?;

        let output = Command::new(&exe_path)
            .arg("-b")
            .arg(&netlist_path)
            .current_dir(temp_dir.path())
            .output()
            .map_err(|e| format!("Failed to execute ngspice process: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if stdout.contains("Error:") || stderr.contains("Error:") {
            let err_line = stdout
                .lines()
                .chain(stderr.lines())
                .find(|l| l.contains("Error:"))
                .unwrap_or("Unknown SPICE error");
            if let Some(advice) = crate::sanitiser::diagnose_convergence_failure(&stdout, &stderr) {
                return Err(format!(
                    "SPICE simulation failed ({}): {} — Hint: {} [Retry with: {}]",
                    advice.cause, err_line, advice.hint, advice.retry_options
                ));
            }
            return Err(format!("SPICE simulation failed: {err_line}"));
        }

        if is_tran {
            let tran_dat = temp_dir.path().join("output_tran.dat");
            if tran_dat.exists() {
                let dat_text = std::fs::read_to_string(&tran_dat)
                    .map_err(|e| format!("Failed to read transient output data: {e}"))?;
                let tran_res = Self::parse_wrdata_output(&dat_text, &stdout);
                return Ok(SimulationOutput::Transient(tran_res));
            }
        } else if is_ac {
            let ac_dat = temp_dir.path().join("output_ac.dat");
            if ac_dat.exists() {
                let dat_text = std::fs::read_to_string(&ac_dat)
                    .map_err(|e| format!("Failed to read AC sweep output data: {e}"))?;
                let ac_res = Self::parse_wrdata_output(&dat_text, &stdout);
                return Ok(SimulationOutput::AcSweep(AcSweepResult {
                    freq_points: ac_res.time_points,
                    traces: ac_res.traces,
                    raw_stdout: stdout,
                }));
            }
        }

        // Default or fallback to DC Operating Point parse
        let dc_res = Self::parse_dc_op_output(&stdout);
        Ok(SimulationOutput::DcOp(dc_res))
    }

    /// Execute a strictly sanitised SPICE netlist in batch mode with binary rawfile (`-r`) output.
    pub fn run_sanitised_rawfile(netlist: &str) -> Result<crate::rawfile::RawFile, String> {
        let clean = crate::sanitiser::sanitize_netlist(
            netlist,
            &[],
            crate::sanitiser::DEFAULT_MAX_NETLIST_BYTES,
        )
        .map_err(|e| e.to_string())?;

        let status = Self::detect();
        let exe_path = match status {
            NgspiceStatus::Found { path, .. } => path,
            NgspiceStatus::Missing { reason } => {
                return Err(format!("Cannot run simulation: {reason}"))
            }
        };

        let temp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create tempdir: {e}"))?;
        let netlist_path = temp_dir.path().join("circuit.cir");
        let raw_path = temp_dir.path().join("output.raw");
        std::fs::write(&netlist_path, &clean)
            .map_err(|e| format!("Failed to write netlist file: {e}"))?;

        let output = Command::new(&exe_path)
            .arg("-b")
            .arg("-r")
            .arg(&raw_path)
            .arg(&netlist_path)
            .current_dir(temp_dir.path())
            .output()
            .map_err(|e| format!("Failed to execute ngspice process: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        if !raw_path.exists() {
            if let Some(advice) = crate::sanitiser::diagnose_convergence_failure(&stdout, &stderr) {
                return Err(format!(
                    "SPICE rawfile failed ({}): {} [Retry with: {}]",
                    advice.cause, advice.hint, advice.retry_options
                ));
            }
            return Err(format!("ngspice did not produce rawfile:\n{stderr}"));
        }
        let bytes =
            std::fs::read(&raw_path).map_err(|e| format!("Failed to read ngspice rawfile: {e}"))?;
        crate::rawfile::RawFile::parse_bytes(&bytes)
    }

    /// Parse DC operating point text from stdout
    pub fn parse_dc_op_output(stdout: &str) -> DcOperatingPointResult {
        let mut node_voltages = HashMap::new();
        let mut branch_currents = HashMap::new();

        let mut in_voltage_section = false;
        let mut in_current_section = false;

        for line in stdout.lines() {
            let trimmed = line.trim();

            if trimmed.contains("Node") && trimmed.contains("Voltage") {
                in_voltage_section = true;
                in_current_section = false;
                continue;
            }
            if trimmed.contains("Source") && trimmed.contains("Current") {
                in_voltage_section = false;
                in_current_section = true;
                continue;
            }
            if trimmed.starts_with("Resistor models")
                || trimmed.starts_with("Diode models")
                || trimmed.is_empty()
            {
                in_voltage_section = false;
                in_current_section = false;
            }

            // Direct print lines (e.g. "v(2) = 8.163265e+00", "i(vcc) = -1.42392e-02")
            if trimmed.contains('=')
                && (trimmed.starts_with("v(")
                    || trimmed.starts_with("V(")
                    || trimmed.starts_with("i(")
                    || trimmed.starts_with("I("))
            {
                let parts: Vec<&str> = trimmed.split('=').collect();
                if parts.len() == 2 {
                    let key = parts[0].trim().to_uppercase();
                    if let Ok(val) = parts[1].trim().parse::<f64>() {
                        if key.starts_with("V(") {
                            let node = key
                                .trim_start_matches("V(")
                                .trim_end_matches(')')
                                .to_string();
                            node_voltages.insert(node, val);
                        } else if key.starts_with("I(") {
                            let src = key
                                .trim_start_matches("I(")
                                .trim_end_matches(')')
                                .to_string();
                            branch_currents.insert(src, val);
                        }
                    }
                }
            }

            // Table format lines (e.g. "V(2)    5.000000e+00")
            let cols: Vec<&str> = trimmed.split_whitespace().collect();
            if cols.len() >= 2 {
                let first = cols[0].to_uppercase();
                let last = cols[cols.len() - 1];
                if let Ok(val) = last.parse::<f64>() {
                    if in_voltage_section && first.starts_with("V(") {
                        let node = first
                            .trim_start_matches("V(")
                            .trim_end_matches(')')
                            .to_string();
                        node_voltages.insert(node, val);
                    } else if in_current_section && first.ends_with("#BRANCH") {
                        let src = first.trim_end_matches("#BRANCH").to_string();
                        branch_currents.insert(src, val);
                    }
                }
            }
        }

        DcOperatingPointResult {
            node_voltages,
            branch_currents,
            raw_stdout: stdout.to_string(),
        }
    }

    /// Parse wrdata format (space/tab-delimited columns: time, v1, time, v2...)
    pub fn parse_wrdata_output(dat_text: &str, stdout: &str) -> TransientResult {
        let mut time_points = Vec::new();
        let mut traces: HashMap<String, Vec<f64>> = HashMap::new();

        for line in dat_text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('*') {
                continue;
            }

            let cols: Vec<f64> = trimmed
                .split_whitespace()
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();

            if cols.len() >= 2 {
                time_points.push(cols[0]);
                // In wrdata with multiple vectors, ngspice outputs: t, v1, t, v2, t, v3...
                let mut trace_idx = 1;
                let mut i = 1;
                while i < cols.len() {
                    let val = cols[i];
                    let trace_name = format!("trace_{trace_idx}");
                    traces.entry(trace_name).or_default().push(val);
                    trace_idx += 1;
                    i += 2; // skip repeated time column if present
                    if i >= cols.len() && cols.len() % 2 == 1 {
                        break;
                    }
                }
            }
        }

        TransientResult {
            time_points,
            traces,
            raw_stdout: stdout.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ngspice_detection() {
        let status = NgspiceEngine::detect();
        match status {
            NgspiceStatus::Found {
                version,
                path,
                is_bundled,
            } => {
                assert!(
                    version.contains("ngspice"),
                    "Version should identify ngspice, got: {}",
                    version
                );
                assert!(
                    path.exists(),
                    "Detected ngspice path must exist: {}",
                    path.display()
                );
                assert_eq!(
                    is_bundled,
                    path.starts_with(NgspiceEngine::toolchains_root()),
                    "is_bundled must match whether {} is under the bundled toolchains root",
                    path.display()
                );
            }
            NgspiceStatus::Missing { reason } => {
                panic!("ngspice should be detected: {}", reason);
            }
        }
    }
}

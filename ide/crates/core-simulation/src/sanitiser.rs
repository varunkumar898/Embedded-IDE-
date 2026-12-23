//! Mandatory SPICE netlist sanitiser, model manager, and convergence diagnostics.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const DEFAULT_MAX_NETLIST_BYTES: usize = 2 * 1024 * 1024;

/// Physics accuracy badge required across all models and simulation results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AccuracyBadge {
    DatasheetGrade,
    VendorModel,
    Macromodel,
    #[default]
    Behavioral,
    Approximation,
}

impl AccuracyBadge {
    pub fn label(self) -> &'static str {
        match self {
            Self::DatasheetGrade => "DatasheetGrade",
            Self::VendorModel => "VendorModel",
            Self::Macromodel => "Macromodel",
            Self::Behavioral => "Behavioral",
            Self::Approximation => "Approximation",
        }
    }
}

/// Imported SPICE `.lib` / `.mod` / `.subckt` entry with provenance & licence metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpiceModelEntry {
    pub name: String,
    pub pins: Vec<String>,
    pub source_file: String,
    pub license_note: String,
    pub accuracy: AccuracyBadge,
    pub sanitized_body: String,
}

/// Parse `.subckt <NAME> <PIN1> <PIN2> ...` pin order from a SPICE model file.
pub fn parse_subckt_pins(spice_text: &str) -> Option<(String, Vec<String>)> {
    for raw in spice_text.lines() {
        let line = raw.trim();
        if line.to_ascii_lowercase().starts_with(".subckt ") {
            let mut parts = line.split_whitespace();
            let _kw = parts.next()?;
            let name = parts.next()?.to_string();
            let pins: Vec<String> = parts
                .take_while(|tok| !tok.contains('='))
                .map(|s| s.to_string())
                .collect();
            return Some((name, pins));
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SanitizeError {
    TooLarge { bytes: usize, max_bytes: usize },
    ForbiddenControlBlock { line_num: usize },
    ForbiddenShellCommand { line_num: usize, line: String },
    UnsafeIncludePath { line_num: usize, path: String },
}

impl std::fmt::Display for SanitizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { bytes, max_bytes } => {
                write!(f, "Netlist size ({bytes} B) exceeds limit ({max_bytes} B)")
            }
            Self::ForbiddenControlBlock { line_num } => {
                write!(
                    f,
                    "Forbidden .control/.endc block at line {line_num} (hostile input rejected)"
                )
            }
            Self::ForbiddenShellCommand { line_num, line } => {
                write!(
                    f,
                    "Forbidden shell/system command at line {line_num}: {line}"
                )
            }
            Self::UnsafeIncludePath { line_num, path } => {
                write!(
                    f,
                    "Unsafe .include/.lib path at line {line_num} (outside allowed roots): {path}"
                )
            }
        }
    }
}

/// Mandatory sanitiser run before any netlist or plugin SPICE fragment reaches ngspice.
pub fn sanitize_netlist(
    netlist: &str,
    allowed_roots: &[&Path],
    max_bytes: usize,
) -> Result<String, SanitizeError> {
    if netlist.len() > max_bytes {
        return Err(SanitizeError::TooLarge {
            bytes: netlist.len(),
            max_bytes,
        });
    }

    for (idx, raw_line) in netlist.lines().enumerate() {
        let line_num = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('*') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let first_tok = lower.split_whitespace().next().unwrap_or("");

        if matches!(first_tok, ".control" | ".endc" | "control" | "endc") {
            return Err(SanitizeError::ForbiddenControlBlock { line_num });
        }
        if matches!(first_tok, "shell" | "system" | "exec" | "source") {
            return Err(SanitizeError::ForbiddenShellCommand {
                line_num,
                line: trimmed.to_string(),
            });
        }
        if matches!(first_tok, ".include" | ".inc" | ".lib") {
            let arg = trimmed[first_tok.len()..]
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            // Extract path token (`.lib <path> [section]`)
            let path_str = arg.split_whitespace().next().unwrap_or("");
            if path_str.contains("..") || path_str.starts_with("\\\\") {
                return Err(SanitizeError::UnsafeIncludePath {
                    line_num,
                    path: path_str.to_string(),
                });
            }
            let p = Path::new(path_str);
            if p.is_absolute() {
                let allowed = allowed_roots.iter().any(|root| p.starts_with(root));
                if !allowed {
                    return Err(SanitizeError::UnsafeIncludePath {
                        line_num,
                        path: path_str.to_string(),
                    });
                }
            }
        }
    }

    Ok(netlist.to_string())
}

/// Plain-language convergence failure diagnosis and one-click retry `.options`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvergenceAdvice {
    pub cause: String,
    pub hint: String,
    pub retry_options: String,
}

pub fn diagnose_convergence_failure(stdout: &str, stderr: &str) -> Option<ConvergenceAdvice> {
    let combined = format!("{stdout}\n{stderr}").to_ascii_lowercase();
    if combined.contains("singular matrix") {
        Some(ConvergenceAdvice {
            cause: "Singular matrix".into(),
            hint: "Check for a floating node, missing GND (0) reference, or an ideal inductor/voltage-source loop with zero series resistance.".into(),
            retry_options: ".options gmin=1e-10 rshunt=1e12 itl1=500".into(),
        })
    } else if combined.contains("timestep too small") {
        Some(ConvergenceAdvice {
            cause: "Transient timestep too small".into(),
            hint: "Sharp switching edges or stiff nonlinear elements stalled Newton-Raphson. Try relaxing reltol/abstol or adding small series R/snubber C.".into(),
            retry_options: ".options reltol=0.01 abstol=1e-10 vntol=1e-4 itl4=100 method=gear".into(),
        })
    } else if combined.contains("no convergence in dc") || combined.contains("iteration limit") {
        Some(ConvergenceAdvice {
            cause: "DC operating point did not converge".into(),
            hint: "Circuit has bistable feedback or steep diode/MOSFET curves. Retry with source stepping / relaxed gmin.".into(),
            retry_options: ".options gmin=1e-9 itl1=500 itl2=200 noopiter=0".into(),
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitiser_rejects_control_shell_and_escape_paths() {
        let bad_ctrl = "V1 1 0 5\n.control\nshell calc.exe\n.endc\n.end";
        assert!(matches!(
            sanitize_netlist(bad_ctrl, &[], DEFAULT_MAX_NETLIST_BYTES),
            Err(SanitizeError::ForbiddenControlBlock { .. })
        ));

        let bad_inc = "V1 1 0 5\n.include ../../etc/passwd\n.end";
        assert!(matches!(
            sanitize_netlist(bad_inc, &[], DEFAULT_MAX_NETLIST_BYTES),
            Err(SanitizeError::UnsafeIncludePath { .. })
        ));

        let ok = "* Safe divider\nV1 1 0 5\nR1 1 2 1k\nR2 2 0 1k\n.op\n.end";
        assert!(sanitize_netlist(ok, &[], DEFAULT_MAX_NETLIST_BYTES).is_ok());
    }

    #[test]
    fn test_parse_subckt_pins_and_convergence_hints() {
        let model = ".SUBCKT LM358 IN+ IN- VCC VEE OUT\n.ENDS";
        let (name, pins) = parse_subckt_pins(model).unwrap();
        assert_eq!(name, "LM358");
        assert_eq!(pins, vec!["IN+", "IN-", "VCC", "VEE", "OUT"]);

        let advice = diagnose_convergence_failure("", "doAnalyses: timestep too small").unwrap();
        assert!(advice.retry_options.contains("reltol=0.01"));
    }
}

//! `core-fab`: Fab capability profiles, DFM checks, deterministic hardware release pack,
//! and board diffing.

use core_pcb::board::PcbBoard;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FabProfile {
    pub name: String,
    pub source_url: String,
    pub verified_date: String,
    pub min_trace_mm: f64,
    pub min_space_mm: f64,
    pub min_drill_mm: f64,
    pub min_annular_ring_mm: f64,
    pub max_board_width_mm: f64,
    pub max_board_height_mm: f64,
    pub verified: bool,
}

impl FabProfile {
    pub fn from_toml(toml_str: &str) -> Result<Self, String> {
        toml::from_str(toml_str).map_err(|e| format!("Invalid fab profile TOML: {e}"))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DfmFinding {
    pub rule_id: String,
    pub message: String,
    pub actual_mm: f64,
    pub limit_mm: f64,
    pub profile_verified: bool,
}

/// Check a `PcbBoard` against a `FabProfile` for manufacturability violations.
pub fn check_board_against_profile(board: &PcbBoard, profile: &FabProfile) -> Vec<DfmFinding> {
    let mut findings = Vec::new();
    if board.outline.width > profile.max_board_width_mm
        || board.outline.height > profile.max_board_height_mm
    {
        findings.push(DfmFinding {
            rule_id: "DFM-SIZE".into(),
            message: format!(
                "Board size {:.1}x{:.1} mm exceeds fab max {:.1}x{:.1} mm",
                board.outline.width,
                board.outline.height,
                profile.max_board_width_mm,
                profile.max_board_height_mm
            ),
            actual_mm: board.outline.width.max(board.outline.height),
            limit_mm: profile.max_board_width_mm.max(profile.max_board_height_mm),
            profile_verified: profile.verified,
        });
    }

    for tr in &board.traces {
        if tr.width < profile.min_trace_mm - 1e-6 {
            findings.push(DfmFinding {
                rule_id: "DFM-TRACE".into(),
                message: format!(
                    "Trace on '{}' is {:.3} mm (< min {:.3} mm)",
                    tr.net, tr.width, profile.min_trace_mm
                ),
                actual_mm: tr.width,
                limit_mm: profile.min_trace_mm,
                profile_verified: profile.verified,
            });
        }
    }

    for via in &board.vias {
        if via.drill_diameter < profile.min_drill_mm - 1e-6 {
            findings.push(DfmFinding {
                rule_id: "DFM-DRILL".into(),
                message: format!(
                    "Via drill on '{}' is {:.3} mm (< min {:.3} mm)",
                    via.net, via.drill_diameter, profile.min_drill_mm
                ),
                actual_mm: via.drill_diameter,
                limit_mm: profile.min_drill_mm,
                profile_verified: profile.verified,
            });
        }
        let ring = (via.pad_diameter - via.drill_diameter) * 0.5;
        if ring < profile.min_annular_ring_mm - 1e-6 {
            findings.push(DfmFinding {
                rule_id: "DFM-ANNULAR".into(),
                message: format!(
                    "Via annular ring on '{}' is {:.3} mm (< min {:.3} mm)",
                    via.net, ring, profile.min_annular_ring_mm
                ),
                actual_mm: ring,
                limit_mm: profile.min_annular_ring_mm,
                profile_verified: profile.verified,
            });
        }
    }

    findings
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareManifest {
    pub project_name: String,
    pub git_commit: String,
    pub tool_versions: BTreeMap<String, String>,
    pub sha256_checksums: BTreeMap<String, String>,
}

/// Build a deterministic `HardwareManifest` with sorted SHA-256 checksums for all artifacts.
pub fn build_hardware_manifest(
    project_name: &str,
    git_commit: &str,
    tool_versions: BTreeMap<String, String>,
    artifacts: &BTreeMap<String, Vec<u8>>,
) -> HardwareManifest {
    let mut sha256_checksums = BTreeMap::new();
    for (name, bytes) in artifacts {
        sha256_checksums.insert(name.clone(), core_release::sha256_hex(bytes));
    }
    HardwareManifest {
        project_name: project_name.to_string(),
        git_commit: git_commit.to_string(),
        tool_versions,
        sha256_checksums,
    }
}

/// Summarize structural differences between two board revisions.
pub fn diff_boards(old: &PcbBoard, new: &PcbBoard) -> Vec<String> {
    let mut diffs = Vec::new();
    if old.footprints.len() != new.footprints.len() {
        diffs.push(format!(
            "Footprint count changed: {} -> {}",
            old.footprints.len(),
            new.footprints.len()
        ));
    }
    if old.traces.len() != new.traces.len() {
        diffs.push(format!(
            "Trace segment count changed: {} -> {}",
            old.traces.len(),
            new.traces.len()
        ));
    }
    if old.vias.len() != new.vias.len() {
        diffs.push(format!(
            "Via count changed: {} -> {}",
            old.vias.len(),
            new.vias.len()
        ));
    }
    diffs
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_pcb::geometry::Point2D;
    use core_pcb::layer::PcbLayer;

    #[test]
    fn test_dfm_check_and_deterministic_manifest() {
        let toml_str = r#"
name = "Generic Unverified"
source_url = "UNVERIFIED"
verified_date = "UNVERIFIED"
min_trace_mm = 0.15
min_space_mm = 0.15
min_drill_mm = 0.30
min_annular_ring_mm = 0.15
max_board_width_mm = 100.0
max_board_height_mm = 100.0
verified = false
"#;
        let profile = FabProfile::from_toml(toml_str).unwrap();
        let mut board = PcbBoard::new(80.0, 60.0);
        board.add_trace(
            "SIG",
            PcbLayer::TopCopper,
            Point2D::new(0.0, 0.0),
            Point2D::new(10.0, 0.0),
            0.10,
        );
        let findings = check_board_against_profile(&board, &profile);
        assert!(findings
            .iter()
            .any(|f| f.rule_id == "DFM-TRACE" && !f.profile_verified));

        let mut files = BTreeMap::new();
        files.insert("board.drl".into(), b"M48\n".to_vec());
        let m1 = build_hardware_manifest("demo", "abc123", BTreeMap::new(), &files);
        let m2 = build_hardware_manifest("demo", "abc123", BTreeMap::new(), &files);
        assert_eq!(m1, m2);
    }
}

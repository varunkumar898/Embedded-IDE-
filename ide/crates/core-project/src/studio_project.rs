//! Multi-document project structure (`.studioproj`), source document manifests,
//! and design variants ("Not Fitted" / DNP and part substitutions).

use crate::config::TargetMcu;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Document type in the project explorer
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DocumentKind {
    SchematicSheet,
    PcbLayout,
    BillOfMaterials,
}

impl DocumentKind {
    pub fn extension(&self) -> &'static str {
        match self {
            Self::SchematicSheet => "sch",
            Self::PcbLayout => "pcb",
            Self::BillOfMaterials => "bom",
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            Self::SchematicSheet => "📄",
            Self::PcbLayout => "🔲",
            Self::BillOfMaterials => "📋",
        }
    }
}

/// A reference to a schematic sheet document
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicSheetRef {
    pub id: String,        // e.g. "1_reference", "2_mb_conn", "3_power", "4_cpu"
    pub title: String,     // e.g. "Reference Architecture", "Motherboard Connectors"
    pub file_path: String, // e.g. "schematics/1_reference.sch"
    pub order: usize,
}

/// Source documents manifest contained in the project
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceDocumentsManifest {
    pub schematic_sheets: Vec<SchematicSheetRef>,
    pub pcb_document: Option<String>, // e.g. "layout/board.pcb"
    pub bom_document: Option<String>, // e.g. "bom/bill_of_materials.bom"
}

impl Default for SourceDocumentsManifest {
    fn default() -> Self {
        Self {
            schematic_sheets: vec![
                SchematicSheetRef {
                    id: "1_reference".into(),
                    title: "Reference Design & Power Architecture".into(),
                    file_path: "schematics/1_reference.sch".into(),
                    order: 1,
                },
                SchematicSheetRef {
                    id: "2_mb_conn".into(),
                    title: "Motherboard & ST-LINK Connectors".into(),
                    file_path: "schematics/2_mb_conn.sch".into(),
                    order: 2,
                },
                SchematicSheetRef {
                    id: "3_power".into(),
                    title: "Power Regulation & Filtering".into(),
                    file_path: "schematics/3_power.sch".into(),
                    order: 3,
                },
                SchematicSheetRef {
                    id: "4_cpu".into(),
                    title: "STM32 Core & Decoupling".into(),
                    file_path: "schematics/4_cpu.sch".into(),
                    order: 4,
                },
            ],
            pcb_document: Some("layout/board.pcb".into()),
            bom_document: Some("bom/bill_of_materials.bom".into()),
        }
    }
}

/// Action applied to a component in a design variant
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VariantAction {
    /// Component is Do Not Populate / Not Fitted
    NotFitted,
    /// Component is substituted with an alternate part
    SubstitutePart {
        new_mpn: String,
        new_value: String,
        description: String,
    },
}

/// Modification rule for a specific reference designator
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantModification {
    pub ref_des: String, // e.g. "U2", "R12"
    pub action: VariantAction,
}

/// Design variant definition (e.g. "[Default]" vs "[LowPower_NoRadio]")
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectVariant {
    pub name: String,
    pub description: String,
    pub modifications: Vec<VariantModification>,
}

/// Complete hierarchical multi-document project manifest (`.studioproj`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudioProject {
    pub format_version: String, // e.g. "1.0"
    pub project_name: String,
    pub target: Option<TargetMcu>,
    pub source_documents: SourceDocumentsManifest,
    pub active_variant: String, // name of active variant
    pub variants: Vec<ProjectVariant>,
    pub metadata: BTreeMap<String, String>,
}

impl StudioProject {
    /// Create a clean, unpopulated project with no predefined demo variants or targets
    pub fn new_empty(project_name: &str) -> Self {
        Self {
            format_version: "1.0".into(),
            project_name: project_name.to_string(),
            target: None,
            source_documents: SourceDocumentsManifest::default(),
            active_variant: "Default".into(),
            variants: vec![ProjectVariant {
                name: "Default".into(),
                description: "Default configuration".into(),
                modifications: Vec::new(),
            }],
            metadata: BTreeMap::new(),
        }
    }

    /// Create a standard Nucleo demo multi-document project
    pub fn new_nucleo_demo(project_name: &str, target: Option<TargetMcu>) -> Self {
        let variants = vec![
            // 1. Default variant: all components fitted
            ProjectVariant {
                name: "Default".into(),
                description: "Standard production configuration (all components fitted)".into(),
                modifications: Vec::new(),
            },
            // 2. Low-power variant: radio module and high-power LED not fitted (DNP)
            ProjectVariant {
                name: "LowPower_NoRadio".into(),
                description: "Low-power field unit with RF transceiver unpopulated".into(),
                modifications: vec![
                    VariantModification {
                        ref_des: "U2".into(),
                        action: VariantAction::NotFitted,
                    },
                    VariantModification {
                        ref_des: "D1".into(),
                        action: VariantAction::NotFitted,
                    },
                ],
            },
        ];

        let mut metadata = BTreeMap::new();
        metadata.insert("author".into(), "Embedded Studio Engineer".into());
        metadata.insert("eda_standard".into(), "Open Studio Project v1.0".into());

        Self {
            format_version: "1.0".into(),
            project_name: project_name.to_string(),
            target,
            source_documents: SourceDocumentsManifest::default(),
            active_variant: "Default".into(),
            variants,
            metadata,
        }
    }

    /// Check if a reference designator is fitted in the currently active variant
    pub fn is_component_fitted(&self, ref_des: &str) -> bool {
        self.is_component_fitted_in_variant(&self.active_variant, ref_des)
    }

    /// Check if a reference designator is fitted in a specified variant
    pub fn is_component_fitted_in_variant(&self, variant_name: &str, ref_des: &str) -> bool {
        if let Some(variant) = self.variants.iter().find(|v| v.name == variant_name) {
            for m in &variant.modifications {
                if m.ref_des == ref_des {
                    if let VariantAction::NotFitted = m.action {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Get variant modification for a component, if any
    pub fn get_modification(&self, ref_des: &str) -> Option<&VariantModification> {
        if let Some(variant) = self.variants.iter().find(|v| v.name == self.active_variant) {
            variant.modifications.iter().find(|m| m.ref_des == ref_des)
        } else {
            None
        }
    }

    /// Serialize project to JSON
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Deserialize project from JSON
    pub fn from_json(json_str: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hierarchical_project_manifest_roundtrip() {
        let proj = StudioProject::new_nucleo_demo("Nucleo_Sensor_Node", None);
        assert_eq!(proj.source_documents.schematic_sheets.len(), 4);
        assert_eq!(proj.source_documents.schematic_sheets[0].id, "1_reference");
        assert_eq!(proj.source_documents.schematic_sheets[1].id, "2_mb_conn");
        assert_eq!(proj.source_documents.schematic_sheets[2].id, "3_power");
        assert_eq!(proj.source_documents.schematic_sheets[3].id, "4_cpu");

        let json = proj.to_json().expect("Serialization failed");
        let parsed: StudioProject =
            StudioProject::from_json(&json).expect("Deserialization failed");
        assert_eq!(parsed.project_name, "Nucleo_Sensor_Node");
        assert_eq!(parsed.variants.len(), 2);
        assert_eq!(parsed.active_variant, "Default");
    }

    #[test]
    fn test_variant_not_fitted_behavior() {
        let mut proj = StudioProject::new_nucleo_demo("Nucleo_Sensor_Node", None);

        // In Default variant, U2 is fitted
        assert!(proj.is_component_fitted("U2"));
        assert!(proj.is_component_fitted("U1"));

        // Switch to LowPower_NoRadio variant
        proj.active_variant = "LowPower_NoRadio".into();
        assert!(
            !proj.is_component_fitted("U2"),
            "U2 should be Not Fitted (DNP) in LowPower variant"
        );
        assert!(
            !proj.is_component_fitted("D1"),
            "D1 should be Not Fitted (DNP) in LowPower variant"
        );
        assert!(proj.is_component_fitted("U1"), "U1 should remain fitted");
    }
}

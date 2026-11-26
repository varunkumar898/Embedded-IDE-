//! Automated Bill of Materials (BOM) generator supporting hierarchical multi-sheet projects
//! and design variants ("Not Fitted" / DNP and part substitutions).

use crate::curated_library::CuratedLibrary;
use core_project::StudioProject;
use core_simulation::MultiSheetSchematic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Single line item in the generated Bill of Materials
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BomLineItem {
    pub item_number: usize,
    pub quantity: usize,
    pub designators: Vec<String>, // e.g. ["C1", "C2", "C3"]
    pub mpn: String,              // e.g. "CC0603KRX7R9BB104"
    pub manufacturer: String,     // e.g. "Yageo"
    pub description: String,      // e.g. "CAP CER 0.1UF 50V X7R 0603"
    pub package: String,          // e.g. "0603"
    pub is_fitted: bool,          // false if marked DNP (Do Not Populate) in active variant
    pub variant_note: Option<String>,
}

/// Generated Bill of Materials document
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BomDocument {
    pub project_name: String,
    pub active_variant: String,
    pub total_components: usize,
    pub total_fitted: usize,
    pub total_dnp: usize,
    pub items: Vec<BomLineItem>,
}

impl BomDocument {
    /// Generate BOM from a multi-sheet schematic and studio project variant configuration
    pub fn generate(project: &StudioProject, multi_sheet: &MultiSheetSchematic) -> Self {
        // Collect all components across all sheets
        // Key: (MPN, is_fitted, package, description, manufacturer)
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
        struct GroupKey {
            mpn: String,
            manufacturer: String,
            description: String,
            package: String,
            is_fitted: bool,
            variant_note: Option<String>,
        }

        let mut grouped: BTreeMap<GroupKey, Vec<String>> = BTreeMap::new();
        let mut total_comps = 0;
        let mut total_fitted = 0;
        let mut total_dnp = 0;

        for sheet in &multi_sheet.sheets {
            for comp in &sheet.doc.components {
                if comp.kind == core_simulation::ComponentKind::Ground {
                    continue;
                }
                total_comps += 1;

                let ref_des = &comp.ref_des;
                let is_fitted = project.is_component_fitted(ref_des);
                if is_fitted {
                    total_fitted += 1;
                } else {
                    total_dnp += 1;
                }

                // Check if substituted in variant
                let modification = project.get_modification(ref_des);
                let (mpn, manufacturer, desc, pkg, variant_note) = if let Some(m) = modification {
                    match &m.action {
                        core_project::VariantAction::NotFitted => {
                            // Find base part info
                            let base = CuratedLibrary::find_by_ref_des(ref_des);
                            let mpn = base
                                .as_ref()
                                .map(|b| b.mpn.clone())
                                .unwrap_or_else(|| comp.props.value_str.clone());
                            let mfr = base
                                .as_ref()
                                .map(|b| b.manufacturer.clone())
                                .unwrap_or_else(|| "Generic".into());
                            let desc = base
                                .as_ref()
                                .map(|b| b.description.clone())
                                .unwrap_or_else(|| "Component".into());
                            let pkg = base
                                .as_ref()
                                .map(|b| b.package.clone())
                                .unwrap_or_else(|| "SMD".into());
                            (mpn, mfr, desc, pkg, Some("DNP (Do Not Populate)".into()))
                        }
                        core_project::VariantAction::SubstitutePart {
                            new_mpn,
                            new_value,
                            description,
                        } => (
                            new_mpn.clone(),
                            "Alternative Sourced".into(),
                            format!("{} ({})", description, new_value),
                            "Substituted".into(),
                            Some("Substituted".into()),
                        ),
                    }
                } else if let Some(part) = CuratedLibrary::find_by_ref_des(ref_des) {
                    (
                        part.mpn,
                        part.manufacturer,
                        part.description,
                        part.package,
                        None,
                    )
                } else {
                    (
                        comp.props.value_str.clone(),
                        "Standard".into(),
                        format!("{:?} {}", comp.kind, comp.props.value_str),
                        "SMD".into(),
                        None,
                    )
                };

                let key = GroupKey {
                    mpn,
                    manufacturer,
                    description: desc,
                    package: pkg,
                    is_fitted,
                    variant_note,
                };
                grouped.entry(key).or_default().push(ref_des.clone());
            }
        }

        let mut items = Vec::new();
        for (item_num, (key, mut designators)) in (1..).zip(grouped) {
            designators.sort();
            items.push(BomLineItem {
                item_number: item_num,
                quantity: designators.len(),
                designators,
                mpn: key.mpn,
                manufacturer: key.manufacturer,
                description: key.description,
                package: key.package,
                is_fitted: key.is_fitted,
                variant_note: key.variant_note,
            });
        }

        Self {
            project_name: project.project_name.clone(),
            active_variant: project.active_variant.clone(),
            total_components: total_comps,
            total_fitted,
            total_dnp,
            items,
        }
    }

    /// Format BOM as a markdown table
    pub fn to_markdown_table(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("# Bill of Materials: {}\n", self.project_name));
        out.push_str(&format!(
            "**Active Variant:** `{}` | **Total:** {} (Fitted: {}, DNP: {})\n\n",
            self.active_variant, self.total_components, self.total_fitted, self.total_dnp
        ));

        out.push_str("| Item | Qty | Designators | Manufacturer Part Number | Manufacturer | Description | Package | Status |\n");
        out.push_str("|---|---|---|---|---|---|---|---|\n");

        for it in &self.items {
            let des_str = it.designators.join(", ");
            let status = if it.is_fitted {
                "Fitted".to_string()
            } else {
                "**DNP (Not Fitted)**".to_string()
            };
            out.push_str(&format!(
                "| {} | {} | {} | `{}` | {} | {} | {} | {} |\n",
                it.item_number,
                it.quantity,
                des_str,
                it.mpn,
                it.manufacturer,
                it.description,
                it.package,
                status
            ));
        }

        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bom_generation_with_variant_dnp() {
        let mut project = StudioProject::new_nucleo_demo("Nucleo_Sensor_Node", None);
        let multi = MultiSheetSchematic::new_nucleo_demo();

        // 1. In Default variant: all components fitted
        let bom_default = BomDocument::generate(&project, &multi);
        assert_eq!(bom_default.total_dnp, 0);
        assert_eq!(bom_default.total_fitted, bom_default.total_components);

        // 2. Switch to LowPower_NoRadio variant
        project.active_variant = "LowPower_NoRadio".into();
        let bom_lowpower = BomDocument::generate(&project, &multi);
        assert!(
            bom_lowpower.total_dnp > 0,
            "DNP count should be > 0 in low power variant"
        );

        let d2_item = bom_lowpower.items.iter().find(|i| {
            i.designators.contains(&"D2".to_string()) || i.designators.contains(&"U2".to_string())
        });
        if let Some(item) = d2_item {
            assert!(!item.is_fitted, "DNP component must have is_fitted = false");
        }

        let table = bom_lowpower.to_markdown_table();
        assert!(table.contains("Bill of Materials"));
        assert!(table.contains("LowPower_NoRadio"));
    }
}

//! Basic Electrical Rules Check (ERC) using KiCad pin electrical types.

use crate::schematic::{PinAddress, SchematicDocument};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PinElectricalType {
    Input,
    Output,
    Bidirectional,
    TriState,
    #[default]
    Passive,
    PowerIn,
    PowerOut,
    OpenCollector,
    OpenEmitter,
    NoConnect,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErcSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErcViolation {
    pub rule_id: String,
    pub severity: ErcSeverity,
    pub net_name: String,
    pub message: String,
    pub fix_hint: String,
}

/// Run ERC over a schematic netlist using KiCad pin electrical types.
pub fn run_erc(
    doc: &SchematicDocument,
    pin_types: &HashMap<PinAddress, PinElectricalType>,
) -> Vec<ErcViolation> {
    let mut violations = Vec::new();
    let nets = doc.resolve_nets();

    // Group pins by resolved net name
    let mut net_pins: HashMap<String, Vec<(PinAddress, PinElectricalType, String)>> =
        HashMap::new();
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let net = nets
                .get(&addr)
                .cloned()
                .unwrap_or_else(|| format!("unconnected-{}-{}", comp.ref_des, pin.name));
            let ptype = pin_types
                .get(&addr)
                .copied()
                .unwrap_or(PinElectricalType::Passive);
            net_pins.entry(net).or_default().push((
                addr,
                ptype,
                format!("{}:{}", comp.ref_des, pin.name),
            ));
        }
    }

    for (net_name, pins) in &net_pins {
        let outputs: Vec<&str> = pins
            .iter()
            .filter(|(_, t, _)| {
                matches!(t, PinElectricalType::Output | PinElectricalType::PowerOut)
            })
            .map(|(_, _, lbl)| lbl.as_str())
            .collect();
        if outputs.len() > 1 {
            violations.push(ErcViolation {
                rule_id: "ERC-001".into(),
                severity: ErcSeverity::Error,
                net_name: net_name.clone(),
                message: format!(
                    "Output-to-output conflict on net '{net_name}': {}",
                    outputs.join(", ")
                ),
                fix_hint: "Ensure only one Output or PowerOut pin drives each net.".into(),
            });
        }

        let has_driver = pins.iter().any(|(_, t, _)| {
            matches!(
                t,
                PinElectricalType::Output
                    | PinElectricalType::PowerOut
                    | PinElectricalType::Bidirectional
                    | PinElectricalType::Passive
            )
        });
        for (_, ptype, lbl) in pins {
            if *ptype == PinElectricalType::PowerIn && !has_driver {
                violations.push(ErcViolation {
                    rule_id: "ERC-002".into(),
                    severity: ErcSeverity::Error,
                    net_name: net_name.clone(),
                    message: format!("Undriven PowerIn pin {lbl} on net '{net_name}'"),
                    fix_hint: "Connect a PowerOut regulator or power symbol to this rail.".into(),
                });
            }
            if *ptype == PinElectricalType::Input && pins.len() == 1 {
                violations.push(ErcViolation {
                    rule_id: "ERC-003".into(),
                    severity: ErcSeverity::Warning,
                    net_name: net_name.clone(),
                    message: format!("Floating Input pin {lbl}"),
                    fix_hint: "Tie unused inputs to VCC/GND or mark with NoConnect.".into(),
                });
            }
            if *ptype == PinElectricalType::NoConnect && pins.len() > 1 {
                violations.push(ErcViolation {
                    rule_id: "ERC-004".into(),
                    severity: ErcSeverity::Error,
                    net_name: net_name.clone(),
                    message: format!("NoConnect pin {lbl} is wired to net '{net_name}'"),
                    fix_hint: "Remove the wire or NoConnect flag.".into(),
                });
            }
        }
    }

    violations
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ComponentKind;

    #[test]
    fn test_erc_detects_output_conflict_and_floating_input() {
        let mut doc = SchematicDocument::new("ERC Test");
        let c1 = doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        let c2 = doc.add_component(ComponentKind::Resistor, 100.0, 0.0);
        let p1_a = doc.components[0].pins()[0].pin_id;
        let p1_b = doc.components[0].pins()[1].pin_id;
        let p2_a = doc.components[1].pins()[0].pin_id;
        doc.add_wire(
            PinAddress {
                component_id: c1,
                pin_id: p1_a,
            },
            PinAddress {
                component_id: c2,
                pin_id: p2_a,
            },
        );
        let mut types = HashMap::new();
        types.insert(
            PinAddress {
                component_id: c1,
                pin_id: p1_a,
            },
            PinElectricalType::Output,
        );
        types.insert(
            PinAddress {
                component_id: c2,
                pin_id: p2_a,
            },
            PinElectricalType::Output,
        );
        types.insert(
            PinAddress {
                component_id: c1,
                pin_id: p1_b,
            },
            PinElectricalType::Input,
        );

        let v = run_erc(&doc, &types);
        assert!(v.iter().any(|e| e.rule_id == "ERC-001"));
        assert!(v.iter().any(|e| e.rule_id == "ERC-003"));
    }
}

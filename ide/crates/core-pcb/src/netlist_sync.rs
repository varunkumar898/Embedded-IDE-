//! Schematic Netlist to PCB Board Synchronization.
//!
//! Imports components and resolved electrical nets from the Simulation module's
//! `SchematicDocument` and populates the PCB board with standard IPC-7351 footprints,
//! MCU footprints with real pin roles, and true ratsnest connectivity.

use crate::board::{PcbBoard, RatsnestConnection};
use crate::footprint::{PcbFootprint, PcbPad};
use crate::ipc7351::{
    generate_capacitor_0603, generate_resistor_0603, generate_soic8, generate_sot23,
};
use crate::layer::PcbLayer;
use crate::mcu_footprint::generate_mcu_footprint;
use core_simulation::components::{ComponentKind, McuConfig};
use core_simulation::schematic::{MultiSheetSchematic, SchematicDocument};
use std::collections::{BTreeSet, HashMap};

/// Explicit integration self-check result produced on every schematic → PCB sync.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncVerificationReport {
    pub schematic_component_count: usize,
    pub pcb_footprint_count: usize,
    pub schematic_net_count: usize,
    pub pcb_net_count: usize,
    pub missing_ref_des: Vec<String>,
    pub extra_ref_des: Vec<String>,
    pub duplicate_ref_des: Vec<String>,
    pub missing_nets: Vec<String>,
    pub extra_nets: Vec<String>,
    pub passed: bool,
    pub errors: Vec<String>,
}

/// Synchronize a multi-sheet schematic project to the PCB board with cross-sheet net connectivity
pub fn sync_multi_sheet_to_board(
    multi_sheet: &MultiSheetSchematic,
    board: &mut PcbBoard,
    mcu_config: Option<&McuConfig>,
) {
    let global_nets = multi_sheet.resolve_project_nets();

    let existing_positions: HashMap<String, (f64, f64, f64)> = board
        .footprints
        .iter()
        .map(|f| (f.ref_des.clone(), (f.pos_x, f.pos_y, f.rotation_deg)))
        .collect();

    let mut new_footprints = Vec::new();
    let mut next_fp_id = 1;
    let mut passive_x = 20.0;
    let mut passive_y = 20.0;

    for sheet in &multi_sheet.sheets {
        for comp in &sheet.doc.components {
            if comp.kind == ComponentKind::Ground {
                continue;
            }

            let (initial_x, initial_y, initial_rot) =
                if let Some(&(x, y, rot)) = existing_positions.get(&comp.ref_des) {
                    (x, y, rot)
                } else if comp.kind == ComponentKind::Microcontroller {
                    (50.0, 40.0, 0.0)
                } else {
                    let pos = (passive_x, passive_y, 0.0);
                    passive_y += 12.0;
                    if passive_y > 68.0 {
                        passive_y = 20.0;
                        passive_x += 16.0;
                    }
                    pos
                };

            let mut fp = create_footprint_for_component(
                next_fp_id,
                comp.kind.clone(),
                &comp.ref_des,
                comp.props.value_str.clone(),
                comp.props.footprint_name.as_deref(),
                comp.pins().len(),
                initial_x,
                initial_y,
                mcu_config,
            );
            fp.rotation_deg = initial_rot;
            next_fp_id += 1;

            // Only assign nets that actually connect >= 2 pins (skip single-pin unconnected stubs)
            let mut net_pin_counts: HashMap<String, usize> = HashMap::new();
            for net_name in global_nets.values() {
                *net_pin_counts.entry(net_name.clone()).or_insert(0) += 1;
            }

            // Assign net names from global cross-sheet resolved nets
            for p in comp.pins() {
                let key = (
                    sheet.sheet_id.clone(),
                    core_simulation::schematic::PinAddress {
                        component_id: comp.id,
                        pin_id: p.pin_id,
                    },
                );
                if let Some(net_name) = global_nets.get(&key) {
                    if net_pin_counts.get(net_name).copied().unwrap_or(0) >= 2 {
                        assign_pin_net(
                            &mut fp,
                            comp.kind == ComponentKind::Microcontroller,
                            p.pin_id,
                            &p.name,
                            net_name,
                        );
                    }
                }
            }

            new_footprints.push(fp);
        }
    }

    board.footprints = new_footprints;

    // Build Ratsnest connections
    let mut net_pins: HashMap<String, Vec<(String, String, crate::geometry::Point2D)>> =
        HashMap::new();
    for fp in &board.footprints {
        for pad in &fp.pads {
            if let Some(net) = &pad.net {
                let pos = fp.pad_absolute_position(pad);
                net_pins.entry(net.clone()).or_default().push((
                    fp.ref_des.clone(),
                    pad.number.clone(),
                    pos,
                ));
            }
        }
    }

    let mut new_ratsnest = Vec::new();
    for (net, pins) in net_pins {
        if pins.len() < 2 {
            continue;
        }
        for i in 0..pins.len() - 1 {
            let (from_comp, from_pad, from_pos) = &pins[i];
            let (to_comp, to_pad, to_pos) = &pins[i + 1];
            new_ratsnest.push(RatsnestConnection {
                net: net.clone(),
                from_comp: from_comp.clone(),
                from_pad: from_pad.clone(),
                from_pos: *from_pos,
                to_comp: to_comp.clone(),
                to_pad: to_pad.clone(),
                to_pos: *to_pos,
                is_routed: false,
            });
        }
    }

    board.ratsnest = new_ratsnest;
    board.update_ratsnest_connectivity();
}

pub fn sync_schematic_to_board(
    schematic: &SchematicDocument,
    board: &mut PcbBoard,
    mcu_config: Option<&McuConfig>,
) {
    let _ = sync_schematic_to_board_checked(schematic, board, mcu_config);
}

/// Synchronize a schematic to the PCB board and run the explicit integration self-check.
pub fn sync_schematic_to_board_checked(
    schematic: &SchematicDocument,
    board: &mut PcbBoard,
    mcu_config: Option<&McuConfig>,
) -> SyncVerificationReport {
    let nets = schematic.resolve_nets();

    // Preserve existing placed footprint positions if ref_des matches
    let existing_positions: HashMap<String, (f64, f64, f64)> = board
        .footprints
        .iter()
        .map(|f| (f.ref_des.clone(), (f.pos_x, f.pos_y, f.rotation_deg)))
        .collect();

    let mut new_footprints = Vec::new();
    let mut next_fp_id = 1;

    let mut passive_x = 20.0;
    let mut passive_y = 20.0;

    for comp in &schematic.components {
        if comp.kind == ComponentKind::Ground {
            // Ground components serve as net markers; no physical footprint needed
            continue;
        }

        let (initial_x, initial_y, initial_rot) =
            if let Some(&(x, y, rot)) = existing_positions.get(&comp.ref_des) {
                (x, y, rot)
            } else if comp.kind == ComponentKind::Microcontroller {
                (50.0, 40.0, 0.0)
            } else {
                let pos = (passive_x, passive_y, 0.0);
                passive_y += 12.0;
                if passive_y > 68.0 {
                    passive_y = 20.0;
                    passive_x += 16.0;
                }
                pos
            };

        let mut fp = create_footprint_for_component(
            next_fp_id,
            comp.kind.clone(),
            &comp.ref_des,
            comp.props.value_str.clone(),
            comp.props.footprint_name.as_deref(),
            comp.pins().len(),
            initial_x,
            initial_y,
            mcu_config,
        );
        fp.rotation_deg = initial_rot;
        next_fp_id += 1;

        let mut net_pin_counts: HashMap<String, usize> = HashMap::new();
        for net_name in nets.values() {
            *net_pin_counts.entry(net_name.clone()).or_insert(0) += 1;
        }

        // Assign net names to pads from schematic resolved nets (skip single-pin unconnected stubs)
        for p in comp.pins() {
            let addr = core_simulation::schematic::PinAddress {
                component_id: comp.id,
                pin_id: p.pin_id,
            };
            if let Some(net_name) = nets.get(&addr) {
                if net_pin_counts.get(net_name).copied().unwrap_or(0) >= 2 {
                    assign_pin_net(
                        &mut fp,
                        comp.kind == ComponentKind::Microcontroller,
                        p.pin_id,
                        &p.name,
                        net_name,
                    );
                }
            }
        }

        new_footprints.push(fp);
    }

    board.footprints = new_footprints;

    // Build Ratsnest connections from net groupings
    let mut net_pins: HashMap<String, Vec<(String, String, crate::geometry::Point2D)>> =
        HashMap::new();

    for fp in &board.footprints {
        for pad in &fp.pads {
            if let Some(net) = &pad.net {
                let pos = fp.pad_absolute_position(pad);
                net_pins.entry(net.clone()).or_default().push((
                    fp.ref_des.clone(),
                    pad.number.clone(),
                    pos,
                ));
            }
        }
    }

    let mut new_ratsnest = Vec::new();
    for (net, pins) in net_pins {
        if pins.len() < 2 {
            continue;
        }
        // Connect consecutive pin pairs to form spanning chain
        for i in 0..pins.len() - 1 {
            let (from_comp, from_pad, from_pos) = &pins[i];
            let (to_comp, to_pad, to_pos) = &pins[i + 1];
            new_ratsnest.push(RatsnestConnection {
                net: net.clone(),
                from_comp: from_comp.clone(),
                from_pad: from_pad.clone(),
                from_pos: *from_pos,
                to_comp: to_comp.clone(),
                to_pad: to_pad.clone(),
                to_pos: *to_pos,
                is_routed: false,
            });
        }
    }

    board.ratsnest = new_ratsnest;
    board.update_ratsnest_connectivity();
    verify_schematic_board_sync(schematic, board)
}

/// Verify 1:1 parity between schematic components/nets and PCB footprints/nets.
pub fn verify_schematic_board_sync(
    schematic: &SchematicDocument,
    board: &PcbBoard,
) -> SyncVerificationReport {
    let mut sch_refs: Vec<String> = schematic
        .components
        .iter()
        .filter(|c| c.kind != ComponentKind::Ground)
        .map(|c| c.ref_des.clone())
        .collect();
    sch_refs.sort();

    let mut pcb_refs: Vec<String> = board.footprints.iter().map(|f| f.ref_des.clone()).collect();
    pcb_refs.sort();

    let mut sch_counts: HashMap<&str, usize> = HashMap::new();
    for r in &sch_refs {
        *sch_counts.entry(r.as_str()).or_insert(0) += 1;
    }
    let mut pcb_counts: HashMap<&str, usize> = HashMap::new();
    for r in &pcb_refs {
        *pcb_counts.entry(r.as_str()).or_insert(0) += 1;
    }

    let mut missing_ref_des = Vec::new();
    let mut extra_ref_des = Vec::new();
    let mut duplicate_ref_des = Vec::new();

    for (&ref_des, &cnt) in &sch_counts {
        if cnt > 1 {
            duplicate_ref_des.push(format!("{} (x{} in schematic)", ref_des, cnt));
        }
        if !pcb_counts.contains_key(ref_des) {
            missing_ref_des.push(ref_des.to_string());
        }
    }
    for (&ref_des, &cnt) in &pcb_counts {
        if cnt > 1 {
            duplicate_ref_des.push(format!("{} (x{} on PCB)", ref_des, cnt));
        }
        if !sch_counts.contains_key(ref_des) {
            extra_ref_des.push(ref_des.to_string());
        }
    }
    missing_ref_des.sort();
    extra_ref_des.sort();
    duplicate_ref_des.sort();

    // Compare connected multi-pin schematic nets vs PCB pad nets
    let nets = schematic.resolve_nets();
    let mut net_pin_counts: HashMap<String, usize> = HashMap::new();
    for net_name in nets.values() {
        *net_pin_counts.entry(net_name.clone()).or_insert(0) += 1;
    }
    let mut sch_net_set = BTreeSet::new();
    for comp in &schematic.components {
        if comp.kind == ComponentKind::Ground {
            continue;
        }
        for p in comp.pins() {
            let addr = core_simulation::schematic::PinAddress {
                component_id: comp.id,
                pin_id: p.pin_id,
            };
            if let Some(net_name) = nets.get(&addr) {
                if net_pin_counts.get(net_name).copied().unwrap_or(0) >= 2 {
                    sch_net_set.insert(net_name.clone());
                }
            }
        }
    }

    let mut pcb_net_set = BTreeSet::new();
    for fp in &board.footprints {
        for pad in &fp.pads {
            if let Some(ref net) = pad.net {
                pcb_net_set.insert(net.clone());
            }
        }
    }

    let missing_nets: Vec<String> = sch_net_set.difference(&pcb_net_set).cloned().collect();
    let extra_nets: Vec<String> = pcb_net_set.difference(&sch_net_set).cloned().collect();

    let mut errors = Vec::new();
    if sch_refs.len() != pcb_refs.len() {
        errors.push(format!(
            "Component count mismatch: schematic has {} physical components, PCB has {} footprints.",
            sch_refs.len(),
            pcb_refs.len()
        ));
    }
    if !missing_ref_des.is_empty() {
        errors.push(format!(
            "Missing PCB footprint(s) for schematic component(s): {}",
            missing_ref_des.join(", ")
        ));
    }
    if !extra_ref_des.is_empty() {
        errors.push(format!(
            "Extra PCB footprint(s) not in schematic: {}",
            extra_ref_des.join(", ")
        ));
    }
    if !duplicate_ref_des.is_empty() {
        errors.push(format!(
            "Duplicate reference designator(s): {}",
            duplicate_ref_des.join(", ")
        ));
    }
    if sch_net_set.len() != pcb_net_set.len() {
        errors.push(format!(
            "Net count mismatch: schematic has {} connected nets, PCB has {} nets.",
            sch_net_set.len(),
            pcb_net_set.len()
        ));
    }
    if !missing_nets.is_empty() {
        errors.push(format!(
            "Missing net(s) on PCB pads: {}",
            missing_nets.join(", ")
        ));
    }
    if !extra_nets.is_empty() {
        errors.push(format!(
            "Unexpected net(s) on PCB pads: {}",
            extra_nets.join(", ")
        ));
    }

    let passed = errors.is_empty();
    SyncVerificationReport {
        schematic_component_count: sch_refs.len(),
        pcb_footprint_count: pcb_refs.len(),
        schematic_net_count: sch_net_set.len(),
        pcb_net_count: pcb_net_set.len(),
        missing_ref_des,
        extra_ref_des,
        duplicate_ref_des,
        missing_nets,
        extra_nets,
        passed,
        errors,
    }
}

#[allow(clippy::too_many_arguments)]
fn create_footprint_for_component(
    id: usize,
    kind: ComponentKind,
    ref_des: &str,
    value: String,
    footprint_hint: Option<&str>,
    pin_count: usize,
    x: f64,
    y: f64,
    mcu_config: Option<&McuConfig>,
) -> PcbFootprint {
    if let Some(hint) = footprint_hint {
        let lower = hint.to_lowercase();
        if lower.contains("r_0603") || lower.contains("0603") && kind == ComponentKind::Resistor {
            return generate_resistor_0603(id, ref_des, &value, x, y);
        }
        if lower.contains("c_0603") || lower.contains("0603") && kind == ComponentKind::Capacitor {
            return generate_capacitor_0603(id, ref_des, &value, x, y);
        }
        if lower.contains("soic-8") || (lower.contains("soic") && pin_count == 8) {
            return generate_soic8(id, ref_des, &value, x, y);
        }
        if lower.contains("sot-23") {
            return generate_sot23(id, ref_des, &value, x, y);
        }
        if lower.contains("lqfp") || kind == ComponentKind::Microcontroller {
            let configured_part = mcu_config.map(|c| c.part_number.as_str());
            let part = if value.trim().is_empty() {
                configured_part.unwrap_or("STM32F401RE")
            } else {
                value.trim()
            };
            return generate_mcu_footprint(id, ref_des, part, x, y, mcu_config);
        }
    }

    match kind {
        ComponentKind::Resistor => generate_resistor_0603(id, ref_des, &value, x, y),
        ComponentKind::Capacitor => generate_capacitor_0603(id, ref_des, &value, x, y),
        ComponentKind::Microcontroller => {
            // The placed schematic symbol names the exact part; use it when present so an
            // ESP32 does not silently receive an STM32 LQFP-64 land pattern.
            let configured_part = mcu_config.map(|c| c.part_number.as_str());
            let part = if value.trim().is_empty() {
                configured_part.unwrap_or("STM32F401RE")
            } else {
                value.trim()
            };
            generate_mcu_footprint(id, ref_des, part, x, y, mcu_config)
        }
        ComponentKind::OpAmp => generate_soic8(id, ref_des, &value, x, y),
        ComponentKind::VoltageRegulator | ComponentKind::Mosfet | ComponentKind::Bjt => {
            generate_sot23(id, ref_des, &value, x, y)
        }
        ComponentKind::Custom(_) => {
            let pkg = footprint_hint.unwrap_or("Custom_SMD");
            let mut fp = PcbFootprint::new(id, ref_des, &value, pkg, x, y);
            let n = pin_count.max(2);
            let half = n.div_ceil(2);
            let pitch = 1.27;
            for idx in 0..n {
                let (sx, row_idx) = if idx < half {
                    (-2.6, idx)
                } else {
                    (2.6, n - 1 - idx)
                };
                let py = (row_idx as f64 - (half as f64 - 1.0) / 2.0) * pitch;
                fp.pads.push(PcbPad::new_smd_rect(
                    format!("{}", idx + 1),
                    sx,
                    py,
                    1.4,
                    0.65,
                    PcbLayer::TopCopper,
                ));
            }
            fp
        }
        _ => generate_resistor_0603(id, ref_des, &value, x, y),
    }
}

/// Assign a resolved schematic net to the physical pad(s) that realise a logical pin.
///
/// Schematic MCU pins use logical names (`VDD`, `GND`, `PA2/TX`), while package pads carry
/// the device data-sheet names (`VDD_1`, `VSS_2`, `PA2`, ...). A package position is not
/// the schematic pin order, so mapping `pin_id + 1` assigns every net to the wrong pad.
/// Matching must go through the pad name instead, expanding power/ground aliases.
fn assign_pin_net(
    fp: &mut PcbFootprint,
    is_microcontroller: bool,
    schematic_pin_id: usize,
    schematic_pin_name: &str,
    net_name: &str,
) {
    if is_microcontroller {
        let numbers = mcu_pad_numbers_for_pin(fp, schematic_pin_name);
        if !numbers.is_empty() {
            for number in numbers {
                if let Some(pad) = fp.find_pad_mut(&number) {
                    pad.net = Some(net_name.to_string());
                }
            }
            return;
        }
    }

    // Discrete footprints number their pads "1", "2", ... and the matching schematic
    // pin names are the same strings.
    if let Some(pad) = fp.find_pad_mut(schematic_pin_name) {
        pad.net = Some(net_name.to_string());
        return;
    }

    // Fallback for packages whose pads carry no descriptive name (e.g. descriptor data
    // unavailable) or for mismatched pin/pad counts.
    if let Some(pad) = fp.pads.get_mut(schematic_pin_id) {
        pad.net = Some(net_name.to_string());
    }
}

/// Return every package pad number that realises a logical MCU pin name.
fn mcu_pad_numbers_for_pin(fp: &PcbFootprint, schematic_pin_name: &str) -> Vec<String> {
    let port = schematic_pin_name
        .split('/')
        .next()
        .unwrap_or(schematic_pin_name)
        .split('_')
        .next()
        .unwrap_or(schematic_pin_name)
        .trim()
        .to_ascii_uppercase();

    fp.pads
        .iter()
        .filter(|pad| pad_matches_port(&pad.name, &port))
        .map(|pad| pad.number.clone())
        .collect()
}

/// Match a data-sheet pad name (`VDD_2`, `VSS_1`, `PA2`, `EP / GND`) against a logical
/// schematic port (`VDD`, `GND`, `PA2`). Split suffixes such as `_1` first.
fn pad_matches_port(pad_name: &str, port: &str) -> bool {
    let base = pad_name
        .split('_')
        .next()
        .unwrap_or(pad_name)
        .trim()
        .to_ascii_uppercase();

    match port {
        "GND" | "VSS" => base == "VSS" || base == "GND",
        "VDD" | "VCC" | "3V3" => base == "VDD",
        _ => base == port,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_simulation::schematic::{PinAddress, SchematicDocument};

    fn synced_board(schematic: &SchematicDocument) -> PcbBoard {
        let mut board = PcbBoard::new(120.0, 90.0);
        sync_schematic_to_board(schematic, &mut board, None);
        board
    }

    fn set_value(schematic: &mut SchematicDocument, id: usize, value: &str) {
        schematic
            .components
            .iter_mut()
            .find(|c| c.id == id)
            .expect("component exists")
            .props
            .value_str = value.to_string();
    }

    #[test]
    fn test_mcu_maps_logical_pa_pin_to_data_sheet_pad() {
        let mut sch = SchematicDocument::new("mcu_pin_map");
        let mcu = sch.add_component(ComponentKind::Microcontroller, 100.0, 80.0);
        set_value(&mut sch, mcu, "STM32F401RET6");
        let pa2_pin_id = sch
            .components
            .iter()
            .find(|c| c.id == mcu)
            .unwrap()
            .pins()
            .into_iter()
            .find(|p| p.name == "PA2" || p.name.starts_with("PA2/"))
            .expect("MCU must have PA2 pin")
            .pin_id;
        let resistor = sch.add_component(ComponentKind::Resistor, 40.0, 40.0);
        sch.add_wire(
            PinAddress {
                component_id: mcu,
                pin_id: pa2_pin_id,
            },
            PinAddress {
                component_id: resistor,
                pin_id: 0,
            },
        );

        let board = synced_board(&sch);
        let mcu_fp = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "U1")
            .expect("MCU footprint");
        let resistor_fp = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "R2")
            .expect("resistor footprint");
        let expected_net = resistor_fp.find_pad("1").and_then(|p| p.net.clone());
        assert!(expected_net.is_some(), "resistor pad 1 must carry a net");

        // STM32F401RE (DS10086 Table 9): package position 16 = PA2.
        let pa2 = mcu_fp.find_pad("16").expect("LQFP-64 pad 16");
        assert_eq!(pa2.name, "PA2");
        assert_eq!(pa2.net, expected_net, "PA2 net must land on pad 16");

        // The old `pin_id + 1` mapping put the PA2 net on pad 3 (PC14).
        let pc14 = mcu_fp.find_pad("3").expect("LQFP-64 pad 3");
        assert_eq!(pc14.name, "PC14");
        assert!(pc14.net.is_none(), "pad 3 must stay unconnected");
    }

    #[test]
    fn test_mcu_maps_every_vdd_pad_for_logical_vdd_pin() {
        let mut sch = SchematicDocument::new("mcu_vdd_map");
        let mcu = sch.add_component(ComponentKind::Microcontroller, 100.0, 80.0);
        set_value(&mut sch, mcu, "STM32F401RET6");
        let vdd_pin_id = sch
            .components
            .iter()
            .find(|c| c.id == mcu)
            .unwrap()
            .pins()
            .into_iter()
            .find(|p| p.name == "VDD" || p.name.starts_with("VDD_"))
            .expect("MCU must have VDD pin")
            .pin_id;
        let resistor = sch.add_component(ComponentKind::Resistor, 40.0, 40.0);
        sch.add_wire(
            PinAddress {
                component_id: mcu,
                pin_id: vdd_pin_id,
            },
            PinAddress {
                component_id: resistor,
                pin_id: 0,
            },
        );

        let board = synced_board(&sch);
        let mcu_fp = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "U1")
            .expect("MCU footprint");
        let expected_net = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "R2")
            .and_then(|f| f.find_pad("1"))
            .and_then(|p| p.net.clone());
        assert!(expected_net.is_some());

        // STM32F401RE has four VDD pads: positions 19, 32, 48, 64.
        for position in ["19", "32", "48", "64"] {
            let pad = mcu_fp.find_pad(position).expect("VDD pad");
            assert!(pad.name.starts_with("VDD"), "{} is {}", position, pad.name);
            assert_eq!(
                pad.net, expected_net,
                "VDD pad {} must be connected",
                position
            );
        }

        // VBAT (1) and VDDA (13) are separate supplies and must not be swept in.
        assert!(mcu_fp.find_pad("1").unwrap().net.is_none());
        assert!(mcu_fp.find_pad("13").unwrap().net.is_none());
    }

    #[test]
    fn test_mcu_footprint_uses_placed_part_value() {
        let mut sch = SchematicDocument::new("esp32_package");
        let mcu = sch.add_component(ComponentKind::Microcontroller, 100.0, 80.0);
        set_value(&mut sch, mcu, "ESP32-D0WD-V3");

        let board = synced_board(&sch);
        let mcu_fp = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "U1")
            .expect("MCU footprint");
        assert!(
            mcu_fp.package_name.contains("QFN"),
            "ESP32 must use the QFN land pattern, got {}",
            mcu_fp.package_name
        );
        assert_eq!(mcu_fp.pads.len(), 49, "48 pins plus exposed pad");
    }

    #[test]
    fn test_regulator_keeps_third_pin_and_output_net() {
        let mut sch = SchematicDocument::new("regulator_pad_map");
        let regulator = sch.add_component(ComponentKind::VoltageRegulator, 100.0, 80.0);
        let resistor = sch.add_component(ComponentKind::Resistor, 40.0, 40.0);
        // Regulator pin_id 2 is its output; wire it to resistor pad 1.
        sch.add_wire(
            PinAddress {
                component_id: regulator,
                pin_id: 2,
            },
            PinAddress {
                component_id: resistor,
                pin_id: 0,
            },
        );

        let board = synced_board(&sch);
        let regulator_fp = board
            .footprints
            .iter()
            .find(|f| f.package_name.contains("SOT95"))
            .expect("regulator footprint");
        assert_eq!(regulator_fp.pads.len(), 3, "all three regulator pins kept");
        let expected_net = board
            .footprints
            .iter()
            .find(|f| f.ref_des == "R2")
            .and_then(|f| f.find_pad("1"))
            .and_then(|p| p.net.clone());
        assert!(expected_net.is_some());
        assert_eq!(
            regulator_fp.find_pad("3").and_then(|p| p.net.clone()),
            expected_net,
            "regulator output net must reach pad 3"
        );
    }

    #[test]
    fn test_sync_checked_passes_exact_counts_and_nets() {
        let mut sch = SchematicDocument::new("checked_sync");
        let r1 = sch.add_component(ComponentKind::Resistor, 20.0, 20.0);
        let c1 = sch.add_component(ComponentKind::Capacitor, 60.0, 20.0);
        let op = sch.add_component(ComponentKind::OpAmp, 100.0, 20.0);
        if let Some(comp) = sch.components.iter_mut().find(|c| c.id == op) {
            comp.props.footprint_name = Some("SOIC-8_3.9x4.9mm_P1.27mm".into());
        }
        let gnd = sch.add_component(ComponentKind::Ground, 60.0, 80.0);
        sch.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: c1,
                pin_id: 0,
            },
        );
        sch.add_wire(
            PinAddress {
                component_id: c1,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );

        let mut board = PcbBoard::new(100.0, 80.0);
        let report = sync_schematic_to_board_checked(&sch, &mut board, None);
        assert!(
            report.passed,
            "expected sync self-check to pass: {:?}",
            report.errors
        );
        assert_eq!(report.schematic_component_count, 3);
        assert_eq!(report.pcb_footprint_count, 3);
        assert_eq!(report.schematic_net_count, 2);
        assert_eq!(report.pcb_net_count, 2);
    }

    #[test]
    fn test_sync_verification_detects_missing_component_and_net() {
        let mut sch = SchematicDocument::new("missing_check");
        let r1 = sch.add_component(ComponentKind::Resistor, 20.0, 20.0);
        let c1 = sch.add_component(ComponentKind::Capacitor, 60.0, 20.0);
        sch.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: c1,
                pin_id: 0,
            },
        );
        let mut board = synced_board(&sch);
        board.footprints.pop();
        let report = verify_schematic_board_sync(&sch, &board);
        assert!(!report.passed);
        assert!(!report.missing_ref_des.is_empty());
        assert!(!report.errors.is_empty());
    }
}

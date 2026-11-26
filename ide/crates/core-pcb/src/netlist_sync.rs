//! Schematic Netlist to PCB Board Synchronization.
//!
//! Imports components and resolved electrical nets from the Simulation module's
//! `SchematicDocument` and populates the PCB board with standard IPC-7351 footprints,
//! MCU footprints with real pin roles, and true ratsnest connectivity.

use crate::board::{PcbBoard, RatsnestConnection};
use crate::footprint::PcbFootprint;
use crate::ipc7351::{generate_capacitor_0603, generate_resistor_0603, generate_soic8};
use crate::mcu_footprint::generate_mcu_footprint;
use core_simulation::components::{ComponentKind, McuConfig};
use core_simulation::schematic::{MultiSheetSchematic, SchematicDocument};
use std::collections::HashMap;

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
                initial_x,
                initial_y,
                mcu_config,
            );
            fp.rotation_deg = initial_rot;
            next_fp_id += 1;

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
                    let pad_key = if comp.kind == ComponentKind::Microcontroller {
                        (p.pin_id + 1).to_string()
                    } else {
                        p.name.clone()
                    };

                    if let Some(pad) = fp.find_pad_mut(&pad_key) {
                        pad.net = Some(net_name.clone());
                    } else if let Some(pad) = fp.pads.get_mut(p.pin_id) {
                        pad.net = Some(net_name.clone());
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
            initial_x,
            initial_y,
            mcu_config,
        );
        fp.rotation_deg = initial_rot;
        next_fp_id += 1;

        // Assign net names to pads from schematic resolved nets
        for p in comp.pins() {
            let addr = core_simulation::schematic::PinAddress {
                component_id: comp.id,
                pin_id: p.pin_id,
            };
            if let Some(net_name) = nets.get(&addr) {
                // Find matching pad
                let pad_key = if comp.kind == ComponentKind::Microcontroller {
                    // For MCU, pin_id maps to package position or name
                    (p.pin_id + 1).to_string()
                } else {
                    p.name.clone()
                };

                if let Some(pad) = fp.find_pad_mut(&pad_key) {
                    pad.net = Some(net_name.clone());
                } else if let Some(pad) = fp.pads.get_mut(p.pin_id) {
                    pad.net = Some(net_name.clone());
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
}

fn create_footprint_for_component(
    id: usize,
    kind: ComponentKind,
    ref_des: &str,
    value: String,
    x: f64,
    y: f64,
    mcu_config: Option<&McuConfig>,
) -> PcbFootprint {
    match kind {
        ComponentKind::Resistor => generate_resistor_0603(id, ref_des, &value, x, y),
        ComponentKind::Capacitor => generate_capacitor_0603(id, ref_des, &value, x, y),
        ComponentKind::Microcontroller => {
            let part = mcu_config
                .map(|c| c.part_number.as_str())
                .unwrap_or("STM32F401RE");
            generate_mcu_footprint(id, ref_des, part, x, y, mcu_config)
        }
        ComponentKind::OpAmp => generate_soic8(id, ref_des, &value, x, y),
        _ => generate_resistor_0603(id, ref_des, &value, x, y),
    }
}

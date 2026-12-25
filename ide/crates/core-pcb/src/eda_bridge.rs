//! Bridge between `eda-model` (Stage 1 unified nanometre design database),
//! legacy `MultiSheetSchematic` / `PcbBoard` models, and KiCad import/export.

use crate::board::{BoardOutline, NetClass, PcbBoard, PcbTrace, PcbVia};
use crate::footprint::{PadShape, PadType, PcbFootprint, PcbPad};
use crate::layer::{PcbLayer, StackupDefinition, StackupItemKind, StackupLayerItem};
use core_simulation::components::ComponentKind;
use core_simulation::schematic::{
    MultiSheetSchematic, NetLabelScope, PinAddress, SchematicComponent,
};
use eda_model::{
    AngleMillideg, BoardModel, BoardOutlineModel, BoardSide, DesignDocument, FootprintId,
    FootprintInstance, LabelScope, Layer, NetClassDef, NetId, Nm, PadDef, PadShapeNm, PadTypeNm,
    PinElectricalType, PointNm, PowerPort, SchematicLabel, Sheet, SheetId, Stackup, StackupLayer,
    StackupLayerKind, SymbolId, SymbolInstance, SymbolPin, TrackSegment, ViaDef, WireSegment,
};
use std::collections::HashMap;

/// Legacy schematic canvas scale: 1 schematic unit = 0.1 mm (100_000 nm),
/// so a 25-unit pin offset maps to 2.5 mm.
const LEGACY_SCHEMATIC_UNIT_NM: f64 = 100_000.0;

#[inline]
fn sch_coord_to_nm(v: f32) -> Nm {
    Nm((v as f64 * LEGACY_SCHEMATIC_UNIT_NM).round() as i64)
}

pub fn layer_to_eda(layer: PcbLayer) -> Layer {
    match layer {
        PcbLayer::TopCopper => Layer::TopCopper,
        PcbLayer::InnerCopper1 => Layer::InnerCopper1,
        PcbLayer::InnerCopper2 => Layer::InnerCopper2,
        PcbLayer::InnerCopper3 => Layer::InnerCopper3,
        PcbLayer::InnerCopper4 => Layer::InnerCopper4,
        PcbLayer::BottomCopper => Layer::BottomCopper,
        PcbLayer::TopSilkscreen => Layer::TopSilkscreen,
        PcbLayer::BottomSilkscreen => Layer::BottomSilkscreen,
        PcbLayer::TopSoldermask => Layer::TopSoldermask,
        PcbLayer::BottomSoldermask => Layer::BottomSoldermask,
        PcbLayer::TopPaste => Layer::TopPaste,
        PcbLayer::BottomPaste => Layer::BottomPaste,
        PcbLayer::TopCourtyard => Layer::TopCourtyard,
        PcbLayer::BottomCourtyard => Layer::BottomCourtyard,
        PcbLayer::TopFab => Layer::TopFab,
        PcbLayer::BottomFab => Layer::BottomFab,
        PcbLayer::EdgeCuts => Layer::EdgeCuts,
    }
}

pub fn layer_from_eda(layer: Layer) -> PcbLayer {
    match layer {
        Layer::TopCopper => PcbLayer::TopCopper,
        Layer::InnerCopper1 => PcbLayer::InnerCopper1,
        Layer::InnerCopper2 => PcbLayer::InnerCopper2,
        Layer::InnerCopper3 => PcbLayer::InnerCopper3,
        Layer::InnerCopper4 => PcbLayer::InnerCopper4,
        Layer::BottomCopper => PcbLayer::BottomCopper,
        Layer::TopSilkscreen => PcbLayer::TopSilkscreen,
        Layer::BottomSilkscreen => PcbLayer::BottomSilkscreen,
        Layer::TopSoldermask => PcbLayer::TopSoldermask,
        Layer::BottomSoldermask => PcbLayer::BottomSoldermask,
        Layer::TopPaste => PcbLayer::TopPaste,
        Layer::BottomPaste => PcbLayer::BottomPaste,
        Layer::TopCourtyard => PcbLayer::TopCourtyard,
        Layer::BottomCourtyard => PcbLayer::BottomCourtyard,
        Layer::TopFab => PcbLayer::TopFab,
        Layer::BottomFab => PcbLayer::BottomFab,
        Layer::EdgeCuts | Layer::UserDrawings => PcbLayer::EdgeCuts,
    }
}

pub fn stackup_to_eda(stackup: &StackupDefinition) -> Stackup {
    Stackup {
        copper_layer_count: stackup.copper_layers as u8,
        board_thickness_nm: Nm::from_mm(stackup.total_thickness_mm),
        layers: stackup
            .layers
            .iter()
            .map(|l| StackupLayer {
                name: l.name.clone(),
                kind: match l.kind {
                    StackupItemKind::CopperSignal | StackupItemKind::CopperPlane => {
                        StackupLayerKind::Copper
                    }
                    StackupItemKind::DielectricPrepreg | StackupItemKind::DielectricCore => {
                        StackupLayerKind::Dielectric
                    }
                    StackupItemKind::Soldermask => StackupLayerKind::Soldermask,
                    StackupItemKind::Silkscreen => StackupLayerKind::Silkscreen,
                },
                thickness_nm: Nm::from_mm(l.thickness_mm),
                material: l.material.clone(),
                epsilon_r_milli: l.dielectric_constant.map(|er| (er * 1000.0).round() as u32),
            })
            .collect(),
    }
}

pub fn stackup_from_eda(stackup: &Stackup) -> StackupDefinition {
    StackupDefinition {
        name: format!("{}-Layer Stackup", stackup.copper_layer_count),
        copper_layers: stackup.copper_layer_count as usize,
        total_thickness_mm: stackup.board_thickness_nm.to_mm(),
        layers: stackup
            .layers
            .iter()
            .map(|l| StackupLayerItem {
                name: l.name.clone(),
                kind: match l.kind {
                    StackupLayerKind::Copper => StackupItemKind::CopperSignal,
                    StackupLayerKind::Dielectric => StackupItemKind::DielectricCore,
                    StackupLayerKind::Soldermask => StackupItemKind::Soldermask,
                    StackupLayerKind::Silkscreen => StackupItemKind::Silkscreen,
                },
                pcb_layer: Layer::from_kicad_name(&l.name).map(layer_from_eda),
                thickness_mm: l.thickness_nm.to_mm(),
                dielectric_constant: l.epsilon_r_milli.map(|m| m as f64 / 1000.0),
                material: l.material.clone(),
            })
            .collect(),
    }
}

pub fn footprint_to_eda_model(fp: &PcbFootprint, doc: &mut DesignDocument) -> FootprintInstance {
    let fp_id = doc.alloc_footprint_id();
    let pads = fp
        .pads
        .iter()
        .map(|p| {
            let pad_id = doc.alloc_pad_id();
            let net_id = p
                .net
                .as_deref()
                .filter(|n| !n.is_empty())
                .map(|n| doc.ensure_net(n));
            PadDef {
                id: pad_id,
                number: p.number.clone(),
                name: p.name.clone(),
                offset: PointNm::from_mm(p.offset_x, p.offset_y),
                shape: match p.shape {
                    PadShape::Rect { width, height } => PadShapeNm::Rect {
                        width: Nm::from_mm(width),
                        height: Nm::from_mm(height),
                    },
                    PadShape::Circle { diameter } => PadShapeNm::Circle {
                        diameter: Nm::from_mm(diameter),
                    },
                    PadShape::Oval { width, height } => PadShapeNm::Oval {
                        width: Nm::from_mm(width),
                        height: Nm::from_mm(height),
                    },
                },
                pad_type: match p.pad_type {
                    PadType::Smd => PadTypeNm::Smd,
                    PadType::ThroughHole { drill_diameter } => PadTypeNm::ThroughHole {
                        drill_nm: Nm::from_mm(drill_diameter),
                    },
                },
                layer: layer_to_eda(p.layer),
                net_id,
                pin_role: p.pin_role.clone(),
            }
        })
        .collect();

    FootprintInstance {
        id: fp_id,
        symbol_id: None,
        ref_des: fp.ref_des.clone(),
        value: fp.value.clone(),
        package_name: fp.package_name.clone(),
        pos: PointNm::from_mm(fp.pos_x, fp.pos_y),
        rotation_mdeg: AngleMillideg::from_deg(fp.rotation_deg),
        side: if fp.is_bottom {
            BoardSide::Back
        } else {
            BoardSide::Front
        },
        locked: false,
        pads,
        courtyard: fp
            .courtyard
            .iter()
            .map(|&(x, y)| PointNm::from_mm(x, y))
            .collect(),
        silkscreen: fp
            .silkscreen_lines
            .iter()
            .map(|&(a, b)| (PointNm::from_mm(a.0, a.1), PointNm::from_mm(b.0, b.1)))
            .collect(),
    }
}

pub fn footprint_from_eda_model(fp: &FootprintInstance, doc: &DesignDocument) -> PcbFootprint {
    let pads = fp
        .pads
        .iter()
        .map(|p| PcbPad {
            number: p.number.clone(),
            name: p.name.clone(),
            offset_x: p.offset.x.to_mm(),
            offset_y: p.offset.y.to_mm(),
            shape: match p.shape {
                PadShapeNm::Rect { width, height } => PadShape::Rect {
                    width: width.to_mm(),
                    height: height.to_mm(),
                },
                PadShapeNm::Circle { diameter } => PadShape::Circle {
                    diameter: diameter.to_mm(),
                },
                PadShapeNm::Oval { width, height } => PadShape::Oval {
                    width: width.to_mm(),
                    height: height.to_mm(),
                },
            },
            pad_type: match p.pad_type {
                PadTypeNm::Smd => PadType::Smd,
                PadTypeNm::ThroughHole { drill_nm } | PadTypeNm::NpTh { drill_nm } => {
                    PadType::ThroughHole {
                        drill_diameter: drill_nm.to_mm(),
                    }
                }
            },
            layer: layer_from_eda(p.layer),
            net: p.net_id.map(|nid| doc.net_name(Some(nid)).to_string()),
            pin_role: p.pin_role.clone(),
        })
        .collect();

    PcbFootprint {
        id: fp.id.raw() as usize,
        ref_des: fp.ref_des.clone(),
        value: fp.value.clone(),
        package_name: fp.package_name.clone(),
        pos_x: fp.pos.x.to_mm(),
        pos_y: fp.pos.y.to_mm(),
        rotation_deg: fp.rotation_mdeg.to_deg(),
        is_bottom: fp.side == BoardSide::Back,
        pads,
        courtyard: fp.courtyard.iter().map(|p| p.to_mm()).collect(),
        silkscreen_lines: fp
            .silkscreen
            .iter()
            .map(|(a, b)| (a.to_mm(), b.to_mm()))
            .collect(),
    }
}

/// Convert a legacy `PcbBoard` into a `DesignDocument`.
pub fn pcb_board_to_design_document(board: &PcbBoard, title: &str) -> DesignDocument {
    migrate_legacy_to_design_document(title, None, Some(board))
}

/// Convert a `DesignDocument` back into a `PcbBoard` for KiCad export, Gerber/Excellon,
/// and legacy callers during the transition period.
pub fn design_document_to_pcb_board(doc: &DesignDocument) -> PcbBoard {
    let mut board = PcbBoard {
        outline: BoardOutline {
            width: doc.board.outline.width_nm.to_mm(),
            height: doc.board.outline.height_nm.to_mm(),
            corner_radius: doc.board.outline.corner_radius_nm.to_mm(),
        },
        stackup: stackup_from_eda(&doc.board.stackup),
        grid_step: doc.board.grid_step_nm.to_mm(),
        snap_to_grid: doc.board.snap_to_grid,
        active_layer: PcbLayer::TopCopper,
        ..PcbBoard::default()
    };

    board.net_classes.clear();
    for nc in doc.net_classes.values() {
        board.net_classes.insert(
            nc.name.clone(),
            NetClass {
                name: nc.name.clone(),
                trace_width: nc.track_width_nm.to_mm(),
                clearance: nc.clearance_nm.to_mm(),
                via_drill: nc.via_drill_nm.to_mm(),
                via_diameter: nc.via_diameter_nm.to_mm(),
            },
        );
    }

    for net in doc.nets.values() {
        if let Some(nc) = doc.net_classes.get(&net.net_class_id) {
            board
                .net_class_assignments
                .insert(net.name.clone(), nc.name.clone());
        }
    }

    for fp in doc.board.footprints.values() {
        board.footprints.push(footprint_from_eda_model(fp, doc));
    }

    for tr in doc.board.tracks.values() {
        board.traces.push(PcbTrace {
            id: tr.id.raw() as usize,
            net: doc.net_name(tr.net_id).to_string(),
            layer: layer_from_eda(tr.layer),
            start: crate::geometry::Point2D::new(tr.start.x.to_mm(), tr.start.y.to_mm()),
            end: crate::geometry::Point2D::new(tr.end.x.to_mm(), tr.end.y.to_mm()),
            width: tr.width_nm.to_mm(),
        });
    }

    for v in doc.board.vias.values() {
        board.vias.push(PcbVia {
            id: v.id.raw() as usize,
            net: doc.net_name(v.net_id).to_string(),
            pos: crate::geometry::Point2D::new(v.pos.x.to_mm(), v.pos.y.to_mm()),
            drill_diameter: v.drill_nm.to_mm(),
            pad_diameter: v.diameter_nm.to_mm(),
            start_layer: layer_from_eda(v.start_layer),
            end_layer: layer_from_eda(v.end_layer),
        });
    }

    board.next_id = doc.id_alloc.clone().next_raw() as usize;
    board.update_ratsnest_connectivity();
    board
}

fn pin_world_pos(comp: &SchematicComponent, pin_id: usize) -> Option<PointNm> {
    let pin = comp.pins().into_iter().find(|p| p.pin_id == pin_id)?;
    let (mut ox, mut oy) = (pin.offset_x, pin.offset_y);
    if comp.flipped_h {
        ox = -ox;
    }
    if comp.flipped_v {
        oy = -oy;
    }
    let rad = (comp.rotation_deg as f32).to_radians();
    let rx = ox * rad.cos() - oy * rad.sin();
    let ry = ox * rad.sin() + oy * rad.cos();
    Some(PointNm::new(
        sch_coord_to_nm(comp.pos_x + rx),
        sch_coord_to_nm(comp.pos_y + ry),
    ))
}

/// Migrate a legacy `MultiSheetSchematic` and/or `PcbBoard` into a unified `DesignDocument`
/// with integer nanometre coordinates and stable linked IDs.
pub fn migrate_legacy_to_design_document(
    title: &str,
    legacy_sch: Option<&MultiSheetSchematic>,
    legacy_pcb: Option<&PcbBoard>,
) -> DesignDocument {
    let mut doc = DesignDocument::new(title);
    let mut symbol_by_ref: HashMap<String, SymbolId> = HashMap::new();

    if let Some(multi) = legacy_sch {
        doc.schematic.sheets.clear();
        let mut first_sheet_id: Option<SheetId> = None;

        for (order, legacy_sheet) in multi.sheets.iter().enumerate() {
            let sheet_id = SheetId(doc.id_alloc.next_raw());
            if first_sheet_id.is_none() {
                first_sheet_id = Some(sheet_id);
            }
            let mut sheet = Sheet::new(sheet_id, &legacy_sheet.title, order as u32);
            let comp_by_legacy_id: HashMap<usize, &SchematicComponent> = legacy_sheet
                .doc
                .components
                .iter()
                .map(|c| (c.id, c))
                .collect();

            for comp in &legacy_sheet.doc.components {
                if comp.kind == ComponentKind::Ground {
                    let pid = doc.alloc_power_port_id();
                    sheet.power_ports.insert(
                        pid,
                        PowerPort {
                            id: pid,
                            net_name: "GND".into(),
                            pos: PointNm::new(
                                sch_coord_to_nm(comp.pos_x),
                                sch_coord_to_nm(comp.pos_y),
                            ),
                            rotation_mdeg: AngleMillideg::from_deg(comp.rotation_deg as f64),
                        },
                    );
                    continue;
                }

                let sym_id = doc.alloc_symbol_id();
                symbol_by_ref.insert(comp.ref_des.clone(), sym_id);

                let pins = comp
                    .pins()
                    .into_iter()
                    .map(|p| SymbolPin {
                        id: doc.alloc_pin_id(),
                        number: format!("{}", p.pin_id + 1),
                        name: p.name,
                        offset: PointNm::new(
                            sch_coord_to_nm(p.offset_x),
                            sch_coord_to_nm(p.offset_y),
                        ),
                        electrical_type: PinElectricalType::Passive,
                    })
                    .collect();

                let sym = SymbolInstance {
                    id: sym_id,
                    ref_des: comp.ref_des.clone(),
                    value: comp.props.value_str.clone(),
                    lib_id: format!("EmbeddedIDE:{:?}", comp.kind),
                    footprint_name: comp.props.footprint_name.clone(),
                    footprint_id: None,
                    pos: PointNm::new(sch_coord_to_nm(comp.pos_x), sch_coord_to_nm(comp.pos_y)),
                    rotation_mdeg: AngleMillideg::from_deg(comp.rotation_deg as f64),
                    mirrored_x: comp.flipped_h,
                    mirrored_y: comp.flipped_v,
                    ref_offset: PointNm::new(
                        sch_coord_to_nm(comp.ref_offset.0),
                        sch_coord_to_nm(comp.ref_offset.1),
                    ),
                    val_offset: PointNm::new(
                        sch_coord_to_nm(comp.val_offset.0),
                        sch_coord_to_nm(comp.val_offset.1),
                    ),
                    pins,
                    properties: Default::default(),
                };
                sheet.symbols.insert(sym_id, sym);
            }

            for wire in &legacy_sheet.doc.wires {
                let Some(from_comp) = comp_by_legacy_id.get(&wire.from.component_id) else {
                    continue;
                };
                let Some(to_comp) = comp_by_legacy_id.get(&wire.to.component_id) else {
                    continue;
                };
                let (Some(start), Some(end)) = (
                    pin_world_pos(from_comp, wire.from.pin_id),
                    pin_world_pos(to_comp, wire.to.pin_id),
                ) else {
                    continue;
                };

                let mut pts = Vec::with_capacity(wire.waypoints.len() + 2);
                pts.push(start);
                for &(wx, wy) in &wire.waypoints {
                    pts.push(PointNm::new(sch_coord_to_nm(wx), sch_coord_to_nm(wy)));
                }
                pts.push(end);

                for pair in pts.windows(2) {
                    let wid = doc.alloc_wire_id();
                    sheet.wires.insert(
                        wid,
                        WireSegment {
                            id: wid,
                            start: pair[0],
                            end: pair[1],
                        },
                    );
                }
            }

            for lbl in &legacy_sheet.doc.net_labels {
                let lid = doc.alloc_label_id();
                sheet.labels.insert(
                    lid,
                    SchematicLabel {
                        id: lid,
                        name: lbl.text.clone(),
                        scope: match lbl.scope {
                            NetLabelScope::Local => LabelScope::Local,
                            NetLabelScope::Global => LabelScope::Global,
                            NetLabelScope::Hierarchical => LabelScope::Hierarchical,
                        },
                        pos: PointNm::new(sch_coord_to_nm(lbl.pos_x), sch_coord_to_nm(lbl.pos_y)),
                        rotation_mdeg: AngleMillideg::ZERO,
                    },
                );
            }

            for port in &legacy_sheet.doc.ports {
                let lid = doc.alloc_label_id();
                sheet.labels.insert(
                    lid,
                    SchematicLabel {
                        id: lid,
                        name: port.name.clone(),
                        scope: LabelScope::Hierarchical,
                        pos: PointNm::new(sch_coord_to_nm(port.pos_x), sch_coord_to_nm(port.pos_y)),
                        rotation_mdeg: AngleMillideg::ZERO,
                    },
                );
            }

            doc.schematic.sheets.insert(sheet_id, sheet);
        }

        if let Some(root) = first_sheet_id {
            doc.schematic.root_sheet_id = root;
        }
    }

    if let Some(board) = legacy_pcb {
        doc.board = BoardModel {
            outline: BoardOutlineModel {
                width_nm: Nm::from_mm(board.outline.width),
                height_nm: Nm::from_mm(board.outline.height),
                corner_radius_nm: Nm::from_mm(board.outline.corner_radius),
                polygon: Vec::new(),
            },
            stackup: stackup_to_eda(&board.stackup),
            grid_step_nm: Nm::from_mm(board.grid_step),
            snap_to_grid: board.snap_to_grid,
            ..BoardModel::default()
        };

        doc.net_classes.clear();
        let mut class_id_by_name = HashMap::new();
        for nc in board.net_classes.values() {
            let id = eda_model::NetClassId(doc.id_alloc.next_raw());
            class_id_by_name.insert(nc.name.clone(), id);
            doc.net_classes.insert(
                id,
                NetClassDef {
                    id,
                    name: nc.name.clone(),
                    track_width_nm: Nm::from_mm(nc.trace_width),
                    clearance_nm: Nm::from_mm(nc.clearance),
                    via_drill_nm: Nm::from_mm(nc.via_drill),
                    via_diameter_nm: Nm::from_mm(nc.via_diameter),
                    diff_pair_width_nm: Nm::from_mm(nc.trace_width),
                    diff_pair_gap_nm: Nm::from_mm(nc.clearance),
                },
            );
        }

        for (net_name, class_name) in &board.net_class_assignments {
            let nid = doc.ensure_net(net_name);
            if let Some(&cid) = class_id_by_name.get(class_name) {
                if let Some(net) = doc.nets.get_mut(&nid) {
                    net.net_class_id = cid;
                }
            }
        }

        let mut fp_id_by_ref: HashMap<String, FootprintId> = HashMap::new();
        for fp in &board.footprints {
            let mut eda_fp = footprint_to_eda_model(fp, &mut doc);
            if let Some(&sym_id) = symbol_by_ref.get(&fp.ref_des) {
                eda_fp.symbol_id = Some(sym_id);
                fp_id_by_ref.insert(fp.ref_des.clone(), eda_fp.id);
            }
            doc.board.footprints.insert(eda_fp.id, eda_fp);
        }

        // Link symbols back to their footprints so renames preserve identity.
        for sheet in doc.schematic.sheets.values_mut() {
            for sym in sheet.symbols.values_mut() {
                if let Some(&fp_id) = fp_id_by_ref.get(&sym.ref_des) {
                    sym.footprint_id = Some(fp_id);
                }
            }
        }

        for tr in &board.traces {
            let net_id: Option<NetId> = if tr.net.is_empty() {
                None
            } else {
                Some(doc.ensure_net(&tr.net))
            };
            let tid = doc.alloc_track_id();
            doc.board.tracks.insert(
                tid,
                TrackSegment {
                    id: tid,
                    net_id,
                    layer: layer_to_eda(tr.layer),
                    start: PointNm::from_mm(tr.start.x, tr.start.y),
                    end: PointNm::from_mm(tr.end.x, tr.end.y),
                    width_nm: Nm::from_mm(tr.width),
                    locked: false,
                },
            );
        }

        for v in &board.vias {
            let net_id: Option<NetId> = if v.net.is_empty() {
                None
            } else {
                Some(doc.ensure_net(&v.net))
            };
            let vid = doc.alloc_via_id();
            doc.board.vias.insert(
                vid,
                ViaDef {
                    id: vid,
                    net_id,
                    pos: PointNm::from_mm(v.pos.x, v.pos.y),
                    drill_nm: Nm::from_mm(v.drill_diameter),
                    diameter_nm: Nm::from_mm(v.pad_diameter),
                    start_layer: layer_to_eda(v.start_layer),
                    end_layer: layer_to_eda(v.end_layer),
                    locked: false,
                },
            );
        }
    }

    let _ = PinAddress {
        component_id: 0,
        pin_id: 0,
    };
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc7351::generate_resistor_0603;
    use crate::kicad_parser::{parse_kicad_mod, parse_kicad_pcb, serialize_kicad_mod};
    use crate::kicad_pcb_export::{export_kicad_pcb, export_kicad_sch};
    use core_simulation::schematic::SchematicDocument;

    #[test]
    fn test_legacy_migration_preserves_ids_and_nanometre_coords() {
        let mut sch_doc = SchematicDocument::new("Main");
        let r1 = sch_doc.add_component(ComponentKind::Resistor, 100.0, 200.0);
        let c1 = sch_doc.add_component(ComponentKind::Capacitor, 300.0, 200.0);
        sch_doc.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: c1,
                pin_id: 0,
            },
        );

        let mut multi = MultiSheetSchematic::new();
        multi.add_sheet("1_main", "Main Sheet", sch_doc);

        let mut board = PcbBoard::new(80.0, 50.0);
        let mut fp_r1 = generate_resistor_0603(1, "R1", "10k", 25.4, 12.7);
        fp_r1.pads[0].net = Some("VCC".into());
        fp_r1.pads[1].net = Some("SIG".into());
        board.add_footprint(fp_r1);
        board.add_trace(
            "SIG",
            PcbLayer::TopCopper,
            crate::geometry::Point2D::new(26.2, 12.7),
            crate::geometry::Point2D::new(40.0, 12.7),
            0.25,
        );
        board.add_via("SIG", crate::geometry::Point2D::new(40.0, 12.7), 0.3, 0.6);

        let migrated = migrate_legacy_to_design_document("TestProject", Some(&multi), Some(&board));
        assert_eq!(migrated.schema_version, eda_model::CURRENT_SCHEMA_VERSION);
        assert_eq!(migrated.board.outline.width_nm, Nm::from_mm(80.0));
        assert_eq!(migrated.board.footprints.len(), 1);
        assert_eq!(migrated.board.tracks.len(), 1);
        assert_eq!(migrated.board.vias.len(), 1);

        let fp = migrated.board.footprints.values().next().unwrap();
        assert_eq!(fp.pos, PointNm::from_mm(25.4, 12.7));
        assert!(
            fp.symbol_id.is_some(),
            "Migrated footprint must link to SymbolId"
        );
        let sym = migrated
            .schematic
            .sheets
            .values()
            .next()
            .unwrap()
            .symbols
            .get(&fp.symbol_id.unwrap())
            .unwrap();
        assert_eq!(sym.footprint_id, Some(fp.id));

        // JSON round-trip of migrated document must be identical
        let json1 = migrated.to_json_pretty().unwrap();
        let reloaded = DesignDocument::from_json_str(&json1).unwrap();
        let json2 = reloaded.to_json_pretty().unwrap();
        assert_eq!(json1, json2);
    }

    #[test]
    fn test_kicad_pcb_roundtrip_through_eda_model() {
        let mut board = PcbBoard::new(60.0, 40.0);
        let mut fp = generate_resistor_0603(1, "R1", "4.7k", 15.0, 20.0);
        fp.pads[0].net = Some("VCC".into());
        fp.pads[1].net = Some("GND".into());
        board.add_footprint(fp);
        board.add_trace(
            "VCC",
            PcbLayer::TopCopper,
            crate::geometry::Point2D::new(14.2, 20.0),
            crate::geometry::Point2D::new(30.0, 20.0),
            0.3,
        );
        board.add_via("GND", crate::geometry::Point2D::new(15.8, 25.0), 0.3, 0.6);

        let kicad_text_1 = export_kicad_pcb(&board);
        let parsed_board_1 = parse_kicad_pcb(&kicad_text_1).unwrap();
        let eda_doc = pcb_board_to_design_document(&parsed_board_1, "RoundTripBoard");
        let json = eda_doc.to_json_pretty().unwrap();
        let eda_reloaded = DesignDocument::from_json_str(&json).unwrap();
        let roundtripped_board = design_document_to_pcb_board(&eda_reloaded);
        let kicad_text_2 = export_kicad_pcb(&roundtripped_board);
        let parsed_board_2 = parse_kicad_pcb(&kicad_text_2).unwrap();

        assert_eq!(
            parsed_board_1.footprints.len(),
            parsed_board_2.footprints.len()
        );
        assert_eq!(parsed_board_1.traces.len(), parsed_board_2.traces.len());
        assert_eq!(parsed_board_1.vias.len(), parsed_board_2.vias.len());
        assert_eq!(
            parsed_board_1.footprints[0].ref_des,
            parsed_board_2.footprints[0].ref_des
        );
    }

    #[test]
    fn test_kicad_mod_and_sch_roundtrip() {
        let mut doc = DesignDocument::new("ModRoundTrip");
        let fp = generate_resistor_0603(1, "R10", "1k", 10.0, 10.0);
        let mod_text_1 = serialize_kicad_mod(&fp);
        let parsed_fp_1 = parse_kicad_mod(&mod_text_1).unwrap();
        let eda_fp = footprint_to_eda_model(&parsed_fp_1, &mut doc);
        let back_fp = footprint_from_eda_model(&eda_fp, &doc);
        let mod_text_2 = serialize_kicad_mod(&back_fp);
        let parsed_fp_2 = parse_kicad_mod(&mod_text_2).unwrap();

        assert_eq!(parsed_fp_1.pads.len(), parsed_fp_2.pads.len());
        assert_eq!(parsed_fp_1.package_name, parsed_fp_2.package_name);

        let mut sch_doc = SchematicDocument::new("SchRoundTrip");
        let r1 = sch_doc.add_component(ComponentKind::Resistor, 50.0, 50.0);
        let gnd = sch_doc.add_component(ComponentKind::Ground, 100.0, 50.0);
        sch_doc.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );
        let sch_text = export_kicad_sch(&sch_doc);
        assert!(sch_text.starts_with("(kicad_sch"));
        assert!(sch_text.contains("(lib_symbols"));
    }
}

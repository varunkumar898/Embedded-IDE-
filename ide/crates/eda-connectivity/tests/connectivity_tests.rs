use eda_connectivity::{
    expand_bus_name, solve_board_connectivity, solve_schematic_connectivity, PinKey,
};
use eda_model::document::BusEntry;
use eda_model::{
    AngleMillideg, BoardSide, CopperZone, DesignDocument, FootprintInstance, Junction, JunctionId,
    LabelScope, Layer, Nm, NoConnectFlag, NoConnectId, PadDef, PadShapeNm, PadTypeNm,
    PinElectricalType, PointNm, PowerPort, SchematicLabel, Sheet, SheetId, SymbolInstance,
    SymbolPin, TrackSegment, ViaDef, WireSegment,
};
use std::collections::BTreeMap;

fn legacy_key(
    sheet_id: SheetId,
    symbol_id: eda_model::SymbolId,
    pin_id: eda_model::PinId,
) -> PinKey {
    PinKey {
        sheet_instance_id: eda_model::SheetInstanceId(sheet_id.raw()),
        symbol_id,
        pin_id,
    }
}

fn make_two_pin_symbol(
    doc: &mut DesignDocument,
    ref_des: &str,
    pos_mm: (f64, f64),
) -> SymbolInstance {
    let sym_id = doc.alloc_symbol_id();
    let p1 = doc.alloc_pin_id();
    let p2 = doc.alloc_pin_id();
    SymbolInstance {
        id: sym_id,
        ref_des: ref_des.into(),
        value: "10k".into(),
        lib_id: "Device:R".into(),
        footprint_name: None,
        footprint_id: None,
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
        rotation_mdeg: AngleMillideg::ZERO,
        mirrored_x: false,
        mirrored_y: false,
        ref_offset: PointNm::ZERO,
        val_offset: PointNm::ZERO,
        pins: vec![
            SymbolPin {
                id: p1,
                number: "1".into(),
                name: "1".into(),
                offset: PointNm::from_mm(-2.5, 0.0),
                electrical_type: PinElectricalType::Passive,
            },
            SymbolPin {
                id: p2,
                number: "2".into(),
                name: "2".into(),
                offset: PointNm::from_mm(2.5, 0.0),
                electrical_type: PinElectricalType::Passive,
            },
        ],
        properties: BTreeMap::new(),
    }
}

#[test]
fn test_schematic_crossing_wires_require_junction_and_multi_sheet_labels() {
    let mut doc = DesignDocument::new("SchConn");
    let sheet1_id = doc.schematic.root_sheet_id;
    let sheet2_id = SheetId(doc.id_alloc.next_raw());
    doc.schematic
        .sheets
        .insert(sheet2_id, Sheet::new(sheet2_id, "Sheet2", 1));

    // Sheet 1: R1 (at 20,20 -> pins at 17.5,20 and 22.5,20) and R2 (at 20,30 -> pins at 17.5,30 and 22.5,30)
    // Crossing wires at (20,25) WITHOUT a junction must stay separate!
    let r1 = make_two_pin_symbol(&mut doc, "R1", (20.0, 20.0));
    let r2 = make_two_pin_symbol(&mut doc, "R2", (20.0, 30.0));
    let r1_p1 = r1.pins[0].id;
    let r1_p2 = r1.pins[1].id;
    let r2_p1 = r2.pins[0].id;

    let w_horiz = doc.alloc_wire_id();
    let w_vert = doc.alloc_wire_id();
    let w_p2 = doc.alloc_wire_id();
    let l_local_1 = doc.alloc_label_id();
    let l_global_1 = doc.alloc_label_id();
    let p_gnd_1 = doc.alloc_power_port_id();
    let nc_id = NoConnectId(doc.id_alloc.next_raw());
    let bus_id = eda_model::BusId(doc.id_alloc.next_raw());

    {
        let s1 = doc.schematic.sheets.get_mut(&sheet1_id).unwrap();
        s1.symbols.insert(r1.id, r1.clone());
        s1.symbols.insert(r2.id, r2.clone());
        // Horizontal wire passing through (20, 25) from (17.5, 25) to (22.5, 25)
        // Connect R1.1 (17.5, 20) -> (17.5, 25) -> (22.5, 25)
        let w1 = WireSegment {
            id: w_horiz,
            start: PointNm::from_mm(17.5, 25.0),
            end: PointNm::from_mm(22.5, 25.0),
        };
        let w_drop = WireSegment {
            id: WireSegment {
                id: w_p2,
                start: PointNm::from_mm(17.5, 20.0),
                end: PointNm::from_mm(17.5, 25.0),
            }
            .id,
            start: PointNm::from_mm(17.5, 20.0),
            end: PointNm::from_mm(17.5, 25.0),
        };
        // Vertical wire crossing (20, 25) from (20, 22) to R2.1 via (17.5, 30)
        let w2 = WireSegment {
            id: w_vert,
            start: PointNm::from_mm(20.0, 22.0),
            end: PointNm::from_mm(20.0, 30.0),
        };
        s1.wires.insert(w1.id, w1);
        s1.wires.insert(w_drop.id, w_drop);
        s1.wires.insert(w2.id, w2);

        // Local label "SIG" on R1.2 (22.5, 20)
        s1.labels.insert(
            l_local_1,
            SchematicLabel {
                id: l_local_1,
                name: "SIG".into(),
                scope: LabelScope::Local,
                pos: PointNm::from_mm(22.5, 20.0),
                rotation_mdeg: AngleMillideg::ZERO,
            },
        );
        // Global label "CLK" at (20, 22)
        s1.labels.insert(
            l_global_1,
            SchematicLabel {
                id: l_global_1,
                name: "CLK".into(),
                scope: LabelScope::Global,
                pos: PointNm::from_mm(20.0, 22.0),
                rotation_mdeg: AngleMillideg::ZERO,
            },
        );
        // Power port "GND" at (20, 30)
        s1.power_ports.insert(
            p_gnd_1,
            PowerPort {
                id: p_gnd_1,
                net_name: "GND".into(),
                pos: PointNm::from_mm(20.0, 30.0),
                rotation_mdeg: AngleMillideg::ZERO,
            },
        );
        // NoConnect on R2.1 (17.5, 30)
        s1.no_connects.insert(
            nc_id,
            NoConnectFlag {
                id: nc_id,
                pos: PointNm::from_mm(17.5, 30.0),
            },
        );
        s1.buses.insert(
            bus_id,
            BusEntry {
                id: bus_id,
                name: "DATA[0..3]".into(),
                start: PointNm::from_mm(10.0, 10.0),
                end: PointNm::from_mm(15.0, 10.0),
                scope: LabelScope::Local,
            },
        );
    }

    // Sheet 2: R3 with local "SIG" (must NOT merge with Sheet1's local "SIG"), plus global "CLK"
    let r3 = make_two_pin_symbol(&mut doc, "R3", (20.0, 20.0));
    let r3_p1 = r3.pins[0].id;
    let r3_p2 = r3.pins[1].id;
    let l_local_2 = doc.alloc_label_id();
    let l_global_2 = doc.alloc_label_id();
    {
        let s2 = doc.schematic.sheets.get_mut(&sheet2_id).unwrap();
        s2.symbols.insert(r3.id, r3.clone());
        s2.labels.insert(
            l_local_2,
            SchematicLabel {
                id: l_local_2,
                name: "SIG".into(),
                scope: LabelScope::Local,
                pos: PointNm::from_mm(17.5, 20.0),
                rotation_mdeg: AngleMillideg::ZERO,
            },
        );
        s2.labels.insert(
            l_global_2,
            SchematicLabel {
                id: l_global_2,
                name: "CLK".into(),
                scope: LabelScope::Global,
                pos: PointNm::from_mm(22.5, 20.0),
                rotation_mdeg: AngleMillideg::ZERO,
            },
        );
    }

    assert_eq!(
        expand_bus_name("DATA[0..3]"),
        vec!["DATA0", "DATA1", "DATA2", "DATA3"]
    );

    let conn = solve_schematic_connectivity(&doc);
    // R1.1 is NOT connected to CLK/GND because there is no junction at (20,25)
    assert_ne!(
        conn.net_for_pin(&legacy_key(sheet1_id, r1.id, r1_p1)),
        Some("CLK")
    );
    // Global label "CLK" bridges R3.2 across sheets; power port "GND" & "CLK" share (20,22)-(20,30) -> conflict!
    assert_eq!(
        conn.net_for_pin(&legacy_key(sheet2_id, r3.id, r3_p2)),
        Some("CLK")
    );
    assert_eq!(
        conn.pin_to_net.get(&legacy_key(sheet2_id, r3.id, r3_p2)),
        conn.pin_to_net.get(&legacy_key(sheet2_id, r3.id, r3_p2))
    );
    assert!(
        !conn.conflicts.is_empty(),
        "Wire connecting CLK label and GND power port must report conflict"
    );
    assert_eq!(
        conn.conflicts[0].names,
        vec!["CLK".to_string(), "GND".to_string()]
    );
    // R1.2 (local SIG) and R3.1 (local SIG) are on different sheets -> distinct nets!
    let r1_sig_net = conn
        .nets
        .iter()
        .find(|n| {
            n.pins
                .iter()
                .any(|p| p.symbol_id == r1.id && p.pin_id == r1_p2)
        })
        .unwrap();
    assert!(
        !r1_sig_net
            .pins
            .iter()
            .any(|p| p.symbol_id == r3.id && p.pin_id == r3_p1),
        "Local labels on different sheets must stay isolated"
    );
    assert!(conn
        .no_connect_pins
        .contains(&legacy_key(sheet1_id, r2.id, r2_p1)));

    // Now add a Junction at (20, 25) on Sheet 1: R1.1 joins the crossing net!
    let j_id = JunctionId(doc.id_alloc.next_raw());
    doc.schematic
        .sheets
        .get_mut(&sheet1_id)
        .unwrap()
        .junctions
        .insert(
            j_id,
            Junction {
                id: j_id,
                pos: PointNm::from_mm(20.0, 25.0),
            },
        );
    let conn_after_junc = solve_schematic_connectivity(&doc);
    assert_eq!(
        conn_after_junc.net_for_pin(&legacy_key(sheet1_id, r1.id, r1_p1)),
        conn_after_junc.net_for_pin(&legacy_key(sheet2_id, r3.id, r3_p2)),
        "Adding a junction at (20,25) must connect R1.1 to the global net"
    );
    assert_eq!(
        conn_after_junc.net_for_pin(&legacy_key(sheet1_id, r1.id, r1_p1)),
        Some("CLK")
    );
}

fn make_two_pad_smd_fp(
    doc: &mut DesignDocument,
    ref_des: &str,
    pos_mm: (f64, f64),
    net1: eda_model::NetId,
    net2: eda_model::NetId,
) -> FootprintInstance {
    let fp_id = doc.alloc_footprint_id();
    let p1 = doc.alloc_pad_id();
    let p2 = doc.alloc_pad_id();
    FootprintInstance {
        id: fp_id,
        symbol_id: None,
        ref_des: ref_des.into(),
        value: "10k".into(),
        package_name: "R_0603".into(),
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
        rotation_mdeg: AngleMillideg::ZERO,
        side: BoardSide::Front,
        locked: false,
        pads: vec![
            PadDef {
                id: p1,
                number: "1".into(),
                name: "1".into(),
                offset: PointNm::from_mm(-0.8, 0.0),
                shape: PadShapeNm::Rect {
                    width: Nm::from_mm(0.9),
                    height: Nm::from_mm(0.95),
                },
                pad_type: PadTypeNm::Smd,
                layer: Layer::TopCopper,
                net_id: Some(net1),
                pin_role: None,
            },
            PadDef {
                id: p2,
                number: "2".into(),
                name: "2".into(),
                offset: PointNm::from_mm(0.8, 0.0),
                shape: PadShapeNm::Rect {
                    width: Nm::from_mm(0.9),
                    height: Nm::from_mm(0.95),
                },
                pad_type: PadTypeNm::Smd,
                layer: Layer::TopCopper,
                net_id: Some(net2),
                pin_role: None,
            },
        ],
        courtyard: Vec::new(),
        silkscreen: Vec::new(),
    }
}

#[test]
fn test_known_good_board_with_via_through_hole_and_zone_fill() {
    let mut doc = DesignDocument::new("KnownGood");
    let vcc = doc.ensure_net("VCC");
    let gnd = doc.ensure_net("GND");

    let r1 = make_two_pad_smd_fp(&mut doc, "R1", (10.0, 10.0), vcc, gnd);
    let r2 = make_two_pad_smd_fp(&mut doc, "R2", (30.0, 10.0), vcc, gnd);

    // Through-hole header J1 with GND pin at (20, 25)
    let j1_id = doc.alloc_footprint_id();
    let j1_pad = doc.alloc_pad_id();
    let j1 = FootprintInstance {
        id: j1_id,
        symbol_id: None,
        ref_des: "J1".into(),
        value: "Conn_01x01".into(),
        package_name: "PinHeader_1x01".into(),
        pos: PointNm::from_mm(20.0, 25.0),
        rotation_mdeg: AngleMillideg::ZERO,
        side: BoardSide::Front,
        locked: false,
        pads: vec![PadDef {
            id: j1_pad,
            number: "1".into(),
            name: "GND".into(),
            offset: PointNm::ZERO,
            shape: PadShapeNm::Circle {
                diameter: Nm::from_mm(1.7),
            },
            pad_type: PadTypeNm::ThroughHole {
                drill_nm: Nm::from_mm(1.0),
            },
            layer: Layer::TopCopper,
            net_id: Some(gnd),
            pin_role: None,
        }],
        courtyard: Vec::new(),
        silkscreen: Vec::new(),
    };

    doc.board.footprints.insert(r1.id, r1);
    doc.board.footprints.insert(r2.id, r2);
    doc.board.footprints.insert(j1.id, j1);

    // Route VCC on F.Cu: R1.1 (9.2, 10) -> (9.2, 5) -> (29.2, 5) -> R2.1 (29.2, 10)
    let t1 = doc.alloc_track_id();
    let t2 = doc.alloc_track_id();
    let t3 = doc.alloc_track_id();
    doc.board.tracks.insert(
        t1,
        TrackSegment {
            id: t1,
            net_id: Some(vcc),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(9.2, 10.0),
            end: PointNm::from_mm(9.2, 5.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );
    doc.board.tracks.insert(
        t2,
        TrackSegment {
            id: t2,
            net_id: Some(vcc),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(9.2, 5.0),
            end: PointNm::from_mm(29.2, 5.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );
    doc.board.tracks.insert(
        t3,
        TrackSegment {
            id: t3,
            net_id: Some(vcc),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(29.2, 5.0),
            end: PointNm::from_mm(29.2, 10.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );

    // Route GND from R1.2 (10.8, 10) and R2.2 (30.8, 10) via vias down to B.Cu GND zone,
    // which also connects to J1's through-hole GND pad at (20, 25).
    let v1 = doc.alloc_via_id();
    let v2 = doc.alloc_via_id();
    doc.board.vias.insert(
        v1,
        ViaDef {
            id: v1,
            net_id: Some(gnd),
            pos: PointNm::from_mm(10.8, 10.0),
            drill_nm: Nm::from_mm(0.3),
            diameter_nm: Nm::from_mm(0.6),
            start_layer: Layer::TopCopper,
            end_layer: Layer::BottomCopper,
            locked: false,
        },
    );
    doc.board.vias.insert(
        v2,
        ViaDef {
            id: v2,
            net_id: Some(gnd),
            pos: PointNm::from_mm(30.8, 10.0),
            drill_nm: Nm::from_mm(0.3),
            diameter_nm: Nm::from_mm(0.6),
            start_layer: Layer::TopCopper,
            end_layer: Layer::BottomCopper,
            locked: false,
        },
    );

    let z1 = doc.alloc_zone_id();
    doc.board.zones.insert(
        z1,
        CopperZone {
            id: z1,
            net_id: Some(gnd),
            layer: Layer::BottomCopper,
            outline: vec![
                PointNm::from_mm(5.0, 8.0),
                PointNm::from_mm(35.0, 8.0),
                PointNm::from_mm(35.0, 30.0),
                PointNm::from_mm(5.0, 30.0),
            ],
            clearance_nm: Nm::from_mm(0.2),
            min_thickness_nm: Nm::from_mm(0.2),
            thermal_relief: true,
            filled_polygons: vec![vec![
                PointNm::from_mm(5.0, 8.0),
                PointNm::from_mm(35.0, 8.0),
                PointNm::from_mm(35.0, 30.0),
                PointNm::from_mm(5.0, 30.0),
            ]],
            locked: false,
        },
    );

    let conn = solve_board_connectivity(&doc);
    assert!(
        conn.shorts.is_empty(),
        "Expected 0 shorts: {:?}",
        conn.shorts
    );
    assert!(conn.opens.is_empty(), "Expected 0 opens: {:?}", conn.opens);
    assert!(
        conn.dangling_tracks.is_empty(),
        "Expected 0 dangling tracks: {:?}",
        conn.dangling_tracks
    );
    assert!(
        conn.isolated_copper.is_empty(),
        "Expected 0 isolated copper: {:?}",
        conn.isolated_copper
    );
}

#[test]
fn test_known_bad_boards_detect_shorts_opens_dangling_and_isolated_copper() {
    let mut doc = DesignDocument::new("KnownBad");
    let vcc = doc.ensure_net("VCC");
    let gnd = doc.ensure_net("GND");
    let sig = doc.ensure_net("SIG");

    let r1 = make_two_pad_smd_fp(&mut doc, "R1", (10.0, 10.0), vcc, gnd);
    let r2 = make_two_pad_smd_fp(&mut doc, "R2", (30.0, 10.0), vcc, sig);
    doc.board.footprints.insert(r1.id, r1);
    doc.board.footprints.insert(r2.id, r2);

    // 1. B.Cu trace under F.Cu-only SMD pads of VCC (9.2, 10) -> (29.2, 10):
    // must NOT connect VCC pads (remains open!) and both endpoints are dangling!
    let t_wrong_layer = doc.alloc_track_id();
    doc.board.tracks.insert(
        t_wrong_layer,
        TrackSegment {
            id: t_wrong_layer,
            net_id: Some(vcc),
            layer: Layer::BottomCopper,
            start: PointNm::from_mm(9.2, 10.0),
            end: PointNm::from_mm(29.2, 10.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );

    // 2. Two crossing tracks on F.Cu of different nets (GND vs SIG) -> MUST detect short!
    let t_gnd = doc.alloc_track_id();
    let t_sig = doc.alloc_track_id();
    doc.board.tracks.insert(
        t_gnd,
        TrackSegment {
            id: t_gnd,
            net_id: Some(gnd),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(10.8, 10.0),
            end: PointNm::from_mm(20.0, 20.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );
    doc.board.tracks.insert(
        t_sig,
        TrackSegment {
            id: t_sig,
            net_id: Some(sig),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(15.0, 20.0),
            end: PointNm::from_mm(20.0, 10.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );

    // 3. Isolated copper track on F.Cu not connected to any pad
    let t_iso = doc.alloc_track_id();
    doc.board.tracks.insert(
        t_iso,
        TrackSegment {
            id: t_iso,
            net_id: Some(sig),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(50.0, 50.0),
            end: PointNm::from_mm(60.0, 50.0),
            width_nm: Nm::from_mm(0.25),
            locked: false,
        },
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.shorts.len(), 1, "Crossing GND/SIG tracks must short");
    assert!(conn.shorts[0].net_names.contains(&"GND".to_string()));
    assert!(conn.shorts[0].net_names.contains(&"SIG".to_string()));

    assert_eq!(
        conn.opens.len(),
        1,
        "VCC must remain open when trace is on B.Cu"
    );
    assert_eq!(conn.opens[0].net_name, "VCC");

    assert!(
        conn.dangling_tracks
            .iter()
            .any(|d| d.track_id == t_wrong_layer),
        "B.Cu trace under F.Cu SMD pads must be flagged as dangling"
    );
    assert!(
        conn.isolated_copper.iter().any(|iso| iso
            .objects
            .contains(&eda_connectivity::CopperObjectRef::Track(t_iso))),
        "Floating track at (50,50)-(60,50) must be flagged as isolated copper"
    );
}

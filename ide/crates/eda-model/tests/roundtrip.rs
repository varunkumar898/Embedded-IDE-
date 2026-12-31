use eda_model::{
    AngleMillideg, BoardSide, BusEntry, CopperZone, DesignDocument, FootprintInstance, LabelScope,
    Layer, Nm, PadDef, PadShapeNm, PadTypeNm, PinElectricalType, PointNm, SchematicLabel, Sheet,
    SheetPin, SheetPinDirection, Stackup, StorageError, SymbolInstance, SymbolPin, TrackSegment,
    ViaDef, WireSegment, CURRENT_SCHEMA_VERSION,
};
use std::collections::BTreeMap;

#[test]
fn test_units_exact_nanometre_conversions() {
    assert_eq!(Nm::from_mm(1.0), Nm(1_000_000));
    assert_eq!(Nm::from_um(35), Nm(35_000));
    assert_eq!(Nm::from_mils(10.0), Nm(254_000));
    assert_eq!(AngleMillideg::from_deg(450.0), AngleMillideg(90_000));
    assert_eq!(AngleMillideg::from_deg(-90.0), AngleMillideg(270_000));
    assert_eq!(
        PointNm::from_mm(0.0, 0.0).distance_sq_i128(PointNm::from_mm(3.0, 4.0)),
        25_000_000_000_000
    );
}

#[test]
fn test_layer_kicad_name_roundtrip() {
    for layer in Layer::COPPER_LAYERS {
        let name = layer.kicad_name();
        assert_eq!(Layer::from_kicad_name(name), Some(layer));
    }
    assert_eq!(Layer::TopCopper.flip_side(), Layer::BottomCopper);
    assert_eq!(Layer::EdgeCuts.flip_side(), Layer::EdgeCuts);
}

#[test]
fn test_design_document_save_load_roundtrip_and_stable_ids() {
    let mut doc = DesignDocument::new("STM32F103_Board");
    doc.metadata.revision = "RevA".into();
    doc.metadata.author = "EmbeddedIDE".into();
    doc.metadata.target_mcu = Some("STM32F103C8T6".into());

    let vcc_id = doc.ensure_net("VCC_3V3");
    let gnd_id = doc.ensure_net("GND");

    let sym_id = doc.alloc_symbol_id();
    let fp_id = doc.alloc_footprint_id();
    let pin1_id = doc.alloc_pin_id();
    let pin2_id = doc.alloc_pin_id();
    let pad1_id = doc.alloc_pad_id();
    let pad2_id = doc.alloc_pad_id();
    let wire_id = doc.alloc_wire_id();
    let label_id = doc.alloc_label_id();
    let track_id = doc.alloc_track_id();
    let via_id = doc.alloc_via_id();
    let zone_id = doc.alloc_zone_id();

    let root = doc.schematic.root_sheet_id;
    let sheet = doc.schematic.sheets.get_mut(&root).unwrap();
    sheet.symbols.insert(
        sym_id,
        SymbolInstance {
            id: sym_id,
            ref_des: "R1".into(),
            value: "10k".into(),
            lib_id: "Device:R".into(),
            footprint_name: Some("Resistor_SMD:R_0603_1608Metric".into()),
            footprint_id: Some(fp_id),
            pos: PointNm::from_mm(50.0, 50.0),
            rotation_mdeg: AngleMillideg::ZERO,
            mirrored_x: false,
            mirrored_y: false,
            ref_offset: PointNm::from_mm(0.0, -2.5),
            val_offset: PointNm::from_mm(0.0, 2.5),
            pins: vec![
                SymbolPin {
                    id: pin1_id,
                    number: "1".into(),
                    name: "1".into(),
                    offset: PointNm::from_mm(-2.54, 0.0),
                    electrical_type: PinElectricalType::Passive,
                },
                SymbolPin {
                    id: pin2_id,
                    number: "2".into(),
                    name: "2".into(),
                    offset: PointNm::from_mm(2.54, 0.0),
                    electrical_type: PinElectricalType::Passive,
                },
            ],
            properties: BTreeMap::new(),
        },
    );
    sheet.wires.insert(
        wire_id,
        WireSegment {
            id: wire_id,
            start: PointNm::from_mm(47.46, 50.0),
            end: PointNm::from_mm(40.0, 50.0),
        },
    );
    sheet.labels.insert(
        label_id,
        SchematicLabel {
            id: label_id,
            name: "VCC_3V3".into(),
            scope: LabelScope::Global,
            pos: PointNm::from_mm(40.0, 50.0),
            rotation_mdeg: AngleMillideg::ZERO,
        },
    );

    doc.board.footprints.insert(
        fp_id,
        FootprintInstance {
            id: fp_id,
            symbol_id: Some(sym_id),
            ref_des: "R1".into(),
            value: "10k".into(),
            package_name: "R_0603".into(),
            pos: PointNm::from_mm(20.0, 30.0),
            rotation_mdeg: AngleMillideg::from_deg(90.0),
            side: BoardSide::Front,
            locked: false,
            pads: vec![
                PadDef {
                    id: pad1_id,
                    number: "1".into(),
                    name: "1".into(),
                    offset: PointNm::from_mm(-0.8, 0.0),
                    shape: PadShapeNm::Rect {
                        width: Nm::from_mm(0.9),
                        height: Nm::from_mm(0.95),
                    },
                    pad_type: PadTypeNm::Smd,
                    layer: Layer::TopCopper,
                    net_id: Some(vcc_id),
                    pin_role: None,
                },
                PadDef {
                    id: pad2_id,
                    number: "2".into(),
                    name: "2".into(),
                    offset: PointNm::from_mm(0.8, 0.0),
                    shape: PadShapeNm::Rect {
                        width: Nm::from_mm(0.9),
                        height: Nm::from_mm(0.95),
                    },
                    pad_type: PadTypeNm::Smd,
                    layer: Layer::TopCopper,
                    net_id: Some(gnd_id),
                    pin_role: None,
                },
            ],
            courtyard: vec![
                PointNm::from_mm(-1.4, -0.7),
                PointNm::from_mm(1.4, -0.7),
                PointNm::from_mm(1.4, 0.7),
                PointNm::from_mm(-1.4, 0.7),
            ],
            silkscreen: Vec::new(),
        },
    );
    doc.board.tracks.insert(
        track_id,
        TrackSegment {
            id: track_id,
            net_id: Some(vcc_id),
            layer: Layer::TopCopper,
            start: PointNm::from_mm(20.0, 29.2),
            end: PointNm::from_mm(35.0, 29.2),
            width_nm: Nm::from_mm(0.5),
            locked: false,
        },
    );
    doc.board.vias.insert(
        via_id,
        ViaDef {
            id: via_id,
            net_id: Some(gnd_id),
            pos: PointNm::from_mm(20.0, 30.8),
            drill_nm: Nm::from_mm(0.3),
            diameter_nm: Nm::from_mm(0.6),
            start_layer: Layer::TopCopper,
            end_layer: Layer::BottomCopper,
            locked: false,
        },
    );
    doc.board.zones.insert(
        zone_id,
        CopperZone {
            id: zone_id,
            net_id: Some(gnd_id),
            layer: Layer::BottomCopper,
            outline: vec![
                PointNm::from_mm(2.0, 2.0),
                PointNm::from_mm(98.0, 2.0),
                PointNm::from_mm(98.0, 78.0),
                PointNm::from_mm(2.0, 78.0),
            ],
            clearance_nm: Nm::from_mm(0.25),
            min_thickness_nm: Nm::from_mm(0.20),
            thermal_relief: true,
            filled_polygons: Vec::new(),
            locked: false,
        },
    );

    // Save to temp file, reload, and verify exact equality and deterministic JSON
    let tmp = tempfile_path("eda_model_roundtrip.edaproj");
    doc.save_to_file(&tmp).unwrap();
    let loaded = DesignDocument::load_from_file(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);

    assert_eq!(doc, loaded);
    assert_eq!(
        doc.to_json_pretty().unwrap(),
        loaded.to_json_pretty().unwrap()
    );

    // Rename ref_des; stable IDs must remain identical
    let mut renamed = loaded;
    renamed
        .schematic
        .sheets
        .get_mut(&root)
        .unwrap()
        .symbols
        .get_mut(&sym_id)
        .unwrap()
        .ref_des = "R42".into();
    renamed.board.footprints.get_mut(&fp_id).unwrap().ref_des = "R42".into();
    assert_eq!(
        renamed.board.footprints.get(&fp_id).unwrap().symbol_id,
        Some(sym_id)
    );
}

#[test]
fn test_unsupported_schema_version_returns_clear_error() {
    let doc = DesignDocument::new("VersionCheck");
    let json = doc.to_json_pretty().unwrap();
    let future_json = json.replace(
        &format!("\"schema_version\": {CURRENT_SCHEMA_VERSION}"),
        "\"schema_version\": 999",
    );
    let err = DesignDocument::from_json_str(&future_json).unwrap_err();
    assert!(matches!(
        err,
        StorageError::UnsupportedSchemaVersion {
            found: 999,
            max_supported: CURRENT_SCHEMA_VERSION
        }
    ));
}

#[test]
fn test_hierarchy_instances_sheet_pins_and_bus_scope_roundtrip() {
    let mut doc = DesignDocument::new("Hierarchy");
    let root_inst = doc.instantiate_root_sheet();
    let child_sheet_id = doc.alloc_sheet_id();
    doc.schematic
        .sheets
        .insert(child_sheet_id, Sheet::new(child_sheet_id, "Child", 1));
    let child_a = doc.instantiate_child_sheet(
        root_inst,
        child_sheet_id,
        "ChannelA",
        PointNm::from_mm(50.0, 40.0),
    );
    let child_b = doc.instantiate_child_sheet(
        root_inst,
        child_sheet_id,
        "ChannelB",
        PointNm::from_mm(50.0, 80.0),
    );
    let pin_id = doc.alloc_sheet_pin_id();
    let pin = SheetPin {
        id: pin_id,
        name: "IN".into(),
        direction: SheetPinDirection::Input,
        pos: PointNm::from_mm(60.0, 40.0),
        rotation_mdeg: AngleMillideg::from_deg(90.0),
    };
    doc.schematic
        .sheet_instances
        .get_mut(&child_a)
        .unwrap()
        .pins
        .insert(pin_id, pin);

    let bus_id = doc.alloc_bus_id();
    let root_sheet = doc.schematic.root_sheet_id;
    doc.schematic
        .sheets
        .get_mut(&root_sheet)
        .unwrap()
        .buses
        .insert(
            bus_id,
            BusEntry {
                id: bus_id,
                name: "DATA[0..7]".into(),
                start: PointNm::from_mm(10.0, 10.0),
                end: PointNm::from_mm(40.0, 10.0),
                scope: LabelScope::Global,
            },
        );

    assert_eq!(doc.schematic.root_instance_id, Some(root_inst));
    assert_eq!(doc.schematic.sheet_instances.len(), 3);
    assert_eq!(
        doc.schematic.sheet_instances[&child_a].parent_instance_id,
        Some(root_inst)
    );
    assert_eq!(
        doc.schematic.sheet_instances[&child_b].sheet_id,
        child_sheet_id
    );

    let json = doc.to_json_pretty().unwrap();
    let loaded = DesignDocument::from_json_str(&json).unwrap();
    assert_eq!(loaded, doc);
    assert_eq!(loaded.to_json_pretty().unwrap(), json);
    assert_eq!(
        loaded.schematic.sheet_instances[&child_a].pins[&pin_id].direction,
        SheetPinDirection::Input
    );
    assert_eq!(
        loaded.schematic.sheets[&root_sheet].buses[&bus_id].scope,
        LabelScope::Global
    );
}

#[test]
fn test_schema_v1_legacy_json_without_new_fields_loads_with_defaults() {
    let mut doc = DesignDocument::new("LegacyJson");
    let root = doc.schematic.root_sheet_id;
    let bus_id = doc.alloc_bus_id();
    doc.schematic.sheets.get_mut(&root).unwrap().buses.insert(
        bus_id,
        BusEntry {
            id: bus_id,
            name: "A[0..1]".into(),
            start: PointNm::ZERO,
            end: PointNm::from_mm(5.0, 0.0),
            scope: LabelScope::Global,
        },
    );
    let json = doc.to_json_pretty().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let sch = value["schematic"].as_object_mut().unwrap();
    sch.remove("root_instance_id");
    sch.remove("sheet_instances");
    let bus_key = bus_id.0.to_string();
    let buses = value["schematic"]["sheets"][root.0.to_string()]["buses"]
        .as_object_mut()
        .unwrap();
    buses[&bus_key].as_object_mut().unwrap().remove("scope");
    let legacy_json = value.to_string();

    let loaded = DesignDocument::from_json_str(&legacy_json).unwrap();
    assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(loaded.schematic.root_instance_id, None);
    assert!(loaded.schematic.sheet_instances.is_empty());
    assert_eq!(
        loaded.schematic.sheets[&root].buses[&bus_id].scope,
        LabelScope::Local
    );
}

#[test]
fn test_stackup_copper_layers_are_stackup_aware() {
    assert_eq!(
        Stackup::default().copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert_eq!(
        Stackup::four_layer_fr4().copper_layers(),
        vec![
            Layer::TopCopper,
            Layer::InnerCopper1,
            Layer::InnerCopper2,
            Layer::BottomCopper
        ]
    );
    let fallback = Stackup {
        copper_layer_count: 6,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: Vec::new(),
    };
    assert_eq!(fallback.copper_layers(), Layer::COPPER_LAYERS.to_vec());
}

fn tempfile_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("embedded_ide_{}_{}", std::process::id(), name))
}

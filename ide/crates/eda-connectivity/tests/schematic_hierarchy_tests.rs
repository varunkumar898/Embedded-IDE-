//! Comprehensive tests for hierarchical schematic connectivity semantics.

use eda_connectivity::{
    expand_bus_name, solve_schematic_connectivity, symbol_pin_world_pos, PinKey,
    ResolvedSchematicNet, SchematicConnectivity,
};
use eda_model::{
    AngleMillideg, BusEntry, DesignDocument, LabelScope, NoConnectFlag, PinElectricalType, PointNm,
    PowerPort, SchematicLabel, Sheet, SheetId, SheetInstanceId, SheetPin, SheetPinDirection,
    SheetPinId, SymbolId, SymbolInstance, SymbolPin, WireId, WireSegment,
};
use std::collections::BTreeMap;

fn add_sheet(doc: &mut DesignDocument, name: &str, order: u32) -> SheetId {
    let id = doc.alloc_sheet_id();
    doc.schematic.sheets.insert(id, Sheet::new(id, name, order));
    id
}

#[allow(clippy::too_many_arguments)]
fn add_symbol(
    doc: &mut DesignDocument,
    sheet_id: SheetId,
    ref_des: &str,
    pos: PointNm,
    rotation_mdeg: i32,
    mirrored_x: bool,
    mirrored_y: bool,
    pins: &[(&str, PointNm, PinElectricalType)],
) -> (SymbolId, Vec<eda_model::PinId>) {
    let sym_id = doc.alloc_symbol_id();
    let mut sym_pins = Vec::new();
    let mut pin_ids = Vec::new();
    for (name, offset, electrical_type) in pins {
        let pin_id = doc.alloc_pin_id();
        pin_ids.push(pin_id);
        sym_pins.push(SymbolPin {
            id: pin_id,
            number: (*name).to_string(),
            name: (*name).to_string(),
            offset: *offset,
            electrical_type: *electrical_type,
        });
    }
    let sym = SymbolInstance {
        id: sym_id,
        ref_des: ref_des.to_string(),
        value: "X".to_string(),
        lib_id: "Test:Part".to_string(),
        footprint_name: None,
        footprint_id: None,
        pos,
        rotation_mdeg: AngleMillideg(rotation_mdeg),
        mirrored_x,
        mirrored_y,
        ref_offset: PointNm::ZERO,
        val_offset: PointNm::ZERO,
        pins: sym_pins,
        properties: BTreeMap::new(),
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .symbols
        .insert(sym_id, sym);
    (sym_id, pin_ids)
}

fn add_one_pin_symbol(
    doc: &mut DesignDocument,
    sheet_id: SheetId,
    ref_des: &str,
    pos_mm: (f64, f64),
) -> (SymbolId, eda_model::PinId) {
    let (sym, pins) = add_symbol(
        doc,
        sheet_id,
        ref_des,
        PointNm::from_mm(pos_mm.0, pos_mm.1),
        0,
        false,
        false,
        &[("1", PointNm::ZERO, PinElectricalType::Passive)],
    );
    (sym, pins[0])
}

fn add_wire(
    doc: &mut DesignDocument,
    sheet_id: SheetId,
    a_mm: (f64, f64),
    b_mm: (f64, f64),
) -> WireId {
    let id = doc.alloc_wire_id();
    let wire = WireSegment {
        id,
        start: PointNm::from_mm(a_mm.0, a_mm.1),
        end: PointNm::from_mm(b_mm.0, b_mm.1),
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .wires
        .insert(id, wire);
    id
}

fn add_label(
    doc: &mut DesignDocument,
    sheet_id: SheetId,
    name: &str,
    scope: LabelScope,
    pos_mm: (f64, f64),
) {
    let id = doc.alloc_label_id();
    let label = SchematicLabel {
        id,
        name: name.to_string(),
        scope,
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
        rotation_mdeg: AngleMillideg::ZERO,
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .labels
        .insert(id, label);
}

fn add_power_port(doc: &mut DesignDocument, sheet_id: SheetId, name: &str, pos_mm: (f64, f64)) {
    let id = doc.alloc_power_port_id();
    let port = PowerPort {
        id,
        net_name: name.to_string(),
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
        rotation_mdeg: AngleMillideg::ZERO,
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .power_ports
        .insert(id, port);
}

fn add_no_connect(doc: &mut DesignDocument, sheet_id: SheetId, pos_mm: (f64, f64)) {
    let id = doc.alloc_no_connect_id();
    let nc = NoConnectFlag {
        id,
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .no_connects
        .insert(id, nc);
}

fn add_junction(doc: &mut DesignDocument, sheet_id: SheetId, pos_mm: (f64, f64)) {
    let id = doc.alloc_junction_id();
    let junction = eda_model::Junction {
        id,
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .junctions
        .insert(id, junction);
}

fn add_bus(
    doc: &mut DesignDocument,
    sheet_id: SheetId,
    name: &str,
    a_mm: (f64, f64),
    b_mm: (f64, f64),
    scope: LabelScope,
) {
    let id = doc.alloc_bus_id();
    let bus = BusEntry {
        id,
        name: name.to_string(),
        start: PointNm::from_mm(a_mm.0, a_mm.1),
        end: PointNm::from_mm(b_mm.0, b_mm.1),
        scope,
    };
    doc.schematic
        .sheets
        .get_mut(&sheet_id)
        .unwrap()
        .buses
        .insert(id, bus);
}

fn add_sheet_pin(
    doc: &mut DesignDocument,
    instance_id: SheetInstanceId,
    name: &str,
    direction: SheetPinDirection,
    pos_mm: (f64, f64),
) -> SheetPinId {
    let id = doc.alloc_sheet_pin_id();
    let pin = SheetPin {
        id,
        name: name.to_string(),
        direction,
        pos: PointNm::from_mm(pos_mm.0, pos_mm.1),
        rotation_mdeg: AngleMillideg::ZERO,
    };
    doc.schematic
        .sheet_instances
        .get_mut(&instance_id)
        .unwrap()
        .pins
        .insert(id, pin);
    id
}

fn key(inst: SheetInstanceId, sym: SymbolId, pin: eda_model::PinId) -> PinKey {
    PinKey {
        sheet_instance_id: inst,
        symbol_id: sym,
        pin_id: pin,
    }
}

fn pin_matches(p: &eda_connectivity::PinRef, k: &PinKey) -> bool {
    p.sheet_instance_id == k.sheet_instance_id && p.symbol_id == k.symbol_id && p.pin_id == k.pin_id
}

fn net_with_pin<'a>(conn: &'a SchematicConnectivity, k: &PinKey) -> &'a ResolvedSchematicNet {
    conn.nets
        .iter()
        .find(|n| n.pins.iter().any(|p| pin_matches(p, k)))
        .expect("pin should belong to an emitted net")
}

fn connected(conn: &SchematicConnectivity, a: &PinKey, b: &PinKey) -> bool {
    conn.nets.iter().any(|n| {
        n.pins.iter().any(|p| pin_matches(p, a)) && n.pins.iter().any(|p| pin_matches(p, b))
    })
}

#[test]
fn test_explicit_hierarchy_child_pin_maps_through_sheet_pin_to_parent_net() {
    let mut doc = DesignDocument::new("ExplicitHierarchy");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "Child", 1);

    let root_inst = doc.instantiate_root_sheet();
    let child_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChildA",
        PointNm::from_mm(100.0, 100.0),
    );

    // Child: symbol pin wired to a hierarchical label "IN".
    let (child_sym, child_pin) = add_one_pin_symbol(&mut doc, child_sheet, "U1", (45.0, 50.0));
    add_wire(&mut doc, child_sheet, (45.0, 50.0), (35.0, 50.0));
    add_label(
        &mut doc,
        child_sheet,
        "IN",
        LabelScope::Hierarchical,
        (35.0, 50.0),
    );

    // Parent: sheet pin (in parent coordinates) wired to local label "SIG".
    let sheet_pin = add_sheet_pin(
        &mut doc,
        child_inst,
        "IN",
        SheetPinDirection::Input,
        (70.0, 40.0),
    );
    add_wire(&mut doc, root_sheet, (60.0, 40.0), (70.0, 40.0));
    add_label(&mut doc, root_sheet, "SIG", LabelScope::Local, (60.0, 40.0));

    let conn = solve_schematic_connectivity(&doc);
    let child_key = key(child_inst, child_sym, child_pin);
    // Local net name includes instance path due to hierarchy.
    let expected_sig = Some("SIG([SheetInstanceId(5), SheetInstanceId(6)])");
    assert_eq!(conn.net_for_pin(&child_key), expected_sig);

    let net = net_with_pin(&conn, &child_key);
    // Local net name includes instance path.
    assert_eq!(net.name, "SIG([SheetInstanceId(5), SheetInstanceId(6)])");
    assert!(!net.is_power);
    assert!(
        conn.conflicts.is_empty(),
        "mapped hier alias must not conflict"
    );

    let pref = net
        .pins
        .iter()
        .find(|p| pin_matches(p, &child_key))
        .expect("child pin ref");
    assert_eq!(pref.sheet_id, child_sheet);
    assert_eq!(pref.sheet_instance_id, child_inst);
    assert_eq!(pref.instance_path, vec![root_inst, child_inst]);
    assert_eq!(pref.symbol_id, child_sym);
    assert_eq!(pref.pin_id, child_pin);
    assert_eq!(pref.ref_des, "U1");

    let spref = net
        .sheet_pins
        .iter()
        .find(|p| p.pin_id == sheet_pin)
        .expect("sheet pin ref in net");
    assert_eq!(spref.sheet_id, child_sheet);
    assert_eq!(spref.sheet_instance_id, child_inst);
    assert_eq!(spref.parent_instance_id, Some(root_inst));
    assert_eq!(spref.instance_path, vec![root_inst, child_inst]);
    assert_eq!(spref.name, "IN");
    assert_eq!(spref.direction, SheetPinDirection::Input);
    // Sheet pin to net mapping uses path-qualified local net name.
    assert_eq!(
        conn.sheet_pin_to_net.get(&(child_inst, sheet_pin)),
        Some(&"SIG([SheetInstanceId(5), SheetInstanceId(6)])".to_string())
    );
}

#[test]
fn test_repeated_instances_isolate_locals_but_share_globals_and_power() {
    let mut doc = DesignDocument::new("RepeatedInstances");
    let child_sheet = add_sheet(&mut doc, "Channel", 1);

    let (loc_sym, loc_pin) = add_one_pin_symbol(&mut doc, child_sheet, "U_LOC", (10.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "LOC",
        LabelScope::Local,
        (10.0, 10.0),
    );
    let (glb_sym, glb_pin) = add_one_pin_symbol(&mut doc, child_sheet, "U_GLB", (20.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "GLB",
        LabelScope::Global,
        (20.0, 10.0),
    );
    let (pwr_sym, pwr_pin) = add_one_pin_symbol(&mut doc, child_sheet, "U_PWR", (30.0, 10.0));
    add_power_port(&mut doc, child_sheet, "GND", (30.0, 10.0));

    let root_inst = doc.instantiate_root_sheet();
    let inst_a = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChannelA",
        PointNm::from_mm(100.0, 30.0),
    );
    let inst_b = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChannelB",
        PointNm::from_mm(100.0, 60.0),
    );

    let conn = solve_schematic_connectivity(&doc);

    // Local scope: distinct PinKeys, distinct components, same local name.
    // Each instance must get a uniquely-named net (name includes instance path).
    let a_loc = key(inst_a, loc_sym, loc_pin);
    let b_loc = key(inst_b, loc_sym, loc_pin);
    assert_ne!(a_loc, b_loc);
    let a_loc_net = conn.net_for_pin(&a_loc);
    let b_loc_net = conn.net_for_pin(&b_loc);
    // Nets must have different names; they incorporate the instance path.
    assert!(
        a_loc_net.is_some() && b_loc_net.is_some(),
        "both instances must have a net"
    );
    assert!(
        a_loc_net.unwrap() != b_loc_net.unwrap(),
        "local nets must have different names: {:?} vs {:?}",
        a_loc_net,
        b_loc_net
    );
    assert!(
        !connected(&conn, &a_loc, &b_loc),
        "local labels isolated per instance"
    );
    // Each instance's net must be distinct from the other.
    let loc_nets: Vec<&ResolvedSchematicNet> = conn
        .nets
        .iter()
        .filter(|n| n.name == a_loc_net.unwrap() || n.name == b_loc_net.unwrap())
        .collect();
    assert_eq!(loc_nets.len(), 2, "two distinct local nets");
    assert!(loc_nets.iter().all(|n| n.pins.len() == 1));

    // Global scope: bridges both instances into one net.
    let a_glb = key(inst_a, glb_sym, glb_pin);
    let b_glb = key(inst_b, glb_sym, glb_pin);
    assert!(
        connected(&conn, &a_glb, &b_glb),
        "global label must bridge instances"
    );
    let glb_net = net_with_pin(&conn, &a_glb);
    assert_eq!(glb_net.name, "GLB");
    assert_eq!(glb_net.pins.len(), 2);
    assert!(!glb_net.is_power);

    // Power scope: bridges and is flagged is_power.
    let a_pwr = key(inst_a, pwr_sym, pwr_pin);
    let b_pwr = key(inst_b, pwr_sym, pwr_pin);
    assert!(
        connected(&conn, &a_pwr, &b_pwr),
        "power ports bridge instances"
    );
    let pwr_net = net_with_pin(&conn, &a_pwr);
    assert_eq!(pwr_net.name, "GND");
    assert!(pwr_net.is_power);
    assert_eq!(pwr_net.pins.len(), 2);

    // Global and power nets still merge across instances.
    for pref in glb_net.pins.iter() {
        match pref.sheet_instance_id {
            id if id == inst_a => assert_eq!(pref.instance_path, vec![root_inst, inst_a]),
            id if id == inst_b => assert_eq!(pref.instance_path, vec![root_inst, inst_b]),
            other => panic!("unexpected instance {other:?}"),
        }
        assert_eq!(pref.sheet_id, child_sheet);
    }
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_nested_hierarchy_root_mid_leaf_paths_and_pin_mapping() {
    let mut doc = DesignDocument::new("NestedHierarchy");
    let root_sheet = doc.schematic.root_sheet_id;
    let mid_sheet = add_sheet(&mut doc, "Mid", 1);
    let leaf_sheet = add_sheet(&mut doc, "Leaf", 2);

    let root_inst = doc.instantiate_root_sheet();
    let mid_inst =
        doc.instantiate_child_sheet(root_inst, mid_sheet, "Mid", PointNm::from_mm(100.0, 100.0));
    let leaf_inst =
        doc.instantiate_child_sheet(mid_inst, leaf_sheet, "Leaf", PointNm::from_mm(200.0, 200.0));

    // Leaf: pin wired to hierarchical label LEAF_IN.
    let (leaf_sym, leaf_pin) = add_one_pin_symbol(&mut doc, leaf_sheet, "U_LEAF", (10.0, 10.0));
    add_wire(&mut doc, leaf_sheet, (10.0, 10.0), (20.0, 10.0));
    add_label(
        &mut doc,
        leaf_sheet,
        "LEAF_IN",
        LabelScope::Hierarchical,
        (20.0, 10.0),
    );
    let leaf_pin_id = add_sheet_pin(
        &mut doc,
        leaf_inst,
        "LEAF_IN",
        SheetPinDirection::Input,
        (40.0, 30.0),
    );

    // Mid: hierarchical label TOP wired to the leaf sheet pin at (40,30).
    add_label(
        &mut doc,
        mid_sheet,
        "TOP",
        LabelScope::Hierarchical,
        (30.0, 30.0),
    );
    add_wire(&mut doc, mid_sheet, (30.0, 30.0), (40.0, 30.0));
    let mid_pin_id = add_sheet_pin(
        &mut doc,
        mid_inst,
        "TOP",
        SheetPinDirection::Input,
        (60.0, 20.0),
    );

    // Root: local SIG wired to the mid sheet pin.
    add_wire(&mut doc, root_sheet, (50.0, 20.0), (60.0, 20.0));
    add_label(&mut doc, root_sheet, "SIG", LabelScope::Local, (50.0, 20.0));

    let conn = solve_schematic_connectivity(&doc);
    let leaf_key = key(leaf_inst, leaf_sym, leaf_pin);
    // Local net name includes full instance path through hierarchy.
    let expected_sig = Some("SIG([SheetInstanceId(6), SheetInstanceId(7), SheetInstanceId(8)])");
    assert_eq!(conn.net_for_pin(&leaf_key), expected_sig);
    let net = net_with_pin(&conn, &leaf_key);
    assert_eq!(net.pins.len(), 1);
    assert_eq!(
        net.pins[0].instance_path,
        vec![root_inst, mid_inst, leaf_inst]
    );
    assert_eq!(net.pins[0].sheet_id, leaf_sheet);
    assert_eq!(net.sheet_pins.len(), 2);

    let mid_sp = net
        .sheet_pins
        .iter()
        .find(|p| p.pin_id == mid_pin_id && p.sheet_instance_id == mid_inst)
        .expect("mid sheet pin");
    assert_eq!(mid_sp.sheet_id, mid_sheet);
    assert_eq!(mid_sp.parent_instance_id, Some(root_inst));
    assert_eq!(mid_sp.instance_path, vec![root_inst, mid_inst]);

    let leaf_sp = net
        .sheet_pins
        .iter()
        .find(|p| p.pin_id == leaf_pin_id && p.sheet_instance_id == leaf_inst)
        .expect("leaf sheet pin");
    assert_eq!(leaf_sp.sheet_id, leaf_sheet);
    assert_eq!(leaf_sp.parent_instance_id, Some(mid_inst));
    assert_eq!(leaf_sp.instance_path, vec![root_inst, mid_inst, leaf_inst]);

    // Sheet pin to net mapping uses path-qualified local net name.
    assert_eq!(
        conn.sheet_pin_to_net.get(&(mid_inst, mid_pin_id)),
        Some(&"SIG([SheetInstanceId(6), SheetInstanceId(7), SheetInstanceId(8)])".to_string())
    );
    // Sheet pin to net mapping uses path-qualified local net name.
    assert_eq!(
        conn.sheet_pin_to_net.get(&(leaf_inst, leaf_pin_id)),
        Some(&"SIG([SheetInstanceId(6), SheetInstanceId(7), SheetInstanceId(8)])".to_string())
    );
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_legacy_flat_sheets_fall_back_to_per_sheet_instances() {
    let mut doc = DesignDocument::new("LegacyFlat");
    let root_sheet = doc.schematic.root_sheet_id;
    let second_sheet = add_sheet(&mut doc, "Second", 1);
    assert!(doc.schematic.sheet_instances.is_empty());

    let (r1, r1_pin) = add_one_pin_symbol(&mut doc, root_sheet, "R1", (10.0, 10.0));
    add_label(
        &mut doc,
        root_sheet,
        "LOCAL",
        LabelScope::Local,
        (10.0, 10.0),
    );
    let (r2, r2_pin) = add_one_pin_symbol(&mut doc, root_sheet, "R2", (20.0, 10.0));
    add_label(
        &mut doc,
        root_sheet,
        "GLOBAL",
        LabelScope::Global,
        (20.0, 10.0),
    );

    let (s1, s1_pin) = add_one_pin_symbol(&mut doc, second_sheet, "S1", (10.0, 10.0));
    add_label(
        &mut doc,
        second_sheet,
        "LOCAL",
        LabelScope::Local,
        (10.0, 10.0),
    );
    let (s2, s2_pin) = add_one_pin_symbol(&mut doc, second_sheet, "S2", (20.0, 10.0));
    add_label(
        &mut doc,
        second_sheet,
        "GLOBAL",
        LabelScope::Global,
        (20.0, 10.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let root_inst = SheetInstanceId(root_sheet.raw());
    let second_inst = SheetInstanceId(second_sheet.raw());

    let root_local = key(root_inst, r1, r1_pin);
    let second_local = key(second_inst, s1, s1_pin);
    assert!(!connected(&conn, &root_local, &second_local));
    assert_eq!(conn.net_for_pin(&root_local), Some("LOCAL"));
    assert_eq!(conn.net_for_pin(&second_local), Some("LOCAL"));
    assert_eq!(
        net_with_pin(&conn, &root_local).pins[0].instance_path,
        vec![root_inst]
    );
    assert_eq!(
        net_with_pin(&conn, &second_local).pins[0].instance_path,
        vec![second_inst]
    );

    let root_global = key(root_inst, r2, r2_pin);
    let second_global = key(second_inst, s2, s2_pin);
    assert!(connected(&conn, &root_global, &second_global));
    assert_eq!(net_with_pin(&conn, &root_global).name, "GLOBAL");
    assert_eq!(net_with_pin(&conn, &root_global).pins.len(), 2);
}

#[test]
fn test_label_scopes_and_conflict_reporting() {
    let mut doc = DesignDocument::new("LabelScopes");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "Child", 1);
    let root_inst = doc.instantiate_root_sheet();
    let child_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChildA",
        PointNm::from_mm(100.0, 100.0),
    );

    // No false conflict: parent local SIG + child hierarchical IN.
    let (csym, cpin) = add_one_pin_symbol(&mut doc, child_sheet, "C1", (10.0, 10.0));
    add_wire(&mut doc, child_sheet, (10.0, 10.0), (20.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "IN",
        LabelScope::Hierarchical,
        (20.0, 10.0),
    );
    let _pin_in = add_sheet_pin(
        &mut doc,
        child_inst,
        "IN",
        SheetPinDirection::Input,
        (10.0, 10.0),
    );
    add_label(&mut doc, root_sheet, "SIG", LabelScope::Local, (10.0, 10.0));

    // Real conflict: global CLK + power GND on the same wire with a pin.
    let (conf_sym, conf_pin) = add_one_pin_symbol(&mut doc, root_sheet, "C2", (60.0, 10.0));
    add_wire(&mut doc, root_sheet, (50.0, 10.0), (70.0, 10.0));
    add_label(
        &mut doc,
        root_sheet,
        "CLK",
        LabelScope::Global,
        (50.0, 10.0),
    );
    add_power_port(&mut doc, root_sheet, "GND", (70.0, 10.0));

    // Conflict: local label + different global label on same wire.
    let (mix_sym, mix_pin) = add_one_pin_symbol(&mut doc, root_sheet, "C3", (110.0, 10.0));
    add_wire(&mut doc, root_sheet, (100.0, 10.0), (120.0, 10.0));
    add_label(
        &mut doc,
        root_sheet,
        "LOCA",
        LabelScope::Local,
        (100.0, 10.0),
    );
    add_label(
        &mut doc,
        root_sheet,
        "GBLB",
        LabelScope::Global,
        (120.0, 10.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let child_key = key(child_inst, csym, cpin);
    // Local net name includes instance path due to hierarchy.
    let sig_name = "SIG([SheetInstanceId(5), SheetInstanceId(6)])";
    assert_eq!(conn.net_for_pin(&child_key), Some(sig_name));
    assert_eq!(
        conn.net_for_pin(&key(child_inst, csym, cpin)),
        Some(sig_name)
    );

    // Global + power conflict details.
    let conf_key = key(root_inst, conf_sym, conf_pin);
    let conf_net = net_with_pin(&conn, &conf_key);
    assert_eq!(conf_net.name, "CLK");
    assert!(conf_net.is_power);
    let gnd_conflict = conn
        .conflicts
        .iter()
        .find(|c| c.names == vec!["CLK".to_string(), "GND".to_string()])
        .expect("CLK/GND conflict");
    assert_eq!(gnd_conflict.sheet_id, root_sheet);
    assert_eq!(gnd_conflict.sheet_instance_id, root_inst);
    assert_eq!(gnd_conflict.instance_path, vec![root_inst]);
    assert_eq!(gnd_conflict.location, PointNm::from_mm(70.0, 10.0));
    assert!(!gnd_conflict.description.is_empty());

    // Local + global conflict.
    let mix_key = key(root_inst, mix_sym, mix_pin);
    assert_eq!(conn.net_for_pin(&mix_key), Some("GBLB"));
    let mix_conflict = conn
        .conflicts
        .iter()
        .find(|c| c.names == vec!["GBLB".to_string(), "LOCA".to_string()])
        .expect("GBLB/LOCA conflict");
    assert_eq!(mix_conflict.sheet_id, root_sheet);
    assert_eq!(mix_conflict.sheet_instance_id, root_inst);
    assert_eq!(mix_conflict.instance_path, vec![root_inst]);
    assert_eq!(mix_conflict.location, PointNm::from_mm(100.0, 10.0));

    // The mapped hierarchical alias itself never produces a conflict.
    assert!(
        !conn
            .conflicts
            .iter()
            .any(|c| c.names.contains(&"IN".to_string()) || c.names.contains(&"SIG".to_string())),
        "mapped hierarchical label must not conflict: {:?}",
        conn.conflicts
    );
    assert_eq!(conn.conflicts.len(), 2);
}

#[test]
fn test_no_connect_flags_and_no_connect_pin_type() {
    let mut doc = DesignDocument::new("NoConnect");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    // Flag directly on pin position.
    let (s1, p1) = add_one_pin_symbol(&mut doc, root, "U1", (10.0, 10.0));
    add_no_connect(&mut doc, root, (10.0, 10.0));

    // PinElectricalType::NoConnect without a flag.
    let sym2 = doc.alloc_symbol_id();
    let p2_id = doc.alloc_pin_id();
    doc.schematic.sheets.get_mut(&root).unwrap().symbols.insert(
        sym2,
        SymbolInstance {
            id: sym2,
            ref_des: "U2".into(),
            value: "X".into(),
            lib_id: "Test:Part".into(),
            footprint_name: None,
            footprint_id: None,
            pos: PointNm::from_mm(20.0, 10.0),
            rotation_mdeg: AngleMillideg::ZERO,
            mirrored_x: false,
            mirrored_y: false,
            ref_offset: PointNm::ZERO,
            val_offset: PointNm::ZERO,
            pins: vec![SymbolPin {
                id: p2_id,
                number: "1".into(),
                name: "1".into(),
                offset: PointNm::ZERO,
                electrical_type: PinElectricalType::NoConnect,
            }],
            properties: BTreeMap::new(),
        },
    );

    // Two-pin symbol with flag on only one pin.
    let (s3, pins3) = add_symbol(
        &mut doc,
        root,
        "U3",
        PointNm::from_mm(40.0, 10.0),
        0,
        false,
        false,
        &[
            ("1", PointNm::from_mm(-5.0, 0.0), PinElectricalType::Passive),
            ("2", PointNm::from_mm(5.0, 0.0), PinElectricalType::Passive),
        ],
    );
    add_no_connect(&mut doc, root, (35.0, 10.0));

    // Flag at a position where no pin exists must not mark nearby pins.
    let (s4, p4) = add_one_pin_symbol(&mut doc, root, "U4", (60.0, 10.0));
    add_no_connect(&mut doc, root, (50.0, 10.0));
    let (s5, p5) = add_one_pin_symbol(&mut doc, root, "U5", (70.0, 10.0));

    let conn = solve_schematic_connectivity(&doc);
    let k1 = key(root_inst, s1, p1);
    let k2 = key(root_inst, sym2, p2_id);
    let k3a = key(root_inst, s3, pins3[0]);
    let k3b = key(root_inst, s3, pins3[1]);
    let k4 = key(root_inst, s4, p4);
    let k5 = key(root_inst, s5, p5);

    assert!(conn.no_connect_pins.contains(&k1), "flagged pin");
    assert!(conn.no_connect_pins.contains(&k2), "NoConnect pin type");
    assert!(
        conn.no_connect_pins.contains(&k3a),
        "flagged pin of 2-pin symbol"
    );
    assert!(!conn.no_connect_pins.contains(&k3b), "other pin not marked");
    assert!(!conn.no_connect_pins.contains(&k4));
    assert!(!conn.no_connect_pins.contains(&k5));
    assert_eq!(conn.no_connect_pins.len(), 3);
}

#[test]
fn test_expand_bus_name_valid_and_invalid_forms() {
    assert_eq!(
        expand_bus_name("DATA[0..3]"),
        vec!["DATA0", "DATA1", "DATA2", "DATA3"]
    );
    assert_eq!(
        expand_bus_name("ADDR[0:2]"),
        vec!["ADDR0", "ADDR1", "ADDR2"]
    );
    // Reversed ranges are normalized to ascending member order.
    assert_eq!(expand_bus_name("BUS[3..1]"), vec!["BUS1", "BUS2", "BUS3"]);
    assert_eq!(expand_bus_name("REV[2:0]"), vec!["REV0", "REV1", "REV2"]);
    assert_eq!(expand_bus_name("SINGLE[5..5]"), vec!["SINGLE5"]);

    for bad in [
        "",
        "DATA",
        "DATA[]",
        "DATA[0]",
        "DATA[0..]",
        "DATA[..3]",
        "DATA[a..b]",
        "DATA[0..3]tail",
        "DATA[0..3",
        "DATA0..3]",
        "DATA[-1..3]",
        "DATA[0..3..5]",
        "DATA[0:2:3]",
        "DATA[0]x",
    ] {
        assert!(
            expand_bus_name(bad).is_empty(),
            "{bad:?} should be rejected as invalid bus notation"
        );
    }
}

#[test]
fn test_bus_entry_with_member_labels_creates_distinct_member_nets() {
    let mut doc = DesignDocument::new("BusMembers");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    add_bus(
        &mut doc,
        root,
        "DATA[0..3]",
        (0.0, 20.0),
        (100.0, 20.0),
        LabelScope::Local,
    );

    let mut keys = Vec::new();
    for i in 0..4 {
        let x = 10.0 + i as f64 * 15.0;
        let (sym, pin) = add_one_pin_symbol(&mut doc, root, &format!("U{i}"), (x, 40.0));
        add_label(
            &mut doc,
            root,
            &format!("DATA{i}"),
            LabelScope::Local,
            (x, 40.0),
        );
        keys.push(key(root_inst, sym, pin));
    }

    let conn = solve_schematic_connectivity(&doc);
    for (i, k) in keys.iter().enumerate() {
        assert_eq!(
            conn.net_for_pin(k),
            Some(format!("DATA{i}").as_str()),
            "member {i} must land on its own net"
        );
    }
    for i in 0..4 {
        for j in (i + 1)..4 {
            assert!(
                !connected(&conn, &keys[i], &keys[j]),
                "bus members {i} and {j} must not be shorted"
            );
        }
    }

    let bus = conn
        .buses
        .iter()
        .find(|b| b.name == "DATA[0..3]")
        .expect("bus metadata record");
    assert_eq!(bus.scope, LabelScope::Local);
    assert_eq!(bus.sheet_instance_id, root_inst);
    assert_eq!(bus.instance_path, vec![root_inst]);
    assert_eq!(bus.members, vec!["DATA0", "DATA1", "DATA2", "DATA3"]);

    let net0 = net_with_pin(&conn, &keys[0]);
    assert!(net0.bus_members.contains(&"DATA0".to_string()));
    assert!(net0.bus_members.contains(&"DATA3".to_string()));
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_global_bus_bridges_sheets_while_local_bus_stays_isolated_per_instance() {
    let mut doc = DesignDocument::new("BusScopes");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "BusChild", 1);
    let root_inst = doc.instantiate_root_sheet();

    // Root: global bus GB[0..1] with a local member label GB0.
    add_bus(
        &mut doc,
        root_sheet,
        "GB[0..1]",
        (0.0, 100.0),
        (50.0, 100.0),
        LabelScope::Global,
    );
    let (root_gsym, root_gpin) = add_one_pin_symbol(&mut doc, root_sheet, "R_G0", (10.0, 120.0));
    add_label(
        &mut doc,
        root_sheet,
        "GB0",
        LabelScope::Local,
        (10.0, 120.0),
    );

    // Child: local bus LB[0..1] plus global bus GB[0..1].
    add_bus(
        &mut doc,
        child_sheet,
        "LB[0..1]",
        (0.0, 100.0),
        (50.0, 100.0),
        LabelScope::Local,
    );
    let (cl0_sym, cl0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "L0", (10.0, 120.0));
    add_label(
        &mut doc,
        child_sheet,
        "LB0",
        LabelScope::Local,
        (10.0, 120.0),
    );
    let (cl1_sym, cl1_pin) = add_one_pin_symbol(&mut doc, child_sheet, "L1", (20.0, 120.0));
    add_label(
        &mut doc,
        child_sheet,
        "LB1",
        LabelScope::Local,
        (20.0, 120.0),
    );

    add_bus(
        &mut doc,
        child_sheet,
        "GB[0..1]",
        (0.0, 200.0),
        (50.0, 200.0),
        LabelScope::Global,
    );
    let (cg0_sym, cg0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "G0", (10.0, 220.0));
    add_label(
        &mut doc,
        child_sheet,
        "GB0",
        LabelScope::Local,
        (10.0, 220.0),
    );
    let (cg1_sym, cg1_pin) = add_one_pin_symbol(&mut doc, child_sheet, "G1", (20.0, 220.0));
    add_label(
        &mut doc,
        child_sheet,
        "GB1",
        LabelScope::Local,
        (20.0, 220.0),
    );

    let inst_a = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "BusA",
        PointNm::from_mm(100.0, 100.0),
    );
    let inst_b = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "BusB",
        PointNm::from_mm(200.0, 100.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let root_g0 = key(root_inst, root_gsym, root_gpin);
    let a_g0 = key(inst_a, cg0_sym, cg0_pin);
    let b_g0 = key(inst_b, cg0_sym, cg0_pin);
    let a_g1 = key(inst_a, cg1_sym, cg1_pin);
    let b_g1 = key(inst_b, cg1_sym, cg1_pin);

    assert!(connected(&conn, &root_g0, &a_g0));
    assert!(connected(&conn, &root_g0, &b_g0));
    assert!(connected(&conn, &a_g1, &b_g1));
    assert!(!connected(&conn, &a_g0, &a_g1));
    assert_eq!(net_with_pin(&conn, &root_g0).name, "GB0");
    assert_eq!(net_with_pin(&conn, &root_g0).pins.len(), 3);

    let a_l0 = key(inst_a, cl0_sym, cl0_pin);
    let b_l0 = key(inst_b, cl0_sym, cl0_pin);
    let a_l1 = key(inst_a, cl1_sym, cl1_pin);
    let b_l1 = key(inst_b, cl1_sym, cl1_pin);
    assert!(
        !connected(&conn, &a_l0, &b_l0),
        "local bus isolated between instances"
    );
    assert!(
        !connected(&conn, &a_l1, &b_l1),
        "local bus isolated between instances"
    );
    assert!(!connected(&conn, &a_l0, &a_l1));
    let lb0_nets: Vec<&ResolvedSchematicNet> = conn
        .nets
        .iter()
        .filter(|n| n.name.starts_with("LB0("))
        .collect();
    assert_eq!(lb0_nets.len(), 2);
    assert!(lb0_nets.iter().all(|n| n.pins.len() == 1));

    // Bus metadata records for both instances and root.
    let a_local_bus = conn
        .buses
        .iter()
        .find(|b| {
            b.name == "LB[0..1]"
                && b.sheet_instance_id == inst_a
                && b.instance_path == vec![root_inst, inst_a]
        })
        .expect("instance A local bus record");
    assert_eq!(a_local_bus.scope, LabelScope::Local);
    assert_eq!(a_local_bus.members, vec!["LB0", "LB1"]);
    let b_global_bus = conn
        .buses
        .iter()
        .find(|b| b.name == "GB[0..1]" && b.sheet_instance_id == inst_b)
        .expect("instance B global bus record");
    assert_eq!(b_global_bus.scope, LabelScope::Global);
    assert_eq!(b_global_bus.instance_path, vec![root_inst, inst_b]);
    assert_eq!(b_global_bus.members, vec!["GB0", "GB1"]);
    let root_bus = conn
        .buses
        .iter()
        .find(|b| b.name == "GB[0..1]" && b.sheet_instance_id == root_inst)
        .expect("root global bus record");
    assert_eq!(root_bus.instance_path, vec![root_inst]);
    assert_eq!(
        conn.buses.iter().filter(|b| b.name == "LB[0..1]").count(),
        2
    );
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_bus_range_label_expands_with_label_scope() {
    let mut doc = DesignDocument::new("BusRangeLabel");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "RangeChild", 1);
    let root_inst = doc.instantiate_root_sheet();
    let child_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "RangeChildA",
        PointNm::from_mm(100.0, 100.0),
    );

    // Global bus-range label on a local-scoped bus bridges members globally.
    add_bus(
        &mut doc,
        root_sheet,
        "GB[0..1]",
        (0.0, 50.0),
        (100.0, 50.0),
        LabelScope::Local,
    );
    add_label(
        &mut doc,
        root_sheet,
        "GB[0..1]",
        LabelScope::Global,
        (50.0, 50.0),
    );
    let (r_g0_sym, r_g0_pin) = add_one_pin_symbol(&mut doc, root_sheet, "RG0", (60.0, 30.0));
    add_label(&mut doc, root_sheet, "GB0", LabelScope::Local, (60.0, 30.0));
    let (r_g1_sym, r_g1_pin) = add_one_pin_symbol(&mut doc, root_sheet, "RG1", (70.0, 30.0));
    add_label(&mut doc, root_sheet, "GB1", LabelScope::Local, (70.0, 30.0));

    // Local bus-range label on another local bus must stay local.
    add_bus(
        &mut doc,
        root_sheet,
        "LB[0..1]",
        (0.0, 150.0),
        (100.0, 150.0),
        LabelScope::Local,
    );
    add_label(
        &mut doc,
        root_sheet,
        "LB[0..1]",
        LabelScope::Local,
        (50.0, 150.0),
    );
    let (r_l0_sym, r_l0_pin) = add_one_pin_symbol(&mut doc, root_sheet, "RL0", (60.0, 130.0));
    add_label(
        &mut doc,
        root_sheet,
        "LB0",
        LabelScope::Local,
        (60.0, 130.0),
    );

    // Child uses global labels of those member names.
    let (c_g0_sym, c_g0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "CG0", (10.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "GB0",
        LabelScope::Global,
        (10.0, 10.0),
    );
    let (c_g1_sym, c_g1_pin) = add_one_pin_symbol(&mut doc, child_sheet, "CG1", (20.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "GB1",
        LabelScope::Global,
        (20.0, 10.0),
    );
    let (c_l0_sym, c_l0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "CL0", (30.0, 10.0));
    add_label(
        &mut doc,
        child_sheet,
        "LB0",
        LabelScope::Global,
        (30.0, 10.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let r_g0 = key(root_inst, r_g0_sym, r_g0_pin);
    let c_g0 = key(child_inst, c_g0_sym, c_g0_pin);
    let r_g1 = key(root_inst, r_g1_sym, r_g1_pin);
    let c_g1 = key(child_inst, c_g1_sym, c_g1_pin);
    assert!(
        connected(&conn, &r_g0, &c_g0),
        "global bus-range label exposes GB0 globally"
    );
    assert!(
        connected(&conn, &r_g1, &c_g1),
        "global bus-range label exposes GB1 globally"
    );
    assert!(!connected(&conn, &c_g0, &c_g1));
    assert_eq!(net_with_pin(&conn, &r_g0).name, "GB0");
    assert_eq!(net_with_pin(&conn, &r_g1).name, "GB1");

    let r_l0 = key(root_inst, r_l0_sym, r_l0_pin);
    let c_l0 = key(child_inst, c_l0_sym, c_l0_pin);
    assert!(
        !connected(&conn, &r_l0, &c_l0),
        "local bus-range label must not bridge to a global label"
    );
    assert_eq!(
        conn.nets.iter().filter(|n| n.name == "LB0").count(),
        2,
        "one local LB0 net and one isolated global LB0 net"
    );
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_hierarchical_bus_sheet_pin_taps_parent_bus_and_does_not_overconnect() {
    let mut doc = DesignDocument::new("HierBusPin");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "BusLeaf", 1);
    let root_inst = doc.instantiate_root_sheet();

    // Parent bus DATA[0..3] and visible parent member labels.
    add_bus(
        &mut doc,
        root_sheet,
        "DATA[0..3]",
        (10.0, 50.0),
        (110.0, 50.0),
        LabelScope::Local,
    );
    let (p0_sym, p0_pin) = add_one_pin_symbol(&mut doc, root_sheet, "P0", (20.0, 70.0));
    add_label(
        &mut doc,
        root_sheet,
        "DATA0",
        LabelScope::Local,
        (20.0, 70.0),
    );
    let (p1_sym, p1_pin) = add_one_pin_symbol(&mut doc, root_sheet, "P1", (30.0, 70.0));
    add_label(
        &mut doc,
        root_sheet,
        "DATA1",
        LabelScope::Local,
        (30.0, 70.0),
    );

    // Child sheet: two pins wired to member hierarchical labels DATA0 / DATA1.
    let (c0_sym, c0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "C0", (10.0, 10.0));
    add_wire(&mut doc, child_sheet, (10.0, 10.0), (10.0, 20.0));
    add_label(
        &mut doc,
        child_sheet,
        "DATA0",
        LabelScope::Hierarchical,
        (10.0, 20.0),
    );
    let (c1_sym, c1_pin) = add_one_pin_symbol(&mut doc, child_sheet, "C1", (20.0, 10.0));
    add_wire(&mut doc, child_sheet, (20.0, 10.0), (20.0, 20.0));
    add_label(
        &mut doc,
        child_sheet,
        "DATA1",
        LabelScope::Hierarchical,
        (20.0, 20.0),
    );

    let on_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "OnBus",
        PointNm::from_mm(200.0, 0.0),
    );
    let on_pin_id = add_sheet_pin(
        &mut doc,
        on_inst,
        "DATA[0..1]",
        SheetPinDirection::Bidirectional,
        (40.0, 50.0),
    );
    let off_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "OffBus",
        PointNm::from_mm(300.0, 0.0),
    );
    let off_pin_id = add_sheet_pin(
        &mut doc,
        off_inst,
        "DATA[0..1]",
        SheetPinDirection::Bidirectional,
        (40.0, 150.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let p0 = key(root_inst, p0_sym, p0_pin);
    let p1 = key(root_inst, p1_sym, p1_pin);
    let on_c0 = key(on_inst, c0_sym, c0_pin);
    let on_c1 = key(on_inst, c1_sym, c1_pin);
    let off_c0 = key(off_inst, c0_sym, c0_pin);
    let off_c1 = key(off_inst, c1_sym, c1_pin);

    assert!(
        connected(&conn, &p0, &on_c0),
        "DATA0 must map through bus pin"
    );
    assert!(
        connected(&conn, &p1, &on_c1),
        "DATA1 must map through bus pin"
    );
    assert!(
        !connected(&conn, &on_c0, &on_c1),
        "bus members must stay separate"
    );
    // Root sheet local net names stay without path suffix (path length = 1).
    let p0_name = &net_with_pin(&conn, &p0).name;
    let p1_name = &net_with_pin(&conn, &p1).name;
    assert_eq!(p0_name, "DATA0");
    assert_eq!(p1_name, "DATA1");
    // Child instance local nets get path-qualified names.
    assert!(
        !connected(&conn, &p0, &off_c0),
        "off-bus pin must not over-connect"
    );
    assert!(
        !connected(&conn, &p1, &off_c1),
        "off-bus pin must not over-connect"
    );
    assert!(
        !connected(&conn, &off_c0, &off_c1),
        "off-bus pin must not over-connect"
    );
    // Off-bus pins inherit the child sheet's hierarchical label scope,
    // so they keep original names without path suffix.
    let off_c0_name = &net_with_pin(&conn, &off_c0).name;
    let off_c1_name = &net_with_pin(&conn, &off_c1).name;
    assert_eq!(off_c0_name, "DATA0");
    assert_eq!(off_c1_name, "DATA1");
    // Two nets share the local name "DATA0" across instances.
    let data0_nets: Vec<_> = conn
        .nets
        .iter()
        .filter(|n| n.name == *off_c0_name)
        .collect();
    let data1_nets: Vec<_> = conn
        .nets
        .iter()
        .filter(|n| n.name == *off_c1_name)
        .collect();
    assert_eq!(data0_nets.len(), 2, "two DATA0 nets across instances");
    assert_eq!(data1_nets.len(), 2, "two DATA1 nets across instances");
    assert!(data0_nets.iter().all(|n| !n.pins.is_empty()));
    assert!(data1_nets.iter().all(|n| !n.pins.is_empty()));

    // Bus sheet pins are not exposed as plain sheet pins.
    assert!(!conn.sheet_pin_to_net.contains_key(&(on_inst, on_pin_id)));
    assert!(!conn.sheet_pin_to_net.contains_key(&(off_inst, off_pin_id)));
    assert!(net_with_pin(&conn, &p0).sheet_pins.is_empty());
    assert_eq!(conn.buses.len(), 1);
    assert_eq!(conn.buses[0].name, "DATA[0..3]");
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_hierarchical_bus_sheet_pin_can_tap_parent_label_at_exact_position() {
    let mut doc = DesignDocument::new("HierBusLabelTap");
    let root_sheet = doc.schematic.root_sheet_id;
    let child_sheet = add_sheet(&mut doc, "BusLeafLabel", 1);
    let root_inst = doc.instantiate_root_sheet();

    // Parent bus-range label at the exact pin position (no BusEntry present).
    add_label(
        &mut doc,
        root_sheet,
        "CTRL[0..1]",
        LabelScope::Local,
        (50.0, 50.0),
    );
    let (p0_sym, p0_pin) = add_one_pin_symbol(&mut doc, root_sheet, "PC0", (20.0, 30.0));
    add_label(
        &mut doc,
        root_sheet,
        "CTRL0",
        LabelScope::Local,
        (20.0, 30.0),
    );
    let (p1_sym, p1_pin) = add_one_pin_symbol(&mut doc, root_sheet, "PC1", (30.0, 30.0));
    add_label(
        &mut doc,
        root_sheet,
        "CTRL1",
        LabelScope::Local,
        (30.0, 30.0),
    );

    let (c0_sym, c0_pin) = add_one_pin_symbol(&mut doc, child_sheet, "CC0", (10.0, 10.0));
    add_wire(&mut doc, child_sheet, (10.0, 10.0), (10.0, 20.0));
    add_label(
        &mut doc,
        child_sheet,
        "CTRL0",
        LabelScope::Hierarchical,
        (10.0, 20.0),
    );
    let (c1_sym, c1_pin) = add_one_pin_symbol(&mut doc, child_sheet, "CC1", (20.0, 10.0));
    add_wire(&mut doc, child_sheet, (20.0, 10.0), (20.0, 20.0));
    add_label(
        &mut doc,
        child_sheet,
        "CTRL1",
        LabelScope::Hierarchical,
        (20.0, 20.0),
    );

    let child_inst = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "LabelTap",
        PointNm::from_mm(100.0, 100.0),
    );
    add_sheet_pin(
        &mut doc,
        child_inst,
        "CTRL[0..1]",
        SheetPinDirection::Input,
        (50.0, 50.0),
    );

    let conn = solve_schematic_connectivity(&doc);
    let p0 = key(root_inst, p0_sym, p0_pin);
    let p1 = key(root_inst, p1_sym, p1_pin);
    let c0 = key(child_inst, c0_sym, c0_pin);
    let c1 = key(child_inst, c1_sym, c1_pin);

    assert!(connected(&conn, &p0, &c0));
    assert!(connected(&conn, &p1, &c1));
    assert!(!connected(&conn, &c0, &c1));
    assert_eq!(net_with_pin(&conn, &p0).name, "CTRL0");
    assert_eq!(net_with_pin(&conn, &p1).name, "CTRL1");
    assert!(conn.buses.is_empty());
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_wires_endpoints_t_junctions_crossings_pin_interior_and_chains() {
    let mut doc = DesignDocument::new("Wires");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    // 1. Endpoint-to-endpoint.
    let (s_ep, p_ep) = add_one_pin_symbol(&mut doc, root, "EP", (10.0, 10.0));
    add_wire(&mut doc, root, (10.0, 10.0), (20.0, 10.0));
    add_label(&mut doc, root, "E1", LabelScope::Local, (20.0, 10.0));
    let k_ep = key(root_inst, s_ep, p_ep);

    // 2. T-junction: endpoint of vertical wire on interior of horizontal wire.
    let (s_t, p_t) = add_one_pin_symbol(&mut doc, root, "TJ", (40.0, 10.0));
    add_wire(&mut doc, root, (30.0, 20.0), (60.0, 20.0));
    add_wire(&mut doc, root, (40.0, 10.0), (40.0, 20.0));
    add_label(&mut doc, root, "TJ", LabelScope::Local, (60.0, 20.0));
    let k_tj = key(root_inst, s_t, p_t);

    // 3. Crossing interior wires without a junction stay separate.
    add_wire(&mut doc, root, (80.0, 20.0), (120.0, 20.0));
    add_label(&mut doc, root, "H1", LabelScope::Local, (80.0, 20.0));
    let (s_h, p_h) = add_one_pin_symbol(&mut doc, root, "HP", (85.0, 20.0));
    add_wire(&mut doc, root, (100.0, 10.0), (100.0, 30.0));
    add_label(&mut doc, root, "V1", LabelScope::Local, (100.0, 10.0));
    let (s_v, p_v) = add_one_pin_symbol(&mut doc, root, "VP", (100.0, 15.0));
    let k_h = key(root_inst, s_h, p_h);
    let k_v = key(root_inst, s_v, p_v);

    // 4. Crossing with an explicit junction connects all touching wires.
    add_wire(&mut doc, root, (150.0, 20.0), (190.0, 20.0));
    add_label(&mut doc, root, "J1", LabelScope::Local, (150.0, 20.0));
    let (s_h2, p_h2) = add_one_pin_symbol(&mut doc, root, "HP2", (155.0, 20.0));
    add_wire(&mut doc, root, (170.0, 10.0), (170.0, 30.0));
    let (s_v2, p_v2) = add_one_pin_symbol(&mut doc, root, "VP2", (170.0, 15.0));
    add_junction(&mut doc, root, (170.0, 20.0));
    let k_h2 = key(root_inst, s_h2, p_h2);
    let k_v2 = key(root_inst, s_v2, p_v2);

    // 5. Multiple chained wires.
    let (s_ch, p_ch) = add_one_pin_symbol(&mut doc, root, "CH", (210.0, 10.0));
    add_wire(&mut doc, root, (210.0, 10.0), (220.0, 10.0));
    add_wire(&mut doc, root, (220.0, 10.0), (220.0, 20.0));
    add_wire(&mut doc, root, (220.0, 20.0), (230.0, 20.0));
    add_label(&mut doc, root, "CH", LabelScope::Local, (230.0, 20.0));
    let k_ch = key(root_inst, s_ch, p_ch);

    let conn = solve_schematic_connectivity(&doc);

    assert_eq!(conn.net_for_pin(&k_ep), Some("E1"));
    assert_eq!(conn.net_for_pin(&k_tj), Some("TJ"));
    assert_eq!(conn.net_for_pin(&k_h), Some("H1"));
    assert_eq!(conn.net_for_pin(&k_v), Some("V1"));
    assert!(
        !connected(&conn, &k_h, &k_v),
        "interior crossing without junction must not connect"
    );

    assert_eq!(conn.net_for_pin(&k_h2), Some("J1"));
    assert_eq!(conn.net_for_pin(&k_v2), Some("J1"));
    assert!(
        connected(&conn, &k_h2, &k_v2),
        "junction must connect crossing wires"
    );

    assert_eq!(conn.net_for_pin(&k_ch), Some("CH"));
    assert!(conn.conflicts.is_empty());
}

fn symbol_instance_for_rotation(
    pos: PointNm,
    rotation_mdeg: i32,
    mirrored_x: bool,
    mirrored_y: bool,
) -> SymbolInstance {
    SymbolInstance {
        id: SymbolId(1),
        ref_des: "U".into(),
        value: "X".into(),
        lib_id: "Test:Part".into(),
        footprint_name: None,
        footprint_id: None,
        pos,
        rotation_mdeg: AngleMillideg(rotation_mdeg),
        mirrored_x,
        mirrored_y,
        ref_offset: PointNm::ZERO,
        val_offset: PointNm::ZERO,
        pins: Vec::new(),
        properties: BTreeMap::new(),
    }
}

#[test]
fn test_symbol_pin_world_pos_exact_rotations_mirrors_and_rounding() {
    let pos = PointNm::from_mm(100.0, 200.0);
    let offset = PointNm::from_mm(10.0, 20.0);

    let cases = [
        (0, false, false, PointNm::from_mm(110.0, 220.0)),
        (90_000, false, false, PointNm::from_mm(80.0, 210.0)),
        (180_000, false, false, PointNm::from_mm(90.0, 180.0)),
        (270_000, false, false, PointNm::from_mm(120.0, 190.0)),
        (0, true, false, PointNm::from_mm(90.0, 220.0)),
        (0, false, true, PointNm::from_mm(110.0, 180.0)),
        (0, true, true, PointNm::from_mm(90.0, 180.0)),
        (90_000, true, false, PointNm::from_mm(80.0, 190.0)),
        (90_000, false, true, PointNm::from_mm(120.0, 210.0)),
        (90_000, true, true, PointNm::from_mm(120.0, 190.0)),
        (180_000, true, false, PointNm::from_mm(110.0, 180.0)),
        (270_000, false, true, PointNm::from_mm(80.0, 190.0)),
    ];
    for (rot, mx, my, expected) in cases {
        let sym = symbol_instance_for_rotation(pos, rot, mx, my);
        assert_eq!(
            symbol_pin_world_pos(&sym, offset),
            expected,
            "rot={rot} mx={mx} my={my}"
        );
    }

    // 45 degrees uses deterministic rounded trigonometry.
    let sym45 = symbol_instance_for_rotation(PointNm::ZERO, 45_000, false, false);
    let p45 = symbol_pin_world_pos(
        &sym45,
        PointNm::new(eda_model::Nm(10_000_000), eda_model::Nm(0)),
    );
    assert_eq!(
        p45,
        PointNm::new(eda_model::Nm(7_071_068), eda_model::Nm(7_071_068))
    );
    assert_eq!(
        symbol_pin_world_pos(
            &sym45,
            PointNm::new(eda_model::Nm(10_000_000), eda_model::Nm(0))
        ),
        p45
    );
}

#[test]
fn test_rotated_and_mirrored_symbol_pins_connect_at_computed_world_position() {
    let mut doc = DesignDocument::new("RotatedSymbols");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    // Offset (10,0) mm; place symbols so each world pin position is easy to wire.
    let pin_offset = PointNm::from_mm(10.0, 0.0);
    let mut keys = Vec::new();

    let (s90, p90) = add_symbol(
        &mut doc,
        root,
        "R90",
        PointNm::from_mm(20.0, 20.0),
        90_000,
        false,
        false,
        &[("1", pin_offset, PinElectricalType::Passive)],
    );
    add_wire(&mut doc, root, (20.0, 30.0), (30.0, 30.0));
    add_label(&mut doc, root, "NET_R90", LabelScope::Local, (30.0, 30.0));
    keys.push((key(root_inst, s90, p90[0]), "NET_R90"));

    let (s180, p180) = add_symbol(
        &mut doc,
        root,
        "R180",
        PointNm::from_mm(60.0, 20.0),
        180_000,
        false,
        false,
        &[("1", pin_offset, PinElectricalType::Passive)],
    );
    add_wire(&mut doc, root, (50.0, 20.0), (50.0, 30.0));
    add_label(&mut doc, root, "NET_R180", LabelScope::Local, (50.0, 30.0));
    keys.push((key(root_inst, s180, p180[0]), "NET_R180"));

    let (s270, p270) = add_symbol(
        &mut doc,
        root,
        "R270",
        PointNm::from_mm(80.0, 20.0),
        270_000,
        false,
        false,
        &[("1", pin_offset, PinElectricalType::Passive)],
    );
    add_wire(&mut doc, root, (80.0, 10.0), (90.0, 10.0));
    add_label(&mut doc, root, "NET_R270", LabelScope::Local, (90.0, 10.0));
    keys.push((key(root_inst, s270, p270[0]), "NET_R270"));

    let (s_mx, p_mx) = add_symbol(
        &mut doc,
        root,
        "RMX",
        PointNm::from_mm(110.0, 20.0),
        0,
        true,
        false,
        &[("1", pin_offset, PinElectricalType::Passive)],
    );
    add_wire(&mut doc, root, (100.0, 20.0), (100.0, 30.0));
    add_label(&mut doc, root, "NET_RMX", LabelScope::Local, (100.0, 30.0));
    keys.push((key(root_inst, s_mx, p_mx[0]), "NET_RMX"));

    let (s_my90, p_my90) = add_symbol(
        &mut doc,
        root,
        "RMY90",
        PointNm::from_mm(140.0, 20.0),
        90_000,
        false,
        true,
        &[("1", pin_offset, PinElectricalType::Passive)],
    );
    add_wire(&mut doc, root, (140.0, 30.0), (150.0, 30.0));
    add_label(
        &mut doc,
        root,
        "NET_RMY90",
        LabelScope::Local,
        (150.0, 30.0),
    );
    keys.push((key(root_inst, s_my90, p_my90[0]), "NET_RMY90"));

    let conn = solve_schematic_connectivity(&doc);
    for (k, expected) in keys {
        assert_eq!(conn.net_for_pin(&k), Some(expected));
    }
    assert!(conn.conflicts.is_empty());
}

#[test]
fn test_solving_is_deterministic_and_anonymous_nets_number_stably() {
    let mut doc = DesignDocument::new("Determinism");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    // Two anonymous pin-to-pin nets.
    let (r1, r1_pins) = add_symbol(
        &mut doc,
        root,
        "R1",
        PointNm::from_mm(10.0, 10.0),
        0,
        false,
        false,
        &[
            ("1", PointNm::from_mm(-5.0, 0.0), PinElectricalType::Passive),
            ("2", PointNm::from_mm(5.0, 0.0), PinElectricalType::Passive),
        ],
    );
    add_wire(&mut doc, root, (5.0, 10.0), (15.0, 10.0));

    let (r2, r2_pins) = add_symbol(
        &mut doc,
        root,
        "R2",
        PointNm::from_mm(40.0, 10.0),
        0,
        false,
        false,
        &[
            ("1", PointNm::from_mm(-5.0, 0.0), PinElectricalType::Passive),
            ("2", PointNm::from_mm(5.0, 0.0), PinElectricalType::Passive),
        ],
    );
    add_wire(&mut doc, root, (35.0, 10.0), (45.0, 10.0));

    // One explicit named net.
    let (r3, p3) = add_one_pin_symbol(&mut doc, root, "R3", (70.0, 10.0));
    add_label(&mut doc, root, "SIG", LabelScope::Local, (70.0, 10.0));

    let conn1 = solve_schematic_connectivity(&doc);
    let conn2 = solve_schematic_connectivity(&doc);
    assert_eq!(conn1, conn2, "solving twice must produce identical results");

    let r1_k = key(root_inst, r1, r1_pins[0]);
    let r2_k = key(root_inst, r2, r2_pins[0]);
    assert_eq!(conn1.net_for_pin(&r1_k), Some("N$1"));
    assert_eq!(conn1.net_for_pin(&r2_k), Some("N$2"));
    assert_eq!(conn1.net_for_pin(&key(root_inst, r3, p3)), Some("SIG"));

    // Anonymous components sort before explicit ones, numbered in deterministic order.
    assert_eq!(conn1.nets[0].name, "N$1");
    assert_eq!(conn1.nets[1].name, "N$2");
    assert_eq!(conn1.nets[2].name, "SIG");
    assert_eq!(conn1.nets[0].pins.len(), 2);
    assert_eq!(conn1.nets[1].pins.len(), 2);
}

#[test]
fn test_unmapped_hierarchical_and_dangling_labels_behave_reasonably() {
    let mut doc = DesignDocument::new("UnmappedAndDangling");
    let root = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();

    // Unmapped hierarchical label alone on a pin still names the net.
    let (u1, p1) = add_one_pin_symbol(&mut doc, root, "U1", (10.0, 10.0));
    add_label(
        &mut doc,
        root,
        "H_UNMAPPED",
        LabelScope::Hierarchical,
        (10.0, 10.0),
    );

    // Unmapped hierarchical label conflicting with a local label on the same wire.
    let (u2, p2) = add_one_pin_symbol(&mut doc, root, "U2", (40.0, 10.0));
    add_wire(&mut doc, root, (40.0, 10.0), (60.0, 10.0));
    add_label(&mut doc, root, "HI", LabelScope::Hierarchical, (40.0, 10.0));
    add_label(&mut doc, root, "LI", LabelScope::Local, (60.0, 10.0));

    // Dangling local label on no wire/pin is still represented as an empty net.
    add_label(&mut doc, root, "DANGLE", LabelScope::Local, (90.0, 10.0));

    let conn = solve_schematic_connectivity(&doc);
    let k1 = key(root_inst, u1, p1);
    assert_eq!(conn.net_for_pin(&k1), Some("H_UNMAPPED"));
    assert_eq!(net_with_pin(&conn, &k1).pins.len(), 1);

    let k2 = key(root_inst, u2, p2);
    assert_eq!(conn.net_for_pin(&k2), Some("LI"));
    let conflict = conn
        .conflicts
        .iter()
        .find(|c| c.names == vec!["HI".to_string(), "LI".to_string()])
        .expect("unmapped hierarchical label must conflict with local label");
    assert_eq!(conflict.location, PointNm::from_mm(60.0, 10.0));
    assert_eq!(conflict.instance_path, vec![root_inst]);
    assert_eq!(conflict.sheet_id, root);
    assert_eq!(conflict.sheet_instance_id, root_inst);

    let dangling = conn
        .nets
        .iter()
        .find(|n| n.name == "DANGLE")
        .expect("dangling explicit label net");
    assert!(dangling.pins.is_empty());
    assert!(dangling.sheet_pins.is_empty());
    assert_eq!(conn.conflicts.len(), 1);
}

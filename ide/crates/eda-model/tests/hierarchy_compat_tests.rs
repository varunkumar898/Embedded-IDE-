//! Independent compatibility and model tests for additive Stage 2 hierarchy data.

use eda_model::{
    AngleMillideg, BusEntry, BusId, DesignDocument, FootprintId, IdAllocator, JunctionId,
    KeepoutId, LabelId, LabelScope, Layer, NetClassId, NetId, Nm, NoConnectId, PadId, PinId,
    PointNm, PowerPortId, RectNm, RuleId, Sheet, SheetId, SheetInstanceId, SheetPin,
    SheetPinDirection, SheetPinId, Stackup, StackupLayer, StackupLayerKind, StorageError, SymbolId,
    TrackId, ViaId, WireId, ZoneId, CURRENT_SCHEMA_VERSION,
};
use std::collections::{BTreeSet, HashSet};

fn pt(x: i64, y: i64) -> PointNm {
    PointNm::new(Nm(x), Nm(y))
}

fn stack_layer(name: &str, kind: StackupLayerKind) -> StackupLayer {
    StackupLayer {
        name: name.into(),
        kind,
        thickness_nm: Nm::from_um(35),
        material: "Copper".into(),
        epsilon_r_milli: None,
    }
}

#[test]
fn legacy_schema_v1_json_loads_with_defaults_and_reserializes_deterministically() {
    let mut doc = DesignDocument::new("LegacyV1");
    doc.metadata.revision = "Rev1".into();
    doc.metadata.author = "Test".into();
    let gnd = doc.ensure_net("GND");
    assert_eq!(doc.net_name(Some(gnd)), "GND");

    let root = doc.schematic.root_sheet_id;
    let bus_id = doc.alloc_bus_id();
    doc.schematic.sheets.get_mut(&root).unwrap().buses.insert(
        bus_id,
        BusEntry {
            id: bus_id,
            name: "DATA[0..7]".into(),
            start: pt(0, 0),
            end: pt(5_000_000, 0),
            scope: LabelScope::Global,
        },
    );

    let json = doc.to_json_pretty().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();

    // Turn the current document JSON into legacy schema-v1 JSON by removing all
    // additive Stage 2 fields.
    let schematic = value["schematic"].as_object_mut().unwrap();
    assert!(schematic.remove("root_instance_id").is_some());
    assert!(schematic.remove("sheet_instances").is_some());
    let buses = value["schematic"]["sheets"][root.0.to_string()]["buses"]
        .as_object_mut()
        .unwrap();
    assert!(buses
        .get_mut(&bus_id.0.to_string())
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("scope")
        .is_some());

    let legacy_json = value.to_string();
    let loaded = DesignDocument::from_json_str(&legacy_json).unwrap();

    // Defaults for missing additive fields.
    assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
    assert_eq!(loaded.schematic.root_instance_id, None);
    assert!(loaded.schematic.sheet_instances.is_empty());
    assert_eq!(
        loaded.schematic.sheets[&root].buses[&bus_id].scope,
        LabelScope::Local
    );
    assert_eq!(loaded.net_name(Some(gnd)), "GND");

    // Deterministic reserialization: re-save and reload repeatedly.
    let out1 = loaded.to_json_pretty().unwrap();
    let loaded2 = DesignDocument::from_json_str(&out1).unwrap();
    assert_eq!(loaded, loaded2);
    let out2 = loaded2.to_json_pretty().unwrap();
    assert_eq!(out1, out2);

    // The reserialized form contains the additive defaults explicitly.
    let saved: serde_json::Value = serde_json::from_str(&out1).unwrap();
    assert!(saved["schematic"]["root_instance_id"].is_null());
    assert_eq!(saved["schematic"]["sheet_instances"], serde_json::json!({}));
    assert_eq!(
        saved["schematic"]["sheets"][root.0.to_string()]["buses"][bus_id.0.to_string()]["scope"],
        "Local"
    );
}

#[test]
fn sheet_pin_direction_rotation_and_instance_optional_fields_default() {
    let mut doc = DesignDocument::new("OptionalFields");
    let root_inst = doc.instantiate_root_sheet();
    let child_sheet = doc.alloc_sheet_id();
    doc.schematic
        .sheets
        .insert(child_sheet, Sheet::new(child_sheet, "Child", 1));
    let child_inst =
        doc.instantiate_child_sheet(root_inst, child_sheet, "ChildA", pt(1_000_000, 2_000_000));
    let pin_id = doc.alloc_sheet_pin_id();
    let pin = SheetPin {
        id: pin_id,
        name: "IN".into(),
        direction: SheetPinDirection::Input,
        pos: pt(3_000_000, 4_000_000),
        rotation_mdeg: AngleMillideg(90_000),
    };
    doc.schematic
        .sheet_instances
        .get_mut(&child_inst)
        .unwrap()
        .pins
        .insert(pin_id, pin);

    let json = doc.to_json_pretty().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    let instances = value["schematic"]["sheet_instances"]
        .as_object_mut()
        .unwrap();

    // SheetInstance.pos and SheetInstance.pins were added with serde(default).
    let root_obj = instances
        .get_mut(&root_inst.0.to_string())
        .unwrap()
        .as_object_mut()
        .unwrap();
    root_obj.remove("pos");
    root_obj.remove("pins");
    // SheetPin.direction and SheetPin.rotation_mdeg were added with serde(default).
    let pin_obj = instances.get_mut(&child_inst.0.to_string()).unwrap()["pins"]
        [pin_id.0.to_string()]
    .as_object_mut()
    .unwrap();
    pin_obj.remove("direction");
    pin_obj.remove("rotation_mdeg");

    let loaded = DesignDocument::from_json_str(&value.to_string()).unwrap();
    let loaded_root = &loaded.schematic.sheet_instances[&root_inst];
    assert_eq!(loaded_root.pos, PointNm::ZERO);
    assert!(loaded_root.pins.is_empty());
    let loaded_pin = &loaded.schematic.sheet_instances[&child_inst].pins[&pin_id];
    assert_eq!(loaded_pin.name, "IN");
    assert_eq!(loaded_pin.direction, SheetPinDirection::Passive);
    assert_eq!(loaded_pin.rotation_mdeg, AngleMillideg::ZERO);
    assert_eq!(loaded_pin.pos, pt(3_000_000, 4_000_000));
    // Required instance fields still survived.
    assert_eq!(
        loaded.schematic.sheet_instances[&child_inst].pos,
        pt(1_000_000, 2_000_000)
    );

    let out1 = loaded.to_json_pretty().unwrap();
    let loaded2 = DesignDocument::from_json_str(&out1).unwrap();
    assert_eq!(loaded, loaded2);
    assert_eq!(out1, loaded2.to_json_pretty().unwrap());
}

#[test]
fn explicit_hierarchy_roundtrip_with_nested_and_repeated_instances() {
    let mut doc = DesignDocument::new("HierarchyRoundtrip");
    let root_inst = doc.instantiate_root_sheet();

    let child_sheet = doc.alloc_sheet_id();
    doc.schematic
        .sheets
        .insert(child_sheet, Sheet::new(child_sheet, "Child", 1));
    let grand_sheet = doc.alloc_sheet_id();
    doc.schematic
        .sheets
        .insert(grand_sheet, Sheet::new(grand_sheet, "Grand", 2));

    let child_a = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChannelA",
        pt(50_000_000, 40_000_000),
    );
    let child_b = doc.instantiate_child_sheet(
        root_inst,
        child_sheet,
        "ChannelB",
        pt(50_000_000, 80_000_000),
    );
    let grand_a =
        doc.instantiate_child_sheet(child_a, grand_sheet, "GrandA", pt(10_000_000, 20_000_000));
    let grand_b =
        doc.instantiate_child_sheet(child_b, grand_sheet, "GrandB", pt(-10_000_000, 30_000_000));

    let directions = [
        SheetPinDirection::Input,
        SheetPinDirection::Output,
        SheetPinDirection::Bidirectional,
        SheetPinDirection::TriState,
        SheetPinDirection::Passive,
    ];
    let mut pin_ids = Vec::new();
    for (i, dir) in directions.iter().enumerate() {
        let pin_id = doc.alloc_sheet_pin_id();
        let pin = SheetPin {
            id: pin_id,
            name: format!("P{}", i + 1),
            direction: *dir,
            pos: pt(100_000 + i as i64 * 10_000, 200_000 - i as i64 * 5_000),
            rotation_mdeg: AngleMillideg::from_deg((i as f64) * 90.0),
        };
        let instance_id = if i % 2 == 0 { child_a } else { child_b };
        doc.schematic
            .sheet_instances
            .get_mut(&instance_id)
            .unwrap()
            .pins
            .insert(pin_id, pin);
        pin_ids.push((pin_id, instance_id, *dir, i));
    }
    let grand_pin_id = doc.alloc_sheet_pin_id();
    doc.schematic
        .sheet_instances
        .get_mut(&grand_a)
        .unwrap()
        .pins
        .insert(
            grand_pin_id,
            SheetPin {
                id: grand_pin_id,
                name: "G_IN".into(),
                direction: SheetPinDirection::Input,
                pos: pt(1_000, 2_000),
                rotation_mdeg: AngleMillideg(180_000),
            },
        );

    let bus_id = doc.alloc_bus_id();
    doc.schematic
        .sheets
        .get_mut(&child_sheet)
        .unwrap()
        .buses
        .insert(
            bus_id,
            BusEntry {
                id: bus_id,
                name: "BUS[0..3]".into(),
                start: pt(1, 2),
                end: pt(3, 4),
                scope: LabelScope::Hierarchical,
            },
        );

    // Preconditions for the explicit hierarchy model.
    assert_eq!(doc.schematic.root_instance_id, Some(root_inst));
    assert_eq!(doc.schematic.sheet_instances.len(), 5);
    assert_eq!(child_a, doc.schematic.sheet_instances[&child_a].id);
    assert_eq!(child_b, doc.schematic.sheet_instances[&child_b].id);
    assert_eq!(
        doc.schematic.sheet_instances[&root_inst].parent_instance_id,
        None
    );
    assert_eq!(
        doc.schematic.sheet_instances[&child_a].parent_instance_id,
        Some(root_inst)
    );
    assert_eq!(
        doc.schematic.sheet_instances[&child_b].parent_instance_id,
        Some(root_inst)
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_a].parent_instance_id,
        Some(child_a)
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_b].parent_instance_id,
        Some(child_b)
    );
    // Repeated instances share a sheet definition but stay distinct occurrences.
    assert_eq!(
        doc.schematic.sheet_instances[&child_a].sheet_id,
        child_sheet
    );
    assert_eq!(
        doc.schematic.sheet_instances[&child_b].sheet_id,
        child_sheet
    );
    assert_ne!(child_a, child_b);
    assert_ne!(
        doc.schematic.sheet_instances[&child_a].pos,
        doc.schematic.sheet_instances[&child_b].pos
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_a].sheet_id,
        grand_sheet
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_b].sheet_id,
        grand_sheet
    );
    assert_eq!(doc.schematic.sheet_instances[&child_a].pins.len(), 3);
    assert_eq!(doc.schematic.sheet_instances[&child_b].pins.len(), 2);
    assert_eq!(doc.schematic.sheet_instances[&grand_a].pins.len(), 1);

    let json = doc.to_json_pretty().unwrap();
    let loaded = DesignDocument::from_json_str(&json).unwrap();
    assert_eq!(loaded, doc);
    assert_eq!(loaded.to_json_pretty().unwrap(), json);

    // Re-check semantic fields after deserialization.
    assert_eq!(loaded.schematic.root_instance_id, Some(root_inst));
    assert_eq!(loaded.schematic.sheet_instances.len(), 5);
    assert_eq!(
        loaded.schematic.sheet_instances[&grand_a].parent_instance_id,
        Some(child_a)
    );
    assert_eq!(loaded.schematic.sheet_instances[&child_b].name, "ChannelB");
    for (pin_id, instance_id, direction, idx) in &pin_ids {
        let pin = &loaded.schematic.sheet_instances[instance_id].pins[pin_id];
        assert_eq!(pin.id, *pin_id);
        assert_eq!(pin.name, format!("P{}", *idx + 1));
        assert_eq!(pin.direction, *direction);
        assert_eq!(
            pin.pos,
            pt(
                100_000 + *idx as i64 * 10_000,
                200_000 - *idx as i64 * 5_000
            )
        );
        assert_eq!(
            pin.rotation_mdeg,
            AngleMillideg::from_deg((*idx as f64) * 90.0)
        );
    }
    let g_pin = &loaded.schematic.sheet_instances[&grand_a].pins[&grand_pin_id];
    assert_eq!(g_pin.direction, SheetPinDirection::Input);
    assert_eq!(g_pin.rotation_mdeg, AngleMillideg(180_000));
    assert_eq!(
        loaded.schematic.sheets[&child_sheet].buses[&bus_id].scope,
        LabelScope::Hierarchical
    );

    // Allocator state persists: allocations after reload must not collide with
    // any ID already present in the loaded document.
    let mut existing: HashSet<u64> = HashSet::new();
    for (instance_id, inst) in &loaded.schematic.sheet_instances {
        assert!(existing.insert(instance_id.raw()));
        for pin_id in inst.pins.keys() {
            assert!(existing.insert(pin_id.raw()));
        }
    }
    for sheet_id in loaded.schematic.sheets.keys() {
        assert!(existing.insert(sheet_id.raw()));
    }
    existing.insert(bus_id.raw());
    let max_existing = existing.iter().copied().max().unwrap();

    let mut reloaded = loaded;
    let new_instance = reloaded.alloc_sheet_instance_id();
    let new_pin = reloaded.alloc_sheet_pin_id();
    let new_bus = reloaded.alloc_bus_id();
    let new_junction = reloaded.alloc_junction_id();
    for raw in [
        new_instance.raw(),
        new_pin.raw(),
        new_bus.raw(),
        new_junction.raw(),
    ] {
        assert!(raw > max_existing, "reallocated id {raw} <= {max_existing}");
        assert!(existing.insert(raw));
    }
}

#[test]
fn all_alloc_methods_produce_unique_monotonic_ids() {
    let mut doc = DesignDocument::new("Allocator");
    let mut seen: HashSet<u64> = HashSet::new();
    let mut initial = vec![doc.schematic.root_sheet_id.raw()];
    for id in doc.net_classes.keys() {
        initial.push(id.raw());
    }
    for raw in initial {
        assert!(seen.insert(raw));
    }

    let mut allocated: Vec<(String, u64)> = Vec::new();
    macro_rules! alloc {
        ($label:literal, $call:expr) => {{
            let raw = $call.raw();
            allocated.push(($label.to_string(), raw));
        }};
    }

    alloc!("symbol", doc.alloc_symbol_id());
    alloc!("pin", doc.alloc_pin_id());
    alloc!("wire", doc.alloc_wire_id());
    alloc!("label", doc.alloc_label_id());
    alloc!("power_port", doc.alloc_power_port_id());
    alloc!("footprint", doc.alloc_footprint_id());
    alloc!("pad", doc.alloc_pad_id());
    alloc!("track", doc.alloc_track_id());
    alloc!("via", doc.alloc_via_id());
    alloc!("zone", doc.alloc_zone_id());
    alloc!("sheet", doc.alloc_sheet_id());
    alloc!("sheet_instance", doc.alloc_sheet_instance_id());
    alloc!("sheet_pin", doc.alloc_sheet_pin_id());
    alloc!("junction", doc.alloc_junction_id());
    alloc!("no_connect", doc.alloc_no_connect_id());
    alloc!("bus", doc.alloc_bus_id());

    let mut last = 0u64;
    for (label, raw) in &allocated {
        assert!(*raw > last, "non-monotonic id for {label}: {raw} <= {last}");
        assert!(seen.insert(*raw), "duplicate id {raw} for {label}");
        last = *raw;
    }
    assert_eq!(allocated.len(), 16);
    // Every allocation from a fresh document is strictly above the IDs created
    // by DesignDocument::new (two net classes and the root sheet).
    assert!(allocated.iter().all(|(_, raw)| *raw >= 4));

    // ensure_net also uses the shared allocator and is idempotent by name.
    let sig = doc.ensure_net("SIG");
    assert!(seen.insert(sig.raw()));
    assert!(sig.raw() > last);
    let sig_again = doc.ensure_net("SIG");
    assert_eq!(sig, sig_again);
    let gnd = doc.ensure_net("GND");
    assert!(seen.insert(gnd.raw()));
    assert!(gnd.raw() > sig.raw());
}

#[test]
fn id_allocator_serde_and_all_typed_ids_are_stable() {
    // IdAllocator state persists across serialization.
    let mut alloc = IdAllocator::default();
    assert_eq!(alloc.next_raw(), 1);
    assert_eq!(alloc.next_raw(), 2);
    let json = serde_json::to_string(&alloc).unwrap();
    let mut restored: IdAllocator = serde_json::from_str(&json).unwrap();
    assert_eq!(restored.next_raw(), 3);
    restored.ensure_above(2);
    assert_eq!(restored.next_raw(), 4);
    restored.ensure_above(10);
    assert_eq!(restored.next_raw(), 11);

    macro_rules! check_id {
        ($ty:ident) => {{
            let a = $ty(7);
            let b = $ty(42);
            assert_eq!(a.raw(), 7);
            assert_eq!(b.raw(), 42);
            assert!(a < b);
            assert_eq!(a.cmp(&b), std::cmp::Ordering::Less);
            assert_eq!(serde_json::to_string(&a).unwrap(), "7");
            let back: $ty = serde_json::from_str("7").unwrap();
            assert_eq!(back, a);
            assert_eq!(serde_json::from_str::<$ty>("42").unwrap(), b);
            let mut set = HashSet::new();
            assert!(set.insert(a));
            assert!(!set.insert(back));
            assert!(set.insert(b));
            assert_eq!(set.len(), 2);
            let mut tree = BTreeSet::new();
            assert!(tree.insert(b));
            assert!(tree.insert(a));
            assert_eq!(tree.into_iter().collect::<Vec<_>>(), vec![a, b]);
        }};
    }

    check_id!(SheetId);
    check_id!(SheetInstanceId);
    check_id!(SheetPinId);
    check_id!(SymbolId);
    check_id!(PinId);
    check_id!(WireId);
    check_id!(JunctionId);
    check_id!(LabelId);
    check_id!(PowerPortId);
    check_id!(NoConnectId);
    check_id!(BusId);
    check_id!(NetId);
    check_id!(NetClassId);
    check_id!(FootprintId);
    check_id!(PadId);
    check_id!(TrackId);
    check_id!(ViaId);
    check_id!(ZoneId);
    check_id!(KeepoutId);
    check_id!(RuleId);
}

#[test]
fn point_and_rect_ord_hash_and_serde_are_stable() {
    let mut points = vec![pt(2, 0), pt(1, 999), pt(1, 2), pt(1, -5), pt(-3, 4)];
    points.sort();
    assert_eq!(
        points,
        vec![pt(-3, 4), pt(1, -5), pt(1, 2), pt(1, 999), pt(2, 0)]
    );
    // Sorting is deterministic and keeps duplicates adjacent.
    let mut with_dups = vec![pt(1, 2), pt(0, 0), pt(1, 2)];
    with_dups.sort();
    assert_eq!(with_dups, vec![pt(0, 0), pt(1, 2), pt(1, 2)]);

    let p = pt(123, -456);
    let p_json = serde_json::to_string(&p).unwrap();
    assert_eq!(p_json, r#"{"x":123,"y":-456}"#);
    assert_eq!(serde_json::from_str::<PointNm>(&p_json).unwrap(), p);
    let mut point_set = HashSet::new();
    assert!(point_set.insert(p));
    assert!(!point_set.insert(pt(123, -456)));
    assert!(point_set.insert(pt(123, -455)));

    let r_a = RectNm {
        min: pt(0, 0),
        max: pt(10, 10),
    };
    let r_b = RectNm {
        min: pt(0, 0),
        max: pt(10, 20),
    };
    let r_c = RectNm {
        min: pt(1, 0),
        max: pt(100, 0),
    };
    let mut rects = vec![r_c, r_b, r_a];
    rects.sort();
    assert_eq!(rects, vec![r_a, r_b, r_c]);
    let r_json = serde_json::to_string(&r_a).unwrap();
    assert_eq!(serde_json::from_str::<RectNm>(&r_json).unwrap(), r_a);
    let mut rect_set = HashSet::new();
    assert!(rect_set.insert(r_a));
    assert!(!rect_set.insert(r_a));
    assert!(rect_set.insert(r_b));

    let centered = RectNm::from_center_size(pt(100, 200), Nm(20), Nm(40));
    assert_eq!(centered.min, pt(90, 180));
    assert_eq!(centered.max, pt(110, 220));
}

#[test]
fn stackup_copper_layers_and_copper_rank() {
    // Default stackup is the 2-layer FR-4 stackup.
    let default_stackup = Stackup::default();
    assert_eq!(default_stackup, Stackup::two_layer_fr4());
    assert_eq!(
        default_stackup.copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert_eq!(
        default_stackup.copper_layers(),
        default_stackup.copper_layers(),
        "copper_layers must be deterministic"
    );

    // Explicit 2-layer stackup.
    let two = Stackup::two_layer_fr4();
    assert_eq!(
        two.copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );

    // Explicit 4-layer stackup.
    let four = Stackup::four_layer_fr4();
    assert_eq!(
        four.copper_layers(),
        vec![
            Layer::TopCopper,
            Layer::InnerCopper1,
            Layer::InnerCopper2,
            Layer::BottomCopper
        ]
    );

    // Explicit 6-layer stackup, given out of order with dielectrics and a
    // duplicate copper entry: sorted top-to-bottom and deduplicated.
    let six = Stackup {
        copper_layer_count: 6,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: vec![
            stack_layer("B.Cu", StackupLayerKind::Copper),
            stack_layer("In3.Cu", StackupLayerKind::Copper),
            stack_layer("Core", StackupLayerKind::Dielectric),
            stack_layer("F.Cu", StackupLayerKind::Copper),
            stack_layer("In1.Cu", StackupLayerKind::Copper),
            stack_layer("Prepreg", StackupLayerKind::Dielectric),
            stack_layer("In4.Cu", StackupLayerKind::Copper),
            stack_layer("In2.Cu", StackupLayerKind::Copper),
            stack_layer("F.Cu", StackupLayerKind::Copper),
        ],
    };
    let six_layers = vec![
        Layer::TopCopper,
        Layer::InnerCopper1,
        Layer::InnerCopper2,
        Layer::InnerCopper3,
        Layer::InnerCopper4,
        Layer::BottomCopper,
    ];
    assert_eq!(six.copper_layers(), six_layers);
    assert_eq!(six.copper_layers(), six.copper_layers());

    // Stackup layers win over copper_layer_count when present.
    let only_outer = Stackup {
        copper_layer_count: 4,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: vec![
            stack_layer("F.Cu", StackupLayerKind::Copper),
            stack_layer("B.Cu", StackupLayerKind::Copper),
        ],
    };
    assert_eq!(
        only_outer.copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );

    // Non-copper kinds and unknown names are ignored; known non-copper layers
    // (e.g. F.SilkS parsed to TopSilkscreen) are filtered out of copper layers.
    let noise = Stackup {
        copper_layer_count: 4,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: vec![
            stack_layer("F.Cu", StackupLayerKind::Dielectric),
            stack_layer("In9.Cu", StackupLayerKind::Copper),
            stack_layer("B.Cu", StackupLayerKind::Copper),
            stack_layer("Edge.Cuts", StackupLayerKind::Copper),
            stack_layer("F.SilkS", StackupLayerKind::Copper),
        ],
    };
    assert_eq!(noise.copper_layers(), vec![Layer::BottomCopper]);

    // Fallbacks when the explicit layer list has no usable copper layers.
    let fallback = |count: u8| Stackup {
        copper_layer_count: count,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: Vec::new(),
    };
    assert_eq!(
        fallback(0).copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert_eq!(fallback(1).copper_layers(), vec![Layer::TopCopper]);
    assert_eq!(
        fallback(2).copper_layers(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    let inner_two = vec![
        Layer::TopCopper,
        Layer::InnerCopper1,
        Layer::InnerCopper2,
        Layer::BottomCopper,
    ];
    assert_eq!(fallback(3).copper_layers(), inner_two);
    assert_eq!(fallback(4).copper_layers(), inner_two);
    assert_eq!(fallback(6).copper_layers(), Layer::COPPER_LAYERS.to_vec());
    assert_eq!(fallback(8).copper_layers(), Layer::COPPER_LAYERS.to_vec());

    // A stackup with only dielectrics also falls back by count.
    let dielectric_only = Stackup {
        copper_layer_count: 1,
        board_thickness_nm: Nm::from_mm(1.6),
        layers: vec![stack_layer("Core", StackupLayerKind::Dielectric)],
    };
    assert_eq!(dielectric_only.copper_layers(), vec![Layer::TopCopper]);

    // Layer::copper_rank matches COPPER_LAYERS ordering; non-copper layers None.
    for (rank, layer) in Layer::COPPER_LAYERS.iter().enumerate() {
        assert_eq!(layer.copper_rank(), Some(rank as u8));
        assert!(layer.is_copper());
    }
    assert_eq!(Layer::TopCopper.copper_rank(), Some(0));
    assert_eq!(Layer::InnerCopper1.copper_rank(), Some(1));
    assert_eq!(Layer::InnerCopper2.copper_rank(), Some(2));
    assert_eq!(Layer::InnerCopper3.copper_rank(), Some(3));
    assert_eq!(Layer::InnerCopper4.copper_rank(), Some(4));
    assert_eq!(Layer::BottomCopper.copper_rank(), Some(5));

    let non_copper = [
        Layer::TopSilkscreen,
        Layer::BottomSilkscreen,
        Layer::TopSoldermask,
        Layer::BottomSoldermask,
        Layer::TopPaste,
        Layer::BottomPaste,
        Layer::TopCourtyard,
        Layer::BottomCourtyard,
        Layer::TopFab,
        Layer::BottomFab,
        Layer::EdgeCuts,
        Layer::UserDrawings,
    ];
    for layer in non_copper {
        assert_eq!(layer.copper_rank(), None);
        assert!(!layer.is_copper());
    }

    // Order within every non-empty copper_layers() result is strictly by rank,
    // and repeated calls are deterministic (active-layer filtering relies on it).
    for stackup in [&default_stackup, &two, &four, &six, &only_outer, &noise] {
        let layers = stackup.copper_layers();
        let ranks: Vec<u8> = layers
            .iter()
            .map(|l| l.copper_rank().expect("copper layer has a rank"))
            .collect();
        assert!(ranks.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(layers, stackup.copper_layers());
    }
}

#[test]
fn schema_version_rejection_is_clear() {
    let doc = DesignDocument::new("SchemaCheck");
    let json = doc.to_json_pretty().unwrap();

    for bad_version in [0u32, CURRENT_SCHEMA_VERSION + 1, 999] {
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["schema_version"] = serde_json::Value::from(bad_version);
        let err = DesignDocument::from_json_str(&value.to_string()).unwrap_err();
        match &err {
            StorageError::UnsupportedSchemaVersion {
                found,
                max_supported,
            } => {
                assert_eq!(*found, bad_version);
                assert_eq!(*max_supported, CURRENT_SCHEMA_VERSION);
            }
            other => panic!("unexpected error for schema {bad_version}: {other:?}"),
        }
        let msg = err.to_string();
        assert!(
            msg.contains("Unsupported design schema version"),
            "error should explain unsupported schema version: {msg}"
        );
        assert!(msg.contains(&bad_version.to_string()));
        assert!(msg.contains(&CURRENT_SCHEMA_VERSION.to_string()));
    }

    // Current schema version loads normally.
    let loaded = DesignDocument::from_json_str(&json).unwrap();
    assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
}

#[test]
fn instantiate_root_is_idempotent_and_child_sheet_has_expected_defaults() {
    let mut doc = DesignDocument::new("Instantiate");
    assert_eq!(doc.schematic.root_instance_id, None);
    assert!(doc.schematic.sheet_instances.is_empty());

    let root_sheet_id = doc.schematic.root_sheet_id;
    let root_inst = doc.instantiate_root_sheet();
    assert_eq!(doc.schematic.root_instance_id, Some(root_inst));
    assert_eq!(doc.schematic.sheet_instances.len(), 1);
    {
        let inst = &doc.schematic.sheet_instances[&root_inst];
        assert_eq!(inst.id, root_inst);
        assert_eq!(inst.parent_instance_id, None);
        assert_eq!(inst.sheet_id, root_sheet_id);
        assert_eq!(inst.name, "Root");
        assert_eq!(inst.pos, PointNm::ZERO);
        assert_eq!(inst.width_nm, Nm::from_mm(40.0));
        assert_eq!(inst.height_nm, Nm::from_mm(30.0));
        assert!(inst.pins.is_empty());
    }

    // Repeated call is idempotent, does not add an instance, and does not
    // consume an allocator slot.
    let root_again = doc.instantiate_root_sheet();
    assert_eq!(root_again, root_inst);
    assert_eq!(doc.schematic.sheet_instances.len(), 1);
    assert_eq!(doc.schematic.root_instance_id, Some(root_inst));
    let next_instance_probe = doc.alloc_sheet_instance_id();
    assert_eq!(next_instance_probe.raw(), root_inst.raw() + 1);

    // Child sheet defaults.
    let child_sheet_id = doc.alloc_sheet_id();
    doc.schematic
        .sheets
        .insert(child_sheet_id, Sheet::new(child_sheet_id, "Child", 1));
    let child_pos = pt(12_345_678, -8_765_432);
    let child_inst = doc.instantiate_child_sheet(root_inst, child_sheet_id, "ChildA", child_pos);
    assert_ne!(child_inst, root_inst);
    assert_eq!(doc.schematic.root_instance_id, Some(root_inst));
    assert_eq!(doc.schematic.sheet_instances.len(), 2);
    {
        let inst = &doc.schematic.sheet_instances[&child_inst];
        assert_eq!(inst.id, child_inst);
        assert_eq!(inst.parent_instance_id, Some(root_inst));
        assert_eq!(inst.sheet_id, child_sheet_id);
        assert_eq!(inst.name, "ChildA");
        assert_eq!(inst.pos, child_pos);
        assert_eq!(inst.width_nm, Nm::from_mm(40.0));
        assert_eq!(inst.height_nm, Nm::from_mm(30.0));
        assert!(inst.pins.is_empty());
    }
    // Root instance was not modified by adding the child.
    assert_eq!(doc.schematic.sheet_instances[&root_inst].pins.len(), 0);
    assert_eq!(doc.schematic.sheet_instances[&root_inst].pos, PointNm::ZERO);

    // A child instance can itself be a parent for nesting.
    let grand_inst =
        doc.instantiate_child_sheet(child_inst, child_sheet_id, "GrandChild", pt(1, 2));
    assert_eq!(
        doc.schematic.sheet_instances[&grand_inst].parent_instance_id,
        Some(child_inst)
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_inst].sheet_id,
        child_sheet_id
    );
    assert_eq!(
        doc.schematic.sheet_instances[&grand_inst].name,
        "GrandChild"
    );
    assert_eq!(doc.schematic.sheet_instances[&grand_inst].pos, pt(1, 2));

    // The hierarchy survives a JSON roundtrip with ids intact.
    let json = doc.to_json_pretty().unwrap();
    let loaded = DesignDocument::from_json_str(&json).unwrap();
    assert_eq!(loaded, doc);
    assert_eq!(loaded.to_json_pretty().unwrap(), json);
}

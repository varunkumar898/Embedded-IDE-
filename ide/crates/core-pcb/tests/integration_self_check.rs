use core_pcb::unified_component::UnifiedComponentCatalog;
use core_pcb::{
    export_kicad_pcb, sync_schematic_to_board_checked, CuratedLibrary, KiCadCli, KiCadStatus,
    PadShape, PcbBoard, Rect2D, SharedLibrary,
};
use core_simulation::components::{ComponentKind, VoltageSourceWaveform};
use core_simulation::schematic::{PinAddress, SchematicDocument};

fn build_app_default_schematic() -> SchematicDocument {
    let mut sch = SchematicDocument::new("Voltage Divider Example");
    let v1 = sch.add_component(ComponentKind::VoltageSource, 80.0, 140.0);
    let r1 = sch.add_component(ComponentKind::Resistor, 240.0, 70.0);
    let ip1 = sch.add_component(ComponentKind::CurrentProbe, 240.0, 140.0);
    let r2 = sch.add_component(ComponentKind::Resistor, 240.0, 210.0);
    let gnd = sch.add_component(ComponentKind::Ground, 80.0, 260.0);

    sch.components[0].props.value_str = "12V".into();
    sch.components[0].props.source_waveform = Some(VoltageSourceWaveform::Dc {
        voltage: "12.0".into(),
    });
    sch.components[1].props.value_str = "4.7k".into();
    sch.components[2].props.value_str = "IP1".into();
    sch.components[3].props.value_str = "10k".into();

    sch.add_wire(
        PinAddress {
            component_id: v1,
            pin_id: 0,
        },
        PinAddress {
            component_id: r1,
            pin_id: 0,
        },
    );
    sch.add_wire(
        PinAddress {
            component_id: r1,
            pin_id: 1,
        },
        PinAddress {
            component_id: ip1,
            pin_id: 0,
        },
    );
    sch.add_wire(
        PinAddress {
            component_id: ip1,
            pin_id: 1,
        },
        PinAddress {
            component_id: r2,
            pin_id: 0,
        },
    );
    sch.add_wire(
        PinAddress {
            component_id: r2,
            pin_id: 1,
        },
        PinAddress {
            component_id: gnd,
            pin_id: 0,
        },
    );
    sch.add_wire(
        PinAddress {
            component_id: v1,
            pin_id: 1,
        },
        PinAddress {
            component_id: gnd,
            pin_id: 0,
        },
    );
    sch
}

#[test]
fn step8_integration_self_check_report() {
    let sch = build_app_default_schematic();
    let mut board = PcbBoard::new(100.0, 80.0);

    // 1. Schematic -> PCB Sync self-check
    let sync_report = sync_schematic_to_board_checked(&sch, &mut board, None);
    println!(
        "[SELF_CHECK_1_SYNC] passed={} sch_comp={} pcb_fp={} sch_nets={} pcb_nets={} errors={:?}",
        sync_report.passed,
        sync_report.schematic_component_count,
        sync_report.pcb_footprint_count,
        sync_report.schematic_net_count,
        sync_report.pcb_net_count,
        sync_report.errors
    );
    assert!(
        sync_report.passed,
        "Sync check failed: {:?}",
        sync_report.errors
    );

    // 2. Real kicad-cli pcb drc pass on the freshly synced board
    let temp_dir = std::env::temp_dir().join("embedded_studio_step8_drc");
    let _ = std::fs::create_dir_all(&temp_dir);
    let pcb_path = temp_dir.join("synced_board.kicad_pcb");
    let drc_json = temp_dir.join("synced_drc.json");
    let _ = std::fs::remove_file(&drc_json);
    std::fs::write(&pcb_path, export_kicad_pcb(&board)).expect("write synced_board.kicad_pcb");

    match KiCadCli::detect() {
        KiCadStatus::Available {
            version,
            binary_path,
        } => {
            let cli = KiCadCli::new(binary_path).expect("KiCadCli::new");
            let violations = cli.run_drc(&pcb_path, &drc_json).expect("run_drc");
            println!(
                "[SELF_CHECK_2_KICAD_DRC] kicad_version={} pcb={} total_violations={}",
                version,
                pcb_path.display(),
                violations.len()
            );
            for (i, v) in violations.iter().enumerate() {
                println!("  violation[{}]: {:?}", i, v);
            }
        }
        KiCadStatus::NotInstalled { .. } => {
            println!("[SELF_CHECK_2_KICAD_DRC] kicad-cli NOT FOUND on host");
        }
    }

    // 3. Footprint pad vs. other footprint courtyard/silkscreen overlap check
    let mut overlaps = Vec::new();
    for (i, fp_a) in board.footprints.iter().enumerate() {
        for (j, fp_b) in board.footprints.iter().enumerate() {
            if i == j {
                continue;
            }
            let bb_b = fp_b.bounding_box();
            for pad in &fp_a.pads {
                let pos = fp_a.pad_absolute_position(pad);
                let (hw, hh) = match pad.shape {
                    PadShape::Rect { width, height } | PadShape::Oval { width, height } => {
                        (width * 0.5, height * 0.5)
                    }
                    PadShape::Circle { diameter } => (diameter * 0.5, diameter * 0.5),
                };
                let pad_rect = Rect2D::new(pos.x - hw, pos.y - hh, pos.x + hw, pos.y + hh);
                let overlaps_box = pad_rect.min_x < bb_b.max_x
                    && pad_rect.max_x > bb_b.min_x
                    && pad_rect.min_y < bb_b.max_y
                    && pad_rect.max_y > bb_b.min_y;
                if overlaps_box {
                    overlaps.push(format!(
                        "{}.pad({}) overlaps {}.courtyard",
                        fp_a.ref_des, pad.number, fp_b.ref_des
                    ));
                }
            }
        }
    }
    println!(
        "[SELF_CHECK_3_OVERLAP] footprints={} overlaps_count={} details={:?}",
        board.footprints.len(),
        overlaps.len(),
        overlaps
    );
    assert!(
        overlaps.is_empty(),
        "Pad/courtyard overlaps: {:?}",
        overlaps
    );

    // 4. Unified Component model orphan check
    let catalog = UnifiedComponentCatalog::build();
    let mut orphans = Vec::new();
    for uc in &catalog {
        if uc.name.trim().is_empty() || uc.ref_prefix.trim().is_empty() {
            orphans.push(format!(
                "Orphaned footprint (missing symbol name/prefix): id={}",
                uc.id
            ));
        }
        if uc.default_footprint.trim().is_empty() && !uc.id.starts_with("GEN_") {
            orphans.push(format!(
                "Orphaned symbol (missing linked footprint): id={} name={}",
                uc.id, uc.name
            ));
        }
        let fp = UnifiedComponentCatalog::instantiate_footprint(uc, 1, "TEST1", 10.0, 10.0);
        if fp.pads.is_empty() {
            orphans.push(format!(
                "Footprint instantiation produced 0 pads: id={} fp={}",
                uc.id, uc.default_footprint
            ));
        }
    }
    for sym in SharedLibrary::kicad_symbols() {
        if sym.default_footprint.trim().is_empty() {
            orphans.push(format!(
                "KiCad symbol '{}' has empty default_footprint",
                sym.name
            ));
        }
    }
    for cur in CuratedLibrary::all_components() {
        if cur.footprint_name.trim().is_empty() {
            orphans.push(format!(
                "Curated part '{}' has empty footprint_name",
                cur.mpn
            ));
        }
    }
    println!(
        "[SELF_CHECK_4_ORPHANS] catalog_entries={} orphans_count={} details={:?}",
        catalog.len(),
        orphans.len(),
        orphans
    );
    assert!(
        orphans.is_empty(),
        "Orphaned component entries: {:?}",
        orphans
    );
}

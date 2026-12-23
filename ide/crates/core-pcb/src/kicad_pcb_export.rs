//! Export `PcbBoard` to valid KiCad `.kicad_pcb` S-expression files.
//!
//! Conforms to KiCad's published, open file format specifications:
//! <https://dev-docs.kicad.org/en/file-formats/>

use crate::board::PcbBoard;
use crate::footprint::{PadShape, PadType};
use crate::layer::PcbLayer;
use std::collections::HashMap;

/// Convert a `PcbLayer` to its KiCad S-expression canonical name
pub fn layer_to_kicad_name(layer: PcbLayer) -> &'static str {
    layer.short_name()
}

/// Generate a valid `.kicad_pcb` S-expression string from a `PcbBoard`
pub fn export_kicad_pcb(board: &PcbBoard) -> String {
    let mut out = String::with_capacity(16 * 1024);

    out.push_str("(kicad_pcb\n");
    out.push_str("\t(version 20240108)\n");
    out.push_str("\t(generator \"Embedded_Studio\")\n");
    out.push_str("\t(generator_version \"0.1.0\")\n");
    out.push_str("\t(general\n\t\t(thickness 1.6)\n\t\t(legacy_teardrops no)\n\t)\n");
    out.push_str("\t(paper \"A4\")\n");

    // 1. Layer Definitions
    out.push_str("\t(layers\n");
    out.push_str("\t\t(0 \"F.Cu\" signal)\n");
    if board.stackup.copper_layers >= 4 {
        out.push_str("\t\t(1 \"In1.Cu\" signal)\n");
        out.push_str("\t\t(2 \"In2.Cu\" signal)\n");
    }
    out.push_str("\t\t(31 \"B.Cu\" signal)\n");
    out.push_str("\t\t(36 \"B.SilkS\" user \"B.Silkscreen\")\n");
    out.push_str("\t\t(37 \"F.SilkS\" user \"F.Silkscreen\")\n");
    out.push_str("\t\t(38 \"B.Mask\" user)\n");
    out.push_str("\t\t(39 \"F.Mask\" user)\n");
    out.push_str("\t\t(40 \"Edge.Cuts\" user)\n");
    out.push_str("\t\t(44 \"F.CrtYd\" user \"F.Courtyard\")\n");
    out.push_str("\t\t(45 \"B.CrtYd\" user \"B.Courtyard\")\n");
    out.push_str("\t)\n");

    // 2. Setup & Plot parameters
    out.push_str("\t(setup\n");
    out.push_str("\t\t(pad_to_mask_clearance 0.05)\n");
    out.push_str("\t\t(pcbplotparams\n");
    out.push_str("\t\t\t(layerselection 0x00010fc_ffffffff)\n");
    out.push_str("\t\t\t(plot_on_all_layers_selection 0x0000000_00000000)\n");
    out.push_str("\t\t\t(disableapertmacros no)\n");
    out.push_str("\t\t\t(usegerberextensions yes)\n");
    out.push_str("\t\t\t(usegerberattributes yes)\n");
    out.push_str("\t\t\t(usegerberadvancedattributes yes)\n");
    out.push_str("\t\t\t(creategerberjobfile yes)\n");
    out.push_str("\t\t\t(dashed_line_dash_ratio 12.000000)\n");
    out.push_str("\t\t\t(dashed_line_gap_ratio 3.000000)\n");
    out.push_str("\t\t\t(svgprecision 4)\n");
    out.push_str("\t\t\t(plotframeref no)\n");
    out.push_str("\t\t\t(viasonmask no)\n");
    out.push_str("\t\t\t(mode 1)\n");
    out.push_str("\t\t\t(useauxorigin no)\n");
    out.push_str("\t\t\t(hpglpennumber 1)\n");
    out.push_str("\t\t\t(hpglpenspeed 20)\n");
    out.push_str("\t\t\t(hpglpendiameter 15.000000)\n");
    out.push_str("\t\t\t(pdf_front_fp_property_popups yes)\n");
    out.push_str("\t\t\t(pdf_back_fp_property_popups yes)\n");
    out.push_str("\t\t\t(dxfline_width 0.100000)\n");
    out.push_str("\t\t\t(dxfstrip_empty_layers yes)\n");
    out.push_str("\t\t\t(dxfpad_mode 0)\n");
    out.push_str("\t\t\t(dxfpad_fill 0)\n");
    out.push_str("\t\t)\n");
    out.push_str("\t)\n");

    // 3. Collect Unique Nets
    let mut net_map = HashMap::new();
    net_map.insert("".to_string(), 0);
    out.push_str("\t(net 0 \"\")\n");

    let mut next_net_id = 1;
    // From traces
    for t in &board.traces {
        if !t.net.is_empty() && !net_map.contains_key(&t.net) {
            net_map.insert(t.net.clone(), next_net_id);
            out.push_str(&format!("\t(net {} \"{}\")\n", next_net_id, t.net));
            next_net_id += 1;
        }
    }
    // From vias
    for v in &board.vias {
        if !v.net.is_empty() && !net_map.contains_key(&v.net) {
            net_map.insert(v.net.clone(), next_net_id);
            out.push_str(&format!("\t(net {} \"{}\")\n", next_net_id, v.net));
            next_net_id += 1;
        }
    }
    // From footprint pads
    for fp in &board.footprints {
        for pad in &fp.pads {
            if let Some(net) = &pad.net {
                if !net.is_empty() && !net_map.contains_key(net) {
                    net_map.insert(net.clone(), next_net_id);
                    out.push_str(&format!("\t(net {} \"{}\")\n", next_net_id, net));
                    next_net_id += 1;
                }
            }
        }
    }

    // 4. Board Outline on Edge.Cuts
    let bw = board.outline.width;
    let bh = board.outline.height;
    out.push_str(&format!(
        "\t(gr_rect (start 0 0) (end {:.4} {:.4}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\"))\n",
        bw, bh
    ));

    // 5. Footprints
    for fp in &board.footprints {
        let uuid = format!("{:08x}-0000-4000-8000-000000000000", fp.id);
        // The footprint side drives both the footprint layer and every
        // side-specific graphic layer. Pad offsets are already stored mirrored
        // by `flip_board_side`, and KiCad uses them unmirrored, so they are
        // written as-is.
        let fp_layer = if fp.is_bottom { "B.Cu" } else { "F.Cu" };
        let (silk_layer, fab_layer, crt_layer) = if fp.is_bottom {
            ("B.SilkS", "B.Fab", "B.CrtYd")
        } else {
            ("F.SilkS", "F.Fab", "F.CrtYd")
        };
        // Back-layer text must be mirrored, otherwise KiCad DRC flags every
        // reference/value as "non-mirrored text on back layer".
        let justify_clause = if fp.is_bottom {
            " (justify mirror)"
        } else {
            ""
        };
        out.push_str(&format!(
            "\t(footprint \"{}\"\n\t\t(layer \"{}\")\n\t\t(uuid \"{}\")\n\t\t(at {:.4} {:.4} {:.1})\n",
            fp.package_name, fp_layer, uuid, fp.pos_x, fp.pos_y, fp.rotation_deg
        ));
        out.push_str(&format!(
            "\t\t(property \"Reference\" \"{}\" (at 0 -1.5 0) (layer \"{}\") (effects (font (size 1 1) (thickness 0.15)){}))\n",
            fp.ref_des, silk_layer, justify_clause
        ));
        out.push_str(&format!(
            "\t\t(property \"Value\" \"{}\" (at 0 1.5 0) (layer \"{}\") (effects (font (size 1 1) (thickness 0.15)){}))\n",
            fp.value, fab_layer, justify_clause
        ));

        // Silkscreen lines
        for ((x1, y1), (x2, y2)) in &fp.silkscreen_lines {
            out.push_str(&format!(
                "\t\t(fp_line (start {:.4} {:.4}) (end {:.4} {:.4}) (stroke (width 0.12) (type solid)) (layer \"{}\"))\n",
                x1, y1, x2, y2, silk_layer
            ));
        }

        // Courtyard
        if fp.courtyard.len() >= 4 {
            let p0 = fp.courtyard[0];
            let p2 = fp.courtyard[2];
            out.push_str(&format!(
                "\t\t(fp_rect (start {:.4} {:.4}) (end {:.4} {:.4}) (stroke (width 0.05) (type default)) (layer \"{}\"))\n",
                p0.0, p0.1, p2.0, p2.1, crt_layer
            ));
        }

        // Pads
        for pad in &fp.pads {
            let net_name = pad.net.as_deref().unwrap_or("");
            let net_id = net_map.get(net_name).copied().unwrap_or(0);
            let net_clause = if net_id > 0 {
                format!(" (net {} \"{}\")", net_id, net_name)
            } else {
                String::new()
            };

            let (shape_str, w, h) = match pad.shape {
                PadShape::Circle { diameter } => ("circle", diameter, diameter),
                PadShape::Oval { width, height } => ("oval", width, height),
                PadShape::Rect { width, height } => ("roundrect", width, height),
            };
            let roundrect_clause = if matches!(pad.shape, PadShape::Rect { .. }) {
                " (roundrect_rratio 0.25)"
            } else {
                ""
            };
            // Through-hole pads span every copper layer and need the drill
            // diameter so the hole survives into fabrication data. SMD pads use
            // the paste/mask set of the side they sit on.
            let (type_str, drill_clause, layers_clause) = match pad.pad_type {
                PadType::ThroughHole { drill_diameter } => (
                    "thru_hole",
                    format!(" (drill {:.4})", drill_diameter),
                    "\"*.Cu\" \"*.Mask\"",
                ),
                PadType::Smd => (
                    "smd",
                    String::new(),
                    if pad.layer == PcbLayer::BottomCopper {
                        "\"B.Cu\" \"B.Paste\" \"B.Mask\""
                    } else {
                        "\"F.Cu\" \"F.Paste\" \"F.Mask\""
                    },
                ),
            };
            out.push_str(&format!(
                "\t\t(pad \"{}\" {} {} (at {:.4} {:.4}) (size {:.4} {:.4}){}{} (layers {}){})\n",
                pad.number,
                type_str,
                shape_str,
                pad.offset_x,
                pad.offset_y,
                w,
                h,
                drill_clause,
                roundrect_clause,
                layers_clause,
                net_clause
            ));
        }

        out.push_str("\t)\n");
    }

    // 6. Traces (segments)
    for trace in &board.traces {
        let net_id = net_map.get(&trace.net).copied().unwrap_or(0);
        let layer_str = layer_to_kicad_name(trace.layer);
        out.push_str(&format!(
            "\t(segment (start {:.4} {:.4}) (end {:.4} {:.4}) (width {:.4}) (layer \"{}\") (net {}))\n",
            trace.start.x, trace.start.y, trace.end.x, trace.end.y, trace.width, layer_str, net_id
        ));
    }

    // 7. Vias
    for via in &board.vias {
        let net_id = net_map.get(&via.net).copied().unwrap_or(0);
        let start_layer = layer_to_kicad_name(via.start_layer);
        let end_layer = layer_to_kicad_name(via.end_layer);
        out.push_str(&format!(
            "\t(via (at {:.4} {:.4}) (size {:.4}) (drill {:.4}) (layers \"{}\" \"{}\") (net {}))\n",
            via.pos.x,
            via.pos.y,
            via.pad_diameter,
            via.drill_diameter,
            start_layer,
            end_layer,
            net_id
        ));
    }

    out.push_str(")\n");
    out
}

/// Generate a valid companion `.kicad_pro` project configuration (JSON format)
pub fn export_kicad_project(project_name: &str) -> String {
    format!(
        r#"{{
  "board": {{
    "design_settings": {{
      "rules": {{
        "min_clearance": 0.2,
        "min_track_width": 0.2,
        "min_via_annular_ring": 0.125,
        "min_via_diameter": 0.6
      }}
    }}
  }},
  "meta": {{
    "filename": "{}.kicad_pro",
    "version": 1
  }}
}}"#,
        project_name
    )
}

/// Generate a valid KiCad `.kicad_sch` schematic S-expression file from a Simulation `SchematicDocument`
fn kicad_lib_id(kind: &core_simulation::components::ComponentKind) -> &'static str {
    match kind {
        core_simulation::components::ComponentKind::Resistor => "Device:R",
        core_simulation::components::ComponentKind::Capacitor => "Device:C",
        core_simulation::components::ComponentKind::Inductor => "Device:L",
        core_simulation::components::ComponentKind::Diode => "Device:D",
        core_simulation::components::ComponentKind::OpAmp => "Amplifier_Operational:LM358",
        core_simulation::components::ComponentKind::VoltageRegulator => {
            "Regulator_Linear:AMS1117-3.3"
        }
        core_simulation::components::ComponentKind::Microcontroller => {
            "MCU_ST_STM32F4:STM32F401RETx"
        }
        core_simulation::components::ComponentKind::Ground => "power:GND",
        core_simulation::components::ComponentKind::VoltageSource => "Simulation_SPICE:VDC",
        _ => "Device:R",
    }
}

pub fn export_kicad_sch(schematic: &core_simulation::schematic::SchematicDocument) -> String {
    let mut out = String::with_capacity(8 * 1024);
    out.push_str("(kicad_sch\n");
    out.push_str("\t(version 20231120)\n");
    out.push_str("\t(generator \"Embedded_Studio\")\n");
    out.push_str("\t(generator_version \"0.1.0\")\n");
    out.push_str("\t(uuid \"00000000-0000-4000-8000-000000000001\")\n");
    out.push_str("\t(paper \"A4\")\n");
    out.push_str("\t(lib_symbols\n");

    let mut emitted_libs = std::collections::BTreeSet::new();
    for comp in &schematic.components {
        let lib_id = kicad_lib_id(&comp.kind);
        if !emitted_libs.insert(lib_id) {
            continue;
        }
        let short_name = lib_id.split(':').nth(1).unwrap_or(lib_id);
        let pins = comp.pins();
        out.push_str(&format!(
            "\t\t(symbol \"{lib_id}\" (in_bom yes) (on_board yes)\n\t\t\t(property \"Reference\" \"{}\" (at 0 2.54 0) (effects (font (size 1.27 1.27))))\n\t\t\t(property \"Value\" \"{}\" (at 0 -2.54 0) (effects (font (size 1.27 1.27))))\n\t\t\t(symbol \"{short_name}_1_1\"\n",
            comp.kind.prefix(),
            comp.kind.prefix(),
        ));
        for (idx, pin) in pins.iter().enumerate() {
            let px = pin.offset_x as f64 * 0.254;
            let py = pin.offset_y as f64 * 0.254;
            let num = idx + 1;
            out.push_str(&format!(
                "\t\t\t\t(pin passive line (at {px:.2} {py:.2} 0) (length 2.54) (name \"{}\" (effects (font (size 1.27 1.27)))) (number \"{num}\" (effects (font (size 1.27 1.27)))))\n",
                pin.name
            ));
        }
        out.push_str("\t\t\t)\n\t\t)\n");
    }
    out.push_str("\t)\n");

    // Emit placed schematic symbols
    for comp in &schematic.components {
        let lib_id = kicad_lib_id(&comp.kind);
        let x_mm = comp.pos_x as f64 * 0.254;
        let y_mm = comp.pos_y as f64 * 0.254;
        let uuid = format!("{:08x}-0000-4000-8000-000000000100", comp.id);
        out.push_str(&format!(
            "\t(symbol (lib_id \"{}\") (at {:.2} {:.2} {}) (unit 1)\n\t\t(in_bom yes) (on_board yes) (dnp no)\n\t\t(uuid \"{}\")\n",
            lib_id, x_mm, y_mm, comp.rotation_deg, uuid
        ));
        out.push_str(&format!(
            "\t\t(property \"Reference\" \"{}\" (at {:.2} {:.2} 0) (effects (font (size 1.27 1.27))))\n",
            comp.ref_des, x_mm + 2.54, y_mm - 1.27
        ));
        out.push_str(&format!(
            "\t\t(property \"Value\" \"{}\" (at {:.2} {:.2} 0) (effects (font (size 1.27 1.27))))\n",
            comp.props.value_str, x_mm + 2.54, y_mm + 1.27
        ));
        for (idx, _) in comp.pins().iter().enumerate() {
            let num = idx + 1;
            out.push_str(&format!(
                "\t\t(pin \"{num}\" (uuid \"{:08x}-{:04x}-4000-8000-000000000101\"))\n",
                comp.id, num
            ));
        }
        out.push_str(&format!(
            "\t\t(instances (project \"\" (path \"/00000000-0000-4000-8000-000000000001\" (reference \"{}\") (unit 1))))\n",
            comp.ref_des
        ));
        out.push_str("\t)\n");
    }

    // Emit net labels (Local, Global, Hierarchical)
    for label in &schematic.net_labels {
        let x_mm = label.pos_x as f64 * 0.254;
        let y_mm = label.pos_y as f64 * 0.254;
        let (kw, shape_attr) = match label.scope {
            core_simulation::schematic::NetLabelScope::Local => ("label", ""),
            core_simulation::schematic::NetLabelScope::Global => {
                ("global_label", " (shape bidirectional)")
            }
            core_simulation::schematic::NetLabelScope::Hierarchical => {
                ("hierarchical_label", " (shape bidirectional)")
            }
        };
        out.push_str(&format!(
            "\t({} \"{}\"{} (at {:.2} {:.2} 0) (fields_autoplaced yes)\n\t\t(effects (font (size 1.27 1.27)) (justify left bottom))\n\t\t(uuid \"{:08x}-0000-4000-8000-000000000200\")\n\t)\n",
            kw, label.text, shape_attr, x_mm, y_mm, label.id
        ));
    }

    // Emit wires connecting component pins
    for wire in &schematic.wires {
        if let (Some(c1), Some(c2)) = (
            schematic
                .components
                .iter()
                .find(|c| c.id == wire.from.component_id),
            schematic
                .components
                .iter()
                .find(|c| c.id == wire.to.component_id),
        ) {
            let x1 = c1.pos_x as f64 * 0.254;
            let y1 = c1.pos_y as f64 * 0.254;
            let x2 = c2.pos_x as f64 * 0.254;
            let y2 = c2.pos_y as f64 * 0.254;
            out.push_str(&format!(
                "\t(wire (pts (xy {:.2} {:.2}) (xy {:.2} {:.2}))\n\t\t(stroke (width 0) (type default))\n\t\t(uuid \"{:08x}-0000-4000-8000-000000000300\")\n\t)\n",
                x1, y1, x2, y2, wire.id
            ));
        }
    }

    out.push_str("\t(sheet_instances\n\t\t(path \"/\" (page \"1\"))\n\t)\n");
    out.push_str(")\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point2D;

    #[test]
    pub fn test_export_kicad_pcb_structure() {
        let mut board = PcbBoard::new(100.0, 80.0);
        board.add_trace(
            "NetA",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.0),
            Point2D::new(30.0, 20.0),
            0.25,
        );
        board.add_trace(
            "NetC",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.3),
            Point2D::new(30.0, 20.3),
            0.25,
        );

        let kicad_text = export_kicad_pcb(&board);
        assert!(kicad_text.starts_with("(kicad_pcb\n"));
        assert!(kicad_text.contains("(generator \"Embedded_Studio\")"));
        assert!(kicad_text.contains("(net 1 \"NetA\")"));
        assert!(kicad_text.contains("(net 2 \"NetC\")"));
        assert!(kicad_text.contains("(segment (start 10.0000 20.0000) (end 30.0000 20.0000)"));
        assert!(kicad_text.contains("(segment (start 10.0000 20.3000) (end 30.0000 20.3000)"));
        assert!(kicad_text.contains("(gr_rect (start 0 0) (end 100.0000 80.0000)"));
    }

    #[test]
    pub fn test_export_kicad_pcb_bottom_footprint_uses_bottom_layers() {
        use crate::footprint::{PcbFootprint, PcbPad};

        let mut board = PcbBoard::new(100.0, 80.0);
        let mut fp = PcbFootprint::new(1, "J1", "TEST", "BOT_PAD", 50.0, 40.0);
        let mut pad = PcbPad::new_smd_rect("1", 4.0, 0.0, 2.0, 2.0, PcbLayer::TopCopper);
        pad.net = Some("BOT".into());
        fp.pads.push(pad);
        fp.flip_board_side();
        board.add_footprint(fp);

        let text = export_kicad_pcb(&board);
        // The footprint itself must say B.Cu, not F.Cu.
        assert!(text.contains("(footprint \"BOT_PAD\"\n\t\t(layer \"B.Cu\")"));
        assert!(text.contains("(layer \"B.SilkS\")"));
        assert!(text.contains("(justify mirror)"));
        // KiCad uses the pad offset directly (no extra mirroring), so the
        // already-mirrored offset from `flip_board_side` must be written as-is.
        assert!(text.contains("(at -4.0000 0.0000)"));
        assert!(text.contains("(pad \"1\" smd roundrect"));
        assert!(
            text.contains("(layers \"B.Cu\" \"B.Paste\" \"B.Mask\")"),
            "flipped SMD pad must use the bottom paste/mask set:\n{text}"
        );
        assert!(!text.contains("(layers \"F.Cu\" \"F.Paste\" \"F.Mask\")"));
    }

    #[test]
    pub fn test_export_kicad_pcb_through_hole_keeps_drill_and_all_copper_layers() {
        use crate::footprint::{PcbFootprint, PcbPad};

        let mut board = PcbBoard::new(100.0, 80.0);
        let mut fp = PcbFootprint::new(1, "J1", "TEST", "TH_PAD", 20.0, 20.0);
        let mut pad = PcbPad::new_th_circle("1", 0.0, 0.0, 2.0, 1.0);
        pad.net = Some("TH".into());
        fp.pads.push(pad);
        board.add_footprint(fp);

        let text = export_kicad_pcb(&board);
        assert!(
            text.contains("(pad \"1\" thru_hole circle (at 0.0000 0.0000) (size 2.0000 2.0000) (drill 1.0000) (layers \"*.Cu\" \"*.Mask\")"),
            "through-hole pad must keep its drill and span all copper layers:\n{text}"
        );
        assert!(text.contains("(net 1 \"TH\")"));
        assert!(!text.contains("smd circle"));
    }

    #[test]
    pub fn test_export_kicad_project_json() {
        let pro = export_kicad_project("my_design");
        assert!(pro.contains("\"filename\": \"my_design.kicad_pro\""));
        assert!(pro.contains("\"min_clearance\": 0.2"));
    }

    #[test]
    pub fn test_export_kicad_sch_structure_and_balanced_parens() {
        use core_simulation::components::ComponentKind;
        use core_simulation::schematic::SchematicDocument;

        let mut sch = SchematicDocument::new("smoke_test");
        sch.add_component(ComponentKind::Resistor, 40.0, 40.0);
        sch.add_component(ComponentKind::Microcontroller, 120.0, 80.0);
        sch.add_net_label("VBUS_5V", 40.0, 20.0, None);

        let text = export_kicad_sch(&sch);

        assert!(text.starts_with("(kicad_sch\n"));
        assert!(text.contains("(generator \"Embedded_Studio\")"));
        assert!(text.contains("(lib_id \"Device:R\")"));
        assert!(text.contains("(lib_id \"MCU_ST_STM32F4:STM32F401RETx\")"));
        assert!(text.contains("(label \"VBUS_5V\""));
        assert!(text.ends_with(")\n"));

        // S-expression validity: every opening paren must be balanced.
        let mut depth: i32 = 0;
        let mut in_string = false;
        let mut escaped = false;
        for ch in text.chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    in_string = false;
                }
                continue;
            }
            match ch {
                '"' => in_string = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    assert!(depth >= 0, "unbalanced closing parenthesis");
                }
                _ => {}
            }
        }
        assert_eq!(depth, 0, "schematic S-expression must be balanced");
        assert!(!in_string, "schematic must not end inside a string literal");
    }
}

//! Diagnostic reproduction scenario for the PCB routing audit (Step 0).
//!
//! This module is deliberately isolated from normal UI code and is only reachable
//! through the `--pcb-audit <dir>` command-line flag. It exists so the real app
//! binary can build a known-answer board, enter PCB Layout, and export the same
//! `.kicad_pcb` the canvas is rendering. It is reproduction scaffolding, not a
//! routing fix.

use crate::app::EmbeddedIdeApp;
use crate::views::pcb_view::{plan_route, PcbSubMode, PcbTool, PcbViewState, RouteAngleMode};
use core_pcb::footprint::{PadType, PcbFootprint, PcbPad};
use core_pcb::geometry::Point2D;
use core_pcb::layer::PcbLayer;
use core_pcb::{PcbBoard, RatsnestConnection};
use std::path::Path;

pub fn run(app: &mut EmbeddedIdeApp, dir: &Path, view: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("create audit dir: {e}"))?;

    app.active_workspace_mode = core_project::WorkspaceMode::PcbDesign;
    app.pcb_view_state.studio_project = core_project::StudioProject::new_empty("Routing_Audit");
    app.pcb_view_state.show_grid = true;
    app.pcb_view_state.show_ratsnest = true;
    app.pcb_view_state.show_minimap = false;
    app.pcb_view_state.show_default_board_outline = true;
    app.pcb_view_state.needs_auto_fit = true;

    if view == "schematic" {
        run_schematic(app);
        return Ok(());
    }

    run_pcb(app, dir)
}

fn run_schematic(app: &mut EmbeddedIdeApp) {
    use core_simulation::components::ComponentKind;
    use core_simulation::schematic::{PinAddress, SchematicDocument};

    let mut sch = SchematicDocument::new("Routing Audit Schematic");
    let r1 = sch.add_component(ComponentKind::Resistor, 150.0, 130.0);
    let r2 = sch.add_component(ComponentKind::Resistor, 400.0, 290.0);

    // Empty waypoint list: the canvas must synthesize horizontal/vertical segments
    // between the two diagonally separated pins. This is the exact call the click
    // handler makes after a manual wire draw.
    sch.add_wire_with_waypoints(
        PinAddress {
            component_id: r1,
            pin_id: 0,
        },
        PinAddress {
            component_id: r2,
            pin_id: 0,
        },
        Vec::new(),
    );

    // Second wire with an explicit manual corner, exercising the waypoint path.
    sch.add_wire_with_waypoints(
        PinAddress {
            component_id: r1,
            pin_id: 1,
        },
        PinAddress {
            component_id: r2,
            pin_id: 1,
        },
        vec![(320.0, 190.0)],
    );

    app.simulation_view_state.schematic = sch;
    app.simulation_view_state.needs_auto_fit = true;
    app.pcb_view_state.sub_mode = PcbSubMode::Schematic;
    app.pcb_view_state.status_message =
        "Audit scenario: schematic wires drawn between diagonally separated pins".into();
}

fn run_pcb(app: &mut EmbeddedIdeApp, dir: &Path) -> Result<(), String> {
    let mut board = PcbBoard::new(80.0, 60.0);

    // --- AUDIT_OK: a plain top-layer route, expected to be genuinely connected in KiCad.
    let ok_a = add_probe_footprint(&mut board, 1, "J7", 30.0, 50.0, 0.0, 0.0, "AUDIT_OK");
    let ok_b = add_probe_footprint(&mut board, 2, "J8", 50.0, 50.0, 0.0, 0.0, "AUDIT_OK");
    push_ratsnest(&mut board, "AUDIT_OK", "J7", "J8", ok_a, ok_b);

    // --- AUDIT_NET: top route -> via -> bottom route -> top-only SMD pad.
    let net_a = add_probe_footprint(&mut board, 3, "J1", 20.0, 20.0, 0.0, 0.0, "AUDIT_NET");
    let net_b = add_probe_footprint(&mut board, 4, "J2", 60.0, 40.0, 0.0, 0.0, "AUDIT_NET");
    push_ratsnest(&mut board, "AUDIT_NET", "J1", "J2", net_a, net_b);

    // --- AUDIT_ROT: footprint rotated 90 degrees, route aimed at the app's pad position.
    let rot_a = add_probe_footprint(&mut board, 5, "J5", 20.0, 10.0, 90.0, 4.0, "AUDIT_ROT");
    let rot_b = add_probe_footprint(&mut board, 6, "J6", 55.0, 10.0, 0.0, 0.0, "AUDIT_ROT");
    push_ratsnest(&mut board, "AUDIT_ROT", "J5", "J6", rot_a, rot_b);

    // --- AUDIT_OPEN: left unrouted so the screenshot shows a normal diagonal ratsnest.
    let open_a = add_probe_footprint(&mut board, 7, "J3", 20.0, 45.0, 0.0, 0.0, "AUDIT_OPEN");
    let open_b = add_probe_footprint(&mut board, 8, "J4", 60.0, 25.0, 0.0, 0.0, "AUDIT_OPEN");
    push_ratsnest(&mut board, "AUDIT_OPEN", "J3", "J4", open_a, open_b);

    board.update_ratsnest_connectivity();

    // Route exactly the way the canvas click handler does: plan with the shared
    // preview/commit planner, then add every planned segment as a real trace.
    let preview_plan = plan_route(
        &board,
        "AUDIT_NET",
        PcbLayer::TopCopper,
        net_a,
        net_b,
        RouteAngleMode::Octilinear45,
        false,
        false,
    );
    let preview_segments: Vec<[f64; 4]> = preview_plan
        .segments
        .iter()
        .map(|(a, b)| [a.x, a.y, b.x, b.y])
        .collect();
    let preview_endpoint = preview_plan.segments.last().map(|s| s.1).unwrap_or(net_b);
    let plan_net_fcu = route(
        &mut board,
        "AUDIT_NET",
        PcbLayer::TopCopper,
        net_a,
        Point2D::new(40.0, 30.0),
    );

    let class = board.get_net_class_for_net("AUDIT_NET");
    let (via_drill, via_diameter) = (class.via_drill, class.via_diameter);
    board.add_multilayer_via(
        "AUDIT_NET",
        Point2D::new(40.0, 30.0),
        via_drill,
        via_diameter,
        PcbLayer::TopCopper,
        PcbLayer::BottomCopper,
    );
    let plan_net_bcu = route(
        &mut board,
        "AUDIT_NET",
        PcbLayer::BottomCopper,
        Point2D::new(40.0, 30.0),
        net_b,
    );
    board.active_layer = PcbLayer::BottomCopper;

    let _ = route(&mut board, "AUDIT_OK", PcbLayer::TopCopper, ok_a, ok_b);
    let _ = route(&mut board, "AUDIT_ROT", PcbLayer::TopCopper, rot_a, rot_b);

    // --- AUDIT_BOT: footprint flipped to the bottom side (app's `F` shortcut),
    // routed on B.Cu. The app model connects it; the exported .kicad_pcb must
    // also say B.Cu so kicad-cli agrees.
    let bot_a = add_bottom_probe_footprint(&mut board, 9, "J9", 70.0, 12.0, "AUDIT_BOT");
    let bot_b = add_bottom_probe_footprint(&mut board, 10, "J10", 70.0, 20.0, "AUDIT_BOT");
    push_ratsnest(&mut board, "AUDIT_BOT", "J9", "J10", bot_a, bot_b);
    let _ = route(
        &mut board,
        "AUDIT_BOT",
        PcbLayer::BottomCopper,
        bot_a,
        bot_b,
    );

    // --- AUDIT_TH: through-hole pad (KiCad .kicad_mod import path), routed on
    // F.Cu. The exported .kicad_pcb must keep thru_hole + drill so the hole
    // reaches the fabrication drill data.
    let th_a = add_th_probe_footprint(&mut board, 11, "J11", 15.0, 52.0, "AUDIT_TH");
    let th_b = add_probe_footprint(&mut board, 12, "J12", 15.0, 44.0, 0.0, 0.0, "AUDIT_TH");
    push_ratsnest(&mut board, "AUDIT_TH", "J11", "J12", th_a, th_b);
    let _ = route(&mut board, "AUDIT_TH", PcbLayer::TopCopper, th_a, th_b);

    board.update_ratsnest_connectivity();

    // Preview/commit parity fixture: a free-space diagonal route, exactly what a
    // user draws by clicking empty canvas. The preview plan is the exact segment
    // list the click handler commits, and committing that plan on a throwaway
    // copy produces those same trace segments. A single-ray preview would end at
    // a snapped projection instead of the real target.
    let parity_start = Point2D::new(65.0, 50.0);
    let parity_end = Point2D::new(70.0, 30.0);
    let parity_preview = plan_route(
        &board,
        "Net_Signal",
        PcbLayer::TopCopper,
        parity_start,
        parity_end,
        RouteAngleMode::Octilinear45,
        false,
        false,
    );
    let mut parity_commit_board = board.clone();
    let parity_width = parity_commit_board
        .get_net_class_for_net("Net_Signal")
        .trace_width;
    if parity_preview.collision.is_none() {
        for (seg_a, seg_b) in &parity_preview.segments {
            parity_commit_board.add_trace(
                "Net_Signal",
                PcbLayer::TopCopper,
                *seg_a,
                *seg_b,
                parity_width,
            );
        }
    }
    let parity_preview_segments: Vec<[f64; 4]> = parity_preview
        .segments
        .iter()
        .map(|(a, b)| [a.x, a.y, b.x, b.y])
        .collect();
    let parity_committed_segments: Vec<[f64; 4]> = parity_commit_board
        .traces
        .iter()
        .filter(|t| t.net == "Net_Signal")
        .map(|t| [t.start.x, t.start.y, t.end.x, t.end.y])
        .collect();
    let parity_matches = parity_preview_segments == parity_committed_segments;
    let parity_endpoint = parity_preview
        .segments
        .last()
        .map(|s| s.1)
        .unwrap_or(parity_end);

    // Keyboard via fixture (item 4): exactly what the canvas does when `V` is
    // pressed mid-route — snap the cursor to the grid, then commit the pending
    // previewed segment and place the via at that snapped cursor on a throwaway
    // board copy. The via must not land on the old route start point.
    let via_start = Point2D::new(62.0, 54.0);
    let via_raw_cursor = Point2D::new(71.6, 53.9);
    let via_snapped = board.snap(via_raw_cursor);
    let mut via_board = board.clone();
    via_board.active_layer = PcbLayer::TopCopper;
    let mut via_state = PcbViewState {
        board: via_board,
        routing_active: true,
        route_start_point: Some(via_start),
        route_current_net: Some("Net_Signal".into()),
        route_angle_mode: RouteAngleMode::Octilinear45,
        via_target_layer: PcbLayer::BottomCopper,
        ..PcbViewState::default()
    };
    let via_status = match via_state.place_route_via(via_snapped, via_snapped) {
        Ok(msg) | Err(msg) => msg,
    };
    let via_committed_segments: Vec<[f64; 4]> = via_state
        .board
        .traces
        .iter()
        .filter(|t| t.net == "Net_Signal")
        .map(|t| [t.start.x, t.start.y, t.end.x, t.end.y])
        .collect();
    let via = via_state.board.vias.last();
    let via_pos = via.map(|v| v.pos);
    let via_on_snapped_cursor = via_pos == Some(via_snapped);
    let via_on_route_start = via_pos == Some(via_start);

    // Real export through the app's own writer.
    std::fs::write(
        dir.join("board.kicad_pcb"),
        core_pcb::export_kicad_pcb(&board),
    )
    .map_err(|e| format!("write board.kicad_pcb: {e}"))?;
    std::fs::write(
        dir.join("Routing_Audit.kicad_pro"),
        core_pcb::export_kicad_project("Routing_Audit"),
    )
    .map_err(|e| format!("write kicad_pro: {e}"))?;

    let report = serde_json::json!({
        "scenario": "pcb-route-audit",
        "board_outline_mm": [board.outline.width, board.outline.height],
        "pads": pad_report(&board),
        "traces": board.traces.iter().map(|t| serde_json::json!({
            "id": t.id,
            "net": t.net,
            "layer": t.layer.short_name(),
            "start_mm": [t.start.x, t.start.y],
            "end_mm": [t.end.x, t.end.y],
            "width_mm": t.width,
        })).collect::<Vec<_>>(),
        "vias": board.vias.iter().map(|v| serde_json::json!({
            "id": v.id,
            "net": v.net,
            "pos_mm": [v.pos.x, v.pos.y],
            "layers": [v.start_layer.short_name(), v.end_layer.short_name()],
            "drill_mm": v.drill_diameter,
            "diameter_mm": v.pad_diameter,
        })).collect::<Vec<_>>(),
        "ratsnest": board.ratsnest.iter().map(|r| serde_json::json!({
            "net": r.net,
            "from": format!("{}:{}", r.from_comp, r.from_pad),
            "to": format!("{}:{}", r.to_comp, r.to_pad),
            "from_pos_mm": [r.from_pos.x, r.from_pos.y],
            "to_pos_mm": [r.to_pos.x, r.to_pos.y],
            "app_is_routed": r.is_routed,
        })).collect::<Vec<_>>(),
        "audit_net": {
            "preview_endpoint_mm": [preview_endpoint.x, preview_endpoint.y],
            "preview_segments": preview_segments,
            "committed_plan_fcu": plan_net_fcu,
            "committed_plan_bcu": plan_net_bcu,
        },
        "free_space_preview_commit": {
            "start_mm": [parity_start.x, parity_start.y],
            "end_mm": [parity_end.x, parity_end.y],
            "preview_endpoint_mm": [parity_endpoint.x, parity_endpoint.y],
            "preview_segments": parity_preview_segments,
            "committed_segments": parity_committed_segments,
            "preview_matches_commit": parity_matches,
            "collision": parity_preview.collision.as_ref().map(|(n, _)| n.clone()),
        },
        "keyboard_via": {
            "route_start_mm": [via_start.x, via_start.y],
            "raw_cursor_mm": [via_raw_cursor.x, via_raw_cursor.y],
            "snapped_cursor_mm": [via_snapped.x, via_snapped.y],
            "via_pos_mm": via_pos.map(|p| [p.x, p.y]),
            "via_net": via.map(|v| v.net.clone()),
            "via_layers": via.map(|v| {
                [v.start_layer.short_name(), v.end_layer.short_name()]
            }),
            "via_on_snapped_cursor": via_on_snapped_cursor,
            "via_on_route_start": via_on_route_start,
            "committed_segments": via_committed_segments,
            "route_start_after_mm": via_state.route_start_point.map(|p| [p.x, p.y]),
            "active_layer_after": via_state.board.active_layer.short_name(),
            "status": via_status,
        },
    });
    std::fs::write(
        dir.join("audit_board.json"),
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write audit_board.json: {e}"))?;

    app.pcb_view_state.board = board;
    app.pcb_view_state.sub_mode = PcbSubMode::Pcb;
    app.pcb_view_state.active_tool = PcbTool::RouteTrace;
    app.pcb_view_state.needs_auto_fit = true;
    app.pcb_view_state.status_message =
        "Audit scenario: routed nets + unrouted ratsnest + via + rotated footprint".into();
    Ok(())
}

fn add_probe_footprint(
    board: &mut PcbBoard,
    id: usize,
    ref_des: &str,
    x: f64,
    y: f64,
    rotation_deg: f64,
    pad_offset_x: f64,
    net: &str,
) -> Point2D {
    let mut fp = PcbFootprint::new(id, ref_des, "AUDIT", "AUDIT_PAD", x, y);
    fp.rotation_deg = rotation_deg;
    let mut pad = PcbPad::new_smd_rect("1", pad_offset_x, 0.0, 2.0, 2.0, PcbLayer::TopCopper);
    pad.net = Some(net.to_string());
    fp.pads.push(pad);
    let abs = fp.pad_absolute_position(&fp.pads[0]);
    board.add_footprint(fp);
    abs
}

/// Probe footprint on the bottom side, created exactly like the app's `F` flip:
/// `flip_board_side()` sets `is_bottom` and moves the SMD pad to B.Cu.
fn add_bottom_probe_footprint(
    board: &mut PcbBoard,
    id: usize,
    ref_des: &str,
    x: f64,
    y: f64,
    net: &str,
) -> Point2D {
    let mut fp = PcbFootprint::new(id, ref_des, "AUDIT", "AUDIT_BOT_PAD", x, y);
    let mut pad = PcbPad::new_smd_rect("1", 0.0, 0.0, 2.0, 2.0, PcbLayer::TopCopper);
    pad.net = Some(net.to_string());
    fp.pads.push(pad);
    fp.flip_board_side();
    let abs = fp.pad_absolute_position(&fp.pads[0]);
    board.add_footprint(fp);
    abs
}

/// Probe through-hole footprint, exactly the shape the KiCad `.kicad_mod`
/// import path places on the board (circular pad with a drill).
fn add_th_probe_footprint(
    board: &mut PcbBoard,
    id: usize,
    ref_des: &str,
    x: f64,
    y: f64,
    net: &str,
) -> Point2D {
    let mut fp = PcbFootprint::new(id, ref_des, "AUDIT", "AUDIT_TH_PAD", x, y);
    let mut pad = PcbPad::new_th_circle("1", 0.0, 0.0, 2.0, 1.0);
    pad.net = Some(net.to_string());
    fp.pads.push(pad);
    let abs = fp.pad_absolute_position(&fp.pads[0]);
    board.add_footprint(fp);
    abs
}

fn push_ratsnest(
    board: &mut PcbBoard,
    net: &str,
    from_comp: &str,
    to_comp: &str,
    from_pos: Point2D,
    to_pos: Point2D,
) {
    board.ratsnest.push(RatsnestConnection {
        net: net.to_string(),
        from_comp: from_comp.to_string(),
        from_pad: "1".into(),
        from_pos,
        to_comp: to_comp.to_string(),
        to_pad: "1".into(),
        to_pos,
        is_routed: false,
    });
}

fn route(
    board: &mut PcbBoard,
    net: &str,
    layer: PcbLayer,
    start: Point2D,
    end: Point2D,
) -> Vec<[f64; 4]> {
    let width = board.get_net_class_for_net(net).trace_width;
    let plan = plan_route(
        board,
        net,
        layer,
        start,
        end,
        RouteAngleMode::Octilinear45,
        false,
        false,
    );
    let mut out = Vec::new();
    for (a, b) in &plan.segments {
        board.add_trace(net, layer, *a, *b, width);
        out.push([a.x, a.y, b.x, b.y]);
    }
    out
}

fn pad_report(board: &PcbBoard) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    for fp in &board.footprints {
        for pad in &fp.pads {
            let app_pos = fp.pad_absolute_position(pad);
            // KiCad stores Y-down coordinates but rotates footprint coordinates
            // counter-clockwise, so the same stored angle transforms an offset as
            // rotate(offset, -angle) in the app's Y-down math.
            let kicad_pos = rotate_clockwise_kicad(
                Point2D::new(fp.pos_x, fp.pos_y),
                pad.offset_x,
                pad.offset_y,
                fp.rotation_deg,
            );
            out.push(serde_json::json!({
                "ref": fp.ref_des,
                "pad": pad.number,
                "net": pad.net,
                "layer": pad.layer.short_name(),
                "pad_type": match pad.pad_type {
                    PadType::Smd => "smd",
                    PadType::ThroughHole { .. } => "through_hole",
                },
                "drill_mm": match pad.pad_type {
                    PadType::ThroughHole { drill_diameter } => Some(drill_diameter),
                    PadType::Smd => None,
                },
                "footprint_is_bottom": fp.is_bottom,
                "footprint_at_mm": [fp.pos_x, fp.pos_y, fp.rotation_deg],
                "pad_offset_mm": [pad.offset_x, pad.offset_y],
                "app_canvas_pad_pos_mm": [app_pos.x, app_pos.y],
                "kicad_pad_pos_mm": [kicad_pos.x, kicad_pos.y],
            }));
        }
    }
    out
}

fn rotate_clockwise_kicad(center: Point2D, dx: f64, dy: f64, angle_deg: f64) -> Point2D {
    // Negate the stored angle to match KiCad's counter-clockwise convention.
    let rad = -angle_deg.to_radians();
    Point2D::new(
        center.x + dx * rad.cos() - dy * rad.sin(),
        center.y + dx * rad.sin() + dy * rad.cos(),
    )
}

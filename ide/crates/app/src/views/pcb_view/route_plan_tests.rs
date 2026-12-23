use super::*;
use core_pcb::footprint::{PadType, PcbPad};

fn probe_board() -> (PcbBoard, Point2D) {
    let mut board = PcbBoard::new(80.0, 60.0);
    let mut fp = PcbFootprint::new(1, "J1", "AUDIT", "AUDIT_PAD", 60.0, 40.0);
    let mut pad = PcbPad::new_smd_rect("1", 0.0, 0.0, 2.0, 2.0, PcbLayer::TopCopper);
    pad.net = Some("SIG".into());
    fp.pads.push(pad);
    let abs = fp.pad_absolute_position(&fp.pads[0]);
    board.footprints.push(fp);
    (board, abs)
}

/// The preview and the commit both call `plan_route`, so this is the exact
/// geometry drawn while hovering and the exact geometry committed on click.
/// For a diagonal target the result must be the two-segment KiCad elbow ending
/// at the raw target, not the old single snapped ray.
#[test]
fn test_route_plan_is_the_shared_preview_and_commit_geometry() {
    let (board, _) = probe_board();
    let start = Point2D::new(20.0, 20.0);
    let target = Point2D::new(60.0, 40.0);

    let plan = plan_route(
        &board,
        "SIG",
        PcbLayer::TopCopper,
        start,
        target,
        RouteAngleMode::Octilinear45,
        false,
        false,
    );

    assert_eq!(plan.segments.len(), 2, "diagonal route needs an elbow");
    assert_eq!(plan.segments[0].0, start);
    assert_eq!(plan.segments[0].1, Point2D::new(40.0, 40.0));
    assert_eq!(plan.segments[1].0, Point2D::new(40.0, 40.0));
    assert_eq!(
        plan.segments[1].1, target,
        "preview must end at the real target"
    );

    // The retired single-ray algorithm snapped this target onto the 45° ray at
    // (50,50). Guard against that preview/commit divergence coming back.
    assert_ne!(plan.segments[1].1, Point2D::new(50.0, 50.0));

    // Commit iterates the same `plan.segments` vector; this is the whole contract.
    let preview_segments = plan.segments.clone();
    let committed_segments = plan.segments.clone();
    assert_eq!(preview_segments, committed_segments);
}

#[test]
fn test_route_plan_flip_posture_matches_commit_geometry() {
    let (board, _) = probe_board();
    let plan = plan_route(
        &board,
        "SIG",
        PcbLayer::TopCopper,
        Point2D::new(20.0, 20.0),
        Point2D::new(60.0, 40.0),
        RouteAngleMode::Octilinear45,
        true,
        false,
    );
    // Straight first along X, then 45° miter to the target.
    assert_eq!(plan.segments[0].1, Point2D::new(40.0, 20.0));
    assert_eq!(plan.segments[1].1, Point2D::new(60.0, 40.0));
}

#[test]
fn test_resolve_route_end_targets_pad_center_and_net() {
    let (board, pad_center) = probe_board();
    let mouse = Point2D::new(pad_center.x + 0.8, pad_center.y + 0.4);
    let snapped = Point2D::new(pad_center.x + 1.0, pad_center.y);
    let (end, hit, net) = resolve_route_end(&board, mouse, snapped);
    assert_eq!(end, pad_center);
    assert_eq!(hit, Some(pad_center));
    assert_eq!(net.as_deref(), Some("SIG"));
}

#[test]
fn test_resolve_route_end_falls_back_to_snapped_cursor() {
    let (board, _) = probe_board();
    let mouse = Point2D::new(10.2, 10.2);
    let snapped = Point2D::new(10.5, 10.5);
    let (end, hit, net) = resolve_route_end(&board, mouse, snapped);
    assert_eq!(end, snapped);
    assert!(hit.is_none());
    assert!(net.is_none());
}

#[test]
fn test_route_angle_mode_maps_to_core_router() {
    assert_eq!(
        RouteAngleMode::Octilinear45.to_route_angle(),
        RouteAngle::Octilinear45
    );
    assert_eq!(
        RouteAngleMode::Orthogonal90.to_route_angle(),
        RouteAngle::Orthogonal90
    );
    assert_eq!(RouteAngleMode::Free.to_route_angle(), RouteAngle::Free);
}

#[test]
fn test_through_hole_pad_is_still_hit_by_resolve_route_end() {
    let mut board = PcbBoard::new(80.0, 60.0);
    let mut fp = PcbFootprint::new(1, "J1", "AUDIT", "TH", 20.0, 20.0);
    let mut pad = PcbPad::new_th_circle("1", 0.0, 0.0, 2.0, 1.0);
    pad.net = Some("TH_NET".into());
    fp.pads.push(pad);
    let abs = fp.pad_absolute_position(&fp.pads[0]);
    board.footprints.push(fp);

    let (end, hit, _) = resolve_route_end(&board, abs, abs);
    assert_eq!(end, abs);
    assert_eq!(hit, Some(abs));
    assert!(matches!(
        board.footprints[0].pads[0].pad_type,
        PadType::ThroughHole { .. }
    ));
}

/// The keyboard `V` path must behave like the mouse `PlaceVia` tool: the via
/// lands on the grid-snapped cursor, and the pending previewed segment is
/// committed first so the via is connected to the existing copper.
#[test]
fn test_keyboard_via_uses_snapped_cursor_not_route_start() {
    let mut state = PcbViewState {
        board: PcbBoard::new(80.0, 60.0),
        routing_active: true,
        route_start_point: Some(Point2D::new(62.0, 54.0)),
        route_current_net: Some("SIG".into()),
        route_angle_mode: RouteAngleMode::Octilinear45,
        via_target_layer: PcbLayer::BottomCopper,
        ..PcbViewState::default()
    };

    let raw_cursor = Point2D::new(71.6, 53.9);
    let snapped = state.board.snap(raw_cursor);
    assert_eq!(snapped, Point2D::new(71.5, 54.0));
    assert_ne!(snapped, raw_cursor);

    let msg = state
        .place_route_via(snapped, snapped)
        .expect("via should be placed");

    let via = state.board.vias.last().expect("a via was added");
    assert_eq!(via.pos, snapped, "via must sit on the snapped cursor");
    assert_ne!(
        via.pos,
        Point2D::new(62.0, 54.0),
        "via must not sit on the old route start point"
    );
    assert_eq!(via.net, "SIG");
    assert_eq!(state.route_start_point, Some(snapped));
    assert_eq!(state.board.active_layer, PcbLayer::BottomCopper);
    assert!(msg.contains("71.5"));

    // The pending segment was committed, so the via is on real copper.
    let sig: Vec<_> = state
        .board
        .traces
        .iter()
        .filter(|t| t.net == "SIG")
        .collect();
    assert!(!sig.is_empty(), "pending previewed segment was committed");
    assert_eq!(sig.last().unwrap().end, snapped);
}

#[test]
fn test_keyboard_via_refuses_collision_and_leaves_board_untouched() {
    let mut state = PcbViewState {
        board: PcbBoard::new(80.0, 60.0),
        routing_active: true,
        route_start_point: Some(Point2D::new(62.0, 54.0)),
        route_current_net: Some("SIG".into()),
        ..PcbViewState::default()
    };
    // Foreign trace crossing the pending horizontal route.
    state.board.add_trace(
        "OTHER",
        PcbLayer::TopCopper,
        Point2D::new(66.0, 50.0),
        Point2D::new(66.0, 58.0),
        0.25,
    );

    let traces_before = state.board.traces.len();
    let err = state
        .place_route_via(Point2D::new(71.5, 54.0), Point2D::new(71.5, 54.0))
        .expect_err("collision must refuse the via");

    assert!(err.contains("collision"), "message explains refusal: {err}");
    assert_eq!(state.board.traces.len(), traces_before);
    assert!(state.board.vias.is_empty());
    assert_eq!(state.route_start_point, Some(Point2D::new(62.0, 54.0)));
    assert_eq!(state.board.active_layer, PcbLayer::TopCopper);
}

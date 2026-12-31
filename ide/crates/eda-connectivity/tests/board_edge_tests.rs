//! Extended edge-case tests for board-level copper connectivity and geometry.

use eda_connectivity::geom::{
    capsule_touches_polygon, circle_touches_pad, pad_capsule_world, pad_spans_layer,
    pad_touches_polygon, pad_world_polygon, pad_world_pos, pads_touch, point_on_segment,
    point_segment_within, polygons_contact_point, polygons_intersect, segment_touches_pad,
    segments_within, via_spans_layer,
};
use eda_connectivity::{solve_board_connectivity, BoardConnectivity, CopperObjectRef};
use eda_model::{
    AngleMillideg, BoardSide, CopperZone, DesignDocument, FootprintInstance, Layer, NetId, Nm,
    PadDef, PadShapeNm, PadTypeNm, PointNm, Stackup, TrackId, TrackSegment, ViaDef, ViaId, ZoneId,
};

const MM: i64 = 1_000_000;

fn p(x: i64, y: i64) -> PointNm {
    PointNm::new(Nm(x), Nm(y))
}

fn rect_poly(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<PointNm> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

fn circle(d: i64) -> PadShapeNm {
    PadShapeNm::Circle { diameter: Nm(d) }
}

fn oval(w: i64, h: i64) -> PadShapeNm {
    PadShapeNm::Oval {
        width: Nm(w),
        height: Nm(h),
    }
}

fn rect(w: i64, h: i64) -> PadShapeNm {
    PadShapeNm::Rect {
        width: Nm(w),
        height: Nm(h),
    }
}

fn make_pad(
    doc: &mut DesignDocument,
    number: &str,
    offset: PointNm,
    shape: PadShapeNm,
    pad_type: PadTypeNm,
    layer: Layer,
    net_id: Option<NetId>,
) -> PadDef {
    let id = doc.alloc_pad_id();
    PadDef {
        id,
        number: number.into(),
        name: number.into(),
        offset,
        shape,
        pad_type,
        layer,
        net_id,
        pin_role: None,
    }
}

fn smd_pad(
    doc: &mut DesignDocument,
    number: &str,
    offset: PointNm,
    shape: PadShapeNm,
    layer: Layer,
    net_id: Option<NetId>,
) -> PadDef {
    make_pad(doc, number, offset, shape, PadTypeNm::Smd, layer, net_id)
}

fn th_pad(
    doc: &mut DesignDocument,
    number: &str,
    offset: PointNm,
    shape: PadShapeNm,
    layer: Layer,
    net_id: Option<NetId>,
) -> PadDef {
    make_pad(
        doc,
        number,
        offset,
        shape,
        PadTypeNm::ThroughHole {
            drill_nm: Nm::from_nm(400_000),
        },
        layer,
        net_id,
    )
}

fn npth_pad(
    doc: &mut DesignDocument,
    number: &str,
    offset: PointNm,
    shape: PadShapeNm,
    layer: Layer,
    net_id: Option<NetId>,
) -> PadDef {
    make_pad(
        doc,
        number,
        offset,
        shape,
        PadTypeNm::NpTh {
            drill_nm: Nm::from_nm(400_000),
        },
        layer,
        net_id,
    )
}

fn place_fp(
    doc: &mut DesignDocument,
    ref_des: &str,
    pos: PointNm,
    rotation_deg: f64,
    side: BoardSide,
    pads: Vec<PadDef>,
) -> FootprintInstance {
    let id = doc.alloc_footprint_id();
    let fp = FootprintInstance {
        id,
        symbol_id: None,
        ref_des: ref_des.into(),
        value: "T".into(),
        package_name: "T".into(),
        pos,
        rotation_mdeg: AngleMillideg::from_deg(rotation_deg),
        side,
        locked: false,
        pads,
        courtyard: Vec::new(),
        silkscreen: Vec::new(),
    };
    doc.board.footprints.insert(id, fp.clone());
    fp
}

fn add_track(
    doc: &mut DesignDocument,
    net_id: Option<NetId>,
    layer: Layer,
    start: PointNm,
    end: PointNm,
    width_nm: i64,
) -> TrackId {
    let id = doc.alloc_track_id();
    doc.board.tracks.insert(
        id,
        TrackSegment {
            id,
            net_id,
            layer,
            start,
            end,
            width_nm: Nm(width_nm),
            locked: false,
        },
    );
    id
}

fn add_via(
    doc: &mut DesignDocument,
    net_id: Option<NetId>,
    pos: PointNm,
    drill_nm: i64,
    diameter_nm: i64,
    start_layer: Layer,
    end_layer: Layer,
) -> ViaId {
    let id = doc.alloc_via_id();
    doc.board.vias.insert(
        id,
        ViaDef {
            id,
            net_id,
            pos,
            drill_nm: Nm(drill_nm),
            diameter_nm: Nm(diameter_nm),
            start_layer,
            end_layer,
            locked: false,
        },
    );
    id
}

fn add_zone(
    doc: &mut DesignDocument,
    net_id: Option<NetId>,
    layer: Layer,
    filled_polygons: Vec<Vec<PointNm>>,
) -> ZoneId {
    let id = doc.alloc_zone_id();
    let outline = filled_polygons.first().cloned().unwrap_or_default();
    doc.board.zones.insert(
        id,
        CopperZone {
            id,
            net_id,
            layer,
            outline,
            clearance_nm: Nm::from_nm(200_000),
            min_thickness_nm: Nm::from_nm(200_000),
            thermal_relief: true,
            filled_polygons,
            locked: false,
        },
    );
    id
}

fn pad_ref(fp: &FootprintInstance, pad: &PadDef) -> CopperObjectRef {
    CopperObjectRef::Pad {
        footprint_id: fp.id,
        pad_id: pad.id,
        ref_des: fp.ref_des.clone(),
        pad_number: pad.number.clone(),
    }
}

fn island_with<'a>(
    conn: &'a BoardConnectivity,
    object: &CopperObjectRef,
) -> &'a eda_connectivity::CopperIsland {
    conn.islands
        .iter()
        .find(|island| island.objects.contains(object))
        .unwrap_or_else(|| panic!("no island containing {:?}: {:#?}", object, conn.islands))
}

#[test]
fn known_good_board_has_no_shorts_opens_dangling_or_isolated() {
    let mut doc = DesignDocument::new("KnownGood");
    let vcc = doc.ensure_net("VCC");
    let gnd = doc.ensure_net("GND");

    let r1_vcc = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        rect(900_000, 950_000),
        Layer::TopCopper,
        Some(vcc),
    );
    let r1_gnd = smd_pad(
        &mut doc,
        "2",
        p(MM, 0),
        rect(900_000, 950_000),
        Layer::TopCopper,
        Some(gnd),
    );
    let r1_vcc_id = r1_vcc.id;
    let r1_gnd_id = r1_gnd.id;
    let r1 = place_fp(
        &mut doc,
        "R1",
        p(10 * MM, 20 * MM),
        0.0,
        BoardSide::Front,
        vec![r1_vcc, r1_gnd],
    );

    let r2_vcc = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        rect(900_000, 950_000),
        Layer::TopCopper,
        Some(vcc),
    );
    let r2_gnd = smd_pad(
        &mut doc,
        "2",
        p(MM, 0),
        rect(900_000, 950_000),
        Layer::TopCopper,
        Some(gnd),
    );
    let r2_vcc_id = r2_vcc.id;
    let r2_gnd_id = r2_gnd.id;
    let r2 = place_fp(
        &mut doc,
        "R2",
        p(30 * MM, 20 * MM),
        0.0,
        BoardSide::Front,
        vec![r2_vcc, r2_gnd],
    );

    let j1_pad = th_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1_700_000),
        Layer::TopCopper,
        Some(gnd),
    );
    let j1 = place_fp(
        &mut doc,
        "J1",
        p(20 * MM, 25 * MM),
        0.0,
        BoardSide::Front,
        vec![j1_pad],
    );

    // VCC route on TopCopper: R1.1 -> R2.1
    let t1 = add_track(
        &mut doc,
        Some(vcc),
        Layer::TopCopper,
        p(10 * MM, 20 * MM),
        p(10 * MM, 10 * MM),
        250_000,
    );
    let t2 = add_track(
        &mut doc,
        Some(vcc),
        Layer::TopCopper,
        p(10 * MM, 10 * MM),
        p(30 * MM, 10 * MM),
        250_000,
    );
    let t3 = add_track(
        &mut doc,
        Some(vcc),
        Layer::TopCopper,
        p(30 * MM, 10 * MM),
        p(30 * MM, 20 * MM),
        250_000,
    );

    // GND: vias from SMD pads to a BottomCopper zone tying in J1's TH pad.
    let v1 = add_via(
        &mut doc,
        Some(gnd),
        p(11 * MM, 20 * MM),
        300_000,
        600_000,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let v2 = add_via(
        &mut doc,
        Some(gnd),
        p(31 * MM, 20 * MM),
        300_000,
        600_000,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let zone_poly = rect_poly(5 * MM, 15 * MM, 35 * MM, 30 * MM);
    let z1 = add_zone(&mut doc, Some(gnd), Layer::BottomCopper, vec![zone_poly]);

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty(), "shorts: {:?}", conn.shorts);
    assert!(conn.opens.is_empty(), "opens: {:?}", conn.opens);
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(
        conn.isolated_copper.is_empty(),
        "isolated: {:?}",
        conn.isolated_copper
    );
    assert_eq!(conn.islands.len(), 2, "islands: {:#?}", conn.islands);

    assert_eq!(r1_vcc_id, r1.pads[0].id);
    let vcc_pad1 = pad_ref(&r1, &r1.pads[0]);
    let gnd_pad_j1 = pad_ref(&j1, &j1.pads[0]);

    let vcc_island = island_with(&conn, &CopperObjectRef::Track(t1));
    assert_eq!(
        vcc_island.net_ids.iter().copied().collect::<Vec<_>>(),
        vec![vcc]
    );
    assert_eq!(
        vcc_island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper]
    );
    assert!(vcc_island.objects.contains(&vcc_pad1));
    assert!(vcc_island.objects.contains(&CopperObjectRef::Track(t2)));
    assert!(vcc_island.objects.contains(&CopperObjectRef::Track(t3)));

    let gnd_island = island_with(&conn, &CopperObjectRef::Zone(z1));
    assert_eq!(
        gnd_island.net_ids.iter().copied().collect::<Vec<_>>(),
        vec![gnd]
    );
    assert_eq!(
        gnd_island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert!(gnd_island.objects.contains(&gnd_pad_j1));
    assert!(gnd_island.objects.contains(&CopperObjectRef::Via(v1)));
    assert!(gnd_island.objects.contains(&CopperObjectRef::Via(v2)));
    assert!(gnd_island.objects.iter().any(|o| matches!(
        o,
        CopperObjectRef::Pad { footprint_id, pad_id, .. }
            if *footprint_id == r1.id && *pad_id == r1_gnd_id
    )));
    assert!(gnd_island.objects.iter().any(|o| matches!(
        o,
        CopperObjectRef::Pad { footprint_id, pad_id, .. }
            if *footprint_id == r2.id && *pad_id == r2_gnd_id
    )));
    assert!(!gnd_island.objects.iter().any(|o| matches!(
        o,
        CopperObjectRef::Pad { footprint_id, pad_id, .. }
            if *footprint_id == r2.id && *pad_id == r2_vcc_id
    )));
}

#[test]
fn short_between_crossing_tracks_has_precise_location() {
    let mut doc = DesignDocument::new("ShortCross");
    let net_a = doc.ensure_net("A");
    let net_b = doc.ensure_net("B");

    let a1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(net_a),
    );
    let a2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(net_a),
    );
    let b1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(net_b),
    );
    let b2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(net_b),
    );
    place_fp(&mut doc, "A1", p(0, 5000), 0.0, BoardSide::Front, vec![a1]);
    place_fp(
        &mut doc,
        "A2",
        p(10000, 5000),
        0.0,
        BoardSide::Front,
        vec![a2],
    );
    place_fp(&mut doc, "B1", p(5000, 0), 0.0, BoardSide::Front, vec![b1]);
    place_fp(
        &mut doc,
        "B2",
        p(5000, 10000),
        0.0,
        BoardSide::Front,
        vec![b2],
    );

    let ta = add_track(
        &mut doc,
        Some(net_a),
        Layer::TopCopper,
        p(0, 5000),
        p(10000, 5000),
        200,
    );
    let tb = add_track(
        &mut doc,
        Some(net_b),
        Layer::TopCopper,
        p(5000, 0),
        p(5000, 10000),
        200,
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.shorts.len(), 1, "shorts: {:#?}", conn.shorts);
    let short = &conn.shorts[0];
    assert_eq!(short.net_ids, vec![net_a, net_b]);
    assert_eq!(short.net_names, vec!["A".to_string(), "B".to_string()]);
    assert_eq!(short.layers, vec![Layer::TopCopper]);
    assert_eq!(short.location, p(5000, 5000));
    assert!(short.objects.contains(&CopperObjectRef::Track(ta)));
    assert!(short.objects.contains(&CopperObjectRef::Track(tb)));
    assert!(conn.opens.is_empty(), "opens: {:?}", conn.opens);
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(
        conn.isolated_copper.is_empty(),
        "isolated: {:?}",
        conn.isolated_copper
    );
}

#[test]
fn short_between_track_and_circle_pad_has_precise_tangent_location() {
    let mut doc = DesignDocument::new("ShortTrackPad");
    let net_a = doc.ensure_net("A");
    let net_b = doc.ensure_net("B");

    // Circle pad radius 500 at (10000, 10000).
    let pad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(net_a),
    );
    place_fp(
        &mut doc,
        "U1",
        p(10000, 10000),
        0.0,
        BoardSide::Front,
        vec![pad],
    );

    // Track width 200, half-width 100; endpoint at x = 10600 is 600 from center:
    // tangent exactly at (10500, 10000).
    let track = add_track(
        &mut doc,
        Some(net_b),
        Layer::TopCopper,
        p(12000, 10000),
        p(10600, 10000),
        200,
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.shorts.len(), 1, "shorts: {:#?}", conn.shorts);
    let short = &conn.shorts[0];
    assert_eq!(short.location, p(10500, 10000));
    assert_eq!(short.net_names, vec!["A".to_string(), "B".to_string()]);
    assert!(short.objects.contains(&CopperObjectRef::Track(track)));
    // Track far endpoint is dangling (isolated from pads on net B).
    assert_eq!(conn.dangling_tracks.len(), 1);
    assert_eq!(conn.dangling_tracks[0].endpoint, p(12000, 10000));
}

#[test]
fn short_between_touching_circle_pads_has_precise_midpoint_location() {
    let mut doc = DesignDocument::new("ShortPadPad");
    let net_a = doc.ensure_net("A");
    let net_b = doc.ensure_net("B");

    // Two radius-500 circles at (0,0) and (1000,0) touch at (500,0).
    let pa = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(net_a),
    );
    let pb = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(net_b),
    );
    place_fp(&mut doc, "U1", p(0, 0), 0.0, BoardSide::Front, vec![pa]);
    place_fp(&mut doc, "U2", p(1000, 0), 0.0, BoardSide::Front, vec![pb]);

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.shorts.len(), 1, "shorts: {:#?}", conn.shorts);
    assert_eq!(conn.shorts[0].location, p(500, 0));
    assert_eq!(
        conn.shorts[0].net_names,
        vec!["A".to_string(), "B".to_string()]
    );
    assert!(conn.isolated_copper.is_empty());
}

#[test]
fn opens_report_precise_pad_refs_and_positions() {
    let mut doc = DesignDocument::new("Open");
    let sig = doc.ensure_net("SIG");

    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(sig),
    );
    let p2 = smd_pad(
        &mut doc,
        "2",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(sig),
    );
    let p1_id = p1.id;
    let p2_id = p2.id;
    let r1 = place_fp(
        &mut doc,
        "R1",
        p(10 * MM, 20 * MM),
        0.0,
        BoardSide::Front,
        vec![p1],
    );
    let r2 = place_fp(
        &mut doc,
        "R2",
        p(50 * MM, 80 * MM),
        0.0,
        BoardSide::Front,
        vec![p2],
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.opens.len(), 1, "opens: {:#?}", conn.opens);
    let open = &conn.opens[0];
    assert_eq!(open.net_id, sig);
    assert_eq!(open.net_name, "SIG");
    assert_eq!(open.from_footprint, r1.id);
    assert_eq!(open.from_pad, p1_id);
    assert_eq!(open.from_pos, p(10 * MM, 20 * MM));
    assert_eq!(open.to_footprint, r2.id);
    assert_eq!(open.to_pad, p2_id);
    assert_eq!(open.to_pos, p(50 * MM, 80 * MM));
    assert_eq!(conn.islands.len(), 2);
}

#[test]
fn dangling_track_endpoint_cases() {
    // One end connected to a pad, other end dangling.
    let mut doc = DesignDocument::new("DanglingOne");
    let n = doc.ensure_net("N");
    let pad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(&mut doc, "R1", p(0, 0), 0.0, BoardSide::Front, vec![pad]);
    let tr = add_track(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        p(0, 0),
        p(5000, 0),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert_eq!(
        conn.dangling_tracks.len(),
        1,
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert_eq!(conn.dangling_tracks[0].track_id, tr);
    assert_eq!(conn.dangling_tracks[0].net_id, Some(n));
    assert_eq!(conn.dangling_tracks[0].layer, Layer::TopCopper);
    assert_eq!(conn.dangling_tracks[0].endpoint, p(5000, 0));
    assert!(conn.isolated_copper.is_empty());

    // Both ends connected to pads -> no dangling.
    let pad2 = smd_pad(
        &mut doc,
        "2",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(
        &mut doc,
        "R2",
        p(5000, 0),
        0.0,
        BoardSide::Front,
        vec![pad2],
    );
    let conn = solve_board_connectivity(&doc);
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(conn.opens.is_empty());

    // Via at the far endpoint clears dangling.
    let mut doc_via = DesignDocument::new("DanglingVia");
    let nv = doc_via.ensure_net("N");
    let pad = smd_pad(
        &mut doc_via,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(nv),
    );
    place_fp(
        &mut doc_via,
        "R1",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad],
    );
    add_track(
        &mut doc_via,
        Some(nv),
        Layer::TopCopper,
        p(0, 0),
        p(5000, 0),
        200,
    );
    add_via(
        &mut doc_via,
        Some(nv),
        p(5000, 0),
        300,
        400,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let conn_via = solve_board_connectivity(&doc_via);
    assert!(
        conn_via.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn_via.dangling_tracks
    );

    // Zone at the far endpoint clears dangling.
    let mut doc_zone = DesignDocument::new("DanglingZone");
    let nz = doc_zone.ensure_net("N");
    let pad = smd_pad(
        &mut doc_zone,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(nz),
    );
    place_fp(
        &mut doc_zone,
        "R1",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad],
    );
    add_track(
        &mut doc_zone,
        Some(nz),
        Layer::TopCopper,
        p(0, 0),
        p(5000, 0),
        200,
    );
    add_zone(
        &mut doc_zone,
        Some(nz),
        Layer::TopCopper,
        vec![rect_poly(4800, -200, 5200, 200)],
    );
    let conn_zone = solve_board_connectivity(&doc_zone);
    assert!(
        conn_zone.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn_zone.dangling_tracks
    );
}

#[test]
fn zero_length_track_isolated_is_dangling_once() {
    let mut doc = DesignDocument::new("ZeroTrack");
    let n = doc.ensure_net("N");
    let tr = add_track(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        p(3000, 3000),
        p(3000, 3000),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert_eq!(
        conn.dangling_tracks.len(),
        1,
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert_eq!(conn.dangling_tracks[0].track_id, tr);
    assert_eq!(conn.dangling_tracks[0].endpoint, p(3000, 3000));
    assert_eq!(conn.isolated_copper.len(), 1);
    assert_eq!(conn.isolated_copper[0].location, p(3000, 3000));
    assert_eq!(
        conn.isolated_copper[0].objects,
        vec![CopperObjectRef::Track(tr)]
    );

    // Same zero-length track on a pad is connected and not dangling.
    let mut doc2 = DesignDocument::new("ZeroTrackPad");
    let n2 = doc2.ensure_net("N");
    let pad = smd_pad(
        &mut doc2,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n2),
    );
    place_fp(
        &mut doc2,
        "R1",
        p(3000, 3000),
        0.0,
        BoardSide::Front,
        vec![pad],
    );
    add_track(
        &mut doc2,
        Some(n2),
        Layer::TopCopper,
        p(3000, 3000),
        p(3000, 3000),
        200,
    );
    let conn2 = solve_board_connectivity(&doc2);
    assert!(
        conn2.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn2.dangling_tracks
    );
    assert!(conn2.isolated_copper.is_empty());
}

#[test]
fn floating_track_via_and_zone_are_isolated_with_location_and_objects() {
    let mut doc = DesignDocument::new("Isolated");
    let a = doc.ensure_net("A");
    let b = doc.ensure_net("B");
    let c = doc.ensure_net("C");

    let tr = add_track(
        &mut doc,
        Some(a),
        Layer::TopCopper,
        p(1000, 1000),
        p(2000, 1000),
        200,
    );
    let via = add_via(
        &mut doc,
        Some(b),
        p(5000, 5000),
        300,
        600,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let zpoly = rect_poly(10000, 10000, 11000, 11000);
    let zone = add_zone(&mut doc, Some(c), Layer::TopCopper, vec![zpoly.clone()]);

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty());
    assert!(conn.opens.is_empty());
    assert_eq!(
        conn.isolated_copper.len(),
        3,
        "isolated: {:#?}",
        conn.isolated_copper
    );
    assert_eq!(conn.islands.len(), 3);
    assert_eq!(conn.dangling_tracks.len(), 2);
    assert_eq!(conn.dangling_tracks[0].endpoint, p(1000, 1000));
    assert_eq!(conn.dangling_tracks[1].endpoint, p(2000, 1000));

    let is_tr = conn
        .isolated_copper
        .iter()
        .find(|i| i.objects.contains(&CopperObjectRef::Track(tr)))
        .expect("isolated track");
    assert_eq!(is_tr.location, p(1000, 1000));
    assert_eq!(is_tr.net_ids, vec![a]);
    assert_eq!(is_tr.layers, vec![Layer::TopCopper]);
    assert_eq!(is_tr.objects, vec![CopperObjectRef::Track(tr)]);

    let is_via = conn
        .isolated_copper
        .iter()
        .find(|i| i.objects.contains(&CopperObjectRef::Via(via)))
        .expect("isolated via");
    assert_eq!(is_via.location, p(5000, 5000));
    assert_eq!(is_via.net_ids, vec![b]);
    assert_eq!(is_via.layers, vec![Layer::TopCopper, Layer::BottomCopper]);
    assert_eq!(is_via.objects, vec![CopperObjectRef::Via(via)]);

    let is_zone = conn
        .isolated_copper
        .iter()
        .find(|i| i.objects.contains(&CopperObjectRef::Zone(zone)))
        .expect("isolated zone");
    assert_eq!(is_zone.location, p(10000, 10000));
    assert_eq!(is_zone.net_ids, vec![c]);
    assert_eq!(is_zone.layers, vec![Layer::TopCopper]);
    assert_eq!(is_zone.objects, vec![CopperObjectRef::Zone(zone)]);
}

#[test]
fn pad_world_pos_rotations_and_back_mirror() {
    let mut doc = DesignDocument::new("Rotations");
    let center = p(20 * MM, 10 * MM);
    let offset = p(4 * MM, 0);

    let pad_at = |doc: &mut DesignDocument, rot: f64, side: BoardSide, offset: PointNm| {
        let pad = smd_pad(doc, "1", offset, circle(1000), Layer::TopCopper, None);
        let fp = place_fp(doc, "U", center, rot, side, vec![pad.clone()]);
        pad_world_pos(&fp, &fp.pads[0])
    };

    assert_eq!(
        pad_at(&mut doc, 0.0, BoardSide::Front, offset),
        p(24 * MM, 10 * MM)
    );
    // KiCad convention: local +X at rot 90 maps to board -Y.
    assert_eq!(
        pad_at(&mut doc, 90.0, BoardSide::Front, offset),
        p(20 * MM, 6 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 180.0, BoardSide::Front, offset),
        p(16 * MM, 10 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 270.0, BoardSide::Front, offset),
        p(20 * MM, 14 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 360.0, BoardSide::Front, offset),
        p(24 * MM, 10 * MM)
    );

    let d = 2_828_427i64;
    assert_eq!(
        pad_at(&mut doc, 45.0, BoardSide::Front, offset),
        p(20 * MM + d, 10 * MM - d)
    );

    // Back-side mirror flips local X before rotation.
    assert_eq!(
        pad_at(&mut doc, 0.0, BoardSide::Back, offset),
        p(16 * MM, 10 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 90.0, BoardSide::Back, offset),
        p(20 * MM, 14 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 180.0, BoardSide::Back, offset),
        p(24 * MM, 10 * MM)
    );
    assert_eq!(
        pad_at(&mut doc, 270.0, BoardSide::Back, offset),
        p(20 * MM, 6 * MM)
    );
}

#[test]
fn oval_rect_capsule_and_polygon_shapes() {
    let mut doc = DesignDocument::new("Shapes");
    let center = p(20 * MM, 10 * MM);

    // Circle capsule.
    let cpad = smd_pad(&mut doc, "1", p(0, 0), circle(1000), Layer::TopCopper, None);
    let cfp = place_fp(&mut doc, "C", center, 0.0, BoardSide::Front, vec![cpad]);
    assert_eq!(
        pad_capsule_world(&cfp, &cfp.pads[0]),
        Some((center, center, 500))
    );

    // Horizontal oval: width 2000, height 1000 -> core half-segment 500, radius 500.
    let hopad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        oval(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let hofp = place_fp(&mut doc, "OH", center, 0.0, BoardSide::Front, vec![hopad]);
    assert_eq!(
        pad_capsule_world(&hofp, &hofp.pads[0]),
        Some((p(20 * MM + 500, 10 * MM), p(20 * MM - 500, 10 * MM), 500))
    );
    assert!(pad_world_polygon(&hofp, &hofp.pads[0]).is_none());

    // Vertical oval: width 1000, height 2000.
    let vopad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        oval(1000, 2000),
        Layer::TopCopper,
        None,
    );
    let vofp = place_fp(&mut doc, "OV", center, 0.0, BoardSide::Front, vec![vopad]);
    assert_eq!(
        pad_capsule_world(&vofp, &vofp.pads[0]),
        Some((p(20 * MM, 10 * MM + 500), p(20 * MM, 10 * MM - 500), 500))
    );

    // Horizontal oval rotated 90 becomes vertical on the board.
    let ropad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        oval(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let rofp = place_fp(
        &mut doc,
        "OR90",
        center,
        90.0,
        BoardSide::Front,
        vec![ropad],
    );
    assert_eq!(
        pad_capsule_world(&rofp, &rofp.pads[0]),
        Some((p(20 * MM, 10 * MM - 500), p(20 * MM, 10 * MM + 500), 500))
    );

    // Rect polygon: width 2000, height 1000.
    let rpad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        rect(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp = place_fp(&mut doc, "R", center, 0.0, BoardSide::Front, vec![rpad]);
    assert!(pad_capsule_world(&rfp, &rfp.pads[0]).is_none());
    assert_eq!(
        pad_world_polygon(&rfp, &rfp.pads[0]),
        Some(vec![
            p(20 * MM - 1000, 10 * MM - 500),
            p(20 * MM + 1000, 10 * MM - 500),
            p(20 * MM + 1000, 10 * MM + 500),
            p(20 * MM - 1000, 10 * MM + 500),
        ])
    );

    // Rect rotated 90: (dx, dy) -> (dy, -dx).
    let rpad90 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        rect(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp90 = place_fp(
        &mut doc,
        "R90",
        center,
        90.0,
        BoardSide::Front,
        vec![rpad90],
    );
    assert_eq!(
        pad_world_polygon(&rfp90, &rfp90.pads[0]),
        Some(vec![
            p(20 * MM - 500, 10 * MM + 1000),
            p(20 * MM - 500, 10 * MM - 1000),
            p(20 * MM + 500, 10 * MM - 1000),
            p(20 * MM + 500, 10 * MM + 1000),
        ])
    );
}

#[test]
fn exact_boundary_tolerance_for_circle_oval_and_rect_pads() {
    let mut doc = DesignDocument::new("Boundary");
    let origin = p(0, 0);

    // --- Circle pad (diameter 1000 -> radius 500), track half-width 100 ---
    let cpad = smd_pad(&mut doc, "1", origin, circle(1000), Layer::TopCopper, None);
    let cfp = place_fp(&mut doc, "C", origin, 0.0, BoardSide::Front, vec![cpad]);
    assert!(segment_touches_pad(
        p(2000, 0),
        p(600, 0),
        100,
        &cfp,
        &cfp.pads[0]
    ));
    assert!(!segment_touches_pad(
        p(2000, 0),
        p(601, 0),
        100,
        &cfp,
        &cfp.pads[0]
    ));
    assert!(circle_touches_pad(p(600, 0), 100, &cfp, &cfp.pads[0]));
    assert!(!circle_touches_pad(p(601, 0), 100, &cfp, &cfp.pads[0]));
    assert!(point_segment_within(p(600, 0), origin, origin, 600));

    // --- Horizontal oval (width 2000, height 1000): core at x +/-500, radius 500 ---
    let hopad = smd_pad(
        &mut doc,
        "1",
        origin,
        oval(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let hofp = place_fp(&mut doc, "OH", origin, 0.0, BoardSide::Front, vec![hopad]);
    assert!(segment_touches_pad(
        p(3000, 0),
        p(1100, 0),
        100,
        &hofp,
        &hofp.pads[0]
    ));
    assert!(!segment_touches_pad(
        p(3000, 0),
        p(1101, 0),
        100,
        &hofp,
        &hofp.pads[0]
    ));
    // Approaching the long side (top/bottom) at y = 600 / 601.
    assert!(circle_touches_pad(p(0, 600), 100, &hofp, &hofp.pads[0]));
    assert!(!circle_touches_pad(p(0, 601), 100, &hofp, &hofp.pads[0]));

    // --- Vertical oval (width 1000, height 2000) ---
    let vopad = smd_pad(
        &mut doc,
        "1",
        origin,
        oval(1000, 2000),
        Layer::TopCopper,
        None,
    );
    let vofp = place_fp(&mut doc, "OV", origin, 0.0, BoardSide::Front, vec![vopad]);
    assert!(segment_touches_pad(
        p(0, 3000),
        p(0, 1100),
        100,
        &vofp,
        &vofp.pads[0]
    ));
    assert!(!segment_touches_pad(
        p(0, 3000),
        p(0, 1101),
        100,
        &vofp,
        &vofp.pads[0]
    ));
    // Approaching the long side from x = 600 / 601 (radius 500 + half-width 100).
    assert!(circle_touches_pad(p(600, 0), 100, &vofp, &vofp.pads[0]));
    assert!(!circle_touches_pad(p(601, 0), 100, &vofp, &vofp.pads[0]));

    // --- Rect pad (width 2000, height 1000): right edge x = 1000 ---
    let rpad = smd_pad(
        &mut doc,
        "1",
        origin,
        rect(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp = place_fp(&mut doc, "R", origin, 0.0, BoardSide::Front, vec![rpad]);
    assert!(segment_touches_pad(
        p(3000, 0),
        p(1100, 0),
        100,
        &rfp,
        &rfp.pads[0]
    ));
    assert!(!segment_touches_pad(
        p(3000, 0),
        p(1101, 0),
        100,
        &rfp,
        &rfp.pads[0]
    ));
    // Corner (1000, 500): distance 100 via 60-80-100 triangle.
    assert!(circle_touches_pad(p(1060, 580), 100, &rfp, &rfp.pads[0]));
    assert!(!circle_touches_pad(p(1060, 582), 100, &rfp, &rfp.pads[0]));
    assert!(circle_touches_pad(p(1100, 500), 100, &rfp, &rfp.pads[0]));
    assert!(!circle_touches_pad(p(1101, 500), 100, &rfp, &rfp.pads[0]));

    // --- Rotated rect 90: extents x +/-500, y +/-1000 ---
    let rpad90 = smd_pad(
        &mut doc,
        "1",
        origin,
        rect(2000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp90 = place_fp(
        &mut doc,
        "R90",
        origin,
        90.0,
        BoardSide::Front,
        vec![rpad90],
    );
    assert!(segment_touches_pad(
        p(3000, 0),
        p(600, 0),
        100,
        &rfp90,
        &rfp90.pads[0]
    ));
    assert!(!segment_touches_pad(
        p(3000, 0),
        p(601, 0),
        100,
        &rfp90,
        &rfp90.pads[0]
    ));

    // --- Exact i128 predicates ---
    assert!(point_segment_within(p(3, 4), origin, origin, 5));
    assert!(!point_segment_within(p(3, 4), origin, origin, 4));
    assert!(segments_within(
        p(0, 0),
        p(1000, 0),
        p(0, 100),
        p(1000, 100),
        100
    ));
    assert!(!segments_within(
        p(0, 0),
        p(1000, 0),
        p(0, 100),
        p(1000, 100),
        99
    ));
    assert!(point_on_segment(p(5, 5), p(0, 0), p(10, 10)));
    assert!(!point_on_segment(p(5, 6), p(0, 0), p(10, 10)));
}

#[test]
fn pad_pair_boundary_tolerance_matrix() {
    let mut doc = DesignDocument::new("PadPairs");
    let origin = p(0, 0);
    let make = |doc: &mut DesignDocument, name: &str, shape: PadShapeNm, pos: PointNm| {
        let pad = smd_pad(doc, "1", p(0, 0), shape, Layer::TopCopper, None);
        place_fp(doc, name, pos, 0.0, BoardSide::Front, vec![pad])
    };

    // circle-circle radius 500 each: tangent at center distance 1000.
    let c0 = make(&mut doc, "C0", circle(1000), origin);
    let c1 = make(&mut doc, "C1", circle(1000), p(1000, 0));
    let c2 = make(&mut doc, "C2", circle(1000), p(1001, 0));
    assert!(pads_touch(&c0, &c0.pads[0], &c1, &c1.pads[0]));
    assert!(!pads_touch(&c0, &c0.pads[0], &c2, &c2.pads[0]));

    // circle (radius 500) vs rect (width/height 1000): tangent when rect center x=1000.
    let r_touch = make(&mut doc, "RT", rect(1000, 1000), p(1000, 0));
    let r_gap = make(&mut doc, "RG", rect(1000, 1000), p(1001, 0));
    assert!(pads_touch(&c0, &c0.pads[0], &r_touch, &r_touch.pads[0]));
    assert!(!pads_touch(&c0, &c0.pads[0], &r_gap, &r_gap.pads[0]));

    // circle vs horizontal oval (2000x1000 extends x +/-1000).
    let hoval_touch = make(&mut doc, "HOT", oval(2000, 1000), p(1500, 0));
    let hoval_gap = make(&mut doc, "HOG", oval(2000, 1000), p(1501, 0));
    assert!(pads_touch(
        &c0,
        &c0.pads[0],
        &hoval_touch,
        &hoval_touch.pads[0]
    ));
    assert!(!pads_touch(
        &c0,
        &c0.pads[0],
        &hoval_gap,
        &hoval_gap.pads[0]
    ));

    // circle vs vertical oval (1000x2000 extends x +/-500).
    let voval_touch = make(&mut doc, "VOT", oval(1000, 2000), p(1000, 0));
    let voval_gap = make(&mut doc, "VOG", oval(1000, 2000), p(1001, 0));
    assert!(pads_touch(
        &c0,
        &c0.pads[0],
        &voval_touch,
        &voval_touch.pads[0]
    ));
    assert!(!pads_touch(
        &c0,
        &c0.pads[0],
        &voval_gap,
        &voval_gap.pads[0]
    ));

    // rect-rect (both 2000x1000): right edge 1000 vs left edge at center x-1000.
    let r09 = make(&mut doc, "R09", rect(2000, 1000), origin);
    let rrb_touch = make(&mut doc, "RRBT", rect(2000, 1000), p(2000, 0));
    let rrb_gap = make(&mut doc, "RRBG", rect(2000, 1000), p(2001, 0));
    assert!(pads_touch(
        &r09,
        &r09.pads[0],
        &rrb_touch,
        &rrb_touch.pads[0]
    ));
    assert!(!pads_touch(&r09, &r09.pads[0], &rrb_gap, &rrb_gap.pads[0]));

    // rect vs horizontal oval: rect right x=1000, oval extends left to x=center-1000.
    let rov_touch = make(&mut doc, "ROVT", oval(2000, 1000), p(2000, 0));
    let rov_gap = make(&mut doc, "ROVG", oval(2000, 1000), p(2001, 0));
    assert!(pads_touch(
        &r09,
        &r09.pads[0],
        &rov_touch,
        &rov_touch.pads[0]
    ));
    assert!(!pads_touch(&r09, &r09.pads[0], &rov_gap, &rov_gap.pads[0]));

    // oval-oval horizontal: extents +/-1000 at centers 0 and 2000.
    let ho0 = make(&mut doc, "HO0", oval(2000, 1000), origin);
    let oo_touch = make(&mut doc, "OOT", oval(2000, 1000), p(2000, 0));
    let oo_gap = make(&mut doc, "OOG", oval(2000, 1000), p(2001, 0));
    assert!(pads_touch(&ho0, &ho0.pads[0], &oo_touch, &oo_touch.pads[0]));
    assert!(!pads_touch(&ho0, &ho0.pads[0], &oo_gap, &oo_gap.pads[0]));
}

#[test]
fn shape_boundary_tolerance_in_solver_for_each_pad_shape() {
    let cases = [
        (circle(1000), 600i64),
        (oval(2000, 1000), 1100),
        (oval(1000, 2000), 600),
        (rect(2000, 1000), 1100),
    ];
    for (idx, (shape, touch_x)) in cases.into_iter().enumerate() {
        for gap in [0i64, 1] {
            let mut doc = DesignDocument::new(format!("ShapeCase{idx}_{gap}"));
            let n = doc.ensure_net("N");
            let pad1 = smd_pad(&mut doc, "1", p(0, 0), shape, Layer::TopCopper, Some(n));
            place_fp(&mut doc, "U1", p(0, 0), 0.0, BoardSide::Front, vec![pad1]);
            let pad2 = smd_pad(
                &mut doc,
                "1",
                p(0, 0),
                circle(1000),
                Layer::TopCopper,
                Some(n),
            );
            place_fp(
                &mut doc,
                "U2",
                p(10000, 0),
                0.0,
                BoardSide::Front,
                vec![pad2],
            );
            let end_x = touch_x + gap;
            add_track(
                &mut doc,
                Some(n),
                Layer::TopCopper,
                p(10000, 0),
                p(end_x, 0),
                200,
            );
            let conn = solve_board_connectivity(&doc);
            if gap == 0 {
                assert!(
                    conn.opens.is_empty(),
                    "shape idx {idx}: expected connected at exact boundary: {:#?}",
                    conn.opens
                );
                assert!(
                    conn.dangling_tracks.is_empty(),
                    "shape idx {idx}: dangling: {:?}",
                    conn.dangling_tracks
                );
                assert_eq!(conn.islands.len(), 1, "shape idx {idx}");
                assert!(conn.isolated_copper.is_empty());
            } else {
                assert_eq!(
                    conn.opens.len(),
                    1,
                    "shape idx {idx}: expected open 1nm outside: {:#?}",
                    conn.opens
                );
                assert_eq!(conn.dangling_tracks.len(), 1, "shape idx {idx}");
                assert_eq!(conn.dangling_tracks[0].endpoint, p(end_x, 0));
                assert!(conn.isolated_copper.is_empty());
            }
        }
    }
}

#[test]
fn rotated_and_back_side_footprints_connect_in_solver() {
    // 90-degree rotated pad at world (20mm, 6mm).
    let mut doc = DesignDocument::new("Rot90Solver");
    let n = doc.ensure_net("N");
    let p1 = smd_pad(
        &mut doc,
        "1",
        p(4 * MM, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    let p1_id = p1.id;
    let f1 = place_fp(
        &mut doc,
        "J5",
        p(20 * MM, 10 * MM),
        90.0,
        BoardSide::Front,
        vec![p1],
    );
    let p2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    let f2 = place_fp(
        &mut doc,
        "J6",
        p(20 * MM, 2 * MM),
        0.0,
        BoardSide::Front,
        vec![p2],
    );
    add_track(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        p(20 * MM, 6 * MM),
        p(20 * MM, 2 * MM),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.shorts.is_empty());
    assert!(conn.dangling_tracks.is_empty());
    assert!(conn.isolated_copper.is_empty());
    assert_eq!(conn.islands.len(), 1);
    assert_eq!(conn.islands[0].location, p(20 * MM, 6 * MM));
    assert!(conn.islands[0].objects.contains(&pad_ref(&f1, &f1.pads[0])));
    assert!(conn.islands[0].objects.contains(&pad_ref(&f2, &f2.pads[0])));
    assert!(conn.islands[0].objects.iter().any(|o| matches!(
        o,
        CopperObjectRef::Pad { footprint_id, pad_id, .. }
            if *footprint_id == f1.id && *pad_id == p1_id
    )));

    // 45-degree rotated pad at rounded world (22_828_427, 7_171_573).
    let mut doc45 = DesignDocument::new("Rot45Solver");
    let m = doc45.ensure_net("M");
    let q1 = smd_pad(
        &mut doc45,
        "1",
        p(4 * MM, 0),
        circle(1000),
        Layer::TopCopper,
        Some(m),
    );
    let g1 = place_fp(
        &mut doc45,
        "U45",
        p(20 * MM, 10 * MM),
        45.0,
        BoardSide::Front,
        vec![q1],
    );
    let q2 = smd_pad(
        &mut doc45,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(m),
    );
    let g2 = place_fp(
        &mut doc45,
        "U2",
        p(24 * MM, 7 * MM),
        0.0,
        BoardSide::Front,
        vec![q2],
    );
    add_track(
        &mut doc45,
        Some(m),
        Layer::TopCopper,
        p(22_828_427, 7_171_573),
        p(24 * MM, 7 * MM),
        200,
    );
    let conn45 = solve_board_connectivity(&doc45);
    assert!(conn45.opens.is_empty(), "opens: {:#?}", conn45.opens);
    assert!(conn45.shorts.is_empty());
    assert!(conn45.dangling_tracks.is_empty());
    assert!(conn45.isolated_copper.is_empty());
    assert_eq!(conn45.islands.len(), 1);
    assert_eq!(conn45.islands[0].location, p(22_828_427, 7_171_573));
    assert!(conn45.islands[0]
        .objects
        .contains(&pad_ref(&g1, &g1.pads[0])));
    assert!(conn45.islands[0]
        .objects
        .contains(&pad_ref(&g2, &g2.pads[0])));
}

#[test]
fn zone_polygon_edge_and_corner_touch_connects_all_objects() {
    let a = rect_poly(0, 0, 1000, 1000);
    let b = rect_poly(1000, 0, 2000, 1000);
    let c = rect_poly(2000, 1000, 3000, 2000);
    let gap = rect_poly(1001, 0, 2000, 1000);
    assert!(polygons_intersect(&a, &b), "shared edge must intersect");
    assert!(polygons_intersect(&b, &c), "shared corner must intersect");
    assert!(!polygons_intersect(&a, &gap), "1nm gap must not intersect");
    assert!(polygons_contact_point(&a, &b).is_some());
    assert!(polygons_contact_point(&b, &c) == Some(p(2000, 1000)));

    let mut doc = DesignDocument::new("ZoneTouch");
    let n = doc.ensure_net("N");
    let z1 = add_zone(&mut doc, Some(n), Layer::TopCopper, vec![a]);
    let z2 = add_zone(&mut doc, Some(n), Layer::TopCopper, vec![b]);
    let z3 = add_zone(&mut doc, Some(n), Layer::TopCopper, vec![c]);
    let pad1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    let pad2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    let pad3 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(
        &mut doc,
        "U1",
        p(500, 500),
        0.0,
        BoardSide::Front,
        vec![pad1],
    );
    place_fp(
        &mut doc,
        "U2",
        p(1500, 500),
        0.0,
        BoardSide::Front,
        vec![pad2],
    );
    place_fp(
        &mut doc,
        "U3",
        p(2500, 1500),
        0.0,
        BoardSide::Front,
        vec![pad3],
    );

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty(), "shorts: {:?}", conn.shorts);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.dangling_tracks.is_empty());
    assert!(conn.isolated_copper.is_empty());
    assert_eq!(conn.islands.len(), 1, "islands: {:#?}", conn.islands);
    let island = &conn.islands[0];
    assert!(island.objects.contains(&CopperObjectRef::Zone(z1)));
    assert!(island.objects.contains(&CopperObjectRef::Zone(z2)));
    assert!(island.objects.contains(&CopperObjectRef::Zone(z3)));
    assert_eq!(
        island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper]
    );
}

#[test]
fn split_zone_polygons_are_separate_islands() {
    let mut doc = DesignDocument::new("ZoneSplit");
    let n = doc.ensure_net("N");
    let poly1 = rect_poly(0, 0, 1000, 1000);
    let poly2 = rect_poly(2000, 0, 3000, 1000);
    let zid = add_zone(&mut doc, Some(n), Layer::TopCopper, vec![poly1, poly2]);
    let pad1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    let pad2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(200),
        Layer::TopCopper,
        Some(n),
    );
    let pad1_id = pad1.id;
    let pad2_id = pad2.id;
    let f1 = place_fp(
        &mut doc,
        "U1",
        p(500, 500),
        0.0,
        BoardSide::Front,
        vec![pad1],
    );
    let f2 = place_fp(
        &mut doc,
        "U2",
        p(2500, 500),
        0.0,
        BoardSide::Front,
        vec![pad2],
    );

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty());
    assert!(conn.isolated_copper.is_empty());
    assert!(conn.dangling_tracks.is_empty());
    assert_eq!(conn.islands.len(), 2, "islands: {:#?}", conn.islands);
    assert_eq!(conn.opens.len(), 1, "opens: {:#?}", conn.opens);
    let open = &conn.opens[0];
    assert_eq!(open.net_id, n);
    assert_eq!(open.from_footprint, f1.id);
    assert_eq!(open.from_pad, pad1_id);
    assert_eq!(open.from_pos, p(500, 500));
    assert_eq!(open.to_footprint, f2.id);
    assert_eq!(open.to_pad, pad2_id);
    assert_eq!(open.to_pos, p(2500, 500));
    // Both islands reference the same zone id, one per filled polygon.
    assert_eq!(
        conn.islands
            .iter()
            .filter(|i| i.objects.contains(&CopperObjectRef::Zone(zid)))
            .count(),
        2
    );
}

#[test]
fn zone_track_via_pad_and_zone_boundary_tolerance() {
    let mut doc = DesignDocument::new("ZoneBoundary");
    let zone = rect_poly(0, 0, 1000, 1000);

    // Track with half-width 500: centerline at y=1500 just touches y=1000.
    assert!(capsule_touches_polygon(
        p(200, 1500),
        p(800, 1500),
        500,
        &zone
    ));
    assert!(!capsule_touches_polygon(
        p(200, 1501),
        p(800, 1501),
        500,
        &zone
    ));
    // Track endpoint tangent to right edge: center at x=1100, half-width 100.
    assert!(capsule_touches_polygon(
        p(1200, 500),
        p(1100, 500),
        100,
        &zone
    ));
    assert!(!capsule_touches_polygon(
        p(1200, 500),
        p(1101, 500),
        100,
        &zone
    ));

    // Via (radius 500) touching edge at (1500, 500) and corner via 300-400-500.
    assert!(capsule_touches_polygon(
        p(1500, 500),
        p(1500, 500),
        500,
        &zone
    ));
    assert!(!capsule_touches_polygon(
        p(1501, 500),
        p(1501, 500),
        500,
        &zone
    ));
    assert!(capsule_touches_polygon(
        p(1300, 1400),
        p(1300, 1400),
        500,
        &zone
    ));
    assert!(!capsule_touches_polygon(
        p(1302, 1400),
        p(1302, 1400),
        500,
        &zone
    ));

    // Circle pad diameter 1000 at edge/corner tangency.
    let cpad = smd_pad(
        &mut doc,
        "1",
        p(1500, 500),
        circle(1000),
        Layer::TopCopper,
        None,
    );
    let cfp = place_fp(&mut doc, "C1", p(0, 0), 0.0, BoardSide::Front, vec![cpad]);
    assert!(pad_touches_polygon(&cfp, &cfp.pads[0], &zone));
    let cpad_out = smd_pad(
        &mut doc,
        "1",
        p(1501, 500),
        circle(1000),
        Layer::TopCopper,
        None,
    );
    let cfp_out = place_fp(
        &mut doc,
        "C2",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![cpad_out],
    );
    assert!(!pad_touches_polygon(&cfp_out, &cfp_out.pads[0], &zone));

    // Rect pad width/height 1000 at edge tangency: center x=1500 left edge x=1000.
    let rpad = smd_pad(
        &mut doc,
        "1",
        p(1500, 500),
        rect(1000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp = place_fp(&mut doc, "R1", p(0, 0), 0.0, BoardSide::Front, vec![rpad]);
    assert!(pad_touches_polygon(&rfp, &rfp.pads[0], &zone));
    let rpad_out = smd_pad(
        &mut doc,
        "1",
        p(1501, 500),
        rect(1000, 1000),
        Layer::TopCopper,
        None,
    );
    let rfp_out = place_fp(
        &mut doc,
        "R2",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![rpad_out],
    );
    assert!(!pad_touches_polygon(&rfp_out, &rfp_out.pads[0], &zone));

    // Pad vs pad for completeness (circle vs rect tangent).
    assert!(pads_touch(&cfp, &cfp.pads[0], &rfp, &rfp.pads[0]));
    let far = smd_pad(
        &mut doc,
        "1",
        p(3000, 500),
        circle(1000),
        Layer::TopCopper,
        None,
    );
    let far_fp = place_fp(&mut doc, "C3", p(0, 0), 0.0, BoardSide::Front, vec![far]);
    assert!(!pads_touch(&cfp, &cfp.pads[0], &far_fp, &far_fp.pads[0]));
}

#[test]
fn zone_connects_track_via_and_pad_in_solver() {
    let mut doc = DesignDocument::new("ZoneConnect");
    let n = doc.ensure_net("N");
    let zone = add_zone(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        vec![rect_poly(0, 0, 10000, 10000)],
    );
    // Pad inside zone.
    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(
        &mut doc,
        "U1",
        p(1000, 1000),
        0.0,
        BoardSide::Front,
        vec![p1],
    );
    // Track tangent to right edge at x=10000; far endpoint lands on U2 pad.
    let p2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(
        &mut doc,
        "U2",
        p(12000, 5000),
        0.0,
        BoardSide::Front,
        vec![p2],
    );
    let tr = add_track(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        p(12000, 5000),
        p(10100, 5000),
        200,
    );
    // Via tangent to bottom edge at y=10000 (center y=10500, radius 500), with a
    // top pad on the via.
    let via = add_via(
        &mut doc,
        Some(n),
        p(5000, 10500),
        300,
        1000,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let p3 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n),
    );
    place_fp(
        &mut doc,
        "U3",
        p(5000, 10500),
        0.0,
        BoardSide::Front,
        vec![p3],
    );
    // Pad directly tangent to right edge at x=10000.
    let p4 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    let f4 = place_fp(
        &mut doc,
        "U4",
        p(10500, 2000),
        0.0,
        BoardSide::Front,
        vec![p4],
    );

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty(), "shorts: {:?}", conn.shorts);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(
        conn.isolated_copper.is_empty(),
        "isolated: {:?}",
        conn.isolated_copper
    );
    assert_eq!(conn.islands.len(), 1, "islands: {:#?}", conn.islands);
    let island = &conn.islands[0];
    assert!(island.objects.contains(&CopperObjectRef::Zone(zone)));
    assert!(island.objects.contains(&CopperObjectRef::Track(tr)));
    assert!(island.objects.contains(&CopperObjectRef::Via(via)));
    assert!(island.objects.contains(&pad_ref(&f4, &f4.pads[0])));
}

#[test]
fn inactive_layer_tracks_zones_and_pads_are_ignored_on_two_layer_stackup() {
    let mut doc = DesignDocument::new("Inactive");
    let n = doc.ensure_net("N");
    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(n),
    );
    let p2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(n),
    );
    let p1_id = p1.id;
    let p2_id = p2.id;
    place_fp(&mut doc, "U1", p(0, 0), 0.0, BoardSide::Front, vec![p1]);
    place_fp(&mut doc, "U2", p(10000, 0), 0.0, BoardSide::Front, vec![p2]);

    let inner_track = add_track(
        &mut doc,
        Some(n),
        Layer::InnerCopper1,
        p(0, 0),
        p(10000, 0),
        200,
    );
    let silk_track = add_track(
        &mut doc,
        Some(n),
        Layer::TopSilkscreen,
        p(0, 0),
        p(10000, 0),
        200,
    );
    let inner_zone = add_zone(
        &mut doc,
        Some(n),
        Layer::InnerCopper1,
        vec![rect_poly(-1000, -1000, 11000, 1000)],
    );
    let inner_pad = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::InnerCopper1,
        Some(n),
    );
    let inner_pad_id = inner_pad.id;
    let inner_fp = place_fp(
        &mut doc,
        "U3",
        p(5000, 0),
        0.0,
        BoardSide::Front,
        vec![inner_pad],
    );

    let conn = solve_board_connectivity(&doc);
    assert!(conn.shorts.is_empty());
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(
        conn.isolated_copper.is_empty(),
        "isolated: {:?}",
        conn.isolated_copper
    );
    assert_eq!(conn.islands.len(), 2, "islands: {:#?}", conn.islands);
    assert_eq!(conn.opens.len(), 1);
    assert_eq!(conn.opens[0].from_pad, p1_id);
    assert_eq!(conn.opens[0].to_pad, p2_id);
    for island in &conn.islands {
        assert!(!island.layers.contains(&Layer::InnerCopper1));
        assert!(!island.layers.contains(&Layer::TopSilkscreen));
        assert!(!island
            .objects
            .contains(&CopperObjectRef::Track(inner_track)));
        assert!(!island.objects.contains(&CopperObjectRef::Track(silk_track)));
        assert!(!island.objects.contains(&CopperObjectRef::Zone(inner_zone)));
        assert!(!island.objects.iter().any(|o| matches!(
            o,
            CopperObjectRef::Pad { footprint_id, pad_id, .. }
                if *footprint_id == inner_fp.id && *pad_id == inner_pad_id
        )));
    }
}

#[test]
fn four_layer_stackup_activates_inner_copper_layers() {
    let mut doc = DesignDocument::new("InnerFourLayer");
    doc.board.stackup = Stackup::four_layer_fr4();
    let n = doc.ensure_net("N");
    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::InnerCopper1,
        Some(n),
    );
    let p2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::InnerCopper1,
        Some(n),
    );
    place_fp(&mut doc, "U1", p(0, 0), 0.0, BoardSide::Front, vec![p1]);
    place_fp(&mut doc, "U2", p(10000, 0), 0.0, BoardSide::Front, vec![p2]);
    add_track(
        &mut doc,
        Some(n),
        Layer::InnerCopper1,
        p(0, 0),
        p(10000, 0),
        200,
    );
    add_zone(
        &mut doc,
        Some(n),
        Layer::InnerCopper2,
        vec![rect_poly(4000, 0, 6000, 1000)],
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.shorts.is_empty());
    assert_eq!(conn.islands.len(), 2, "islands: {:#?}", conn.islands);
    assert!(conn
        .isolated_copper
        .iter()
        .any(|i| i.layers == vec![Layer::InnerCopper2]));
}

#[test]
fn through_hole_pad_spans_all_active_layers() {
    // Two-layer: TH pad connects a BottomCopper track to an SMD Bottom pad.
    let mut doc = DesignDocument::new("THTwo");
    let n = doc.ensure_net("N");
    let th = th_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    let th_fp = place_fp(&mut doc, "J1", p(0, 0), 0.0, BoardSide::Front, vec![th]);
    let smd = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::BottomCopper,
        Some(n),
    );
    let smd_fp = place_fp(&mut doc, "U1", p(5000, 0), 0.0, BoardSide::Front, vec![smd]);
    add_track(
        &mut doc,
        Some(n),
        Layer::BottomCopper,
        p(0, 0),
        p(5000, 0),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.shorts.is_empty());
    assert!(conn.dangling_tracks.is_empty());
    assert!(conn.isolated_copper.is_empty());
    assert_eq!(conn.islands.len(), 1);
    assert_eq!(
        conn.islands[0].layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert!(conn.islands[0]
        .objects
        .contains(&pad_ref(&th_fp, &th_fp.pads[0])));
    assert!(conn.islands[0]
        .objects
        .contains(&pad_ref(&smd_fp, &smd_fp.pads[0])));

    // Four-layer: TH pad spans Top, Inner1, Inner2, Bottom and ties one SMD pad
    // per active copper layer.
    let mut doc4 = DesignDocument::new("THFour");
    doc4.board.stackup = Stackup::four_layer_fr4();
    let m = doc4.ensure_net("M");
    let th = th_pad(
        &mut doc4,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(m),
    );
    let th_fp4 = place_fp(&mut doc4, "J1", p(0, 0), 0.0, BoardSide::Front, vec![th]);
    let mut active_pad_refs = Vec::new();
    for (i, layer) in [
        Layer::TopCopper,
        Layer::InnerCopper1,
        Layer::InnerCopper2,
        Layer::BottomCopper,
    ]
    .into_iter()
    .enumerate()
    {
        let pad = smd_pad(&mut doc4, "1", p(0, 0), circle(400), layer, Some(m));
        let fp = place_fp(
            &mut doc4,
            &format!("U{i}"),
            p(2000, 0),
            0.0,
            BoardSide::Front,
            vec![pad],
        );
        active_pad_refs.push(pad_ref(&fp, &fp.pads[0]));
        add_track(&mut doc4, Some(m), layer, p(0, 0), p(2000, 0), 200);
    }
    let conn4 = solve_board_connectivity(&doc4);
    assert!(conn4.opens.is_empty(), "opens: {:#?}", conn4.opens);
    assert!(conn4.shorts.is_empty());
    assert!(
        conn4.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn4.dangling_tracks
    );
    assert!(conn4.isolated_copper.is_empty());
    assert_eq!(conn4.islands.len(), 1, "islands: {:#?}", conn4.islands);
    assert_eq!(
        conn4.islands[0].layers.iter().copied().collect::<Vec<_>>(),
        vec![
            Layer::TopCopper,
            Layer::InnerCopper1,
            Layer::InnerCopper2,
            Layer::BottomCopper
        ]
    );
    assert!(conn4.islands[0]
        .objects
        .contains(&pad_ref(&th_fp4, &th_fp4.pads[0])));
    for r in &active_pad_refs {
        assert!(conn4.islands[0].objects.contains(r));
    }
}

#[test]
fn via_span_and_blind_via_layering() {
    // Two-layer Top-to-Bottom via connects F.Cu and B.Cu pads.
    let mut doc = DesignDocument::new("ViaTwo");
    let a = doc.ensure_net("A");
    let top = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(a),
    );
    let bot = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::BottomCopper,
        Some(a),
    );
    let ft = place_fp(&mut doc, "T", p(0, 0), 0.0, BoardSide::Front, vec![top]);
    let fb = place_fp(&mut doc, "B", p(0, 0), 0.0, BoardSide::Back, vec![bot]);
    let via = add_via(
        &mut doc,
        Some(a),
        p(0, 0),
        300,
        600,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.shorts.is_empty());
    assert!(conn.isolated_copper.is_empty());
    assert_eq!(conn.islands.len(), 1);
    assert_eq!(
        conn.islands[0].layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper, Layer::BottomCopper]
    );
    assert!(conn.islands[0].objects.contains(&CopperObjectRef::Via(via)));
    assert!(conn.islands[0].objects.contains(&pad_ref(&ft, &ft.pads[0])));
    assert!(conn.islands[0].objects.contains(&pad_ref(&fb, &fb.pads[0])));

    // Four-layer blind via Top -> Inner1 spans only those active layers.
    let mut doc4 = DesignDocument::new("BlindVia");
    doc4.board.stackup = Stackup::four_layer_fr4();
    let b = doc4.ensure_net("B");
    let pad_top = smd_pad(
        &mut doc4,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(b),
    );
    let pad_in1 = smd_pad(
        &mut doc4,
        "1",
        p(0, 0),
        circle(1000),
        Layer::InnerCopper1,
        Some(b),
    );
    let pad_in2 = smd_pad(
        &mut doc4,
        "1",
        p(0, 0),
        circle(1000),
        Layer::InnerCopper2,
        Some(b),
    );
    let pad_bot = smd_pad(
        &mut doc4,
        "1",
        p(0, 0),
        circle(1000),
        Layer::BottomCopper,
        Some(b),
    );
    let f_top = place_fp(
        &mut doc4,
        "T",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad_top],
    );
    let f_in1 = place_fp(
        &mut doc4,
        "I1",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad_in1],
    );
    let f_in2 = place_fp(
        &mut doc4,
        "I2",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad_in2],
    );
    let f_bot = place_fp(
        &mut doc4,
        "B",
        p(0, 0),
        0.0,
        BoardSide::Front,
        vec![pad_bot],
    );
    let blind = add_via(
        &mut doc4,
        Some(b),
        p(0, 0),
        200,
        600,
        Layer::TopCopper,
        Layer::InnerCopper1,
    );
    assert!(via_spans_layer(&doc4.board.vias[&blind], Layer::TopCopper));
    assert!(via_spans_layer(
        &doc4.board.vias[&blind],
        Layer::InnerCopper1
    ));
    assert!(!via_spans_layer(
        &doc4.board.vias[&blind],
        Layer::InnerCopper2
    ));
    assert!(!via_spans_layer(
        &doc4.board.vias[&blind],
        Layer::BottomCopper
    ));
    let conn4 = solve_board_connectivity(&doc4);
    assert!(conn4.shorts.is_empty());
    assert!(conn4.isolated_copper.is_empty());
    assert_eq!(conn4.islands.len(), 3, "islands: {:#?}", conn4.islands);
    assert_eq!(conn4.opens.len(), 2, "opens: {:#?}", conn4.opens);
    let via_island = island_with(&conn4, &CopperObjectRef::Via(blind));
    assert_eq!(
        via_island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper, Layer::InnerCopper1]
    );
    assert!(via_island
        .objects
        .contains(&pad_ref(&f_top, &f_top.pads[0])));
    assert!(via_island
        .objects
        .contains(&pad_ref(&f_in1, &f_in1.pads[0])));
    assert!(!via_island
        .objects
        .contains(&pad_ref(&f_in2, &f_in2.pads[0])));
    assert!(!via_island
        .objects
        .contains(&pad_ref(&f_bot, &f_bot.pads[0])));

    // Four-layer through via Top -> Bottom spans all active layers.
    let mut doc4b = DesignDocument::new("ThroughViaFour");
    doc4b.board.stackup = Stackup::four_layer_fr4();
    let c = doc4b.ensure_net("C");
    let mut pad_refs = Vec::new();
    for (i, layer) in [
        Layer::TopCopper,
        Layer::InnerCopper1,
        Layer::InnerCopper2,
        Layer::BottomCopper,
    ]
    .into_iter()
    .enumerate()
    {
        let pad = smd_pad(&mut doc4b, "1", p(0, 0), circle(1000), layer, Some(c));
        let fp = place_fp(
            &mut doc4b,
            &format!("F{i}"),
            p(0, 0),
            0.0,
            BoardSide::Front,
            vec![pad],
        );
        pad_refs.push(pad_ref(&fp, &fp.pads[0]));
    }
    add_via(
        &mut doc4b,
        Some(c),
        p(0, 0),
        300,
        600,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    let conn4b = solve_board_connectivity(&doc4b);
    assert!(conn4b.opens.is_empty(), "opens: {:#?}", conn4b.opens);
    assert!(conn4b.shorts.is_empty());
    assert_eq!(conn4b.islands.len(), 1);
    assert_eq!(
        conn4b.islands[0].layers.iter().copied().collect::<Vec<_>>(),
        vec![
            Layer::TopCopper,
            Layer::InnerCopper1,
            Layer::InnerCopper2,
            Layer::BottomCopper
        ]
    );
    for r in &pad_refs {
        assert!(conn4b.islands[0].objects.contains(r));
    }
}

#[test]
fn smd_pad_only_on_its_active_layer_and_npth_ignored() {
    let mut doc = DesignDocument::new("SmdLayer");
    let n = doc.ensure_net("N");
    let top = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(n),
    );
    let top_fp = place_fp(&mut doc, "U1", p(0, 0), 0.0, BoardSide::Front, vec![top]);
    let tr = add_track(
        &mut doc,
        Some(n),
        Layer::BottomCopper,
        p(0, 0),
        p(5000, 0),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty());
    assert!(conn.shorts.is_empty());
    assert_eq!(
        conn.dangling_tracks.len(),
        2,
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert_eq!(conn.isolated_copper.len(), 1);
    assert_eq!(
        conn.isolated_copper[0].objects,
        vec![CopperObjectRef::Track(tr)]
    );
    let pad_island = island_with(&conn, &pad_ref(&top_fp, &top_fp.pads[0]));
    assert_eq!(
        pad_island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::TopCopper]
    );
    let track_island = island_with(&conn, &CopperObjectRef::Track(tr));
    assert_eq!(
        track_island.layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::BottomCopper]
    );
    assert_eq!(conn.islands.len(), 2);

    // NpTh pad has no copper and is ignored.
    let mut doc_np = DesignDocument::new("Npth");
    let m = doc_np.ensure_net("M");
    let np = npth_pad(
        &mut doc_np,
        "1",
        p(0, 0),
        circle(1000),
        Layer::TopCopper,
        Some(m),
    );
    let np_id = np.id;
    let np_fp = place_fp(&mut doc_np, "H1", p(0, 0), 0.0, BoardSide::Front, vec![np]);
    let smd = smd_pad(
        &mut doc_np,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(m),
    );
    let smd_fp = place_fp(
        &mut doc_np,
        "U1",
        p(3000, 0),
        0.0,
        BoardSide::Front,
        vec![smd],
    );
    add_track(
        &mut doc_np,
        Some(m),
        Layer::TopCopper,
        p(0, 0),
        p(3000, 0),
        200,
    );
    let conn_np = solve_board_connectivity(&doc_np);
    assert!(conn_np.opens.is_empty());
    assert!(conn_np.shorts.is_empty());
    assert_eq!(conn_np.islands.len(), 1, "islands: {:#?}", conn_np.islands);
    assert_eq!(conn_np.islands[0].objects.len(), 2);
    assert!(conn_np.islands[0]
        .objects
        .contains(&pad_ref(&smd_fp, &smd_fp.pads[0])));
    assert!(!conn_np.islands[0].objects.iter().any(|o| matches!(
        o,
        CopperObjectRef::Pad { footprint_id, pad_id, .. }
            if *footprint_id == np_fp.id && *pad_id == np_id
    )));
    assert_eq!(conn_np.dangling_tracks.len(), 1);
    assert_eq!(conn_np.dangling_tracks[0].endpoint, p(0, 0));
    assert!(conn_np.isolated_copper.is_empty());

    // Pure pad-layer predicates.
    let pad_np = &np_fp.pads[0];
    assert!(!pad_spans_layer(pad_np, Layer::TopCopper));
    assert!(!pad_spans_layer(pad_np, Layer::BottomCopper));
    let pad_th = &np_fp_pad_th(&mut doc_np, m);
    assert!(pad_spans_layer(pad_th, Layer::TopCopper));
    assert!(pad_spans_layer(pad_th, Layer::InnerCopper2));
    assert!(!pad_spans_layer(pad_th, Layer::TopSilkscreen));
}

fn np_fp_pad_th(doc: &mut DesignDocument, net: NetId) -> PadDef {
    th_pad(doc, "2", p(0, 0), circle(1000), Layer::TopCopper, Some(net))
}

#[test]
fn back_side_smd_pad_uses_bottom_copper_and_mirrors_position() {
    let mut doc = DesignDocument::new("BackSmd");
    let n = doc.ensure_net("N");
    let p1 = smd_pad(
        &mut doc,
        "1",
        p(4 * MM, 0),
        circle(1000),
        Layer::BottomCopper,
        Some(n),
    );
    let f1 = place_fp(
        &mut doc,
        "U1",
        p(20 * MM, 10 * MM),
        0.0,
        BoardSide::Back,
        vec![p1],
    );
    let p2 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(1000),
        Layer::BottomCopper,
        Some(n),
    );
    let f2 = place_fp(
        &mut doc,
        "U2",
        p(12 * MM, 10 * MM),
        0.0,
        BoardSide::Front,
        vec![p2],
    );
    add_track(
        &mut doc,
        Some(n),
        Layer::BottomCopper,
        p(16 * MM, 10 * MM),
        p(12 * MM, 10 * MM),
        200,
    );
    let conn = solve_board_connectivity(&doc);
    assert!(conn.opens.is_empty(), "opens: {:#?}", conn.opens);
    assert!(conn.shorts.is_empty());
    assert!(
        conn.dangling_tracks.is_empty(),
        "dangling: {:?}",
        conn.dangling_tracks
    );
    assert!(conn.isolated_copper.is_empty());
    assert_eq!(conn.islands.len(), 1);
    assert_eq!(conn.islands[0].location, p(16 * MM, 10 * MM));
    assert_eq!(
        conn.islands[0].layers.iter().copied().collect::<Vec<_>>(),
        vec![Layer::BottomCopper]
    );
    assert!(conn.islands[0].objects.contains(&pad_ref(&f1, &f1.pads[0])));
    assert!(conn.islands[0].objects.contains(&pad_ref(&f2, &f2.pads[0])));
}

#[test]
fn three_pads_on_three_islands_give_two_opens_in_prim_order() {
    let mut doc = DesignDocument::new("ThreeOpens");
    let n = doc.ensure_net("N");

    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(n),
    );
    let p2 = smd_pad(
        &mut doc,
        "2",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(n),
    );
    let p3 = smd_pad(
        &mut doc,
        "3",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(n),
    );
    let p1_id = p1.id;
    let p2_id = p2.id;
    let p3_id = p3.id;
    let f1 = place_fp(&mut doc, "R1", p(0, 0), 0.0, BoardSide::Front, vec![p1]);
    let f2 = place_fp(
        &mut doc,
        "R2",
        p(10_000, 0),
        0.0,
        BoardSide::Front,
        vec![p2],
    );
    let f3 = place_fp(
        &mut doc,
        "R3",
        p(20_000, 0),
        0.0,
        BoardSide::Front,
        vec![p3],
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.opens.len(), 2, "opens: {:#?}", conn.opens);
    assert_eq!(conn.islands.len(), 3);
    assert!(conn.shorts.is_empty());
    assert!(conn.dangling_tracks.is_empty());
    assert!(conn.isolated_copper.is_empty());

    let o1 = &conn.opens[0];
    assert_eq!(o1.net_id, n);
    assert_eq!((o1.from_footprint, o1.from_pad), (f1.id, p1_id));
    assert_eq!((o1.to_footprint, o1.to_pad), (f2.id, p2_id));
    assert_eq!(o1.from_pos, p(0, 0));
    assert_eq!(o1.to_pos, p(10_000, 0));

    let o2 = &conn.opens[1];
    assert_eq!((o2.from_footprint, o2.from_pad), (f2.id, p2_id));
    assert_eq!((o2.to_footprint, o2.to_pad), (f3.id, p3_id));
    assert_eq!(o2.from_pos, p(10_000, 0));
    assert_eq!(o2.to_pos, p(20_000, 0));
}

#[test]
fn prim_tie_break_is_deterministic_by_pad_footprint_id() {
    // A at origin; B and C are exactly 1000nm from A, and B-C is 800000 nm^2
    // (shorter than A-B/A-C). Tie between A->B and A->C must pick B (lower id).
    let mut doc = DesignDocument::new("TieBreak");
    let n = doc.ensure_net("N");
    let pa = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n),
    );
    let pb = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n),
    );
    let pc = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(400),
        Layer::TopCopper,
        Some(n),
    );
    let pa_id = pa.id;
    let pb_id = pb.id;
    let pc_id = pc.id;
    let fa = place_fp(&mut doc, "A", p(0, 0), 0.0, BoardSide::Front, vec![pa]);
    let fb = place_fp(&mut doc, "B", p(1000, 0), 0.0, BoardSide::Front, vec![pb]);
    let fc = place_fp(&mut doc, "C", p(600, 800), 0.0, BoardSide::Front, vec![pc]);

    let conn = solve_board_connectivity(&doc);
    assert_eq!(conn.opens.len(), 2, "opens: {:#?}", conn.opens);
    assert_eq!(
        (conn.opens[0].from_footprint, conn.opens[0].from_pad),
        (fa.id, pa_id)
    );
    assert_eq!(
        (conn.opens[0].to_footprint, conn.opens[0].to_pad),
        (fb.id, pb_id)
    );
    assert_eq!(
        (conn.opens[1].from_footprint, conn.opens[1].from_pad),
        (fb.id, pb_id)
    );
    assert_eq!(
        (conn.opens[1].to_footprint, conn.opens[1].to_pad),
        (fc.id, pc_id)
    );
}

#[test]
fn solve_is_deterministic_across_repeated_and_cloned_solves() {
    let mut doc = DesignDocument::new("Determinism");
    let a = doc.ensure_net("A");
    let b = doc.ensure_net("B");
    let c = doc.ensure_net("C");

    let p1 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(600),
        Layer::TopCopper,
        Some(a),
    );
    let p2 = smd_pad(
        &mut doc,
        "2",
        p(0, 0),
        circle(600),
        Layer::TopCopper,
        Some(a),
    );
    let p3 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(600),
        Layer::TopCopper,
        Some(b),
    );
    let p4 = smd_pad(
        &mut doc,
        "1",
        p(0, 0),
        circle(600),
        Layer::TopCopper,
        Some(c),
    );
    let p5 = smd_pad(
        &mut doc,
        "2",
        p(0, 0),
        circle(600),
        Layer::TopCopper,
        Some(c),
    );
    place_fp(&mut doc, "R1", p(0, 0), 0.0, BoardSide::Front, vec![p1]);
    place_fp(
        &mut doc,
        "R2",
        p(10_000, 0),
        0.0,
        BoardSide::Front,
        vec![p2],
    );
    place_fp(
        &mut doc,
        "R3",
        p(5_000, -5_000),
        0.0,
        BoardSide::Front,
        vec![p3],
    );
    place_fp(
        &mut doc,
        "R4",
        p(5_000, 5_000),
        0.0,
        BoardSide::Front,
        vec![p4],
    );
    place_fp(
        &mut doc,
        "R5",
        p(100_000, 0),
        0.0,
        BoardSide::Front,
        vec![p5],
    );

    // Track A runs through a crossing track B, and a floating zone + track add
    // deterministic isolated entries.
    add_track(
        &mut doc,
        Some(a),
        Layer::TopCopper,
        p(0, 0),
        p(10_000, 0),
        200,
    );
    add_track(
        &mut doc,
        Some(b),
        Layer::TopCopper,
        p(5_000, -5_000),
        p(5_000, 5_000),
        200,
    );
    add_zone(
        &mut doc,
        Some(c),
        Layer::TopCopper,
        vec![rect_poly(20_000, 20_000, 21_000, 21_000)],
    );
    add_via(
        &mut doc,
        Some(c),
        p(30_000, 30_000),
        300,
        600,
        Layer::TopCopper,
        Layer::BottomCopper,
    );
    add_track(
        &mut doc,
        Some(a),
        Layer::BottomCopper,
        p(40_000, 0),
        p(41_000, 0),
        200,
    );

    let c1 = solve_board_connectivity(&doc);
    let c2 = solve_board_connectivity(&doc);
    let c3 = solve_board_connectivity(&doc.clone());
    assert_eq!(c1, c2, "repeated solve must be identical");
    assert_eq!(
        c1, c3,
        "solve must be independent of document clone/hash order"
    );
    assert!(!c1.shorts.is_empty());
    assert!(!c1.opens.is_empty());
    assert!(!c1.isolated_copper.is_empty());
    assert!(!c1.dangling_tracks.is_empty());
}

#[test]
fn connected_floating_track_and_via_form_one_isolated_island() {
    let mut doc = DesignDocument::new("IsolatedCombo");
    let n = doc.ensure_net("N");
    let tr = add_track(
        &mut doc,
        Some(n),
        Layer::TopCopper,
        p(0, 0),
        p(1000, 0),
        200,
    );
    let via = add_via(
        &mut doc,
        Some(n),
        p(1000, 0),
        300,
        400,
        Layer::TopCopper,
        Layer::BottomCopper,
    );

    let conn = solve_board_connectivity(&doc);
    assert_eq!(
        conn.isolated_copper.len(),
        1,
        "isolated: {:#?}",
        conn.isolated_copper
    );
    let iso = &conn.isolated_copper[0];
    assert_eq!(iso.location, p(0, 0));
    assert_eq!(
        iso.objects,
        vec![CopperObjectRef::Track(tr), CopperObjectRef::Via(via)]
    );
    assert_eq!(iso.layers, vec![Layer::TopCopper, Layer::BottomCopper]);
    assert_eq!(conn.dangling_tracks.len(), 1);
    assert_eq!(conn.dangling_tracks[0].endpoint, p(0, 0));
}

#[test]
fn short_between_nets_via_floating_copper_no_net() {
    let mut doc = DesignDocument::new("ShortViaNoNet");
    let net_a = doc.ensure_net("A");
    let net_b = doc.ensure_net("B");

    let _fp_a = smd_pad(
        &mut doc,
        "A1",
        p(0, 0),
        circle(500),
        Layer::TopCopper,
        Some(net_a),
    );
    let _fp_b = smd_pad(
        &mut doc,
        "B1",
        p(2000, 0),
        circle(500),
        Layer::TopCopper,
        Some(net_b),
    );

    // Route a track from pad A to a via with no net_id, then another track to pad B.
    // The via and intermediate track have no net_id (floating copper).
    let t1 = add_track(
        &mut doc,
        Some(net_a),
        Layer::TopCopper,
        p(500, 0),
        p(1500, 0),
        200,
    );
    let via = add_via(
        &mut doc,
        None,
        p(1500, 0),
        300,
        500,
        Layer::TopCopper,
        Layer::TopCopper,
    );
    let _t2 = add_track(
        &mut doc,
        Some(net_b),
        Layer::TopCopper,
        p(2000, 0),
        p(1500, 0),
        200,
    );

    let conn = solve_board_connectivity(&doc);
    // The two nets should be reported as shorted through the floating copper.
    assert!(
        !conn.shorts.is_empty(),
        "expected a short between nets A and B via floating copper, shorts: {:#?}",
        conn.shorts
    );
    let short = &conn.shorts[0];
    assert_eq!(
        short.net_ids,
        vec![net_a, net_b],
        "short should be between nets A and B"
    );
    assert_eq!(
        short.net_names,
        vec!["A".to_string(), "B".to_string()],
        "short net names should be A and B"
    );
    // The contact location should be precise (at the via position or tangent point).
    assert!(
        short.location.x.0 >= 1400 && short.location.x.0 <= 1600,
        "short location x should be near the via: {:?}",
        short.location
    );
    assert!(
        short.location.y.0 >= -100 && short.location.y.0 <= 100,
        "short location y should be near the via: {:?}",
        short.location
    );
    // The short should reference the touching objects.
    assert!(
        short.objects.contains(&CopperObjectRef::Track(t1)),
        "short should reference track t1"
    );
    assert!(
        short.objects.contains(&CopperObjectRef::Via(via)),
        "short should reference via"
    );
}

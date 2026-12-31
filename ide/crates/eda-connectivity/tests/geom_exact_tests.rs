//! Independent exact-geometry verification for public `eda_connectivity::geom` APIs.

use eda_connectivity::geom::{
    capsule_capsule_contact_point, capsule_polygon_contact_point, capsule_touches_polygon,
    closest_point_on_segment, closest_points_segments, cross_i128, pad_world_pos, pads_touch,
    point_in_polygon, point_on_segment, point_segment_within, point_to_segment_distance_nm,
    polygon_intersects_aabb, polygons_contact_point, polygons_intersect, rotate_point_mdeg,
    segment_intersection_point, segment_to_segment_distance_nm, segment_touches_polygon,
    segments_intersect, segments_within,
};
use eda_model::{
    AngleMillideg, BoardSide, FootprintId, FootprintInstance, Layer, Nm, PadDef, PadId, PadShapeNm,
    PadTypeNm, PointNm,
};

fn pt(x: i64, y: i64) -> PointNm {
    PointNm::new(Nm(x), Nm(y))
}

fn deg(d: i32) -> AngleMillideg {
    AngleMillideg(d * 1000)
}

fn fp_at(pos: PointNm, rotation_deg: i32, side: BoardSide) -> FootprintInstance {
    FootprintInstance {
        id: FootprintId(1),
        symbol_id: None,
        ref_des: "U1".into(),
        value: "TEST".into(),
        package_name: "TEST".into(),
        pos,
        rotation_mdeg: AngleMillideg(rotation_deg * 1000),
        side,
        locked: false,
        pads: Vec::new(),
        courtyard: Vec::new(),
        silkscreen: Vec::new(),
    }
}

fn make_pad(id: u64, offset: PointNm, shape: PadShapeNm) -> PadDef {
    PadDef {
        id: PadId(id),
        number: "1".into(),
        name: "1".into(),
        offset,
        shape,
        pad_type: PadTypeNm::Smd,
        layer: Layer::TopCopper,
        net_id: None,
        pin_role: None,
    }
}

fn circle_pad(id: u64, diameter: i64) -> PadDef {
    make_pad(
        id,
        PointNm::ZERO,
        PadShapeNm::Circle {
            diameter: Nm(diameter),
        },
    )
}

fn oval_pad(id: u64, width: i64, height: i64) -> PadDef {
    make_pad(
        id,
        PointNm::ZERO,
        PadShapeNm::Oval {
            width: Nm(width),
            height: Nm(height),
        },
    )
}

fn rect_pad(id: u64, width: i64, height: i64) -> PadDef {
    make_pad(
        id,
        PointNm::ZERO,
        PadShapeNm::Rect {
            width: Nm(width),
            height: Nm(height),
        },
    )
}

fn unit_square() -> Vec<PointNm> {
    vec![pt(0, 0), pt(100, 0), pt(100, 100), pt(0, 100)]
}

#[test]
fn cross_and_point_on_segment() {
    assert_eq!(cross_i128(pt(0, 0), pt(1, 0), pt(0, 1)), 1);
    assert_eq!(cross_i128(pt(0, 0), pt(1, 0), pt(0, -1)), -1);
    assert_eq!(cross_i128(pt(0, 0), pt(1, 0), pt(2, 0)), 0);
    assert_eq!(cross_i128(pt(0, 0), pt(-1, 0), pt(0, 1)), -1);

    // Must stay exact in i128 even when the cross product exceeds i64::MAX.
    assert_eq!(
        cross_i128(pt(0, 0), pt(4_000_000_000, 0), pt(0, 4_000_000_000)),
        16_000_000_000_000_000_000_i128
    );

    // Endpoints and interior.
    assert!(point_on_segment(pt(0, 0), pt(0, 0), pt(10, 0)));
    assert!(point_on_segment(pt(10, 0), pt(0, 0), pt(10, 0)));
    assert!(point_on_segment(pt(5, 0), pt(0, 0), pt(10, 0)));
    assert!(point_on_segment(pt(2, 2), pt(0, 0), pt(4, 4)));
    assert!(point_on_segment(pt(3, 3), pt(0, 0), pt(4, 4)));
    assert!(point_on_segment(pt(-2, -2), pt(-4, -4), pt(0, 0)));

    // Collinear but outside the closed segment.
    assert!(!point_on_segment(pt(-1, 0), pt(0, 0), pt(10, 0)));
    assert!(!point_on_segment(pt(11, 0), pt(0, 0), pt(10, 0)));
    assert!(!point_on_segment(pt(5, 5), pt(0, 0), pt(4, 4)));
    assert!(!point_on_segment(pt(5, 5), pt(0, 0), pt(4, 4)));
    assert!(!point_on_segment(pt(2, 3), pt(0, 0), pt(4, 4)));

    // Degenerate segment is a single point.
    assert!(point_on_segment(pt(7, 7), pt(7, 7), pt(7, 7)));
    assert!(!point_on_segment(pt(7, 8), pt(7, 7), pt(7, 7)));
    assert!(!point_on_segment(pt(0, 7), pt(7, 7), pt(7, 7)));
}

#[test]
fn segments_intersect_cases() {
    // Proper crossing.
    assert!(segments_intersect(
        pt(0, 0),
        pt(10, 10),
        pt(0, 10),
        pt(10, 0)
    ));

    // Shared endpoint.
    assert!(segments_intersect(
        pt(0, 0),
        pt(10, 0),
        pt(10, 0),
        pt(10, 10)
    ));

    // T-touch: endpoint of one segment lands on interior of the other.
    assert!(segments_intersect(pt(0, 0), pt(10, 0), pt(5, 0), pt(5, 10)));

    // Collinear overlap and containment.
    assert!(segments_intersect(pt(0, 0), pt(10, 0), pt(5, 0), pt(15, 0)));
    assert!(segments_intersect(pt(0, 0), pt(10, 0), pt(2, 0), pt(8, 0)));

    // Parallel disjoint.
    assert!(!segments_intersect(
        pt(0, 0),
        pt(10, 0),
        pt(0, 5),
        pt(10, 5)
    ));

    // Collinear disjoint with a 1 nm gap.
    assert!(!segments_intersect(pt(0, 0), pt(5, 0), pt(6, 0), pt(10, 0)));
    assert!(!segments_intersect(
        pt(0, 0),
        pt(5, 0),
        pt(-10, 0),
        pt(-1, 0)
    ));

    // Degenerate point segments.
    assert!(segments_intersect(pt(5, 0), pt(5, 0), pt(0, 0), pt(10, 0)));
    assert!(!segments_intersect(pt(5, 1), pt(5, 1), pt(0, 0), pt(10, 0)));
}

#[test]
fn point_segment_within_exact_boundaries() {
    let a = pt(0, 0);
    let b = pt(100, 0);

    // Axis-aligned perpendicular distance == 30.
    assert!(point_segment_within(pt(50, 30), a, b, 30));
    assert!(!point_segment_within(pt(50, 30), a, b, 29));
    assert!(point_segment_within(pt(50, -30), a, b, 30));
    assert!(!point_segment_within(pt(50, -30), a, b, 29));

    // Endpoint region.
    assert!(point_segment_within(pt(-30, 0), a, b, 30));
    assert!(!point_segment_within(pt(-30, 0), a, b, 29));
    assert!(point_segment_within(pt(130, 0), a, b, 30));
    assert!(!point_segment_within(pt(130, 0), a, b, 29));
    assert!(point_segment_within(pt(0, 30), a, b, 30));
    assert!(!point_segment_within(pt(0, 30), a, b, 29));

    // Diagonal 3-4-5 segment: length 50, point offset by perpendicular 10.
    let da = pt(0, 0);
    let db = pt(30, 40);
    let dp = pt(7, 26);
    assert!(point_segment_within(dp, da, db, 10));
    assert!(!point_segment_within(dp, da, db, 9));

    // Scaled 3-4-5: exact 1_000_000 nm perpendicular offset.
    let sa = pt(0, 0);
    let sb = pt(3_000_000, 4_000_000);
    let sp = pt(700_000, 2_600_000);
    assert!(point_segment_within(sp, sa, sb, 1_000_000));
    assert!(!point_segment_within(sp, sa, sb, 999_999));

    // On-segment and zero radius.
    assert!(point_segment_within(pt(50, 0), a, b, 0));
    assert!(!point_segment_within(pt(50, 1), a, b, 0));
    assert!(point_segment_within(pt(0, 0), a, b, 0));
    assert!(point_segment_within(pt(100, 0), a, b, 0));

    // Degenerate segment: 5-12-13 triangle distance 13.
    let d = pt(10, 10);
    let p = pt(15, 22);
    assert!(point_segment_within(p, d, d, 13));
    assert!(!point_segment_within(p, d, d, 12));
    assert!(point_segment_within(pt(15, 10), d, d, 5));
    assert!(!point_segment_within(pt(15, 10), d, d, 4));

    // Negative radius is clamped to zero.
    assert!(point_segment_within(pt(50, 0), a, b, -10));
    assert!(!point_segment_within(pt(50, 1), a, b, -10));
}

#[test]
fn segments_within_exact_boundaries() {
    // Parallel horizontal segments 20 nm apart.
    let a1 = pt(0, 0);
    let a2 = pt(100, 0);
    let b1 = pt(0, 20);
    let b2 = pt(100, 20);
    assert!(segments_within(a1, a2, b1, b2, 20));
    assert!(!segments_within(a1, a2, b1, b2, 19));
    assert!(segments_within(a1, a2, b1, b2, 20));
    assert!(!segments_within(a1, a2, b1, b2, 20 - 1));

    // Parallel angled segments with exact 3-4-5 perpendicular offset of 50.
    let c1 = pt(0, 0);
    let c2 = pt(30, 40);
    let d1 = pt(-40, 30);
    let d2 = pt(-10, 70);
    assert!(segments_within(c1, c2, d1, d2, 50));
    assert!(!segments_within(c1, c2, d1, d2, 49));

    // Touching/intersecting segments are within radius 0.
    assert!(segments_within(pt(0, 0), pt(10, 0), pt(5, 0), pt(5, 10), 0));
    assert!(segments_within(
        pt(0, 0),
        pt(10, 10),
        pt(0, 10),
        pt(10, 0),
        0
    ));

    // Collinear segments with a 1 nm gap.
    assert!(segments_within(
        pt(0, 0),
        pt(10, 0),
        pt(11, 0),
        pt(20, 0),
        1
    ));
    assert!(!segments_within(
        pt(0, 0),
        pt(10, 0),
        pt(11, 0),
        pt(20, 0),
        0
    ));

    // Endpoint-to-endpoint exact diagonal gap of 5 (from a 3-4-5 triangle).
    assert!(segments_within(pt(0, 0), pt(1, 0), pt(4, 4), pt(5, 4), 5));
    assert!(!segments_within(pt(0, 0), pt(1, 0), pt(4, 4), pt(5, 4), 4));
}

#[test]
fn closest_point_and_intersection_point_sanity() {
    // Projection onto horizontal segment.
    assert_eq!(
        closest_point_on_segment(pt(50, 20), pt(0, 0), pt(100, 0)),
        pt(50, 0)
    );
    // Clamped before start and after end.
    assert_eq!(
        closest_point_on_segment(pt(-10, 5), pt(0, 0), pt(100, 0)),
        pt(0, 0)
    );
    assert_eq!(
        closest_point_on_segment(pt(110, 5), pt(0, 0), pt(100, 0)),
        pt(100, 0)
    );
    // Projection onto diagonal.
    assert_eq!(
        closest_point_on_segment(pt(0, 10), pt(0, 0), pt(10, 10)),
        pt(5, 5)
    );
    // Degenerate segment.
    assert_eq!(
        closest_point_on_segment(pt(9, 9), pt(3, 4), pt(3, 4)),
        pt(3, 4)
    );

    assert_eq!(
        point_to_segment_distance_nm(pt(50, 30), pt(0, 0), pt(100, 0)),
        30.0
    );
    assert_eq!(
        segment_to_segment_distance_nm(pt(0, 0), pt(100, 0), pt(0, 20), pt(100, 20)),
        20.0
    );
    assert_eq!(
        segment_to_segment_distance_nm(pt(0, 0), pt(10, 10), pt(0, 10), pt(10, 0)),
        0.0
    );

    // Crossing segments intersect at an exact integer point.
    assert_eq!(
        segment_intersection_point(pt(0, 0), pt(10, 10), pt(0, 10), pt(10, 0)),
        Some(pt(5, 5))
    );
    // T-touch returns the touching endpoint.
    assert_eq!(
        segment_intersection_point(pt(0, 0), pt(10, 0), pt(5, 0), pt(5, 10)),
        Some(pt(5, 0))
    );
    // Collinear overlap: tie choice not constrained, but must lie on both.
    let overlap = segment_intersection_point(pt(0, 0), pt(10, 0), pt(5, 0), pt(15, 0))
        .expect("collinear overlapping segments intersect");
    assert!(point_on_segment(overlap, pt(0, 0), pt(10, 0)));
    assert!(point_on_segment(overlap, pt(5, 0), pt(15, 0)));
    // Disjoint segments have no intersection point.
    assert_eq!(
        segment_intersection_point(pt(0, 0), pt(10, 0), pt(0, 5), pt(10, 5)),
        None
    );

    // Crossing centerlines return the same point for both segments.
    let (p, q) = closest_points_segments(pt(0, 0), pt(10, 10), pt(0, 10), pt(10, 0));
    assert_eq!(p, pt(5, 5));
    assert_eq!(q, pt(5, 5));

    // Parallel overlapping: distance is exact even if tie choice is arbitrary.
    let (p, q) = closest_points_segments(pt(0, 0), pt(100, 0), pt(0, 20), pt(100, 20));
    assert!(point_on_segment(p, pt(0, 0), pt(100, 0)));
    assert!(point_on_segment(q, pt(0, 20), pt(100, 20)));
    assert_eq!(p.distance_sq_i128(q), 400);
    assert_eq!(
        segment_to_segment_distance_nm(pt(0, 0), pt(100, 0), pt(0, 20), pt(100, 20)),
        20.0
    );

    // Unique closest pair for collinear disjoint segments.
    let (p, q) = closest_points_segments(pt(0, 0), pt(10, 0), pt(20, 0), pt(30, 0));
    assert_eq!(p, pt(10, 0));
    assert_eq!(q, pt(20, 0));

    // Angled parallel segments: 50 nm exact separation, points lie on their segments.
    let (p, q) = closest_points_segments(pt(0, 0), pt(30, 40), pt(-40, 30), pt(-10, 70));
    assert!(point_on_segment(p, pt(0, 0), pt(30, 40)));
    assert!(point_on_segment(q, pt(-40, 30), pt(-10, 70)));
    assert_eq!(p.distance_sq_i128(q), 2500);
}

#[test]
fn rotate_point_mdeg_exact_conventions() {
    let o = PointNm::ZERO;

    // Multiples of 90 degrees are exact integer transforms.
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(0)), pt(4, 0));
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(90)), pt(0, -4));
    assert_eq!(rotate_point_mdeg(pt(0, 4), o, deg(90)), pt(4, 0));
    assert_eq!(rotate_point_mdeg(pt(3, 4), o, deg(90)), pt(4, -3));
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(180)), pt(-4, 0));
    assert_eq!(rotate_point_mdeg(pt(3, 4), o, deg(180)), pt(-3, -4));
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(270)), pt(0, 4));
    assert_eq!(rotate_point_mdeg(pt(3, 4), o, deg(270)), pt(-4, 3));

    // Angles are normalized modulo 360 degrees.
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(-90)), pt(0, 4));
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(450)), pt(0, -4));
    assert_eq!(
        rotate_point_mdeg(pt(4, 0), o, AngleMillideg(360_000)),
        pt(4, 0)
    );

    // Rotation around a non-origin center.
    let c = pt(10, 20);
    assert_eq!(rotate_point_mdeg(pt(14, 20), c, deg(90)), pt(10, 16));
    assert_eq!(rotate_point_mdeg(pt(10, 24), c, deg(90)), pt(14, 20));
    assert_eq!(rotate_point_mdeg(pt(11, 23), c, deg(90)), pt(13, 19));
    assert_eq!(rotate_point_mdeg(pt(14, 20), c, deg(180)), pt(6, 20));
    assert_eq!(rotate_point_mdeg(pt(14, 20), c, deg(270)), pt(10, 24));

    // 45 degrees uses rounded trigonometry with the same Y-down sign convention.
    assert_eq!(rotate_point_mdeg(pt(4, 0), o, deg(45)), pt(3, -3));
    assert_eq!(rotate_point_mdeg(pt(0, 4), o, deg(45)), pt(3, 3));
    assert_eq!(rotate_point_mdeg(pt(4, 4), o, deg(45)), pt(6, 0));
}

#[test]
fn pad_world_pos_side_and_rotation_conventions() {
    let pad_x = make_pad(1, pt(4, 0), PadShapeNm::Circle { diameter: Nm(1000) });
    let pad_xy = make_pad(2, pt(4, 3), PadShapeNm::Circle { diameter: Nm(1000) });
    let pad_y = make_pad(3, pt(0, 4), PadShapeNm::Circle { diameter: Nm(1000) });

    // Front side: local offset added directly, then rotated around footprint origin.
    let front0 = fp_at(pt(10, 20), 0, BoardSide::Front);
    assert_eq!(pad_world_pos(&front0, &pad_x), pt(14, 20));
    assert_eq!(pad_world_pos(&front0, &pad_xy), pt(14, 23));
    assert_eq!(pad_world_pos(&front0, &pad_y), pt(10, 24));

    let front90 = fp_at(pt(10, 20), 90, BoardSide::Front);
    assert_eq!(pad_world_pos(&front90, &pad_x), pt(10, 16));
    assert_eq!(pad_world_pos(&front90, &pad_xy), pt(13, 16));
    assert_eq!(pad_world_pos(&front90, &pad_y), pt(14, 20));

    let front180 = fp_at(pt(10, 20), 180, BoardSide::Front);
    assert_eq!(pad_world_pos(&front180, &pad_x), pt(6, 20));

    let front270 = fp_at(pt(10, 20), 270, BoardSide::Front);
    assert_eq!(pad_world_pos(&front270, &pad_x), pt(10, 24));

    // Back side mirrors local X before rotation; Y is not mirrored.
    let back0 = fp_at(pt(10, 20), 0, BoardSide::Back);
    assert_eq!(pad_world_pos(&back0, &pad_x), pt(6, 20));
    assert_eq!(pad_world_pos(&back0, &pad_xy), pt(6, 23));
    assert_eq!(pad_world_pos(&back0, &pad_y), pt(10, 24));

    let back90 = fp_at(pt(10, 20), 90, BoardSide::Back);
    assert_eq!(pad_world_pos(&back90, &pad_x), pt(10, 24));
    assert_eq!(pad_world_pos(&back90, &pad_xy), pt(13, 24));
    assert_eq!(pad_world_pos(&back90, &pad_y), pt(14, 20));

    let back180 = fp_at(pt(10, 20), 180, BoardSide::Back);
    assert_eq!(pad_world_pos(&back180, &pad_x), pt(14, 20));

    let back270 = fp_at(pt(10, 20), 270, BoardSide::Back);
    assert_eq!(pad_world_pos(&back270, &pad_x), pt(10, 16));
}

#[test]
fn point_in_polygon_boundary_inclusive_and_concave() {
    let sq = unit_square();

    // Vertices.
    assert!(point_in_polygon(pt(0, 0), &sq));
    assert!(point_in_polygon(pt(100, 0), &sq));
    assert!(point_in_polygon(pt(100, 100), &sq));
    assert!(point_in_polygon(pt(0, 100), &sq));

    // Edge interiors, including horizontal edges.
    assert!(point_in_polygon(pt(50, 0), &sq));
    assert!(point_in_polygon(pt(50, 100), &sq));
    assert!(point_in_polygon(pt(0, 50), &sq));
    assert!(point_in_polygon(pt(100, 50), &sq));

    // Interior points.
    assert!(point_in_polygon(pt(50, 50), &sq));
    assert!(point_in_polygon(pt(1, 1), &sq));
    assert!(point_in_polygon(pt(99, 99), &sq));

    // Just outside and far outside; same y as horizontal edges must stay robust.
    assert!(point_in_polygon(pt(50, 1), &sq));
    assert!(point_in_polygon(pt(50, 99), &sq));
    assert!(!point_in_polygon(pt(50, -1), &sq));
    assert!(!point_in_polygon(pt(50, 101), &sq));
    assert!(!point_in_polygon(pt(-1, 50), &sq));
    assert!(!point_in_polygon(pt(101, 50), &sq));
    assert!(!point_in_polygon(pt(150, 0), &sq));
    assert!(!point_in_polygon(pt(-10, 0), &sq));
    assert!(!point_in_polygon(pt(150, 100), &sq));
    assert!(!point_in_polygon(pt(150, 50), &sq));

    // Reverse winding order must give identical results.
    let rev = vec![pt(0, 0), pt(0, 100), pt(100, 100), pt(100, 0)];
    assert!(point_in_polygon(pt(50, 50), &rev));
    assert!(point_in_polygon(pt(50, 0), &rev));
    assert!(!point_in_polygon(pt(150, 50), &rev));

    // Concave L-shape with a notch.
    let l_shape = vec![
        pt(0, 0),
        pt(100, 0),
        pt(100, 40),
        pt(40, 40),
        pt(40, 100),
        pt(0, 100),
    ];
    assert!(point_in_polygon(pt(80, 20), &l_shape));
    assert!(point_in_polygon(pt(20, 80), &l_shape));
    assert!(point_in_polygon(pt(20, 20), &l_shape));
    assert!(!point_in_polygon(pt(60, 60), &l_shape));
    assert!(!point_in_polygon(pt(41, 41), &l_shape));
    assert!(!point_in_polygon(pt(80, 41), &l_shape));
    assert!(!point_in_polygon(pt(41, 80), &l_shape));

    // Concave boundaries are inclusive, including the reflex corner.
    assert!(point_in_polygon(pt(40, 60), &l_shape));
    assert!(point_in_polygon(pt(80, 40), &l_shape));
    assert!(point_in_polygon(pt(40, 40), &l_shape));

    // Horizontal-edge extensions are outside.
    assert!(!point_in_polygon(pt(120, 40), &l_shape));
    assert!(!point_in_polygon(pt(-10, 40), &l_shape));
    assert!(!point_in_polygon(pt(120, 0), &l_shape));

    // Degenerate polygons.
    assert!(!point_in_polygon(pt(0, 0), &[]));
    assert!(!point_in_polygon(pt(0, 0), &[pt(0, 0)]));
    assert!(!point_in_polygon(pt(0, 0), &[pt(0, 0), pt(10, 0)]));
}

#[test]
fn segment_touches_polygon_cases() {
    let sq = unit_square();

    // Fully inside, including degenerate point segment.
    assert!(segment_touches_polygon(pt(20, 20), pt(80, 80), &sq));
    assert!(segment_touches_polygon(pt(50, 50), pt(50, 50), &sq));
    // Boundary endpoint / along an edge.
    assert!(segment_touches_polygon(pt(50, 0), pt(50, 50), &sq));
    assert!(segment_touches_polygon(pt(0, 0), pt(100, 0), &sq));
    // Crossing the polygon with both endpoints outside.
    assert!(segment_touches_polygon(pt(-10, 50), pt(110, 50), &sq));
    // Supporting line touching only the (0,0) vertex from outside.
    assert!(segment_touches_polygon(pt(-10, 10), pt(10, -10), &sq));
    // Completely outside, including collinear extension of an edge.
    assert!(!segment_touches_polygon(pt(-20, 0), pt(-10, 0), &sq));
    assert!(!segment_touches_polygon(pt(-10, -10), pt(110, -10), &sq));
    assert!(!segment_touches_polygon(pt(101, 0), pt(150, 0), &sq));
    assert!(!segment_touches_polygon(pt(50, 101), pt(50, 150), &sq));
    // Degenerate polygon.
    assert!(!segment_touches_polygon(
        pt(0, 0),
        pt(10, 0),
        &[pt(0, 0), pt(1, 1)]
    ));
}

#[test]
fn polygons_intersect_cases() {
    let a = unit_square();

    // Area overlap.
    let shifted = vec![pt(50, 50), pt(150, 50), pt(150, 150), pt(50, 150)];
    assert!(polygons_intersect(&a, &shifted));
    assert!(polygons_intersect(&shifted, &a));

    // Containment in both argument orders.
    let small = vec![pt(20, 20), pt(30, 20), pt(30, 30), pt(20, 30)];
    assert!(polygons_intersect(&a, &small));
    assert!(polygons_intersect(&small, &a));

    // Edge-only touch.
    let edge_touch = vec![pt(100, 0), pt(200, 0), pt(200, 100), pt(100, 100)];
    assert!(polygons_intersect(&a, &edge_touch));
    assert!(polygons_intersect(&edge_touch, &a));

    // Corner-only touch.
    let corner_touch = vec![pt(100, 100), pt(200, 100), pt(200, 200), pt(100, 200)];
    assert!(polygons_intersect(&a, &corner_touch));
    assert!(polygons_intersect(&corner_touch, &a));

    // Disjoint, including 1 nm separation.
    let gap = vec![pt(101, 0), pt(200, 0), pt(200, 100), pt(101, 100)];
    assert!(!polygons_intersect(&a, &gap));
    assert!(!polygons_intersect(&gap, &a));
    let diagonal_disjoint = vec![pt(200, 200), pt(300, 200), pt(300, 300), pt(200, 300)];
    assert!(!polygons_intersect(&a, &diagonal_disjoint));

    // Degenerate polygons never intersect.
    assert!(!polygons_intersect(&[pt(0, 0), pt(10, 0)], &a));
    assert!(!polygons_intersect(&a, &[]));
}

#[test]
fn capsule_touches_polygon_exact_tangent() {
    let sq = unit_square();

    // Vertical capsule tangent to left edge at exactly 5 nm.
    assert!(capsule_touches_polygon(pt(-5, 20), pt(-5, 80), 5, &sq));
    assert!(!capsule_touches_polygon(pt(-5, 20), pt(-5, 80), 4, &sq));

    // Horizontal capsule tangent to bottom edge at exactly 5 nm.
    assert!(capsule_touches_polygon(pt(20, -5), pt(80, -5), 5, &sq));
    assert!(!capsule_touches_polygon(pt(20, -5), pt(80, -5), 4, &sq));

    // Point capsule tangent to a corner along a 6-8-10 triangle.
    assert!(capsule_touches_polygon(pt(-6, -8), pt(-6, -8), 10, &sq));
    assert!(!capsule_touches_polygon(pt(-6, -8), pt(-6, -8), 9, &sq));

    // Point capsule beyond the corner: exact corner distance is 10.
    assert!(!capsule_touches_polygon(pt(-8, -6), pt(-8, -6), 9, &sq));
    assert!(capsule_touches_polygon(pt(-8, -6), pt(-8, -6), 10, &sq));

    // Segment inside polygon with radius 0.
    assert!(capsule_touches_polygon(pt(20, 20), pt(80, 80), 0, &sq));

    // Along an edge extension outside: 1 nm gap.
    assert!(!capsule_touches_polygon(pt(101, 0), pt(150, 0), 0, &sq));
    assert!(capsule_touches_polygon(pt(101, 0), pt(150, 0), 1, &sq));

    // Far away and degenerate polygon.
    assert!(!capsule_touches_polygon(
        pt(-100, -100),
        pt(-50, -100),
        10,
        &sq
    ));
    assert!(!capsule_touches_polygon(
        pt(0, 0),
        pt(1, 1),
        10,
        &[pt(0, 0), pt(10, 0)]
    ));
}

#[test]
fn polygon_intersects_aabb_boundary_cases() {
    let sq = unit_square();

    // AABB overlaps square, and square overlaps AABB in both containment directions.
    assert!(polygon_intersects_aabb(&sq, 50, 50, 150, 150));
    assert!(polygon_intersects_aabb(&sq, -10, -10, 200, 200));
    assert!(polygon_intersects_aabb(&sq, 20, 20, 30, 30));

    // Boundary-only touch: shared edge and single corner.
    let edge_touch = vec![pt(100, 0), pt(200, 0), pt(200, 100), pt(100, 100)];
    assert!(polygon_intersects_aabb(&edge_touch, 0, 0, 100, 100));
    let corner_touch = vec![pt(100, 100), pt(200, 100), pt(200, 200), pt(100, 200)];
    assert!(polygon_intersects_aabb(&corner_touch, 0, 0, 100, 100));

    // 1 nm outside must not touch.
    let gap_edge = vec![pt(101, 0), pt(200, 0), pt(200, 100), pt(101, 100)];
    assert!(!polygon_intersects_aabb(&gap_edge, 0, 0, 100, 100));
    let gap_corner = vec![pt(101, 101), pt(200, 101), pt(200, 200), pt(101, 200)];
    assert!(!polygon_intersects_aabb(&gap_corner, 0, 0, 100, 100));

    // AABB edge-only touch with polygon (AABB lies outside).
    assert!(!polygon_intersects_aabb(&sq, 101, 101, 150, 150));
    assert!(polygon_intersects_aabb(&sq, 100, 100, 150, 150));

    // Degenerate polygon.
    assert!(!polygon_intersects_aabb(&[], 0, 0, 100, 100));
    assert!(!polygon_intersects_aabb(
        &[pt(0, 0), pt(1, 1)],
        0,
        0,
        100,
        100
    ));
}

#[test]
fn contact_point_helpers() {
    // --- Capsule / capsule ---
    let a1 = pt(0, 0);
    let a2 = pt(10, 0);
    let b1 = pt(0, 20);
    let b2 = pt(10, 20);
    // Distance 20, radii sum 19 -> disjoint.
    assert_eq!(capsule_capsule_contact_point(a1, a2, 5, b1, b2, 14), None);
    // Radii sum 20 -> tangent; returned point must be within both capsules.
    let p = capsule_capsule_contact_point(a1, a2, 5, b1, b2, 15)
        .expect("tangent capsules have a contact point");
    assert!(point_segment_within(p, a1, a2, 5));
    assert!(point_segment_within(p, b1, b2, 15));

    // Crossing centerlines return the segment intersection point.
    assert_eq!(
        capsule_capsule_contact_point(pt(0, 0), pt(10, 0), 1, pt(5, -5), pt(5, 5), 1),
        Some(pt(5, 0))
    );

    // Collinear overlapping centerlines: point must be on both segments.
    let p = capsule_capsule_contact_point(pt(0, 0), pt(10, 0), 1, pt(5, 0), pt(15, 0), 0)
        .expect("overlapping capsules touch");
    assert!(point_on_segment(p, pt(0, 0), pt(10, 0)));
    assert!(point_on_segment(p, pt(5, 0), pt(15, 0)));

    // --- Capsule / polygon ---
    let sq = unit_square();
    // Far from polygon: distance 6 > radius 3.
    assert_eq!(
        capsule_polygon_contact_point(pt(-10, 200), pt(-6, 200), 3, &sq),
        None
    );
    // Segment outside but capsule tangent to left edge at x=0.
    let p = capsule_polygon_contact_point(pt(-5, 20), pt(-5, 80), 5, &sq)
        .expect("tangent capsule touches polygon");
    assert!(point_in_polygon(p, &sq));
    assert!(point_segment_within(p, pt(-5, 20), pt(-5, 80), 5));

    // Segment fully inside returns a point in/on the polygon.
    let p = capsule_polygon_contact_point(pt(20, 20), pt(80, 80), 0, &sq)
        .expect("interior segment touches polygon");
    assert!(point_in_polygon(p, &sq));

    // Segment crossing the polygon.
    let p = capsule_polygon_contact_point(pt(-10, 50), pt(110, 50), 0, &sq)
        .expect("crossing segment touches polygon");
    assert!(point_in_polygon(p, &sq));

    // --- Polygon / polygon ---
    let shifted = vec![pt(50, 50), pt(150, 50), pt(150, 150), pt(50, 150)];
    let far = vec![pt(300, 300), pt(400, 300), pt(400, 400), pt(300, 400)];
    assert_eq!(polygons_contact_point(&sq, &far), None);

    let p = polygons_contact_point(&sq, &shifted).expect("overlapping polygons touch");
    assert!(point_in_polygon(p, &sq));
    assert!(point_in_polygon(p, &shifted));

    let small = vec![pt(20, 20), pt(30, 20), pt(30, 30), pt(20, 30)];
    let p = polygons_contact_point(&sq, &small).expect("contained polygon touches");
    assert!(point_in_polygon(p, &sq));
    assert!(point_in_polygon(p, &small));
    let p = polygons_contact_point(&small, &sq).expect("container polygon touches");
    assert!(point_in_polygon(p, &sq));
    assert!(point_in_polygon(p, &small));

    let edge_touch = vec![pt(100, 0), pt(200, 0), pt(200, 100), pt(100, 100)];
    let p = polygons_contact_point(&sq, &edge_touch).expect("edge-touching polygons touch");
    assert!(point_in_polygon(p, &sq));
    assert!(point_in_polygon(p, &edge_touch));

    let corner_touch = vec![pt(100, 100), pt(200, 100), pt(200, 200), pt(100, 200)];
    let p = polygons_contact_point(&sq, &corner_touch).expect("corner-touching polygons touch");
    assert!(point_in_polygon(p, &sq));
    assert!(point_in_polygon(p, &corner_touch));
}

#[test]
fn pads_touch_circle_oval_rect_exact_tolerances() {
    let fp_origin = fp_at(pt(0, 0), 0, BoardSide::Front);

    // circle-circle tangent at 1000 nm, 1 nm outside must not touch.
    let c1 = circle_pad(1, 1000);
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1000, 0), 0, BoardSide::Front),
        &circle_pad(2, 1000)
    ));
    assert!(!pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1001, 0), 0, BoardSide::Front),
        &circle_pad(2, 1000)
    ));
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(999, 0), 0, BoardSide::Front),
        &circle_pad(2, 1000)
    ));

    // Diagonal circle-circle tangent along 6-8-10 triangle.
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(600, 800), 0, BoardSide::Front),
        &circle_pad(2, 1000)
    ));
    assert!(!pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(601, 800), 0, BoardSide::Front),
        &circle_pad(2, 1000)
    ));

    // circle-oval: horizontal oval 2000x1000 has half-extent 1000 in X.
    let oval_h = oval_pad(10, 2000, 1000);
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1500, 0), 0, BoardSide::Front),
        &oval_h
    ));
    assert!(!pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1501, 0), 0, BoardSide::Front),
        &oval_h
    ));
    // Vertical oval 1000x2000 exercised along the Y axis.
    let oval_v = oval_pad(11, 1000, 2000);
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(0, 1500), 0, BoardSide::Front),
        &oval_v
    ));
    assert!(!pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(0, 1501), 0, BoardSide::Front),
        &oval_v
    ));

    // circle-rect: rect 1000x1000 has half-extent 500.
    let rect_sq = rect_pad(20, 1000, 1000);
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1000, 0), 0, BoardSide::Front),
        &rect_sq
    ));
    assert!(!pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(1001, 0), 0, BoardSide::Front),
        &rect_sq
    ));
    // Corner-to-circle exact tangent: rect centered at (400,500), half 100x100,
    // nearest corner (300,400) is exactly 500 nm from origin.
    let rect_corner = rect_pad(21, 200, 200);
    assert!(pads_touch(
        &fp_origin,
        &c1,
        &fp_at(pt(400, 500), 0, BoardSide::Front),
        &rect_corner
    ));
    // Radius 499 (diameter 998) is 1 nm outside.
    assert!(!pads_touch(
        &fp_origin,
        &circle_pad(3, 998),
        &fp_at(pt(400, 500), 0, BoardSide::Front),
        &rect_corner
    ));

    // oval-oval: horizontal ovals 2000x1000 tangent along X at centers 2000 apart.
    assert!(pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(2000, 0), 0, BoardSide::Front),
        &oval_pad(12, 2000, 1000)
    ));
    assert!(!pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(2001, 0), 0, BoardSide::Front),
        &oval_pad(12, 2000, 1000)
    ));
    // Horizontal oval vs vertical oval: extent 1000 + 500 -> tangent at 1500.
    assert!(pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(1500, 0), 0, BoardSide::Front),
        &oval_v
    ));
    assert!(!pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(1501, 0), 0, BoardSide::Front),
        &oval_v
    ));

    // oval-rect: oval half-extent X is 1000, rect half-extent X is 500.
    assert!(pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(1500, 0), 0, BoardSide::Front),
        &rect_sq
    ));
    assert!(!pads_touch(
        &fp_origin,
        &oval_h,
        &fp_at(pt(1501, 0), 0, BoardSide::Front),
        &rect_sq
    ));
    // Reverse argument order must agree.
    assert!(!pads_touch(
        &fp_at(pt(1501, 0), 0, BoardSide::Front),
        &rect_sq,
        &fp_origin,
        &oval_h
    ));

    // rect-rect: 1000x1000 squares tangent at center distance 1000.
    assert!(pads_touch(
        &fp_origin,
        &rect_sq,
        &fp_at(pt(1000, 0), 0, BoardSide::Front),
        &rect_pad(22, 1000, 1000)
    ));
    assert!(!pads_touch(
        &fp_origin,
        &rect_sq,
        &fp_at(pt(1001, 0), 0, BoardSide::Front),
        &rect_pad(22, 1000, 1000)
    ));
    // Corner-only rect touch at (100,100), then 1 nm gap.
    let rect_small = rect_pad(23, 200, 200);
    assert!(pads_touch(
        &fp_origin,
        &rect_small,
        &fp_at(pt(200, 200), 0, BoardSide::Front),
        &rect_pad(24, 200, 200)
    ));
    assert!(!pads_touch(
        &fp_origin,
        &rect_small,
        &fp_at(pt(201, 200), 0, BoardSide::Front),
        &rect_pad(24, 200, 200)
    ));

    // Rotated rect-rect: 2000x1000 rect rotated 90 degrees has X half-extent 500.
    // It must touch a 1000x1000 rect at center distance 500 + 500 = 1000.
    let fp_rot90 = fp_at(pt(0, 0), 90, BoardSide::Front);
    let rect_wide = rect_pad(30, 2000, 1000);
    assert!(pads_touch(
        &fp_rot90,
        &rect_wide,
        &fp_at(pt(1000, 0), 0, BoardSide::Front),
        &rect_pad(31, 1000, 1000)
    ));
    assert!(!pads_touch(
        &fp_rot90,
        &rect_wide,
        &fp_at(pt(1001, 0), 0, BoardSide::Front),
        &rect_pad(31, 1000, 1000)
    ));

    // Pad offset plus footprint rotation: pad at local (1000,0) on a 90-degree
    // footprint lands at world (0,-1000).
    let fp_offset_rot90 = fp_at(pt(0, 0), 90, BoardSide::Front);
    let pad_offset_circle = make_pad(40, pt(1000, 0), PadShapeNm::Circle { diameter: Nm(1000) });
    let target_circle = circle_pad(41, 1000);
    // The rotated pad is centered at (0,-1000) with radius 500, so a 500 nm
    // radius target is tangent at (0,-2000) and 1 nm outside at (0,-2001).
    assert!(pads_touch(
        &fp_offset_rot90,
        &pad_offset_circle,
        &fp_at(pt(0, -2000), 0, BoardSide::Front),
        &target_circle
    ));
    assert!(!pads_touch(
        &fp_offset_rot90,
        &pad_offset_circle,
        &fp_at(pt(0, -2001), 0, BoardSide::Front),
        &target_circle
    ));
}

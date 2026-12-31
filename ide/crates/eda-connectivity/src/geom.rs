//! Exact integer nanometre 2D geometry helpers for schematic and PCB connectivity.
//!
//! Collision predicates use integer cross-products and exact squared/rational
//! comparisons for axis-aligned shapes and shapes rotated by multiples of 90
//! degrees. Arbitrary-angle rotations retain integer coordinates and use
//! rounded trigonometry only for the rotation itself.

use eda_model::{
    AngleMillideg, BoardSide, FootprintInstance, Layer, Nm, PadDef, PadShapeNm, PadTypeNm, PointNm,
    ViaDef,
};

/// 2D cross product `(b - a) x (c - a)` in exact `i128` nanometres^2.
#[inline]
pub fn cross_i128(a: PointNm, b: PointNm, c: PointNm) -> i128 {
    let abx = (b.x.0 as i128) - (a.x.0 as i128);
    let aby = (b.y.0 as i128) - (a.y.0 as i128);
    let acx = (c.x.0 as i128) - (a.x.0 as i128);
    let acy = (c.y.0 as i128) - (a.y.0 as i128);
    abx * acy - aby * acx
}

#[inline]
fn sat_mul(a: i128, b: i128) -> i128 {
    a.saturating_mul(b)
}

/// True if point `p` lies exactly on closed segment `[a, b]`.
pub fn point_on_segment(p: PointNm, a: PointNm, b: PointNm) -> bool {
    if cross_i128(a, b, p) != 0 {
        return false;
    }
    let min_x = a.x.0.min(b.x.0);
    let max_x = a.x.0.max(b.x.0);
    let min_y = a.y.0.min(b.y.0);
    let max_y = a.y.0.max(b.y.0);
    p.x.0 >= min_x && p.x.0 <= max_x && p.y.0 >= min_y && p.y.0 <= max_y
}

/// Exact segment-to-segment intersection in `i128` (including endpoints and collinear overlap).
pub fn segments_intersect(a1: PointNm, a2: PointNm, b1: PointNm, b2: PointNm) -> bool {
    let d1 = cross_i128(a1, a2, b1);
    let d2 = cross_i128(a1, a2, b2);
    let d3 = cross_i128(b1, b2, a1);
    let d4 = cross_i128(b1, b2, a2);

    if ((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0)) {
        return true;
    }
    (d1 == 0 && point_on_segment(b1, a1, a2))
        || (d2 == 0 && point_on_segment(b2, a1, a2))
        || (d3 == 0 && point_on_segment(a1, b1, b2))
        || (d4 == 0 && point_on_segment(a2, b1, b2))
}

/// Exact test: distance from point `p` to segment `[a, b]` is <= `radius_nm`.
pub fn point_segment_within(p: PointNm, a: PointNm, b: PointNm, radius_nm: i64) -> bool {
    let r = radius_nm.max(0) as i128;
    let abx = (b.x.0 as i128) - (a.x.0 as i128);
    let aby = (b.y.0 as i128) - (a.y.0 as i128);
    let apx = (p.x.0 as i128) - (a.x.0 as i128);
    let apy = (p.y.0 as i128) - (a.y.0 as i128);
    let len2 = sat_mul(abx, abx) + sat_mul(aby, aby);
    let r2 = sat_mul(r, r);
    if len2 == 0 {
        return sat_mul(apx, apx) + sat_mul(apy, apy) <= r2;
    }
    let dot = sat_mul(apx, abx) + sat_mul(apy, aby);
    if dot <= 0 {
        return sat_mul(apx, apx) + sat_mul(apy, apy) <= r2;
    }
    if dot >= len2 {
        let bpx = (p.x.0 as i128) - (b.x.0 as i128);
        let bpy = (p.y.0 as i128) - (b.y.0 as i128);
        return sat_mul(bpx, bpx) + sat_mul(bpy, bpy) <= r2;
    }
    let cross = sat_mul(abx, apy) - sat_mul(aby, apx);
    sat_mul(cross, cross) <= sat_mul(r2, len2)
}

/// Exact test: minimum distance between two segments is <= `radius_nm`.
pub fn segments_within(a1: PointNm, a2: PointNm, b1: PointNm, b2: PointNm, radius_nm: i64) -> bool {
    if segments_intersect(a1, a2, b1, b2) {
        return true;
    }
    point_segment_within(a1, b1, b2, radius_nm)
        || point_segment_within(a2, b1, b2, radius_nm)
        || point_segment_within(b1, a1, a2, radius_nm)
        || point_segment_within(b2, a1, a2, radius_nm)
}

/// Minimum Euclidean distance in nm between point `p` and segment `[a, b]`.
pub fn point_to_segment_distance_nm(p: PointNm, a: PointNm, b: PointNm) -> f64 {
    let c = closest_point_on_segment(p, a, b);
    let dx = (p.x.0 - c.x.0) as f64;
    let dy = (p.y.0 - c.y.0) as f64;
    (dx * dx + dy * dy).sqrt()
}

/// Minimum Euclidean distance in nm between two segments `[a1, a2]` and `[b1, b2]`.
pub fn segment_to_segment_distance_nm(a1: PointNm, a2: PointNm, b1: PointNm, b2: PointNm) -> f64 {
    if segments_intersect(a1, a2, b1, b2) {
        return 0.0;
    }
    point_to_segment_distance_nm(a1, b1, b2)
        .min(point_to_segment_distance_nm(a2, b1, b2))
        .min(point_to_segment_distance_nm(b1, a1, a2))
        .min(point_to_segment_distance_nm(b2, a1, a2))
}

/// Rounded closest point on segment `[a, b]` to `p`.
pub fn closest_point_on_segment(p: PointNm, a: PointNm, b: PointNm) -> PointNm {
    let abx = (b.x.0 as f64) - (a.x.0 as f64);
    let aby = (b.y.0 as f64) - (a.y.0 as f64);
    let len_sq = abx * abx + aby * aby;
    if len_sq == 0.0 {
        return a;
    }
    let apx = (p.x.0 as f64) - (a.x.0 as f64);
    let apy = (p.y.0 as f64) - (a.y.0 as f64);
    let t = ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0);
    PointNm::new(
        Nm(a.x.0 + (t * abx).round() as i64),
        Nm(a.y.0 + (t * aby).round() as i64),
    )
}

/// One intersection/contact point of two segments, rounded to integer nm.
pub fn segment_intersection_point(
    a1: PointNm,
    a2: PointNm,
    b1: PointNm,
    b2: PointNm,
) -> Option<PointNm> {
    if !segments_intersect(a1, a2, b1, b2) {
        return None;
    }
    for &candidate in &[a1, a2, b1, b2] {
        if point_on_segment(candidate, a1, a2) && point_on_segment(candidate, b1, b2) {
            return Some(candidate);
        }
    }
    let rx = (a2.x.0 as f64) - (a1.x.0 as f64);
    let ry = (a2.y.0 as f64) - (a1.y.0 as f64);
    let sx = (b2.x.0 as f64) - (b1.x.0 as f64);
    let sy = (b2.y.0 as f64) - (b1.y.0 as f64);
    let denom = rx * sy - ry * sx;
    if denom.abs() < f64::EPSILON {
        return Some(a1);
    }
    let qpx = (b1.x.0 as f64) - (a1.x.0 as f64);
    let qpy = (b1.y.0 as f64) - (a1.y.0 as f64);
    let t = (qpx * sy - qpy * sx) / denom;
    Some(PointNm::new(
        Nm(a1.x.0 + (t * rx).round() as i64),
        Nm(a1.y.0 + (t * ry).round() as i64),
    ))
}

/// Rounded closest pair of points between two segments.
pub fn closest_points_segments(
    a1: PointNm,
    a2: PointNm,
    b1: PointNm,
    b2: PointNm,
) -> (PointNm, PointNm) {
    if let Some(p) = segment_intersection_point(a1, a2, b1, b2) {
        return (p, p);
    }
    let mut best: Option<(f64, PointNm, PointNm)> = None;
    let mut consider = |pa: PointNm, pb: PointNm| {
        let dx = (pa.x.0 - pb.x.0) as f64;
        let dy = (pa.y.0 - pb.y.0) as f64;
        let d2 = dx * dx + dy * dy;
        if best.as_ref().is_none_or(|b| d2 < b.0) {
            best = Some((d2, pa, pb));
        }
    };
    let pa1 = closest_point_on_segment(a1, b1, b2);
    consider(a1, pa1);
    let pa2 = closest_point_on_segment(a2, b1, b2);
    consider(a2, pa2);
    let pb1 = closest_point_on_segment(b1, a1, a2);
    consider(pb1, b1);
    let pb2 = closest_point_on_segment(b2, a1, a2);
    consider(pb2, b2);
    best.map(|(_, a, b)| (a, b)).unwrap_or((a1, b1))
}

/// Rotate `pt` around `center` using KiCad's Y-down board convention.
/// Multiples of 90 degrees are exact integer transforms.
pub fn rotate_point_mdeg(pt: PointNm, center: PointNm, angle_mdeg: AngleMillideg) -> PointNm {
    let angle = angle_mdeg.0.rem_euclid(360_000);
    if angle == 0 {
        return pt;
    }
    let dx = (pt.x.0 as i128) - (center.x.0 as i128);
    let dy = (pt.y.0 as i128) - (center.y.0 as i128);
    let (rx, ry) = match angle {
        90_000 => (dy, -dx),
        180_000 => (-dx, -dy),
        270_000 => (-dy, dx),
        _ => {
            let rad = -(angle as f64 / 1000.0).to_radians();
            let (sin_a, cos_a) = rad.sin_cos();
            let fx = dx as f64;
            let fy = dy as f64;
            (
                (fx * cos_a - fy * sin_a).round() as i128,
                (fx * sin_a + fy * cos_a).round() as i128,
            )
        }
    };
    PointNm::new(
        Nm((center.x.0 as i128)
            .saturating_add(rx)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64),
        Nm((center.y.0 as i128)
            .saturating_add(ry)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64),
    )
}

/// Absolute board position of a footprint pad, accounting for board side flip and rotation.
pub fn pad_world_pos(fp: &FootprintInstance, pad: &PadDef) -> PointNm {
    let local_x = if fp.side == BoardSide::Back {
        -pad.offset.x.0
    } else {
        pad.offset.x.0
    };
    let unrotated = PointNm::new(
        Nm(fp.pos.x.0.saturating_add(local_x)),
        Nm(fp.pos.y.0.saturating_add(pad.offset.y.0)),
    );
    rotate_point_mdeg(unrotated, fp.pos, fp.rotation_mdeg)
}

fn inverse_angle(angle: AngleMillideg) -> AngleMillideg {
    AngleMillideg((360_000 - angle.0.rem_euclid(360_000)).rem_euclid(360_000))
}

/// Convert a world point into the pad's local frame, returned in doubled
/// nanometres relative to the pad center (so odd pad widths stay exact).
pub fn pad_local_doubled_from_world(
    fp: &FootprintInstance,
    pad_center: PointNm,
    world: PointNm,
) -> PointNm {
    let q = rotate_point_mdeg(world, pad_center, inverse_angle(fp.rotation_mdeg));
    let dx = (q.x.0 as i128) - (pad_center.x.0 as i128);
    let dy = (q.y.0 as i128) - (pad_center.y.0 as i128);
    let lx = if fp.side == BoardSide::Back { -dx } else { dx };
    PointNm::new(
        Nm(lx.clamp(i64::MIN as i128, i64::MAX as i128) as i64 * 2),
        Nm(dy.clamp(i64::MIN as i128, i64::MAX as i128) as i64 * 2),
    )
}

/// Convert a doubled local vector (relative to pad center) into world nm.
pub fn pad_local_doubled_to_world(
    fp: &FootprintInstance,
    pad_center: PointNm,
    local2: PointNm,
) -> PointNm {
    let lx = local2.x.0 / 2;
    let ly = local2.y.0 / 2;
    let sx = if fp.side == BoardSide::Back { -lx } else { lx };
    let local_world = PointNm::new(
        Nm(pad_center.x.0.saturating_add(sx)),
        Nm(pad_center.y.0.saturating_add(ly)),
    );
    rotate_point_mdeg(local_world, pad_center, fp.rotation_mdeg)
}

/// World-space capsule `(a, b, radius)` for circular/oval pads.
pub fn pad_capsule_world(fp: &FootprintInstance, pad: &PadDef) -> Option<(PointNm, PointNm, i64)> {
    let center = pad_world_pos(fp, pad);
    match pad.shape {
        PadShapeNm::Circle { diameter } => Some((center, center, diameter.0 / 2)),
        PadShapeNm::Oval { width, height } => {
            let (major, minor) = if width.0 >= height.0 {
                (width.0, height.0)
            } else {
                (height.0, width.0)
            };
            let radius = minor / 2;
            let half_seg = (major - minor) / 2;
            let (lx, ly) = if width.0 >= height.0 {
                (half_seg, 0)
            } else {
                (0, half_seg)
            };
            let a = pad_local_doubled_to_world(fp, center, PointNm::new(Nm(lx * 2), Nm(ly * 2)));
            let b = pad_local_doubled_to_world(fp, center, PointNm::new(Nm(-lx * 2), Nm(-ly * 2)));
            Some((a, b, radius))
        }
        PadShapeNm::Rect { .. } => None,
    }
}

/// World-space closed polygon for rectangular pads.
pub fn pad_world_polygon(fp: &FootprintInstance, pad: &PadDef) -> Option<Vec<PointNm>> {
    let PadShapeNm::Rect { width, height } = pad.shape else {
        return None;
    };
    let center = pad_world_pos(fp, pad);
    let corners_local = [
        PointNm::new(Nm(-width.0), Nm(-height.0)),
        PointNm::new(Nm(width.0), Nm(-height.0)),
        PointNm::new(Nm(width.0), Nm(height.0)),
        PointNm::new(Nm(-width.0), Nm(height.0)),
    ];
    Some(
        corners_local
            .into_iter()
            .map(|c| pad_local_doubled_to_world(fp, center, c))
            .collect(),
    )
}

/// Check if a pad spans a given copper layer (pure pad predicate, stackup-agnostic).
pub fn pad_spans_layer(pad: &PadDef, layer: Layer) -> bool {
    if !layer.is_copper() {
        return false;
    }
    match pad.pad_type {
        PadTypeNm::ThroughHole { .. } => true,
        PadTypeNm::Smd => pad.layer == layer,
        PadTypeNm::NpTh { .. } => false,
    }
}

/// Check if a via spans a given copper layer using static copper ranks.
pub fn via_spans_layer(via: &ViaDef, layer: Layer) -> bool {
    let Some(r) = layer.copper_rank() else {
        return false;
    };
    let (Some(a), Some(b)) = (via.start_layer.copper_rank(), via.end_layer.copper_rank()) else {
        return false;
    };
    r >= a.min(b) && r <= a.max(b)
}

fn point_in_aabb(p: PointNm, min_x: i64, min_y: i64, max_x: i64, max_y: i64) -> bool {
    p.x.0 >= min_x && p.x.0 <= max_x && p.y.0 >= min_y && p.y.0 <= max_y
}

fn capsule_touches_aabb(
    a: PointNm,
    b: PointNm,
    radius: i64,
    min_x: i64,
    min_y: i64,
    max_x: i64,
    max_y: i64,
) -> bool {
    if point_in_aabb(a, min_x, min_y, max_x, max_y) || point_in_aabb(b, min_x, min_y, max_x, max_y)
    {
        return true;
    }
    let corners = [
        PointNm::new(Nm(min_x), Nm(min_y)),
        PointNm::new(Nm(max_x), Nm(min_y)),
        PointNm::new(Nm(max_x), Nm(max_y)),
        PointNm::new(Nm(min_x), Nm(max_y)),
    ];
    for i in 0..4 {
        let e0 = corners[i];
        let e1 = corners[(i + 1) % 4];
        if segments_intersect(a, b, e0, e1) || segments_within(a, b, e0, e1, radius) {
            return true;
        }
    }
    false
}

/// Check whether a capsule (segment + radius) touches a rectangular pad.
fn capsule_touches_rect_pad(
    a: PointNm,
    b: PointNm,
    radius_nm: i64,
    fp: &FootprintInstance,
    pad: &PadDef,
    width: Nm,
    height: Nm,
) -> bool {
    let center = pad_world_pos(fp, pad);
    let a2 = pad_local_doubled_from_world(fp, center, a);
    let b2 = pad_local_doubled_from_world(fp, center, b);
    capsule_touches_aabb(
        a2,
        b2,
        radius_nm.saturating_mul(2),
        -width.0,
        -height.0,
        width.0,
        height.0,
    )
}

/// Check whether a track segment `[a, b]` with `half_width_nm` touches or overlaps a pad.
pub fn segment_touches_pad(
    a: PointNm,
    b: PointNm,
    half_width_nm: i64,
    fp: &FootprintInstance,
    pad: &PadDef,
) -> bool {
    let radius = half_width_nm.max(0);
    match pad.shape {
        PadShapeNm::Circle { diameter } => {
            let center = pad_world_pos(fp, pad);
            point_segment_within(center, a, b, radius.saturating_add(diameter.0 / 2))
        }
        PadShapeNm::Oval { width, height } => {
            let Some((pa, pb, pr)) = pad_capsule_world(fp, pad) else {
                return false;
            };
            let _ = (width, height);
            segments_within(a, b, pa, pb, radius.saturating_add(pr))
        }
        PadShapeNm::Rect { width, height } => {
            capsule_touches_rect_pad(a, b, radius, fp, pad, width, height)
        }
    }
}

/// Check whether a circle at `pt` with radius `r_nm` touches a pad.
pub fn circle_touches_pad(pt: PointNm, r_nm: i64, fp: &FootprintInstance, pad: &PadDef) -> bool {
    segment_touches_pad(pt, pt, r_nm, fp, pad)
}

/// Check whether two pads touch/overlap.
pub fn pads_touch(
    fp1: &FootprintInstance,
    p1: &PadDef,
    fp2: &FootprintInstance,
    p2: &PadDef,
) -> bool {
    let cap1 = pad_capsule_world(fp1, p1);
    let cap2 = pad_capsule_world(fp2, p2);
    match (cap1, cap2) {
        (Some((a1, b1, r1)), Some((a2, b2, r2))) => {
            segments_within(a1, b1, a2, b2, r1.saturating_add(r2))
        }
        (Some((a, b, r)), None) => segment_touches_pad(a, b, r, fp2, p2),
        (None, Some((a, b, r))) => segment_touches_pad(a, b, r, fp1, p1),
        (None, None) => {
            let Some(poly1) = pad_world_polygon(fp1, p1) else {
                return false;
            };
            let PadShapeNm::Rect { width, height } = p2.shape else {
                return false;
            };
            let center2 = pad_world_pos(fp2, p2);
            let local: Vec<PointNm> = poly1
                .into_iter()
                .map(|pt| pad_local_doubled_from_world(fp2, center2, pt))
                .collect();
            polygon_intersects_aabb(&local, -width.0, -height.0, width.0, height.0)
        }
    }
}

/// Check if a pad touches a filled zone polygon.
pub fn pad_touches_polygon(fp: &FootprintInstance, pad: &PadDef, poly: &[PointNm]) -> bool {
    if let Some((a, b, r)) = pad_capsule_world(fp, pad) {
        return capsule_touches_polygon(a, b, r, poly);
    }
    let PadShapeNm::Rect { width, height } = pad.shape else {
        return false;
    };
    let center = pad_world_pos(fp, pad);
    let local: Vec<PointNm> = poly
        .iter()
        .map(|&pt| pad_local_doubled_from_world(fp, center, pt))
        .collect();
    polygon_intersects_aabb(&local, -width.0, -height.0, width.0, height.0)
}

/// Exact point-in-polygon check (boundary inclusive, ray casting in `i128`).
pub fn point_in_polygon(pt: PointNm, poly: &[PointNm]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let n = poly.len();
    for i in 0..n {
        let j = (i + 1) % n;
        if point_on_segment(pt, poly[i], poly[j]) {
            return true;
        }
    }
    let px = pt.x.0 as i128;
    let py = pt.y.0 as i128;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i].x.0 as i128;
        let yi = poly[i].y.0 as i128;
        let xj = poly[j].x.0 as i128;
        let yj = poly[j].y.0 as i128;
        if (yi > py) != (yj > py) {
            let dy = yj - yi;
            let lhs = (px - xi) * dy;
            let rhs = (xj - xi) * (py - yi);
            let crosses = if dy > 0 { lhs < rhs } else { lhs > rhs };
            if crosses {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Check if a segment `[a, b]` intersects or lies inside polygon `poly`.
pub fn segment_touches_polygon(a: PointNm, b: PointNm, poly: &[PointNm]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    if point_in_polygon(a, poly) || point_in_polygon(b, poly) {
        return true;
    }
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        if segments_intersect(a, b, poly[i], poly[j]) {
            return true;
        }
    }
    false
}

/// Check if capsule `[a, b]` with `radius_nm` touches/overlaps filled polygon `poly`.
pub fn capsule_touches_polygon(a: PointNm, b: PointNm, radius_nm: i64, poly: &[PointNm]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let radius = radius_nm.max(0);
    if segment_touches_polygon(a, b, poly) {
        return true;
    }
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        if segments_within(a, b, poly[i], poly[j], radius) {
            return true;
        }
    }
    false
}

/// Check if two filled polygons intersect or overlap (boundary inclusive).
pub fn polygons_intersect(p1: &[PointNm], p2: &[PointNm]) -> bool {
    if p1.len() < 3 || p2.len() < 3 {
        return false;
    }
    if point_in_polygon(p1[0], p2) || point_in_polygon(p2[0], p1) {
        return true;
    }
    for i in 0..p1.len() {
        let a0 = p1[i];
        let a1 = p1[(i + 1) % p1.len()];
        for j in 0..p2.len() {
            let b0 = p2[j];
            let b1 = p2[(j + 1) % p2.len()];
            if segments_intersect(a0, a1, b0, b1) {
                return true;
            }
        }
    }
    false
}

/// Check if an axis-aligned rectangle overlaps/intersects a polygon.
pub fn polygon_intersects_aabb(
    poly: &[PointNm],
    min_x: i64,
    min_y: i64,
    max_x: i64,
    max_y: i64,
) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let corners = [
        PointNm::new(Nm(min_x), Nm(min_y)),
        PointNm::new(Nm(max_x), Nm(min_y)),
        PointNm::new(Nm(max_x), Nm(max_y)),
        PointNm::new(Nm(min_x), Nm(max_y)),
    ];
    if poly
        .iter()
        .any(|&p| point_in_aabb(p, min_x, min_y, max_x, max_y))
    {
        return true;
    }
    if corners.iter().any(|&c| point_in_polygon(c, poly)) {
        return true;
    }
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        for e in 0..4 {
            if segments_intersect(a, b, corners[e], corners[(e + 1) % 4]) {
                return true;
            }
        }
    }
    false
}

/// Contact point for two intersecting capsules, rounded to integer nm.
pub fn capsule_capsule_contact_point(
    a1: PointNm,
    a2: PointNm,
    r1: i64,
    b1: PointNm,
    b2: PointNm,
    r2: i64,
) -> Option<PointNm> {
    if !segments_within(a1, a2, b1, b2, r1.saturating_add(r2)) {
        return None;
    }
    if let Some(p) = segment_intersection_point(a1, a2, b1, b2) {
        return Some(p);
    }
    let (pa, pb) = closest_points_segments(a1, a2, b1, b2);
    let dx = (pb.x.0 - pa.x.0) as f64;
    let dy = (pb.y.0 - pa.y.0) as f64;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= f64::EPSILON || r1 <= 0 {
        return Some(pa);
    }
    let step = (r1 as f64).min(dist) / dist;
    Some(PointNm::new(
        Nm(pa.x.0 + (dx * step).round() as i64),
        Nm(pa.y.0 + (dy * step).round() as i64),
    ))
}

/// Contact point between a capsule and a filled polygon, rounded to integer nm.
pub fn capsule_polygon_contact_point(
    a: PointNm,
    b: PointNm,
    radius_nm: i64,
    poly: &[PointNm],
) -> Option<PointNm> {
    if !capsule_touches_polygon(a, b, radius_nm, poly) {
        return None;
    }
    if point_in_polygon(a, poly) {
        return Some(a);
    }
    if point_in_polygon(b, poly) {
        return Some(b);
    }
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        if let Some(p) = segment_intersection_point(a, b, poly[i], poly[j]) {
            return Some(p);
        }
    }
    let mut best: Option<(f64, PointNm)> = None;
    for i in 0..poly.len() {
        let j = (i + 1) % poly.len();
        let (pa, pb) = closest_points_segments(a, b, poly[i], poly[j]);
        let dx = (pa.x.0 - pb.x.0) as f64;
        let dy = (pa.y.0 - pb.y.0) as f64;
        let d2 = dx * dx + dy * dy;
        if best.as_ref().is_none_or(|b| d2 < b.0) {
            best = Some((d2, pb));
        }
    }
    best.map(|(_, p)| p)
}

/// Contact point between two filled polygons, rounded to integer nm.
pub fn polygons_contact_point(p1: &[PointNm], p2: &[PointNm]) -> Option<PointNm> {
    if !polygons_intersect(p1, p2) {
        return None;
    }
    for i in 0..p1.len() {
        let a0 = p1[i];
        let a1 = p1[(i + 1) % p1.len()];
        for j in 0..p2.len() {
            let b0 = p2[j];
            let b1 = p2[(j + 1) % p2.len()];
            if let Some(p) = segment_intersection_point(a0, a1, b0, b1) {
                return Some(p);
            }
        }
    }
    for &p in p1 {
        if point_in_polygon(p, p2) {
            return Some(p);
        }
    }
    for &p in p2 {
        if point_in_polygon(p, p1) {
            return Some(p);
        }
    }
    p1.first().copied()
}

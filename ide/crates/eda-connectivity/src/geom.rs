//! Exact integer nanometre 2D geometry helpers for schematic and PCB connectivity.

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

/// Minimum Euclidean distance in nm between point `p` and segment `[a, b]`.
pub fn point_to_segment_distance_nm(p: PointNm, a: PointNm, b: PointNm) -> f64 {
    let abx = (b.x.0 - a.x.0) as f64;
    let aby = (b.y.0 - a.y.0) as f64;
    let len_sq = abx * abx + aby * aby;
    if len_sq == 0.0 {
        let dx = (p.x.0 - a.x.0) as f64;
        let dy = (p.y.0 - a.y.0) as f64;
        return (dx * dx + dy * dy).sqrt();
    }
    let apx = (p.x.0 - a.x.0) as f64;
    let apy = (p.y.0 - a.y.0) as f64;
    let t = ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0);
    let cx = a.x.0 as f64 + t * abx;
    let cy = a.y.0 as f64 + t * aby;
    let dx = p.x.0 as f64 - cx;
    let dy = p.y.0 as f64 - cy;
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

/// Rotate `pt` around `center` using KiCad's Y-down board convention.
pub fn rotate_point_mdeg(pt: PointNm, center: PointNm, angle_mdeg: AngleMillideg) -> PointNm {
    if angle_mdeg.0 == 0 {
        return pt;
    }
    let rad = -angle_mdeg.to_deg().to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let dx = (pt.x.0 - center.x.0) as f64;
    let dy = (pt.y.0 - center.y.0) as f64;
    PointNm::new(
        Nm(center.x.0 + (dx * cos_a - dy * sin_a).round() as i64),
        Nm(center.y.0 + (dx * sin_a + dy * cos_a).round() as i64),
    )
}

/// Absolute board position of a footprint pad, accounting for board side flip and rotation.
pub fn pad_world_pos(fp: &FootprintInstance, pad: &PadDef) -> PointNm {
    let local_x = if fp.side == BoardSide::Back {
        -pad.offset.x.0
    } else {
        pad.offset.x.0
    };
    let unrotated = PointNm::new(Nm(fp.pos.x.0 + local_x), Nm(fp.pos.y.0 + pad.offset.y.0));
    rotate_point_mdeg(unrotated, fp.pos, fp.rotation_mdeg)
}

/// Check if a pad spans a given copper layer.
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

/// Check if a via spans a given copper layer.
pub fn via_spans_layer(via: &ViaDef, layer: Layer) -> bool {
    if !layer.is_copper() {
        return false;
    }
    let rank = |l: Layer| match l {
        Layer::TopCopper => 0,
        Layer::InnerCopper1 => 1,
        Layer::InnerCopper2 => 2,
        Layer::InnerCopper3 => 3,
        Layer::InnerCopper4 => 4,
        Layer::BottomCopper => 5,
        _ => 99,
    };
    let r = rank(layer);
    let r1 = rank(via.start_layer);
    let r2 = rank(via.end_layer);
    r >= r1.min(r2) && r <= r1.max(r2)
}

/// Check whether a track segment `[a, b]` with `half_width_nm` touches or overlaps a pad.
pub fn segment_touches_pad(
    a: PointNm,
    b: PointNm,
    half_width_nm: i64,
    fp: &FootprintInstance,
    pad: &PadDef,
) -> bool {
    let center = pad_world_pos(fp, pad);
    let hw = half_width_nm.max(0) as f64;
    match pad.shape {
        PadShapeNm::Circle { diameter } => {
            let r = (diameter.0 as f64) * 0.5;
            point_to_segment_distance_nm(center, a, b) <= r + hw
        }
        PadShapeNm::Rect { width, height } | PadShapeNm::Oval { width, height } => {
            // Transform segment endpoints into pad-local unrotated frame
            let inv_angle = AngleMillideg((360_000 - fp.rotation_mdeg.0).rem_euclid(360_000));
            let la = rotate_point_mdeg(a, center, inv_angle);
            let lb = rotate_point_mdeg(b, center, inv_angle);
            let rx = (width.0 as f64) * 0.5 + hw;
            let ry = (height.0 as f64) * 0.5 + hw;
            segment_intersects_aabb(la, lb, center, rx, ry)
        }
    }
}

/// Check whether a circle at `pt` with radius `r_nm` touches a pad.
pub fn circle_touches_pad(pt: PointNm, r_nm: i64, fp: &FootprintInstance, pad: &PadDef) -> bool {
    segment_touches_pad(pt, pt, r_nm, fp, pad)
}

fn segment_intersects_aabb(
    a: PointNm,
    b: PointNm,
    center: PointNm,
    half_w: f64,
    half_h: f64,
) -> bool {
    let min_x = center.x.0 as f64 - half_w;
    let max_x = center.x.0 as f64 + half_w;
    let min_y = center.y.0 as f64 - half_h;
    let max_y = center.y.0 as f64 + half_h;

    let mut t0 = 0.0_f64;
    let mut t1 = 1.0_f64;
    let dx = (b.x.0 - a.x.0) as f64;
    let dy = (b.y.0 - a.y.0) as f64;
    let ax = a.x.0 as f64;
    let ay = a.y.0 as f64;

    let checks = [
        (-dx, ax - min_x),
        (dx, max_x - ax),
        (-dy, ay - min_y),
        (dy, max_y - ay),
    ];
    for (p, q) in checks {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return false;
                }
                if r > t0 {
                    t0 = r;
                }
            } else {
                if r < t0 {
                    return false;
                }
                if r < t1 {
                    t1 = r;
                }
            }
        }
    }
    t0 <= t1
}

/// Exact point-in-polygon check (ray casting) in `i128`.
pub fn point_in_polygon(pt: PointNm, poly: &[PointNm]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let px = pt.x.0 as i128;
    let py = pt.y.0 as i128;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i].x.0 as i128;
        let yi = poly[i].y.0 as i128;
        let xj = poly[j].x.0 as i128;
        let yj = poly[j].y.0 as i128;

        if point_on_segment(pt, poly[j], poly[i]) {
            return true;
        }
        let intersects = ((yi > py) != (yj > py))
            && ((px - xi) * (yj - yi) < (xj - xi) * (py - yi) * if yj > yi { 1 } else { -1 }
                || false);
        // Use exact sign-safe cross-multiplication:
        if (yi > py) != (yj > py) {
            let lhs = (px - xi) * (yj - yi);
            let rhs = (xj - xi) * (py - yi);
            let cond = if yj > yi { lhs < rhs } else { lhs > rhs };
            if cond {
                inside = !inside;
            }
        }
        let _ = intersects;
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

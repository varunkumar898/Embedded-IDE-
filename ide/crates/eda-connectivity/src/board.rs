//! Board-level copper connectivity solver:
//! - Computes connected copper islands per layer, through vias, through-hole pads,
//!   stackup-aware SMD/T/H pads, and each filled zone polygon.
//! - Detects shorts between distinct nets with a precise contact location.
//! - Computes deterministic Prim's MST opens (ratsnest).
//! - Detects dangling track endpoints and isolated copper islands.

use crate::geom::{
    capsule_capsule_contact_point, capsule_polygon_contact_point, capsule_touches_polygon,
    circle_touches_pad, pad_capsule_world, pad_touches_polygon, pad_world_polygon, pad_world_pos,
    pads_touch, point_on_segment, point_segment_within, polygons_contact_point, polygons_intersect,
    segment_touches_pad, segments_within,
};
use eda_model::{
    BoardSide, CopperZone, DesignDocument, FootprintId, FootprintInstance, Layer, NetId, PadDef,
    PadId, PadTypeNm, PointNm, TrackId, TrackSegment, ViaDef, ViaId, ZoneId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CopperObjectRef {
    Pad {
        footprint_id: FootprintId,
        pad_id: PadId,
        ref_des: String,
        pad_number: String,
    },
    Track(TrackId),
    Via(ViaId),
    Zone(ZoneId),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopperIsland {
    pub id: usize,
    pub layers: BTreeSet<Layer>,
    pub net_ids: BTreeSet<NetId>,
    pub objects: Vec<CopperObjectRef>,
    pub location: PointNm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopperShort {
    pub island_id: usize,
    pub net_ids: Vec<NetId>,
    pub net_names: Vec<String>,
    pub layers: Vec<Layer>,
    pub location: PointNm,
    pub objects: Vec<CopperObjectRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetOpen {
    pub net_id: NetId,
    pub net_name: String,
    pub from_footprint: FootprintId,
    pub from_pad: PadId,
    pub from_pos: PointNm,
    pub to_footprint: FootprintId,
    pub to_pad: PadId,
    pub to_pos: PointNm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanglingTrack {
    pub track_id: TrackId,
    pub net_id: Option<NetId>,
    pub layer: Layer,
    pub endpoint: PointNm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsolatedCopper {
    pub island_id: usize,
    pub net_ids: Vec<NetId>,
    pub layers: Vec<Layer>,
    pub location: PointNm,
    pub objects: Vec<CopperObjectRef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BoardConnectivity {
    pub islands: Vec<CopperIsland>,
    pub shorts: Vec<CopperShort>,
    pub opens: Vec<NetOpen>,
    pub dangling_tracks: Vec<DanglingTrack>,
    pub isolated_copper: Vec<IsolatedCopper>,
}

struct CopperNode<'a> {
    obj: CopperObjectRef,
    net_id: Option<NetId>,
    layers: BTreeSet<Layer>,
    pos: PointNm,
    kind: CopperNodeKind<'a>,
}

enum CopperNodeKind<'a> {
    Pad(&'a FootprintInstance, &'a PadDef),
    Track(&'a TrackSegment),
    Via(&'a ViaDef),
    Zone(&'a [PointNm]),
}

struct UnionFind {
    parent: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }
    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

fn pad_copper_layers(pad: &PadDef, active: &[Layer]) -> BTreeSet<Layer> {
    match pad.pad_type {
        PadTypeNm::NpTh { .. } => BTreeSet::new(),
        PadTypeNm::Smd => {
            if pad.layer.is_copper() && active.contains(&pad.layer) {
                [pad.layer].into_iter().collect()
            } else {
                BTreeSet::new()
            }
        }
        PadTypeNm::ThroughHole { .. } => active.iter().copied().collect(),
    }
}

fn via_copper_layers(via: &ViaDef, active: &[Layer]) -> BTreeSet<Layer> {
    let (Some(a), Some(b)) = (via.start_layer.copper_rank(), via.end_layer.copper_rank()) else {
        return BTreeSet::new();
    };
    let (lo, hi) = (a.min(b), a.max(b));
    active
        .iter()
        .copied()
        .filter(|l| l.copper_rank().is_some_and(|r| r >= lo && r <= hi))
        .collect()
}

pub fn solve_board_connectivity(doc: &DesignDocument) -> BoardConnectivity {
    let active_copper = doc.board.stackup.copper_layers();
    let mut nodes: Vec<CopperNode<'_>> = Vec::new();
    let mut pad_node_indices: BTreeMap<(FootprintId, PadId), usize> = BTreeMap::new();

    for (&fp_id, fp) in &doc.board.footprints {
        for pad in &fp.pads {
            let layers = pad_copper_layers(pad, &active_copper);
            if layers.is_empty() {
                continue;
            }
            let idx = nodes.len();
            pad_node_indices.insert((fp_id, pad.id), idx);
            nodes.push(CopperNode {
                obj: CopperObjectRef::Pad {
                    footprint_id: fp_id,
                    pad_id: pad.id,
                    ref_des: fp.ref_des.clone(),
                    pad_number: pad.number.clone(),
                },
                net_id: pad.net_id,
                layers,
                pos: pad_world_pos(fp, pad),
                kind: CopperNodeKind::Pad(fp, pad),
            });
        }
    }

    for (&tid, tr) in &doc.board.tracks {
        if !tr.layer.is_copper() || !active_copper.contains(&tr.layer) {
            continue;
        }
        let layers = [tr.layer].into_iter().collect();
        nodes.push(CopperNode {
            obj: CopperObjectRef::Track(tid),
            net_id: tr.net_id,
            layers,
            pos: tr.start,
            kind: CopperNodeKind::Track(tr),
        });
    }

    for (&vid, via) in &doc.board.vias {
        let layers = via_copper_layers(via, &active_copper);
        if layers.is_empty() {
            continue;
        }
        nodes.push(CopperNode {
            obj: CopperObjectRef::Via(vid),
            net_id: via.net_id,
            layers,
            pos: via.pos,
            kind: CopperNodeKind::Via(via),
        });
    }

    for (&zid, zone) in &doc.board.zones {
        if !zone.layer.is_copper() || !active_copper.contains(&zone.layer) {
            continue;
        }
        for poly in &zone.filled_polygons {
            if poly.len() < 3 {
                continue;
            }
            let layers = [zone.layer].into_iter().collect();
            nodes.push(CopperNode {
                obj: CopperObjectRef::Zone(zid),
                net_id: zone.net_id,
                layers,
                pos: poly[0],
                kind: CopperNodeKind::Zone(poly.as_slice()),
            });
        }
    }

    let n = nodes.len();
    let mut uf = UnionFind::new(n);
    for i in 0..n {
        for j in (i + 1)..n {
            if nodes[i].layers.is_disjoint(&nodes[j].layers) {
                continue;
            }
            if copper_nodes_touch(&nodes[i], &nodes[j]) {
                uf.union(i, j);
            }
        }
    }

    let mut raw_groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        raw_groups.entry(uf.find(i)).or_default().push(i);
    }
    let mut groups: Vec<Vec<usize>> = raw_groups.into_values().collect();
    for m in &mut groups {
        m.sort_unstable();
    }
    groups.sort_by_key(|m| m.first().copied().unwrap_or(usize::MAX));

    let mut islands = Vec::new();
    let mut shorts = Vec::new();
    let mut isolated_copper = Vec::new();
    let mut island_of_node = vec![0usize; n];

    for (island_id, members) in groups.into_iter().enumerate() {
        let mut layers = BTreeSet::new();
        let mut net_ids = BTreeSet::new();
        let mut object_set = BTreeSet::new();
        let mut has_pad = false;

        for &idx in &members {
            island_of_node[idx] = island_id;
            layers.extend(&nodes[idx].layers);
            if let Some(nid) = nodes[idx].net_id {
                net_ids.insert(nid);
            }
            if matches!(nodes[idx].kind, CopperNodeKind::Pad(_, _)) {
                has_pad = true;
            }
            object_set.insert(nodes[idx].obj.clone());
        }
        let objects: Vec<CopperObjectRef> = object_set.into_iter().collect();
        let location = nodes[members[0]].pos;

        if net_ids.len() >= 2 {
            let mut short_location = location;
            'pair: for ai in 0..members.len() {
                for bi in (ai + 1)..members.len() {
                    let a = &nodes[members[ai]];
                    let b = &nodes[members[bi]];
                    // Detect shorts even when touching copper has no net_id,
                    // as long as the island contains multiple distinct net_ids.
                    let na = a.net_id;
                    let nb = b.net_id;
                    if na == nb || a.layers.is_disjoint(&b.layers) {
                        // If both have no net_id, they don't create a net short,
                        // but we still need to check for contact location tracking.
                        if na.is_none() && nb.is_none() {
                            // Both floating: skip net short but still track contact
                            // if it might help identify the short later.
                            if copper_nodes_touch(a, b) {
                                short_location = node_contact_point(a, b).unwrap_or(a.pos);
                                break 'pair;
                            }
                            continue;
                        }
                        continue;
                    }
                    if copper_nodes_touch(a, b) {
                        short_location = node_contact_point(a, b).unwrap_or(a.pos);
                        break 'pair;
                    }
                }
            }
            let net_vec: Vec<NetId> = net_ids.iter().copied().collect();
            let net_names: Vec<String> = net_vec
                .iter()
                .map(|nid| doc.net_name(Some(*nid)).to_string())
                .collect();
            shorts.push(CopperShort {
                island_id,
                net_ids: net_vec,
                net_names,
                layers: layers.iter().copied().collect(),
                location: short_location,
                objects: objects.clone(),
            });
        }

        if !has_pad && !objects.is_empty() {
            isolated_copper.push(IsolatedCopper {
                island_id,
                net_ids: net_ids.iter().copied().collect(),
                layers: layers.iter().copied().collect(),
                location,
                objects: objects.clone(),
            });
        }

        islands.push(CopperIsland {
            id: island_id,
            layers,
            net_ids,
            objects,
            location,
        });
    }

    // Deterministic Prim's MST opens per net across distinct copper islands.
    #[derive(Clone)]
    struct PadEntry {
        fp: FootprintId,
        pad: PadId,
        pos: PointNm,
        island: usize,
    }
    type EdgeKey = (i128, u64, u64, u64, u64);
    type EdgeCandidate = (EdgeKey, usize, PadEntry, PadEntry);
    let mut pads_by_net: BTreeMap<NetId, Vec<PadEntry>> = BTreeMap::new();
    for (&(fp_id, pad_id), &node_idx) in &pad_node_indices {
        if let Some(nid) = nodes[node_idx].net_id {
            pads_by_net.entry(nid).or_default().push(PadEntry {
                fp: fp_id,
                pad: pad_id,
                pos: nodes[node_idx].pos,
                island: island_of_node[node_idx],
            });
        }
    }

    let mut opens = Vec::new();
    for (net_id, pads) in pads_by_net {
        if pads.len() < 2 {
            continue;
        }
        let mut by_island: BTreeMap<usize, Vec<PadEntry>> = BTreeMap::new();
        for p in pads {
            by_island.entry(p.island).or_default().push(p);
        }
        if by_island.len() <= 1 {
            continue;
        }
        let island_list: Vec<Vec<PadEntry>> = by_island.into_values().collect();
        let m = island_list.len();
        let mut in_tree = vec![false; m];
        in_tree[0] = true;
        for _ in 1..m {
            let mut best: Option<EdgeCandidate> = None;
            for i in 0..m {
                if !in_tree[i] {
                    continue;
                }
                for j in 0..m {
                    if in_tree[j] {
                        continue;
                    }
                    for p1 in &island_list[i] {
                        for p2 in &island_list[j] {
                            let d2 = p1.pos.distance_sq_i128(p2.pos);
                            let key = (d2, p1.fp.0, p1.pad.0, p2.fp.0, p2.pad.0);
                            if best.as_ref().is_none_or(|b| key < b.0) {
                                best = Some((key, j, p1.clone(), p2.clone()));
                            }
                        }
                    }
                }
            }
            if let Some((_, next_j, p1, p2)) = best {
                in_tree[next_j] = true;
                opens.push(NetOpen {
                    net_id,
                    net_name: doc.net_name(Some(net_id)).to_string(),
                    from_footprint: p1.fp,
                    from_pad: p1.pad,
                    from_pos: p1.pos,
                    to_footprint: p2.fp,
                    to_pad: p2.pad,
                    to_pos: p2.pos,
                });
            }
        }
    }
    opens.sort_by_key(|o| {
        (
            o.net_id,
            o.from_footprint,
            o.from_pad,
            o.to_footprint,
            o.to_pad,
        )
    });

    // Dangling track endpoints: a track end that touches no other copper on its layer.
    let mut dangling_tracks = Vec::new();
    for (idx, node) in nodes.iter().enumerate() {
        let CopperNodeKind::Track(tr) = node.kind else {
            continue;
        };
        let endpoints: Vec<PointNm> = if tr.start == tr.end {
            vec![tr.start]
        } else {
            vec![tr.start, tr.end]
        };
        for endpoint in endpoints {
            let mut connected = false;
            for (other_idx, other) in nodes.iter().enumerate() {
                if other_idx == idx || !other.layers.contains(&tr.layer) {
                    continue;
                }
                if track_tip_touches(tr, endpoint, other) {
                    connected = true;
                    break;
                }
            }
            if !connected {
                dangling_tracks.push(DanglingTrack {
                    track_id: tr.id,
                    net_id: tr.net_id,
                    layer: tr.layer,
                    endpoint,
                });
            }
        }
    }

    BoardConnectivity {
        islands,
        shorts,
        opens,
        dangling_tracks,
        isolated_copper,
    }
}

fn zone_touches_node(poly: &[PointNm], other: &CopperNode<'_>) -> bool {
    match other.kind {
        CopperNodeKind::Track(t) => capsule_touches_polygon(t.start, t.end, t.width_nm.0 / 2, poly),
        CopperNodeKind::Via(v) => capsule_touches_polygon(v.pos, v.pos, v.diameter_nm.0 / 2, poly),
        CopperNodeKind::Pad(fp, pad) => pad_touches_polygon(fp, pad, poly),
        CopperNodeKind::Zone(op) => polygons_intersect(poly, op),
    }
}

fn copper_nodes_touch(a: &CopperNode<'_>, b: &CopperNode<'_>) -> bool {
    match (&a.kind, &b.kind) {
        (CopperNodeKind::Track(t1), CopperNodeKind::Track(t2)) => segments_within(
            t1.start,
            t1.end,
            t2.start,
            t2.end,
            (t1.width_nm.0 + t2.width_nm.0) / 2,
        ),
        (CopperNodeKind::Track(t), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Track(t)) => {
            segment_touches_pad(t.start, t.end, t.width_nm.0 / 2, fp, pad)
        }
        (CopperNodeKind::Track(t), CopperNodeKind::Via(v))
        | (CopperNodeKind::Via(v), CopperNodeKind::Track(t)) => segments_within(
            t.start,
            t.end,
            v.pos,
            v.pos,
            (t.width_nm.0 + v.diameter_nm.0) / 2,
        ),
        (CopperNodeKind::Via(v1), CopperNodeKind::Via(v2)) => segments_within(
            v1.pos,
            v1.pos,
            v2.pos,
            v2.pos,
            (v1.diameter_nm.0 + v2.diameter_nm.0) / 2,
        ),
        (CopperNodeKind::Via(v), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Via(v)) => {
            circle_touches_pad(v.pos, v.diameter_nm.0 / 2, fp, pad)
        }
        (CopperNodeKind::Pad(fp1, p1), CopperNodeKind::Pad(fp2, p2)) => {
            pads_touch(fp1, p1, fp2, p2)
        }
        (CopperNodeKind::Zone(poly), _) => zone_touches_node(poly, b),
        (_, CopperNodeKind::Zone(poly)) => zone_touches_node(poly, a),
    }
}

fn pad_capsule_contact(
    fp: &FootprintInstance,
    pad: &PadDef,
    a: PointNm,
    b: PointNm,
    r: i64,
) -> Option<PointNm> {
    if let Some((pa, pb, pr)) = pad_capsule_world(fp, pad) {
        capsule_capsule_contact_point(a, b, r, pa, pb, pr)
    } else {
        let poly = pad_world_polygon(fp, pad)?;
        capsule_polygon_contact_point(a, b, r, &poly)
    }
}

fn pad_pad_contact(
    fp1: &FootprintInstance,
    p1: &PadDef,
    fp2: &FootprintInstance,
    p2: &PadDef,
) -> Option<PointNm> {
    let cap1 = pad_capsule_world(fp1, p1);
    let cap2 = pad_capsule_world(fp2, p2);
    match (cap1, cap2) {
        (Some((a1, b1, r1)), Some((a2, b2, r2))) => {
            capsule_capsule_contact_point(a1, b1, r1, a2, b2, r2)
        }
        (Some((a, b, r)), None) => pad_capsule_contact(fp2, p2, a, b, r),
        (None, Some((a, b, r))) => pad_capsule_contact(fp1, p1, a, b, r),
        (None, None) => {
            let poly1 = pad_world_polygon(fp1, p1)?;
            let poly2 = pad_world_polygon(fp2, p2)?;
            polygons_contact_point(&poly1, &poly2)
        }
    }
}

fn node_contact_point(a: &CopperNode<'_>, b: &CopperNode<'_>) -> Option<PointNm> {
    match (&a.kind, &b.kind) {
        (CopperNodeKind::Track(t1), CopperNodeKind::Track(t2)) => capsule_capsule_contact_point(
            t1.start,
            t1.end,
            t1.width_nm.0 / 2,
            t2.start,
            t2.end,
            t2.width_nm.0 / 2,
        ),
        (CopperNodeKind::Track(t), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Track(t)) => {
            pad_capsule_contact(fp, pad, t.start, t.end, t.width_nm.0 / 2)
        }
        (CopperNodeKind::Track(t), CopperNodeKind::Via(v))
        | (CopperNodeKind::Via(v), CopperNodeKind::Track(t)) => capsule_capsule_contact_point(
            t.start,
            t.end,
            t.width_nm.0 / 2,
            v.pos,
            v.pos,
            v.diameter_nm.0 / 2,
        ),
        (CopperNodeKind::Via(v1), CopperNodeKind::Via(v2)) => capsule_capsule_contact_point(
            v1.pos,
            v1.pos,
            v1.diameter_nm.0 / 2,
            v2.pos,
            v2.pos,
            v2.diameter_nm.0 / 2,
        ),
        (CopperNodeKind::Via(v), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Via(v)) => {
            pad_capsule_contact(fp, pad, v.pos, v.pos, v.diameter_nm.0 / 2)
        }
        (CopperNodeKind::Pad(fp1, p1), CopperNodeKind::Pad(fp2, p2)) => {
            pad_pad_contact(fp1, p1, fp2, p2)
        }
        (CopperNodeKind::Zone(poly), _) => zone_contact_with(poly, b),
        (_, CopperNodeKind::Zone(poly)) => zone_contact_with(poly, a),
    }
}

fn zone_contact_with(poly: &[PointNm], other: &CopperNode<'_>) -> Option<PointNm> {
    let fallback = poly.first().copied().unwrap_or(PointNm::ZERO);
    match other.kind {
        CopperNodeKind::Track(t) => {
            capsule_polygon_contact_point(t.start, t.end, t.width_nm.0 / 2, poly).or(Some(fallback))
        }
        CopperNodeKind::Via(v) => {
            capsule_polygon_contact_point(v.pos, v.pos, v.diameter_nm.0 / 2, poly)
                .or(Some(fallback))
        }
        CopperNodeKind::Pad(fp, pad) => {
            if let Some((pa, pb, pr)) = pad_capsule_world(fp, pad) {
                capsule_polygon_contact_point(pa, pb, pr, poly)
            } else {
                pad_world_polygon(fp, pad).and_then(|p| polygons_contact_point(&p, poly))
            }
        }
        CopperNodeKind::Zone(op) => polygons_contact_point(poly, op),
    }
}

fn track_tip_touches(tr: &TrackSegment, endpoint: PointNm, other: &CopperNode<'_>) -> bool {
    match other.kind {
        CopperNodeKind::Track(otr) => point_segment_within(
            endpoint,
            otr.start,
            otr.end,
            (tr.width_nm.0 + otr.width_nm.0) / 2,
        ),
        CopperNodeKind::Pad(fp, pad) => circle_touches_pad(endpoint, tr.width_nm.0 / 2, fp, pad),
        CopperNodeKind::Via(v) => point_segment_within(
            endpoint,
            v.pos,
            v.pos,
            (tr.width_nm.0 + v.diameter_nm.0) / 2,
        ),
        CopperNodeKind::Zone(poly) => {
            capsule_touches_polygon(endpoint, endpoint, tr.width_nm.0 / 2, poly)
        }
    }
}

// Keep these public helpers available for downstream consumers/tests.
#[allow(dead_code)]
pub fn point_on_track(p: PointNm, tr: &TrackSegment) -> bool {
    point_on_segment(p, tr.start, tr.end)
}

#[allow(dead_code)]
pub fn zone_outline_contains(zone: &CopperZone, p: PointNm) -> bool {
    zone.filled_polygons
        .iter()
        .any(|poly| crate::geom::point_in_polygon(p, poly))
}

#[allow(dead_code)]
pub fn footprint_side_is_back(fp: &FootprintInstance) -> bool {
    fp.side == BoardSide::Back
}

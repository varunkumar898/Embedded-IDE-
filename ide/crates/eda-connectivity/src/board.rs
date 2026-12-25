//! Board-level copper connectivity solver:
//! - Computes connected copper islands per layer, through vias, through-hole pads, and filled zones
//! - Detects shorts between distinct nets
//! - Computes deterministic Prim's MST opens (ratsnest)
//! - Detects dangling track endpoints and isolated copper islands

use crate::geom::{
    circle_touches_pad, pad_spans_layer, pad_world_pos, point_in_polygon,
    point_to_segment_distance_nm, segment_to_segment_distance_nm, segment_touches_pad,
    segment_touches_polygon, via_spans_layer,
};
use eda_model::{
    DesignDocument, FootprintId, Layer, NetId, PadId, PointNm, TrackId, ViaId, ZoneId,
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
    Pad(&'a eda_model::FootprintInstance, &'a eda_model::PadDef),
    Track(&'a eda_model::TrackSegment),
    Via(&'a eda_model::ViaDef),
    Zone(&'a eda_model::CopperZone),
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

pub fn solve_board_connectivity(doc: &DesignDocument) -> BoardConnectivity {
    let mut nodes: Vec<CopperNode<'_>> = Vec::new();
    let mut pad_node_indices: BTreeMap<(FootprintId, PadId), usize> = BTreeMap::new();

    for (&fp_id, fp) in &doc.board.footprints {
        for pad in &fp.pads {
            let layers: BTreeSet<Layer> = Layer::COPPER_LAYERS
                .iter()
                .copied()
                .filter(|&l| pad_spans_layer(pad, l))
                .collect();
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
        if !tr.layer.is_copper() {
            continue;
        }
        let mut layers = BTreeSet::new();
        layers.insert(tr.layer);
        nodes.push(CopperNode {
            obj: CopperObjectRef::Track(tid),
            net_id: tr.net_id,
            layers,
            pos: tr.start,
            kind: CopperNodeKind::Track(tr),
        });
    }

    for (&vid, via) in &doc.board.vias {
        let layers: BTreeSet<Layer> = Layer::COPPER_LAYERS
            .iter()
            .copied()
            .filter(|&l| via_spans_layer(via, l))
            .collect();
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
        if !zone.layer.is_copper() || zone.filled_polygons.is_empty() {
            continue;
        }
        let mut layers = BTreeSet::new();
        layers.insert(zone.layer);
        let pos = zone.filled_polygons[0]
            .first()
            .copied()
            .unwrap_or(PointNm::ZERO);
        nodes.push(CopperNode {
            obj: CopperObjectRef::Zone(zid),
            net_id: zone.net_id,
            layers,
            pos,
            kind: CopperNodeKind::Zone(zone),
        });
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

    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        groups.entry(uf.find(i)).or_default().push(i);
    }

    let mut islands = Vec::new();
    let mut shorts = Vec::new();
    let mut isolated_copper = Vec::new();
    let mut island_of_node = vec![0usize; n];

    for (island_id, (_, members)) in groups.into_iter().enumerate() {
        let mut layers = BTreeSet::new();
        let mut net_ids = BTreeSet::new();
        let mut objects = Vec::new();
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
            objects.push(nodes[idx].obj.clone());
        }

        if net_ids.len() >= 2 {
            let net_vec: Vec<NetId> = net_ids.iter().copied().collect();
            let net_names: Vec<String> = net_vec
                .iter()
                .map(|nid| doc.net_name(Some(*nid)).to_string())
                .collect();
            let loc = nodes[members[0]].pos;
            shorts.push(CopperShort {
                island_id,
                net_ids: net_vec,
                net_names,
                layers: layers.iter().copied().collect(),
                location: loc,
                objects: objects.clone(),
            });
        }

        if !has_pad && !objects.is_empty() {
            isolated_copper.push(IsolatedCopper {
                island_id,
                net_ids: net_ids.iter().copied().collect(),
                layers: layers.iter().copied().collect(),
                objects: objects.clone(),
            });
        }

        islands.push(CopperIsland {
            id: island_id,
            layers,
            net_ids,
            objects,
        });
    }

    // Deterministic Prim's MST opens per net across distinct copper islands.
    let mut pads_by_net: BTreeMap<NetId, Vec<(FootprintId, PadId, PointNm, usize)>> =
        BTreeMap::new();
    for (&(fp_id, pad_id), &node_idx) in &pad_node_indices {
        if let Some(nid) = nodes[node_idx].net_id {
            pads_by_net.entry(nid).or_default().push((
                fp_id,
                pad_id,
                nodes[node_idx].pos,
                island_of_node[node_idx],
            ));
        }
    }

    let mut opens = Vec::new();
    for (net_id, pads) in pads_by_net {
        if pads.len() < 2 {
            continue;
        }
        // Group pads by island; if all pads share one island, net is 100% routed.
        let mut unique_islands: BTreeMap<usize, Vec<(FootprintId, PadId, PointNm)>> =
            BTreeMap::new();
        for (fp_id, pad_id, pos, isl) in pads {
            unique_islands
                .entry(isl)
                .or_default()
                .push((fp_id, pad_id, pos));
        }
        if unique_islands.len() <= 1 {
            continue;
        }

        type PadNode = (FootprintId, PadId, PointNm);
        type MstCandidate = (i128, usize, PadNode, PadNode);

        let island_list: Vec<Vec<PadNode>> = unique_islands.into_values().collect();
        let m = island_list.len();
        let mut in_tree = vec![false; m];
        in_tree[0] = true;

        for _ in 1..m {
            let mut best: Option<MstCandidate> = None;
            for (i, &is_in) in in_tree.iter().enumerate() {
                if !is_in {
                    continue;
                }
                for (j, &j_in) in in_tree.iter().enumerate() {
                    if j_in {
                        continue;
                    }
                    for &p1 in &island_list[i] {
                        for &p2 in &island_list[j] {
                            let d2 = p1.2.distance_sq_i128(p2.2);
                            if best.as_ref().is_none_or(|b| d2 < b.0) {
                                best = Some((d2, j, p1, p2));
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
                    from_footprint: p1.0,
                    from_pad: p1.1,
                    from_pos: p1.2,
                    to_footprint: p2.0,
                    to_pad: p2.1,
                    to_pos: p2.2,
                });
            }
        }
    }

    // Dangling track endpoints: an endpoint that touches no other track, pad, via, or filled zone.
    let mut dangling_tracks = Vec::new();
    for (idx, node) in nodes.iter().enumerate() {
        let CopperNodeKind::Track(tr) = node.kind else {
            continue;
        };
        for &endpoint in &[tr.start, tr.end] {
            let mut connected = false;
            for (other_idx, other) in nodes.iter().enumerate() {
                if other_idx == idx || !other.layers.contains(&tr.layer) {
                    continue;
                }
                let touches = match other.kind {
                    CopperNodeKind::Track(otr) => {
                        let tol = (tr.width_nm.0.max(otr.width_nm.0) as f64) * 0.5;
                        point_to_segment_distance_nm(endpoint, otr.start, otr.end) <= tol
                    }
                    CopperNodeKind::Pad(fp, pad) => {
                        segment_touches_pad(endpoint, endpoint, tr.width_nm.0 / 2, fp, pad)
                    }
                    CopperNodeKind::Via(via) => {
                        let tol = (tr.width_nm.0 as f64 + via.diameter_nm.0 as f64) * 0.5;
                        (endpoint.distance_sq_i128(via.pos) as f64).sqrt() <= tol
                    }
                    CopperNodeKind::Zone(zone) => zone
                        .filled_polygons
                        .iter()
                        .any(|poly| point_in_polygon(endpoint, poly)),
                };
                if touches {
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

fn copper_nodes_touch(a: &CopperNode<'_>, b: &CopperNode<'_>) -> bool {
    match (&a.kind, &b.kind) {
        (CopperNodeKind::Track(t1), CopperNodeKind::Track(t2)) => {
            let dist = segment_to_segment_distance_nm(t1.start, t1.end, t2.start, t2.end);
            let sum_half = (t1.width_nm.0 as f64 + t2.width_nm.0 as f64) * 0.5;
            dist <= sum_half
        }
        (CopperNodeKind::Track(t), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Track(t)) => {
            segment_touches_pad(t.start, t.end, t.width_nm.0 / 2, fp, pad)
        }
        (CopperNodeKind::Track(t), CopperNodeKind::Via(v))
        | (CopperNodeKind::Via(v), CopperNodeKind::Track(t)) => {
            let dist = point_to_segment_distance_nm(v.pos, t.start, t.end);
            let sum_half = (t.width_nm.0 as f64 + v.diameter_nm.0 as f64) * 0.5;
            dist <= sum_half
        }
        (CopperNodeKind::Via(v1), CopperNodeKind::Via(v2)) => {
            let d2 = v1.pos.distance_sq_i128(v2.pos) as f64;
            let sum_r = (v1.diameter_nm.0 as f64 + v2.diameter_nm.0 as f64) * 0.5;
            d2 <= sum_r * sum_r
        }
        (CopperNodeKind::Via(v), CopperNodeKind::Pad(fp, pad))
        | (CopperNodeKind::Pad(fp, pad), CopperNodeKind::Via(v)) => {
            circle_touches_pad(v.pos, v.diameter_nm.0 / 2, fp, pad)
        }
        (CopperNodeKind::Pad(fp1, p1), CopperNodeKind::Pad(fp2, p2)) => {
            let pos1 = pad_world_pos(fp1, p1);
            circle_touches_pad(pos1, 0, fp2, p2)
        }
        (CopperNodeKind::Zone(z), _) => zone_touches_other(z, b),
        (_, CopperNodeKind::Zone(z)) => zone_touches_other(z, a),
    }
}

fn zone_touches_other(zone: &eda_model::CopperZone, other: &CopperNode<'_>) -> bool {
    for poly in &zone.filled_polygons {
        let touches = match other.kind {
            CopperNodeKind::Track(t) => segment_touches_polygon(t.start, t.end, poly),
            CopperNodeKind::Pad(fp, pad) => point_in_polygon(pad_world_pos(fp, pad), poly),
            CopperNodeKind::Via(v) => point_in_polygon(v.pos, poly),
            CopperNodeKind::Zone(oz) => oz
                .filled_polygons
                .iter()
                .any(|opoly| opoly.iter().any(|&pt| point_in_polygon(pt, poly))),
        };
        if touches {
            return true;
        }
    }
    false
}

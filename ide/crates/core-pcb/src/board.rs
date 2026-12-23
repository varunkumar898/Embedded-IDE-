//! PCB Board, Stackup, Traces, Vias, Net Classes, and Ratsnest.

use crate::footprint::{PadType, PcbFootprint};
use crate::geometry::{Point2D, Segment2D};
use crate::layer::{LayerVisibility, PcbLayer, StackupDefinition};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardOutline {
    pub width: f64,  // mm
    pub height: f64, // mm
    pub corner_radius: f64,
}

impl Default for BoardOutline {
    fn default() -> Self {
        Self {
            width: 100.0,
            height: 80.0,
            corner_radius: 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetClass {
    pub name: String,
    pub trace_width: f64,
    pub clearance: f64,
    pub via_drill: f64,
    pub via_diameter: f64,
}

impl NetClass {
    pub fn signal() -> Self {
        Self {
            name: "Signal".into(),
            trace_width: 0.25,  // 0.25 mm standard signal width
            clearance: 0.20,    // 0.20 mm standard clearance
            via_drill: 0.30,    // 0.30 mm via drill
            via_diameter: 0.60, // 0.60 mm annular pad
        }
    }

    pub fn power() -> Self {
        Self {
            name: "Power".into(),
            trace_width: 0.50, // 0.50 mm power trace
            clearance: 0.30,   // 0.30 mm power clearance
            via_drill: 0.40,
            via_diameter: 0.80,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbTrace {
    pub id: usize,
    pub net: String,
    pub layer: PcbLayer,
    pub start: Point2D,
    pub end: Point2D,
    pub width: f64,
}

impl PcbTrace {
    pub fn as_segment(&self) -> Segment2D {
        Segment2D::new(self.start, self.end)
    }

    pub fn length(&self) -> f64 {
        self.start.distance_to(self.end)
    }
}

fn default_via_start_layer() -> PcbLayer {
    PcbLayer::TopCopper
}

fn default_via_end_layer() -> PcbLayer {
    PcbLayer::BottomCopper
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbVia {
    pub id: usize,
    pub net: String,
    pub pos: Point2D,
    pub drill_diameter: f64,
    pub pad_diameter: f64,
    #[serde(default = "default_via_start_layer")]
    pub start_layer: PcbLayer,
    #[serde(default = "default_via_end_layer")]
    pub end_layer: PcbLayer,
}

impl PcbVia {
    /// Check whether this via spans across a given copper layer
    pub fn spans_layer(&self, layer: PcbLayer) -> bool {
        if !layer.is_copper() {
            return false;
        }
        // Through-hole via spans all copper layers
        if (self.start_layer == PcbLayer::TopCopper && self.end_layer == PcbLayer::BottomCopper)
            || (self.start_layer == PcbLayer::BottomCopper && self.end_layer == PcbLayer::TopCopper)
        {
            return true;
        }
        // Microvia or blind/buried via
        self.start_layer == layer || self.end_layer == layer
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RatsnestConnection {
    pub net: String,
    pub from_comp: String,
    pub from_pad: String,
    pub from_pos: Point2D,
    pub to_comp: String,
    pub to_pad: String,
    pub to_pos: Point2D,
    pub is_routed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbBoard {
    pub outline: BoardOutline,
    pub footprints: Vec<PcbFootprint>,
    pub traces: Vec<PcbTrace>,
    pub vias: Vec<PcbVia>,
    pub net_classes: HashMap<String, NetClass>,
    pub net_class_assignments: HashMap<String, String>, // net -> class name
    pub ratsnest: Vec<RatsnestConnection>,
    pub layer_visibility: LayerVisibility,
    pub active_layer: PcbLayer,
    pub stackup: StackupDefinition,
    pub grid_step: f64, // mm (e.g. 0.5 mm)
    pub snap_to_grid: bool,
    pub next_id: usize,
}

impl Default for PcbBoard {
    fn default() -> Self {
        let mut net_classes = HashMap::new();
        net_classes.insert("Signal".into(), NetClass::signal());
        net_classes.insert("Power".into(), NetClass::power());

        Self {
            outline: BoardOutline::default(),
            footprints: Vec::new(),
            traces: Vec::new(),
            vias: Vec::new(),
            net_classes,
            net_class_assignments: HashMap::new(),
            ratsnest: Vec::new(),
            layer_visibility: LayerVisibility::default(),
            active_layer: PcbLayer::TopCopper,
            stackup: StackupDefinition::default(),
            grid_step: 0.50,
            snap_to_grid: true,
            next_id: 1,
        }
    }
}

impl PcbBoard {
    pub fn new(width: f64, height: f64) -> Self {
        let mut board = Self::default();
        board.outline.width = width;
        board.outline.height = height;
        board
    }

    pub fn snap(&self, pos: Point2D) -> Point2D {
        if !self.snap_to_grid || self.grid_step <= 0.0 {
            return pos;
        }
        let sx = (pos.x / self.grid_step).round() * self.grid_step;
        let sy = (pos.y / self.grid_step).round() * self.grid_step;
        Point2D::new(sx, sy)
    }

    pub fn add_footprint(&mut self, mut fp: PcbFootprint) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        fp.id = id;
        self.footprints.push(fp);
        self.update_ratsnest_connectivity();
        id
    }

    pub fn add_trace(
        &mut self,
        net: &str,
        layer: PcbLayer,
        start: Point2D,
        end: Point2D,
        width: f64,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.traces.push(PcbTrace {
            id,
            net: net.to_string(),
            layer,
            start,
            end,
            width,
        });
        self.update_ratsnest_connectivity();
        id
    }

    pub fn add_via(
        &mut self,
        net: &str,
        pos: Point2D,
        drill_diameter: f64,
        pad_diameter: f64,
    ) -> usize {
        self.add_multilayer_via(
            net,
            pos,
            drill_diameter,
            pad_diameter,
            PcbLayer::TopCopper,
            PcbLayer::BottomCopper,
        )
    }

    pub fn add_multilayer_via(
        &mut self,
        net: &str,
        pos: Point2D,
        drill_diameter: f64,
        pad_diameter: f64,
        start_layer: PcbLayer,
        end_layer: PcbLayer,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.vias.push(PcbVia {
            id,
            net: net.to_string(),
            pos,
            drill_diameter,
            pad_diameter,
            start_layer,
            end_layer,
        });
        self.update_ratsnest_connectivity();
        id
    }

    pub fn remove_trace(&mut self, id: usize) {
        self.traces.retain(|t| t.id != id);
        self.update_ratsnest_connectivity();
    }

    pub fn remove_via(&mut self, id: usize) {
        self.vias.retain(|v| v.id != id);
        self.update_ratsnest_connectivity();
    }

    pub fn get_net_class_for_net(&self, net: &str) -> &NetClass {
        let class_name = self
            .net_class_assignments
            .get(net)
            .map(|s| s.as_str())
            .unwrap_or_else(|| {
                if net == "0"
                    || net == "GND"
                    || net == "VCC"
                    || net == "VDD"
                    || net == "+3V3"
                    || net == "+5V"
                {
                    "Power"
                } else {
                    "Signal"
                }
            });
        self.net_classes
            .get(class_name)
            .unwrap_or_else(|| self.net_classes.get("Signal").unwrap())
    }

    /// Refresh ratnest endpoints from footprint positions and verify trace connectivity
    pub fn update_ratsnest_connectivity(&mut self) {
        // First update positions of all ratsnest lines from current footprint locations
        for r in &mut self.ratsnest {
            if let Some(fp_from) = self.footprints.iter().find(|f| f.ref_des == r.from_comp) {
                if let Some(pad) = fp_from.find_pad(&r.from_pad) {
                    r.from_pos = fp_from.pad_absolute_position(pad);
                }
            }
            if let Some(fp_to) = self.footprints.iter().find(|f| f.ref_des == r.to_comp) {
                if let Some(pad) = fp_to.find_pad(&r.to_pad) {
                    r.to_pos = fp_to.pad_absolute_position(pad);
                }
            }
        }

        // For each ratsnest connection, check if a connected path of traces exists between from_pos and to_pos
        let status: Vec<bool> = self
            .ratsnest
            .iter()
            .map(|r| self.check_trace_connection(r))
            .collect();
        for (r, is_connected) in self.ratsnest.iter_mut().zip(status) {
            r.is_routed = is_connected;
        }
    }

    /// Copper layers on which a resolved ratsnest pad can make electrical contact.
    /// SMD pads exist only on their single copper layer; through-hole pads are
    /// plated through every copper layer and therefore connect on all of them.
    fn pad_copper_layers(&self, comp: &str, pad_number: &str) -> Option<HashSet<PcbLayer>> {
        let fp = self.footprints.iter().find(|f| f.ref_des == comp)?;
        let pad = fp.find_pad(pad_number)?;
        Some(match pad.pad_type {
            PadType::ThroughHole { .. } => PcbLayer::ALL
                .iter()
                .copied()
                .filter(|l| l.is_copper())
                .collect(),
            PadType::Smd => std::iter::once(pad.layer)
                .filter(|l| l.is_copper())
                .collect(),
        })
    }

    /// Graph search (BFS) on traces and vias of the given net to check if the
    /// from/to pads are connected. Connectivity is layer-aware: a trace only
    /// lands on a pad when the trace's copper layer is one of that pad's copper
    /// layers, so a B.Cu trace cannot "connect" to an F.Cu-only SMD pad. Vias
    /// bridge layers only on the layers they actually span.
    fn check_trace_connection(&self, conn: &RatsnestConnection) -> bool {
        let net = conn.net.as_str();
        let start_pos = conn.from_pos;
        let end_pos = conn.to_pos;
        let tolerance = 0.50; // mm contact tolerance to pad

        // Gather all trace segments and vias for this net
        let net_traces: Vec<&PcbTrace> = self.traces.iter().filter(|t| t.net == net).collect();
        if net_traces.is_empty() {
            return false;
        }

        let all_copper: HashSet<PcbLayer> = PcbLayer::ALL
            .iter()
            .copied()
            .filter(|l| l.is_copper())
            .collect();
        // Missing pad metadata falls back to "any copper" so manually-authored
        // ratsnest entries that were never resolved against a footprint still work.
        let start_layers = self
            .pad_copper_layers(&conn.from_comp, &conn.from_pad)
            .unwrap_or_else(|| all_copper.clone());
        let end_layers = self
            .pad_copper_layers(&conn.to_comp, &conn.to_pad)
            .unwrap_or_else(|| all_copper.clone());

        // Build adjacency graph of points
        let mut adj: HashMap<usize, Vec<(usize, PcbLayer)>> = HashMap::new();
        let mut nodes: Vec<Point2D> = Vec::new();

        fn get_or_add_node(nodes: &mut Vec<Point2D>, pt: Point2D, tol: f64) -> usize {
            for (i, n) in nodes.iter().enumerate() {
                if n.distance_to(pt) <= tol {
                    return i;
                }
            }
            nodes.push(pt);
            nodes.len() - 1
        }

        let start_node = get_or_add_node(&mut nodes, start_pos, tolerance);
        let end_node = get_or_add_node(&mut nodes, end_pos, tolerance);

        // Register vias and the copper layers each one electrically bridges.
        let net_vias: Vec<&PcbVia> = self.vias.iter().filter(|v| v.net == net).collect();
        let mut via_layers_at_node: HashMap<usize, HashSet<PcbLayer>> = HashMap::new();
        for via in net_vias {
            let vn = get_or_add_node(&mut nodes, via.pos, tolerance);
            let entry = via_layers_at_node.entry(vn).or_default();
            for layer in all_copper.iter().copied() {
                if via.spans_layer(layer) {
                    entry.insert(layer);
                }
            }
        }

        // Coincident pads are only connected when their copper layers overlap or a
        // via at that point bridges them. Do not short-circuit on position alone.
        if start_node == end_node {
            let mut reachable = start_layers.clone();
            if let Some(via_layers) = via_layers_at_node.get(&start_node) {
                if !reachable.is_disjoint(via_layers) {
                    reachable.extend(via_layers.iter().copied());
                }
            }
            return !reachable.is_disjoint(&end_layers);
        }

        for trace in &net_traces {
            let n1 = get_or_add_node(&mut nodes, trace.start, tolerance);
            let n2 = get_or_add_node(&mut nodes, trace.end, tolerance);
            if n1 == n2 {
                continue;
            }
            adj.entry(n1).or_default().push((n2, trace.layer));
            adj.entry(n2).or_default().push((n1, trace.layer));
        }

        // BFS traversal over (node, layer) states.
        let mut visited: HashSet<(usize, PcbLayer)> = HashSet::new();
        let mut queue = std::collections::VecDeque::new();

        // Seed only traces whose layer can physically touch the start pad's copper.
        // A via sitting on the start pad additionally bridges its spanned layers.
        let start_edges: Vec<(usize, PcbLayer)> = adj.get(&start_node).cloned().unwrap_or_default();
        let via_seed_layers = via_layers_at_node
            .get(&start_node)
            .filter(|via_layers| !start_layers.is_disjoint(via_layers));
        for &(nbr, layer) in &start_edges {
            let reachable_at_start = start_layers.contains(&layer)
                || via_seed_layers.is_some_and(|via_layers| via_layers.contains(&layer));
            if reachable_at_start && visited.insert((nbr, layer)) {
                queue.push_back((nbr, layer));
            }
        }

        while let Some((curr, curr_layer)) = queue.pop_front() {
            // Layers electrically common at the current node: the arriving trace's
            // layer plus any layers bridged by a via that spans this layer.
            let mut effective: HashSet<PcbLayer> = std::iter::once(curr_layer).collect();
            if let Some(via_layers) = via_layers_at_node.get(&curr) {
                if via_layers.contains(&curr_layer) {
                    effective.extend(via_layers.iter().copied());
                }
            }

            if curr == end_node && !effective.is_disjoint(&end_layers) {
                return true;
            }

            if let Some(nbrs) = adj.get(&curr) {
                for &(nbr, nbr_layer) in nbrs {
                    if effective.contains(&nbr_layer) && visited.insert((nbr, nbr_layer)) {
                        queue.push_back((nbr, nbr_layer));
                    }
                }
            }
        }

        false
    }

    /// Check if a candidate trace segment violates clearance against other-net pads, traces, or vias.
    /// Returns the first colliding net name and point if a violation is found.
    pub fn find_segment_collision(
        &self,
        net: &str,
        layer: PcbLayer,
        start: Point2D,
        end: Point2D,
        trace_width: f64,
    ) -> Option<(String, Point2D)> {
        let seg = Segment2D::new(start, end);
        let req_clearance = self.get_net_class_for_net(net).clearance;

        // 1. Check against other-net pads on the same layer (or through-hole)
        for fp in &self.footprints {
            for pad in &fp.pads {
                let same_layer =
                    matches!(pad.pad_type, crate::footprint::PadType::ThroughHole { .. })
                        || pad.layer == layer;
                if !same_layer {
                    continue;
                }
                if pad.net.as_deref() == Some(net) {
                    continue;
                }
                let p_pos = fp.pad_absolute_position(pad);
                let pad_radius = match pad.shape {
                    crate::footprint::PadShape::Rect { width, height }
                    | crate::footprint::PadShape::Oval { width, height } => width.max(height) * 0.5,
                    crate::footprint::PadShape::Circle { diameter } => diameter * 0.5,
                };
                let min_dist = trace_width * 0.5 + pad_radius + req_clearance;
                if seg.distance_to_point(p_pos) < min_dist - 1e-4 {
                    let other_net = pad
                        .net
                        .clone()
                        .unwrap_or_else(|| format!("{}:{}", fp.ref_des, pad.number));
                    return Some((other_net, p_pos));
                }
            }
        }

        // 2. Check against other-net traces on the same layer
        for t in &self.traces {
            if t.layer != layer || t.net == net {
                continue;
            }
            let min_dist = (trace_width + t.width) * 0.5 + req_clearance;
            if seg.distance_to_segment(&t.as_segment()) < min_dist - 1e-4 {
                let mid = Point2D::new((t.start.x + t.end.x) * 0.5, (t.start.y + t.end.y) * 0.5);
                return Some((t.net.clone(), mid));
            }
        }

        // 3. Check against other-net vias spanning this layer
        for v in &self.vias {
            if v.net == net || !v.spans_layer(layer) {
                continue;
            }
            let min_dist = trace_width * 0.5 + v.pad_diameter * 0.5 + req_clearance;
            if seg.distance_to_point(v.pos) < min_dist - 1e-4 {
                return Some((v.net.clone(), v.pos));
            }
        }

        None
    }

    /// KiCad-style two-segment 45°/90°/Free route planner with posture flip (`/` key)
    /// and automatic walkaround elbow selection when an obstacle blocks the primary elbow.
    pub fn plan_kicad_route(
        &self,
        net: &str,
        layer: PcbLayer,
        start: Point2D,
        end: Point2D,
        opts: RouteOptions,
    ) -> RoutePlan {
        let trace_width = self.get_net_class_for_net(net).trace_width;
        let primary = compute_elbow_segments(start, end, opts.angle, opts.flip_posture);
        let primary_collision = primary
            .iter()
            .find_map(|&(a, b)| self.find_segment_collision(net, layer, a, b, trace_width));

        if primary_collision.is_none() || !opts.walkaround || opts.angle == RouteAngle::Free {
            return RoutePlan {
                segments: primary,
                collision: primary_collision,
            };
        }

        // Walkaround: try the flipped posture elbow if it avoids the obstacle
        let alt = compute_elbow_segments(start, end, opts.angle, !opts.flip_posture);
        let alt_collision = alt
            .iter()
            .find_map(|&(a, b)| self.find_segment_collision(net, layer, a, b, trace_width));

        if alt_collision.is_none() {
            RoutePlan {
                segments: alt,
                collision: None,
            }
        } else {
            RoutePlan {
                segments: primary,
                collision: primary_collision,
            }
        }
    }

    /// Export Pick-and-Place Component Position (CPL CSV) for SMT assembly (KiCad `.pos` / JLCPCB compatible).
    pub fn export_pick_and_place_csv(&self) -> String {
        let mut out = String::from("Designator,Val,Package,Mid X,Mid Y,Rotation,Layer\n");
        for fp in &self.footprints {
            let side = if fp.is_bottom { "bottom" } else { "top" };
            let val = fp.value.replace(',', " ");
            let pkg = fp.package_name.replace(',', " ");
            out.push_str(&format!(
                "{},{},{},{:.4}mm,{:.4}mm,{:.1},{}\n",
                fp.ref_des, val, pkg, fp.pos_x, fp.pos_y, fp.rotation_deg, side
            ));
        }
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouterMode {
    HighlightCollisions,
    Walkaround,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteAngle {
    Octilinear45,
    Orthogonal90,
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteOptions {
    pub angle: RouteAngle,
    pub flip_posture: bool,
    pub walkaround: bool,
}

#[derive(Debug, Clone)]
pub struct RoutePlan {
    pub segments: Vec<(Point2D, Point2D)>,
    pub collision: Option<(String, Point2D)>,
}

fn compute_elbow_segments(
    start: Point2D,
    end: Point2D,
    mode: RouteAngle,
    flip_posture: bool,
) -> Vec<(Point2D, Point2D)> {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        return Vec::new();
    }
    match mode {
        RouteAngle::Free => vec![(start, end)],
        RouteAngle::Orthogonal90 => {
            if dx.abs() < 1e-4 || dy.abs() < 1e-4 {
                vec![(start, end)]
            } else {
                let corner = if flip_posture {
                    Point2D::new(start.x, end.y)
                } else {
                    Point2D::new(end.x, start.y)
                };
                vec![(start, corner), (corner, end)]
            }
        }
        RouteAngle::Octilinear45 => {
            let adx = dx.abs();
            let ady = dy.abs();
            if (adx - ady).abs() < 1e-4 || adx < 1e-4 || ady < 1e-4 {
                vec![(start, end)]
            } else {
                let diag = adx.min(ady);
                let sx = dx.signum();
                let sy = dy.signum();
                let elbow = if flip_posture {
                    // Straight-first, then 45° miter
                    if adx > ady {
                        Point2D::new(end.x - sx * diag, start.y)
                    } else {
                        Point2D::new(start.x, end.y - sy * diag)
                    }
                } else {
                    // 45° miter-first, then straight (KiCad default)
                    Point2D::new(start.x + sx * diag, start.y + sy * diag)
                };
                vec![(start, elbow), (elbow, end)]
            }
        }
    }
}

#[cfg(test)]
mod kicad_parity_tests {
    use super::*;
    use crate::footprint::{PcbFootprint, PcbPad};

    #[test]
    fn test_footprint_flip_board_side_mirrors_x_and_flips_smd_layer() {
        let mut fp = PcbFootprint::new(1, "U1", "STM32", "SOIC-8", 20.0, 20.0);
        fp.pads.push(PcbPad::new_smd_rect(
            "1",
            -2.5,
            1.0,
            0.6,
            1.5,
            PcbLayer::TopCopper,
        ));
        fp.courtyard = vec![(-3.0, -3.0), (3.0, -3.0), (3.0, 3.0), (-3.0, 3.0)];
        fp.flip_board_side();
        assert!(fp.is_bottom);
        assert_eq!(fp.pads[0].layer, PcbLayer::BottomCopper);
        assert!((fp.pads[0].offset_x - 2.5).abs() < 1e-6);
        assert!((fp.courtyard[0].0 - 3.0).abs() < 1e-6);
    }

    #[test]
    fn test_kicad_route_walkaround_avoids_obstacle_pad() {
        let mut board = PcbBoard::new(100.0, 80.0);
        // Place obstacle on default 90° elbow (20, 10); walkaround should flip to (10, 20)
        let mut obs2 = PcbFootprint::new(2, "R2", "10k", "0603", 20.0, 10.0);
        let mut pad2 = PcbPad::new_smd_rect("1", 0.0, 0.0, 1.0, 1.0, PcbLayer::TopCopper);
        pad2.net = Some("VCC".into());
        obs2.pads.push(pad2);
        board.footprints.push(obs2);

        let plan = board.plan_kicad_route(
            "SIG",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 10.0),
            Point2D::new(20.0, 20.0),
            RouteOptions {
                angle: RouteAngle::Orthogonal90,
                flip_posture: false,
                walkaround: true,
            },
        );
        assert!(plan.collision.is_none());
        assert_eq!(plan.segments.len(), 2);
        assert!((plan.segments[0].1.x - 10.0).abs() < 1e-6);
        assert!((plan.segments[0].1.y - 20.0).abs() < 1e-6);
    }

    #[test]
    fn test_export_pick_and_place_csv_includes_side() {
        let mut board = PcbBoard::new(100.0, 80.0);
        let mut fp = PcbFootprint::new(1, "C1", "100nF", "0603", 12.5, 34.0);
        fp.flip_board_side();
        board.footprints.push(fp);
        let csv = board.export_pick_and_place_csv();
        assert!(csv.contains("C1,100nF,0603,12.5000mm,34.0000mm,0.0,bottom"));
    }

    #[allow(clippy::too_many_arguments)]
    fn push_probe(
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
        board.footprints.push(fp);
        abs
    }

    fn push_conn(
        board: &mut PcbBoard,
        net: &str,
        from: &str,
        to: &str,
        from_pos: Point2D,
        to_pos: Point2D,
    ) {
        board.ratsnest.push(RatsnestConnection {
            net: net.to_string(),
            from_comp: from.to_string(),
            from_pad: "1".into(),
            from_pos,
            to_comp: to.to_string(),
            to_pad: "1".into(),
            to_pos,
            is_routed: false,
        });
    }

    /// Known-answer regression from the Step 0 audit board: AUDIT_NET ends on an
    /// F.Cu-only SMD pad with a B.Cu trace, which KiCad reports as unconnected.
    /// AUDIT_OK is a genuine F.Cu route and AUDIT_OPEN has no copper at all.
    #[test]
    fn test_connectivity_respects_pad_layers_audit_board() {
        let mut board = PcbBoard::new(80.0, 60.0);

        let ok_a = push_probe(&mut board, 1, "J7", 30.0, 50.0, 0.0, 0.0, "AUDIT_OK");
        let ok_b = push_probe(&mut board, 2, "J8", 50.0, 50.0, 0.0, 0.0, "AUDIT_OK");
        let net_a = push_probe(&mut board, 3, "J1", 20.0, 20.0, 0.0, 0.0, "AUDIT_NET");
        let net_b = push_probe(&mut board, 4, "J2", 60.0, 40.0, 0.0, 0.0, "AUDIT_NET");
        let open_a = push_probe(&mut board, 7, "J3", 20.0, 45.0, 0.0, 0.0, "AUDIT_OPEN");
        let open_b = push_probe(&mut board, 8, "J4", 60.0, 25.0, 0.0, 0.0, "AUDIT_OPEN");

        // AUDIT_OK: a plain F.Cu route between two F.Cu SMD pads.
        board.add_trace("AUDIT_OK", PcbLayer::TopCopper, ok_a, ok_b, 0.25);

        // AUDIT_NET: F.Cu -> via -> B.Cu, ending on an F.Cu-only SMD pad.
        let width = board.get_net_class_for_net("AUDIT_NET").trace_width;
        board.add_trace(
            "AUDIT_NET",
            PcbLayer::TopCopper,
            net_a,
            Point2D::new(30.0, 30.0),
            width,
        );
        board.add_trace(
            "AUDIT_NET",
            PcbLayer::TopCopper,
            Point2D::new(30.0, 30.0),
            Point2D::new(40.0, 30.0),
            width,
        );
        board.add_via("AUDIT_NET", Point2D::new(40.0, 30.0), 0.3, 0.6);
        board.add_trace(
            "AUDIT_NET",
            PcbLayer::BottomCopper,
            Point2D::new(40.0, 30.0),
            net_b,
            width,
        );

        push_conn(&mut board, "AUDIT_OK", "J7", "J8", ok_a, ok_b);
        push_conn(&mut board, "AUDIT_NET", "J1", "J2", net_a, net_b);
        push_conn(&mut board, "AUDIT_OPEN", "J3", "J4", open_a, open_b);

        board.update_ratsnest_connectivity();

        let routed = |net: &str| {
            board
                .ratsnest
                .iter()
                .find(|r| r.net == net)
                .expect("ratsnest entry")
                .is_routed
        };
        assert!(
            routed("AUDIT_OK"),
            "F.Cu route between F.Cu pads must be routed"
        );
        assert!(
            !routed("AUDIT_NET"),
            "B.Cu trace must not connect to an F.Cu-only SMD pad"
        );
        assert!(
            !routed("AUDIT_OPEN"),
            "net with no traces must stay unrouted"
        );
    }

    /// Through-hole pads are plated on every copper layer, so a B.Cu trace that
    /// lands on a through-hole pad is genuinely connected.
    #[test]
    fn test_connectivity_through_hole_pad_connects_on_bottom_copper() {
        let mut board = PcbBoard::new(80.0, 60.0);
        let start = push_probe(&mut board, 1, "J1", 20.0, 20.0, 0.0, 0.0, "TH_NET");

        let mut fp = PcbFootprint::new(2, "J2", "AUDIT", "TH_PAD", 60.0, 40.0);
        let mut pad = PcbPad::new_th_circle("1", 0.0, 0.0, 2.0, 1.0);
        pad.net = Some("TH_NET".into());
        fp.pads.push(pad);
        let end = fp.pad_absolute_position(&fp.pads[0]);
        board.footprints.push(fp);

        let width = board.get_net_class_for_net("TH_NET").trace_width;
        board.add_trace(
            "TH_NET",
            PcbLayer::TopCopper,
            start,
            Point2D::new(40.0, 30.0),
            width,
        );
        board.add_via("TH_NET", Point2D::new(40.0, 30.0), 0.3, 0.6);
        board.add_trace(
            "TH_NET",
            PcbLayer::BottomCopper,
            Point2D::new(40.0, 30.0),
            end,
            width,
        );
        push_conn(&mut board, "TH_NET", "J1", "J2", start, end);

        board.update_ratsnest_connectivity();
        assert!(board.ratsnest[0].is_routed);
    }
}

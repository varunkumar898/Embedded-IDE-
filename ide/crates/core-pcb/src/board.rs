//! PCB Board, Stackup, Traces, Vias, Net Classes, and Ratsnest.

use crate::footprint::PcbFootprint;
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
            .map(|r| self.check_trace_connection(&r.net, r.from_pos, r.to_pos))
            .collect();
        for (r, is_connected) in self.ratsnest.iter_mut().zip(status) {
            r.is_routed = is_connected;
        }
    }

    /// Graph search (BFS) on traces and vias of the given net to check if from_pos and to_pos are connected
    fn check_trace_connection(&self, net: &str, start_pos: Point2D, end_pos: Point2D) -> bool {
        let tolerance = 0.50; // mm contact tolerance to pad

        // Gather all trace segments and vias for this net
        let net_traces: Vec<&PcbTrace> = self.traces.iter().filter(|t| t.net == net).collect();
        if net_traces.is_empty() {
            return false;
        }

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

        if start_node == end_node {
            return true;
        }

        for trace in &net_traces {
            let n1 = get_or_add_node(&mut nodes, trace.start, tolerance);
            let n2 = get_or_add_node(&mut nodes, trace.end, tolerance);
            adj.entry(n1).or_default().push((n2, trace.layer));
            adj.entry(n2).or_default().push((n1, trace.layer));
        }

        // Vias bridge layers at their node position
        let net_vias: Vec<&PcbVia> = self.vias.iter().filter(|v| v.net == net).collect();
        let mut via_nodes = HashSet::new();
        for via in net_vias {
            let vn = get_or_add_node(&mut nodes, via.pos, tolerance);
            via_nodes.insert(vn);
        }

        // BFS traversal with layer switching at vias
        let mut visited = HashSet::new();
        let mut queue = std::collections::VecDeque::new();

        // Initial layers reachable from start
        for &(nbr, layer) in adj.get(&start_node).unwrap_or(&Vec::new()) {
            queue.push_back((nbr, layer));
            visited.insert((nbr, layer));
        }

        while let Some((curr, curr_layer)) = queue.pop_front() {
            if curr == end_node {
                return true;
            }

            let can_switch_layer = via_nodes.contains(&curr);

            if let Some(nbrs) = adj.get(&curr) {
                for &(nbr, nbr_layer) in nbrs {
                    let layer_compatible = nbr_layer == curr_layer || can_switch_layer;
                    if layer_compatible && !visited.contains(&(nbr, nbr_layer)) {
                        visited.insert((nbr, nbr_layer));
                        queue.push_back((nbr, nbr_layer));
                    }
                }
            }
        }

        false
    }
}

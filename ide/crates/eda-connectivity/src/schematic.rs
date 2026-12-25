//! Multi-sheet schematic connectivity resolver.
//!
//! Resolves nets across all sheets using exact `PointNm` geometry:
//! - Wires connect at shared endpoints and at explicit `Junction` points.
//! - Crossing wires do NOT connect unless a `Junction` is placed at the crossing.
//! - `SymbolPin` world positions (with mirror/rotation) attach to wires, junctions,
//!   labels, power ports, and no-connect flags.
//! - `LabelScope::Local` connects within a sheet; `LabelScope::Global`,
//!   `LabelScope::Hierarchical`, and `PowerPort` bridge across sheets.
//! - `BusEntry` (`NAME[a..b]` or `NAME[a:b]`) expands bus member signals.

use crate::geom::point_on_segment;
use eda_model::{DesignDocument, LabelScope, PinId, PointNm, SheetId, SymbolId, SymbolInstance};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PinRef {
    pub sheet_id: SheetId,
    pub symbol_id: SymbolId,
    pub pin_id: PinId,
    pub ref_des: String,
    pub pin_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedSchematicNet {
    pub name: String,
    pub pins: Vec<PinRef>,
    pub is_power: bool,
    pub bus_members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicNetConflict {
    pub sheet_id: SheetId,
    pub names: Vec<String>,
    pub location: PointNm,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SchematicConnectivity {
    pub nets: Vec<ResolvedSchematicNet>,
    pub pin_to_net: BTreeMap<(SheetId, SymbolId, PinId), String>,
    pub no_connect_pins: BTreeSet<(SheetId, SymbolId, PinId)>,
    pub conflicts: Vec<SchematicNetConflict>,
}

/// Compute exact world position of a symbol pin in integer nanometres.
pub fn symbol_pin_world_pos(sym: &SymbolInstance, pin_offset: PointNm) -> PointNm {
    let mut ox = pin_offset.x.0 as f64;
    let mut oy = pin_offset.y.0 as f64;
    if sym.mirrored_x {
        ox = -ox;
    }
    if sym.mirrored_y {
        oy = -oy;
    }
    let rad = sym.rotation_mdeg.to_deg().to_radians();
    let rx = ox * rad.cos() - oy * rad.sin();
    let ry = ox * rad.sin() + oy * rad.cos();
    PointNm::new(
        eda_model::Nm(sym.pos.x.0 + rx.round() as i64),
        eda_model::Nm(sym.pos.y.0 + ry.round() as i64),
    )
}

/// Expand KiCad-style bus notation such as `DATA[0..7]` or `ADDR[0:3]`.
pub fn expand_bus_name(bus_name: &str) -> Vec<String> {
    let Some(start_br) = bus_name.find('[') else {
        return Vec::new();
    };
    let Some(end_br) = bus_name.find(']') else {
        return Vec::new();
    };
    if end_br <= start_br + 1 {
        return Vec::new();
    }
    let prefix = &bus_name[..start_br];
    let inner = &bus_name[start_br + 1..end_br];
    let sep = if inner.contains("..") {
        ".."
    } else if inner.contains(':') {
        ":"
    } else {
        return Vec::new();
    };
    let parts: Vec<&str> = inner.split(sep).collect();
    if parts.len() != 2 {
        return Vec::new();
    }
    let (Ok(a), Ok(b)) = (
        parts[0].trim().parse::<u32>(),
        parts[1].trim().parse::<u32>(),
    ) else {
        return Vec::new();
    };
    let (lo, hi) = (a.min(b), a.max(b));
    if hi - lo > 256 {
        return Vec::new();
    }
    (lo..=hi).map(|idx| format!("{prefix}{idx}")).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum NodeKey {
    Point(SheetId, PointNm),
    Pin(SheetId, SymbolId, PinId),
    GlobalNet(String),
    LocalLabel(SheetId, String),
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

pub fn solve_schematic_connectivity(doc: &DesignDocument) -> SchematicConnectivity {
    let mut node_index: HashMap<NodeKey, usize> = HashMap::new();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let mut get_id = |key: NodeKey| -> usize {
        if let Some(&id) = node_index.get(&key) {
            id
        } else {
            let id = node_index.len();
            node_index.insert(key, id);
            id
        }
    };

    let mut pin_refs: BTreeMap<(SheetId, SymbolId, PinId), PinRef> = BTreeMap::new();
    let mut no_connect_pins: BTreeSet<(SheetId, SymbolId, PinId)> = BTreeSet::new();
    let mut explicit_names_at_node: Vec<(SheetId, usize, String, PointNm, bool)> = Vec::new();
    let mut bus_members_by_net: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (&sheet_id, sheet) in &doc.schematic.sheets {
        // 1. Wires connect their endpoints.
        for wire in sheet.wires.values() {
            let a = get_id(NodeKey::Point(sheet_id, wire.start));
            let b = get_id(NodeKey::Point(sheet_id, wire.end));
            edges.push((a, b));
        }

        // 2. Junctions connect to any wire passing through the junction point.
        for junc in sheet.junctions.values() {
            let j_id = get_id(NodeKey::Point(sheet_id, junc.pos));
            for wire in sheet.wires.values() {
                if point_on_segment(junc.pos, wire.start, wire.end) {
                    let w_id = get_id(NodeKey::Point(sheet_id, wire.start));
                    edges.push((j_id, w_id));
                }
            }
        }

        // 3. Symbol pins attach at their exact world coordinate (touching wire endpoints or junctions).
        for sym in sheet.symbols.values() {
            for pin in &sym.pins {
                let key = (sheet_id, sym.id, pin.id);
                pin_refs.insert(
                    key,
                    PinRef {
                        sheet_id,
                        symbol_id: sym.id,
                        pin_id: pin.id,
                        ref_des: sym.ref_des.clone(),
                        pin_name: pin.name.clone(),
                    },
                );
                let pos = symbol_pin_world_pos(sym, pin.offset);
                let p_id = get_id(NodeKey::Pin(sheet_id, sym.id, pin.id));
                let pt_id = get_id(NodeKey::Point(sheet_id, pos));
                edges.push((p_id, pt_id));

                // If a wire passes through a pin's exact point via a junction or endpoint, already covered;
                // also check direct pin-to-no-connect.
                for nc in sheet.no_connects.values() {
                    if nc.pos == pos {
                        no_connect_pins.insert(key);
                    }
                }
            }
        }

        // 4. Labels attach at their position and bridge Local or Global/Hierarchical scopes.
        for lbl in sheet.labels.values() {
            let pt_id = get_id(NodeKey::Point(sheet_id, lbl.pos));
            // Also attach to any wire passing directly under the label
            for wire in sheet.wires.values() {
                if point_on_segment(lbl.pos, wire.start, wire.end) {
                    let w_id = get_id(NodeKey::Point(sheet_id, wire.start));
                    edges.push((pt_id, w_id));
                }
            }
            let scope_key = match lbl.scope {
                LabelScope::Local => NodeKey::LocalLabel(sheet_id, lbl.name.clone()),
                LabelScope::Global | LabelScope::Hierarchical => {
                    NodeKey::GlobalNet(lbl.name.clone())
                }
            };
            let s_id = get_id(scope_key);
            edges.push((pt_id, s_id));
            explicit_names_at_node.push((sheet_id, pt_id, lbl.name.clone(), lbl.pos, false));
        }

        // 5. Power ports are always global nets.
        for port in sheet.power_ports.values() {
            let pt_id = get_id(NodeKey::Point(sheet_id, port.pos));
            for wire in sheet.wires.values() {
                if point_on_segment(port.pos, wire.start, wire.end) {
                    let w_id = get_id(NodeKey::Point(sheet_id, wire.start));
                    edges.push((pt_id, w_id));
                }
            }
            let g_id = get_id(NodeKey::GlobalNet(port.net_name.clone()));
            edges.push((pt_id, g_id));
            explicit_names_at_node.push((sheet_id, pt_id, port.net_name.clone(), port.pos, true));
        }

        // 6. Buses expand member net names.
        for bus in sheet.buses.values() {
            let members = expand_bus_name(&bus.name);
            if !members.is_empty() {
                bus_members_by_net.insert(bus.name.clone(), members);
            }
        }
    }

    let mut uf = UnionFind::new(node_index.len());
    for (a, b) in edges {
        uf.union(a, b);
    }

    // Group explicit names per connected component and detect conflicts.
    let mut names_by_root: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut power_roots: BTreeSet<usize> = BTreeSet::new();
    let mut conflict_loc_by_root: BTreeMap<usize, (SheetId, PointNm)> = BTreeMap::new();

    for (sheet_id, nid, name, pos, is_power) in explicit_names_at_node {
        let root = uf.find(nid);
        names_by_root.entry(root).or_default().insert(name);
        if is_power {
            power_roots.insert(root);
        }
        conflict_loc_by_root.entry(root).or_insert((sheet_id, pos));
    }

    let mut conflicts = Vec::new();
    for (root, names) in &names_by_root {
        if names.len() > 1 {
            let (sheet_id, location) = conflict_loc_by_root[root];
            let list: Vec<String> = names.iter().cloned().collect();
            conflicts.push(SchematicNetConflict {
                sheet_id,
                names: list.clone(),
                location,
                description: format!(
                    "Conflicting net labels/power ports shorted together: {}",
                    list.join(", ")
                ),
            });
        }
    }

    // Group pins by root component.
    let mut pins_by_root: BTreeMap<usize, Vec<PinRef>> = BTreeMap::new();
    for (key, pref) in &pin_refs {
        let Some(&nid) = node_index.get(&NodeKey::Pin(key.0, key.1, key.2)) else {
            continue;
        };
        let root = uf.find(nid);
        pins_by_root.entry(root).or_default().push(pref.clone());
    }

    let mut nets = Vec::new();
    let mut pin_to_net = BTreeMap::new();
    let mut anon_counter = 1usize;

    for (root, pins) in pins_by_root {
        let has_explicit = names_by_root.contains_key(&root);
        if pins.len() < 2 && !has_explicit {
            continue;
        }
        let net_name = if let Some(names) = names_by_root.get(&root) {
            names.iter().next().cloned().unwrap_or_default()
        } else {
            let n = format!("N${anon_counter}");
            anon_counter += 1;
            n
        };

        for p in &pins {
            pin_to_net.insert((p.sheet_id, p.symbol_id, p.pin_id), net_name.clone());
        }

        let bus_members = bus_members_by_net
            .get(&net_name)
            .cloned()
            .unwrap_or_default();

        nets.push(ResolvedSchematicNet {
            name: net_name,
            pins,
            is_power: power_roots.contains(&root),
            bus_members,
        });
    }

    SchematicConnectivity {
        nets,
        pin_to_net,
        no_connect_pins,
        conflicts,
    }
}

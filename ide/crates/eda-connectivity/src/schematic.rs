//! Hierarchical multi-sheet schematic connectivity resolver.
//!
//! Semantics:
//! - Wires connect at shared endpoints, T-junctions (endpoint on another wire),
//!   and explicit `Junction` points. Interior crossings need a junction.
//! - Pins attach anywhere on a wire, at junctions, labels, ports, and flags.
//! - Local labels/buses are scoped to one sheet instance; global labels, power
//!   ports, and global buses bridge the design; hierarchical labels connect to
//!   matching sheet pins on the parent instance.
//! - Repeated instances of the same sheet definition have isolated local scopes.
//! - Bus segments expand into per-member nets; bus-range labels expand members
//!   with the label's scope.

use crate::geom::point_on_segment;
use eda_model::{
    BusId, DesignDocument, LabelScope, Nm, PinElectricalType, PinId, PointNm, Sheet, SheetId,
    SheetInstanceId, SheetPin, SheetPinDirection, SheetPinId, SymbolId, SymbolInstance, WireId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PinKey {
    pub sheet_instance_id: SheetInstanceId,
    pub symbol_id: SymbolId,
    pub pin_id: PinId,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PinRef {
    pub sheet_id: SheetId,
    pub sheet_instance_id: SheetInstanceId,
    pub instance_path: Vec<SheetInstanceId>,
    pub symbol_id: SymbolId,
    pub pin_id: PinId,
    pub ref_des: String,
    pub pin_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SheetPinRef {
    pub sheet_id: SheetId,
    pub sheet_instance_id: SheetInstanceId,
    pub parent_instance_id: Option<SheetInstanceId>,
    pub instance_path: Vec<SheetInstanceId>,
    pub pin_id: SheetPinId,
    pub name: String,
    pub direction: SheetPinDirection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedSchematicBus {
    pub name: String,
    pub scope: LabelScope,
    pub sheet_instance_id: SheetInstanceId,
    pub instance_path: Vec<SheetInstanceId>,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedSchematicNet {
    pub name: String,
    pub pins: Vec<PinRef>,
    pub sheet_pins: Vec<SheetPinRef>,
    pub is_power: bool,
    pub bus_members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicNetConflict {
    pub sheet_id: SheetId,
    pub sheet_instance_id: SheetInstanceId,
    pub instance_path: Vec<SheetInstanceId>,
    pub names: Vec<String>,
    pub location: PointNm,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SchematicConnectivity {
    pub nets: Vec<ResolvedSchematicNet>,
    pub buses: Vec<ResolvedSchematicBus>,
    pub pin_to_net: BTreeMap<PinKey, String>,
    pub sheet_pin_to_net: BTreeMap<(SheetInstanceId, SheetPinId), String>,
    pub no_connect_pins: BTreeSet<PinKey>,
    pub conflicts: Vec<SchematicNetConflict>,
}

impl SchematicConnectivity {
    pub fn net_for_pin(&self, key: &PinKey) -> Option<&str> {
        self.pin_to_net.get(key).map(String::as_str)
    }

    pub fn pin_ref(&self, key: &PinKey) -> Option<&PinRef> {
        self.nets.iter().flat_map(|n| n.pins.iter()).find(|p| {
            p.sheet_instance_id == key.sheet_instance_id
                && p.symbol_id == key.symbol_id
                && p.pin_id == key.pin_id
        })
    }
}

/// Compute exact world position of a symbol pin in integer nanometres.
/// Quarter-turn rotations are exact integer transforms; other angles round trig.
pub fn symbol_pin_world_pos(sym: &SymbolInstance, pin_offset: PointNm) -> PointNm {
    let mut ox = pin_offset.x.0 as i128;
    let mut oy = pin_offset.y.0 as i128;
    if sym.mirrored_x {
        ox = -ox;
    }
    if sym.mirrored_y {
        oy = -oy;
    }
    let angle = sym.rotation_mdeg.0.rem_euclid(360_000);
    let (rx, ry) = match angle {
        0 => (ox, oy),
        90_000 => (-oy, ox),
        180_000 => (-ox, -oy),
        270_000 => (oy, -ox),
        _ => {
            let rad = angle as f64 / 1000.0 * std::f64::consts::PI / 180.0;
            let (sin_a, cos_a) = rad.sin_cos();
            let fx = ox as f64;
            let fy = oy as f64;
            (
                (fx * cos_a - fy * sin_a).round() as i128,
                (fx * sin_a + fy * cos_a).round() as i128,
            )
        }
    };
    PointNm::new(
        Nm((sym.pos.x.0 as i128 + rx).clamp(i64::MIN as i128, i64::MAX as i128) as i64),
        Nm((sym.pos.y.0 as i128 + ry).clamp(i64::MIN as i128, i64::MAX as i128) as i64),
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
    if end_br <= start_br + 1 || bus_name[end_br + 1..].trim() != "" {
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

fn bus_prefix(name: &str) -> Option<&str> {
    name.find('[').map(|i| &name[..i])
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum NodeKey {
    Point(SheetInstanceId, PointNm),
    Wire(SheetInstanceId, WireId),
    Pin(SheetInstanceId, SymbolId, PinId),
    SheetPin(SheetInstanceId, SheetPinId),
    GlobalNet(String),
    LocalLabel(SheetInstanceId, String),
    HierarchicalLabel(SheetInstanceId, String),
    BusMember {
        instance: SheetInstanceId,
        prefix: String,
        member: String,
    },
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

struct Graph {
    ids: BTreeMap<NodeKey, usize>,
    edges: Vec<(usize, usize)>,
}

impl Graph {
    fn new() -> Self {
        Self {
            ids: BTreeMap::new(),
            edges: Vec::new(),
        }
    }
    fn node(&mut self, key: NodeKey) -> usize {
        if let Some(&id) = self.ids.get(&key) {
            return id;
        }
        let id = self.ids.len();
        self.ids.insert(key, id);
        id
    }
    fn edge(&mut self, a: usize, b: usize) {
        self.edges.push((a, b));
    }
}

struct ResolvedInstance<'a> {
    id: SheetInstanceId,
    sheet_id: SheetId,
    path: Vec<SheetInstanceId>,
    sheet: &'a Sheet,
    parent_idx: Option<usize>,
    pins: Vec<&'a SheetPin>,
}

struct BusInfo {
    prefix: String,
    members: Vec<String>,
    start: PointNm,
    end: PointNm,
}

struct NameOccurrence {
    node: usize,
    name: String,
    scope: LabelScope,
    location: PointNm,
    instance_idx: usize,
    is_power: bool,
    /// Mapped hierarchical labels are intentional aliases across a sheet
    /// boundary, so they do not count as conflicting names.
    counts_for_conflict: bool,
}

fn scope_node_key(instance: SheetInstanceId, scope: LabelScope, name: &str) -> NodeKey {
    match scope {
        LabelScope::Local => NodeKey::LocalLabel(instance, name.to_string()),
        LabelScope::Global => NodeKey::GlobalNet(name.to_string()),
        LabelScope::Hierarchical => NodeKey::HierarchicalLabel(instance, name.to_string()),
    }
}

fn resolve_instances<'a>(doc: &'a DesignDocument) -> Vec<ResolvedInstance<'a>> {
    let sch = &doc.schematic;
    let mut resolved = Vec::new();
    let explicit = !sch.sheet_instances.is_empty();
    let root_id = if explicit {
        sch.root_instance_id
            .filter(|id| sch.sheet_instances.contains_key(id))
            .or_else(|| {
                sch.sheet_instances
                    .values()
                    .filter(|i| i.parent_instance_id.is_none() && i.sheet_id == sch.root_sheet_id)
                    .map(|i| i.id)
                    .min()
            })
            .or_else(|| {
                sch.sheet_instances
                    .values()
                    .filter(|i| i.parent_instance_id.is_none())
                    .map(|i| i.id)
                    .min()
            })
    } else {
        None
    };

    if explicit {
        if let Some(root_id) = root_id {
            let mut children: BTreeMap<SheetInstanceId, Vec<SheetInstanceId>> = BTreeMap::new();
            for inst in sch.sheet_instances.values() {
                if let Some(pid) = inst.parent_instance_id {
                    children.entry(pid).or_default().push(inst.id);
                }
            }
            for list in children.values_mut() {
                list.sort_by_key(|id| {
                    let i = &sch.sheet_instances[id];
                    (i.name.clone(), *id)
                });
            }
            let mut visiting = BTreeSet::new();
            fn visit<'a>(
                doc: &'a DesignDocument,
                id: SheetInstanceId,
                parent_idx: Option<usize>,
                parent_path: &[SheetInstanceId],
                children: &BTreeMap<SheetInstanceId, Vec<SheetInstanceId>>,
                visiting: &mut BTreeSet<SheetInstanceId>,
                out: &mut Vec<ResolvedInstance<'a>>,
            ) {
                if !visiting.insert(id) {
                    return;
                }
                let Some(inst) = doc.schematic.sheet_instances.get(&id) else {
                    visiting.remove(&id);
                    return;
                };
                let Some(sheet) = doc.schematic.sheets.get(&inst.sheet_id) else {
                    visiting.remove(&id);
                    return;
                };
                let mut path = parent_path.to_vec();
                path.push(id);
                let idx = out.len();
                out.push(ResolvedInstance {
                    id,
                    sheet_id: inst.sheet_id,
                    path: path.clone(),
                    sheet,
                    parent_idx,
                    pins: inst.pins.values().collect(),
                });
                if let Some(kids) = children.get(&id) {
                    for &kid in kids {
                        visit(doc, kid, Some(idx), &path, children, visiting, out);
                    }
                }
                visiting.remove(&id);
            }
            visit(
                doc,
                root_id,
                None,
                &[],
                &children,
                &mut visiting,
                &mut resolved,
            );
        }
    }

    if resolved.is_empty() {
        // Legacy schema-v1 documents (no explicit instances): each sheet is an
        // independent top-level instance; the root sheet is ordered first.
        let mut sheets: Vec<&Sheet> = sch.sheets.values().collect();
        sheets.sort_by_key(|s| (s.id != sch.root_sheet_id, s.order, s.id));
        for sheet in sheets {
            let id = SheetInstanceId(sheet.id.raw());
            resolved.push(ResolvedInstance {
                id,
                sheet_id: sheet.id,
                path: vec![id],
                sheet,
                parent_idx: None,
                pins: Vec::new(),
            });
        }
    }
    resolved
}

fn attach_at(
    g: &mut Graph,
    resolved: &[ResolvedInstance<'_>],
    inst_idx: usize,
    pos: PointNm,
    node: usize,
    wire_nodes: &BTreeMap<(SheetInstanceId, WireId), usize>,
) -> usize {
    let inst = &resolved[inst_idx];
    let point = g.node(NodeKey::Point(inst.id, pos));
    g.edge(node, point);
    for wire in inst.sheet.wires.values() {
        if point_on_segment(pos, wire.start, wire.end) {
            if let Some(&wid) = wire_nodes.get(&(inst.id, wire.id)) {
                g.edge(node, wid);
                g.edge(point, wid);
            }
        }
    }
    point
}

pub fn solve_schematic_connectivity(doc: &DesignDocument) -> SchematicConnectivity {
    let resolved = resolve_instances(doc);
    let mut g = Graph::new();
    let mut wire_nodes: BTreeMap<(SheetInstanceId, WireId), usize> = BTreeMap::new();

    // 1. Wires: endpoints, shared endpoints, and T-junctions.
    for inst in &resolved {
        let wires: Vec<&eda_model::WireSegment> = inst.sheet.wires.values().collect();
        for wire in &wires {
            let wn = g.node(NodeKey::Wire(inst.id, wire.id));
            wire_nodes.insert((inst.id, wire.id), wn);
            let ps = g.node(NodeKey::Point(inst.id, wire.start));
            let pe = g.node(NodeKey::Point(inst.id, wire.end));
            g.edge(wn, ps);
            g.edge(wn, pe);
        }
        for i in 0..wires.len() {
            for j in (i + 1)..wires.len() {
                let a = wires[i];
                let b = wires[j];
                if point_on_segment(a.start, b.start, b.end)
                    || point_on_segment(a.end, b.start, b.end)
                    || point_on_segment(b.start, a.start, a.end)
                    || point_on_segment(b.end, a.start, a.end)
                {
                    let ai = wire_nodes[&(inst.id, a.id)];
                    let bi = wire_nodes[&(inst.id, b.id)];
                    g.edge(ai, bi);
                }
            }
        }
    }

    // 2. Sheet pins: parent physical point and child hierarchical mapping.
    let mut sheet_pin_refs: BTreeMap<(SheetInstanceId, SheetPinId), SheetPinRef> = BTreeMap::new();
    let mut sheet_pin_node_by_child_name: BTreeMap<(SheetInstanceId, String), Vec<usize>> =
        BTreeMap::new();
    let mut bus_pin_children: BTreeMap<SheetInstanceId, BTreeSet<String>> = BTreeMap::new();
    for inst in &resolved {
        let Some(parent_idx) = inst.parent_idx else {
            continue;
        };
        let parent_id = resolved[parent_idx].id;
        for pin in &inst.pins {
            sheet_pin_refs.insert(
                (inst.id, pin.id),
                SheetPinRef {
                    sheet_id: inst.sheet_id,
                    sheet_instance_id: inst.id,
                    parent_instance_id: Some(parent_id),
                    instance_path: inst.path.clone(),
                    pin_id: pin.id,
                    name: pin.name.clone(),
                    direction: pin.direction,
                },
            );
            let members = expand_bus_name(&pin.name);
            if !members.is_empty() {
                let pin_prefix = bus_prefix(&pin.name).unwrap_or(&pin.name).to_string();
                for member in &members {
                    bus_pin_children
                        .entry(inst.id)
                        .or_default()
                        .insert(member.clone());
                    let child_h = g.node(NodeKey::HierarchicalLabel(inst.id, member.clone()));
                    // A bus sheet pin taps a parent bus segment physically at pin.pos.
                    for bus in resolved[parent_idx].sheet.buses.values() {
                        let bus_members = expand_bus_name(&bus.name);
                        if !bus_members.contains(member)
                            || !point_on_segment(pin.pos, bus.start, bus.end)
                        {
                            continue;
                        }
                        let bus_prefix_value =
                            bus_prefix(&bus.name).unwrap_or(&bus.name).to_string();
                        if bus_prefix_value != pin_prefix && bus_prefix_value != pin.name {
                            // Different prefixes only connect when member names match;
                            // member names already include the prefix, so keep going.
                        }
                        let parent_bm = g.node(NodeKey::BusMember {
                            instance: parent_id,
                            prefix: bus_prefix_value,
                            member: member.clone(),
                        });
                        g.edge(child_h, parent_bm);
                    }
                    // A parent label placed exactly on the bus pin exposes the member.
                    for lbl in resolved[parent_idx].sheet.labels.values() {
                        if lbl.pos != pin.pos {
                            continue;
                        }
                        let lbl_members = expand_bus_name(&lbl.name);
                        if lbl.name == *member || lbl_members.contains(member) {
                            let sn = g.node(scope_node_key(parent_id, lbl.scope, member));
                            g.edge(child_h, sn);
                        }
                    }
                }
                // Expose the physical point to parent wires without shorting members.
                let pid = g.node(NodeKey::Point(parent_id, pin.pos));
                for wire in resolved[parent_idx].sheet.wires.values() {
                    if point_on_segment(pin.pos, wire.start, wire.end) {
                        if let Some(&wid) = wire_nodes.get(&(parent_id, wire.id)) {
                            g.edge(pid, wid);
                        }
                    }
                }
            } else {
                let pn = g.node(NodeKey::SheetPin(inst.id, pin.id));
                let parent_sheet_idx = parent_idx;
                attach_at(
                    &mut g,
                    &resolved,
                    parent_sheet_idx,
                    pin.pos,
                    pn,
                    &wire_nodes,
                );
                sheet_pin_node_by_child_name
                    .entry((inst.id, pin.name.clone()))
                    .or_default()
                    .push(pn);
            }
        }
    }

    // 3. Pins, junctions, and no-connect flags.
    let mut pin_refs: BTreeMap<PinKey, PinRef> = BTreeMap::new();
    let mut no_connect_pins: BTreeSet<PinKey> = BTreeSet::new();
    for (inst_idx, inst) in resolved.iter().enumerate() {
        let nc_positions: BTreeSet<PointNm> =
            inst.sheet.no_connects.values().map(|nc| nc.pos).collect();
        for sym in inst.sheet.symbols.values() {
            for pin in &sym.pins {
                let pos = symbol_pin_world_pos(sym, pin.offset);
                let key = PinKey {
                    sheet_instance_id: inst.id,
                    symbol_id: sym.id,
                    pin_id: pin.id,
                };
                pin_refs.insert(
                    key.clone(),
                    PinRef {
                        sheet_id: inst.sheet_id,
                        sheet_instance_id: inst.id,
                        instance_path: inst.path.clone(),
                        symbol_id: sym.id,
                        pin_id: pin.id,
                        ref_des: sym.ref_des.clone(),
                        pin_name: pin.name.clone(),
                    },
                );
                let pn = g.node(NodeKey::Pin(inst.id, sym.id, pin.id));
                attach_at(&mut g, &resolved, inst_idx, pos, pn, &wire_nodes);
                if nc_positions.contains(&pos)
                    || pin.electrical_type == PinElectricalType::NoConnect
                {
                    no_connect_pins.insert(key);
                }
            }
        }
        for junc in inst.sheet.junctions.values() {
            let jn = g.node(NodeKey::Point(inst.id, junc.pos));
            for wire in inst.sheet.wires.values() {
                if point_on_segment(junc.pos, wire.start, wire.end) {
                    if let Some(&wid) = wire_nodes.get(&(inst.id, wire.id)) {
                        g.edge(jn, wid);
                    }
                }
            }
        }
    }

    // 4. Buses create per-member nets scoped by the bus entry's scope.
    let mut buses_by_instance: BTreeMap<SheetInstanceId, Vec<BusInfo>> = BTreeMap::new();
    let mut bus_records: Vec<(BusId, ResolvedSchematicBus)> = Vec::new();
    for inst in &resolved {
        for bus in inst.sheet.buses.values() {
            let members = expand_bus_name(&bus.name);
            if members.is_empty() {
                continue;
            }
            let prefix = bus_prefix(&bus.name).unwrap_or(&bus.name).to_string();
            for member in &members {
                let bm = g.node(NodeKey::BusMember {
                    instance: inst.id,
                    prefix: prefix.clone(),
                    member: member.clone(),
                });
                let local = g.node(NodeKey::LocalLabel(inst.id, member.clone()));
                g.edge(bm, local);
                match bus.scope {
                    LabelScope::Global => {
                        let gn = g.node(NodeKey::GlobalNet(member.clone()));
                        g.edge(bm, gn);
                    }
                    LabelScope::Hierarchical => {
                        let hn = g.node(NodeKey::HierarchicalLabel(inst.id, member.clone()));
                        g.edge(bm, hn);
                    }
                    LabelScope::Local => {}
                }
            }
            buses_by_instance.entry(inst.id).or_default().push(BusInfo {
                prefix: prefix.clone(),
                members: members.clone(),
                start: bus.start,
                end: bus.end,
            });
            bus_records.push((
                bus.id,
                ResolvedSchematicBus {
                    name: bus.name.clone(),
                    scope: bus.scope,
                    sheet_instance_id: inst.id,
                    instance_path: inst.path.clone(),
                    members,
                },
            ));
        }
    }
    bus_records.sort_by(|a, b| {
        (&a.1.instance_path, &a.1.name, a.1.scope, a.0).cmp(&(
            &b.1.instance_path,
            &b.1.name,
            b.1.scope,
            b.0,
        ))
    });
    let bus_records: Vec<(BusId, ResolvedSchematicBus)> = {
        let mut seen = BTreeSet::new();
        bus_records
            .into_iter()
            .filter(|(_, b)| {
                seen.insert((
                    b.sheet_instance_id,
                    b.name.clone(),
                    b.scope,
                    b.members.clone(),
                ))
            })
            .collect()
    };

    // 5. Labels, power ports, and explicit name occurrences.
    let mut occurrences: Vec<NameOccurrence> = Vec::new();
    for (inst_idx, inst) in resolved.iter().enumerate() {
        for port in inst.sheet.power_ports.values() {
            let pid = g.node(NodeKey::Point(inst.id, port.pos));
            attach_at(&mut g, &resolved, inst_idx, port.pos, pid, &wire_nodes);
            let gn = g.node(NodeKey::GlobalNet(port.net_name.clone()));
            g.edge(pid, gn);
            occurrences.push(NameOccurrence {
                node: pid,
                name: port.net_name.clone(),
                scope: LabelScope::Global,
                location: port.pos,
                instance_idx: inst_idx,
                is_power: true,
                counts_for_conflict: true,
            });
        }
        for lbl in inst.sheet.labels.values() {
            let bus_members = expand_bus_name(&lbl.name);
            if !bus_members.is_empty() {
                let prefix = bus_prefix(&lbl.name).unwrap_or(&lbl.name).to_string();
                for member in &bus_members {
                    let sk = scope_node_key(inst.id, lbl.scope, member);
                    let sn = g.node(sk);
                    let bm = g.node(NodeKey::BusMember {
                        instance: inst.id,
                        prefix: prefix.clone(),
                        member: member.clone(),
                    });
                    g.edge(sn, bm);
                    for bus in buses_by_instance.get(&inst.id).into_iter().flatten() {
                        if bus.members.contains(member)
                            && point_on_segment(lbl.pos, bus.start, bus.end)
                        {
                            let bm2 = g.node(NodeKey::BusMember {
                                instance: inst.id,
                                prefix: bus.prefix.clone(),
                                member: member.clone(),
                            });
                            g.edge(sn, bm2);
                            g.edge(bm, bm2);
                        }
                    }
                }
                continue;
            }
            let pid = g.node(NodeKey::Point(inst.id, lbl.pos));
            attach_at(&mut g, &resolved, inst_idx, lbl.pos, pid, &wire_nodes);
            let sn = g.node(scope_node_key(inst.id, lbl.scope, &lbl.name));
            g.edge(pid, sn);
            let mapped_hier = lbl.scope == LabelScope::Hierarchical
                && (sheet_pin_node_by_child_name.contains_key(&(inst.id, lbl.name.clone()))
                    || bus_pin_children
                        .get(&inst.id)
                        .is_some_and(|set| set.contains(&lbl.name)));
            if lbl.scope == LabelScope::Hierarchical {
                if let Some(pins) = sheet_pin_node_by_child_name.get(&(inst.id, lbl.name.clone())) {
                    for &pn in pins {
                        g.edge(sn, pn);
                    }
                }
            }
            // A member-named label physically on a bus connects to that member.
            for bus in buses_by_instance.get(&inst.id).into_iter().flatten() {
                if bus.members.contains(&lbl.name) && point_on_segment(lbl.pos, bus.start, bus.end)
                {
                    let bm = g.node(NodeKey::BusMember {
                        instance: inst.id,
                        prefix: bus.prefix.clone(),
                        member: lbl.name.clone(),
                    });
                    g.edge(sn, bm);
                    g.edge(pid, bm);
                }
            }
            occurrences.push(NameOccurrence {
                node: sn,
                name: lbl.name.clone(),
                scope: lbl.scope,
                location: lbl.pos,
                instance_idx: inst_idx,
                is_power: false,
                counts_for_conflict: !mapped_hier,
            });
        }
    }

    // Union all edges.
    let mut uf = UnionFind::new(g.ids.len());
    for &(a, b) in &g.edges {
        uf.union(a, b);
    }

    // Group explicit names and power status by component.
    let mut primary_names_by_root: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut hier_names_by_root: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut conflict_names_by_root: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    // Track whether any Local-label occurrence exists for this root.
    let mut has_local_name_by_root: BTreeMap<usize, bool> = BTreeMap::new();
    let mut power_roots: BTreeSet<usize> = BTreeSet::new();
    let mut occ_by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, occ) in occurrences.iter().enumerate() {
        let root = uf.find(occ.node);
        if occ.scope == LabelScope::Hierarchical {
            hier_names_by_root
                .entry(root)
                .or_default()
                .insert(occ.name.clone());
        } else {
            primary_names_by_root
                .entry(root)
                .or_default()
                .insert(occ.name.clone());
        }
        if occ.scope == LabelScope::Local {
            *has_local_name_by_root.entry(root).or_insert(false) = true;
        }
        if occ.counts_for_conflict {
            conflict_names_by_root
                .entry(root)
                .or_default()
                .insert(occ.name.clone());
        }
        occ_by_root.entry(root).or_default().push(i);
        if occ.is_power {
            power_roots.insert(root);
        }
    }

    // Group pins and non-bus sheet pins by component.
    let mut pins_by_root: BTreeMap<usize, Vec<PinRef>> = BTreeMap::new();
    for (key, pref) in &pin_refs {
        let node_id = g.ids[&NodeKey::Pin(key.sheet_instance_id, key.symbol_id, key.pin_id)];
        let root = uf.find(node_id);
        pins_by_root.entry(root).or_default().push(pref.clone());
    }
    let mut sheet_pins_by_root: BTreeMap<usize, Vec<SheetPinRef>> = BTreeMap::new();
    for ((inst_id, pin_id), sref) in &sheet_pin_refs {
        if let Some(&node_id) = g.ids.get(&NodeKey::SheetPin(*inst_id, *pin_id)) {
            let root = uf.find(node_id);
            sheet_pins_by_root
                .entry(root)
                .or_default()
                .push(sref.clone());
        }
    }

    // Bus member lists by component.
    let mut bus_members_by_root: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for (_, bus) in &bus_records {
        for member in &bus.members {
            if let Some(&node_id) = g.ids.get(&NodeKey::BusMember {
                instance: bus.sheet_instance_id,
                prefix: bus_prefix(&bus.name).unwrap_or(&bus.name).to_string(),
                member: member.clone(),
            }) {
                let root = uf.find(node_id);
                bus_members_by_root
                    .entry(root)
                    .or_default()
                    .extend(bus.members.iter().cloned());
            }
        }
    }

    // Collect emit-worthy components in deterministic order.
    let mut roots: BTreeSet<usize> = BTreeSet::new();
    roots.extend(pins_by_root.keys().copied());
    roots.extend(primary_names_by_root.keys().copied());
    roots.extend(hier_names_by_root.keys().copied());
    roots.extend(sheet_pins_by_root.keys().copied());

    type ComponentSortKey = (
        bool,
        String,
        (u64, u64, u64),
        (u64, u64),
        Vec<SheetInstanceId>,
    );
    struct Component {
        pins: Vec<PinRef>,
        sheet_pins: Vec<SheetPinRef>,
        explicit_name: Option<String>,
        bus_members: Vec<String>,
        is_power: bool,
        is_local_name: bool,
        sort_key: ComponentSortKey,
    }
    let mut components: Vec<Component> = Vec::new();
    for root in roots {
        let pins = pins_by_root.remove(&root).unwrap_or_default();
        let sheet_pins = sheet_pins_by_root.remove(&root).unwrap_or_default();
        let primary_name = primary_names_by_root
            .get(&root)
            .and_then(|s| s.iter().next().cloned());
        let hier_name = hier_names_by_root
            .get(&root)
            .and_then(|s| s.iter().next().cloned());
        let explicit_name = primary_name.or(hier_name);
        let has_explicit = explicit_name.is_some();
        if !has_explicit && pins.len() < 2 {
            continue;
        }
        let bus_members: Vec<String> = bus_members_by_root
            .get(&root)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let first_pin = pins
            .first()
            .map(|p| (p.sheet_instance_id.0, p.symbol_id.0, p.pin_id.0))
            .unwrap_or((u64::MAX, u64::MAX, u64::MAX));
        let first_sp = sheet_pins
            .first()
            .map(|p| (p.sheet_instance_id.0, p.pin_id.0))
            .unwrap_or((u64::MAX, u64::MAX));
        let first_path = pins
            .first()
            .map(|p| p.instance_path.clone())
            .or_else(|| sheet_pins.first().map(|p| p.instance_path.clone()))
            .unwrap_or_default();
        let first_name = explicit_name.clone().unwrap_or_default();
        components.push(Component {
            pins,
            sheet_pins,
            explicit_name,
            bus_members,
            is_power: power_roots.contains(&root),
            is_local_name: *has_local_name_by_root.get(&root).unwrap_or(&false),
            sort_key: (has_explicit, first_name, first_pin, first_sp, first_path),
        });
    }
    components.sort_by(|a, b| a.sort_key.cmp(&b.sort_key));

    let mut nets = Vec::new();
    let mut pin_to_net = BTreeMap::new();
    let mut sheet_pin_to_net = BTreeMap::new();
    let mut anon_counter = 1usize;
    for comp in components {
        let net_name = if let Some(name) = &comp.explicit_name {
            // Differentiate local net names across repeated sheet instances
            // by including the instance path; global and power nets keep their
            // original name so they may merge design‑wide.
            if comp.is_local_name && comp.sort_key.4.len() > 1 {
                format!("{}({:?})", name, comp.sort_key.4)
            } else {
                name.clone()
            }
        } else {
            let n = format!("N${anon_counter}");
            anon_counter += 1;
            n
        };
        for p in &comp.pins {
            pin_to_net.insert(
                PinKey {
                    sheet_instance_id: p.sheet_instance_id,
                    symbol_id: p.symbol_id,
                    pin_id: p.pin_id,
                },
                net_name.clone(),
            );
        }
        for sp in &comp.sheet_pins {
            sheet_pin_to_net.insert((sp.sheet_instance_id, sp.pin_id), net_name.clone());
        }
        nets.push(ResolvedSchematicNet {
            name: net_name,
            pins: comp.pins,
            sheet_pins: comp.sheet_pins,
            is_power: comp.is_power,
            bus_members: comp.bus_members,
        });
    }

    // Conflicts: one component explicitly carrying multiple different names.
    let mut conflicts = Vec::new();
    for (root, names) in &conflict_names_by_root {
        if names.len() <= 1 {
            continue;
        }
        let list: Vec<String> = names.iter().cloned().collect();
        let occ_indices = occ_by_root.get(root).cloned().unwrap_or_default();
        let chosen = occ_indices
            .iter()
            .copied()
            .filter(|&i| occurrences[i].counts_for_conflict && occurrences[i].name != list[0])
            .min_by_key(|&i| {
                let o = &occurrences[i];
                (
                    o.name.clone(),
                    resolved[o.instance_idx].path.clone(),
                    o.location,
                )
            })
            .or_else(|| {
                occ_indices
                    .iter()
                    .copied()
                    .filter(|&i| occurrences[i].counts_for_conflict)
                    .min_by_key(|&i| {
                        let o = &occurrences[i];
                        (
                            o.name.clone(),
                            resolved[o.instance_idx].path.clone(),
                            o.location,
                        )
                    })
            });
        let Some(ci) = chosen else {
            continue;
        };
        let occ = &occurrences[ci];
        let inst = &resolved[occ.instance_idx];
        conflicts.push(SchematicNetConflict {
            sheet_id: inst.sheet_id,
            sheet_instance_id: inst.id,
            instance_path: inst.path.clone(),
            names: list.clone(),
            location: occ.location,
            description: format!(
                "Conflicting net labels/power ports shorted together: {}",
                list.join(", ")
            ),
        });
    }
    conflicts.sort_by(|a, b| {
        (
            &a.instance_path,
            a.location,
            a.names.clone(),
            a.sheet_id,
            a.sheet_instance_id,
        )
            .cmp(&(
                &b.instance_path,
                b.location,
                b.names.clone(),
                b.sheet_id,
                b.sheet_instance_id,
            ))
    });

    SchematicConnectivity {
        nets,
        buses: bus_records.into_iter().map(|(_, b)| b).collect(),
        pin_to_net,
        sheet_pin_to_net,
        no_connect_pins,
        conflicts,
    }
}

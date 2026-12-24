//! Schematic graph and SPICE netlist generation.

use crate::components::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchematicPin {
    pub pin_id: usize,
    pub name: String,
    pub offset_x: f32,
    pub offset_y: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchematicComponent {
    pub id: usize,
    pub ref_des: String, // e.g. "R1", "C1", "D1", "V1"
    pub kind: ComponentKind,
    pub props: ComponentProps,
    pub pos_x: f32,
    pub pos_y: f32,
    pub rotation_deg: i32, // 0, 90, 180, 270
    pub flipped_h: bool,
    pub flipped_v: bool,
    #[serde(default)]
    pub ref_offset: (f32, f32),
    #[serde(default)]
    pub val_offset: (f32, f32),
}

impl SchematicComponent {
    pub fn new(id: usize, kind: ComponentKind, pos_x: f32, pos_y: f32) -> Self {
        let ref_des = format!("{}{}", kind.prefix(), id);
        let props = ComponentProps::default_for(&kind);
        Self {
            id,
            ref_des,
            kind,
            props,
            pos_x,
            pos_y,
            rotation_deg: 0,
            flipped_h: false,
            flipped_v: false,
            ref_offset: (0.0, 0.0),
            val_offset: (0.0, 0.0),
        }
    }

    pub fn pins(&self) -> Vec<SchematicPin> {
        match self.kind {
            ComponentKind::Resistor | ComponentKind::Capacitor | ComponentKind::Inductor => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "1".into(),
                    offset_x: -25.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "2".into(),
                    offset_x: 25.0,
                    offset_y: 0.0,
                },
            ],
            ComponentKind::CurrentProbe => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "+".into(),
                    offset_x: -20.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "-".into(),
                    offset_x: 20.0,
                    offset_y: 0.0,
                },
            ],
            ComponentKind::Diode => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "A".into(),
                    offset_x: -20.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "K".into(),
                    offset_x: 20.0,
                    offset_y: 0.0,
                },
            ],
            ComponentKind::VoltageSource | ComponentKind::CurrentSource => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "+".into(),
                    offset_x: 0.0,
                    offset_y: -25.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "-".into(),
                    offset_x: 0.0,
                    offset_y: 25.0,
                },
            ],
            ComponentKind::Ground => vec![SchematicPin {
                pin_id: 0,
                name: "GND".into(),
                offset_x: 0.0,
                offset_y: -10.0,
            }],
            ComponentKind::OpAmp => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "IN+".into(),
                    offset_x: -30.0,
                    offset_y: -15.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "IN-".into(),
                    offset_x: -30.0,
                    offset_y: 15.0,
                },
                SchematicPin {
                    pin_id: 2,
                    name: "OUT".into(),
                    offset_x: 30.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 3,
                    name: "VCC".into(),
                    offset_x: 0.0,
                    offset_y: -30.0,
                },
                SchematicPin {
                    pin_id: 4,
                    name: "VEE".into(),
                    offset_x: 0.0,
                    offset_y: 30.0,
                },
            ],
            ComponentKind::VoltageRegulator => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "IN".into(),
                    offset_x: -30.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "GND".into(),
                    offset_x: 0.0,
                    offset_y: 25.0,
                },
                SchematicPin {
                    pin_id: 2,
                    name: "OUT".into(),
                    offset_x: 30.0,
                    offset_y: 0.0,
                },
            ],
            ComponentKind::Bjt => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "C".into(),
                    offset_x: 15.0,
                    offset_y: -20.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "B".into(),
                    offset_x: -20.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 2,
                    name: "E".into(),
                    offset_x: 15.0,
                    offset_y: 20.0,
                },
            ],
            ComponentKind::Mosfet => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "D".into(),
                    offset_x: 15.0,
                    offset_y: -20.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "G".into(),
                    offset_x: -20.0,
                    offset_y: 0.0,
                },
                SchematicPin {
                    pin_id: 2,
                    name: "S".into(),
                    offset_x: 15.0,
                    offset_y: 20.0,
                },
            ],
            ComponentKind::DcMotor => vec![
                SchematicPin {
                    pin_id: 0,
                    name: "+".into(),
                    offset_x: -25.0,
                    offset_y: -10.0,
                },
                SchematicPin {
                    pin_id: 1,
                    name: "-".into(),
                    offset_x: -25.0,
                    offset_y: 10.0,
                },
                SchematicPin {
                    pin_id: 2,
                    name: "RPM".into(),
                    offset_x: 25.0,
                    offset_y: 0.0,
                },
            ],
            ComponentKind::Microcontroller => {
                let mcu_cfg = self.props.mcu_config.clone().unwrap_or_default();
                let reg = core_device_db::ChipFamilyRegistry::default();
                let db_pins = reg.get_pins(&mcu_cfg.family_name, &mcu_cfg.part_number);

                let mut pin_names: Vec<String> = if db_pins.is_empty() {
                    vec![
                        "VDD".into(),
                        "NRST".into(),
                        "PA2".into(),
                        "PA3".into(),
                        "GND".into(),
                        "PA5".into(),
                        "PA6".into(),
                        "PA7".into(),
                    ]
                } else {
                    db_pins.into_iter().map(|p| p.pin_name).collect()
                };

                for name in &mut pin_names {
                    if let Some(func) = mcu_cfg.pin_assignments.get(name.as_str()) {
                        if func != "Default" {
                            *name = format!("{}/{}", name, func);
                        }
                    }
                }

                let total = pin_names.len();
                let mid = total.div_ceil(2);
                let left_slice: Vec<(usize, &str)> = pin_names[..mid]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (i, s.as_str()))
                    .collect();
                let right_slice: Vec<(usize, &str)> = pin_names[mid..]
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (mid + i, s.as_str()))
                    .collect();

                let layout = crate::layout::SymbolLayoutEngine::layout_mcu(
                    &mcu_cfg.part_number,
                    mcu_cfg.sysclk_mhz(),
                    "Protocol Output Active",
                    &left_slice,
                    &right_slice,
                );

                let half_w = layout.symbol_width * 0.5;
                let row_step = 24.0_f32;
                let mut pins = Vec::with_capacity(total);

                let left_start_y = -((mid.saturating_sub(1)) as f32 * row_step) * 0.5;
                for (i, name) in pin_names[..mid].iter().enumerate() {
                    pins.push(SchematicPin {
                        pin_id: i,
                        name: name.clone(),
                        offset_x: -half_w,
                        offset_y: left_start_y + i as f32 * row_step,
                    });
                }

                let right_count = total - mid;
                let right_start_y = -((right_count.saturating_sub(1)) as f32 * row_step) * 0.5;
                for (i, name) in pin_names[mid..].iter().enumerate() {
                    pins.push(SchematicPin {
                        pin_id: mid + i,
                        name: name.clone(),
                        offset_x: half_w,
                        offset_y: right_start_y + i as f32 * row_step,
                    });
                }
                pins
            }
            ComponentKind::Custom(ref plugin_id) => {
                let plugins = crate::plugin::CustomComponentPlugin::load_all();
                if let Some(p) = plugins.iter().find(|pl| &pl.id == plugin_id) {
                    let half_w = p.symbol_width * 0.5;
                    let mut left_idx = 0usize;
                    let mut right_idx = 0usize;
                    let mut out = Vec::with_capacity(p.pins.len());
                    for (idx, pin) in p.pins.iter().enumerate() {
                        match pin.side {
                            crate::plugin::PinSide::Left => {
                                out.push(SchematicPin {
                                    pin_id: idx,
                                    name: pin.name.clone(),
                                    offset_x: -half_w,
                                    offset_y: -20.0 + left_idx as f32 * 22.0,
                                });
                                left_idx += 1;
                            }
                            crate::plugin::PinSide::Right => {
                                out.push(SchematicPin {
                                    pin_id: idx,
                                    name: pin.name.clone(),
                                    offset_x: half_w,
                                    offset_y: -20.0 + right_idx as f32 * 22.0,
                                });
                                right_idx += 1;
                            }
                        }
                    }
                    out
                } else {
                    vec![
                        SchematicPin {
                            pin_id: 0,
                            name: "1".into(),
                            offset_x: -30.0,
                            offset_y: 0.0,
                        },
                        SchematicPin {
                            pin_id: 1,
                            name: "2".into(),
                            offset_x: 30.0,
                            offset_y: 0.0,
                        },
                    ]
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PinAddress {
    pub component_id: usize,
    pub pin_id: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchematicWire {
    pub id: usize,
    pub from: PinAddress,
    pub to: PinAddress,
    #[serde(default)]
    pub waypoints: Vec<(f32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum AnalysisCommand {
    #[default]
    OperatingPoint,
    Transient {
        step: String,
        stop: String,
        start: Option<String>,
        uic: bool,
    },
    AcSweep {
        variation: String, // "dec", "oct", "lin"
        points: usize,
        start_freq: String,
        stop_freq: String,
    },
    DcSweep {
        source: String,
        start: String,
        stop: String,
        step: String,
    },
    Noise {
        output_node: String,
        input_source: String,
        variation: String,
        points: usize,
        start_freq: String,
        stop_freq: String,
    },
    TransferFunction {
        output_node: String,
        input_source: String,
    },
    Fourier {
        fund_freq: String,
        output_node: String,
        tran_step: String,
        tran_stop: String,
    },
    Measure {
        tran_step: String,
        tran_stop: String,
        expr: String,
    },
    TempSweep {
        temps_c: Vec<f64>,
    },
}

/// Scope of a schematic net label, matching KiCad's Local, Global, and Hierarchical labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum NetLabelScope {
    /// Sheet-local net label (KiCad `(label ...)`)
    #[default]
    Local,
    /// Project-wide global net label bridging all sheets (KiCad `(global_label ...)`)
    Global,
    /// Hierarchical sheet-interface label (KiCad `(hierarchical_label ...)`)
    Hierarchical,
}

/// A textual net label attached to a pin or wire node
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NetLabel {
    pub id: usize,
    pub text: String,
    pub pos_x: f32,
    pub pos_y: f32,
    pub attached_pin: Option<PinAddress>,
    #[serde(default)]
    pub scope: NetLabelScope,
}

/// Direction of a hierarchical sheet port
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PortDirection {
    Input,
    Output,
    Bidirectional,
    Power,
}

/// A hierarchical port for cross-sheet schematic electrical connectivity
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HierarchicalPort {
    pub id: usize,
    pub name: String,
    pub direction: PortDirection,
    pub pos_x: f32,
    pub pos_y: f32,
    pub attached_pin: Option<PinAddress>,
}

/// Category filter controlling which items can be selected via click or marquee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionFilter {
    pub all_items: bool,
    pub symbols_footprints: bool,
    pub wires_traces: bool,
    pub labels: bool,
    pub graphics: bool,
    pub images: bool,
    pub text: bool,
    pub other_items: bool,
}

impl Default for SelectionFilter {
    fn default() -> Self {
        Self {
            all_items: true,
            symbols_footprints: true,
            wires_traces: true,
            labels: true,
            graphics: true,
            images: true,
            text: true,
            other_items: true,
        }
    }
}

impl SelectionFilter {
    pub fn set_all(&mut self, val: bool) {
        self.all_items = val;
        self.symbols_footprints = val;
        self.wires_traces = val;
        self.labels = val;
        self.graphics = val;
        self.images = val;
        self.text = val;
        self.other_items = val;
    }

    pub fn sync_all_flag(&mut self) {
        self.all_items = self.symbols_footprints
            && self.wires_traces
            && self.labels
            && self.graphics
            && self.images
            && self.text
            && self.other_items;
    }
}

fn default_ambient_temp_c() -> f64 {
    27.0
}

fn default_light_lux() -> f64 {
    500.0
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchematicDocument {
    pub title: String,
    pub components: Vec<SchematicComponent>,
    pub wires: Vec<SchematicWire>,
    #[serde(default)]
    pub net_labels: Vec<NetLabel>,
    #[serde(default)]
    pub ports: Vec<HierarchicalPort>,
    pub next_id: usize,
    pub analysis: AnalysisCommand,
    #[serde(default = "default_ambient_temp_c")]
    pub ambient_temp_c: f64,
    #[serde(default)]
    pub supply_ripple_mv: f64,
    #[serde(default = "default_light_lux")]
    pub external_light_lux: f64,
}

impl SchematicDocument {
    pub fn new(title: &str) -> Self {
        Self {
            title: title.into(),
            components: Vec::new(),
            wires: Vec::new(),
            net_labels: Vec::new(),
            ports: Vec::new(),
            next_id: 1,
            analysis: AnalysisCommand::default(),
            ambient_temp_c: 27.0,
            supply_ripple_mv: 0.0,
            external_light_lux: 500.0,
        }
    }

    pub fn add_component(&mut self, kind: ComponentKind, pos_x: f32, pos_y: f32) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let comp = SchematicComponent::new(id, kind, pos_x, pos_y);
        self.components.push(comp);
        id
    }

    pub fn add_wire(&mut self, from: PinAddress, to: PinAddress) -> usize {
        self.add_wire_with_waypoints(from, to, Vec::new())
    }

    pub fn add_wire_with_waypoints(
        &mut self,
        from: PinAddress,
        to: PinAddress,
        waypoints: Vec<(f32, f32)>,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.wires.push(SchematicWire {
            id,
            from,
            to,
            waypoints,
        });
        id
    }

    pub fn add_net_label(
        &mut self,
        text: &str,
        pos_x: f32,
        pos_y: f32,
        attached_pin: Option<PinAddress>,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.net_labels.push(NetLabel {
            id,
            text: text.to_string(),
            pos_x,
            pos_y,
            attached_pin,
            scope: NetLabelScope::Local,
        });
        id
    }

    pub fn add_port(
        &mut self,
        name: &str,
        direction: PortDirection,
        pos_x: f32,
        pos_y: f32,
        attached_pin: Option<PinAddress>,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        self.ports.push(HierarchicalPort {
            id,
            name: name.to_string(),
            direction,
            pos_x,
            pos_y,
            attached_pin,
        });
        id
    }

    pub fn remove_component(&mut self, id: usize) {
        self.components.retain(|c| c.id != id);
        self.wires
            .retain(|w| w.from.component_id != id && w.to.component_id != id);
        self.net_labels
            .retain(|nl| nl.attached_pin.as_ref().map(|p| p.component_id) != Some(id));
        self.ports
            .retain(|p| p.attached_pin.as_ref().map(|pin| pin.component_id) != Some(id));
    }

    pub fn remove_wire(&mut self, id: usize) {
        self.wires.retain(|w| w.id != id);
    }

    pub fn remove_net_label(&mut self, id: usize) {
        self.net_labels.retain(|nl| nl.id != id);
    }

    pub fn remove_port(&mut self, id: usize) {
        self.ports.retain(|p| p.id != id);
    }

    /// Calculate bounding box for a component in schematic coordinates
    pub fn component_bounding_box(&self, comp_id: usize) -> Option<crate::layout::BoundingBox> {
        let comp = self.components.iter().find(|c| c.id == comp_id)?;
        let (w, h) = if comp.kind == ComponentKind::Microcontroller {
            if let Some(ref mcu) = comp.props.mcu_config {
                let left_pins = vec![(0, "VDD"), (1, "NRST"), (2, "PA2"), (3, "PA3")];
                let right_pins = vec![(4, "GND"), (5, "PA5"), (6, "PA6"), (7, "PA7")];
                let layout = crate::layout::SymbolLayoutEngine::layout_mcu(
                    &mcu.part_number,
                    mcu.sysclk_mhz(),
                    "Protocol Output Active",
                    &left_pins,
                    &right_pins,
                );
                (layout.symbol_width, layout.symbol_height)
            } else {
                (220.0, 140.0)
            }
        } else {
            (60.0, 50.0)
        };
        Some(crate::layout::BoundingBox::from_center_size(
            comp.pos_x, comp.pos_y, w, h,
        ))
    }

    /// Select components and wires intersecting or enclosed by a marquee rectangle.
    /// Uses intersecting enclosure (standard EDA vector selection rule).
    pub fn select_intersecting(
        &self,
        marquee: &crate::layout::BoundingBox,
    ) -> (Vec<usize>, Vec<usize>) {
        self.select_intersecting_filtered(marquee, &SelectionFilter::default())
    }

    /// Select components and wires intersecting a marquee rectangle, respecting `SelectionFilter`.
    pub fn select_intersecting_filtered(
        &self,
        marquee: &crate::layout::BoundingBox,
        filter: &SelectionFilter,
    ) -> (Vec<usize>, Vec<usize>) {
        let mut selected_comps = Vec::new();
        if filter.symbols_footprints {
            for c in &self.components {
                if let Some(bbox) = self.component_bounding_box(c.id) {
                    if bbox.intersects(marquee, 0.0) {
                        selected_comps.push(c.id);
                    }
                }
            }
        }

        // For wires, check if their bounding box intersects the marquee
        let mut selected_wires = Vec::new();
        if !filter.wires_traces {
            return (selected_comps, selected_wires);
        }
        let mut pin_pos = HashMap::new();
        for c in &self.components {
            for p in c.pins() {
                let rad = (c.rotation_deg as f32).to_radians();
                let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                pin_pos.insert(
                    PinAddress {
                        component_id: c.id,
                        pin_id: p.pin_id,
                    },
                    (c.pos_x + rx, c.pos_y + ry),
                );
            }
        }

        for w in &self.wires {
            if let (Some(&(x1, y1)), Some(&(x2, y2))) = (pin_pos.get(&w.from), pin_pos.get(&w.to)) {
                let min_x = x1.min(x2);
                let max_x = x1.max(x2);
                let min_y = y1.min(y2);
                let max_y = y1.max(y2);
                let wire_box = crate::layout::BoundingBox::new(min_x, min_y, max_x, max_y);
                if wire_box.intersects(marquee, 2.0) {
                    selected_wires.push(w.id);
                }
            }
        }

        (selected_comps, selected_wires)
    }

    /// Bulk remove multiple components and wires simultaneously,
    /// ensuring any connected wires are safely cleaned up with zero dangling references.
    pub fn remove_selection(&mut self, comp_ids: &[usize], wire_ids: &[usize]) {
        let comp_set: std::collections::HashSet<usize> = comp_ids.iter().copied().collect();
        let wire_set: std::collections::HashSet<usize> = wire_ids.iter().copied().collect();

        self.components.retain(|c| !comp_set.contains(&c.id));
        self.wires.retain(|w| {
            !wire_set.contains(&w.id)
                && !comp_set.contains(&w.from.component_id)
                && !comp_set.contains(&w.to.component_id)
        });
    }

    /// Resolve connectivity graph into SPICE net numbers
    pub fn resolve_nets(&self) -> HashMap<PinAddress, String> {
        let mut parent: HashMap<PinAddress, PinAddress> = HashMap::new();

        fn find(parent: &mut HashMap<PinAddress, PinAddress>, x: &PinAddress) -> PinAddress {
            if let Some(p) = parent.get(x).cloned() {
                if p != *x {
                    let root = find(parent, &p);
                    parent.insert(x.clone(), root.clone());
                    root
                } else {
                    p
                }
            } else {
                parent.insert(x.clone(), x.clone());
                x.clone()
            }
        }

        fn union(parent: &mut HashMap<PinAddress, PinAddress>, a: &PinAddress, b: &PinAddress) {
            let root_a = find(parent, a);
            let root_b = find(parent, b);
            if root_a != root_b {
                parent.insert(root_a, root_b);
            }
        }

        // Initialize all pins
        for c in &self.components {
            for p in c.pins() {
                let addr = PinAddress {
                    component_id: c.id,
                    pin_id: p.pin_id,
                };
                parent.insert(addr.clone(), addr);
            }
        }

        // Union wires
        for w in &self.wires {
            union(&mut parent, &w.from, &w.to);
        }

        // Helper to find pin closest to (x, y) if attached_pin is None
        let find_closest_pin = |px: f32, py: f32| -> Option<PinAddress> {
            let mut closest = None;
            let mut min_d2 = 30.0 * 30.0; // 30px snap radius
            for c in &self.components {
                for p in c.pins() {
                    let rad = (c.rotation_deg as f32).to_radians();
                    let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                    let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                    let pin_x = c.pos_x + rx;
                    let pin_y = c.pos_y + ry;
                    let d2 = (pin_x - px) * (pin_x - px) + (pin_y - py) * (pin_y - py);
                    if d2 <= min_d2 {
                        min_d2 = d2;
                        closest = Some(PinAddress {
                            component_id: c.id,
                            pin_id: p.pin_id,
                        });
                    }
                }
            }
            closest
        };

        // Group pins sharing the same NetLabel text on this sheet
        let mut label_pins: HashMap<String, Vec<PinAddress>> = HashMap::new();
        for nl in &self.net_labels {
            let pin = nl
                .attached_pin
                .clone()
                .or_else(|| find_closest_pin(nl.pos_x, nl.pos_y));
            if let Some(p) = pin {
                label_pins.entry(nl.text.clone()).or_default().push(p);
            }
        }
        for pins in label_pins.values() {
            if pins.len() >= 2 {
                for i in 1..pins.len() {
                    union(&mut parent, &pins[0], &pins[i]);
                }
            }
        }

        // Also group pins attached to ports with the same name
        let mut port_pins: HashMap<String, Vec<PinAddress>> = HashMap::new();
        for port in &self.ports {
            let pin = port
                .attached_pin
                .clone()
                .or_else(|| find_closest_pin(port.pos_x, port.pos_y));
            if let Some(p) = pin {
                port_pins.entry(port.name.clone()).or_default().push(p);
            }
        }
        for pins in port_pins.values() {
            if pins.len() >= 2 {
                for i in 1..pins.len() {
                    union(&mut parent, &pins[0], &pins[i]);
                }
            }
        }

        // Find which root groups contain ground
        let mut gnd_roots = HashSet::new();
        for c in &self.components {
            if c.kind == ComponentKind::Ground {
                let addr = PinAddress {
                    component_id: c.id,
                    pin_id: 0,
                };
                let root = find(&mut parent, &addr);
                gnd_roots.insert(root);
            }
        }
        for (text, pins) in &label_pins {
            if text.eq_ignore_ascii_case("GND") || text == "0" {
                for p in pins {
                    let root = find(&mut parent, p);
                    gnd_roots.insert(root);
                }
            }
        }
        for (name, pins) in &port_pins {
            if name.eq_ignore_ascii_case("GND") || name == "0" {
                for p in pins {
                    let root = find(&mut parent, p);
                    gnd_roots.insert(root);
                }
            }
        }

        // Map root groups to custom net names if labeled
        let mut root_to_custom_name = HashMap::new();
        for (text, pins) in &label_pins {
            if !text.eq_ignore_ascii_case("GND") && text != "0" {
                if let Some(p) = pins.first() {
                    let root = find(&mut parent, p);
                    root_to_custom_name.insert(root, text.clone());
                }
            }
        }
        for (name, pins) in &port_pins {
            if !name.eq_ignore_ascii_case("GND") && name != "0" {
                if let Some(p) = pins.first() {
                    let root = find(&mut parent, p);
                    root_to_custom_name
                        .entry(root)
                        .or_insert_with(|| name.clone());
                }
            }
        }

        // Assign net names / numbers
        let mut net_map = HashMap::new();
        let mut root_to_net_name = HashMap::new();
        let mut next_net_num = 1;

        for c in &self.components {
            for p in c.pins() {
                let addr = PinAddress {
                    component_id: c.id,
                    pin_id: p.pin_id,
                };
                let root = find(&mut parent, &addr);
                let net_name = if gnd_roots.contains(&root) {
                    "0".to_string()
                } else if let Some(named) = root_to_custom_name.get(&root) {
                    named.clone()
                } else {
                    root_to_net_name
                        .entry(root)
                        .or_insert_with(|| {
                            let name = format!("{next_net_num}");
                            next_net_num += 1;
                            name
                        })
                        .clone()
                };
                net_map.insert(addr, net_name);
            }
        }

        net_map
    }

    /// Generate clean, valid, professional SPICE netlist string
    pub fn generate_netlist(&self) -> String {
        let nets = self.resolve_nets();
        let mut out = String::new();

        out.push_str(&format!("* {}\n", self.title));
        out.push_str("* Generated by Embedded Studio Simulation Engine (ngspice-backed)\n\n");

        // Collect models and subcircuits needed
        let mut needed_diode_models = HashSet::new();
        let mut needed_bjt_models = HashSet::new();
        let mut has_mosfet = false;
        let mut has_opamp = false;
        let mut has_regulator = false;
        let mut has_motor = false;

        for c in &self.components {
            match c.kind {
                ComponentKind::Diode => {
                    if let Some(ref m) = c.props.diode_model {
                        needed_diode_models.insert(m.clone());
                    } else {
                        needed_diode_models.insert(DiodeModel::Switching1N4148);
                    }
                }
                ComponentKind::Bjt => {
                    if let Some(ref m) = c.props.bjt_model {
                        needed_bjt_models.insert(m.clone());
                    } else {
                        needed_bjt_models.insert(BjtPolarity::Npn2N2222);
                    }
                }
                ComponentKind::Mosfet => has_mosfet = true,
                ComponentKind::OpAmp => has_opamp = true,
                ComponentKind::VoltageRegulator => has_regulator = true,
                ComponentKind::DcMotor => has_motor = true,
                _ => {}
            }
        }

        // Emit Models
        for m in needed_diode_models {
            out.push_str(&format!("{}\n", m.spice_definition()));
        }
        for m in needed_bjt_models {
            out.push_str(&format!("{}\n", m.spice_definition()));
        }
        if has_mosfet {
            out.push_str(".model 2N7000 NMOS(Level=3 Vto=2.1 Kp=0.12 Rd=0.5 Rs=0.5 Cgs=50p Cgd=10p Pb=0.8)\n");
        }

        // Emit Subcircuits
        if has_opamp {
            out.push_str("\n* LM358 / TL072 Macromodel Subcircuit\n");
            out.push_str(".subckt LM358 in_p in_n out vcc vee\n");
            out.push_str("Rin in_p in_n 2Meg\n");
            out.push_str("Cin in_p in_n 3p\n");
            out.push_str("E1 n_gain 0 in_p in_n 100000\n");
            out.push_str("R1 n_gain n_int 100k\n");
            out.push_str("C1 n_int 0 159p\n");
            out.push_str("Eout n_out 0 n_int 0 1.0\n");
            out.push_str("Rout n_out out 50\n");
            out.push_str(".ends LM358\n\n");
        }

        if has_regulator {
            out.push_str("\n* LM7805 Linear Regulator Macromodel Subcircuit\n");
            out.push_str(".subckt LM7805 in gnd out\n");
            out.push_str("Rin in gnd 10k\n");
            out.push_str("Vref n_ref gnd 5.0\n");
            out.push_str("Ereg out gnd n_ref gnd 1.0\n");
            out.push_str("Rout out gnd 0.05\n");
            out.push_str("Cout out gnd 10u\n");
            out.push_str(".ends LM7805\n\n");
        }

        if has_motor {
            out.push_str(
                "\n* DC Motor (RLC + Back-EMF Equivalent Circuit, Simplified Approximation)\n",
            );
            out.push_str(".subckt DCMOTOR p m w_rpm\n");
            out.push_str("Ra p 1 2.5\n");
            out.push_str("La 1 2 1.2m\n");
            out.push_str("B_emf 2 m V=0.05*V(3)\n");
            out.push_str("B_torque 0 3 I=0.05*I(Ra)\n");
            out.push_str("C_inertia 3 0 1e-5\n");
            out.push_str("R_damping 3 0 10k\n");
            out.push_str("B_rpm w_rpm 0 V=V(3)*9.549296\n");
            out.push_str("R_rpm w_rpm 0 1Meg\n");
            out.push_str(".ends DCMOTOR\n\n");
        }

        // Emit Components
        out.push_str("* Circuit Elements\n");
        for c in &self.components {
            if c.kind == ComponentKind::Ground {
                continue;
            }

            let pin_net = |pin_id: usize| -> String {
                nets.get(&PinAddress {
                    component_id: c.id,
                    pin_id,
                })
                .cloned()
                .unwrap_or_else(|| "0".into())
            };

            match c.kind {
                ComponentKind::Resistor => {
                    let n1 = pin_net(0);
                    let n2 = pin_net(1);
                    out.push_str(&format!(
                        "{} {} {} {}\n",
                        c.ref_des, n1, n2, c.props.value_str
                    ));
                }
                ComponentKind::Capacitor => {
                    let n1 = pin_net(0);
                    let n2 = pin_net(1);
                    if let Some(ref esr) = c.props.esr_str {
                        if !esr.is_empty() && esr != "0" {
                            let int_node = format!("n_esr_{}", c.id);
                            out.push_str(&format!(
                                "{} {} {} {}\n",
                                c.ref_des, n1, int_node, c.props.value_str
                            ));
                            out.push_str(&format!("R_esr_{} {} {} {}\n", c.id, int_node, n2, esr));
                            continue;
                        }
                    }
                    out.push_str(&format!(
                        "{} {} {} {}\n",
                        c.ref_des, n1, n2, c.props.value_str
                    ));
                }
                ComponentKind::Inductor => {
                    let n1 = pin_net(0);
                    let n2 = pin_net(1);
                    if let Some(ref rser) = c.props.r_series_str {
                        if !rser.is_empty() && rser != "0" {
                            let int_node = format!("n_rser_{}", c.id);
                            out.push_str(&format!(
                                "{} {} {} {}\n",
                                c.ref_des, n1, int_node, c.props.value_str
                            ));
                            out.push_str(&format!("R_ser_{} {} {} {}\n", c.id, int_node, n2, rser));
                            continue;
                        }
                    }
                    out.push_str(&format!(
                        "{} {} {} {}\n",
                        c.ref_des, n1, n2, c.props.value_str
                    ));
                }
                ComponentKind::Diode => {
                    let a = pin_net(0);
                    let k = pin_net(1);
                    let model = c
                        .props
                        .diode_model
                        .as_ref()
                        .map(|m| m.model_name())
                        .unwrap_or("D1N4148");
                    out.push_str(&format!("{} {} {} {}\n", c.ref_des, a, k, model));
                }
                ComponentKind::VoltageSource => {
                    let np = pin_net(0);
                    let nm = pin_net(1);
                    if let Some(ref wf) = c.props.source_waveform {
                        match wf {
                            VoltageSourceWaveform::Dc { voltage } => {
                                out.push_str(&format!(
                                    "{} {} {} DC {}\n",
                                    c.ref_des, np, nm, voltage
                                ));
                            }
                            VoltageSourceWaveform::Ac {
                                amplitude,
                                frequency: _,
                                phase,
                            } => {
                                out.push_str(&format!(
                                    "{} {} {} AC {} {}\n",
                                    c.ref_des, np, nm, amplitude, phase
                                ));
                            }
                            VoltageSourceWaveform::Pulse {
                                v_initial,
                                v_pulsed,
                                delay,
                                rise_time,
                                fall_time,
                                pulse_width,
                                period,
                            } => {
                                out.push_str(&format!(
                                    "{} {} {} PULSE({} {} {} {} {} {} {})\n",
                                    c.ref_des,
                                    np,
                                    nm,
                                    v_initial,
                                    v_pulsed,
                                    delay,
                                    rise_time,
                                    fall_time,
                                    pulse_width,
                                    period
                                ));
                            }
                            VoltageSourceWaveform::Sine {
                                offset,
                                amplitude,
                                frequency,
                            } => {
                                out.push_str(&format!(
                                    "{} {} {} SINE({} {} {})\n",
                                    c.ref_des, np, nm, offset, amplitude, frequency
                                ));
                            }
                        }
                    } else {
                        out.push_str(&format!(
                            "{} {} {} DC {}\n",
                            c.ref_des, np, nm, c.props.value_str
                        ));
                    }
                }
                ComponentKind::CurrentSource => {
                    let np = pin_net(0);
                    let nm = pin_net(1);
                    out.push_str(&format!(
                        "{} {} {} DC {}\n",
                        c.ref_des, np, nm, c.props.value_str
                    ));
                }
                ComponentKind::CurrentProbe => {
                    let np = pin_net(0);
                    let nm = pin_net(1);
                    // Ideal 0V shunt ammeter: ngspice measures branch current through 0V DC source
                    out.push_str(&format!("V_{} {} {} DC 0\n", c.ref_des, np, nm));
                }
                ComponentKind::OpAmp => {
                    let inp = pin_net(0);
                    let inm = pin_net(1);
                    let out_pin = pin_net(2);
                    let vcc = pin_net(3);
                    let vee = pin_net(4);
                    out.push_str(&format!(
                        "{} {} {} {} {} {} LM358\n",
                        c.ref_des, inp, inm, out_pin, vcc, vee
                    ));
                }
                ComponentKind::VoltageRegulator => {
                    let in_pin = pin_net(0);
                    let gnd_pin = pin_net(1);
                    let out_pin = pin_net(2);
                    out.push_str(&format!(
                        "{} {} {} {} LM7805\n",
                        c.ref_des, in_pin, gnd_pin, out_pin
                    ));
                }
                ComponentKind::Bjt => {
                    let col = pin_net(0);
                    let base = pin_net(1);
                    let emit = pin_net(2);
                    let model = c
                        .props
                        .bjt_model
                        .as_ref()
                        .map(|m| m.model_name())
                        .unwrap_or("Q2N2222");
                    out.push_str(&format!(
                        "{} {} {} {} {}\n",
                        c.ref_des, col, base, emit, model
                    ));
                }
                ComponentKind::Mosfet => {
                    let dr = pin_net(0);
                    let gt = pin_net(1);
                    let sc = pin_net(2);
                    out.push_str(&format!(
                        "{} {} {} {} {} 2N7000\n",
                        c.ref_des, dr, gt, sc, sc
                    ));
                }
                ComponentKind::DcMotor => {
                    let p = pin_net(0);
                    let m = pin_net(1);
                    let rpm = pin_net(2);
                    out.push_str(&format!("{} {} {} {} DCMOTOR\n", c.ref_des, p, m, rpm));
                }
                ComponentKind::Microcontroller => {
                    let vdd = pin_net(0);
                    let gnd = pin_net(4);
                    out.push_str(&format!(
                        "* Microcontroller {} ({})\n",
                        c.ref_des, c.props.value_str
                    ));
                    out.push_str(&format!("R_mcu_pwr_{} {} {} 100k\n", c.id, vdd, gnd));
                    out.push_str(&format!("C_mcu_dec_{} {} {} 100n\n", c.id, vdd, gnd));

                    if let Some(ref mcu) = c.props.mcu_config {
                        for (pin_id, role) in &mcu.pin_roles {
                            if role.is_protocol_signal() {
                                let p_net = pin_net(*pin_id);
                                match role {
                                    McuPinRole::UsartTx => {
                                        let bit_period = 1.0 / (mcu.usart_baud as f64).max(1.0);
                                        let pw = bit_period;
                                        let period = bit_period * 2.0;
                                        out.push_str(&format!(
                                            "* {} USART_TX approx signal ({} baud)\n",
                                            c.ref_des, mcu.usart_baud
                                        ));
                                        out.push_str(&format!("V_mcu_tx_{}_{} {} {} PULSE(0 3.3 0 10n 10n {:e} {:e})\n",
                                            c.id, pin_id, p_net, gnd, pw, period));
                                    }
                                    McuPinRole::SpiSck => {
                                        let freq = (mcu.spi_freq_hz as f64).max(100.0);
                                        let period = 1.0 / freq;
                                        let pw = period / 2.0;
                                        out.push_str(&format!(
                                            "* {} SPI_SCK approx clock ({} Hz)\n",
                                            c.ref_des, mcu.spi_freq_hz
                                        ));
                                        out.push_str(&format!("V_mcu_sck_{}_{} {} {} PULSE(0 3.3 0 5n 5n {:e} {:e})\n",
                                            c.id, pin_id, p_net, gnd, pw, period));
                                    }
                                    McuPinRole::SpiMosi => {
                                        let freq = (mcu.spi_freq_hz as f64).max(100.0) / 4.0;
                                        let period = 1.0 / freq;
                                        let pw = period / 2.0;
                                        out.push_str(&format!(
                                            "* {} SPI_MOSI data stream\n",
                                            c.ref_des
                                        ));
                                        out.push_str(&format!("V_mcu_mosi_{}_{} {} {} PULSE(0 3.3 0 5n 5n {:e} {:e})\n",
                                            c.id, pin_id, p_net, gnd, pw, period));
                                    }
                                    McuPinRole::I2cScl => {
                                        let freq = (mcu.i2c_freq_hz as f64).max(100.0);
                                        let period = 1.0 / freq;
                                        let pw = period / 2.0;
                                        out.push_str(&format!(
                                            "* {} I2C_SCL clock ({} Hz)\n",
                                            c.ref_des, mcu.i2c_freq_hz
                                        ));
                                        out.push_str(&format!("V_mcu_scl_{}_{} {} {} PULSE(0 3.3 0 20n 20n {:e} {:e})\n",
                                            c.id, pin_id, p_net, gnd, pw, period));
                                    }
                                    McuPinRole::PwmOut => {
                                        let freq = (mcu.pwm_freq_hz as f64).max(1.0);
                                        let period = 1.0 / freq;
                                        let duty =
                                            (mcu.pwm_duty_pct as f64 / 100.0).clamp(0.01, 0.99);
                                        let pw = period * duty;
                                        out.push_str(&format!(
                                            "* {} PWM_Out ({} Hz, {:.1}%)\n",
                                            c.ref_des, mcu.pwm_freq_hz, mcu.pwm_duty_pct
                                        ));
                                        out.push_str(&format!("V_mcu_pwm_{}_{} {} {} PULSE(0 3.3 0 10n 10n {:e} {:e})\n",
                                            c.id, pin_id, p_net, gnd, pw, period));
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                ComponentKind::Ground => {}
                ComponentKind::Custom(ref plugin_id) => {
                    out.push_str(&format!(
                        "* Custom / Library Component {} ({})\n",
                        c.ref_des, plugin_id
                    ));
                    if let (Some(n0), Some(n1)) = (
                        nets.get(&PinAddress {
                            component_id: c.id,
                            pin_id: 0,
                        }),
                        nets.get(&PinAddress {
                            component_id: c.id,
                            pin_id: 1,
                        }),
                    ) {
                        out.push_str(&format!("R_lib_{} {} {} 1k\n", c.id, n0, n1));
                    }
                }
            }
        }

        // External Physics & Environmental Conditions
        out.push_str("\n* External Physics & Environmental Conditions\n");
        out.push_str(&format!(".temp {:.2}\n", self.ambient_temp_c));
        out.push_str(&format!(
            ".options temp={:.2} tnom=27\n",
            self.ambient_temp_c
        ));
        out.push_str(&format!(
            "* Ambient Light: {:.1} lux, Supply Ripple: {:.2} mV\n",
            self.external_light_lux, self.supply_ripple_mv
        ));

        // Analysis command and control block
        out.push_str("\n* Analysis Specifications\n");
        match &self.analysis {
            AnalysisCommand::OperatingPoint => {
                out.push_str(".op\n");
                out.push_str(".control\n");
                out.push_str("run\n");
                out.push_str("print all\n");
                out.push_str(".endc\n");
            }
            AnalysisCommand::Transient {
                step,
                stop,
                start,
                uic,
            } => {
                let uic_str = if *uic { " uic" } else { "" };
                if let Some(st) = start {
                    out.push_str(&format!(".tran {} {} {}{}\n", step, stop, st, uic_str));
                } else {
                    out.push_str(&format!(".tran {} {}{}\n", step, stop, uic_str));
                }
                out.push_str(".control\n");
                out.push_str("run\n");
                out.push_str("wrdata output_tran.dat all\n");
                out.push_str(".endc\n");
            }
            AnalysisCommand::AcSweep {
                variation,
                points,
                start_freq,
                stop_freq,
            } => {
                out.push_str(&format!(
                    ".ac {} {} {} {}\n",
                    variation, points, start_freq, stop_freq
                ));
                out.push_str(".control\n");
                out.push_str("run\n");
                out.push_str("wrdata output_ac.dat all\n");
                out.push_str(".endc\n");
            }
            AnalysisCommand::DcSweep {
                source,
                start,
                stop,
                step,
            } => {
                out.push_str(&format!(".dc {source} {start} {stop} {step}\n"));
            }
            AnalysisCommand::Noise {
                output_node,
                input_source,
                variation,
                points,
                start_freq,
                stop_freq,
            } => {
                out.push_str(&format!(
                    ".noise v({output_node}) {input_source} {variation} {points} {start_freq} {stop_freq}\n"
                ));
            }
            AnalysisCommand::TransferFunction {
                output_node,
                input_source,
            } => {
                out.push_str(&format!(".tf v({output_node}) {input_source}\n"));
            }
            AnalysisCommand::Fourier {
                fund_freq,
                output_node,
                tran_step,
                tran_stop,
            } => {
                out.push_str(&format!(".tran {tran_step} {tran_stop}\n"));
                out.push_str(&format!(".four {fund_freq} v({output_node})\n"));
            }
            AnalysisCommand::Measure {
                tran_step,
                tran_stop,
                expr,
            } => {
                out.push_str(&format!(".tran {tran_step} {tran_stop}\n"));
                out.push_str(&format!(".meas tran result {expr}\n"));
            }
            AnalysisCommand::TempSweep { temps_c } => {
                let list: Vec<String> = temps_c.iter().map(|t| format!("{t:.1}")).collect();
                out.push_str(&format!(".temp {}\n", list.join(" ")));
                out.push_str(".op\n");
            }
        }

        out.push_str(".end\n");
        out
    }
}

/// The ID assigned to the synthesized default (or first) schematic sheet.
pub const DEFAULT_SHEET_ID: &str = "sheet_1";

/// A single schematic sheet in a multi-sheet hierarchical project
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchematicSheet {
    pub sheet_id: String, // e.g. "1_reference", "2_mb_conn", "3_power", "4_cpu"
    pub title: String,
    pub doc: SchematicDocument,
}

/// A multi-sheet schematic project with cross-sheet hierarchical connectivity
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MultiSheetSchematic {
    pub sheets: Vec<SchematicSheet>,
}

impl MultiSheetSchematic {
    pub fn new() -> Self {
        Self { sheets: Vec::new() }
    }

    pub fn add_sheet(&mut self, sheet_id: &str, title: &str, doc: SchematicDocument) {
        self.sheets.push(SchematicSheet {
            sheet_id: sheet_id.to_string(),
            title: title.to_string(),
            doc,
        });
    }

    /// Return a collision-free `sheet_N` ID, including after sheet deletion.
    pub fn next_sheet_id(&self) -> String {
        let max_existing = self
            .sheets
            .iter()
            .filter_map(|sheet| {
                sheet
                    .sheet_id
                    .strip_prefix("sheet_")
                    .and_then(|suffix| suffix.parse::<usize>().ok())
            })
            .max()
            .unwrap_or(0);
        let mut next = max_existing.saturating_add(1).max(1);
        loop {
            let candidate = format!("sheet_{next}");
            if !self.sheets.iter().any(|sheet| sheet.sheet_id == candidate) {
                return candidate;
            }
            next += 1;
        }
    }

    /// Resolve global nets across all sheets using both sheet-local wires/labels and cross-sheet hierarchical ports.
    /// Returns a map from (sheet_id, PinAddress) to global net name.
    pub fn resolve_project_nets(&self) -> HashMap<(String, PinAddress), String> {
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        struct GlobalPin {
            sheet_id: String,
            addr: PinAddress,
        }

        let mut parent: HashMap<GlobalPin, GlobalPin> = HashMap::new();

        fn find(parent: &mut HashMap<GlobalPin, GlobalPin>, x: &GlobalPin) -> GlobalPin {
            if let Some(p) = parent.get(x).cloned() {
                if p != *x {
                    let root = find(parent, &p);
                    parent.insert(x.clone(), root.clone());
                    root
                } else {
                    p
                }
            } else {
                parent.insert(x.clone(), x.clone());
                x.clone()
            }
        }

        fn union(parent: &mut HashMap<GlobalPin, GlobalPin>, a: &GlobalPin, b: &GlobalPin) {
            let root_a = find(parent, a);
            let root_b = find(parent, b);
            if root_a != root_b {
                parent.insert(root_a, root_b);
            }
        }

        // Initialize all pins on all sheets
        for sheet in &self.sheets {
            for c in &sheet.doc.components {
                for p in c.pins() {
                    let gp = GlobalPin {
                        sheet_id: sheet.sheet_id.clone(),
                        addr: PinAddress {
                            component_id: c.id,
                            pin_id: p.pin_id,
                        },
                    };
                    parent.insert(gp.clone(), gp);
                }
            }
        }

        // Intra-sheet wires
        for sheet in &self.sheets {
            for w in &sheet.doc.wires {
                let gp_from = GlobalPin {
                    sheet_id: sheet.sheet_id.clone(),
                    addr: w.from.clone(),
                };
                let gp_to = GlobalPin {
                    sheet_id: sheet.sheet_id.clone(),
                    addr: w.to.clone(),
                };
                union(&mut parent, &gp_from, &gp_to);
            }
        }

        // Intra-sheet net labels + Cross-sheet Global net labels (KiCad global_label)
        let mut global_label_pins: HashMap<String, Vec<GlobalPin>> = HashMap::new();
        for sheet in &self.sheets {
            let find_closest_pin = |px: f32, py: f32| -> Option<PinAddress> {
                let mut closest = None;
                let mut min_d2 = 30.0 * 30.0;
                for c in &sheet.doc.components {
                    for p in c.pins() {
                        let rad = (c.rotation_deg as f32).to_radians();
                        let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                        let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                        let pin_x = c.pos_x + rx;
                        let pin_y = c.pos_y + ry;
                        let d2 = (pin_x - px) * (pin_x - px) + (pin_y - py) * (pin_y - py);
                        if d2 <= min_d2 {
                            min_d2 = d2;
                            closest = Some(PinAddress {
                                component_id: c.id,
                                pin_id: p.pin_id,
                            });
                        }
                    }
                }
                closest
            };

            let mut label_pins: HashMap<String, Vec<PinAddress>> = HashMap::new();
            for nl in &sheet.doc.net_labels {
                let pin = nl
                    .attached_pin
                    .clone()
                    .or_else(|| find_closest_pin(nl.pos_x, nl.pos_y));
                if let Some(p) = pin {
                    if nl.scope == NetLabelScope::Global {
                        global_label_pins
                            .entry(nl.text.clone())
                            .or_default()
                            .push(GlobalPin {
                                sheet_id: sheet.sheet_id.clone(),
                                addr: p.clone(),
                            });
                    }
                    label_pins.entry(nl.text.clone()).or_default().push(p);
                }
            }
            for pins in label_pins.values() {
                if pins.len() >= 2 {
                    for i in 1..pins.len() {
                        let gp0 = GlobalPin {
                            sheet_id: sheet.sheet_id.clone(),
                            addr: pins[0].clone(),
                        };
                        let gpi = GlobalPin {
                            sheet_id: sheet.sheet_id.clone(),
                            addr: pins[i].clone(),
                        };
                        union(&mut parent, &gp0, &gpi);
                    }
                }
            }
        }
        for pins in global_label_pins.values() {
            if pins.len() >= 2 {
                for i in 1..pins.len() {
                    union(&mut parent, &pins[0], &pins[i]);
                }
            }
        }

        // Cross-sheet Hierarchical Ports
        let mut port_name_to_global_pins: HashMap<String, Vec<GlobalPin>> = HashMap::new();
        for sheet in &self.sheets {
            let find_closest_pin = |px: f32, py: f32| -> Option<PinAddress> {
                let mut closest = None;
                let mut min_d2 = 30.0 * 30.0;
                for c in &sheet.doc.components {
                    for p in c.pins() {
                        let rad = (c.rotation_deg as f32).to_radians();
                        let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                        let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                        let pin_x = c.pos_x + rx;
                        let pin_y = c.pos_y + ry;
                        let d2 = (pin_x - px) * (pin_x - px) + (pin_y - py) * (pin_y - py);
                        if d2 <= min_d2 {
                            min_d2 = d2;
                            closest = Some(PinAddress {
                                component_id: c.id,
                                pin_id: p.pin_id,
                            });
                        }
                    }
                }
                closest
            };

            for port in &sheet.doc.ports {
                let pin = port
                    .attached_pin
                    .clone()
                    .or_else(|| find_closest_pin(port.pos_x, port.pos_y));
                if let Some(p) = pin {
                    let gp = GlobalPin {
                        sheet_id: sheet.sheet_id.clone(),
                        addr: p,
                    };
                    port_name_to_global_pins
                        .entry(port.name.clone())
                        .or_default()
                        .push(gp);
                }
            }
        }

        for pins in port_name_to_global_pins.values() {
            if pins.len() >= 2 {
                for i in 1..pins.len() {
                    union(&mut parent, &pins[0], &pins[i]);
                }
            }
        }

        // Ground detection
        let mut gnd_roots = HashSet::new();
        for sheet in &self.sheets {
            for c in &sheet.doc.components {
                if c.kind == ComponentKind::Ground {
                    let gp = GlobalPin {
                        sheet_id: sheet.sheet_id.clone(),
                        addr: PinAddress {
                            component_id: c.id,
                            pin_id: 0,
                        },
                    };
                    let root = find(&mut parent, &gp);
                    gnd_roots.insert(root);
                }
            }
        }

        // Custom name assignment (from ports or net labels)
        let mut root_to_name: HashMap<GlobalPin, String> = HashMap::new();
        for (port_name, pins) in &port_name_to_global_pins {
            if !port_name.eq_ignore_ascii_case("GND") && port_name != "0" {
                if let Some(gp) = pins.first() {
                    let root = find(&mut parent, gp);
                    root_to_name.insert(root, port_name.clone());
                }
            }
        }

        // Build result map
        let mut result = HashMap::new();
        let mut next_net_num = 1;
        let mut root_to_numeric = HashMap::new();

        for sheet in &self.sheets {
            for c in &sheet.doc.components {
                for p in c.pins() {
                    let gp = GlobalPin {
                        sheet_id: sheet.sheet_id.clone(),
                        addr: PinAddress {
                            component_id: c.id,
                            pin_id: p.pin_id,
                        },
                    };
                    let root = find(&mut parent, &gp);
                    let net_name = if gnd_roots.contains(&root) {
                        "0".to_string()
                    } else if let Some(named) = root_to_name.get(&root) {
                        named.clone()
                    } else {
                        root_to_numeric
                            .entry(root)
                            .or_insert_with(|| {
                                let num = format!("{next_net_num}");
                                next_net_num += 1;
                                num
                            })
                            .clone()
                    };
                    result.insert((sheet.sheet_id.clone(), gp.addr), net_name);
                }
            }
        }

        result
    }

    /// Create standard realistic 4-sheet Nucleo project:
    /// 1_reference, 2_mb_conn, 3_power, 4_cpu
    pub fn new_nucleo_demo() -> Self {
        let mut multi = Self::new();

        // Sheet 1: Reference Architecture
        let mut s1 = SchematicDocument::new("Reference Architecture");
        let v_in = s1.add_component(ComponentKind::VoltageSource, 80.0, 100.0);
        s1.components[0].ref_des = "V_USB".into();
        s1.components[0].props.value_str = "5.0".into();
        let gnd1 = s1.add_component(ComponentKind::Ground, 80.0, 170.0);
        s1.add_wire(
            PinAddress {
                component_id: v_in,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd1,
                pin_id: 0,
            },
        );
        s1.add_port(
            "VBUS_5V",
            PortDirection::Output,
            80.0,
            75.0,
            Some(PinAddress {
                component_id: v_in,
                pin_id: 0,
            }),
        );
        multi.add_sheet("1_reference", "Reference Design & Power Architecture", s1);

        // Sheet 2: Motherboard & Connectors
        let mut s2 = SchematicDocument::new("Motherboard Connectors");
        let r_pullup = s2.add_component(ComponentKind::Resistor, 100.0, 100.0);
        s2.components[0].ref_des = "R1".into();
        s2.components[0].props.value_str = "4.7k".into();
        let _u2 = s2.add_component(ComponentKind::Microcontroller, 220.0, 100.0);
        s2.components[1].ref_des = "U2".into();
        s2.components[1].props.value_str = "ESP32-D0WD-V3".into();
        s2.add_port(
            "VCC_3V3",
            PortDirection::Input,
            75.0,
            100.0,
            Some(PinAddress {
                component_id: r_pullup,
                pin_id: 0,
            }),
        );
        s2.add_port(
            "USART1_TX",
            PortDirection::Bidirectional,
            125.0,
            100.0,
            Some(PinAddress {
                component_id: r_pullup,
                pin_id: 1,
            }),
        );
        multi.add_sheet("2_mb_conn", "Motherboard & ST-LINK Connectors", s2);

        // Sheet 3: Power Regulation
        let mut s3 = SchematicDocument::new("Power Regulation");
        let reg = s3.add_component(ComponentKind::VoltageRegulator, 150.0, 100.0);
        s3.components[0].ref_des = "U3".into(); // LDO e.g. LD39050 / LM1117-3.3
        let c_in = s3.add_component(ComponentKind::Capacitor, 90.0, 120.0);
        s3.components[1].ref_des = "C1".into();
        s3.components[1].props.value_str = "100n".into();
        let c_out = s3.add_component(ComponentKind::Capacitor, 210.0, 120.0);
        s3.components[2].ref_des = "C2".into();
        s3.components[2].props.value_str = "100n".into();
        let gnd3 = s3.add_component(ComponentKind::Ground, 150.0, 180.0);
        s3.add_wire(
            PinAddress {
                component_id: reg,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd3,
                pin_id: 0,
            },
        );
        s3.add_wire(
            PinAddress {
                component_id: c_in,
                pin_id: 0,
            },
            PinAddress {
                component_id: reg,
                pin_id: 0,
            },
        );
        s3.add_wire(
            PinAddress {
                component_id: c_in,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd3,
                pin_id: 0,
            },
        );
        s3.add_wire(
            PinAddress {
                component_id: c_out,
                pin_id: 0,
            },
            PinAddress {
                component_id: reg,
                pin_id: 2,
            },
        );
        s3.add_wire(
            PinAddress {
                component_id: c_out,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd3,
                pin_id: 0,
            },
        );
        s3.add_port(
            "VBUS_5V",
            PortDirection::Input,
            120.0,
            100.0,
            Some(PinAddress {
                component_id: reg,
                pin_id: 0,
            }),
        );
        s3.add_port(
            "VCC_3V3",
            PortDirection::Output,
            180.0,
            100.0,
            Some(PinAddress {
                component_id: reg,
                pin_id: 2,
            }),
        );
        multi.add_sheet("3_power", "Power Regulation & Filtering", s3);

        // Sheet 4: CPU & Microcontroller Core
        let mut s4 = SchematicDocument::new("STM32 Core");
        let mcu = s4.add_component(ComponentKind::Microcontroller, 180.0, 150.0);
        s4.components[0].ref_des = "U1".into();
        s4.components[0].props.value_str = "STM32F401RET6".into();
        let led = s4.add_component(ComponentKind::Diode, 340.0, 150.0);
        s4.components[1].ref_des = "D1".into(); // Green user LED
        let r_led = s4.add_component(ComponentKind::Resistor, 400.0, 150.0);
        s4.components[2].ref_des = "R2".into();
        s4.components[2].props.value_str = "510".into();
        let gnd4 = s4.add_component(ComponentKind::Ground, 450.0, 150.0);
        s4.add_wire(
            PinAddress {
                component_id: mcu,
                pin_id: 5,
            },
            PinAddress {
                component_id: led,
                pin_id: 0,
            },
        ); // PA5 to LED
        s4.add_wire(
            PinAddress {
                component_id: led,
                pin_id: 1,
            },
            PinAddress {
                component_id: r_led,
                pin_id: 0,
            },
        );
        s4.add_wire(
            PinAddress {
                component_id: r_led,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd4,
                pin_id: 0,
            },
        );
        s4.add_port(
            "VCC_3V3",
            PortDirection::Input,
            70.0,
            110.0,
            Some(PinAddress {
                component_id: mcu,
                pin_id: 0,
            }),
        ); // VDD
        s4.add_port(
            "USART1_TX",
            PortDirection::Output,
            70.0,
            165.0,
            Some(PinAddress {
                component_id: mcu,
                pin_id: 2,
            }),
        ); // PA2/TX
        multi.add_sheet("4_cpu", "STM32 Core & Decoupling", s4);

        multi
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_schematic_netlist_generation() {
        let mut doc = SchematicDocument::new("Test Divider Schematic");
        let v1 = doc.add_component(ComponentKind::VoltageSource, 50.0, 100.0);
        let r1 = doc.add_component(ComponentKind::Resistor, 150.0, 100.0);
        let r2 = doc.add_component(ComponentKind::Resistor, 250.0, 100.0);
        let gnd = doc.add_component(ComponentKind::Ground, 50.0, 200.0);

        doc.components[0].props.value_str = "12V".into();
        doc.components[0].props.source_waveform = Some(VoltageSourceWaveform::Dc {
            voltage: "12.0".into(),
        });
        doc.components[1].props.value_str = "4.7k".into();
        doc.components[2].props.value_str = "10k".into();

        // Wire V1+ to R1 pin 1
        doc.add_wire(
            PinAddress {
                component_id: v1,
                pin_id: 0,
            },
            PinAddress {
                component_id: r1,
                pin_id: 0,
            },
        );
        // Wire R1 pin 2 to R2 pin 1
        doc.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: r2,
                pin_id: 0,
            },
        );
        // Wire R2 pin 2 to GND
        doc.add_wire(
            PinAddress {
                component_id: r2,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );
        // Wire V1- to GND
        doc.add_wire(
            PinAddress {
                component_id: v1,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );

        let netlist = doc.generate_netlist();
        assert!(netlist.contains("V1"));
        assert!(netlist.contains("R2"));
        assert!(netlist.contains("R3"));
        assert!(netlist.contains(".op"));
        assert!(netlist.contains(".end"));
    }

    #[test]
    fn test_marquee_selection_intersection() {
        let mut doc = SchematicDocument::new("Marquee Test");
        let c1 = doc.add_component(ComponentKind::Resistor, 100.0, 100.0);
        let c2 = doc.add_component(ComponentKind::Capacitor, 200.0, 100.0);
        let c3 = doc.add_component(ComponentKind::Inductor, 500.0, 500.0);

        let w1 = doc.add_wire(
            PinAddress {
                component_id: c1,
                pin_id: 1,
            },
            PinAddress {
                component_id: c2,
                pin_id: 0,
            },
        );

        // Marquee enclosing c1, c2, and w1 (100,100 to 220,120)
        let marquee = crate::layout::BoundingBox::new(70.0, 70.0, 240.0, 130.0);
        let (selected_comps, selected_wires) = doc.select_intersecting(&marquee);

        assert!(selected_comps.contains(&c1), "c1 should be selected");
        assert!(selected_comps.contains(&c2), "c2 should be selected");
        assert!(!selected_comps.contains(&c3), "c3 should NOT be selected");
        assert!(selected_wires.contains(&w1), "w1 should be selected");

        let no_wires = SelectionFilter {
            wires_traces: false,
            ..Default::default()
        };
        let (comps_nw, wires_nw) = doc.select_intersecting_filtered(&marquee, &no_wires);
        assert!(comps_nw.contains(&c1));
        assert!(
            wires_nw.is_empty(),
            "wires must be skipped when wires_traces is unchecked"
        );

        let no_syms = SelectionFilter {
            symbols_footprints: false,
            ..Default::default()
        };
        let (comps_ns, wires_ns) = doc.select_intersecting_filtered(&marquee, &no_syms);
        assert!(
            comps_ns.is_empty(),
            "components must be skipped when symbols_footprints is unchecked"
        );
        assert!(wires_ns.contains(&w1));
    }

    #[test]
    fn test_bulk_delete_multi_selection() {
        let mut doc = SchematicDocument::new("Bulk Delete Test");
        let c1 = doc.add_component(ComponentKind::Resistor, 100.0, 100.0);
        let c2 = doc.add_component(ComponentKind::Capacitor, 200.0, 100.0);
        let c3 = doc.add_component(ComponentKind::Inductor, 300.0, 100.0);

        let _w1 = doc.add_wire(
            PinAddress {
                component_id: c1,
                pin_id: 1,
            },
            PinAddress {
                component_id: c2,
                pin_id: 0,
            },
        );
        let _w2 = doc.add_wire(
            PinAddress {
                component_id: c2,
                pin_id: 1,
            },
            PinAddress {
                component_id: c3,
                pin_id: 0,
            },
        );

        assert_eq!(doc.components.len(), 3);
        assert_eq!(doc.wires.len(), 2);

        // Delete c2 in bulk
        doc.remove_selection(&[c2], &[]);

        // c2 is removed, and w1 & w2 are removed because they connected to c2
        assert_eq!(doc.components.len(), 2);
        assert_eq!(doc.wires.len(), 0);
        assert!(doc.components.iter().any(|c| c.id == c1));
        assert!(doc.components.iter().any(|c| c.id == c3));
        assert!(!doc.components.iter().any(|c| c.id == c2));
    }

    #[test]
    fn test_net_label_merges_unconnected_wires_into_single_spice_net() {
        let mut doc = SchematicDocument::new("Net Label Merge Test");
        // R1: Pin 0 and Pin 1
        let r1 = doc.add_component(ComponentKind::Resistor, 100.0, 100.0);
        // R2: Pin 0 and Pin 1 (physically disconnected from R1, no wire added!)
        let r2 = doc.add_component(ComponentKind::Resistor, 300.0, 100.0);

        // Ground R1 pin 0
        let gnd = doc.add_component(ComponentKind::Ground, 100.0, 150.0);
        doc.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 0,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );

        // Add net label "NET_SENSE" to R1 pin 1
        doc.add_net_label(
            "NET_SENSE",
            125.0,
            100.0,
            Some(PinAddress {
                component_id: r1,
                pin_id: 1,
            }),
        );
        // Add net label "NET_SENSE" to R2 pin 0
        doc.add_net_label(
            "NET_SENSE",
            275.0,
            100.0,
            Some(PinAddress {
                component_id: r2,
                pin_id: 0,
            }),
        );

        let nets = doc.resolve_nets();
        let net_r1_p1 = nets
            .get(&PinAddress {
                component_id: r1,
                pin_id: 1,
            })
            .expect("R1 pin 1 net");
        let net_r2_p0 = nets
            .get(&PinAddress {
                component_id: r2,
                pin_id: 0,
            })
            .expect("R2 pin 0 net");

        // Both physically disconnected pins MUST resolve to the exact same net "NET_SENSE"
        assert_eq!(net_r1_p1, "NET_SENSE");
        assert_eq!(net_r2_p0, "NET_SENSE");
        assert_eq!(net_r1_p1, net_r2_p0);

        // Also verify the generated SPICE netlist reflects the named net "NET_SENSE"
        let netlist = doc.generate_netlist();
        assert!(
            netlist.contains("NET_SENSE"),
            "SPICE netlist must contain named net NET_SENSE"
        );
        assert!(
            netlist.contains("R1 0 NET_SENSE"),
            "R1 must connect to 0 and NET_SENSE"
        );
    }

    #[test]
    fn test_cross_sheet_hierarchical_port_net_merging() {
        let multi = MultiSheetSchematic::new_nucleo_demo();
        let global_nets = multi.resolve_project_nets();

        // On Sheet 3 (power), LDO regulator U3 pin 2 (OUT) has port "VCC_3V3"
        // On Sheet 4 (cpu), MCU U1 pin 0 (VDD) has port "VCC_3V3"
        // On Sheet 2 (mb_conn), R1 pin 0 has port "VCC_3V3"
        let s3_reg_out = (
            "3_power".to_string(),
            PinAddress {
                component_id: 1,
                pin_id: 2,
            }, // U3 OUT
        );
        let s4_mcu_vdd = (
            "4_cpu".to_string(),
            PinAddress {
                component_id: 1,
                pin_id: 0,
            }, // U1 VDD
        );
        let s2_r1_pullup = (
            "2_mb_conn".to_string(),
            PinAddress {
                component_id: 1,
                pin_id: 0,
            }, // R1 pull-up
        );

        let net_s3 = global_nets.get(&s3_reg_out).expect("S3 reg out net");
        let net_s4 = global_nets.get(&s4_mcu_vdd).expect("S4 MCU VDD net");
        let net_s2 = global_nets.get(&s2_r1_pullup).expect("S2 R1 pin net");

        // All 3 sheets must connect to "VCC_3V3"
        assert_eq!(net_s3, "VCC_3V3");
        assert_eq!(net_s4, "VCC_3V3");
        assert_eq!(net_s2, "VCC_3V3");

        // Test USART1_TX cross-sheet net merging between Sheet 2 and Sheet 4
        let s4_mcu_tx = (
            "4_cpu".to_string(),
            PinAddress {
                component_id: 1,
                pin_id: 2,
            }, // PA2/TX
        );
        let s2_tx_conn = (
            "2_mb_conn".to_string(),
            PinAddress {
                component_id: 1,
                pin_id: 1,
            }, // R1/TX
        );

        let net_tx_s4 = global_nets.get(&s4_mcu_tx).expect("S4 TX net");
        let net_tx_s2 = global_nets.get(&s2_tx_conn).expect("S2 TX net");
        assert_eq!(net_tx_s4, "USART1_TX");
        assert_eq!(net_tx_s2, "USART1_TX");
    }
}

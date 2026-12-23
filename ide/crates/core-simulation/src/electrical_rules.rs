//! Deterministic Electrical Rules Check (ERC) engine.
//!
//! This module adds a real, serializable rule set on top of the schematic
//! connectivity model. `ERC-001` (output conflict) and `ERC-004` (wired
//! NoConnect pin) reuse the existing `erc::run_erc` engine; the remaining rules
//! (unpowered IC, unconnected required pin, unused MCU I/O, missing ground,
//! duplicate reference designator, missing footprint, missing decoupling, and
//! missing pull-up) are evaluated here from the schematic graph and the MCU
//! configuration.
//!
//! Every finding carries a clickable target: a component (`SchematicComponent::id`)
//! or a net (with an owning component when available).

use crate::components::{ComponentKind, McuConfig, McuPinRole};
use crate::erc::{run_erc, ErcSeverity, PinElectricalType};
use crate::schematic::{PinAddress, SchematicComponent, SchematicDocument, SchematicPin};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

pub const ERC_RULE_IDS: [&str; 10] = [
    "ERC-001", "ERC-002", "ERC-003", "ERC-004", "ERC-005", "ERC-006", "ERC-007", "ERC-008",
    "ERC-009", "ERC-010",
];

pub fn rule_title(rule_id: &str) -> &'static str {
    match rule_id {
        "ERC-001" => "Output Conflict",
        "ERC-002" => "Unpowered IC",
        "ERC-003" => "Unconnected Required Pin",
        "ERC-004" => "NoConnect Pin Wired",
        "ERC-005" => "Unused MCU I/O",
        "ERC-006" => "Missing Ground Reference",
        "ERC-007" => "Duplicate Reference Designator",
        "ERC-008" => "Missing Footprint",
        "ERC-009" => "Missing Decoupling",
        "ERC-010" => "Missing Pull-Up",
        _ => "Unknown ERC Rule",
    }
}

/// Clickable location for a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingTarget {
    Component {
        component_id: usize,
        ref_des: String,
    },
    Net {
        net_name: String,
        component_id: Option<usize>,
    },
    None,
}

impl FindingTarget {
    pub fn component_id(&self) -> Option<usize> {
        match self {
            Self::Component { component_id, .. } => Some(*component_id),
            Self::Net { component_id, .. } => *component_id,
            Self::None => None,
        }
    }

    pub fn net_name(&self) -> Option<&str> {
        match self {
            Self::Net { net_name, .. } => Some(net_name),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElectricalFinding {
    pub rule_id: String,
    pub severity: ErcSeverity,
    pub message: String,
    pub fix_hint: String,
    pub target: FindingTarget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ElectricalRulesReport {
    pub findings: Vec<ElectricalFinding>,
    /// Every rule that was evaluated in this run, in id order.
    pub rules_evaluated: Vec<String>,
}

impl ElectricalRulesReport {
    pub fn errors(&self) -> impl Iterator<Item = &ElectricalFinding> {
        self.findings
            .iter()
            .filter(|f| f.severity == ErcSeverity::Error)
    }

    pub fn warnings(&self) -> impl Iterator<Item = &ElectricalFinding> {
        self.findings
            .iter()
            .filter(|f| f.severity == ErcSeverity::Warning)
    }

    pub fn error_count(&self) -> usize {
        self.errors().count()
    }

    pub fn warning_count(&self) -> usize {
        self.warnings().count()
    }

    pub fn findings_for_rule(&self, rule_id: &str) -> Vec<&ElectricalFinding> {
        self.findings
            .iter()
            .filter(|f| f.rule_id == rule_id)
            .collect()
    }

    pub fn failed_rule_ids(&self) -> Vec<&str> {
        let failed: BTreeSet<&str> = self.findings.iter().map(|f| f.rule_id.as_str()).collect();
        failed.into_iter().collect()
    }

    /// True when no finding was recorded for every evaluated rule. Used by
    /// traceability recording.
    pub fn rule_outcomes(&self) -> Vec<(String, bool)> {
        ERC_RULE_IDS
            .iter()
            .map(|rule| {
                (
                    (*rule).to_string(),
                    !self.findings.iter().any(|f| f.rule_id == *rule),
                )
            })
            .collect()
    }

    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        self.error_count() > 0
    }
}

/// Run all electrical rules using inferred pin electrical types plus optional
/// explicit pin type overrides.
pub fn run_electrical_rules(
    doc: &SchematicDocument,
    mcu_config: Option<&McuConfig>,
    pin_type_overrides: &HashMap<PinAddress, PinElectricalType>,
) -> ElectricalRulesReport {
    analyze(doc, mcu_config, pin_type_overrides)
}

/// Convenience wrapper with no explicit pin type overrides.
pub fn run_electrical_rules_default(
    doc: &SchematicDocument,
    mcu_config: Option<&McuConfig>,
) -> ElectricalRulesReport {
    analyze(doc, mcu_config, &HashMap::new())
}

// ---------------------------------------------------------------------------
// Connectivity
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct NetGroup {
    pins: Vec<PinAddress>,
    net_name: String,
    has_port: bool,
    is_ground: bool,
    power_rail_names: Vec<String>,
    labels: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct Connectivity {
    groups: Vec<NetGroup>,
    pin_group: HashMap<PinAddress, usize>,
    pin_net: HashMap<PinAddress, String>,
    pin_labels: HashMap<PinAddress, Vec<String>>,
}

fn find_root(parent: &mut HashMap<PinAddress, PinAddress>, x: &PinAddress) -> PinAddress {
    if let Some(p) = parent.get(x).cloned() {
        if p != *x {
            let root = find_root(parent, &p);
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
    let ra = find_root(parent, a);
    let rb = find_root(parent, b);
    if ra != rb {
        parent.insert(ra, rb);
    }
}

fn pin_position(comp: &SchematicComponent, pin: &SchematicPin) -> (f32, f32) {
    let rad = (comp.rotation_deg as f32).to_radians();
    let rx = pin.offset_x * rad.cos() - pin.offset_y * rad.sin();
    let ry = pin.offset_x * rad.sin() + pin.offset_y * rad.cos();
    (comp.pos_x + rx, comp.pos_y + ry)
}

fn find_closest_pin(doc: &SchematicDocument, px: f32, py: f32) -> Option<PinAddress> {
    let mut closest = None;
    let mut min_d2 = 30.0_f32 * 30.0;
    for comp in &doc.components {
        for pin in comp.pins() {
            let (pin_x, pin_y) = pin_position(comp, &pin);
            let d2 = (pin_x - px) * (pin_x - px) + (pin_y - py) * (pin_y - py);
            if d2 <= min_d2 {
                min_d2 = d2;
                closest = Some(PinAddress {
                    component_id: comp.id,
                    pin_id: pin.pin_id,
                });
            }
        }
    }
    closest
}

fn is_ground_net_text(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    upper == "0" || upper.contains("GND") || upper.contains("EARTH")
}

fn is_nc_net_text(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    upper == "NC" || upper.starts_with("NC_")
}

fn analyze_connectivity(doc: &SchematicDocument) -> Connectivity {
    let mut parent: HashMap<PinAddress, PinAddress> = HashMap::new();
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            parent.insert(addr.clone(), addr);
        }
    }

    for wire in &doc.wires {
        union(&mut parent, &wire.from, &wire.to);
    }

    // Labels (explicitly attached or snapped to the nearest pin).
    let mut label_pins_by_text: HashMap<String, Vec<PinAddress>> = HashMap::new();
    let mut resolved_labels: Vec<(String, PinAddress)> = Vec::new();
    for label in &doc.net_labels {
        let pin = label
            .attached_pin
            .clone()
            .or_else(|| find_closest_pin(doc, label.pos_x, label.pos_y));
        if let Some(pin) = pin {
            label_pins_by_text
                .entry(label.text.clone())
                .or_default()
                .push(pin.clone());
            resolved_labels.push((label.text.clone(), pin));
        }
    }
    for pins in label_pins_by_text.values() {
        for i in 1..pins.len() {
            union(&mut parent, &pins[0], &pins[i]);
        }
    }

    // Hierarchical ports (explicitly attached or snapped to the nearest pin).
    let mut port_pins_by_name: HashMap<String, Vec<PinAddress>> = HashMap::new();
    let mut resolved_ports: Vec<(String, PinAddress)> = Vec::new();
    for port in &doc.ports {
        let pin = port
            .attached_pin
            .clone()
            .or_else(|| find_closest_pin(doc, port.pos_x, port.pos_y));
        if let Some(pin) = pin {
            port_pins_by_name
                .entry(port.name.clone())
                .or_default()
                .push(pin.clone());
            resolved_ports.push((port.name.clone(), pin));
        }
    }
    for pins in port_pins_by_name.values() {
        for i in 1..pins.len() {
            union(&mut parent, &pins[0], &pins[i]);
        }
    }

    // Ground roots follow the same rules as `SchematicDocument::resolve_nets`:
    // every Ground-kind component, plus GND/0 labels and ports.
    let mut gnd_roots: HashSet<PinAddress> = HashSet::new();
    for comp in &doc.components {
        if comp.kind == ComponentKind::Ground {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: 0,
            };
            gnd_roots.insert(find_root(&mut parent, &addr));
        }
    }
    for (text, pin) in &resolved_labels {
        if text.eq_ignore_ascii_case("GND") || text == "0" {
            gnd_roots.insert(find_root(&mut parent, pin));
        }
    }
    for (name, pin) in &resolved_ports {
        if name.eq_ignore_ascii_case("GND") || name == "0" {
            gnd_roots.insert(find_root(&mut parent, pin));
        }
    }

    // Custom net names, deterministic in document order.
    let mut root_to_custom_name: HashMap<PinAddress, String> = HashMap::new();
    for (text, pin) in &resolved_labels {
        if !text.eq_ignore_ascii_case("GND") && text != "0" {
            let root = find_root(&mut parent, pin);
            root_to_custom_name
                .entry(root)
                .or_insert_with(|| text.clone());
        }
    }
    for (name, pin) in &resolved_ports {
        if !name.eq_ignore_ascii_case("GND") && name != "0" {
            let root = find_root(&mut parent, pin);
            root_to_custom_name
                .entry(root)
                .or_insert_with(|| name.clone());
        }
    }

    // Assign net names exactly like `resolve_nets` does.
    let mut pin_net: HashMap<PinAddress, String> = HashMap::new();
    let mut root_to_net_name: HashMap<PinAddress, String> = HashMap::new();
    let mut next_net_num = 1usize;
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let root = find_root(&mut parent, &addr);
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
            pin_net.insert(addr, net_name);
        }
    }

    // Group pins by canonical connectivity root.
    let mut root_to_gid: HashMap<PinAddress, usize> = HashMap::new();
    let mut groups: Vec<NetGroup> = Vec::new();
    let mut pin_group: HashMap<PinAddress, usize> = HashMap::new();
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let root = find_root(&mut parent, &addr);
            let gid = *root_to_gid.entry(root).or_insert_with(|| {
                let idx = groups.len();
                groups.push(NetGroup::default());
                idx
            });
            let group = &mut groups[gid];
            group.pins.push(addr.clone());
            if group.net_name.is_empty() {
                group.net_name = pin_net.get(&addr).cloned().unwrap_or_default();
            }
            pin_group.insert(addr, gid);
        }
    }

    // Attach label metadata to groups and remember pin labels for NC detection.
    let mut pin_labels: HashMap<PinAddress, Vec<String>> = HashMap::new();
    for (text, pin) in &resolved_labels {
        pin_labels
            .entry(pin.clone())
            .or_default()
            .push(text.clone());
        if let Some(&gid) = pin_group.get(pin) {
            let group = &mut groups[gid];
            group.labels.push(text.clone());
            if is_ground_net_text(text) {
                group.is_ground = true;
            }
        }
    }
    for (name, pin) in &resolved_ports {
        if let Some(&gid) = pin_group.get(pin) {
            let group = &mut groups[gid];
            group.has_port = true;
            if is_ground_net_text(name) {
                group.is_ground = true;
            }
        }
    }

    // Ground symbols vs power-rail symbols (both are `ComponentKind::Ground`).
    for comp in &doc.components {
        if comp.kind != ComponentKind::Ground {
            continue;
        }
        let addr = PinAddress {
            component_id: comp.id,
            pin_id: 0,
        };
        let Some(&gid) = pin_group.get(&addr) else {
            continue;
        };
        let value = comp.props.value_str.trim();
        if value.is_empty() || is_ground_net_text(value) {
            groups[gid].is_ground = true;
        } else if let Some(group) = groups.get_mut(gid) {
            if !group
                .power_rail_names
                .iter()
                .any(|r| r.eq_ignore_ascii_case(value))
            {
                group.power_rail_names.push(value.to_string());
            }
        }
    }

    for group in &mut groups {
        group.power_rail_names.sort();
        group.labels.sort();
    }

    Connectivity {
        groups,
        pin_group,
        pin_net,
        pin_labels,
    }
}

#[derive(Debug, Clone)]
struct PinFacts {
    ptype: PinElectricalType,
    required: bool,
    mcu_io: bool,
    supply: bool,
    i2c_signal: bool,
    is_no_connect: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum McuPinCategory {
    Supply,
    Ground,
    Control,
    Io,
}

fn base_pin_name(name: &str) -> &str {
    name.split('/').next().unwrap_or(name)
}

fn mcu_pin_category(name: &str) -> McuPinCategory {
    let upper = name.trim().to_ascii_uppercase();
    if upper.starts_with("VDD")
        || upper.starts_with("VDDA")
        || upper.starts_with("VREF")
        || upper == "VBAT"
    {
        McuPinCategory::Supply
    } else if upper.starts_with("VSS") || upper.contains("GND") || upper.starts_with("VEE") {
        McuPinCategory::Ground
    } else if upper == "NRST" || upper == "RESET" || upper == "RST" || upper.starts_with("BOOT") {
        McuPinCategory::Control
    } else {
        McuPinCategory::Io
    }
}

fn has_scl_sda_token(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric()).any(|tok| {
        let upper = tok.to_ascii_uppercase();
        upper == "SCL" || upper == "SDA"
    })
}

fn is_nc_pin_name(name: &str) -> bool {
    let upper = base_pin_name(name).trim().to_ascii_uppercase();
    upper == "NC" || upper.starts_with("NC_")
}

fn is_custom_ground_pin(base_upper: &str) -> bool {
    base_upper.starts_with("VSS")
        || base_upper.contains("GND")
        || base_upper.contains("EARTH")
        || base_upper == "0"
        || base_upper == "-"
}

fn is_custom_supply_pin(base_upper: &str) -> bool {
    base_upper.starts_with("VDD")
        || base_upper.starts_with("VCC")
        || base_upper.starts_with("VREF")
        || base_upper.starts_with('+')
        || matches!(
            base_upper,
            "VBAT" | "VIN" | "VBUS" | "VEE" | "V+" | "V-" | "3V3" | "5V" | "12V"
        )
}

fn infer_pin_type(
    comp: &SchematicComponent,
    pin: &SchematicPin,
    mcu_cfg: Option<&McuConfig>,
) -> PinElectricalType {
    let base = base_pin_name(&pin.name);
    let upper = base.trim().to_ascii_uppercase();
    match &comp.kind {
        ComponentKind::Microcontroller => match mcu_pin_category(&upper) {
            McuPinCategory::Supply => PinElectricalType::PowerIn,
            McuPinCategory::Ground | McuPinCategory::Control => PinElectricalType::Passive,
            McuPinCategory::Io => {
                let role = mcu_cfg.and_then(|cfg| cfg.pin_roles.get(&pin.pin_id).copied());
                match role {
                    Some(McuPinRole::I2cScl | McuPinRole::I2cSda) => {
                        PinElectricalType::OpenCollector
                    }
                    Some(
                        McuPinRole::UsartTx
                        | McuPinRole::SpiSck
                        | McuPinRole::SpiMosi
                        | McuPinRole::PwmOut,
                    ) => PinElectricalType::Output,
                    Some(McuPinRole::UsartRx | McuPinRole::SpiMiso | McuPinRole::AdcIn) => {
                        PinElectricalType::Input
                    }
                    Some(McuPinRole::Gpio) => PinElectricalType::Bidirectional,
                    None => {
                        let tokens: Vec<String> = pin
                            .name
                            .split(|c: char| !c.is_ascii_alphanumeric())
                            .map(|t| t.to_ascii_uppercase())
                            .collect();
                        let has = |needle: &str| tokens.iter().any(|t| t == needle);
                        let starts = |prefix: &str| tokens.iter().any(|t| t.starts_with(prefix));
                        if has("SCL")
                            || has("SDA")
                            || (pin.name.to_ascii_uppercase().contains("I2C")
                                && (starts("SCL") || starts("SDA")))
                        {
                            PinElectricalType::OpenCollector
                        } else if has("TX")
                            || has("MOSI")
                            || has("SCK")
                            || has("PWM")
                            || starts("USART_TX")
                            || starts("SPI")
                        {
                            PinElectricalType::Output
                        } else if has("RX")
                            || has("MISO")
                            || has("ADC")
                            || starts("USART_RX")
                            || starts("ADC")
                        {
                            PinElectricalType::Input
                        } else {
                            PinElectricalType::Bidirectional
                        }
                    }
                }
            }
        },
        ComponentKind::OpAmp => match upper.as_str() {
            "IN+" | "IN-" => PinElectricalType::Input,
            "OUT" => PinElectricalType::Output,
            "VCC" | "VEE" => PinElectricalType::PowerIn,
            _ => PinElectricalType::Passive,
        },
        ComponentKind::VoltageRegulator => match upper.as_str() {
            "IN" => PinElectricalType::PowerIn,
            "OUT" => PinElectricalType::PowerOut,
            _ => PinElectricalType::Passive,
        },
        ComponentKind::VoltageSource => {
            if pin.pin_id == 0 || upper == "+" {
                PinElectricalType::PowerOut
            } else {
                PinElectricalType::Passive
            }
        }
        ComponentKind::Custom(_) => {
            if is_custom_ground_pin(&upper) {
                PinElectricalType::Passive
            } else if is_custom_supply_pin(&upper) {
                PinElectricalType::PowerIn
            } else if upper.starts_with("OUT") || upper.starts_with("VOUT") || upper == "SW" {
                PinElectricalType::Output
            } else {
                PinElectricalType::Passive
            }
        }
        _ => PinElectricalType::Passive,
    }
}

fn is_power_connector(comp: &SchematicComponent) -> bool {
    let ComponentKind::Custom(ref id) = comp.kind else {
        return false;
    };
    let id_lower = id.to_ascii_lowercase();
    let keywords = [
        "power",
        "connector",
        "header",
        "usb",
        "vbus",
        "battery",
        "pwr",
        "jack",
        "terminal",
        "barrel",
        "supply",
    ];
    if keywords.iter().any(|k| id_lower.contains(k)) {
        return true;
    }
    comp.pins().iter().any(|pin| {
        matches!(
            base_pin_name(&pin.name)
                .trim()
                .to_ascii_uppercase()
                .as_str(),
            "VBUS" | "VIN"
        )
    })
}

fn erc_finding_target(
    doc: &SchematicDocument,
    conn: &Connectivity,
    facts: &HashMap<PinAddress, PinFacts>,
    violation: &crate::erc::ErcViolation,
) -> FindingTarget {
    let mut candidate: Option<usize> = None;
    let is_nc_rule = violation.rule_id == "ERC-004";
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            if conn.pin_net.get(&addr).map(String::as_str) != Some(violation.net_name.as_str()) {
                continue;
            }
            if is_nc_rule && !facts.get(&addr).map(|f| f.is_no_connect).unwrap_or(false) {
                continue;
            }
            candidate = Some(comp.id);
            break;
        }
        if candidate.is_some() {
            break;
        }
    }
    FindingTarget::Net {
        net_name: violation.net_name.clone(),
        component_id: candidate,
    }
}

fn display_net_name(group: &NetGroup) -> String {
    if group.net_name.is_empty() || (group.net_name == "0" && !group.power_rail_names.is_empty()) {
        if group.power_rail_names.is_empty() {
            "0".to_string()
        } else {
            group.power_rail_names.join("/")
        }
    } else {
        group.net_name.clone()
    }
}

fn target_sort_key(target: &FindingTarget) -> (u8, usize, String) {
    match target {
        FindingTarget::Component {
            component_id,
            ref_des,
        } => (0, *component_id, ref_des.clone()),
        FindingTarget::Net {
            net_name,
            component_id,
        } => (1, component_id.unwrap_or(usize::MAX), net_name.clone()),
        FindingTarget::None => (2, usize::MAX, String::new()),
    }
}

fn analyze(
    doc: &SchematicDocument,
    mcu_config: Option<&McuConfig>,
    pin_type_overrides: &HashMap<PinAddress, PinElectricalType>,
) -> ElectricalRulesReport {
    let conn = analyze_connectivity(doc);
    let mut findings: Vec<ElectricalFinding> = Vec::new();

    let connectors: HashSet<usize> = doc
        .components
        .iter()
        .filter(|c| is_power_connector(c))
        .map(|c| c.id)
        .collect();

    let mut final_types: HashMap<PinAddress, PinElectricalType> = HashMap::new();
    let mut facts: HashMap<PinAddress, PinFacts> = HashMap::new();

    for comp in &doc.components {
        let cfg = comp.props.mcu_config.as_ref().or(mcu_config);
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let base_type = infer_pin_type(comp, &pin, cfg);
            let override_type = pin_type_overrides.get(&addr).copied();
            let label_nc = conn
                .pin_labels
                .get(&addr)
                .map(|labels| labels.iter().any(|l| is_nc_net_text(l)))
                .unwrap_or(false);
            let no_connect = override_type == Some(PinElectricalType::NoConnect)
                || label_nc
                || is_nc_pin_name(&pin.name);
            let ptype = if no_connect {
                PinElectricalType::NoConnect
            } else {
                override_type.unwrap_or(base_type)
            };
            final_types.insert(addr.clone(), ptype);

            let base_upper = base_pin_name(&pin.name).trim().to_ascii_uppercase();
            let mcu_category = if comp.kind == ComponentKind::Microcontroller {
                Some(mcu_pin_category(&base_upper))
            } else {
                None
            };
            let required_model = match &comp.kind {
                ComponentKind::Microcontroller => matches!(
                    mcu_category,
                    Some(McuPinCategory::Supply | McuPinCategory::Ground)
                ),
                ComponentKind::VoltageRegulator => true,
                ComponentKind::OpAmp => {
                    matches!(base_upper.as_str(), "VCC" | "VEE" | "VDD" | "VSS")
                }
                _ => false,
            };
            let mcu_io = mcu_category == Some(McuPinCategory::Io);
            let i2c_role = cfg
                .and_then(|c| c.pin_roles.get(&pin.pin_id).copied())
                .map(|r| matches!(r, McuPinRole::I2cScl | McuPinRole::I2cSda))
                .unwrap_or(false);
            facts.insert(
                addr,
                PinFacts {
                    ptype,
                    required: required_model && !no_connect,
                    mcu_io,
                    supply: ptype == PinElectricalType::PowerIn && !no_connect,
                    i2c_signal: i2c_role || has_scl_sda_token(&pin.name),
                    is_no_connect: no_connect,
                },
            );
        }
    }

    // ERC-001 (output conflict) and ERC-004 (wired NoConnect pin) reuse the
    // existing `run_erc` engine. Its ERC-002/ERC-003 variants are not used.
    for violation in run_erc(doc, &final_types) {
        if violation.rule_id != "ERC-001" && violation.rule_id != "ERC-004" {
            continue;
        }
        let target = erc_finding_target(doc, &conn, &facts, &violation);
        findings.push(ElectricalFinding {
            rule_id: violation.rule_id,
            severity: violation.severity,
            message: violation.message,
            fix_hint: violation.fix_hint,
            target,
        });
    }

    // Supply pins per group, excluding power connectors (they supply rather
    // than consume) and ground groups.
    let mut supply_groups: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for comp in &doc.components {
        if connectors.contains(&comp.id) {
            continue;
        }
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            if let Some(fact) = facts.get(&addr) {
                if fact.supply && !fact.is_no_connect {
                    if let Some(&gid) = conn.pin_group.get(&addr) {
                        let group = &conn.groups[gid];
                        if !group.is_ground && (group.pins.len() > 1 || group.has_port) {
                            supply_groups.entry(gid).or_default().push(comp.id);
                        }
                    }
                }
            }
        }
    }

    // Power sources: explicit/inferred PowerOut pins (regulator OUT, voltage
    // source +, overrides), power-connector-like Custom components, power
    // symbols (Ground kind with a rail value), and rail values matching a net
    // name.
    let rail_names: Vec<String> = conn
        .groups
        .iter()
        .flat_map(|g| g.power_rail_names.iter())
        .map(|r| r.trim().to_ascii_uppercase())
        .filter(|r| !r.is_empty())
        .collect();
    let mut sources: HashMap<usize, HashSet<Option<usize>>> = HashMap::new();
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let Some(fact) = facts.get(&addr) else {
                continue;
            };
            if fact.ptype == PinElectricalType::PowerOut && !fact.is_no_connect {
                if let Some(&gid) = conn.pin_group.get(&addr) {
                    if !conn.groups[gid].is_ground {
                        sources.entry(gid).or_default().insert(Some(comp.id));
                    }
                }
            }
        }
        if connectors.contains(&comp.id) {
            for pin in comp.pins() {
                let addr = PinAddress {
                    component_id: comp.id,
                    pin_id: pin.pin_id,
                };
                let Some(fact) = facts.get(&addr) else {
                    continue;
                };
                let upper = base_pin_name(&pin.name).trim().to_ascii_uppercase();
                if fact.is_no_connect || is_custom_ground_pin(&upper) {
                    continue;
                }
                if let Some(&gid) = conn.pin_group.get(&addr) {
                    if !conn.groups[gid].is_ground {
                        sources.entry(gid).or_default().insert(None);
                    }
                }
            }
        }
    }
    for (gid, group) in conn.groups.iter().enumerate() {
        if group.is_ground {
            continue;
        }
        if !group.power_rail_names.is_empty() {
            sources.entry(gid).or_default().insert(None);
        }
        let net_upper = group.net_name.trim().to_ascii_uppercase();
        if rail_names.contains(&net_upper) {
            sources.entry(gid).or_default().insert(None);
        }
    }

    let powered_by_other = |gid: usize, comp_id: usize| -> bool {
        sources
            .get(&gid)
            .map(|owners| {
                owners
                    .iter()
                    .any(|owner| owner.is_none_or(|owner_id| owner_id != comp_id))
            })
            .unwrap_or(false)
    };
    let is_rail_group = |gid: usize| -> bool {
        !conn.groups[gid].is_ground
            && (sources.get(&gid).map(|s| !s.is_empty()).unwrap_or(false)
                || supply_groups.contains_key(&gid)
                || !conn.groups[gid].power_rail_names.is_empty())
    };

    // ERC-002: Unpowered IC.
    for comp in &doc.components {
        if connectors.contains(&comp.id) {
            continue;
        }
        let mut supply_pin_names = Vec::new();
        let mut powered = false;
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let Some(fact) = facts.get(&addr) else {
                continue;
            };
            if !fact.supply || fact.is_no_connect {
                continue;
            }
            supply_pin_names.push(base_pin_name(&pin.name).to_string());
            if let Some(&gid) = conn.pin_group.get(&addr) {
                if powered_by_other(gid, comp.id) {
                    powered = true;
                }
            }
        }
        if !supply_pin_names.is_empty() && !powered {
            supply_pin_names.sort();
            findings.push(ElectricalFinding {
                rule_id: "ERC-002".into(),
                severity: ErcSeverity::Error,
                message: format!(
                    "IC {} is unpowered; supply pin(s) {} are not connected to a power source",
                    comp.ref_des,
                    supply_pin_names.join(", ")
                ),
                fix_hint: "Connect a supply pin to a regulator output, power connector, voltage source, or power rail symbol.".into(),
                target: FindingTarget::Component {
                    component_id: comp.id,
                    ref_des: comp.ref_des.clone(),
                },
            });
        }
    }

    // ERC-003: Unconnected required pin.
    for comp in &doc.components {
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let Some(fact) = facts.get(&addr) else {
                continue;
            };
            if !fact.required || fact.is_no_connect {
                continue;
            }
            let Some(&gid) = conn.pin_group.get(&addr) else {
                continue;
            };
            let connected = conn.groups[gid].pins.len() > 1 || conn.groups[gid].has_port;
            if !connected {
                findings.push(ElectricalFinding {
                    rule_id: "ERC-003".into(),
                    severity: ErcSeverity::Error,
                    message: format!(
                        "Required pin {}:{} is unconnected",
                        comp.ref_des,
                        base_pin_name(&pin.name)
                    ),
                    fix_hint: "Connect required power, ground, and regulator pins, or mark intentionally unused pins as NoConnect.".into(),
                    target: FindingTarget::Component {
                        component_id: comp.id,
                        ref_des: comp.ref_des.clone(),
                    },
                });
            }
        }
    }

    // ERC-005: Unused MCU I/O (warning, one finding per MCU).
    for comp in &doc.components {
        if comp.kind != ComponentKind::Microcontroller {
            continue;
        }
        let mut unused = Vec::new();
        for pin in comp.pins() {
            let addr = PinAddress {
                component_id: comp.id,
                pin_id: pin.pin_id,
            };
            let Some(fact) = facts.get(&addr) else {
                continue;
            };
            if !fact.mcu_io || fact.is_no_connect {
                continue;
            }
            let Some(&gid) = conn.pin_group.get(&addr) else {
                continue;
            };
            let connected = conn.groups[gid].pins.len() > 1 || conn.groups[gid].has_port;
            if !connected {
                unused.push(base_pin_name(&pin.name).to_string());
            }
        }
        if !unused.is_empty() {
            findings.push(ElectricalFinding {
                rule_id: "ERC-005".into(),
                severity: ErcSeverity::Warning,
                message: format!(
                    "MCU {} has {} unused I/O pin(s): {}",
                    comp.ref_des,
                    unused.len(),
                    unused.join(", ")
                ),
                fix_hint: "Mark unused MCU pins as NoConnect (NC) or connect them to their intended circuit.".into(),
                target: FindingTarget::Component {
                    component_id: comp.id,
                    ref_des: comp.ref_des.clone(),
                },
            });
        }
    }

    // ERC-006: Missing ground reference.
    if !conn.groups.iter().any(|g| g.is_ground) {
        findings.push(ElectricalFinding {
            rule_id: "ERC-006".into(),
            severity: ErcSeverity::Error,
            message: "Schematic has no ground reference (no GND symbol, GND label, or ground net)"
                .into(),
            fix_hint:
                "Add a GND power symbol or a GND net label so the circuit has a 0 V reference."
                    .into(),
            target: FindingTarget::None,
        });
    }

    // ERC-007: Duplicate reference designator.
    let mut refs: std::collections::BTreeMap<String, Vec<(usize, String)>> =
        std::collections::BTreeMap::new();
    for comp in &doc.components {
        let name = comp.ref_des.trim();
        if name.is_empty() {
            continue;
        }
        refs.entry(name.to_ascii_lowercase())
            .or_default()
            .push((comp.id, comp.ref_des.clone()));
    }
    for items in refs.values() {
        if items.len() > 1 {
            let (first_id, first_name) = items[0].clone();
            let ids: Vec<String> = items.iter().map(|(id, _)| id.to_string()).collect();
            findings.push(ElectricalFinding {
                rule_id: "ERC-007".into(),
                severity: ErcSeverity::Error,
                message: format!(
                    "Duplicate reference designator '{}' used by {} components (ids: {})",
                    first_name,
                    items.len(),
                    ids.join(", ")
                ),
                fix_hint: "Assign each component a unique reference designator before layout."
                    .into(),
                target: FindingTarget::Component {
                    component_id: first_id,
                    ref_des: first_name,
                },
            });
        }
    }

    // ERC-008: Missing footprint.
    for comp in &doc.components {
        if matches!(
            comp.kind,
            ComponentKind::Ground
                | ComponentKind::VoltageSource
                | ComponentKind::CurrentSource
                | ComponentKind::CurrentProbe
        ) {
            continue;
        }
        let has_footprint = comp
            .props
            .footprint_name
            .as_deref()
            .map(|name| !name.trim().is_empty())
            .unwrap_or(false);
        if !has_footprint {
            findings.push(ElectricalFinding {
                rule_id: "ERC-008".into(),
                severity: ErcSeverity::Error,
                message: format!(
                    "Component {} ({}) has no footprint assigned",
                    comp.ref_des,
                    comp.kind.display_name()
                ),
                fix_hint: "Assign a PCB footprint to the component before transferring to layout."
                    .into(),
                target: FindingTarget::Component {
                    component_id: comp.id,
                    ref_des: comp.ref_des.clone(),
                },
            });
        }
    }

    // ERC-009: Missing decoupling (warning). Count capacitors between each
    // supply net and ground against the number of supply pins on that net.
    let mut capacitor_links: Vec<(usize, usize)> = Vec::new();
    for comp in &doc.components {
        if comp.kind != ComponentKind::Capacitor {
            continue;
        }
        let pins = comp.pins();
        if pins.len() < 2 {
            continue;
        }
        let a = PinAddress {
            component_id: comp.id,
            pin_id: pins[0].pin_id,
        };
        let b = PinAddress {
            component_id: comp.id,
            pin_id: pins[1].pin_id,
        };
        if facts.get(&a).map(|f| f.is_no_connect).unwrap_or(false)
            || facts.get(&b).map(|f| f.is_no_connect).unwrap_or(false)
        {
            continue;
        }
        if let (Some(&ga), Some(&gb)) = (conn.pin_group.get(&a), conn.pin_group.get(&b)) {
            capacitor_links.push((ga, gb));
        }
    }
    for (gid, supply_components) in &supply_groups {
        let supply_count = supply_components.len();
        let cap_count = capacitor_links
            .iter()
            .filter(|(ga, gb)| {
                (*ga == *gid && *gb != *gid && conn.groups[*gb].is_ground)
                    || (*gb == *gid && *ga != *gid && conn.groups[*ga].is_ground)
            })
            .count();
        if cap_count < supply_count {
            let group = &conn.groups[*gid];
            findings.push(ElectricalFinding {
                rule_id: "ERC-009".into(),
                severity: ErcSeverity::Warning,
                message: format!(
                    "Supply net '{}' has {} decoupling capacitor(s) for {} connected supply pin(s)",
                    display_net_name(group),
                    cap_count,
                    supply_count
                ),
                fix_hint: "Add one decoupling capacitor per supply pin, placed close to each supply pin and returned to ground.".into(),
                target: FindingTarget::Net {
                    net_name: group.net_name.clone(),
                    component_id: supply_components.first().copied(),
                },
            });
        }
    }

    // ERC-010: Missing pull-up (warning) for I2C/open-drain/open-emitter nets.
    let mut resistor_links: Vec<(usize, usize)> = Vec::new();
    for comp in &doc.components {
        if comp.kind != ComponentKind::Resistor {
            continue;
        }
        let pins = comp.pins();
        if pins.len() < 2 {
            continue;
        }
        let a = PinAddress {
            component_id: comp.id,
            pin_id: pins[0].pin_id,
        };
        let b = PinAddress {
            component_id: comp.id,
            pin_id: pins[1].pin_id,
        };
        if facts.get(&a).map(|f| f.is_no_connect).unwrap_or(false)
            || facts.get(&b).map(|f| f.is_no_connect).unwrap_or(false)
        {
            continue;
        }
        if let (Some(&ga), Some(&gb)) = (conn.pin_group.get(&a), conn.pin_group.get(&b)) {
            resistor_links.push((ga, gb));
        }
    }
    for (gid, group) in conn.groups.iter().enumerate() {
        if group.is_ground {
            continue;
        }
        let connected = group.pins.len() > 1 || group.has_port;
        if !connected {
            continue;
        }
        let mut needs_pullup =
            has_scl_sda_token(&group.net_name) || group.labels.iter().any(|l| has_scl_sda_token(l));
        if !needs_pullup {
            needs_pullup = group.pins.iter().any(|addr| {
                facts
                    .get(addr)
                    .map(|f| {
                        f.i2c_signal
                            || matches!(
                                f.ptype,
                                PinElectricalType::OpenCollector | PinElectricalType::OpenEmitter
                            )
                    })
                    .unwrap_or(false)
            });
        }
        if !needs_pullup {
            continue;
        }
        let has_pullup = resistor_links.iter().any(|(ga, gb)| {
            (*ga == gid && *gb != gid && is_rail_group(*gb))
                || (*gb == gid && *ga != gid && is_rail_group(*ga))
        });
        if !has_pullup {
            let anchor = group
                .pins
                .iter()
                .find(|addr| {
                    facts
                        .get(addr)
                        .map(|f| {
                            f.i2c_signal
                                || matches!(
                                    f.ptype,
                                    PinElectricalType::OpenCollector
                                        | PinElectricalType::OpenEmitter
                                )
                        })
                        .unwrap_or(false)
                })
                .or_else(|| group.pins.first())
                .map(|addr| addr.component_id);
            findings.push(ElectricalFinding {
                rule_id: "ERC-010".into(),
                severity: ErcSeverity::Warning,
                message: format!(
                    "Net '{}' needs a pull-up resistor to a supply rail (I2C/open-drain)",
                    display_net_name(group)
                ),
                fix_hint: "Add a pull-up resistor from the I2C/open-drain net to the supply rail (for example 4.7k to 3V3).".into(),
                target: FindingTarget::Net {
                    net_name: group.net_name.clone(),
                    component_id: anchor,
                },
            });
        }
    }

    findings.sort_by(|a, b| {
        a.rule_id
            .cmp(&b.rule_id)
            .then_with(|| target_sort_key(&a.target).cmp(&target_sort_key(&b.target)))
            .then_with(|| a.message.cmp(&b.message))
    });

    ElectricalRulesReport {
        findings,
        rules_evaluated: ERC_RULE_IDS.iter().map(|r| (*r).to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ComponentKind;
    use std::collections::HashMap;

    fn addr(component_id: usize, pin_id: usize) -> PinAddress {
        PinAddress {
            component_id,
            pin_id,
        }
    }

    fn comp_mut(doc: &mut SchematicDocument, id: usize) -> &mut SchematicComponent {
        doc.components
            .iter_mut()
            .find(|c| c.id == id)
            .expect("component exists")
    }

    fn set_footprint(doc: &mut SchematicDocument, id: usize, footprint: &str) {
        comp_mut(doc, id).props.footprint_name = Some(footprint.to_string());
    }

    fn attach(doc: &mut SchematicDocument, comp_id: usize, pin_id: usize, net: &str) {
        doc.add_net_label(net, 0.0, 0.0, Some(addr(comp_id, pin_id)));
    }

    fn pin_index(doc: &SchematicDocument, comp_id: usize, base: &str) -> usize {
        doc.components
            .iter()
            .find(|c| c.id == comp_id)
            .expect("component exists")
            .pins()
            .into_iter()
            .find(|p| base_pin_name(&p.name).eq_ignore_ascii_case(base))
            .unwrap_or_else(|| panic!("pin {base} must exist on component {comp_id}"))
            .pin_id
    }

    fn add_ground(doc: &mut SchematicDocument) -> usize {
        let gnd = doc.add_component(ComponentKind::Ground, -200.0, 0.0);
        attach(doc, gnd, 0, "GND");
        gnd
    }

    fn add_cap(doc: &mut SchematicDocument, net: &str) -> usize {
        let cap = doc.add_component(ComponentKind::Capacitor, 0.0, 0.0);
        set_footprint(doc, cap, "C_0603");
        attach(doc, cap, pin_index(doc, cap, "1"), net);
        attach(doc, cap, pin_index(doc, cap, "2"), "GND");
        cap
    }

    fn valid_powered_stm32() -> (SchematicDocument, usize) {
        let mut doc = SchematicDocument::new("Valid STM32");
        add_ground(&mut doc);

        let v1 = doc.add_component(ComponentKind::VoltageSource, 0.0, 0.0);
        attach(&mut doc, v1, 0, "VIN");
        attach(&mut doc, v1, 1, "GND");

        let reg = doc.add_component(ComponentKind::VoltageRegulator, 0.0, 120.0);
        set_footprint(&mut doc, reg, "SOT-223-4");
        let reg_in = pin_index(&doc, reg, "IN");
        let reg_gnd = pin_index(&doc, reg, "GND");
        let reg_out = pin_index(&doc, reg, "OUT");
        attach(&mut doc, reg, reg_in, "VIN");
        attach(&mut doc, reg, reg_gnd, "GND");
        attach(&mut doc, reg, reg_out, "3V3");

        let mcu = doc.add_component(ComponentKind::Microcontroller, 140.0, 0.0);
        set_footprint(&mut doc, mcu, "LQFP-64");
        let mcu_pins = doc
            .components
            .iter()
            .find(|c| c.id == mcu)
            .expect("mcu exists")
            .pins();
        let mut supply_count = 0usize;
        let mut nc_index = 0usize;
        for pin in mcu_pins {
            let base = base_pin_name(&pin.name).trim().to_ascii_uppercase();
            if base.starts_with("VDD")
                || base.starts_with("VDDA")
                || base.starts_with("VREF")
                || base == "VBAT"
            {
                attach(&mut doc, mcu, pin.pin_id, "3V3");
                supply_count += 1;
            } else if base.starts_with("VSS") || base.contains("GND") {
                attach(&mut doc, mcu, pin.pin_id, "GND");
            } else if base == "NRST" || base.starts_with("BOOT") {
                // Control pins are intentionally left unconnected.
            } else {
                nc_index += 1;
                attach(&mut doc, mcu, pin.pin_id, &format!("NC_{nc_index}"));
            }
        }
        assert!(
            supply_count >= 2,
            "STM32 should expose multiple supply pins"
        );
        assert!(nc_index > 0, "STM32 should expose I/O pins");

        add_cap(&mut doc, "VIN");
        for _ in 0..supply_count {
            add_cap(&mut doc, "3V3");
        }
        (doc, mcu)
    }

    #[test]
    fn output_conflict_and_wired_noconnect_reuse_erc_with_targets() {
        let mut doc = SchematicDocument::new("ERC reuse");
        add_ground(&mut doc);
        let r1 = doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        let r2 = doc.add_component(ComponentKind::Resistor, 100.0, 0.0);
        set_footprint(&mut doc, r1, "R_0603");
        set_footprint(&mut doc, r2, "R_0603");
        let r1p0 = pin_index(&doc, r1, "1");
        let r1p1 = pin_index(&doc, r1, "2");
        let r2p0 = pin_index(&doc, r2, "1");
        let r2p1 = pin_index(&doc, r2, "2");
        doc.add_wire(addr(r1, r1p0), addr(r2, r2p0));
        doc.add_wire(addr(r1, r1p1), addr(r2, r2p1));

        let clean = run_electrical_rules_default(&doc, None);
        assert!(
            clean.is_clean(),
            "passive baseline must be clean: {:?}",
            clean.findings
        );

        let mut overrides = HashMap::new();
        overrides.insert(addr(r1, r1p0), PinElectricalType::Output);
        overrides.insert(addr(r2, r2p0), PinElectricalType::Output);
        overrides.insert(addr(r1, r1p1), PinElectricalType::NoConnect);
        let report = run_electrical_rules(&doc, None, &overrides);
        assert_eq!(report.findings.len(), 2, "{:?}", report.findings);

        let conflict = report.findings_for_rule("ERC-001");
        assert_eq!(conflict.len(), 1);
        assert_eq!(conflict[0].severity, ErcSeverity::Error);
        assert!(!conflict[0].fix_hint.is_empty());
        assert_eq!(conflict[0].target.component_id(), Some(r1));
        assert!(conflict[0].target.net_name().is_some());

        let nc = report.findings_for_rule("ERC-004");
        assert_eq!(nc.len(), 1);
        assert_eq!(nc[0].severity, ErcSeverity::Error);
        assert_eq!(nc[0].target.component_id(), Some(r1));
        assert!(nc[0].target.net_name().is_some());

        let ordered: Vec<&str> = report.findings.iter().map(|f| f.rule_id.as_str()).collect();
        assert_eq!(ordered, vec!["ERC-001", "ERC-004"]);
    }

    #[test]
    fn valid_powered_stm32_has_no_findings_or_errors() {
        let (doc, _mcu) = valid_powered_stm32();
        let report = run_electrical_rules_default(&doc, Some(&McuConfig::default()));
        assert_eq!(
            report.error_count(),
            0,
            "unexpected errors: {:?}",
            report.errors().collect::<Vec<_>>()
        );
        assert!(
            report.is_clean(),
            "unexpected findings: {:?}",
            report.findings
        );
        assert_eq!(report.rules_evaluated.len(), 10);
        assert!(report.rule_outcomes().iter().all(|(_, passed)| *passed));
        assert_eq!(report.failed_rule_ids(), Vec::<&str>::new());
        assert!(!report.has_errors());
    }

    #[test]
    fn decoupling_counts_caps_per_supply_pin_not_one_per_net() {
        let mut doc = SchematicDocument::new("Decoupling");
        add_ground(&mut doc);
        let v1 = doc.add_component(ComponentKind::VoltageSource, 0.0, 0.0);
        attach(&mut doc, v1, 0, "3V3");
        attach(&mut doc, v1, 1, "GND");

        for _ in 0..2 {
            let op = doc.add_component(ComponentKind::OpAmp, 100.0, 0.0);
            set_footprint(&mut doc, op, "SOIC-8");
            let vcc = pin_index(&doc, op, "VCC");
            let vee = pin_index(&doc, op, "VEE");
            attach(&mut doc, op, vcc, "3V3");
            attach(&mut doc, op, vee, "GND");
        }

        let _c1 = add_cap(&mut doc, "3V3");
        let c2 = add_cap(&mut doc, "3V3");
        let report = run_electrical_rules_default(&doc, None);
        assert_eq!(report.findings_for_rule("ERC-009").len(), 0);
        assert!(
            report.is_clean(),
            "unexpected findings: {:?}",
            report.findings
        );

        // Two supply pins with only one decoupling capacitor must warn.
        doc.remove_component(c2);
        let report = run_electrical_rules_default(&doc, None);
        let decoupling = report.findings_for_rule("ERC-009");
        assert_eq!(decoupling.len(), 1, "{:?}", report.findings);
        assert_eq!(decoupling[0].severity, ErcSeverity::Warning);
        assert!(decoupling[0].message.contains("1 decoupling capacitor(s)"));
        assert!(decoupling[0].message.contains("2 connected supply pin(s)"));
        assert_eq!(decoupling[0].target.net_name(), Some("3V3"));
        assert!(decoupling[0].target.component_id().is_some());
        assert_eq!(report.error_count(), 0);
    }

    #[test]
    fn unpowered_ic_is_error_and_regulator_output_clears_it() {
        let mut doc = SchematicDocument::new("Power source");
        add_ground(&mut doc);

        let op = doc.add_component(ComponentKind::OpAmp, 100.0, 0.0);
        set_footprint(&mut doc, op, "SOIC-8");
        let vcc = pin_index(&doc, op, "VCC");
        let vee = pin_index(&doc, op, "VEE");
        attach(&mut doc, op, vcc, "VCC_LOCAL");
        attach(&mut doc, op, vee, "GND");

        let r1 = doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        set_footprint(&mut doc, r1, "R_0603");
        let r1a = pin_index(&doc, r1, "1");
        let r1b = pin_index(&doc, r1, "2");
        attach(&mut doc, r1, r1a, "VCC_LOCAL");
        attach(&mut doc, r1, r1b, "GND");

        let report = run_electrical_rules_default(&doc, None);
        let unpowered = report.findings_for_rule("ERC-002");
        assert_eq!(unpowered.len(), 1, "{:?}", report.findings);
        assert_eq!(unpowered[0].severity, ErcSeverity::Error);
        assert_eq!(unpowered[0].target.component_id(), Some(op));
        assert!(unpowered[0].message.contains("unpowered"));
        assert!(unpowered[0].message.contains("VCC"));

        // Feeding VCC_LOCAL from a regulator output supplied by a voltage
        // source clears the unpowered-IC error.
        let v1 = doc.add_component(ComponentKind::VoltageSource, -100.0, 0.0);
        attach(&mut doc, v1, 0, "VIN");
        attach(&mut doc, v1, 1, "GND");
        let reg = doc.add_component(ComponentKind::VoltageRegulator, -100.0, 100.0);
        set_footprint(&mut doc, reg, "SOT-223-4");
        let reg_in = pin_index(&doc, reg, "IN");
        let reg_gnd = pin_index(&doc, reg, "GND");
        let reg_out = pin_index(&doc, reg, "OUT");
        attach(&mut doc, reg, reg_in, "VIN");
        attach(&mut doc, reg, reg_gnd, "GND");
        attach(&mut doc, reg, reg_out, "VCC_LOCAL");

        let report = run_electrical_rules_default(&doc, None);
        assert!(
            report.findings_for_rule("ERC-002").is_empty(),
            "regulator-powered IC must not be flagged: {:?}",
            report.findings
        );
        assert_eq!(
            report.error_count(),
            0,
            "unexpected errors: {:?}",
            report.findings
        );
    }

    #[test]
    fn power_connector_output_is_a_valid_power_source_for_ics() {
        let mut doc = SchematicDocument::new("Power connector");
        add_ground(&mut doc);
        let connector = doc.add_component(
            ComponentKind::Custom("usb_power_connector".into()),
            -100.0,
            0.0,
        );
        set_footprint(&mut doc, connector, "USB-C-6P");
        let connector_pins = doc
            .components
            .iter()
            .find(|c| c.id == connector)
            .expect("connector exists")
            .pins();
        assert!(connector_pins.len() >= 2);
        attach(&mut doc, connector, connector_pins[0].pin_id, "VBUS");
        attach(&mut doc, connector, connector_pins[1].pin_id, "GND");

        let op = doc.add_component(ComponentKind::OpAmp, 100.0, 0.0);
        set_footprint(&mut doc, op, "SOIC-8");
        let vcc = pin_index(&doc, op, "VCC");
        let vee = pin_index(&doc, op, "VEE");
        attach(&mut doc, op, vcc, "VBUS");
        attach(&mut doc, op, vee, "GND");

        let report = run_electrical_rules_default(&doc, None);
        assert!(
            report.findings_for_rule("ERC-002").is_empty(),
            "connector-powered IC must not be flagged: {:?}",
            report.findings
        );
        assert_eq!(
            report.error_count(),
            0,
            "unexpected errors: {:?}",
            report.findings
        );
    }

    #[test]
    fn pullup_warnings_clear_when_resistor_reaches_supply_rail() {
        let mut doc = SchematicDocument::new("I2C pull-up");
        add_ground(&mut doc);
        let v1 = doc.add_component(ComponentKind::VoltageSource, 0.0, 0.0);
        attach(&mut doc, v1, 0, "3V3");
        attach(&mut doc, v1, 1, "GND");
        let r1 = doc.add_component(ComponentKind::Resistor, 50.0, 0.0);
        let r2 = doc.add_component(ComponentKind::Resistor, 50.0, 50.0);
        set_footprint(&mut doc, r1, "R_0603");
        set_footprint(&mut doc, r2, "R_0603");
        let r1a = pin_index(&doc, r1, "1");
        let r2a = pin_index(&doc, r2, "1");
        attach(&mut doc, r1, r1a, "I2C_SCL");
        attach(&mut doc, r2, r2a, "I2C_SCL");

        let report = run_electrical_rules_default(&doc, None);
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        let missing = report.findings_for_rule("ERC-010");
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].severity, ErcSeverity::Warning);
        assert_eq!(missing[0].target.net_name(), Some("I2C_SCL"));
        assert_eq!(missing[0].target.component_id(), Some(r1));

        let r3 = doc.add_component(ComponentKind::Resistor, 50.0, 100.0);
        set_footprint(&mut doc, r3, "R_0603");
        let r3a = pin_index(&doc, r3, "1");
        let r3b = pin_index(&doc, r3, "2");
        attach(&mut doc, r3, r3a, "I2C_SCL");
        attach(&mut doc, r3, r3b, "3V3");
        let report = run_electrical_rules_default(&doc, None);
        assert!(
            report.is_clean(),
            "pull-up to supply rail must clear warning: {:?}",
            report.findings
        );
    }

    #[test]
    fn open_collector_override_triggers_pullup_warning_and_clears() {
        let mut doc = SchematicDocument::new("Open collector pull-up");
        add_ground(&mut doc);
        let v1 = doc.add_component(ComponentKind::VoltageSource, 0.0, 0.0);
        attach(&mut doc, v1, 0, "3V3");
        attach(&mut doc, v1, 1, "GND");
        let r1 = doc.add_component(ComponentKind::Resistor, 50.0, 0.0);
        let r2 = doc.add_component(ComponentKind::Resistor, 50.0, 50.0);
        set_footprint(&mut doc, r1, "R_0603");
        set_footprint(&mut doc, r2, "R_0603");
        let r1a = pin_index(&doc, r1, "1");
        let r2a = pin_index(&doc, r2, "1");
        attach(&mut doc, r1, r1a, "OD_BUS");
        attach(&mut doc, r2, r2a, "OD_BUS");

        let mut overrides = HashMap::new();
        overrides.insert(addr(r1, r1a), PinElectricalType::OpenCollector);
        let report = run_electrical_rules(&doc, None, &overrides);
        assert_eq!(report.findings.len(), 1, "{:?}", report.findings);
        let missing = report.findings_for_rule("ERC-010");
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].severity, ErcSeverity::Warning);
        assert_eq!(missing[0].target.net_name(), Some("OD_BUS"));

        let r3 = doc.add_component(ComponentKind::Resistor, 50.0, 100.0);
        set_footprint(&mut doc, r3, "R_0603");
        let r3a = pin_index(&doc, r3, "1");
        let r3b = pin_index(&doc, r3, "2");
        attach(&mut doc, r3, r3a, "OD_BUS");
        attach(&mut doc, r3, r3b, "3V3");
        let report = run_electrical_rules(&doc, None, &overrides);
        assert!(
            report.is_clean(),
            "open-collector pull-up must clear warning: {:?}",
            report.findings
        );
    }

    #[test]
    fn required_pins_error_while_unused_mcu_io_warns() {
        let mut doc = SchematicDocument::new("Unconnected MCU");
        add_ground(&mut doc);
        let mcu = doc.add_component(ComponentKind::Microcontroller, 120.0, 80.0);
        set_footprint(&mut doc, mcu, "LQFP-64");

        let report = run_electrical_rules_default(&doc, None);
        let unpowered = report.findings_for_rule("ERC-002");
        assert_eq!(unpowered.len(), 1, "{:?}", report.findings);
        assert_eq!(unpowered[0].target.component_id(), Some(mcu));

        let required = report.findings_for_rule("ERC-003");
        assert!(!required.is_empty());
        assert!(required
            .iter()
            .all(|f| f.severity == ErcSeverity::Error && f.target.component_id() == Some(mcu)));
        assert!(
            required.iter().any(|f| f.message.contains(":VDD")
                || f.message.contains(":VDDA")
                || f.message.contains(":VBAT")),
            "{:?}",
            required
        );
        assert!(
            required.iter().any(|f| f.message.contains("VSS")),
            "{:?}",
            required
        );
        assert!(
            !required.iter().any(|f| f.message.contains(":PA0")),
            "unused I/O must not be a required-pin error: {:?}",
            required
        );

        let unused = report.findings_for_rule("ERC-005");
        assert_eq!(unused.len(), 1, "{:?}", report.findings);
        assert_eq!(unused[0].severity, ErcSeverity::Warning);
        assert_eq!(unused[0].target.component_id(), Some(mcu));
        assert!(unused[0].message.contains("PA0"));
        assert!(report.findings_for_rule("ERC-009").is_empty());
        assert!(report.findings_for_rule("ERC-006").is_empty());
        assert!(report.findings_for_rule("ERC-008").is_empty());
    }

    #[test]
    fn noconnect_labels_ignore_pins_including_placed_near_pin_without_attachment() {
        let mut doc = SchematicDocument::new("MCU all NC");
        add_ground(&mut doc);
        let mcu = doc.add_component(ComponentKind::Microcontroller, 120.0, 80.0);
        set_footprint(&mut doc, mcu, "LQFP-64");
        let comp = doc
            .components
            .iter()
            .find(|c| c.id == mcu)
            .expect("mcu exists")
            .clone();
        let pins = comp.pins();
        for (idx, pin) in pins.iter().enumerate() {
            let (px, py) = pin_position(&comp, pin);
            // App No-Connect placement creates detached NC_n labels at the
            // canvas position of the pin; connectivity snaps to the nearest pin.
            doc.add_net_label(&format!("NC_{}", idx + 1), px, py, None);
        }

        let report = run_electrical_rules_default(&doc, None);
        assert!(
            report.is_clean(),
            "NoConnect pins must be ignored: {:?}",
            report.findings
        );
        assert!(report.findings_for_rule("ERC-003").is_empty());
        assert!(report.findings_for_rule("ERC-004").is_empty());
        assert!(report.findings_for_rule("ERC-005").is_empty());
    }

    #[test]
    fn missing_ground_duplicate_refdes_and_missing_footprints_are_errors() {
        let mut doc = SchematicDocument::new("Broken");
        let r1 = doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        let r2 = doc.add_component(ComponentKind::Resistor, 100.0, 0.0);
        comp_mut(&mut doc, r1).ref_des = "R1".into();
        comp_mut(&mut doc, r2).ref_des = "R1".into();

        let report = run_electrical_rules_default(&doc, None);
        let ground = report.findings_for_rule("ERC-006");
        assert_eq!(ground.len(), 1);
        assert_eq!(ground[0].severity, ErcSeverity::Error);
        assert_eq!(ground[0].target, FindingTarget::None);

        let duplicate = report.findings_for_rule("ERC-007");
        assert_eq!(duplicate.len(), 1);
        assert_eq!(duplicate[0].severity, ErcSeverity::Error);
        assert_eq!(duplicate[0].target.component_id(), Some(r1));

        let footprints = report.findings_for_rule("ERC-008");
        assert_eq!(footprints.len(), 2);
        assert!(footprints.iter().all(|f| f.severity == ErcSeverity::Error));
        let mut footprint_ids: Vec<usize> = footprints
            .iter()
            .filter_map(|f| f.target.component_id())
            .collect();
        footprint_ids.sort_unstable();
        let mut expected_ids = vec![r1, r2];
        expected_ids.sort_unstable();
        assert_eq!(footprint_ids, expected_ids);

        assert_eq!(report.findings.len(), 4, "{:?}", report.findings);
        assert_eq!(report.findings_for_rule("ERC-010").len(), 0);
        assert_eq!(
            report.failed_rule_ids(),
            vec!["ERC-006", "ERC-007", "ERC-008"]
        );
        assert_eq!(
            report.rules_evaluated,
            ERC_RULE_IDS
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
        );

        // Findings are deterministic across runs.
        let again = run_electrical_rules_default(&doc, None);
        assert_eq!(report, again);
    }

    #[test]
    fn rule_metadata_covers_all_ids() {
        for id in ERC_RULE_IDS {
            assert_ne!(rule_title(id), "Unknown ERC Rule");
        }
        assert_eq!(rule_title("ERC-001"), "Output Conflict");
        assert_eq!(rule_title("ERC-010"), "Missing Pull-Up");
        assert_eq!(rule_title("ERC-999"), "Unknown ERC Rule");
        let empty = ElectricalRulesReport::default();
        assert!(empty.is_clean());
        assert_eq!(empty.error_count(), 0);
        assert_eq!(empty.warning_count(), 0);
    }
}

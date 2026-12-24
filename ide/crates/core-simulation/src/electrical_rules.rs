//! Deterministic Electrical Rules Check (ERC) engine.
//!
//! Runs project-wide over every sheet in a `MultiSheetSchematic`, including
//! cross-sheet global net labels, hierarchical ports, and ground references.
//! `ERC-001` (output conflict) and `ERC-004` (wired NoConnect pin) are evaluated
//! directly over the project connectivity graph; the remaining rules
//! (unpowered IC, unconnected required pin, unused MCU I/O, missing ground,
//! duplicate reference designator, missing footprint, missing decoupling, and
//! missing pull-up) are evaluated from the same project graph and the MCU
//! configuration.
//!
//! Every finding carries a clickable, sheet-scoped target: a component
//! (`sheet_id` + `SchematicComponent::id`) or a net (with its owning sheet and
//! component when available).

use crate::components::{ComponentKind, McuConfig, McuPinRole};
use crate::erc::{ErcSeverity, PinElectricalType};
use crate::schematic::{
    MultiSheetSchematic, PinAddress, SchematicComponent, SchematicDocument, SchematicPin,
    DEFAULT_SHEET_ID,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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

/// Clickable, sheet-scoped location for a finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingTarget {
    Component {
        sheet_id: String,
        component_id: usize,
        ref_des: String,
    },
    Net {
        #[serde(default)]
        sheet_id: Option<String>,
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

    pub fn sheet_id(&self) -> Option<&str> {
        match self {
            Self::Component { sheet_id, .. } => Some(sheet_id.as_str()),
            Self::Net { sheet_id, .. } => sheet_id.as_deref(),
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

/// Run all electrical rules on a single schematic document by wrapping it as a
/// one-sheet project.
pub fn run_electrical_rules(
    doc: &SchematicDocument,
    mcu_config: Option<&McuConfig>,
    pin_type_overrides: &HashMap<PinAddress, PinElectricalType>,
) -> ElectricalRulesReport {
    let mut multi = MultiSheetSchematic::new();
    multi.add_sheet(DEFAULT_SHEET_ID, &doc.title, doc.clone());
    let project_overrides: HashMap<(String, PinAddress), PinElectricalType> = pin_type_overrides
        .iter()
        .map(|(addr, ptype)| ((DEFAULT_SHEET_ID.to_string(), addr.clone()), *ptype))
        .collect();
    run_project_electrical_rules(&multi, mcu_config, &project_overrides)
}

/// Convenience single-sheet wrapper with no explicit pin type overrides.
pub fn run_electrical_rules_default(
    doc: &SchematicDocument,
    mcu_config: Option<&McuConfig>,
) -> ElectricalRulesReport {
    let mut multi = MultiSheetSchematic::new();
    multi.add_sheet(DEFAULT_SHEET_ID, &doc.title, doc.clone());
    run_project_electrical_rules(&multi, mcu_config, &HashMap::new())
}

/// Run all electrical rules project-wide across every sheet. Pin type overrides
/// are keyed by `(sheet_id, PinAddress)`.
pub fn run_project_electrical_rules(
    multi_sheet: &MultiSheetSchematic,
    mcu_config: Option<&McuConfig>,
    pin_type_overrides: &HashMap<(String, PinAddress), PinElectricalType>,
) -> ElectricalRulesReport {
    analyze(multi_sheet, mcu_config, pin_type_overrides)
}

/// Convenience project-wide wrapper with no explicit pin type overrides.
pub fn run_project_electrical_rules_default(
    multi_sheet: &MultiSheetSchematic,
    mcu_config: Option<&McuConfig>,
) -> ElectricalRulesReport {
    run_project_electrical_rules(multi_sheet, mcu_config, &HashMap::new())
}

// ---------------------------------------------------------------------------
// Connectivity
// ---------------------------------------------------------------------------

/// A pin identity scoped to one sheet. Numeric component IDs are only unique
/// per sheet, so every connectivity key carries the sheet ID as well.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ProjectPin {
    sheet_id: String,
    addr: PinAddress,
}

impl ProjectPin {
    fn new(sheet_id: &str, addr: PinAddress) -> Self {
        Self {
            sheet_id: sheet_id.to_string(),
            addr,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct NetGroup {
    pins: Vec<ProjectPin>,
    net_name: String,
    has_port: bool,
    is_ground: bool,
    power_rail_names: Vec<String>,
    labels: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct Connectivity {
    groups: Vec<NetGroup>,
    pin_group: HashMap<ProjectPin, usize>,
    pin_labels: HashMap<ProjectPin, Vec<String>>,
}

fn find_root(parent: &mut HashMap<ProjectPin, ProjectPin>, x: &ProjectPin) -> ProjectPin {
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

fn union(parent: &mut HashMap<ProjectPin, ProjectPin>, a: &ProjectPin, b: &ProjectPin) {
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

fn is_ground_root_text(text: &str) -> bool {
    text.eq_ignore_ascii_case("GND") || text == "0"
}

fn is_nc_net_text(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    upper == "NC" || upper.starts_with("NC_")
}

fn fallback_project() -> MultiSheetSchematic {
    let mut multi = MultiSheetSchematic::new();
    multi.add_sheet(
        DEFAULT_SHEET_ID,
        "Sheet 1",
        SchematicDocument::new("Sheet 1"),
    );
    multi
}

fn analyze_connectivity(multi_sheet: &MultiSheetSchematic) -> Connectivity {
    let fallback;
    let multi = if multi_sheet.sheets.is_empty() {
        fallback = fallback_project();
        &fallback
    } else {
        multi_sheet
    };

    let mut parent: HashMap<ProjectPin, ProjectPin> = HashMap::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                parent.insert(gp.clone(), gp);
            }
        }
    }

    // Intra-sheet wires.
    for sheet in &multi.sheets {
        for wire in &sheet.doc.wires {
            let a = ProjectPin::new(&sheet.sheet_id, wire.from.clone());
            let b = ProjectPin::new(&sheet.sheet_id, wire.to.clone());
            union(&mut parent, &a, &b);
        }
    }

    // Labels: same text unions within a sheet; Global-scope labels union
    // across all sheets as well.
    let mut resolved_labels: Vec<(ProjectPin, String)> = Vec::new();
    let mut global_label_pins: HashMap<String, Vec<ProjectPin>> = HashMap::new();
    for sheet in &multi.sheets {
        let mut label_pins_by_text: HashMap<String, Vec<ProjectPin>> = HashMap::new();
        for label in &sheet.doc.net_labels {
            let pin = label
                .attached_pin
                .clone()
                .or_else(|| find_closest_pin(&sheet.doc, label.pos_x, label.pos_y));
            if let Some(pin) = pin {
                let gp = ProjectPin::new(&sheet.sheet_id, pin);
                label_pins_by_text
                    .entry(label.text.clone())
                    .or_default()
                    .push(gp.clone());
                if label.scope == crate::schematic::NetLabelScope::Global {
                    global_label_pins
                        .entry(label.text.clone())
                        .or_default()
                        .push(gp.clone());
                }
                resolved_labels.push((gp, label.text.clone()));
            }
        }
        for pins in label_pins_by_text.values() {
            for i in 1..pins.len() {
                union(&mut parent, &pins[0], &pins[i]);
            }
        }
    }
    for pins in global_label_pins.values() {
        for i in 1..pins.len() {
            union(&mut parent, &pins[0], &pins[i]);
        }
    }

    // Hierarchical ports union by name across sheets.
    let mut resolved_ports: Vec<(ProjectPin, String)> = Vec::new();
    let mut port_pins_by_name: HashMap<String, Vec<ProjectPin>> = HashMap::new();
    for sheet in &multi.sheets {
        for port in &sheet.doc.ports {
            let pin = port
                .attached_pin
                .clone()
                .or_else(|| find_closest_pin(&sheet.doc, port.pos_x, port.pos_y));
            if let Some(pin) = pin {
                let gp = ProjectPin::new(&sheet.sheet_id, pin);
                port_pins_by_name
                    .entry(port.name.clone())
                    .or_default()
                    .push(gp.clone());
                resolved_ports.push((gp, port.name.clone()));
            }
        }
    }
    for pins in port_pins_by_name.values() {
        for i in 1..pins.len() {
            union(&mut parent, &pins[0], &pins[i]);
        }
    }

    // Ground roots follow the same rules as net resolution: every Ground
    // component, plus GND/0 labels and ports.
    let mut gnd_roots: HashSet<ProjectPin> = HashSet::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if comp.kind == ComponentKind::Ground {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: 0,
                    },
                );
                gnd_roots.insert(find_root(&mut parent, &gp));
            }
        }
    }
    for (gp, text) in &resolved_labels {
        if is_ground_root_text(text) {
            gnd_roots.insert(find_root(&mut parent, gp));
        }
    }
    for (gp, name) in &resolved_ports {
        if is_ground_root_text(name) {
            gnd_roots.insert(find_root(&mut parent, gp));
        }
    }

    // Custom net names, deterministic in sheet/label/port order.
    let mut root_to_custom_name: HashMap<ProjectPin, String> = HashMap::new();
    for (gp, text) in &resolved_labels {
        if !is_ground_root_text(text) {
            let root = find_root(&mut parent, gp);
            root_to_custom_name
                .entry(root)
                .or_insert_with(|| text.clone());
        }
    }
    for (gp, name) in &resolved_ports {
        if !is_ground_root_text(name) {
            let root = find_root(&mut parent, gp);
            root_to_custom_name
                .entry(root)
                .or_insert_with(|| name.clone());
        }
    }

    // Assign net names deterministically in sheet/component/pin order.
    let mut pin_net: HashMap<ProjectPin, String> = HashMap::new();
    let mut root_to_net_name: HashMap<ProjectPin, String> = HashMap::new();
    let mut next_net_num = 1usize;
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let root = find_root(&mut parent, &gp);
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
                pin_net.insert(gp, net_name);
            }
        }
    }

    // Group pins by canonical connectivity root.
    let mut root_to_gid: HashMap<ProjectPin, usize> = HashMap::new();
    let mut groups: Vec<NetGroup> = Vec::new();
    let mut pin_group: HashMap<ProjectPin, usize> = HashMap::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let root = find_root(&mut parent, &gp);
                let gid = *root_to_gid.entry(root).or_insert_with(|| {
                    let idx = groups.len();
                    groups.push(NetGroup::default());
                    idx
                });
                let group = &mut groups[gid];
                group.pins.push(gp.clone());
                if group.net_name.is_empty() {
                    group.net_name = pin_net.get(&gp).cloned().unwrap_or_default();
                }
                pin_group.insert(gp, gid);
            }
        }
    }

    // Attach label metadata to groups and remember pin labels for NC detection.
    let mut pin_labels: HashMap<ProjectPin, Vec<String>> = HashMap::new();
    for (gp, text) in &resolved_labels {
        pin_labels.entry(gp.clone()).or_default().push(text.clone());
        if let Some(&gid) = pin_group.get(gp) {
            let group = &mut groups[gid];
            group.labels.push(text.clone());
            if is_ground_net_text(text) {
                group.is_ground = true;
            }
        }
    }
    for (gp, name) in &resolved_ports {
        if let Some(&gid) = pin_group.get(gp) {
            let group = &mut groups[gid];
            group.has_port = true;
            if is_ground_net_text(name) {
                group.is_ground = true;
            }
        }
    }

    // Ground symbols vs power-rail symbols (both are `ComponentKind::Ground`).
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if comp.kind != ComponentKind::Ground {
                continue;
            }
            let gp = ProjectPin::new(
                &sheet.sheet_id,
                PinAddress {
                    component_id: comp.id,
                    pin_id: 0,
                },
            );
            let Some(&gid) = pin_group.get(&gp) else {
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
    }

    for group in &mut groups {
        group.power_rail_names.sort();
        group.labels.sort();
    }

    Connectivity {
        groups,
        pin_group,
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

fn component_message_ref(sheet_id: &str, comp: &SchematicComponent) -> String {
    format!("{} (sheet '{}', id {})", comp.ref_des, sheet_id, comp.id)
}

fn net_target_for_group(
    conn: &Connectivity,
    facts: &HashMap<ProjectPin, PinFacts>,
    gid: usize,
    is_nc_rule: bool,
    fixed_anchor: Option<&ProjectPin>,
) -> FindingTarget {
    let group = &conn.groups[gid];
    let candidate = fixed_anchor.cloned().or_else(|| {
        group
            .pins
            .iter()
            .find(|gp| {
                if is_nc_rule {
                    facts.get(*gp).map(|f| f.is_no_connect).unwrap_or(false)
                } else {
                    true
                }
            })
            .cloned()
    });
    let (sheet_id, component_id) = match candidate {
        Some(gp) => (Some(gp.sheet_id.clone()), Some(gp.addr.component_id)),
        None => (None, None),
    };
    FindingTarget::Net {
        sheet_id,
        net_name: group.net_name.clone(),
        component_id,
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

fn target_sort_key(target: &FindingTarget) -> (u8, String, usize, String) {
    match target {
        FindingTarget::Component {
            sheet_id,
            component_id,
            ref_des,
        } => (0, sheet_id.clone(), *component_id, ref_des.clone()),
        FindingTarget::Net {
            sheet_id,
            net_name,
            component_id,
        } => (
            1,
            sheet_id.clone().unwrap_or_default(),
            component_id.unwrap_or(usize::MAX),
            net_name.clone(),
        ),
        FindingTarget::None => (2, String::new(), usize::MAX, String::new()),
    }
}

fn analyze(
    multi_sheet: &MultiSheetSchematic,
    mcu_config: Option<&McuConfig>,
    pin_type_overrides: &HashMap<(String, PinAddress), PinElectricalType>,
) -> ElectricalRulesReport {
    let fallback;
    let multi = if multi_sheet.sheets.is_empty() {
        fallback = fallback_project();
        &fallback
    } else {
        multi_sheet
    };

    let conn = analyze_connectivity(multi);
    let mut findings: Vec<ElectricalFinding> = Vec::new();

    let connectors: HashSet<(String, usize)> = multi
        .sheets
        .iter()
        .flat_map(|sheet| {
            sheet
                .doc
                .components
                .iter()
                .filter(|c| is_power_connector(c))
                .map(|c| (sheet.sheet_id.clone(), c.id))
        })
        .collect();

    let mut final_types: HashMap<ProjectPin, PinElectricalType> = HashMap::new();
    let mut facts: HashMap<ProjectPin, PinFacts> = HashMap::new();
    let mut pin_display: HashMap<ProjectPin, String> = HashMap::new();

    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            let cfg = comp.props.mcu_config.as_ref().or(mcu_config);
            for pin in comp.pins() {
                let addr = PinAddress {
                    component_id: comp.id,
                    pin_id: pin.pin_id,
                };
                let gp = ProjectPin::new(&sheet.sheet_id, addr.clone());
                pin_display.insert(gp.clone(), format!("{}:{}", comp.ref_des, pin.name));
                let base_type = infer_pin_type(comp, &pin, cfg);
                let override_type = pin_type_overrides.get(&(sheet.sheet_id.clone(), addr));
                let label_nc = conn
                    .pin_labels
                    .get(&gp)
                    .map(|labels| labels.iter().any(|l| is_nc_net_text(l)))
                    .unwrap_or(false);
                let no_connect = override_type == Some(&PinElectricalType::NoConnect)
                    || label_nc
                    || is_nc_pin_name(&pin.name);
                let ptype = if no_connect {
                    PinElectricalType::NoConnect
                } else {
                    override_type.copied().unwrap_or(base_type)
                };
                final_types.insert(gp.clone(), ptype);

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
                    gp,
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
    }

    // ERC-001 (output conflict) and ERC-004 (wired NoConnect pin) evaluated
    // directly over the project-wide connectivity groups, preserving the
    // message and fix-hint wording of the single-sheet ERC engine.
    for (gid, group) in conn.groups.iter().enumerate() {
        let net_name = &group.net_name;
        let outputs: Vec<&str> = group
            .pins
            .iter()
            .filter(|gp| {
                matches!(
                    final_types.get(*gp),
                    Some(PinElectricalType::Output | PinElectricalType::PowerOut)
                )
            })
            .filter_map(|gp| pin_display.get(gp).map(String::as_str))
            .collect();
        if outputs.len() > 1 {
            findings.push(ElectricalFinding {
                rule_id: "ERC-001".into(),
                severity: ErcSeverity::Error,
                message: format!(
                    "Output-to-output conflict on net '{net_name}': {}",
                    outputs.join(", ")
                ),
                fix_hint: "Ensure only one Output or PowerOut pin drives each net.".into(),
                target: net_target_for_group(&conn, &facts, gid, false, None),
            });
        }

        if group.pins.len() > 1 {
            for gp in &group.pins {
                if final_types.get(gp) != Some(&PinElectricalType::NoConnect) {
                    continue;
                }
                let lbl = pin_display.get(gp).map(String::as_str).unwrap_or("?");
                findings.push(ElectricalFinding {
                    rule_id: "ERC-004".into(),
                    severity: ErcSeverity::Error,
                    message: format!("NoConnect pin {lbl} is wired to net '{net_name}'"),
                    fix_hint: "Remove the wire or NoConnect flag.".into(),
                    target: net_target_for_group(&conn, &facts, gid, true, None),
                });
            }
        }
    }

    // Supply pins per group, excluding power connectors (they supply rather
    // than consume) and ground groups.
    let mut supply_groups: BTreeMap<usize, Vec<(String, usize)>> = BTreeMap::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if connectors.contains(&(sheet.sheet_id.clone(), comp.id)) {
                continue;
            }
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                if let Some(fact) = facts.get(&gp) {
                    if fact.supply && !fact.is_no_connect {
                        if let Some(&gid) = conn.pin_group.get(&gp) {
                            let group = &conn.groups[gid];
                            if !group.is_ground && (group.pins.len() > 1 || group.has_port) {
                                supply_groups
                                    .entry(gid)
                                    .or_default()
                                    .push((sheet.sheet_id.clone(), comp.id));
                            }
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
    let mut sources: HashMap<usize, HashSet<Option<(String, usize)>>> = HashMap::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let Some(fact) = facts.get(&gp) else {
                    continue;
                };
                if fact.ptype == PinElectricalType::PowerOut && !fact.is_no_connect {
                    if let Some(&gid) = conn.pin_group.get(&gp) {
                        if !conn.groups[gid].is_ground {
                            sources
                                .entry(gid)
                                .or_default()
                                .insert(Some((sheet.sheet_id.clone(), comp.id)));
                        }
                    }
                }
            }
            if connectors.contains(&(sheet.sheet_id.clone(), comp.id)) {
                for pin in comp.pins() {
                    let gp = ProjectPin::new(
                        &sheet.sheet_id,
                        PinAddress {
                            component_id: comp.id,
                            pin_id: pin.pin_id,
                        },
                    );
                    let Some(fact) = facts.get(&gp) else {
                        continue;
                    };
                    let upper = base_pin_name(&pin.name).trim().to_ascii_uppercase();
                    if fact.is_no_connect || is_custom_ground_pin(&upper) {
                        continue;
                    }
                    if let Some(&gid) = conn.pin_group.get(&gp) {
                        if !conn.groups[gid].is_ground {
                            sources.entry(gid).or_default().insert(None);
                        }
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

    let powered_by_other = |gid: usize, sheet_id: &str, comp_id: usize| -> bool {
        sources
            .get(&gid)
            .map(|owners| {
                owners.iter().any(|owner| match owner {
                    None => true,
                    Some((owner_sheet, owner_id)) => {
                        owner_sheet != sheet_id || *owner_id != comp_id
                    }
                })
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
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if connectors.contains(&(sheet.sheet_id.clone(), comp.id)) {
                continue;
            }
            let mut supply_pin_names = Vec::new();
            let mut powered = false;
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let Some(fact) = facts.get(&gp) else {
                    continue;
                };
                if !fact.supply || fact.is_no_connect {
                    continue;
                }
                supply_pin_names.push(base_pin_name(&pin.name).to_string());
                if let Some(&gid) = conn.pin_group.get(&gp) {
                    if powered_by_other(gid, &sheet.sheet_id, comp.id) {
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
                        component_message_ref(&sheet.sheet_id, comp),
                        supply_pin_names.join(", ")
                    ),
                    fix_hint: "Connect a supply pin to a regulator output, power connector, voltage source, or power rail symbol.".into(),
                    target: FindingTarget::Component {
                        sheet_id: sheet.sheet_id.clone(),
                        component_id: comp.id,
                        ref_des: comp.ref_des.clone(),
                    },
                });
            }
        }
    }

    // ERC-003: Unconnected required pin.
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let Some(fact) = facts.get(&gp) else {
                    continue;
                };
                if !fact.required || fact.is_no_connect {
                    continue;
                }
                let Some(&gid) = conn.pin_group.get(&gp) else {
                    continue;
                };
                let connected = conn.groups[gid].pins.len() > 1 || conn.groups[gid].has_port;
                if !connected {
                    findings.push(ElectricalFinding {
                        rule_id: "ERC-003".into(),
                        severity: ErcSeverity::Error,
                        message: format!(
                            "Required pin {}:{} on {} is unconnected",
                            comp.ref_des,
                            base_pin_name(&pin.name),
                            component_message_ref(&sheet.sheet_id, comp)
                        ),
                        fix_hint: "Connect required power, ground, and regulator pins, or mark intentionally unused pins as NoConnect.".into(),
                        target: FindingTarget::Component {
                            sheet_id: sheet.sheet_id.clone(),
                            component_id: comp.id,
                            ref_des: comp.ref_des.clone(),
                        },
                    });
                }
            }
        }
    }

    // ERC-005: Unused MCU I/O (warning, one finding per MCU).
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if comp.kind != ComponentKind::Microcontroller {
                continue;
            }
            let mut unused = Vec::new();
            for pin in comp.pins() {
                let gp = ProjectPin::new(
                    &sheet.sheet_id,
                    PinAddress {
                        component_id: comp.id,
                        pin_id: pin.pin_id,
                    },
                );
                let Some(fact) = facts.get(&gp) else {
                    continue;
                };
                if !fact.mcu_io || fact.is_no_connect {
                    continue;
                }
                let Some(&gid) = conn.pin_group.get(&gp) else {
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
                        component_message_ref(&sheet.sheet_id, comp),
                        unused.len(),
                        unused.join(", ")
                    ),
                    fix_hint: "Mark unused MCU pins as NoConnect (NC) or connect them to their intended circuit.".into(),
                    target: FindingTarget::Component {
                        sheet_id: sheet.sheet_id.clone(),
                        component_id: comp.id,
                        ref_des: comp.ref_des.clone(),
                    },
                });
            }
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

    // ERC-007: Duplicate reference designator (project-wide across sheets).
    let mut refs: BTreeMap<String, Vec<(String, usize, String)>> = BTreeMap::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            let name = comp.ref_des.trim();
            if name.is_empty() {
                continue;
            }
            refs.entry(name.to_ascii_lowercase()).or_default().push((
                sheet.sheet_id.clone(),
                comp.id,
                comp.ref_des.clone(),
            ));
        }
    }
    for items in refs.values() {
        if items.len() > 1 {
            let (first_sheet, first_id, first_name) = items[0].clone();
            let ids: Vec<String> = items
                .iter()
                .map(|(sheet_id, id, _)| format!("{sheet_id}#{id}"))
                .collect();
            findings.push(ElectricalFinding {
                rule_id: "ERC-007".into(),
                severity: ErcSeverity::Error,
                message: format!(
                    "Duplicate reference designator '{}' used by {} components (sheet#id: {})",
                    first_name,
                    items.len(),
                    ids.join(", ")
                ),
                fix_hint: "Assign each component a unique reference designator before layout."
                    .into(),
                target: FindingTarget::Component {
                    sheet_id: first_sheet,
                    component_id: first_id,
                    ref_des: first_name,
                },
            });
        }
    }

    // ERC-008: Missing footprint.
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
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
                        component_message_ref(&sheet.sheet_id, comp),
                        comp.kind.display_name()
                    ),
                    fix_hint:
                        "Assign a PCB footprint to the component before transferring to layout."
                            .into(),
                    target: FindingTarget::Component {
                        sheet_id: sheet.sheet_id.clone(),
                        component_id: comp.id,
                        ref_des: comp.ref_des.clone(),
                    },
                });
            }
        }
    }

    // ERC-009: Missing decoupling (warning). Count capacitors between each
    // supply net and ground against the number of supply pins on that net.
    // Cross-sheet connectivity means a decoupling capacitor on another sheet
    // connected to the same supply/ground nets counts.
    let mut capacitor_links: Vec<(usize, usize)> = Vec::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if comp.kind != ComponentKind::Capacitor {
                continue;
            }
            let pins = comp.pins();
            if pins.len() < 2 {
                continue;
            }
            let a = ProjectPin::new(
                &sheet.sheet_id,
                PinAddress {
                    component_id: comp.id,
                    pin_id: pins[0].pin_id,
                },
            );
            let b = ProjectPin::new(
                &sheet.sheet_id,
                PinAddress {
                    component_id: comp.id,
                    pin_id: pins[1].pin_id,
                },
            );
            if facts.get(&a).map(|f| f.is_no_connect).unwrap_or(false)
                || facts.get(&b).map(|f| f.is_no_connect).unwrap_or(false)
            {
                continue;
            }
            if let (Some(&ga), Some(&gb)) = (conn.pin_group.get(&a), conn.pin_group.get(&b)) {
                capacitor_links.push((ga, gb));
            }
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
            let (anchor_sheet, anchor_id) = supply_components
                .first()
                .map(|(sheet_id, comp_id)| (Some(sheet_id.clone()), Some(*comp_id)))
                .unwrap_or((None, None));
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
                    sheet_id: anchor_sheet,
                    net_name: group.net_name.clone(),
                    component_id: anchor_id,
                },
            });
        }
    }

    // ERC-010: Missing pull-up (warning) for I2C/open-drain/open-emitter nets.
    let mut resistor_links: Vec<(usize, usize)> = Vec::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            if comp.kind != ComponentKind::Resistor {
                continue;
            }
            let pins = comp.pins();
            if pins.len() < 2 {
                continue;
            }
            let a = ProjectPin::new(
                &sheet.sheet_id,
                PinAddress {
                    component_id: comp.id,
                    pin_id: pins[0].pin_id,
                },
            );
            let b = ProjectPin::new(
                &sheet.sheet_id,
                PinAddress {
                    component_id: comp.id,
                    pin_id: pins[1].pin_id,
                },
            );
            if facts.get(&a).map(|f| f.is_no_connect).unwrap_or(false)
                || facts.get(&b).map(|f| f.is_no_connect).unwrap_or(false)
            {
                continue;
            }
            if let (Some(&ga), Some(&gb)) = (conn.pin_group.get(&a), conn.pin_group.get(&b)) {
                resistor_links.push((ga, gb));
            }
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
            needs_pullup = group.pins.iter().any(|gp| {
                facts
                    .get(gp)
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
                .find(|gp| {
                    facts
                        .get(*gp)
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
                .or_else(|| group.pins.first());
            let (anchor_sheet, anchor_id) = anchor
                .map(|gp| (Some(gp.sheet_id.clone()), Some(gp.addr.component_id)))
                .unwrap_or((None, None));
            findings.push(ElectricalFinding {
                rule_id: "ERC-010".into(),
                severity: ErcSeverity::Warning,
                message: format!(
                    "Net '{}' needs a pull-up resistor to a supply rail (I2C/open-drain)",
                    display_net_name(group)
                ),
                fix_hint: "Add a pull-up resistor from the I2C/open-drain net to the supply rail (for example 4.7k to 3V3).".into(),
                target: FindingTarget::Net {
                    sheet_id: anchor_sheet,
                    net_name: group.net_name.clone(),
                    component_id: anchor_id,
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
    use crate::schematic::{NetLabelScope, PortDirection};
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
    fn multi_sheet_erc_keeps_same_component_id_distinct_and_targets_owning_sheet() {
        let mut sheet_a = SchematicDocument::new("Main");
        add_ground(&mut sheet_a);
        let comp_a = sheet_a.add_component(ComponentKind::Resistor, 0.0, 0.0);
        comp_mut(&mut sheet_a, comp_a).ref_des = "R1".into();

        let mut sheet_b = SchematicDocument::new("Power");
        add_ground(&mut sheet_b);
        let comp_b = sheet_b.add_component(ComponentKind::Resistor, 0.0, 0.0);
        comp_mut(&mut sheet_b, comp_b).ref_des = "R1".into();
        assert_eq!(comp_a, comp_b, "both sheets start component IDs at 0");

        let mut multi = MultiSheetSchematic::new();
        multi.add_sheet("sheet_a", "Main", sheet_a);
        multi.add_sheet("sheet_b", "Power", sheet_b);

        let report = run_project_electrical_rules_default(&multi, None);

        let duplicates = report.findings_for_rule("ERC-007");
        assert!(
            duplicates.iter().any(|f| f.target
                == FindingTarget::Component {
                    sheet_id: "sheet_a".into(),
                    component_id: comp_a,
                    ref_des: "R1".into(),
                }),
            "{:?}",
            report.findings
        );
        let r1_duplicate = duplicates
            .iter()
            .find(|f| {
                f.target
                    == FindingTarget::Component {
                        sheet_id: "sheet_a".into(),
                        component_id: comp_a,
                        ref_des: "R1".into(),
                    }
            })
            .expect("R1 duplicate finding");
        assert_eq!(r1_duplicate.severity, ErcSeverity::Error);
        assert!(r1_duplicate.message.contains(&format!("sheet_a#{comp_a}")));
        assert!(r1_duplicate.message.contains(&format!("sheet_b#{comp_b}")));

        let footprints = report.findings_for_rule("ERC-008");
        assert_eq!(footprints.len(), 2, "{:?}", report.findings);
        let targets: Vec<&FindingTarget> = footprints.iter().map(|f| &f.target).collect();
        let expected_a = FindingTarget::Component {
            sheet_id: "sheet_a".into(),
            component_id: comp_a,
            ref_des: "R1".into(),
        };
        let expected_b = FindingTarget::Component {
            sheet_id: "sheet_b".into(),
            component_id: comp_b,
            ref_des: "R1".into(),
        };
        assert!(targets.contains(&&expected_a), "{:?}", targets);
        assert!(targets.contains(&&expected_b), "{:?}", targets);
        assert!(footprints.iter().all(|f| f.target.sheet_id().is_some()));

        assert_eq!(
            report,
            run_project_electrical_rules_default(&multi, None),
            "multi-sheet ERC must be deterministic"
        );
    }

    fn output_sheet_with_local_label(
        title: &str,
        ref_des: &str,
    ) -> (SchematicDocument, usize, usize) {
        let mut doc = SchematicDocument::new(title);
        add_ground(&mut doc);
        let comp = doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        comp_mut(&mut doc, comp).ref_des = ref_des.into();
        set_footprint(&mut doc, comp, "R_0603");
        let pin = pin_index(&doc, comp, "1");
        attach(&mut doc, comp, pin, "SIG");
        (doc, comp, pin)
    }

    fn output_overrides(
        sheet_a: (&str, usize, usize),
        sheet_b: (&str, usize, usize),
    ) -> HashMap<(String, PinAddress), PinElectricalType> {
        let mut overrides = HashMap::new();
        overrides.insert(
            (sheet_a.0.to_string(), addr(sheet_a.1, sheet_a.2)),
            PinElectricalType::Output,
        );
        overrides.insert(
            (sheet_b.0.to_string(), addr(sheet_b.1, sheet_b.2)),
            PinElectricalType::Output,
        );
        overrides
    }

    #[test]
    fn multi_sheet_local_labels_stay_isolated_while_global_labels_connect() {
        let (sheet_a, comp_a, pin_a) = output_sheet_with_local_label("Main", "R1");
        let (sheet_b, comp_b, pin_b) = output_sheet_with_local_label("Power", "R2");
        let overrides = output_overrides(("sheet_a", comp_a, pin_a), ("sheet_b", comp_b, pin_b));

        let mut multi = MultiSheetSchematic::new();
        multi.add_sheet("sheet_a", "Main", sheet_a);
        multi.add_sheet("sheet_b", "Power", sheet_b);

        let local = run_project_electrical_rules(&multi, None, &overrides);
        assert!(
            local.findings_for_rule("ERC-001").is_empty(),
            "sheet-local labels with the same text must stay isolated: {:?}",
            local.findings
        );

        for sheet in &mut multi.sheets {
            for label in &mut sheet.doc.net_labels {
                if label.text == "SIG" {
                    label.scope = NetLabelScope::Global;
                }
            }
        }
        let global = run_project_electrical_rules(&multi, None, &overrides);
        let conflicts = global.findings_for_rule("ERC-001");
        assert_eq!(conflicts.len(), 1, "{:?}", global.findings);
        assert_eq!(conflicts[0].severity, ErcSeverity::Error);
        assert_eq!(
            conflicts[0].target,
            FindingTarget::Net {
                sheet_id: Some("sheet_a".into()),
                net_name: "SIG".into(),
                component_id: Some(comp_a),
            }
        );
    }

    #[test]
    fn multi_sheet_hierarchical_ports_connect_by_name_across_sheets() {
        let mut sheet_a = SchematicDocument::new("Main");
        add_ground(&mut sheet_a);
        let comp_a = sheet_a.add_component(ComponentKind::Resistor, 0.0, 0.0);
        comp_mut(&mut sheet_a, comp_a).ref_des = "R1".into();
        set_footprint(&mut sheet_a, comp_a, "R_0603");
        let pin_a = pin_index(&sheet_a, comp_a, "1");
        sheet_a.add_port(
            "BUS_SIG",
            PortDirection::Output,
            0.0,
            0.0,
            Some(addr(comp_a, pin_a)),
        );

        let mut sheet_b = SchematicDocument::new("Power");
        add_ground(&mut sheet_b);
        let comp_b = sheet_b.add_component(ComponentKind::Resistor, 0.0, 0.0);
        comp_mut(&mut sheet_b, comp_b).ref_des = "R2".into();
        set_footprint(&mut sheet_b, comp_b, "R_0603");
        let pin_b = pin_index(&sheet_b, comp_b, "1");
        sheet_b.add_port(
            "BUS_SIG",
            PortDirection::Input,
            0.0,
            0.0,
            Some(addr(comp_b, pin_b)),
        );

        let mut multi = MultiSheetSchematic::new();
        multi.add_sheet("sheet_a", "Main", sheet_a);
        multi.add_sheet("sheet_b", "Power", sheet_b);
        let overrides = output_overrides(("sheet_a", comp_a, pin_a), ("sheet_b", comp_b, pin_b));
        let report = run_project_electrical_rules(&multi, None, &overrides);
        let conflicts = report.findings_for_rule("ERC-001");
        assert_eq!(conflicts.len(), 1, "{:?}", report.findings);
        assert_eq!(
            conflicts[0].target,
            FindingTarget::Net {
                sheet_id: Some("sheet_a".into()),
                net_name: "BUS_SIG".into(),
                component_id: Some(comp_a),
            }
        );
        assert_eq!(report.findings_for_rule("ERC-006").len(), 0);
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

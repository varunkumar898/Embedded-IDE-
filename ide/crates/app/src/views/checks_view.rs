//! Checks & Traceability UI: electrical-rules results, clickable navigation to
//! schematic/PCB targets, revision-bound check-run status, and the per-frame
//! integration hook used by the app shell.

use crate::app::EmbeddedIdeApp;
use crate::theme::MatteBlackTheme;
use crate::views::requirements_view::{RequirementsUiState, RequirementsView};
use crate::views::simulation_view::SimulationViewState;
use core_pcb::{PadShape, PadType, PcbBoard, PcbFootprint};
use core_project::{
    build_report, CheckCatalog, CheckKind, CheckRef, CheckRunStatus, DanglingKind, DesignComponent,
    RequirementPlan, TraceabilityReport, TraceabilityState,
};
use core_simulation::components::{ComponentKind, ComponentProps, McuConfig, McuConfigTab};
use core_simulation::schematic::{
    AnalysisCommand, HierarchicalPort, MultiSheetSchematic, NetLabel, NetLabelScope, PinAddress,
    PortDirection, SchematicComponent, SchematicDocument, SchematicWire,
};
use core_simulation::{
    rule_title, run_project_electrical_rules_default, ElectricalRulesReport, FindingTarget,
};
use egui::{Color32, RichText};
use std::collections::hash_map::DefaultHasher;
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksTab {
    Erc,
    Traceability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionRequest {
    Component {
        sheet_id: String,
        component_id: usize,
    },
    Net {
        sheet_id: Option<String>,
        net_name: String,
        component_id: Option<usize>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct ChecksWindowResponse {
    pub run_erc: bool,
    pub selection: Option<SelectionRequest>,
}

#[derive(Debug, Clone)]
pub struct CachedDesign {
    pub revision: String,
    pub components: Vec<DesignComponent>,
}

#[derive(Debug, Clone)]
pub struct CachedTraceabilityReport {
    pub revision: String,
    pub plan: RequirementPlan,
    pub runs: BTreeMap<CheckRef, CheckRunStatus>,
    pub report: TraceabilityReport,
}

pub struct ChecksViewState {
    pub show_checks_window: bool,
    pub show_requirements_window: bool,
    pub active_tab: ChecksTab,
    pub catalog: CheckCatalog,
    pub traceability: TraceabilityState,
    pub erc_report: Option<ElectricalRulesReport>,
    pub erc_report_revision: Option<String>,
    pub last_design_revision: Option<String>,
    pub erc_message: Option<String>,
    pub requirements_ui: RequirementsUiState,
    pub cached_design: Option<CachedDesign>,
    pub cached_report: Option<CachedTraceabilityReport>,
}

impl Default for ChecksViewState {
    fn default() -> Self {
        Self {
            show_checks_window: false,
            show_requirements_window: false,
            active_tab: ChecksTab::Erc,
            catalog: CheckCatalog::builtin(),
            traceability: TraceabilityState::new(),
            erc_report: None,
            erc_report_revision: None,
            last_design_revision: None,
            erc_message: None,
            requirements_ui: RequirementsUiState::default(),
            cached_design: None,
            cached_report: None,
        }
    }
}

impl ChecksViewState {
    /// Drop cached design, traceability, and ERC state when another project
    /// opens. Open window preferences and the check catalog are kept.
    pub fn reset_for_project_change(&mut self) {
        self.traceability = TraceabilityState::new();
        self.erc_report = None;
        self.erc_report_revision = None;
        self.last_design_revision = None;
        self.erc_message = None;
        self.cached_design = None;
        self.cached_report = None;
        self.requirements_ui.selected_requirement = None;
        self.requirements_ui.status_message = None;
    }
}

/// Build the sheet-scoped design component snapshot used to resolve links.
pub fn design_components_for_project(multi: &MultiSheetSchematic) -> Vec<DesignComponent> {
    let mut components = Vec::new();
    for sheet in &multi.sheets {
        for comp in &sheet.doc.components {
            components.push(DesignComponent::new(
                sheet.sheet_id.clone(),
                sheet.title.clone(),
                comp.id,
                comp.ref_des.clone(),
                comp.kind.display_name(),
            ));
        }
    }
    components
}

/// Single-sheet convenience wrapper for callers that only hold a live editor
/// document. All checks integration uses `design_components_for_project`.
pub fn design_components(sim_state: &SimulationViewState) -> Vec<DesignComponent> {
    let mut multi = MultiSheetSchematic::new();
    multi.add_sheet(
        core_simulation::DEFAULT_SHEET_ID,
        &sim_state.schematic.title,
        sim_state.schematic.clone(),
    );
    design_components_for_project(&multi)
}

pub fn check_status_color(status: CheckRunStatus) -> Color32 {
    match status {
        CheckRunStatus::NotRun => MatteBlackTheme::TEXT_2,
        CheckRunStatus::Passed => MatteBlackTheme::OK_TEXT,
        CheckRunStatus::Failed => MatteBlackTheme::ERR_TEXT,
    }
}

fn short_revision(revision: Option<&str>) -> String {
    match revision {
        Some(rev) if rev.len() > 12 => format!("{}...", &rev[..12]),
        Some(rev) => rev.to_string(),
        None => "unknown".into(),
    }
}

fn target_selection(target: &FindingTarget) -> Option<SelectionRequest> {
    match target {
        FindingTarget::Component {
            sheet_id,
            component_id,
            ..
        } => Some(SelectionRequest::Component {
            sheet_id: sheet_id.clone(),
            component_id: *component_id,
        }),
        FindingTarget::Net {
            sheet_id,
            net_name,
            component_id,
        } => Some(SelectionRequest::Net {
            sheet_id: sheet_id.clone(),
            net_name: net_name.clone(),
            component_id: *component_id,
        }),
        FindingTarget::None => None,
    }
}

fn target_button_label(target: &FindingTarget, design: &[DesignComponent]) -> String {
    match target {
        FindingTarget::Component {
            sheet_id,
            component_id,
            ref_des,
        } => match design
            .iter()
            .find(|c| c.sheet_id == *sheet_id && c.component_id == *component_id)
        {
            Some(comp) => format!("Go to {} on {}", comp.label(), comp.sheet_label()),
            None => format!("Go to {ref_des} on sheet {sheet_id} (component {component_id})"),
        },
        FindingTarget::Net {
            sheet_id,
            net_name,
            component_id,
        } => {
            let comp = component_id.and_then(|id| {
                design.iter().find(|c| {
                    c.component_id == id
                        && sheet_id
                            .as_deref()
                            .map_or(true, |sheet| c.sheet_id == sheet)
                })
            });
            match comp {
                Some(comp) => format!("Go to net '{net_name}' on {}", comp.qualified_label()),
                None => match sheet_id {
                    Some(sheet) => format!("Go to net '{net_name}' on sheet {sheet}"),
                    None => format!("Go to net '{net_name}'"),
                },
            }
        }
        FindingTarget::None => String::new(),
    }
}

fn component_link_label(comp: &DesignComponent) -> String {
    format!("{} [{}#{}]", comp.label(), comp.sheet_id, comp.component_id)
}

// ---------------------------------------------------------------------------
// Deterministic lightweight structural design revision hash
// ---------------------------------------------------------------------------

struct DesignHasher {
    inner: DefaultHasher,
}

impl DesignHasher {
    fn new() -> Self {
        Self {
            inner: DefaultHasher::new(),
        }
    }

    fn finish(self) -> u64 {
        self.inner.finish()
    }

    fn tag(&mut self, value: u64) {
        value.hash(&mut self.inner);
    }

    fn u32(&mut self, value: u32) {
        value.hash(&mut self.inner);
    }

    fn usize(&mut self, value: usize) {
        value.hash(&mut self.inner);
    }

    fn bool(&mut self, value: bool) {
        value.hash(&mut self.inner);
    }

    fn str(&mut self, value: &str) {
        value.hash(&mut self.inner);
    }

    fn opt_str(&mut self, value: &Option<String>) {
        match value {
            Some(text) => {
                self.bool(true);
                self.str(text);
            }
            None => self.bool(false),
        }
    }

    fn f32(&mut self, value: f32) {
        self.u32(value.to_bits());
    }

    fn f64(&mut self, value: f64) {
        self.u64(value.to_bits());
    }

    fn u64(&mut self, value: u64) {
        value.hash(&mut self.inner);
    }

    fn opt_f64(&mut self, value: Option<f64>) {
        match value {
            Some(v) => {
                self.bool(true);
                self.f64(v);
            }
            None => self.bool(false),
        }
    }
}

fn hash_pin(h: &mut DesignHasher, pin: &PinAddress) {
    h.usize(pin.component_id);
    h.usize(pin.pin_id);
}

fn hash_opt_pin(h: &mut DesignHasher, pin: &Option<PinAddress>) {
    match pin {
        Some(p) => {
            h.bool(true);
            hash_pin(h, p);
        }
        None => h.bool(false),
    }
}

fn hash_kind(h: &mut DesignHasher, kind: &ComponentKind) {
    match kind {
        ComponentKind::Resistor => h.tag(0),
        ComponentKind::Capacitor => h.tag(1),
        ComponentKind::Inductor => h.tag(2),
        ComponentKind::Diode => h.tag(3),
        ComponentKind::VoltageSource => h.tag(4),
        ComponentKind::CurrentSource => h.tag(5),
        ComponentKind::CurrentProbe => h.tag(6),
        ComponentKind::OpAmp => h.tag(7),
        ComponentKind::VoltageRegulator => h.tag(8),
        ComponentKind::Bjt => h.tag(9),
        ComponentKind::Mosfet => h.tag(10),
        ComponentKind::DcMotor => h.tag(11),
        ComponentKind::Ground => h.tag(12),
        ComponentKind::Microcontroller => h.tag(13),
        ComponentKind::Custom(name) => {
            h.tag(14);
            h.str(name);
        }
    }
}

fn hash_analysis(h: &mut DesignHasher, analysis: &AnalysisCommand) {
    match analysis {
        AnalysisCommand::OperatingPoint => h.tag(0),
        AnalysisCommand::Transient {
            step,
            stop,
            start,
            uic,
        } => {
            h.tag(1);
            h.str(step);
            h.str(stop);
            h.opt_str(start);
            h.bool(*uic);
        }
        AnalysisCommand::AcSweep {
            variation,
            points,
            start_freq,
            stop_freq,
        } => {
            h.tag(2);
            h.str(variation);
            h.usize(*points);
            h.str(start_freq);
            h.str(stop_freq);
        }
        AnalysisCommand::DcSweep {
            source,
            start,
            stop,
            step,
        } => {
            h.tag(3);
            h.str(source);
            h.str(start);
            h.str(stop);
            h.str(step);
        }
        AnalysisCommand::Noise {
            output_node,
            input_source,
            variation,
            points,
            start_freq,
            stop_freq,
        } => {
            h.tag(4);
            h.str(output_node);
            h.str(input_source);
            h.str(variation);
            h.usize(*points);
            h.str(start_freq);
            h.str(stop_freq);
        }
        AnalysisCommand::TransferFunction {
            output_node,
            input_source,
        } => {
            h.tag(5);
            h.str(output_node);
            h.str(input_source);
        }
        AnalysisCommand::Fourier {
            fund_freq,
            output_node,
            tran_step,
            tran_stop,
        } => {
            h.tag(6);
            h.str(fund_freq);
            h.str(output_node);
            h.str(tran_step);
            h.str(tran_stop);
        }
        AnalysisCommand::Measure {
            tran_step,
            tran_stop,
            expr,
        } => {
            h.tag(7);
            h.str(tran_step);
            h.str(tran_stop);
            h.str(expr);
        }
        AnalysisCommand::TempSweep { temps_c } => {
            h.tag(8);
            h.usize(temps_c.len());
            for temp in temps_c {
                h.f64(*temp);
            }
        }
    }
}

fn hash_mcu_config(h: &mut DesignHasher, cfg: &McuConfig) {
    h.str(&cfg.family_name);
    h.str(&cfg.part_number);
    let mut pins: Vec<&String> = cfg.pin_assignments.keys().collect();
    pins.sort();
    h.usize(pins.len());
    for pin in pins {
        h.str(pin);
        h.str(&cfg.pin_assignments[pin]);
    }
    let mut roles: Vec<&usize> = cfg.pin_roles.keys().collect();
    roles.sort();
    h.usize(roles.len());
    for pin in roles {
        h.usize(*pin);
        cfg.pin_roles[pin].hash(&mut h.inner);
    }
    h.bool(cfg.clock_source_is_hse);
    h.u32(cfg.pll_m);
    h.u32(cfg.pll_n);
    h.u32(cfg.pll_p);
    h.u32(cfg.ahb_prescaler);
    h.u32(cfg.apb1_prescaler);
    h.u32(cfg.apb2_prescaler);
    h.u32(cfg.usart_baud);
    h.u32(cfg.spi_freq_hz);
    h.u32(cfg.i2c_freq_hz);
    h.u32(cfg.pwm_freq_hz);
    h.f32(cfg.pwm_duty_pct);
    h.tag(match cfg.active_tab {
        McuConfigTab::Pins => 0,
        McuConfigTab::Clock => 1,
        McuConfigTab::Peripherals => 2,
    });
    h.opt_str(&cfg.conflict_message);
}

fn hash_props(h: &mut DesignHasher, props: &ComponentProps) {
    h.str(&props.value_str);
    h.opt_str(&props.secondary_param);
    match &props.diode_model {
        Some(model) => {
            h.bool(true);
            model.hash(&mut h.inner);
        }
        None => h.bool(false),
    }
    match &props.bjt_model {
        Some(model) => {
            h.bool(true);
            model.hash(&mut h.inner);
        }
        None => h.bool(false),
    }
    match &props.source_waveform {
        Some(waveform) => {
            h.bool(true);
            match waveform {
                core_simulation::components::VoltageSourceWaveform::Dc { voltage } => {
                    h.tag(0);
                    h.str(voltage);
                }
                core_simulation::components::VoltageSourceWaveform::Ac {
                    amplitude,
                    frequency,
                    phase,
                } => {
                    h.tag(1);
                    h.str(amplitude);
                    h.str(frequency);
                    h.str(phase);
                }
                core_simulation::components::VoltageSourceWaveform::Pulse {
                    v_initial,
                    v_pulsed,
                    delay,
                    rise_time,
                    fall_time,
                    pulse_width,
                    period,
                } => {
                    h.tag(2);
                    h.str(v_initial);
                    h.str(v_pulsed);
                    h.str(delay);
                    h.str(rise_time);
                    h.str(fall_time);
                    h.str(pulse_width);
                    h.str(period);
                }
                core_simulation::components::VoltageSourceWaveform::Sine {
                    offset,
                    amplitude,
                    frequency,
                } => {
                    h.tag(3);
                    h.str(offset);
                    h.str(amplitude);
                    h.str(frequency);
                }
            }
        }
        None => h.bool(false),
    }
    h.opt_str(&props.esr_str);
    h.opt_str(&props.r_series_str);
    match &props.motor_params {
        Some(params) => {
            h.bool(true);
            h.str(&params.r_armature);
            h.str(&params.l_armature);
            h.str(&params.k_emf);
            h.str(&params.inertia);
            h.str(&params.damping);
        }
        None => h.bool(false),
    }
    match &props.mcu_config {
        Some(cfg) => {
            h.bool(true);
            hash_mcu_config(h, cfg);
        }
        None => h.bool(false),
    }
    h.opt_f64(props.current_probe_readout);
    h.opt_str(&props.footprint_name);
    h.opt_str(&props.unified_id);
}

fn hash_component(h: &mut DesignHasher, comp: &SchematicComponent) {
    h.usize(comp.id);
    h.str(&comp.ref_des);
    hash_kind(h, &comp.kind);
    hash_props(h, &comp.props);
    h.f32(comp.pos_x);
    h.f32(comp.pos_y);
    comp.rotation_deg.hash(&mut h.inner);
    h.bool(comp.flipped_h);
    h.bool(comp.flipped_v);
    h.f32(comp.ref_offset.0);
    h.f32(comp.ref_offset.1);
    h.f32(comp.val_offset.0);
    h.f32(comp.val_offset.1);
}

fn hash_wire(h: &mut DesignHasher, wire: &SchematicWire) {
    h.usize(wire.id);
    hash_pin(h, &wire.from);
    hash_pin(h, &wire.to);
    h.usize(wire.waypoints.len());
    for (x, y) in &wire.waypoints {
        h.f32(*x);
        h.f32(*y);
    }
}

fn hash_label_scope(h: &mut DesignHasher, scope: NetLabelScope) {
    h.tag(match scope {
        NetLabelScope::Local => 0,
        NetLabelScope::Global => 1,
        NetLabelScope::Hierarchical => 2,
    });
}

fn hash_net_label(h: &mut DesignHasher, label: &NetLabel) {
    h.usize(label.id);
    h.str(&label.text);
    h.f32(label.pos_x);
    h.f32(label.pos_y);
    hash_opt_pin(h, &label.attached_pin);
    hash_label_scope(h, label.scope);
}

fn hash_port(h: &mut DesignHasher, port: &HierarchicalPort) {
    h.usize(port.id);
    h.str(&port.name);
    h.tag(match port.direction {
        PortDirection::Input => 0,
        PortDirection::Output => 1,
        PortDirection::Bidirectional => 2,
        PortDirection::Power => 3,
    });
    h.f32(port.pos_x);
    h.f32(port.pos_y);
    hash_opt_pin(h, &port.attached_pin);
}

fn hash_document(h: &mut DesignHasher, doc: &SchematicDocument) {
    h.str(&doc.title);
    h.usize(doc.components.len());
    for comp in &doc.components {
        hash_component(h, comp);
    }
    h.usize(doc.wires.len());
    for wire in &doc.wires {
        hash_wire(h, wire);
    }
    h.usize(doc.net_labels.len());
    for label in &doc.net_labels {
        hash_net_label(h, label);
    }
    h.usize(doc.ports.len());
    for port in &doc.ports {
        hash_port(h, port);
    }
    h.usize(doc.next_id);
    hash_analysis(h, &doc.analysis);
    h.f64(doc.ambient_temp_c);
    h.f64(doc.supply_ripple_mv);
    h.f64(doc.external_light_lux);
}

fn hash_multi_sheet(h: &mut DesignHasher, multi: &MultiSheetSchematic) {
    h.usize(multi.sheets.len());
    for sheet in &multi.sheets {
        h.str(&sheet.sheet_id);
        h.str(&sheet.title);
        hash_document(h, &sheet.doc);
    }
}

fn hash_pcb_pad(h: &mut DesignHasher, pad: &core_pcb::PcbPad) {
    h.str(&pad.number);
    h.str(&pad.name);
    h.f64(pad.offset_x);
    h.f64(pad.offset_y);
    match pad.shape {
        PadShape::Rect { width, height } => {
            h.tag(0);
            h.f64(width);
            h.f64(height);
        }
        PadShape::Circle { diameter } => {
            h.tag(1);
            h.f64(diameter);
        }
        PadShape::Oval { width, height } => {
            h.tag(2);
            h.f64(width);
            h.f64(height);
        }
    }
    match pad.pad_type {
        PadType::Smd => h.tag(0),
        PadType::ThroughHole { drill_diameter } => {
            h.tag(1);
            h.f64(drill_diameter);
        }
    }
    pad.layer.hash(&mut h.inner);
    h.opt_str(&pad.net);
    h.opt_str(&pad.pin_role);
}

fn hash_pcb_footprint(h: &mut DesignHasher, fp: &PcbFootprint) {
    h.usize(fp.id);
    h.str(&fp.ref_des);
    h.str(&fp.value);
    h.str(&fp.package_name);
    h.f64(fp.pos_x);
    h.f64(fp.pos_y);
    h.f64(fp.rotation_deg);
    h.bool(fp.is_bottom);
    h.usize(fp.pads.len());
    for pad in &fp.pads {
        hash_pcb_pad(h, pad);
    }
    h.usize(fp.courtyard.len());
    for (x, y) in &fp.courtyard {
        h.f64(*x);
        h.f64(*y);
    }
    h.usize(fp.silkscreen_lines.len());
    for ((x1, y1), (x2, y2)) in &fp.silkscreen_lines {
        h.f64(*x1);
        h.f64(*y1);
        h.f64(*x2);
        h.f64(*y2);
    }
}

fn hash_board(h: &mut DesignHasher, board: &PcbBoard) {
    h.f64(board.outline.width);
    h.f64(board.outline.height);
    h.f64(board.outline.corner_radius);

    h.usize(board.footprints.len());
    for fp in &board.footprints {
        hash_pcb_footprint(h, fp);
    }

    h.usize(board.traces.len());
    for trace in &board.traces {
        h.usize(trace.id);
        h.str(&trace.net);
        trace.layer.hash(&mut h.inner);
        h.f64(trace.start.x);
        h.f64(trace.start.y);
        h.f64(trace.end.x);
        h.f64(trace.end.y);
        h.f64(trace.width);
    }

    h.usize(board.vias.len());
    for via in &board.vias {
        h.usize(via.id);
        h.str(&via.net);
        h.f64(via.pos.x);
        h.f64(via.pos.y);
        h.f64(via.drill_diameter);
        h.f64(via.pad_diameter);
        via.start_layer.hash(&mut h.inner);
        via.end_layer.hash(&mut h.inner);
    }

    let mut class_keys: Vec<&String> = board.net_classes.keys().collect();
    class_keys.sort();
    h.usize(class_keys.len());
    for key in class_keys {
        h.str(key);
        let class = &board.net_classes[key];
        h.str(&class.name);
        h.f64(class.trace_width);
        h.f64(class.clearance);
        h.f64(class.via_drill);
        h.f64(class.via_diameter);
    }

    let mut assignment_keys: Vec<&String> = board.net_class_assignments.keys().collect();
    assignment_keys.sort();
    h.usize(assignment_keys.len());
    for key in assignment_keys {
        h.str(key);
        h.str(&board.net_class_assignments[key]);
    }

    h.usize(board.ratsnest.len());
    for conn in &board.ratsnest {
        h.str(&conn.net);
        h.str(&conn.from_comp);
        h.str(&conn.from_pad);
        h.f64(conn.from_pos.x);
        h.f64(conn.from_pos.y);
        h.str(&conn.to_comp);
        h.str(&conn.to_pad);
        h.f64(conn.to_pos.x);
        h.f64(conn.to_pos.y);
        h.bool(conn.is_routed);
    }

    let vis = &board.layer_visibility;
    for value in [
        vis.top_copper,
        vis.inner_copper_1,
        vis.inner_copper_2,
        vis.inner_copper_3,
        vis.inner_copper_4,
        vis.bottom_copper,
        vis.top_silkscreen,
        vis.bottom_silkscreen,
        vis.top_soldermask,
        vis.bottom_soldermask,
        vis.top_paste,
        vis.bottom_paste,
        vis.top_courtyard,
        vis.bottom_courtyard,
        vis.top_fab,
        vis.bottom_fab,
        vis.edge_cuts,
    ] {
        h.bool(value);
    }
    board.active_layer.hash(&mut h.inner);

    h.str(&board.stackup.name);
    h.usize(board.stackup.copper_layers);
    h.f64(board.stackup.total_thickness_mm);
    h.usize(board.stackup.layers.len());
    for layer in &board.stackup.layers {
        h.str(&layer.name);
        h.tag(match layer.kind {
            core_pcb::StackupItemKind::Silkscreen => 0,
            core_pcb::StackupItemKind::Soldermask => 1,
            core_pcb::StackupItemKind::CopperSignal => 2,
            core_pcb::StackupItemKind::CopperPlane => 3,
            core_pcb::StackupItemKind::DielectricPrepreg => 4,
            core_pcb::StackupItemKind::DielectricCore => 5,
        });
        match layer.pcb_layer {
            Some(pcb_layer) => {
                h.bool(true);
                pcb_layer.hash(&mut h.inner);
            }
            None => h.bool(false),
        }
        h.f64(layer.thickness_mm);
        h.opt_f64(layer.dielectric_constant);
        h.str(&layer.material);
    }
    h.f64(board.grid_step);
    h.bool(board.snap_to_grid);
    h.usize(board.next_id);
}

/// Deterministic structural revision over every schematic sheet and the board.
pub fn design_revision_hash(multi: &MultiSheetSchematic, board: &PcbBoard) -> String {
    let mut hasher = DesignHasher::new();
    hash_multi_sheet(&mut hasher, multi);
    hash_board(&mut hasher, board);
    format!("{:016x}", hasher.finish())
}

fn project_mcu_config(multi: &MultiSheetSchematic) -> Option<McuConfig> {
    multi
        .sheets
        .iter()
        .flat_map(|sheet| sheet.doc.components.iter())
        .find(|comp| comp.kind == ComponentKind::Microcontroller)
        .and_then(|comp| comp.props.mcu_config.clone())
}

pub struct ChecksView;

impl ChecksView {
    /// Render the floating Checks & Traceability window. Returns user actions
    /// for the integration hook to execute after rendering.
    pub fn render_window(
        ctx: &egui::Context,
        workspace: &mut ChecksViewState,
        design: &[DesignComponent],
        report: &TraceabilityReport,
    ) -> ChecksWindowResponse {
        let mut response = ChecksWindowResponse::default();
        if !workspace.show_checks_window {
            return response;
        }
        let mut open = workspace.show_checks_window;
        egui::Window::new("Checks & Traceability")
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size(egui::vec2(760.0, 560.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut workspace.active_tab, ChecksTab::Erc, "ERC Results");
                    ui.selectable_value(
                        &mut workspace.active_tab,
                        ChecksTab::Traceability,
                        "Traceability",
                    );
                    ui.separator();
                    if ui
                        .button("Run ERC")
                        .on_hover_text("Evaluate all electrical rules across every schematic sheet")
                        .clicked()
                    {
                        response.run_erc = true;
                    }
                    if ui.button("Requirements...").clicked() {
                        workspace.show_requirements_window = true;
                    }
                    ui.separator();
                    ui.small(format!(
                        "Design revision: {}",
                        short_revision(workspace.last_design_revision.as_deref())
                    ));
                });
                if let Some(message) = &workspace.erc_message {
                    ui.small(message);
                }
                ui.separator();
                match workspace.active_tab {
                    ChecksTab::Erc => {
                        Self::render_erc_tab(ui, workspace, design, report, &mut response);
                    }
                    ChecksTab::Traceability => {
                        Self::render_traceability_tab(ui, workspace, report, &mut response);
                    }
                }
            });
        workspace.show_checks_window = open;
        response
    }

    fn render_erc_tab(
        ui: &mut egui::Ui,
        workspace: &ChecksViewState,
        design: &[DesignComponent],
        _report: &TraceabilityReport,
        response: &mut ChecksWindowResponse,
    ) {
        let Some(erc) = workspace.erc_report.as_ref() else {
            ui.add_space(8.0);
            ui.label("No electrical-rules report has been run for this design yet.");
            ui.small("Click Run ERC (or the ERC toolbar button) to evaluate all schematic sheets.");
            return;
        };
        let stale =
            workspace.erc_report_revision.as_deref() != workspace.last_design_revision.as_deref();
        if stale {
            ui.colored_label(
                MatteBlackTheme::WARN_TEXT,
                "Stale report: the design changed since this ERC run. Run ERC again to refresh.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            let error_color = if erc.error_count() > 0 {
                MatteBlackTheme::ERR_TEXT
            } else {
                MatteBlackTheme::OK_TEXT
            };
            ui.colored_label(error_color, format!("{} error(s)", erc.error_count()));
            ui.colored_label(
                MatteBlackTheme::WARN_TEXT,
                format!("{} warning(s)", erc.warning_count()),
            );
            ui.separator();
            ui.small(format!("{} rule(s) evaluated", erc.rules_evaluated.len()));
        });
        ui.add_space(4.0);

        // Compact rule status board.
        egui::CollapsingHeader::new("Rule status")
            .default_open(true)
            .show(ui, |ui| {
                for (rule_id, passed) in erc.rule_outcomes() {
                    let count = erc.findings_for_rule(&rule_id).len();
                    ui.horizontal(|ui| {
                        ui.monospace(&rule_id);
                        ui.label(rule_title(&rule_id));
                        if passed {
                            ui.colored_label(MatteBlackTheme::OK_TEXT, "passed");
                        } else {
                            ui.colored_label(
                                MatteBlackTheme::ERR_TEXT,
                                format!("failed ({count} finding(s))"),
                            );
                        }
                    });
                }
            });
        ui.add_space(4.0);

        if erc.findings.is_empty() {
            ui.colored_label(
                MatteBlackTheme::OK_TEXT,
                "No electrical rule findings. All rules passed.",
            );
            return;
        }

        ui.strong(format!("Findings ({})", erc.findings.len()));
        egui::ScrollArea::vertical()
            .max_height(340.0)
            .show(ui, |ui| {
                for (idx, finding) in erc.findings.iter().enumerate() {
                    let severity_color = match finding.severity {
                        core_simulation::erc::ErcSeverity::Error => MatteBlackTheme::ERR_TEXT,
                        core_simulation::erc::ErcSeverity::Warning => MatteBlackTheme::WARN_TEXT,
                    };
                    let severity_text = match finding.severity {
                        core_simulation::erc::ErcSeverity::Error => "ERROR",
                        core_simulation::erc::ErcSeverity::Warning => "WARNING",
                    };
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                severity_color,
                                RichText::new(severity_text).strong().monospace(),
                            );
                            ui.strong(format!(
                                "{} {}",
                                finding.rule_id,
                                rule_title(&finding.rule_id)
                            ));
                        });
                        ui.label(&finding.message);
                        ui.horizontal_wrapped(|ui| {
                            ui.small(format!("Fix: {}", finding.fix_hint));
                            if let Some(selection) = target_selection(&finding.target) {
                                let label = target_button_label(&finding.target, design);
                                if ui
                                    .button(label)
                                    .on_hover_text(
                                        "Select this target in the schematic / PCB views",
                                    )
                                    .clicked()
                                {
                                    response.selection = Some(selection);
                                }
                            }
                        });
                    });
                    if idx + 1 < erc.findings.len() {
                        ui.add_space(4.0);
                    }
                }
            });
    }

    fn render_traceability_tab(
        ui: &mut egui::Ui,
        workspace: &mut ChecksViewState,
        report: &TraceabilityReport,
        response: &mut ChecksWindowResponse,
    ) {
        let unlinked = report.unlinked_requirements.len();
        let dangling = report.dangling_links.len();
        let incomplete = report.incomplete_requirements.len();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} requirement(s)", report.traces.len()));
            ui.separator();
            if unlinked > 0 {
                ui.colored_label(MatteBlackTheme::WARN_TEXT, format!("{unlinked} unlinked"));
            } else {
                ui.colored_label(MatteBlackTheme::OK_TEXT, "no unlinked requirements");
            }
            ui.separator();
            if dangling > 0 || incomplete > 0 {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    format!("{dangling} dangling link(s), {incomplete} incomplete requirement(s)"),
                );
            } else {
                ui.colored_label(MatteBlackTheme::OK_TEXT, "all links resolved");
            }
        });
        ui.separator();
        if report.traces.is_empty() {
            ui.label("No requirements defined yet.");
            if ui.button("Open Requirements Editor").clicked() {
                workspace.show_requirements_window = true;
            }
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(430.0)
            .show(ui, |ui| {
                for trace in &report.traces {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&trace.requirement.id);
                            ui.colored_label(
                                MatteBlackTheme::TEXT_2,
                                format!("[{}]", trace.requirement.status.label()),
                            );
                            if trace.unlinked {
                                ui.colored_label(MatteBlackTheme::WARN_TEXT, "UNLINKED");
                            }
                            ui.label(&trace.requirement.description);
                        });
                        if !trace.requirement.limit.trim().is_empty() {
                            ui.small(format!("Limit: {}", trace.requirement.limit));
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Components:");
                            if trace.components.is_empty() {
                                ui.small("none");
                            }
                            for comp in &trace.components {
                                let label = format!(
                                    "{} [{}#{}]",
                                    comp.qualified_label(),
                                    comp.sheet_id,
                                    comp.component_id
                                );
                                if ui
                                    .link(label)
                                    .on_hover_text("Select this component on its schematic sheet")
                                    .clicked()
                                {
                                    response.selection = Some(SelectionRequest::Component {
                                        sheet_id: comp.sheet_id.clone(),
                                        component_id: comp.component_id,
                                    });
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Checks:");
                            if trace.checks.is_empty() {
                                ui.small("none");
                            }
                            for check in &trace.checks {
                                let text = format!("{} [{}]", check.title, check.status.label());
                                let hover = format!(
                                    "{} status: {} (requirement status is tracked separately)",
                                    check.reference.key(),
                                    check.status.label()
                                );
                                let label =
                                    RichText::new(text).color(check_status_color(check.status));
                                if ui
                                    .add(egui::Label::new(label).sense(egui::Sense::click()))
                                    .on_hover_text(hover)
                                    .clicked()
                                {
                                    let tab = match check.reference.kind {
                                        CheckKind::ErcRule => ChecksTab::Erc,
                                        _ => ChecksTab::Traceability,
                                    };
                                    workspace.active_tab = tab;
                                }
                            }
                        });
                    });
                }
            });
        if !report.dangling_links.is_empty() {
            ui.separator();
            ui.strong("Dangling links");
            for dangling in &report.dangling_links {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    dangling_link_label(&dangling.requirement_id, &dangling.kind),
                );
            }
        }
    }
}

impl ChecksView {
    /// Per-frame hook invoked after the central workspace has been rendered.
    /// It keeps traceability results bound to the current design revision,
    /// caches the design/report across frames, records validation/ERC runs,
    /// renders the floating windows, and applies click-to-select navigation.
    pub fn integrate(app: &mut EmbeddedIdeApp, ctx: &egui::Context) {
        let mut repaint = false;

        if app.simulation_view_state.request_open_requirements {
            app.simulation_view_state.request_open_requirements = false;
            app.checks_view_state.show_requirements_window = true;
            repaint = true;
        }

        let wants_record_validation = app.simulation_view_state.request_record_validation_results;
        let wants_erc = app.simulation_view_state.request_erc_run;
        let any_window = app.checks_view_state.show_checks_window
            || app.checks_view_state.show_requirements_window;
        if !any_window && !wants_record_validation && !wants_erc && !repaint {
            return;
        }

        let canonical = app
            .pcb_view_state
            .canonical_multi_sheet(&app.simulation_view_state.schematic);
        let revision = design_revision_hash(&canonical, &app.pcb_view_state.board);
        let changed = app
            .checks_view_state
            .traceability
            .sync_design_revision(&revision);
        if changed {
            app.checks_view_state.erc_report = None;
            app.checks_view_state.erc_report_revision = None;
            app.checks_view_state.erc_message =
                Some("Design changed: ERC and recorded check results cleared.".into());
            app.checks_view_state.cached_design = None;
            app.checks_view_state.cached_report = None;
            repaint = true;
        }
        app.checks_view_state.last_design_revision = Some(revision.clone());

        if wants_record_validation {
            app.simulation_view_state.request_record_validation_results = false;
            let results = app.simulation_view_state.validation_results.clone();
            let trace = &mut app.checks_view_state.traceability;
            for result in &results {
                trace.record_validation_result(&result.name, result.passed);
            }
            app.checks_view_state.cached_report = None;
            repaint = true;
        }
        if wants_erc {
            app.simulation_view_state.request_erc_run = false;
            Self::run_erc(app, &canonical, &revision);
            repaint = true;
        }

        let any_window = app.checks_view_state.show_checks_window
            || app.checks_view_state.show_requirements_window;
        if !any_window {
            if repaint {
                ctx.request_repaint();
            }
            return;
        }

        let mut design_entry = app.checks_view_state.cached_design.take();
        if design_entry
            .as_ref()
            .map_or(true, |cached| cached.revision != revision)
        {
            design_entry = Some(CachedDesign {
                revision: revision.clone(),
                components: design_components_for_project(&canonical),
            });
        }
        let design = &design_entry
            .as_ref()
            .expect("design cache exists")
            .components;

        let mut report_entry = app.checks_view_state.cached_report.take();
        let need_report = report_entry.as_ref().map_or(true, |cached| {
            cached.revision != revision
                || cached.plan != app.requirements_plan
                || cached.runs != *app.checks_view_state.traceability.recorded_runs()
        });
        if need_report {
            let report = build_report(
                &app.requirements_plan,
                design,
                &app.checks_view_state.catalog,
                &app.checks_view_state.traceability,
            );
            report_entry = Some(CachedTraceabilityReport {
                revision: revision.clone(),
                plan: app.requirements_plan.clone(),
                runs: app.checks_view_state.traceability.recorded_runs().clone(),
                report,
            });
        }

        let checks_open_before = app.checks_view_state.show_checks_window;
        let response = {
            let report = &report_entry.as_ref().expect("report cache exists").report;
            Self::render_window(ctx, &mut app.checks_view_state, design, report)
        };
        if app.checks_view_state.show_checks_window != checks_open_before {
            repaint = true;
        }
        let mut selection = response.selection;
        let mut invalidate_report = false;
        if response.run_erc {
            Self::run_erc(app, &canonical, &revision);
            invalidate_report = true;
            repaint = true;
        }

        let requirements_open_before = app.checks_view_state.show_requirements_window;
        let mut requirements_mutated = false;
        if app.checks_view_state.show_requirements_window {
            let need_report = invalidate_report
                || report_entry.as_ref().map_or(true, |cached| {
                    cached.revision != revision
                        || cached.plan != app.requirements_plan
                        || cached.runs != *app.checks_view_state.traceability.recorded_runs()
                });
            if need_report {
                let report = build_report(
                    &app.requirements_plan,
                    design,
                    &app.checks_view_state.catalog,
                    &app.checks_view_state.traceability,
                );
                report_entry = Some(CachedTraceabilityReport {
                    revision: revision.clone(),
                    plan: app.requirements_plan.clone(),
                    runs: app.checks_view_state.traceability.recorded_runs().clone(),
                    report,
                });
                invalidate_report = false;
            }
            let requirements_dirty = app.requirements_dirty;
            let persist_error = app.requirements_persist_error.clone();
            let plan_changed_before = app.requirements_plan.clone();
            let req_response = {
                let report = &report_entry.as_ref().expect("report cache exists").report;
                RequirementsView::render_window(
                    ctx,
                    &mut app.checks_view_state,
                    &mut app.requirements_plan,
                    report,
                    design,
                    requirements_dirty,
                    persist_error.as_deref(),
                )
            };
            if app.checks_view_state.show_requirements_window != requirements_open_before {
                repaint = true;
            }
            if let Some(req_selection) = req_response.selection {
                selection = Some(req_selection);
            }
            let plan_changed =
                req_response.plan_changed || app.requirements_plan != plan_changed_before;
            if req_response.discard_changes {
                app.discard_requirements_changes();
                requirements_mutated = true;
                repaint = true;
            } else if req_response.save_now {
                app.save_requirements_now();
                requirements_mutated = true;
                repaint = true;
            } else if plan_changed {
                app.auto_save_requirements();
                requirements_mutated = true;
                repaint = true;
            }
        }
        if requirements_mutated {
            invalidate_report = true;
        }

        app.checks_view_state.cached_design = design_entry;
        app.checks_view_state.cached_report = if invalidate_report {
            None
        } else {
            report_entry
        };

        if let Some(request) = selection {
            Self::apply_selection(app, &request);
            repaint = true;
        }
        if repaint {
            ctx.request_repaint();
        }
    }

    fn run_erc(app: &mut EmbeddedIdeApp, canonical: &MultiSheetSchematic, revision: &str) {
        let mcu_cfg = project_mcu_config(canonical);
        let report = run_project_electrical_rules_default(canonical, mcu_cfg.as_ref());
        let failed: Vec<String> = report
            .failed_rule_ids()
            .into_iter()
            .map(str::to_string)
            .collect();
        {
            let catalog = &app.checks_view_state.catalog;
            let trace = &mut app.checks_view_state.traceability;
            trace.record_erc_run(catalog, failed.iter().map(String::as_str));
        }
        let summary = format!(
            "ERC complete: {} error(s), {} warning(s)",
            report.error_count(),
            report.warning_count()
        );
        app.checks_view_state.erc_report = Some(report);
        app.checks_view_state.erc_report_revision = Some(revision.to_string());
        app.checks_view_state.erc_message = Some(summary.clone());
        app.checks_view_state.show_checks_window = true;
        app.checks_view_state.active_tab = ChecksTab::Erc;
        if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
            app.pcb_view_state.status_message = summary;
        } else {
            app.simulation_view_state.status_message = Some(summary);
        }
    }

    fn apply_selection(app: &mut EmbeddedIdeApp, request: &SelectionRequest) {
        match request {
            SelectionRequest::Component {
                sheet_id,
                component_id,
            } => {
                Self::select_component(app, sheet_id, *component_id);
            }
            SelectionRequest::Net {
                sheet_id,
                net_name,
                component_id,
            } => {
                app.simulation_view_state.highlighted_net = Some(net_name.clone());
                app.pcb_view_state.highlighted_net = Some(net_name.clone());
                if let Some(id) = component_id {
                    if let Some(sheet_id) = sheet_id.as_deref() {
                        Self::select_component(app, sheet_id, *id);
                    } else if let Some(sheet_id) = app
                        .pcb_view_state
                        .canonical_multi_sheet(&app.simulation_view_state.schematic)
                        .sheets
                        .iter()
                        .find(|sheet| sheet.doc.components.iter().any(|c| c.id == *id))
                        .map(|sheet| sheet.sheet_id.clone())
                    {
                        Self::select_component(app, &sheet_id, *id);
                    }
                }
                let message = format!("Highlighted net '{net_name}'");
                if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
                    app.pcb_view_state.status_message = message;
                } else {
                    app.simulation_view_state.status_message = Some(message);
                }
            }
        }
    }

    fn select_component(app: &mut EmbeddedIdeApp, sheet_id: &str, component_id: usize) {
        let live_sheet_id = app
            .pcb_view_state
            .active_sheet_id(&app.simulation_view_state.schematic);
        let stored_sheet = app
            .pcb_view_state
            .multi_sheet
            .sheets
            .iter()
            .any(|sheet| sheet.sheet_id == sheet_id);
        if stored_sheet {
            app.pcb_view_state
                .switch_to_sheet_by_id(&mut app.simulation_view_state.schematic, sheet_id);
        } else if live_sheet_id != sheet_id {
            let message = format!("Schematic sheet '{sheet_id}' is not present in this project");
            if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
                app.pcb_view_state.status_message = message;
            } else {
                app.simulation_view_state.status_message = Some(message);
            }
            return;
        }

        let selected = app
            .simulation_view_state
            .schematic
            .components
            .iter()
            .find(|c| c.id == component_id)
            .map(|c| (c.ref_des.clone(), c.kind.display_name().to_string()));
        let Some((ref_des, kind_name)) = selected else {
            let message = format!("Component {component_id} is not present on sheet '{sheet_id}'");
            if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
                app.pcb_view_state.status_message = message;
            } else {
                app.simulation_view_state.status_message = Some(message);
            }
            return;
        };
        app.simulation_view_state.selected_component_id = Some(component_id);
        app.simulation_view_state.selected_component_ids.clear();
        app.simulation_view_state
            .selected_component_ids
            .insert(component_id);
        app.simulation_view_state.selected_wire_id = None;
        app.simulation_view_state.selected_wire_ids.clear();
        app.simulation_view_state.status_message = Some(format!(
            "Selected {ref_des} ({kind_name}, {sheet_id}#{component_id}) from check target"
        ));
        let fp_id = app
            .pcb_view_state
            .board
            .footprints
            .iter()
            .find(|f| f.ref_des.eq_ignore_ascii_case(&ref_des))
            .map(|f| f.id);
        if let Some(fp_id) = fp_id {
            app.pcb_view_state.selected_footprint_id = Some(fp_id);
            app.pcb_view_state.selected_footprint_ids = vec![fp_id];
            app.pcb_view_state.status_message =
                format!("Selected footprint {ref_des} from check target");
        }
    }
}

/// Helper used by tests and UI to describe a dangling link for display.
pub fn dangling_link_label(requirement_id: &str, kind: &core_project::DanglingKind) -> String {
    match kind {
        DanglingKind::Component(key) => {
            format!(
                "{requirement_id}: linked component {} on sheet {} no longer exists",
                key.component_id, key.sheet_id
            )
        }
        DanglingKind::Check(check) => {
            format!(
                "{requirement_id}: linked check '{}' is not in the check catalog",
                check.key()
            )
        }
    }
}

/// Exposed for UI tooltips: whether a check can be recorded by this build.
pub fn is_known_check(workspace: &ChecksViewState, check: &CheckRef) -> bool {
    workspace.catalog.contains(check)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_project::ComponentKey;

    #[test]
    fn finding_targets_map_to_clickable_component_and_net_selections() {
        let component = FindingTarget::Component {
            sheet_id: "sheet_2".into(),
            component_id: 4,
            ref_des: "U1".into(),
        };
        assert_eq!(
            target_selection(&component),
            Some(SelectionRequest::Component {
                sheet_id: "sheet_2".into(),
                component_id: 4
            })
        );
        let design = vec![DesignComponent::new(
            "sheet_2",
            "Power",
            4,
            "U1",
            "Microcontroller",
        )];
        assert_eq!(
            target_button_label(&component, &design),
            "Go to U1 (Microcontroller) on Power [sheet_2]"
        );

        let net = FindingTarget::Net {
            sheet_id: Some("sheet_2".into()),
            net_name: "3V3".into(),
            component_id: Some(4),
        };
        assert_eq!(
            target_selection(&net),
            Some(SelectionRequest::Net {
                sheet_id: Some("sheet_2".into()),
                net_name: "3V3".into(),
                component_id: Some(4),
            })
        );
        assert_eq!(
            target_button_label(&net, &design),
            "Go to net '3V3' on U1 (Microcontroller) on Power [sheet_2]"
        );
        assert_eq!(target_selection(&FindingTarget::None), None);
        assert_eq!(target_button_label(&FindingTarget::None, &design), "");
    }

    #[test]
    fn design_components_use_sheet_scoped_stable_ids_and_live_refdes() {
        let mut sim = SimulationViewState::default();
        let r1 = sim.schematic.add_component(
            core_simulation::components::ComponentKind::Resistor,
            0.0,
            0.0,
        );
        sim.schematic.components[0].ref_des = "R5".into();
        let design = design_components(&sim);
        assert_eq!(design.len(), 1);
        assert_eq!(design[0].sheet_id, core_simulation::DEFAULT_SHEET_ID);
        assert_eq!(design[0].component_id, r1);
        assert_eq!(design[0].ref_des, "R5");
        assert_eq!(design[0].kind_name, "Resistor");
    }

    #[test]
    fn design_components_keep_same_component_id_on_two_sheets_distinct() {
        let mut multi = MultiSheetSchematic::new();
        let mut sheet_a = SchematicDocument::new("Main");
        let a_id = sheet_a.add_component(ComponentKind::Resistor, 0.0, 0.0);
        let mut sheet_b = SchematicDocument::new("Power");
        let b_id = sheet_b.add_component(ComponentKind::Capacitor, 0.0, 0.0);
        assert_eq!(a_id, b_id);
        multi.add_sheet("sheet_1", "Main", sheet_a);
        multi.add_sheet("sheet_2", "Power", sheet_b);

        let design = design_components_for_project(&multi);
        assert_eq!(design.len(), 2);
        assert_eq!(design[0].key(), ComponentKey::new("sheet_1", a_id));
        assert_eq!(design[1].key(), ComponentKey::new("sheet_2", b_id));
    }

    #[test]
    fn dangling_link_labels_explain_sheet_scoped_component_and_unknown_check() {
        assert_eq!(
            dangling_link_label(
                "REQ-001",
                &DanglingKind::Component(ComponentKey::new("sheet_2", 9))
            ),
            "REQ-001: linked component 9 on sheet sheet_2 no longer exists"
        );
        let check = CheckRef::erc("ERC-999");
        assert_eq!(
            dangling_link_label("REQ-002", &DanglingKind::Check(check.clone())),
            "REQ-002: linked check 'ERC:ERC-999' is not in the check catalog"
        );
        let workspace = ChecksViewState::default();
        assert!(is_known_check(&workspace, &CheckRef::erc("ERC-001")));
        assert!(!is_known_check(&workspace, &check));
    }

    #[test]
    fn status_colors_distinguish_check_outcomes() {
        assert_ne!(
            check_status_color(CheckRunStatus::Passed),
            check_status_color(CheckRunStatus::Failed)
        );
        assert_ne!(
            check_status_color(CheckRunStatus::NotRun),
            check_status_color(CheckRunStatus::Failed)
        );
        assert_ne!(
            check_status_color(CheckRunStatus::NotRun),
            check_status_color(CheckRunStatus::Passed)
        );
        assert_eq!(
            check_status_color(CheckRunStatus::NotRun),
            MatteBlackTheme::TEXT_2
        );
    }

    fn two_sheet_app_for_checks() -> (EmbeddedIdeApp, usize, usize) {
        let mut app = EmbeddedIdeApp::default();
        app.simulation_view_state.schematic = SchematicDocument::new("Main");
        let r1 =
            app.simulation_view_state
                .schematic
                .add_component(ComponentKind::Resistor, 0.0, 0.0);
        app.simulation_view_state.schematic.components[0].ref_des = "R1".into();
        app.pcb_view_state
            .ensure_default_sheet(&app.simulation_view_state.schematic);
        let (sheet2, _) = app
            .pcb_view_state
            .create_sheet(&mut app.simulation_view_state.schematic, "Power");
        assert_eq!(sheet2, "sheet_2");
        let c2 =
            app.simulation_view_state
                .schematic
                .add_component(ComponentKind::Capacitor, 20.0, 20.0);
        app.simulation_view_state.schematic.components[0].ref_des = "C2".into();
        assert_eq!(r1, c2, "same numeric component ID on two sheets");
        (app, r1, c2)
    }

    fn run_integrate(app: &mut EmbeddedIdeApp) {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            ChecksView::integrate(app, ctx);
        });
    }

    fn revision_of(app: &EmbeddedIdeApp) -> String {
        let canonical = app
            .pcb_view_state
            .canonical_multi_sheet(&app.simulation_view_state.schematic);
        design_revision_hash(&canonical, &app.pcb_view_state.board)
    }

    #[test]
    fn click_target_on_closed_sheet_switches_sheet_and_selects_same_id_component() {
        let (mut app, r1, c2) = two_sheet_app_for_checks();
        // `create_sheet` left sheet_2 (C2) active; sheet_1 (R1) is closed.
        assert_eq!(
            app.pcb_view_state
                .active_sheet_id(&app.simulation_view_state.schematic),
            "sheet_2"
        );

        ChecksView::apply_selection(
            &mut app,
            &SelectionRequest::Component {
                sheet_id: "sheet_1".into(),
                component_id: r1,
            },
        );
        assert_eq!(
            app.pcb_view_state
                .active_sheet_id(&app.simulation_view_state.schematic),
            "sheet_1"
        );
        assert_eq!(app.simulation_view_state.selected_component_id, Some(r1));
        assert_eq!(
            app.simulation_view_state.schematic.components[0].ref_des,
            "R1"
        );
        assert!(app
            .simulation_view_state
            .status_message
            .as_deref()
            .unwrap_or("")
            .contains(&format!("sheet_1#{r1}")));

        // Error target on sheet_2 now switches to the closed second sheet.
        ChecksView::apply_selection(
            &mut app,
            &SelectionRequest::Component {
                sheet_id: "sheet_2".into(),
                component_id: c2,
            },
        );
        assert_eq!(
            app.pcb_view_state
                .active_sheet_id(&app.simulation_view_state.schematic),
            "sheet_2"
        );
        assert_eq!(app.simulation_view_state.selected_component_id, Some(c2));
        assert_eq!(
            app.simulation_view_state.schematic.components[0].ref_des,
            "C2"
        );
        assert!(app
            .simulation_view_state
            .status_message
            .as_deref()
            .unwrap_or("")
            .contains(&format!("sheet_2#{c2}")));

        // A target on a missing sheet is reported without switching sheets.
        ChecksView::apply_selection(
            &mut app,
            &SelectionRequest::Component {
                sheet_id: "sheet_missing".into(),
                component_id: 0,
            },
        );
        assert_eq!(
            app.pcb_view_state
                .active_sheet_id(&app.simulation_view_state.schematic),
            "sheet_2"
        );
        assert!(app
            .simulation_view_state
            .status_message
            .as_deref()
            .unwrap_or("")
            .contains("not present in this project"));

        // A missing component on an existing sheet keeps the live sheet intact.
        ChecksView::apply_selection(
            &mut app,
            &SelectionRequest::Component {
                sheet_id: "sheet_2".into(),
                component_id: 99,
            },
        );
        assert!(app
            .simulation_view_state
            .status_message
            .as_deref()
            .unwrap_or("")
            .contains("not present on sheet 'sheet_2'"));
    }

    #[test]
    fn project_wide_erc_targets_every_sheet_and_sheet_switch_preserves_revision() {
        let (mut app, r1, c2) = two_sheet_app_for_checks();
        let revision_before = revision_of(&app);

        app.simulation_view_state.request_erc_run = true;
        run_integrate(&mut app);

        let report = app
            .checks_view_state
            .erc_report
            .as_ref()
            .expect("project-wide ERC report");
        let expected_r1 = FindingTarget::Component {
            sheet_id: "sheet_1".into(),
            component_id: r1,
            ref_des: "R1".into(),
        };
        let expected_c2 = FindingTarget::Component {
            sheet_id: "sheet_2".into(),
            component_id: c2,
            ref_des: "C2".into(),
        };
        let footprint_targets: Vec<&FindingTarget> = report
            .findings_for_rule("ERC-008")
            .into_iter()
            .map(|finding| &finding.target)
            .collect();
        assert!(
            footprint_targets.contains(&&expected_r1),
            "{:?}",
            footprint_targets
        );
        assert!(
            footprint_targets.contains(&&expected_c2),
            "{:?}",
            footprint_targets
        );
        assert_eq!(
            app.checks_view_state.traceability.design_revision(),
            Some(revision_before.as_str())
        );
        assert!(!app
            .checks_view_state
            .traceability
            .recorded_runs()
            .is_empty());

        // Switching sheets alone must not change the canonical design revision
        // or invalidate recorded check results.
        assert!(app
            .pcb_view_state
            .switch_to_sheet_by_id(&mut app.simulation_view_state.schematic, "sheet_1"));
        assert_eq!(revision_of(&app), revision_before);
        run_integrate(&mut app);
        assert_eq!(
            app.checks_view_state.traceability.design_revision(),
            Some(revision_before.as_str())
        );
        assert!(!app
            .checks_view_state
            .traceability
            .recorded_runs()
            .is_empty());
        assert_eq!(
            app.checks_view_state.last_design_revision.as_deref(),
            Some(revision_before.as_str())
        );
    }

    #[test]
    fn closed_windows_do_no_check_work_and_reopen_never_shows_stale_results() {
        let (mut app, _r1, _c2) = two_sheet_app_for_checks();
        app.simulation_view_state.request_erc_run = true;
        run_integrate(&mut app);
        let old_revision = app
            .checks_view_state
            .traceability
            .design_revision()
            .expect("revision bound")
            .to_string();
        assert!(app.checks_view_state.erc_report.is_some());
        assert!(app.checks_view_state.cached_report.is_some());

        // Close both Checks and Requirements windows, then edit the active sheet.
        app.checks_view_state.show_checks_window = false;
        app.checks_view_state.show_requirements_window = false;
        let new_component =
            app.simulation_view_state
                .schematic
                .add_component(ComponentKind::Capacitor, 80.0, 80.0);
        if let Some(comp) = app
            .simulation_view_state
            .schematic
            .components
            .iter_mut()
            .find(|comp| comp.id == new_component)
        {
            comp.ref_des = "C_NEW".into();
        }
        let new_revision = revision_of(&app);
        assert_ne!(new_revision, old_revision);

        run_integrate(&mut app);
        // Closed windows with no requests: no design hashing, report rebuild, or
        // revision sync happens while both windows stay closed.
        assert_eq!(
            app.checks_view_state.traceability.design_revision(),
            Some(old_revision.as_str())
        );
        assert_eq!(
            app.checks_view_state.last_design_revision.as_deref(),
            Some(old_revision.as_str())
        );
        assert!(app.checks_view_state.erc_report.is_some());
        assert!(app
            .checks_view_state
            .cached_report
            .as_ref()
            .is_some_and(|cached| cached.revision == old_revision));

        // Reopen: the design change must be noticed immediately, stale ERC and
        // run statuses cleared, and caches rebuilt for the new revision.
        app.checks_view_state.show_checks_window = true;
        run_integrate(&mut app);
        assert_eq!(
            app.checks_view_state.traceability.design_revision(),
            Some(new_revision.as_str())
        );
        assert_eq!(
            app.checks_view_state.last_design_revision.as_deref(),
            Some(new_revision.as_str())
        );
        assert!(
            app.checks_view_state
                .traceability
                .recorded_runs()
                .is_empty(),
            "recorded runs from the old revision must be cleared on reopen"
        );
        assert!(
            app.checks_view_state.erc_report.is_none(),
            "stale ERC findings must not survive reopen after a design change"
        );
        let cached_design = app
            .checks_view_state
            .cached_design
            .as_ref()
            .expect("design cache rebuilt");
        assert_eq!(cached_design.revision, new_revision);
        assert!(cached_design
            .components
            .iter()
            .any(|comp| comp.ref_des == "C_NEW"
                && comp.sheet_id == "sheet_2"
                && comp.component_id == new_component));
        let cached_report = app
            .checks_view_state
            .cached_report
            .as_ref()
            .expect("report cache rebuilt");
        assert_eq!(cached_report.revision, new_revision);
        assert!(cached_report.report.traces.iter().all(|trace| trace
            .checks
            .iter()
            .all(|check| check.status == CheckRunStatus::NotRun)));
    }

    #[test]
    fn design_revision_changes_when_schematic_or_board_changes() {
        let mut multi = MultiSheetSchematic::new();
        let mut doc = SchematicDocument::new("Main");
        doc.add_component(ComponentKind::Resistor, 0.0, 0.0);
        multi.add_sheet("sheet_1", "Main", doc);
        let mut board = PcbBoard::default();
        let rev1 = design_revision_hash(&multi, &board);
        let rev2 = design_revision_hash(&multi, &board);
        assert_eq!(rev1, rev2);

        multi.sheets[0]
            .doc
            .add_component(ComponentKind::Capacitor, 10.0, 10.0);
        let rev3 = design_revision_hash(&multi, &board);
        assert_ne!(rev1, rev3);

        board.grid_step = 0.25;
        let rev4 = design_revision_hash(&multi, &board);
        assert_ne!(rev3, rev4);
    }
}

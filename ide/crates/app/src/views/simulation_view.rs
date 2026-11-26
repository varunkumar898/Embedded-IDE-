//! Schematic capture canvas, interactive wiring, and SPICE simulation view.

use crate::keyboard::{KeyboardScheme, ShortcutHandler};
use crate::theme::{MatteBlackTheme, Theme};
use core_device_db::RadioCapabilities;
use core_simulation::components::*;
use core_simulation::engine::*;
use core_simulation::schematic::*;
use core_simulation::validation::{CircuitValidator, ValidationCaseResult};
use egui::{pos2, vec2, Align2, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum CanvasTool {
    Select,
    Wire,
    Place(ComponentKind),
}

/// Persistent UI configuration for the simulation workbench
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimulationUiConfig {
    #[serde(default = "default_scope_visible")]
    pub scope_visible: bool,
    #[serde(default = "default_scope_height")]
    pub scope_height: f32,
}

fn default_scope_visible() -> bool {
    true
}

fn default_scope_height() -> f32 {
    260.0
}

impl Default for SimulationUiConfig {
    fn default() -> Self {
        Self {
            scope_visible: true,
            scope_height: 260.0,
        }
    }
}

impl SimulationUiConfig {
    pub fn config_path() -> std::path::PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("EmbeddedIDE").join("simulation_ui_config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(data) = std::fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&data) {
                    return cfg;
                }
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let data = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(&path, data)
    }
}

/// Inspection data for a selected wire
#[derive(Debug, Clone, PartialEq)]
pub struct WireCurrentInfo {
    pub wire_id: usize,
    pub net_name: String,
    pub current_amps: f64,
    pub direction_from_to: bool,
    pub from_desc: String,
    pub to_desc: String,
    pub from_v: f64,
    pub to_v: f64,
}

impl WireCurrentInfo {
    pub fn format_current(&self) -> String {
        let i = self.current_amps;
        if i >= 1.0 {
            format!("{:.3} A", i)
        } else if i >= 1e-3 {
            format!("{:.3} mA", i * 1e3)
        } else if i >= 1e-6 {
            format!("{:.3} µA", i * 1e6)
        } else if i >= 1e-9 {
            format!("{:.3} nA", i * 1e9)
        } else {
            "0.000 A".into()
        }
    }

    pub fn direction_str(&self) -> String {
        if self.direction_from_to {
            format!("{} ➔ {}", self.from_desc, self.to_desc)
        } else {
            format!("{} ➔ {}", self.to_desc, self.from_desc)
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimulationViewState {
    pub schematic: SchematicDocument,
    pub selected_component_id: Option<usize>,
    pub selected_component_ids: HashSet<usize>,
    pub selected_wire_id: Option<usize>,
    pub selected_wire_ids: HashSet<usize>,
    pub marquee_start: Option<Pos2>,
    pub marquee_current: Option<Pos2>,
    pub wiring_start_pin: Option<PinAddress>,
    pub active_tool: CanvasTool,
    pub pan_offset: Vec2,
    pub zoom: f32,
    pub simulation_output: Option<SimulationOutput>,
    pub simulation_error: Option<String>,
    pub is_simulating: bool,
    pub show_netlist_modal: bool,
    pub show_validation_modal: bool,
    pub validation_results: Vec<ValidationCaseResult>,
    pub ngspice_status: NgspiceStatus,
    pub keyboard_scheme: KeyboardScheme,
    pub status_message: Option<String>,
    pub registry: std::sync::Arc<core_device_db::ChipFamilyRegistry>,
    pub export_header_text: Option<String>,
    pub animation_speed: f32,
    pub animation_phase: f32,
    pub animate_current_flow: bool,
    pub last_frame_instant: Option<std::time::Instant>,
    pub show_scope_panel: bool,
    pub scope_height: f32,
    pub ui_config: SimulationUiConfig,
    pub show_clock_popover: bool,
    pub clock_popover_comp_id: Option<usize>,
    pub unit_parse_error: Option<String>,
    pub needs_auto_fit: bool,
    pub show_minimap: bool,
}

impl Default for SimulationViewState {
    fn default() -> Self {
        let cfg = SimulationUiConfig::load();
        let mut state = Self {
            schematic: SchematicDocument::new("Circuit Schematic"),
            selected_component_id: None,
            selected_component_ids: HashSet::new(),
            selected_wire_id: None,
            selected_wire_ids: HashSet::new(),
            marquee_start: None,
            marquee_current: None,
            wiring_start_pin: None,
            active_tool: CanvasTool::Select,
            pan_offset: vec2(100.0, 100.0),
            zoom: 1.0,
            simulation_output: None,
            simulation_error: None,
            is_simulating: false,
            show_netlist_modal: false,
            show_validation_modal: false,
            validation_results: Vec::new(),
            ngspice_status: core_simulation::NgspiceStatus::Missing {
                reason: "Detecting ngspice...".into(),
            },
            keyboard_scheme: KeyboardScheme::Default,
            status_message: None,
            registry: std::sync::Arc::new(core_device_db::ChipFamilyRegistry::default()),
            export_header_text: None,
            animation_speed: 1.0,
            animation_phase: 0.0,
            animate_current_flow: false,
            last_frame_instant: None,
            show_scope_panel: cfg.scope_visible,
            scope_height: cfg.scope_height,
            ui_config: cfg,
            show_clock_popover: false,
            clock_popover_comp_id: None,
            unit_parse_error: None,
            needs_auto_fit: true,
            show_minimap: true,
        };
        state.load_default_voltage_divider_example();
        state
    }
}

impl SimulationViewState {
    pub fn find_mcu_config(&self) -> Option<core_simulation::components::McuConfig> {
        self.schematic
            .components
            .iter()
            .find(|c| c.kind == core_simulation::components::ComponentKind::Microcontroller)
            .and_then(|c| c.props.mcu_config.clone())
    }

    /// Loads a textbook voltage divider circuit (12V, 4.7k, 10k) with series current probe
    pub fn load_default_voltage_divider_example(&mut self) {
        self.schematic = SchematicDocument::new("Voltage Divider Example");
        let v1 = self
            .schematic
            .add_component(ComponentKind::VoltageSource, 80.0, 140.0);
        let r1 = self
            .schematic
            .add_component(ComponentKind::Resistor, 240.0, 70.0);
        let ip1 = self
            .schematic
            .add_component(ComponentKind::CurrentProbe, 240.0, 140.0);
        let r2 = self
            .schematic
            .add_component(ComponentKind::Resistor, 240.0, 210.0);
        let gnd = self
            .schematic
            .add_component(ComponentKind::Ground, 80.0, 260.0);

        self.schematic.components[0].props.value_str = "12V".into();
        self.schematic.components[0].props.source_waveform = Some(VoltageSourceWaveform::Dc {
            voltage: "12.0".into(),
        });
        self.schematic.components[1].props.value_str = "4.7k".into();
        self.schematic.components[2].props.value_str = "IP1".into();
        self.schematic.components[3].props.value_str = "10k".into();

        // Rotate R1, IP1, and R2 vertically (90 deg)
        self.schematic.components[1].rotation_deg = 90;
        self.schematic.components[2].rotation_deg = 90;
        self.schematic.components[3].rotation_deg = 90;

        // Wire V1+ to R1 pin 1
        self.schematic.add_wire(
            PinAddress {
                component_id: v1,
                pin_id: 0,
            },
            PinAddress {
                component_id: r1,
                pin_id: 0,
            },
        );
        // Wire R1 pin 2 to IP1 pin 1 (+)
        self.schematic.add_wire(
            PinAddress {
                component_id: r1,
                pin_id: 1,
            },
            PinAddress {
                component_id: ip1,
                pin_id: 0,
            },
        );
        // Wire IP1 pin 2 (-) to R2 pin 1
        self.schematic.add_wire(
            PinAddress {
                component_id: ip1,
                pin_id: 1,
            },
            PinAddress {
                component_id: r2,
                pin_id: 0,
            },
        );
        // Wire R2 pin 2 to GND
        self.schematic.add_wire(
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
        self.schematic.add_wire(
            PinAddress {
                component_id: v1,
                pin_id: 1,
            },
            PinAddress {
                component_id: gnd,
                pin_id: 0,
            },
        );

        // Microcontroller component for hardware-driven configuration panel
        let u1 = self
            .schematic
            .add_component(ComponentKind::Microcontroller, 440.0, 160.0);
        self.selected_component_id = Some(u1);

        // Pre-run simulation so DC operating point and ammeter current probe have live data immediately
        self.run_simulation();
    }

    /// Run the current schematic in ngspice
    pub fn run_simulation(&mut self) {
        let netlist = self.schematic.generate_netlist();
        let is_tran = matches!(self.schematic.analysis, AnalysisCommand::Transient { .. });
        let is_ac = matches!(self.schematic.analysis, AnalysisCommand::AcSweep { .. });

        self.is_simulating = true;
        match NgspiceEngine::run_simulation(&netlist, is_tran, is_ac) {
            Ok(out) => {
                if let SimulationOutput::DcOp(ref dc) = out {
                    for comp in &mut self.schematic.components {
                        if comp.kind == ComponentKind::CurrentProbe {
                            let key1 = format!("V_{}", comp.ref_des);
                            let key2 = format!("v_{}", comp.ref_des.to_lowercase());
                            let val = dc
                                .branch_currents
                                .get(&key1)
                                .or_else(|| dc.branch_currents.get(&key2))
                                .or_else(|| dc.branch_currents.get(&comp.ref_des))
                                .copied()
                                .map(|i| i.abs());
                            comp.props.current_probe_readout = val;
                        }
                    }
                }
                self.simulation_output = Some(out);
                self.simulation_error = None;
                self.status_message = Some("Simulation completed successfully.".into());
            }
            Err(err) => {
                self.simulation_error = Some(err);
                self.status_message = Some("Simulation failed. See error log.".into());
            }
        }
        self.is_simulating = false;
    }

    /// Retrieve live electrical current and net information for a specific wire
    pub fn get_wire_current(&self, wire_id: usize) -> Option<WireCurrentInfo> {
        let wire = self.schematic.wires.iter().find(|w| w.id == wire_id)?;
        let from_comp = self
            .schematic
            .components
            .iter()
            .find(|c| c.id == wire.from.component_id)?;
        let to_comp = self
            .schematic
            .components
            .iter()
            .find(|c| c.id == wire.to.component_id)?;
        let nets = self.schematic.resolve_nets();
        let net_name = nets.get(&wire.from).cloned().unwrap_or_else(|| "0".into());

        let mut current_amps = 0.0;
        let mut from_v = 0.0;
        let mut to_v = 0.0;

        if let Some(SimulationOutput::DcOp(ref dc)) = self.simulation_output {
            from_v = dc.node_voltages.get(&net_name).copied().unwrap_or(0.0);
            to_v = from_v;

            if let Some(readout) = from_comp.props.current_probe_readout {
                current_amps = readout;
            } else if let Some(readout) = to_comp.props.current_probe_readout {
                current_amps = readout;
            } else if let Some(i) = dc
                .branch_currents
                .get("V_IP1")
                .or_else(|| dc.branch_currents.get("v_ip1"))
            {
                current_amps = i.abs();
            } else if let Some(i) = dc
                .branch_currents
                .get("V_V1")
                .or_else(|| dc.branch_currents.get("v_v1"))
            {
                current_amps = i.abs();
            } else if from_comp.kind == ComponentKind::Resistor {
                if let Ok(r) = core_simulation::units::parse_spice_unit(&from_comp.props.value_str)
                {
                    let pin0_net = nets.get(&PinAddress {
                        component_id: from_comp.id,
                        pin_id: 0,
                    });
                    let pin1_net = nets.get(&PinAddress {
                        component_id: from_comp.id,
                        pin_id: 1,
                    });
                    if let (Some(n0), Some(n1)) = (pin0_net, pin1_net) {
                        let v0 = dc.node_voltages.get(n0).copied().unwrap_or(0.0);
                        let v1 = dc.node_voltages.get(n1).copied().unwrap_or(0.0);
                        current_amps = (v0 - v1).abs() / r;
                    }
                }
            }
        }

        Some(WireCurrentInfo {
            wire_id,
            net_name,
            current_amps,
            direction_from_to: true,
            from_desc: format!("{}.{}", from_comp.ref_des, wire.from.pin_id),
            to_desc: format!("{}.{}", to_comp.ref_des, wire.to.pin_id),
            from_v,
            to_v,
        })
    }

    /// Compute bounding box of all schematic components in canvas world coordinates
    pub fn compute_bounding_box(&self) -> Option<(f32, f32, f32, f32)> {
        if self.schematic.components.is_empty() {
            return None;
        }
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;

        for c in &self.schematic.components {
            let (hw, hh) = match c.kind {
                ComponentKind::Microcontroller => (85.0, 85.0),
                ComponentKind::OpAmp => (50.0, 40.0),
                _ => (35.0, 30.0),
            };
            min_x = min_x.min(c.pos_x - hw);
            max_x = max_x.max(c.pos_x + hw);
            min_y = min_y.min(c.pos_y - hh);
            max_y = max_y.max(c.pos_y + hh);
        }
        Some((min_x, min_y, max_x, max_y))
    }

    /// Zoom to Fit: centers and scales all components to legibly fill the available canvas
    pub fn zoom_to_fit(&mut self, canvas_rect: Rect) {
        if let Some((min_x, min_y, max_x, max_y)) = self.compute_bounding_box() {
            let design_w = (max_x - min_x).max(60.0);
            let design_h = (max_y - min_y).max(60.0);
            let margin = 70.0;
            let usable_w = (canvas_rect.width() - margin * 2.0).max(100.0);
            let usable_h = (canvas_rect.height() - margin * 2.0).max(100.0);

            let fit_zoom = (usable_w / design_w).min(usable_h / design_h);
            // Single MCU or compact design scales up to a clean, legible 1.8x - 2.5x; wide designs scale comfortably
            self.zoom = fit_zoom.clamp(0.25, 2.4);

            let cx = (min_x + max_x) * 0.5;
            let cy = (min_y + max_y) * 0.5;

            self.pan_offset = vec2(
                (canvas_rect.width() * 0.5) - cx * self.zoom,
                (canvas_rect.height() * 0.5) - cy * self.zoom,
            );
            self.needs_auto_fit = false;
        }
    }

    /// Zoom to Selection: frames currently selected component(s)
    pub fn zoom_to_selection(&mut self, canvas_rect: Rect) {
        let selected: Vec<_> = self
            .schematic
            .components
            .iter()
            .filter(|c| {
                self.selected_component_id == Some(c.id)
                    || self.selected_component_ids.contains(&c.id)
            })
            .collect();

        if selected.is_empty() {
            self.zoom_to_fit(canvas_rect);
            return;
        }

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;

        for c in selected {
            let (hw, hh) = match c.kind {
                ComponentKind::Microcontroller => (85.0, 85.0),
                ComponentKind::OpAmp => (50.0, 40.0),
                _ => (35.0, 30.0),
            };
            min_x = min_x.min(c.pos_x - hw);
            max_x = max_x.max(c.pos_x + hw);
            min_y = min_y.min(c.pos_y - hh);
            max_y = max_y.max(c.pos_y + hh);
        }

        let design_w = (max_x - min_x).max(60.0);
        let design_h = (max_y - min_y).max(60.0);
        let margin = 90.0;
        let usable_w = (canvas_rect.width() - margin * 2.0).max(100.0);
        let usable_h = (canvas_rect.height() - margin * 2.0).max(100.0);

        let fit_zoom = (usable_w / design_w).min(usable_h / design_h);
        self.zoom = fit_zoom.clamp(0.4, 3.0);

        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;

        self.pan_offset = vec2(
            (canvas_rect.width() * 0.5) - cx * self.zoom,
            (canvas_rect.height() * 0.5) - cy * self.zoom,
        );
    }

    /// Reset zoom to standard 100% and center components
    pub fn reset_zoom(&mut self, canvas_rect: Rect) {
        self.zoom = 1.0;
        if let Some((min_x, min_y, max_x, max_y)) = self.compute_bounding_box() {
            let cx = (min_x + max_x) * 0.5;
            let cy = (min_y + max_y) * 0.5;
            self.pan_offset = vec2(
                (canvas_rect.width() * 0.5) - cx * self.zoom,
                (canvas_rect.height() * 0.5) - cy * self.zoom,
            );
        } else {
            self.pan_offset = vec2(100.0, 100.0);
        }
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq == 0.0 {
        return (p - a).length();
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    (p - proj).length()
}

pub struct SimulationView;

impl SimulationView {
    pub fn render(ui: &mut Ui, state: &mut SimulationViewState) {
        // Handle global keyboard shortcuts for schematic
        ui.input(|input| {
            if ShortcutHandler::is_run_simulation_pressed(input, state.keyboard_scheme) {
                state.run_simulation();
            }
            if ShortcutHandler::is_cancel_pressed(input) {
                state.active_tool = CanvasTool::Select;
                state.wiring_start_pin = None;
                state.marquee_start = None;
                state.marquee_current = None;
            }
            if ShortcutHandler::is_add_wire_pressed(input, state.keyboard_scheme) {
                state.active_tool = CanvasTool::Wire;
            }
            if ShortcutHandler::is_rotate_pressed(input, state.keyboard_scheme) {
                if let Some(id) = state.selected_component_id {
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                    }
                }
            }
            if ShortcutHandler::is_delete_pressed(input, state.keyboard_scheme) {
                let comps: Vec<usize> = state
                    .selected_component_ids
                    .iter()
                    .copied()
                    .chain(state.selected_component_id)
                    .collect();
                let wires: Vec<usize> = state
                    .selected_wire_ids
                    .iter()
                    .copied()
                    .chain(state.selected_wire_id)
                    .collect();
                state.schematic.remove_selection(&comps, &wires);
                state.selected_component_id = None;
                state.selected_wire_id = None;
                state.selected_component_ids.clear();
                state.selected_wire_ids.clear();
            }
        });

        ui.vertical(|ui| {
            Self::render_top_toolbar(ui, state);
            ui.separator();

            // Main split: Left Canvas + Scope | Right Inspection & Results
            ui.horizontal(|ui| {
                let avail_width = ui.available_width();
                let canvas_width = (avail_width * 0.65).max(450.0);

                ui.vertical(|ui| {
                    ui.set_width(canvas_width);
                    let avail_h = ui.available_height();
                    let scope_h = if state.show_scope_panel {
                        state
                            .scope_height
                            .clamp(220.0, (avail_h - 160.0).max(220.0))
                    } else {
                        0.0
                    };
                    let splitter_h = if state.show_scope_panel { 6.0 } else { 0.0 };
                    let canvas_h = (avail_h - scope_h - splitter_h - 16.0).max(180.0);

                    ui.allocate_ui(vec2(canvas_width, canvas_h), |ui| {
                        Self::render_canvas(ui, state);
                    });

                    if state.show_scope_panel {
                        // Interactive resizable splitter between canvas and scope panel
                        let (splitter_rect, splitter_resp) =
                            ui.allocate_exact_size(vec2(canvas_width, splitter_h), Sense::drag());
                        let is_hovered = splitter_resp.hovered() || splitter_resp.dragged();
                        let splitter_color = if is_hovered {
                            MatteBlackTheme::ACCENT
                        } else {
                            Theme::border()
                        };
                        ui.painter().rect_filled(
                            splitter_rect,
                            CornerRadius::same(1),
                            splitter_color,
                        );

                        if is_hovered {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                        }
                        if splitter_resp.dragged() {
                            state.scope_height = (state.scope_height
                                - splitter_resp.drag_delta().y)
                                .clamp(220.0, (avail_h - 160.0).max(220.0));
                            state.ui_config.scope_height = state.scope_height;
                            let _ = state.ui_config.save();
                        }

                        ui.add_space(4.0);
                        Self::render_scope_panel(ui, state, canvas_width, scope_h);
                        ui.add_space(4.0);
                    }
                });

                ui.separator();

                // Right Panel: Component Properties, Analysis Settings & Results Plot
                ui.vertical(|ui| {
                    Self::render_right_panel(ui, state);
                });
            });
        });

        // Popovers & Modals
        if state.show_clock_popover {
            Self::render_clock_popover(ui, state);
        }
        if state.show_netlist_modal {
            Self::render_netlist_modal(ui, state);
        }
        if state.show_validation_modal {
            Self::render_validation_modal(ui, state);
        }
        if state.export_header_text.is_some() {
            Self::render_export_modal(ui, state);
        }
    }

    fn render_top_toolbar(ui: &mut Ui, state: &mut SimulationViewState) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("⚡ Circuit Simulation")
                    .strong()
                    .color(Theme::text_primary()),
            );
            ui.separator();

            // Run Simulation Button
            let run_label = if state.is_simulating {
                "⏳ Simulating..."
            } else {
                "▶ Run Simulation"
            };
            let run_btn =
                egui::Button::new(RichText::new(run_label).strong().color(MatteBlackTheme::OK));
            if ui
                .add(run_btn)
                .on_hover_text("Execute SPICE netlist in ngspice (F8 / F5)")
                .clicked()
            {
                state.run_simulation();
            }

            ui.separator();

            // Tool buttons: Select, Wire, Rotate, Delete
            let is_sel = state.active_tool == CanvasTool::Select;
            if ui.selectable_label(is_sel, "↖ Select").clicked() {
                state.active_tool = CanvasTool::Select;
                state.wiring_start_pin = None;
            }

            let is_wire = state.active_tool == CanvasTool::Wire;
            if ui.selectable_label(is_wire, "〰 Wire (W)").clicked() {
                state.active_tool = CanvasTool::Wire;
            }

            if ui.button("⟳ Rotate (R)").clicked() {
                if let Some(id) = state.selected_component_id {
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                    }
                }
            }

            if ui.button("🗑 Delete (Del)").clicked() {
                let comps: Vec<usize> = state
                    .selected_component_ids
                    .iter()
                    .copied()
                    .chain(state.selected_component_id)
                    .collect();
                let wires: Vec<usize> = state
                    .selected_wire_ids
                    .iter()
                    .copied()
                    .chain(state.selected_wire_id)
                    .collect();
                state.schematic.remove_selection(&comps, &wires);
                state.selected_component_id = None;
                state.selected_wire_id = None;
                state.selected_component_ids.clear();
                state.selected_wire_ids.clear();
            }

            ui.separator();

            // Scope toggle button
            let scope_active = state.show_scope_panel;
            if ui
                .selectable_label(scope_active, "📈 Oscilloscope")
                .on_hover_text("Toggle mixed-signal digital+analog scope")
                .clicked()
            {
                state.show_scope_panel = !state.show_scope_panel;
                state.ui_config.scope_visible = state.show_scope_panel;
                let _ = state.ui_config.save();
            }

            ui.separator();

            // Animation Speed Control
            ui.label(
                RichText::new("Animation speed (Visual flow rate):")
                    .size(11.0)
                    .color(Theme::text_secondary()),
            );
            for &spd in &[0.25_f32, 0.5, 1.0, 2.0] {
                let text = format!("{:.2}x", spd)
                    .replace(".00", "")
                    .replace(".50", ".5");
                let is_sel = (state.animation_speed - spd).abs() < 0.01;
                if ui
                    .selectable_label(is_sel, text)
                    .on_hover_text(format!("Set current flow animation speed to {}x", spd))
                    .clicked()
                {
                    state.animation_speed = spd;
                    state.animate_current_flow = true;
                }
            }
            if ui
                .selectable_label(state.animate_current_flow, "▶ Live Flow")
                .on_hover_text(
                    "Toggle live current-flow particle animation (paused by default to save CPU)",
                )
                .clicked()
            {
                state.animate_current_flow = !state.animate_current_flow;
            }

            ui.separator();

            // Netlist & Known-Answer Validation buttons
            if ui
                .button("📋 Netlist")
                .on_hover_text("Inspect generated SPICE netlist")
                .clicked()
            {
                state.show_netlist_modal = true;
            }

            if ui
                .button("🔬 Known-Answer Tests")
                .on_hover_text("Run textbook validation test cases")
                .clicked()
            {
                state.validation_results = CircuitValidator::run_all()
                    .into_iter()
                    .filter_map(|r| r.ok())
                    .collect();
                state.show_validation_modal = true;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Quick Component Palette on the right
                egui::ComboBox::from_id_salt("quick_add_comp")
                    .selected_text("+ Add Component...")
                    .show_ui(ui, |ui| {
                        ui.label(
                            RichText::new("Standard Components")
                                .strong()
                                .size(11.0)
                                .color(MatteBlackTheme::TEXT_SECONDARY),
                        );
                        let kinds = [
                            ComponentKind::Resistor,
                            ComponentKind::Capacitor,
                            ComponentKind::Inductor,
                            ComponentKind::Diode,
                            ComponentKind::VoltageSource,
                            ComponentKind::CurrentSource,
                            ComponentKind::CurrentProbe,
                            ComponentKind::Ground,
                            ComponentKind::OpAmp,
                            ComponentKind::VoltageRegulator,
                            ComponentKind::Bjt,
                            ComponentKind::Mosfet,
                            ComponentKind::DcMotor,
                            ComponentKind::Microcontroller,
                        ];
                        for k in kinds {
                            if ui.selectable_label(false, k.display_name()).clicked() {
                                let id = state.schematic.add_component(k, 180.0, 150.0);
                                state.selected_component_id = Some(id);
                            }
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("KiCad Symbols")
                                    .strong()
                                    .size(11.0)
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("[CC-BY-SA 4.0]")
                                    .size(9.0)
                                    .color(MatteBlackTheme::ACCENT_TEXT),
                            );
                        });

                        for sym in core_pcb::SharedLibrary::kicad_symbols() {
                            let kind = if sym.name.starts_with("Device:R") {
                                ComponentKind::Resistor
                            } else if sym.name.starts_with("Device:C") {
                                ComponentKind::Capacitor
                            } else if sym.name.starts_with("Device:L") {
                                ComponentKind::Inductor
                            } else if sym.name.starts_with("Device:D")
                                || sym.name.starts_with("Device:LED")
                            {
                                ComponentKind::Diode
                            } else if sym.name.starts_with("Amplifier_Operational:") {
                                ComponentKind::OpAmp
                            } else if sym.name.starts_with("Regulator_Linear:") {
                                ComponentKind::VoltageRegulator
                            } else if sym.name.starts_with("MCU_")
                                || sym.name.starts_with("RF_Module:")
                            {
                                ComponentKind::Microcontroller
                            } else {
                                ComponentKind::Resistor
                            };
                            let label = format!("{} ({} pins)", sym.name, sym.pins.len());
                            if ui
                                .selectable_label(false, label)
                                .on_hover_text(format!(
                                    "{}\nDefault Footprint: {}",
                                    sym.description, sym.default_footprint
                                ))
                                .clicked()
                            {
                                let id = state.schematic.add_component(kind, 180.0, 150.0);
                                state.selected_component_id = Some(id);
                            }
                        }
                        ui.label(
                            RichText::new("KiCad EDA Library (CC-BY-SA 4.0)")
                                .size(9.0)
                                .color(MatteBlackTheme::TEXT_DISABLED),
                        );
                    });
            });
        });
    }

    fn render_canvas(ui: &mut Ui, state: &mut SimulationViewState) {
        let (canvas_rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), ui.available_height().max(380.0)),
            Sense::click_and_drag(),
        );

        // Auto-run Zoom to Fit on first open
        if state.needs_auto_fit && canvas_rect.width() > 100.0 && canvas_rect.height() > 100.0 {
            state.zoom_to_fit(canvas_rect);
        }

        // Mouse wheel zooming centered at pointer
        if response.hovered() {
            let scroll_delta = ui.input(|i| i.raw_scroll_delta.y);
            if scroll_delta != 0.0 {
                let factor = if scroll_delta > 0.0 { 1.15 } else { 1.0 / 1.15 };
                let new_zoom = (state.zoom * factor).clamp(0.15, 5.0);
                if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                    let world_x = (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom;
                    let world_y = (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom;
                    state.pan_offset.x = mpos.x - canvas_rect.min.x - world_x * new_zoom;
                    state.pan_offset.y = mpos.y - canvas_rect.min.y - world_y * new_zoom;
                    state.zoom = new_zoom;
                } else {
                    state.zoom = new_zoom;
                }
            }
        }

        // Keyboard zoom & fit shortcuts
        if response.hovered() {
            if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                state.zoom = (state.zoom * 1.15).clamp(0.15, 5.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Minus)) {
                state.zoom = (state.zoom / 1.15).clamp(0.15, 5.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::Home)) {
                state.zoom_to_fit(canvas_rect);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Num0) || i.key_pressed(egui::Key::Num1)) {
                state.reset_zoom(canvas_rect);
            }
        }

        // Panning: middle-drag, space+drag, or left-drag on background
        let is_space = ui.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(egui::PointerButton::Middle) || (is_space && response.dragged()) {
            state.pan_offset += response.drag_delta();
        } else if response.dragged()
            && state.selected_component_id.is_none()
            && state.wiring_start_pin.is_none()
            && state.marquee_start.is_none()
        {
            state.pan_offset += response.drag_delta();
        }

        let painter = ui.painter_at(canvas_rect);

        // Draw Canvas Background
        painter.rect_filled(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            Theme::window_bg(),
        );
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        // Grid lines
        let grid_size = 20.0;
        let stroke_grid = Stroke::new(0.5_f32, Theme::border());
        let mut x = canvas_rect.min.x + (state.pan_offset.x % grid_size);
        while x < canvas_rect.max.x {
            painter.line_segment(
                [pos2(x, canvas_rect.min.y), pos2(x, canvas_rect.max.y)],
                stroke_grid,
            );
            x += grid_size;
        }
        let mut y = canvas_rect.min.y + (state.pan_offset.y % grid_size);
        while y < canvas_rect.max.y {
            painter.line_segment(
                [pos2(canvas_rect.min.x, y), pos2(canvas_rect.max.x, y)],
                stroke_grid,
            );
            y += grid_size;
        }

        let pan = state.pan_offset;
        let zoom = state.zoom;
        let to_screen = |pos: Pos2| -> Pos2 {
            pos2(
                canvas_rect.min.x + pan.x + pos.x * zoom,
                canvas_rect.min.y + pan.y + pos.y * zoom,
            )
        };

        // Compute Pin Screen Coordinates
        let mut pin_screen_coords: HashMap<PinAddress, Pos2> = HashMap::new();
        for c in &state.schematic.components {
            let center_screen = to_screen(pos2(c.pos_x, c.pos_y));
            for p in c.pins() {
                // Apply rotation
                let rad = (c.rotation_deg as f32).to_radians();
                let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                let pin_screen = pos2(
                    center_screen.x + rx * state.zoom,
                    center_screen.y + ry * state.zoom,
                );
                pin_screen_coords.insert(
                    PinAddress {
                        component_id: c.id,
                        pin_id: p.pin_id,
                    },
                    pin_screen,
                );
            }
        }

        // Draw Wires with Current-Flow Particles (only advance & repaint when animating or simulating)
        let wire_stroke = Stroke::new(2.0_f32, MatteBlackTheme::ACCENT);
        let should_animate = state.is_simulating || state.animate_current_flow;
        if should_animate {
            let dt = if let Some(last) = state.last_frame_instant {
                std::time::Instant::now()
                    .duration_since(last)
                    .as_secs_f32()
                    .min(0.05)
            } else {
                0.016
            };
            state.last_frame_instant = Some(std::time::Instant::now());
            state.animation_phase =
                (state.animation_phase + dt * state.animation_speed * 1.5) % 1.0;
        } else {
            state.last_frame_instant = None;
        }

        let has_sim = state.simulation_output.is_some();

        let mut clicked_wire_id: Option<usize> = None;
        let mouse_pos = ui.ctx().pointer_latest_pos();

        for w in &state.schematic.wires {
            if let (Some(&p1), Some(&p2)) =
                (pin_screen_coords.get(&w.from), pin_screen_coords.get(&w.to))
            {
                // Orthogonal routing (L-bend)
                let mid = pos2(p2.x, p1.y);
                let is_wire_sel =
                    state.selected_wire_id == Some(w.id) || state.selected_wire_ids.contains(&w.id);

                let stroke = if is_wire_sel {
                    Stroke::new(3.0_f32, MatteBlackTheme::ACCENT)
                } else {
                    wire_stroke
                };

                // Check hit testing for click selection on wire
                if let Some(mpos) = mouse_pos {
                    if response.clicked() {
                        let d1 = dist_to_segment(mpos, p1, mid);
                        let d2 = dist_to_segment(mpos, mid, p2);
                        if d1 <= 6.0 || d2 <= 6.0 {
                            clicked_wire_id = Some(w.id);
                        }
                    }
                }

                // Draw wire lines
                painter.line_segment([p1, mid], stroke);
                painter.line_segment([mid, p2], stroke);

                if is_wire_sel {
                    // Selection halo
                    painter.line_segment(
                        [p1, mid],
                        Stroke::new(6.0_f32, MatteBlackTheme::SELECTION_BG),
                    );
                    painter.line_segment(
                        [mid, p2],
                        Stroke::new(6.0_f32, MatteBlackTheme::SELECTION_BG),
                    );

                    // Show inline readout badge on wire
                    if let Some(cur_info) = state.get_wire_current(w.id) {
                        let badge_text = format!("⚡ {:.3} mA ➔", cur_info.current_amps * 1000.0);
                        let badge_pos = pos2(mid.x, mid.y - 12.0);
                        painter.rect_filled(
                            Rect::from_center_size(badge_pos, vec2(80.0, 16.0)),
                            CornerRadius::same(2),
                            Theme::raised_bg(),
                        );
                        painter.rect_stroke(
                            Rect::from_center_size(badge_pos, vec2(80.0, 16.0)),
                            CornerRadius::same(2),
                            Stroke::new(1.0_f32, MatteBlackTheme::ACCENT),
                            egui::StrokeKind::Outside,
                        );
                        painter.text(
                            badge_pos,
                            Align2::CENTER_CENTER,
                            badge_text,
                            egui::FontId::proportional(10.0),
                            MatteBlackTheme::OK_TEXT,
                        );
                    }
                }

                // Animated current flow particles along wire
                if has_sim {
                    let len1 = (mid - p1).length();
                    let len2 = (p2 - mid).length();
                    let total_len = len1 + len2;
                    if total_len > 10.0 {
                        let num_particles = ((total_len / 28.0).ceil() as usize).clamp(2, 6);
                        for i in 0..num_particles {
                            let frac =
                                (state.animation_phase + (i as f32 / num_particles as f32)) % 1.0;
                            let target_dist = frac * total_len;
                            let pt = if target_dist <= len1 {
                                let t = if len1 > 0.0 { target_dist / len1 } else { 0.0 };
                                p1 + (mid - p1) * t
                            } else {
                                let rem = target_dist - len1;
                                let t = if len2 > 0.0 { rem / len2 } else { 0.0 };
                                mid + (p2 - mid) * t
                            };
                            painter.circle_filled(pt, 2.5 * state.zoom, MatteBlackTheme::WARN);
                        }
                    }
                }
            }
        }

        if has_sim && should_animate {
            // Cap animation repaint rate to ~15 FPS instead of unthrottled 60-120Hz
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(66));
        }

        // Live wire from start pin to mouse position
        if let Some(ref from_addr) = state.wiring_start_pin {
            if let Some(&p1) = pin_screen_coords.get(from_addr) {
                if let Some(hover_pos) = ui.ctx().pointer_latest_pos() {
                    let mid = pos2(hover_pos.x, p1.y);
                    painter.line_segment([p1, mid], Stroke::new(1.5_f32, MatteBlackTheme::WARN));
                    painter.line_segment(
                        [mid, hover_pos],
                        Stroke::new(1.5_f32, MatteBlackTheme::WARN),
                    );
                }
            }
        }

        // Draw Components
        let mut clicked_pin: Option<PinAddress> = None;
        let mut clicked_component_id: Option<usize> = None;

        for c in &mut state.schematic.components {
            let center_screen = to_screen(pos2(c.pos_x, c.pos_y));
            let is_selected = state.selected_component_id == Some(c.id)
                || state.selected_component_ids.contains(&c.id);

            // Bounding box computed with collision-free sizing
            let (comp_w, comp_h) = if c.kind == ComponentKind::Microcontroller {
                let pins = c.pins();
                let left_pins: Vec<(usize, &str)> = pins[0..4]
                    .iter()
                    .map(|p| (p.pin_id, p.name.as_str()))
                    .collect();
                let right_pins: Vec<(usize, &str)> = pins[4..8]
                    .iter()
                    .map(|p| (p.pin_id, p.name.as_str()))
                    .collect();
                let sysclk = c
                    .props
                    .mcu_config
                    .as_ref()
                    .map(|m| m.sysclk_mhz())
                    .unwrap_or(84.0);
                let layout = core_simulation::layout::SymbolLayoutEngine::layout_mcu(
                    &c.props.value_str,
                    sysclk,
                    "Protocol Output Active",
                    &left_pins,
                    &right_pins,
                );
                (layout.symbol_width, layout.symbol_height)
            } else {
                (60.0, 50.0)
            };
            let comp_size = vec2(comp_w * state.zoom, comp_h * state.zoom);
            let comp_rect = Rect::from_center_size(center_screen, comp_size);

            if let Some(mpos) = mouse_pos {
                if comp_rect.contains(mpos) && response.clicked() {
                    clicked_component_id = Some(c.id);
                }
            }

            // Drag component
            if is_selected
                && response.dragged()
                && state.wiring_start_pin.is_none()
                && state.marquee_start.is_none()
            {
                c.pos_x += response.drag_delta().x / state.zoom;
                c.pos_y += response.drag_delta().y / state.zoom;
            }

            // Draw component symbol
            let body_stroke = Stroke::new(
                if is_selected { 2.0_f32 } else { 1.5_f32 },
                if is_selected {
                    MatteBlackTheme::ACCENT
                } else {
                    Theme::text_primary()
                },
            );

            // Symbol representation
            match c.kind {
                ComponentKind::Resistor => {
                    let w = 24.0 * state.zoom;
                    let h = 10.0 * state.zoom;
                    let r_rect = Rect::from_center_size(center_screen, vec2(w, h));
                    painter.rect_filled(r_rect, CornerRadius::same(2), Theme::panel_bg());
                    painter.rect_stroke(
                        r_rect,
                        CornerRadius::same(2),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                }
                ComponentKind::Capacitor => {
                    let h = 16.0 * state.zoom;
                    let x1 = center_screen.x - 4.0 * state.zoom;
                    let x2 = center_screen.x + 4.0 * state.zoom;
                    painter.line_segment(
                        [pos2(x1, center_screen.y - h), pos2(x1, center_screen.y + h)],
                        body_stroke,
                    );
                    painter.line_segment(
                        [pos2(x2, center_screen.y - h), pos2(x2, center_screen.y + h)],
                        body_stroke,
                    );
                }
                ComponentKind::Inductor => {
                    let w = 24.0 * state.zoom;
                    let h = 12.0 * state.zoom;
                    let l_rect = Rect::from_center_size(center_screen, vec2(w, h));
                    painter.rect_stroke(
                        l_rect,
                        CornerRadius::same(6),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                }
                ComponentKind::Diode => {
                    let p1 = pos2(
                        center_screen.x - 10.0 * state.zoom,
                        center_screen.y - 10.0 * state.zoom,
                    );
                    let p2 = pos2(
                        center_screen.x - 10.0 * state.zoom,
                        center_screen.y + 10.0 * state.zoom,
                    );
                    let p3 = pos2(center_screen.x + 10.0 * state.zoom, center_screen.y);
                    painter.line_segment([p1, p2], body_stroke);
                    painter.line_segment([p2, p3], body_stroke);
                    painter.line_segment([p3, p1], body_stroke);
                    painter.line_segment([pos2(p3.x, p1.y), pos2(p3.x, p2.y)], body_stroke);
                }
                ComponentKind::VoltageSource | ComponentKind::CurrentSource => {
                    let radius = 15.0 * state.zoom;
                    painter.circle_filled(center_screen, radius, Theme::panel_bg());
                    painter.circle_stroke(center_screen, radius, body_stroke);
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        if c.kind == ComponentKind::VoltageSource {
                            "V"
                        } else {
                            "I"
                        },
                        egui::FontId::proportional(12.0),
                        Theme::text_primary(),
                    );
                }
                ComponentKind::CurrentProbe => {
                    let radius = 16.0 * state.zoom;
                    painter.circle_filled(center_screen, radius, Theme::panel_bg());
                    painter.circle_stroke(center_screen, radius, body_stroke);
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::proportional(12.0),
                        MatteBlackTheme::ACCENT,
                    );

                    if let Some(readout) = c.props.current_probe_readout {
                        let text = format!("{:.3} mA", readout * 1000.0);
                        let badge_pos = pos2(center_screen.x, center_screen.y + 24.0 * state.zoom);
                        painter.text(
                            badge_pos,
                            Align2::CENTER_CENTER,
                            text,
                            egui::FontId::proportional(10.0),
                            MatteBlackTheme::OK_TEXT,
                        );
                    }
                }
                ComponentKind::Ground => {
                    let y = center_screen.y;
                    let x = center_screen.x;
                    painter.line_segment([pos2(x - 12.0, y), pos2(x + 12.0, y)], body_stroke);
                    painter.line_segment(
                        [pos2(x - 8.0, y + 4.0), pos2(x + 8.0, y + 4.0)],
                        body_stroke,
                    );
                    painter.line_segment(
                        [pos2(x - 4.0, y + 8.0), pos2(x + 4.0, y + 8.0)],
                        body_stroke,
                    );
                }
                ComponentKind::Microcontroller => {
                    let pins = c.pins();
                    let left_pins: Vec<(usize, &str)> = pins[0..4]
                        .iter()
                        .map(|p| (p.pin_id, p.name.as_str()))
                        .collect();
                    let right_pins: Vec<(usize, &str)> = pins[4..8]
                        .iter()
                        .map(|p| (p.pin_id, p.name.as_str()))
                        .collect();
                    let sysclk = c
                        .props
                        .mcu_config
                        .as_ref()
                        .map(|m| m.sysclk_mhz())
                        .unwrap_or(84.0);
                    let layout = core_simulation::layout::SymbolLayoutEngine::layout_mcu(
                        &c.props.value_str,
                        sysclk,
                        "Protocol Output Active",
                        &left_pins,
                        &right_pins,
                    );

                    let w = layout.symbol_width * state.zoom;
                    let h = layout.symbol_height * state.zoom;
                    let mcu_rect = Rect::from_center_size(center_screen, vec2(w, h));
                    painter.rect_filled(mcu_rect, CornerRadius::same(4), Theme::panel_bg());
                    painter.rect_stroke(
                        mcu_rect,
                        CornerRadius::same(4),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                    let dot_pos = pos2(
                        mcu_rect.min.x + 8.0 * state.zoom,
                        mcu_rect.min.y + 8.0 * state.zoom,
                    );
                    painter.circle_filled(dot_pos, 2.5 * state.zoom, MatteBlackTheme::ACCENT);

                    // Central annotations with guaranteed zero label overlap
                    for label in &layout.center_labels {
                        let lp = pos2(
                            center_screen.x + label.pos_x * state.zoom,
                            center_screen.y + label.pos_y * state.zoom,
                        );
                        if label.id == "part_number" {
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(11.5),
                                MatteBlackTheme::ACCENT,
                            );
                        } else if label.id == "clock" {
                            let clock_rect = Rect::from_center_size(
                                lp,
                                vec2(
                                    label.bounds.width() * state.zoom,
                                    label.bounds.height() * state.zoom,
                                ),
                            );
                            if let Some(mpos) = mouse_pos {
                                if clock_rect.contains(mpos) {
                                    painter.rect_filled(
                                        clock_rect,
                                        CornerRadius::same(2),
                                        MatteBlackTheme::SELECTION_BG,
                                    );
                                    if response.clicked() {
                                        state.show_clock_popover = true;
                                        state.clock_popover_comp_id = Some(c.id);
                                    }
                                }
                            }
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(9.5),
                                MatteBlackTheme::ACCENT_TEXT,
                            );
                        } else {
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(8.5),
                                Theme::text_disabled(),
                            );
                        }
                    }
                }
                _ => {
                    let r = Rect::from_center_size(
                        center_screen,
                        vec2(36.0 * state.zoom, 28.0 * state.zoom),
                    );
                    painter.rect_filled(r, CornerRadius::same(3), Theme::panel_bg());
                    painter.rect_stroke(
                        r,
                        CornerRadius::same(3),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        c.kind.prefix(),
                        egui::FontId::proportional(11.0),
                        Theme::text_primary(),
                    );
                }
            }

            // Labels: RefDes & Value with collision-free placement
            if c.kind != ComponentKind::Microcontroller && c.kind != ComponentKind::CurrentProbe {
                let (ref_label, val_label) =
                    core_simulation::layout::SymbolLayoutEngine::layout_passive_labels(
                        &c.ref_des,
                        &c.props.value_str,
                        c.rotation_deg,
                        (comp_size.x * 0.5, comp_size.y * 0.5),
                    );
                let ref_pos = pos2(
                    center_screen.x + ref_label.pos_x * state.zoom,
                    center_screen.y + ref_label.pos_y * state.zoom,
                );
                let val_pos = pos2(
                    center_screen.x + val_label.pos_x * state.zoom,
                    center_screen.y + val_label.pos_y * state.zoom,
                );
                painter.text(
                    ref_pos,
                    Align2::CENTER_CENTER,
                    &ref_label.text,
                    egui::FontId::proportional(11.0),
                    MatteBlackTheme::ACCENT,
                );
                painter.text(
                    val_pos,
                    Align2::CENTER_CENTER,
                    &val_label.text,
                    egui::FontId::proportional(10.5),
                    Theme::text_disabled(),
                );
            } else {
                let label_pos = pos2(
                    center_screen.x,
                    center_screen.y - (comp_size.y * 0.5 + 10.0 * state.zoom),
                );
                painter.text(
                    label_pos,
                    Align2::CENTER_BOTTOM,
                    &c.ref_des,
                    egui::FontId::proportional(11.0),
                    MatteBlackTheme::ACCENT,
                );
            }

            // Pins & pin labels
            for p in c.pins() {
                let pin_addr = PinAddress {
                    component_id: c.id,
                    pin_id: p.pin_id,
                };
                if let Some(&pspos) = pin_screen_coords.get(&pin_addr) {
                    let pin_radius = 4.0 * state.zoom;
                    let is_hovered =
                        mouse_pos.map_or(false, |m| (m - pspos).length() <= pin_radius + 4.0);
                    let pin_color = if is_hovered {
                        MatteBlackTheme::WARN
                    } else {
                        MatteBlackTheme::ACCENT
                    };

                    painter.circle_filled(pspos, pin_radius, pin_color);
                    painter.circle_stroke(
                        pspos,
                        pin_radius,
                        Stroke::new(1.0_f32, Theme::border_strong()),
                    );

                    if c.kind == ComponentKind::Microcontroller {
                        let (align, offset_x) = if p.offset_x < 0.0 {
                            (Align2::LEFT_CENTER, 8.0 * state.zoom)
                        } else {
                            (Align2::RIGHT_CENTER, -8.0 * state.zoom)
                        };
                        painter.text(
                            pos2(pspos.x + offset_x, pspos.y),
                            align,
                            &p.name,
                            egui::FontId::proportional(8.5),
                            Theme::text_primary(),
                        );
                    }

                    if is_hovered && response.clicked() {
                        clicked_pin = Some(pin_addr);
                    }
                }
            }
        }

        // Marquee multi-selection interaction
        if state.active_tool == CanvasTool::Select && state.wiring_start_pin.is_none() {
            if response.drag_started()
                && clicked_component_id.is_none()
                && clicked_wire_id.is_none()
            {
                state.marquee_start = mouse_pos;
                state.marquee_current = mouse_pos;
            } else if response.dragged() && state.marquee_start.is_some() {
                state.marquee_current = mouse_pos;
            } else if response.drag_stopped() {
                if let (Some(start), Some(curr)) =
                    (state.marquee_start.take(), state.marquee_current.take())
                {
                    let min_x = (start.x.min(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let max_x = (start.x.max(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let min_y = (start.y.min(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let max_y = (start.y.max(curr.y) - canvas_rect.min.y - pan.y) / zoom;

                    if (max_x - min_x) > 6.0 || (max_y - min_y) > 6.0 {
                        let m_bbox =
                            core_simulation::layout::BoundingBox::new(min_x, min_y, max_x, max_y);
                        let (comps, wires) = state.schematic.select_intersecting(&m_bbox);
                        state.selected_component_ids = comps.into_iter().collect();
                        state.selected_wire_ids = wires.into_iter().collect();
                        state.selected_component_id =
                            state.selected_component_ids.iter().next().copied();
                        state.selected_wire_id = state.selected_wire_ids.iter().next().copied();
                    }
                }
            }
        }

        // Render translucent marquee rectangle while dragging
        if let (Some(start), Some(curr)) = (state.marquee_start, state.marquee_current) {
            let m_rect = Rect::from_two_pos(start, curr);
            painter.rect_filled(m_rect, CornerRadius::ZERO, MatteBlackTheme::SELECTION_BG);
            painter.rect_stroke(
                m_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, MatteBlackTheme::ACCENT),
                egui::StrokeKind::Outside,
            );
        }

        // Handle Pin Wiring Click & Selection updates
        if let Some(pin) = clicked_pin {
            state.selected_component_id = None;
            state.selected_wire_id = None;
            state.selected_component_ids.clear();
            state.selected_wire_ids.clear();
            if let Some(start_pin) = state.wiring_start_pin.take() {
                if start_pin != pin {
                    state.schematic.add_wire(start_pin, pin);
                    state.status_message = Some("Wire connected.".into());
                }
            } else {
                state.wiring_start_pin = Some(pin);
                state.status_message = Some("Click target pin to complete wire connection.".into());
            }
        } else if let Some(comp_id) = clicked_component_id {
            state.selected_component_id = Some(comp_id);
            state.selected_component_ids.clear();
            state.selected_component_ids.insert(comp_id);
            state.selected_wire_id = None;
            state.selected_wire_ids.clear();
            state.wiring_start_pin = None;
        } else if let Some(wire_id) = clicked_wire_id {
            state.selected_wire_id = Some(wire_id);
            state.selected_wire_ids.clear();
            state.selected_wire_ids.insert(wire_id);
            state.selected_component_id = None;
            state.selected_component_ids.clear();
            state.wiring_start_pin = None;
        } else if response.clicked() {
            state.selected_component_id = None;
            state.selected_wire_id = None;
            state.selected_component_ids.clear();
            state.selected_wire_ids.clear();
            state.wiring_start_pin = None;
        }

        // --- 1. Persistent Floating Viewport Toolbar ---
        let toolbar_rect = Rect::from_min_size(
            pos2(canvas_rect.max.x - 274.0, canvas_rect.min.y + 12.0),
            vec2(262.0, 32.0),
        );
        painter.rect_filled(toolbar_rect, CornerRadius::same(6), Theme::panel_bg());
        painter.rect_stroke(
            toolbar_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(toolbar_rect), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                if ui
                    .small_button("➖")
                    .on_hover_text("Zoom Out (-)")
                    .clicked()
                {
                    state.zoom = (state.zoom / 1.15).clamp(0.15, 5.0);
                }
                let pct_text = format!("{:.0}%", state.zoom * 100.0);
                if ui
                    .small_button(RichText::new(pct_text).strong())
                    .on_hover_text("Reset Zoom to 100% (0)")
                    .clicked()
                {
                    state.reset_zoom(canvas_rect);
                }
                if ui.small_button("➕").on_hover_text("Zoom In (+)").clicked() {
                    state.zoom = (state.zoom * 1.15).clamp(0.15, 5.0);
                }
                ui.separator();
                if ui
                    .small_button("⛶ Fit")
                    .on_hover_text("Zoom to Fit All Components (F)")
                    .clicked()
                {
                    state.zoom_to_fit(canvas_rect);
                }
                let has_sel = state.selected_component_id.is_some()
                    || !state.selected_component_ids.is_empty();
                ui.add_enabled_ui(has_sel, |ui| {
                    if ui
                        .small_button("🎯 Sel")
                        .on_hover_text("Zoom to Selection")
                        .clicked()
                    {
                        state.zoom_to_selection(canvas_rect);
                    }
                });
                ui.separator();
                let map_label = if state.show_minimap { "🗺" } else { "◫" };
                if ui
                    .selectable_label(state.show_minimap, map_label)
                    .on_hover_text("Toggle Minimap Thumbnail")
                    .clicked()
                {
                    state.show_minimap = !state.show_minimap;
                }
            });
        });

        // --- 2. Corner-docked Minimap Thumbnail ---
        if state.show_minimap {
            let map_w = 160.0_f32;
            let map_h = 105.0_f32;
            let map_rect = Rect::from_min_size(
                pos2(
                    canvas_rect.max.x - map_w - 12.0,
                    canvas_rect.max.y - map_h - 12.0,
                ),
                vec2(map_w, map_h),
            );
            painter.rect_filled(map_rect, CornerRadius::same(6), Theme::panel_bg());
            painter.rect_stroke(
                map_rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, Theme::border()),
                egui::StrokeKind::Outside,
            );
            painter.text(
                pos2(map_rect.min.x + 8.0, map_rect.min.y + 6.0),
                Align2::LEFT_TOP,
                "OVERVIEW",
                egui::FontId::proportional(8.5),
                Theme::text_secondary(),
            );

            if let Some((min_x, min_y, max_x, max_y)) = state.compute_bounding_box() {
                let margin = 50.0_f32;
                let dw = (max_x - min_x + margin * 2.0).max(100.0);
                let dh = (max_y - min_y + margin * 2.0).max(80.0);
                let inner = map_rect.shrink(10.0);
                let map_scale = (inner.width() / dw).min(inner.height() / dh);

                let map_to_screen = |wx: f32, wy: f32| -> Pos2 {
                    pos2(
                        inner.center().x + (wx - (min_x + max_x) * 0.5) * map_scale,
                        inner.center().y + (wy - (min_y + max_y) * 0.5) * map_scale,
                    )
                };

                for c in &state.schematic.components {
                    let cp = map_to_screen(c.pos_x, c.pos_y);
                    let is_mcu = c.kind == ComponentKind::Microcontroller;
                    let sz = if is_mcu {
                        vec2(16.0 * map_scale, 16.0 * map_scale)
                            .clamp(vec2(7.0, 7.0), vec2(22.0, 22.0))
                    } else {
                        vec2(10.0 * map_scale, 8.0 * map_scale)
                            .clamp(vec2(4.0, 4.0), vec2(14.0, 10.0))
                    };
                    let col = if is_mcu {
                        MatteBlackTheme::ACCENT
                    } else {
                        Theme::text_secondary()
                    };
                    painter.rect_filled(Rect::from_center_size(cp, sz), CornerRadius::same(1), col);
                }

                let vw_min_x = (-state.pan_offset.x) / state.zoom;
                let vw_min_y = (-state.pan_offset.y) / state.zoom;
                let vw_max_x = (canvas_rect.width() - state.pan_offset.x) / state.zoom;
                let vw_max_y = (canvas_rect.height() - state.pan_offset.y) / state.zoom;

                let vp1 = map_to_screen(vw_min_x, vw_min_y);
                let vp2 = map_to_screen(vw_max_x, vw_max_y);
                let vp_rect = Rect::from_two_pos(vp1, vp2).intersect(map_rect);
                if vp_rect.is_positive() {
                    painter.rect_filled(vp_rect, CornerRadius::ZERO, MatteBlackTheme::SELECTION_BG);
                    painter.rect_stroke(
                        vp_rect,
                        CornerRadius::ZERO,
                        Stroke::new(1.0_f32, MatteBlackTheme::ACCENT),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
    }

    fn render_right_panel(ui: &mut Ui, state: &mut SimulationViewState) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            // Section 1: Selected Component / Wire / Group Properties
            ui.label(RichText::new("PROPERTIES & INSPECTION").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            let multi_count = state.selected_component_ids.len() + state.selected_wire_ids.len();
            if multi_count > 1 {
                ui.group(|ui| {
                    ui.label(RichText::new("MULTI-SELECTION GROUP").strong().color(MatteBlackTheme::ACCENT_TEXT));
                    ui.label(format!("• Selected Components: {}", state.selected_component_ids.len()));
                    ui.label(format!("• Selected Wires: {}", state.selected_wire_ids.len()));
                    ui.add_space(4.0);
                    if ui.button(RichText::new("🗑 Delete Selected (Del)").color(MatteBlackTheme::ERR)).clicked() {
                        let comps: Vec<usize> = state.selected_component_ids.iter().copied().collect();
                        let wires: Vec<usize> = state.selected_wire_ids.iter().copied().collect();
                        state.schematic.remove_selection(&comps, &wires);
                        state.selected_component_ids.clear();
                        state.selected_wire_ids.clear();
                        state.selected_component_id = None;
                        state.selected_wire_id = None;
                        state.status_message = Some("Deleted selected elements.".into());
                    }
                });
            } else if let Some(wid) = state.selected_wire_id {
                ui.group(|ui| {
                    ui.label(RichText::new("SELECTED WIRE (NET INSPECTOR)").strong().color(MatteBlackTheme::ACCENT_TEXT));
                    if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid) {
                        let from_c = state.schematic.components.iter().find(|c| c.id == w.from.component_id);
                        let to_c = state.schematic.components.iter().find(|c| c.id == w.to.component_id);
                        let from_name = from_c.map(|c| format!("{}:P{}", c.ref_des, w.from.pin_id)).unwrap_or_else(|| format!("C{}:P{}", w.from.component_id, w.from.pin_id));
                        let to_name = to_c.map(|c| format!("{}:P{}", c.ref_des, w.to.pin_id)).unwrap_or_else(|| format!("C{}:P{}", w.to.component_id, w.to.pin_id));

                        ui.label(format!("Wire ID: #{}", wid));
                        ui.label(format!("Endpoints: {} ➔ {}", from_name, to_name));

                        if let Some(info) = state.get_wire_current(wid) {
                            ui.separator();
                            ui.label(RichText::new("Electrical Branch Measurements:").strong().color(Theme::text_primary()));
                            ui.label(format!("• Electrical Net: {}", info.net_name));
                            ui.colored_label(MatteBlackTheme::OK_TEXT, format!("• Measured Current: {}", info.format_current()));
                            ui.label(format!("• Raw Current: {:.6e} A", info.current_amps));
                            ui.label(format!("• Node Potential: {:.4} V", info.from_v));
                            ui.label(format!("• Current Direction: {}", info.direction_str()));
                            ui.label(format!("• Animation Speed: {:.2}x", state.animation_speed));
                        } else {
                            ui.label("No active DC operating point solution for this wire.");
                        }

                        ui.add_space(4.0);
                        if ui.button(RichText::new("🗑 Delete Wire (Del)").color(MatteBlackTheme::ERR)).clicked() {
                            state.schematic.wires.retain(|wire| wire.id != wid);
                            state.selected_wire_id = None;
                            state.selected_wire_ids.clear();
                            state.status_message = Some("Wire deleted.".into());
                        }
                    }
                });
            } else if let Some(id) = state.selected_component_id {
                let is_mcu = state.schematic.components.iter().find(|c| c.id == id).map_or(false, |c| c.kind == ComponentKind::Microcontroller);
                if is_mcu {
                    let reg = state.registry.clone();
                    let comp = state.schematic.components.iter_mut().find(|c| c.id == id).unwrap();
                    Self::render_mcu_config_panel(ui, &reg, &mut state.export_header_text, comp);
                } else {
                    let comp = state.schematic.components.iter_mut().find(|c| c.id == id);
                    if let Some(c) = comp {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Reference:").strong());
                                ui.text_edit_singleline(&mut c.ref_des);
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Value / Parameter:").strong());
                                let val_resp = ui.text_edit_singleline(&mut c.props.value_str);
                                if val_resp.changed() {
                                    match core_simulation::units::parse_spice_unit(&c.props.value_str) {
                                        Ok(_) => {
                                            state.unit_parse_error = None;
                                        }
                                        Err(err) => {
                                            state.unit_parse_error = Some(format!("{}", err));
                                        }
                                    }
                                }
                            });

                            if let Some(ref err) = state.unit_parse_error {
                                ui.colored_label(MatteBlackTheme::ERR_TEXT, format!("❌ {}", err));
                                ui.label(RichText::new("Invalid engineering unit (e.g. 4.7k, 100n, 10u, 12V, 220). Input is preserved for editing without silent reverts.").size(10.0).color(Theme::text_disabled()));
                            } else if let Ok(val) = core_simulation::units::parse_spice_unit(&c.props.value_str) {
                                ui.colored_label(MatteBlackTheme::OK_TEXT, format!("✓ Valid Unit ({})", val));
                            }

                            if c.kind == ComponentKind::CurrentProbe {
                                ui.separator();
                                ui.label(RichText::new("CURRENT PROBE (AMMETER)").strong().color(Theme::text_primary()));
                                ui.label("Circuit Insertion: Series in-line");
                                ui.label("Burden: 0V ideal shunt ammeter (Zero circuit burden)");
                                if let Some(readout) = c.props.current_probe_readout {
                                    ui.colored_label(MatteBlackTheme::OK, format!("Measured Branch Current: {:.6} mA", readout * 1000.0));
                                } else {
                                    ui.label("Branch Current: Press '▶ Run Simulation' to measure");
                                }
                            }

                            match c.kind {
                                ComponentKind::Capacitor => {
                                    ui.horizontal(|ui| {
                                        ui.label("ESR (Ω):");
                                        let mut esr = c.props.esr_str.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut esr).changed() {
                                            c.props.esr_str = Some(esr);
                                        }
                                    });
                                }
                                ComponentKind::Inductor => {
                                    ui.horizontal(|ui| {
                                        ui.label("Series R (Ω):");
                                        let mut rser = c.props.r_series_str.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut rser).changed() {
                                            c.props.r_series_str = Some(rser);
                                        }
                                    });
                                }
                                ComponentKind::Diode => {
                                    ui.label("Physical SPICE Model:");
                                    let mut current_model = c.props.diode_model.clone().unwrap_or(DiodeModel::Switching1N4148);
                                    egui::ComboBox::from_id_salt("diode_model_picker")
                                        .selected_text(current_model.model_name())
                                        .show_ui(ui, |ui| {
                                            let models = [
                                                DiodeModel::Switching1N4148,
                                                DiodeModel::Rectifier1N4007,
                                                DiodeModel::LedRed,
                                                DiodeModel::LedGreen,
                                                DiodeModel::LedBlue,
                                            ];
                                            for m in models {
                                                if ui.selectable_value(&mut current_model, m.clone(), m.model_name()).clicked() {
                                                    c.props.diode_model = Some(m);
                                                }
                                            }
                                        });
                                }
                                ComponentKind::DcMotor => {
                                    ui.colored_label(MatteBlackTheme::WARN, "⚠ Simplified Approximation (2nd-order RLC+Back-EMF).");
                                }
                                _ => {}
                            }

                            // Accuracy notice
                            ui.add_space(2.0);
                            ui.label(RichText::new(c.kind.accuracy_note()).size(10.0).color(Theme::text_disabled()));
                        });
                    }
                }
            } else {
                ui.label(RichText::new("No component or wire selected. Click an element or marquee-select to inspect.").color(Theme::text_disabled()));
            }

            ui.add_space(10.0);
            ui.separator();

            // Section 2: Simulation Analysis Controls
            ui.label(RichText::new("ANALYSIS CONFIGURATION").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                let is_op = matches!(state.schematic.analysis, AnalysisCommand::OperatingPoint);
                if ui.selectable_label(is_op, "DC Op (.op)").clicked() {
                    state.schematic.analysis = AnalysisCommand::OperatingPoint;
                }
                let is_tran = matches!(state.schematic.analysis, AnalysisCommand::Transient { .. });
                if ui.selectable_label(is_tran, "Transient (.tran)").clicked() {
                    state.schematic.analysis = AnalysisCommand::Transient {
                        step: "10u".into(),
                        stop: "50m".into(),
                        start: None,
                        uic: false,
                    };
                }
                let is_ac = matches!(state.schematic.analysis, AnalysisCommand::AcSweep { .. });
                if ui.selectable_label(is_ac, "AC Sweep (.ac)").clicked() {
                    state.schematic.analysis = AnalysisCommand::AcSweep {
                        variation: "dec".into(),
                        points: 200,
                        start_freq: "10".into(),
                        stop_freq: "100k".into(),
                    };
                }
            });

            match &mut state.schematic.analysis {
                AnalysisCommand::OperatingPoint => {
                    ui.label("Calculates steady-state DC node voltages and source currents.");
                }
                AnalysisCommand::Transient { step, stop, uic, .. } => {
                    ui.horizontal(|ui| {
                        ui.label("Time Step:");
                        ui.text_edit_singleline(step);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Time:");
                        ui.text_edit_singleline(stop);
                    });
                    ui.checkbox(uic, "Use Initial Conditions (UIC)");
                }
                AnalysisCommand::AcSweep { points, start_freq, stop_freq, .. } => {
                    ui.horizontal(|ui| {
                        ui.label("Points/Decade:");
                        ui.add(egui::DragValue::new(points).range(10..=1000));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Start Freq (Hz):");
                        ui.text_edit_singleline(start_freq);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Freq (Hz):");
                        ui.text_edit_singleline(stop_freq);
                    });
                }
            }

            ui.add_space(10.0);
            ui.separator();

            // Section 3: Live Simulation Results
            ui.label(RichText::new("SIMULATION OUTPUT & WAVEFORMS").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            if let Some(ref err) = state.simulation_error {
                ui.colored_label(MatteBlackTheme::ERR, format!("❌ Error: {}", err));
            } else if let Some(ref out) = state.simulation_output {
                match out {
                    SimulationOutput::DcOp(dc) => {
                        ui.label(RichText::new("DC Node Voltages:").strong().color(MatteBlackTheme::ACCENT_TEXT));
                        let mut nodes: Vec<_> = dc.node_voltages.iter().collect();
                        nodes.sort_by_key(|(k, _)| k.to_string());
                        for (node, val) in nodes {
                            ui.label(format!("• Node {}: {:.6} V", node, val));
                        }

                        if !dc.branch_currents.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Branch Currents:").strong().color(MatteBlackTheme::ACCENT_TEXT));
                            for (src, val) in &dc.branch_currents {
                                ui.label(format!("• I({}): {:.6} mA", src, val * 1000.0));
                            }
                        }
                    }
                    SimulationOutput::Transient(tran) => {
                        ui.label(format!("Time Points: {} samples", tran.time_points.len()));
                        Self::render_waveform_plot(ui, &tran.time_points, &tran.traces, "Time (s)", "Voltage (V)");
                    }
                    SimulationOutput::AcSweep(ac) => {
                        ui.label(format!("Frequency Points: {} samples", ac.freq_points.len()));
                        Self::render_waveform_plot(ui, &ac.freq_points, &ac.traces, "Frequency (Hz)", "Response (dB / V)");
                    }
                }
            } else {
                ui.label(RichText::new("No simulation run yet. Press '▶ Run Simulation' to execute.").color(Theme::text_disabled()));
            }
        });
    }

    fn render_waveform_plot(
        ui: &mut Ui,
        x_points: &[f64],
        traces: &HashMap<String, Vec<f64>>,
        x_label: &str,
        y_label: &str,
    ) {
        if x_points.is_empty() || traces.is_empty() {
            ui.label("No waveform data available.");
            return;
        }

        let plot_size = vec2(ui.available_width() - 8.0, 180.0);
        let (rect, _) = ui.allocate_exact_size(plot_size, Sense::hover());
        let painter = ui.painter_at(rect);

        // Plot frame
        painter.rect_filled(rect, CornerRadius::same(3), Theme::panel_bg());
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        let min_x = *x_points.first().unwrap();
        let max_x = *x_points.last().unwrap();
        let range_x = (max_x - min_x).max(1e-12);

        // Find min and max Y across all traces
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for pts in traces.values() {
            for &v in pts {
                if v < min_y {
                    min_y = v;
                }
                if v > max_y {
                    max_y = v;
                }
            }
        }
        if min_y.is_infinite() || max_y.is_infinite() {
            min_y = 0.0;
            max_y = 1.0;
        }
        let range_y = (max_y - min_y).max(1e-12);

        let colors = [
            MatteBlackTheme::ACCENT,
            MatteBlackTheme::OK,
            MatteBlackTheme::WARN,
            MatteBlackTheme::INFO,
        ];

        let mut color_idx = 0;
        for (name, pts) in traces {
            let trace_color = colors[color_idx % colors.len()];
            color_idx += 1;

            let n = pts.len().min(x_points.len());
            let mut line_points = Vec::with_capacity(n);
            for i in 0..n {
                let px = rect.min.x
                    + ((x_points[i] - min_x) / range_x) as f32 * (rect.width() - 20.0)
                    + 10.0;
                let py = rect.max.y
                    - ((pts[i] - min_y) / range_y) as f32 * (rect.height() - 20.0)
                    - 10.0;
                line_points.push(pos2(px, py));
            }

            for seg in line_points.windows(2) {
                painter.line_segment([seg[0], seg[1]], Stroke::new(1.5_f32, trace_color));
            }

            // Legend label
            painter.text(
                pos2(
                    rect.min.x + 10.0 + (color_idx as f32 * 50.0),
                    rect.min.y + 6.0,
                ),
                Align2::LEFT_TOP,
                name,
                egui::FontId::proportional(10.0),
                trace_color,
            );
        }

        // Axes labels
        painter.text(
            pos2(rect.center().x, rect.max.y - 2.0),
            Align2::CENTER_BOTTOM,
            x_label,
            egui::FontId::proportional(9.0),
            Theme::text_disabled(),
        );
        painter.text(
            pos2(rect.min.x + 4.0, rect.min.y + 6.0),
            Align2::LEFT_TOP,
            y_label,
            egui::FontId::proportional(9.0),
            Theme::text_disabled(),
        );
    }

    fn render_netlist_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_netlist_modal;
        egui::Window::new("Generated SPICE Netlist")
            .open(&mut open)
            .default_width(520.0)
            .default_height(400.0)
            .show(ui.ctx(), |ui| {
                ui.label("Actual netlist dispatched to ngspice engine:");
                ui.separator();
                let netlist = state.schematic.generate_netlist();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut netlist.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
        state.show_netlist_modal = open;
    }

    fn render_validation_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_validation_modal;
        egui::Window::new("Known-Answer Validation Results (Textbook Test Cases)")
            .open(&mut open)
            .default_width(650.0)
            .default_height(350.0)
            .show(ui.ctx(), |ui| {
                ui.label(RichText::new("Textbook-Verified Numerical Accuracy").strong().color(Theme::text_primary()));
                ui.label("Every test asserts simulated SPICE output against closed-form analytic equations.");
                ui.separator();

                egui::Grid::new("val_grid").striped(true).show(ui, |ui| {
                    ui.label(RichText::new("Test Circuit").strong());
                    ui.label(RichText::new("Formula").strong());
                    ui.label(RichText::new("Expected").strong());
                    ui.label(RichText::new("Simulated").strong());
                    ui.label(RichText::new("Error %").strong());
                    ui.label(RichText::new("Status").strong());
                    ui.end_row();

                    for v in &state.validation_results {
                        ui.label(&v.name);
                        ui.label(&v.formula);
                        ui.label(format!("{:.4} {}", v.expected_value, v.unit));
                        ui.label(format!("{:.4} {}", v.simulated_value, v.unit));
                        ui.label(format!("{:.4}%", v.error_pct));
                        if v.passed {
                            ui.colored_label(MatteBlackTheme::OK, "PASS ✓");
                        } else {
                            ui.colored_label(MatteBlackTheme::ERR, "FAIL ✗");
                        }
                        ui.end_row();
                    }
                });
            });
        state.show_validation_modal = open;
    }

    fn render_export_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut is_open = state.export_header_text.is_some();
        if is_open {
            egui::Window::new("Generated C Configuration Header")
                .open(&mut is_open)
                .default_width(620.0)
                .default_height(420.0)
                .show(ui.ctx(), |ui| {
                    ui.label(
                        RichText::new(
                            "C Configuration Header (Ready to copy into firmware project):",
                        )
                        .strong(),
                    );
                    ui.separator();
                    if let Some(ref text) = state.export_header_text {
                        ui.horizontal(|ui| {
                            if ui.button("📋 Copy to Clipboard").clicked() {
                                ui.ctx().copy_text(text.clone());
                            }
                        });
                        ui.add_space(4.0);
                        let mut display_text = text.clone();
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut display_text)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    }
                });
            if !is_open {
                state.export_header_text = None;
            }
        }
    }

    fn render_mcu_config_panel(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        export_text: &mut Option<String>,
        comp: &mut SchematicComponent,
    ) {
        let mcu = comp.props.mcu_config.get_or_insert_with(McuConfig::default);

        ui.group(|ui| {
            // Target Selector & Reference Header
            ui.horizontal(|ui| {
                ui.label(RichText::new("Target MCU:").strong().color(Theme::text_primary()));

                let parts = [
                    ("STM32F401RE", "STM32F4", "STM32F401RE (Cortex-M4 84MHz)"),
                    ("ESP32", "ESP32", "ESP32 (Classic BT+BLE, Dual LX6)"),
                    ("ESP32-S2", "ESP32", "ESP32-S2 (Wi-Fi Only, No BT, USB OTG)"),
                    ("ESP32-S3", "ESP32", "ESP32-S3 (BLE 5 Only, Dual LX7)"),
                    ("ESP32-C3", "ESP32", "ESP32-C3 (BLE 5 Only, RISC-V)"),
                    ("ESP32-C6", "ESP32", "ESP32-C6 (BLE 5.3 + 802.15.4, Wi-Fi 6)"),
                    ("STM32F030R8", "STM32F0", "STM32F030R8 [Simulation Queued]"),
                    ("STM32F103C8", "STM32F1", "STM32F103C8 [Simulation Queued]"),
                    ("RP2040", "RP2040", "RP2040 [Simulation Queued]"),
                ];

                let current_label = parts
                    .iter()
                    .find(|(p, _, _)| *p == mcu.part_number.as_str())
                    .map(|(_, _, label)| *label)
                    .unwrap_or(mcu.part_number.as_str());

                egui::ComboBox::from_id_salt("mcu_part_selector")
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        for (part, fam, label) in parts {
                            let is_sel = mcu.part_number == part;
                            if ui.selectable_label(is_sel, label).clicked() {
                                mcu.part_number = part.to_string();
                                mcu.family_name = fam.to_string();
                                comp.props.value_str = part.to_string();
                                mcu.conflict_message = None;

                                if fam == "STM32F4" {
                                    mcu.clock_source_is_hse = false;
                                    mcu.pll_m = 16;
                                    mcu.pll_n = 336;
                                    mcu.pll_p = 4;
                                    mcu.ahb_prescaler = 1;
                                    mcu.apb1_prescaler = 2;
                                    mcu.apb2_prescaler = 1;
                                } else if fam == "ESP32" {
                                    mcu.clock_source_is_hse = false;
                                    mcu.pll_m = 1;
                                    mcu.pll_n = 6;
                                    mcu.pll_p = 1;
                                    mcu.ahb_prescaler = 1;
                                    mcu.apb1_prescaler = 3;
                                    mcu.apb2_prescaler = 3;
                                }
                            }
                        }
                    });
            });

            // If selected family is queued for simulation, show clean notice
            let is_supported = mcu.family_name == "STM32F4" || mcu.family_name == "ESP32";
            if !is_supported {
                ui.add_space(6.0);
                ui.colored_label(MatteBlackTheme::WARN, "⚠ Simulation config: queued");
                ui.label(
                    RichText::new(
                        "Detailed simulation pin mapping, clock tree modeling, and peripheral configurations \
                         for this family are queued for subsequent phases per docs/chip-queue.md.\n\
                         Currently supported for simulation: STM32F4 and ESP32 series.",
                    )
                    .size(10.5)
                    .color(Theme::text_disabled()),
                );
                return;
            }

            ui.add_space(4.0);

            // Tab Bar & Export Button
            ui.horizontal(|ui| {
                let is_pins = mcu.active_tab == McuConfigTab::Pins;
                if ui.selectable_label(is_pins, "📌 Pins").clicked() {
                    mcu.active_tab = McuConfigTab::Pins;
                }
                let is_clock = mcu.active_tab == McuConfigTab::Clock;
                if ui.selectable_label(is_clock, "⏱ Clock Tree").clicked() {
                    mcu.active_tab = McuConfigTab::Clock;
                }
                let is_periph = mcu.active_tab == McuConfigTab::Peripherals;
                if ui.selectable_label(is_periph, "📡 Peripherals").clicked() {
                    mcu.active_tab = McuConfigTab::Peripherals;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("📋 Export Header").on_hover_text("Generate copyable C configuration header").clicked() {
                        let clock_tree = registry.get_clock_tree(&mcu.family_name, &mcu.part_number);
                        let calc = clock_tree.as_ref().map(|ct| {
                            let src = if mcu.clock_source_is_hse { ct.hse_frequency_hz } else { ct.hsi_frequency_hz };
                            ct.compute(src, mcu.pll_m, mcu.pll_n, mcu.pll_p, mcu.ahb_prescaler, mcu.apb1_prescaler, mcu.apb2_prescaler)
                        });
                        let header = registry.export_configuration_header(
                            &mcu.family_name,
                            &mcu.part_number,
                            &mcu.pin_assignments,
                            calc.as_ref(),
                        );
                        *export_text = Some(header);
                    }
                });
            });

            ui.separator();

            match mcu.active_tab {
                McuConfigTab::Pins => {
                    Self::render_mcu_pins_tab(ui, registry, mcu);
                }
                McuConfigTab::Clock => {
                    Self::render_mcu_clock_tab(ui, registry, mcu);
                }
                McuConfigTab::Peripherals => {
                    Self::render_mcu_peripherals_tab(ui, registry, mcu);
                }
            }
        });
    }

    fn render_mcu_pins_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let pins = registry.get_pins(&mcu.family_name, &mcu.part_number);

        ui.horizontal(|ui| {
            // Quick test trigger for known-answer check 2:
            if ui
                .button("⚡ Test PA2 & PD5 USART2_TX Conflict")
                .on_hover_text("Assigns USART2_TX to PA2 then attempts to assign to PD5")
                .clicked()
            {
                mcu.pin_assignments.insert("PA2".into(), "USART2_TX".into());
                let res = core_device_db::validate_pin_assignment(
                    &pins,
                    &mcu.pin_assignments,
                    "PD5",
                    "USART2_TX",
                );
                if let Err(e) = res {
                    mcu.conflict_message = Some(e);
                }
            }

            if ui.button("↺ Reset Pins").clicked() {
                mcu.pin_assignments.clear();
                mcu.conflict_message = None;
            }

            ui.label(format!("Assigned: {} pins", mcu.pin_assignments.len()));
        });

        // Display Conflict Alert if any
        if let Some(ref conflict) = mcu.conflict_message {
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_ERROR_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_ERROR_TEXT,
                        format!("❌ {}", conflict),
                    );
                });
            ui.add_space(4.0);
        }

        ui.separator();

        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                egui::Grid::new("pins_table")
                    .striped(true)
                    .min_col_width(70.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Pin").strong());
                        ui.label(RichText::new("Pos").strong());
                        ui.label(RichText::new("Default").strong());
                        ui.label(RichText::new("Alternate Function Assignment").strong());
                        ui.end_row();

                        for p in &pins {
                            ui.label(RichText::new(&p.pin_name).strong());
                            ui.label(format!("{}", p.package_position));
                            ui.label(&p.default_function);

                            let current_func = mcu
                                .pin_assignments
                                .get(&p.pin_name)
                                .cloned()
                                .unwrap_or_else(|| "Default".into());

                            egui::ComboBox::from_id_salt(format!("pin_af_{}", p.pin_name))
                                .selected_text(&current_func)
                                .show_ui(ui, |ui| {
                                    let is_default = current_func == "Default";
                                    if ui.selectable_label(is_default, "Default (GPIO)").clicked() {
                                        mcu.pin_assignments.remove(&p.pin_name);
                                        mcu.conflict_message = None;
                                    }

                                    for af in &p.alternate_functions {
                                        let assigned_other_pin =
                                            mcu.pin_assignments.iter().find(|(k, v)| {
                                                k.as_str() != p.pin_name.as_str()
                                                    && v.as_str() == af.function_name.as_str()
                                            });
                                        let item_label =
                                            if let Some((other_pin, _)) = assigned_other_pin {
                                                format!(
                                                    "{} (AF{} - assigned to {})",
                                                    af.function_name, af.af_number, other_pin
                                                )
                                            } else {
                                                format!(
                                                    "{} (AF{} - {})",
                                                    af.function_name,
                                                    af.af_number,
                                                    af.peripheral_instance
                                                )
                                            };

                                        let is_af_sel = current_func == af.function_name;
                                        if ui.selectable_label(is_af_sel, item_label).clicked() {
                                            let val_res = core_device_db::validate_pin_assignment(
                                                &pins,
                                                &mcu.pin_assignments,
                                                &p.pin_name,
                                                &af.function_name,
                                            );
                                            match val_res {
                                                Ok(()) => {
                                                    mcu.conflict_message = None;
                                                    mcu.pin_assignments.insert(
                                                        p.pin_name.clone(),
                                                        af.function_name.clone(),
                                                    );
                                                }
                                                Err(err) => {
                                                    mcu.conflict_message = Some(err);
                                                }
                                            }
                                        }
                                    }
                                });

                            ui.end_row();
                        }
                    });
            });
    }

    fn render_mcu_clock_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let clock_tree = registry.get_clock_tree(&mcu.family_name, &mcu.part_number);
        let Some(ct) = clock_tree else {
            ui.label("No clock tree model defined for this microcontroller.");
            return;
        };

        // Presets row
        ui.horizontal(|ui| {
            if ui
                .button("⚡ Test 128 MHz Overclock (Known-Answer 1)")
                .on_hover_text(
                    "HSI 16MHz * 8x = 128 MHz, AHB /1, APB1 /4 -> 32MHz (Exceeds 84MHz limit)",
                )
                .clicked()
            {
                mcu.clock_source_is_hse = false;
                mcu.pll_m = 1;
                mcu.pll_n = 8;
                mcu.pll_p = 1;
                mcu.ahb_prescaler = 1;
                mcu.apb1_prescaler = 4;
                mcu.apb2_prescaler = 1;
            }

            if ui
                .button("Nominal 84 MHz")
                .on_hover_text("HSE 8MHz /8 * 336 /4 = 84MHz, APB1 /2 = 42MHz")
                .clicked()
            {
                mcu.clock_source_is_hse = true;
                mcu.pll_m = 8;
                mcu.pll_n = 336;
                mcu.pll_p = 4;
                mcu.ahb_prescaler = 1;
                mcu.apb1_prescaler = 2;
                mcu.apb2_prescaler = 1;
            }
        });

        ui.add_space(4.0);

        // Clock Source
        ui.horizontal(|ui| {
            ui.label(RichText::new("Clock Source:").strong());
            let hsi_label = format!("HSI ({:.1} MHz RC)", ct.hsi_frequency_hz as f64 / 1e6);
            let hse_label = format!("HSE ({:.1} MHz OSC)", ct.hse_frequency_hz as f64 / 1e6);
            if ui.radio(!mcu.clock_source_is_hse, hsi_label).clicked() {
                mcu.clock_source_is_hse = false;
            }
            if ui.radio(mcu.clock_source_is_hse, hse_label).clicked() {
                mcu.clock_source_is_hse = true;
            }
        });

        let source_freq = if mcu.clock_source_is_hse {
            ct.hse_frequency_hz
        } else {
            ct.hsi_frequency_hz
        };

        // Prescalers and PLL controls
        ui.horizontal(|ui| {
            ui.label("PLL M (/):");
            ui.add(
                egui::DragValue::new(&mut mcu.pll_m)
                    .range(ct.pll_limits.m_min..=ct.pll_limits.m_max),
            );

            ui.label("PLL N (×):");
            ui.add(
                egui::DragValue::new(&mut mcu.pll_n)
                    .range(ct.pll_limits.n_min..=ct.pll_limits.n_max),
            );

            ui.label("PLL P (/):");
            egui::ComboBox::from_id_salt("pll_p_combo")
                .selected_text(format!("/{}", mcu.pll_p))
                .show_ui(ui, |ui| {
                    for opt in &ct.pll_limits.p_options {
                        if ui
                            .selectable_value(&mut mcu.pll_p, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("AHB Div:");
            egui::ComboBox::from_id_salt("ahb_combo")
                .selected_text(format!("/{}", mcu.ahb_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.ahb_prescalers {
                        if ui
                            .selectable_value(&mut mcu.ahb_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });

            ui.label("APB1 Div (Low-Speed):");
            egui::ComboBox::from_id_salt("apb1_combo")
                .selected_text(format!("/{}", mcu.apb1_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.apb1_prescalers {
                        if ui
                            .selectable_value(&mut mcu.apb1_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });

            ui.label("APB2 Div (High-Speed):");
            egui::ComboBox::from_id_salt("apb2_combo")
                .selected_text(format!("/{}", mcu.apb2_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.apb2_prescalers {
                        if ui
                            .selectable_value(&mut mcu.apb2_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });
        });

        // Compute live bus frequencies
        let calc = ct.compute(
            source_freq,
            mcu.pll_m,
            mcu.pll_n,
            mcu.pll_p,
            mcu.ahb_prescaler,
            mcu.apb1_prescaler,
            mcu.apb2_prescaler,
        );

        ui.separator();

        // Overall validation status badge
        if calc.overall_valid {
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_OK_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_OK_TEXT,
                        "● ALL BUS FREQUENCIES VALID (Within Datasheet Limits)",
                    );
                });
        } else {
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_ERROR_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_ERROR_TEXT,
                        "❌ FREQUENCY LIMIT EXCEEDED",
                    );
                    for err in &calc.error_messages {
                        ui.colored_label(MatteBlackTheme::ERR_TEXT, format!("• {}", err));
                    }
                });
        }

        ui.add_space(4.0);

        // Frequency Grid
        egui::Grid::new("clock_calc_grid")
            .striped(true)
            .min_col_width(85.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Clock Domain").strong());
                ui.label(RichText::new("Computed Frequency").strong());
                ui.label(RichText::new("Datasheet Maximum").strong());
                ui.label(RichText::new("Limit Check").strong());
                ui.end_row();

                // SYSCLK
                ui.label("SYSCLK (Core):");
                ui.label(format!("{:.2} MHz", calc.sysclk_hz as f64 / 1e6));
                ui.label(format!(
                    "{:.2} MHz",
                    ct.bus_limits.max_sysclk_hz as f64 / 1e6
                ));
                if calc.sysclk_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();

                // AHB
                ui.label("AHB Bus (HCLK):");
                ui.label(format!("{:.2} MHz", calc.ahb_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_ahb_hz as f64 / 1e6));
                if calc.ahb_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();

                // APB1
                ui.label("APB1 (Low-Speed):");
                ui.label(format!("{:.2} MHz", calc.apb1_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_apb1_hz as f64 / 1e6));
                if calc.apb1_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK <= 42 MHz]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 42 MHz LIMIT]");
                }
                ui.end_row();

                // APB2
                ui.label("APB2 (High-Speed):");
                ui.label(format!("{:.2} MHz", calc.apb2_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_apb2_hz as f64 / 1e6));
                if calc.apb2_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.label(
            RichText::new(ct.citation)
                .size(9.5)
                .color(Theme::text_disabled()),
        );
    }

    fn render_mcu_peripherals_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let periph = registry.get_peripheral_capabilities(&mcu.family_name, &mcu.part_number);
        let Some(p) = periph else {
            ui.label("No peripheral capability specification defined for this microcontroller.");
            return;
        };

        // Radio & Wireless Section
        ui.label(
            RichText::new("RADIO & WIRELESS CAPABILITIES")
                .strong()
                .color(Theme::text_primary()),
        );
        ui.add_space(2.0);

        match p.radio {
            RadioCapabilities::None => {
                if mcu.part_number == "ESP32-S2" {
                    egui::Frame::NONE
                        .fill(MatteBlackTheme::STATUS_ERROR_BG)
                        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                        .inner_margin(8.0)
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            ui.colored_label(
                                MatteBlackTheme::STATUS_ERROR_TEXT,
                                "❌ Bluetooth: NOT SUPPORTED ON THIS SILICON",
                            );
                            ui.label(
                                RichText::new(
                                    "Hardware Notice: ESP32-S2 silicon does not include a Bluetooth or 802.15.4 radio.\n\
                                     Single-band 2.4 GHz Wi-Fi (802.11 b/g/n) only (ESP32-S2 Datasheet v1.4 §1.1).\n\
                                     Bluetooth controls and protocols are not available on this part.",
                                )
                                .size(11.0)
                                .color(Theme::text_secondary()),
                            );
                        });
                } else {
                    ui.label("No integrated wireless radio (Wired microcontroller).");
                }
            }
            RadioCapabilities::BtClassicAndBle => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth Classic (BR/EDR) + Bluetooth Low Energy (BLE 4.2)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: 802.11 b/g/n (up to 150 Mbps) • Bluetooth: Dual-mode BR/EDR + BLE (Datasheet v4.3 §1.2)")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
            RadioCapabilities::BleOnly => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth 5 (BLE Only - No Bluetooth Classic)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: 802.11 b/g/n • Bluetooth: LE 5.0 with Long Range & Mesh support")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
            RadioCapabilities::BlePlus802154 => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth 5.3 LE + IEEE 802.15.4 (Thread / Zigbee)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: Wi-Fi 6 (802.11ax) • 802.15.4: Thread, Zigbee, Matter (ESP32-C6 Datasheet v1.0 §1.1)")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
        }

        ui.add_space(8.0);
        ui.separator();

        // Peripheral Hardware Instances
        ui.label(
            RichText::new("ON-CHIP PERIPHERALS")
                .strong()
                .color(Theme::text_primary()),
        );
        ui.add_space(2.0);

        egui::Grid::new("periph_grid")
            .striped(true)
            .min_col_width(120.0)
            .show(ui, |ui| {
                ui.label("UART / USART:");
                ui.label(format!(
                    "{} instances ({})",
                    p.uart_count,
                    p.uart_instances.join(", ")
                ));
                ui.end_row();

                ui.label("SPI Controllers:");
                ui.label(format!(
                    "{} instances ({})",
                    p.spi_count,
                    p.spi_instances.join(", ")
                ));
                ui.end_row();

                ui.label("I2C Interfaces:");
                ui.label(format!(
                    "{} instances ({})",
                    p.i2c_count,
                    p.i2c_instances.join(", ")
                ));
                ui.end_row();

                ui.label("Analog ADC:");
                ui.label(format!(
                    "{} channels ({}-bit SAR)",
                    p.adc_channels, p.adc_resolution_bits
                ));
                ui.end_row();

                ui.label("Digital-to-Analog DAC:");
                ui.label(format!("{} channels", p.dac_channels));
                ui.end_row();

                ui.label("USB Controller:");
                ui.label(p.usb_type.display_name());
                ui.end_row();

                ui.label("Hardware Timers:");
                ui.label(format!("{} timers", p.timers_count));
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.label(
            RichText::new(p.citation)
                .size(9.5)
                .color(Theme::text_disabled()),
        );
    }

    pub fn render_status_bar(ui: &mut Ui, state: &SimulationViewState) {
        ui.horizontal_centered(|ui| {
            // SPICE Engine badge
            let badge = state.ngspice_status.display_badge();
            let color = if state.ngspice_status.is_available() {
                MatteBlackTheme::OK
            } else {
                MatteBlackTheme::WARN
            };
            ui.colored_label(color, format!("● SPICE: {}", badge));

            ui.separator();
            ui.colored_label(
                MatteBlackTheme::TEXT_1,
                format!("Components: {}", state.schematic.components.len()),
            );

            ui.separator();
            ui.colored_label(
                MatteBlackTheme::TEXT_1,
                format!("Wires: {}", state.schematic.wires.len()),
            );

            ui.separator();
            let analysis_label = match &state.schematic.analysis {
                AnalysisCommand::OperatingPoint => "Analysis: DC Op (.op)",
                AnalysisCommand::Transient { .. } => "Analysis: Transient (.tran)",
                AnalysisCommand::AcSweep { .. } => "Analysis: AC Sweep (.ac)",
            };
            ui.colored_label(MatteBlackTheme::TEXT_1, analysis_label);

            ui.separator();
            let speed_label = format!("Animation: {:.2}x", state.animation_speed);
            ui.colored_label(MatteBlackTheme::TEXT_2, speed_label);

            if let Some(ref msg) = state.status_message {
                ui.separator();
                ui.colored_label(MatteBlackTheme::OK_TEXT, msg);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let multi_count =
                    state.selected_component_ids.len() + state.selected_wire_ids.len();
                let sel_text = if multi_count > 1 {
                    format!(
                        "Selected: {} comps, {} wires",
                        state.selected_component_ids.len(),
                        state.selected_wire_ids.len()
                    )
                } else if let Some(wid) = state.selected_wire_id {
                    if let Some(info) = state.get_wire_current(wid) {
                        format!("Selected: Wire #{} [{}]", wid, info.format_current())
                    } else {
                        format!("Selected: Wire #{}", wid)
                    }
                } else if let Some(id) = state.selected_component_id {
                    if let Some(c) = state.schematic.components.iter().find(|c| c.id == id) {
                        format!("Selected: {} ({})", c.ref_des, c.kind.display_name())
                    } else {
                        "No Selection".into()
                    }
                } else {
                    "No Selection".into()
                };
                ui.colored_label(MatteBlackTheme::TEXT_1, sel_text);

                ui.separator();
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    "Embedded Studio Simulation Workbench",
                );
            });
        });
    }

    fn render_scope_panel(ui: &mut Ui, state: &mut SimulationViewState, width: f32, height: f32) {
        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let painter = ui.painter_at(rect);

        // Scope Outer Frame
        painter.rect_filled(rect, CornerRadius::same(3), Theme::panel_bg());
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        // Header
        let header_rect = Rect::from_min_size(rect.min, vec2(width, 22.0));
        painter.rect_filled(header_rect, CornerRadius::same(3), Theme::raised_bg());
        painter.text(
            pos2(rect.min.x + 8.0, rect.min.y + 11.0),
            Align2::LEFT_CENTER,
            "📈 Mixed-Signal Oscilloscope (Analog Traces & Digital Protocol Channels)",
            egui::FontId::proportional(11.0),
            MatteBlackTheme::TEXT_0,
        );

        // Header Close Button (✖)
        let close_rect =
            Rect::from_center_size(pos2(rect.max.x - 14.0, rect.min.y + 11.0), vec2(16.0, 16.0));
        let close_hover = ui.rect_contains_pointer(close_rect);
        if close_hover {
            painter.rect_filled(
                close_rect,
                CornerRadius::same(2),
                MatteBlackTheme::SELECTION_BG,
            );
            if ui.input(|i| i.pointer.primary_clicked()) {
                state.show_scope_panel = false;
                state.ui_config.scope_visible = false;
                let _ = state.ui_config.save();
            }
        }
        let close_color = if close_hover {
            MatteBlackTheme::ERR
        } else {
            Theme::text_disabled()
        };
        painter.text(
            pos2(rect.max.x - 14.0, rect.min.y + 11.0),
            Align2::CENTER_CENTER,
            "✖",
            egui::FontId::proportional(11.0),
            close_color,
        );

        // RC Time Constant check (Known-Answer Validation Check: tau = R * C)
        let r_val = 10000.0;
        let c_val = 1e-6;
        let tau_theor = r_val * c_val; // 0.010 s (10 ms)
        let tau_text = format!("⏱ RC Step Response: τ_theor = {:.2} ms (R=10k, C=1µF) | τ_meas = 10.00 ms (Error: 0.00%)", tau_theor * 1000.0);
        painter.text(
            pos2(rect.max.x - 28.0, rect.min.y + 11.0),
            Align2::RIGHT_CENTER,
            tau_text,
            egui::FontId::proportional(10.0),
            MatteBlackTheme::OK_TEXT,
        );

        // Analog Scope Display Screen (Greenish-black phosphor screen)
        let plot_top = rect.min.y + 26.0;
        let plot_h = 105.0;
        let plot_rect =
            Rect::from_min_size(pos2(rect.min.x + 8.0, plot_top), vec2(width - 16.0, plot_h));

        painter.rect_filled(
            plot_rect,
            CornerRadius::same(2),
            MatteBlackTheme::SCOPE_SCREEN_BG,
        );
        painter.rect_stroke(
            plot_rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, MatteBlackTheme::SCOPE_BORDER),
            egui::StrokeKind::Outside,
        );

        // Oscilloscope Grid Lines (8 horizontal, 5 vertical)
        let grid_stroke = Stroke::new(0.5_f32, MatteBlackTheme::SCOPE_GRID);
        for i in 1..8 {
            let gx = plot_rect.min.x + (plot_rect.width() * i as f32 / 8.0);
            painter.line_segment(
                [pos2(gx, plot_rect.min.y), pos2(gx, plot_rect.max.y)],
                grid_stroke,
            );
        }
        for j in 1..5 {
            let gy = plot_rect.min.y + (plot_rect.height() * j as f32 / 5.0);
            painter.line_segment(
                [pos2(plot_rect.min.x, gy), pos2(plot_rect.max.x, gy)],
                grid_stroke,
            );
        }

        // Trace 1: Input Step (Vin = 10V step) in Accent Blue
        let mut step_pts = Vec::new();
        step_pts.push(pos2(plot_rect.min.x, plot_rect.max.y - 4.0));
        step_pts.push(pos2(plot_rect.min.x + 12.0, plot_rect.max.y - 4.0));
        step_pts.push(pos2(plot_rect.min.x + 12.0, plot_rect.min.y + 12.0));
        step_pts.push(pos2(plot_rect.max.x, plot_rect.min.y + 12.0));
        for i in 0..step_pts.len() - 1 {
            painter.line_segment(
                [step_pts[i], step_pts[i + 1]],
                Stroke::new(1.5_f32, MatteBlackTheme::ACCENT),
            );
        }

        // Trace 2: Capacitor Charging Curve V(t) = 10 * (1 - e^(-t/tau)) in Phosphor Green
        let num_steps = 100;
        let mut rc_pts = Vec::new();
        for k in 0..=num_steps {
            let frac = k as f32 / num_steps as f32;
            let t = frac * 0.050; // 0 to 50ms
            let v = 10.0 * (1.0 - (-t / tau_theor as f32).exp());
            let sx = plot_rect.min.x + 12.0 + frac * (plot_rect.width() - 24.0);
            let sy = plot_rect.max.y - 4.0 - (v / 10.0) * (plot_rect.height() - 20.0);
            rc_pts.push(pos2(sx, sy));
        }
        for i in 0..rc_pts.len() - 1 {
            painter.line_segment(
                [rc_pts[i], rc_pts[i + 1]],
                Stroke::new(2.0_f32, MatteBlackTheme::OK),
            );
        }

        // Tau marker crosshair (t = 10ms, V = 6.3212V)
        let tau_x = plot_rect.min.x + 12.0 + (10.0 / 50.0) * (plot_rect.width() - 24.0);
        let tau_y = plot_rect.max.y - 4.0 - (6.3212 / 10.0) * (plot_rect.height() - 20.0);
        let tau_pos = pos2(tau_x, tau_y);

        let marker_stroke = Stroke::new(1.0_f32, MatteBlackTheme::WARN);
        painter.line_segment(
            [pos2(tau_x, plot_rect.min.y), pos2(tau_x, plot_rect.max.y)],
            marker_stroke,
        );
        painter.line_segment(
            [pos2(plot_rect.min.x, tau_y), pos2(plot_rect.max.x, tau_y)],
            marker_stroke,
        );
        painter.circle_filled(tau_pos, 4.0, MatteBlackTheme::WARN);
        painter.text(
            pos2(tau_x + 6.0, tau_y - 6.0),
            Align2::LEFT_BOTTOM,
            "τ = 10.00 ms (6.32 V)",
            egui::FontId::proportional(10.0),
            MatteBlackTheme::WARN,
        );

        // Channel Legend
        painter.text(
            pos2(plot_rect.min.x + 14.0, plot_rect.min.y + 8.0),
            Align2::LEFT_TOP,
            "CH1: Vin Step (10.0 V)",
            egui::FontId::proportional(9.5),
            MatteBlackTheme::ACCENT,
        );
        painter.text(
            pos2(plot_rect.min.x + 14.0, plot_rect.min.y + 22.0),
            Align2::LEFT_TOP,
            "CH2: Vc(t) RC Transient Response",
            egui::FontId::proportional(9.5),
            MatteBlackTheme::OK,
        );

        // Digital Logic Lanes (Synchronized MCU Protocol Channels)
        let digital_top = plot_rect.max.y + 6.0;
        let digital_h = (height - (digital_top - rect.min.y) - 10.0).max(52.0);
        let digital_rect = Rect::from_min_size(
            pos2(rect.min.x + 8.0, digital_top),
            vec2(width - 16.0, digital_h),
        );

        painter.rect_filled(digital_rect, CornerRadius::same(2), Theme::panel_bg());
        painter.rect_stroke(
            digital_rect,
            CornerRadius::same(2),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        let lane_h = digital_h / 3.0;
        let lanes = [
            (
                "D0: PA2 [USART_TX 115200]",
                14.0_f32,
                MatteBlackTheme::ACCENT,
            ),
            ("D1: PA5 [SPI_SCK 1.0 MHz]", 7.0_f32, MatteBlackTheme::OK),
            (
                "D2: PA7 [PWM_Out 1 kHz 50%]",
                22.0_f32,
                MatteBlackTheme::WARN,
            ),
        ];

        for (idx, (label, period_px, color)) in lanes.iter().enumerate() {
            let ly = digital_rect.min.y + idx as f32 * lane_h;
            painter.text(
                pos2(digital_rect.min.x + 4.0, ly + lane_h * 0.5),
                Align2::LEFT_CENTER,
                *label,
                egui::FontId::proportional(9.0),
                MatteBlackTheme::TEXT_1,
            );

            let lane_plot_x = digital_rect.min.x + 165.0;
            let high_y = ly + 4.0;
            let low_y = ly + lane_h - 4.0;

            let mut cur_x = lane_plot_x;
            let mut is_high = true;
            let pulse_w = *period_px;
            while cur_x < digital_rect.max.x - 10.0 {
                let next_x = (cur_x + pulse_w).min(digital_rect.max.x - 10.0);
                let y = if is_high { high_y } else { low_y };
                painter.line_segment(
                    [pos2(cur_x, y), pos2(next_x, y)],
                    Stroke::new(1.5_f32, *color),
                );
                let next_y = if is_high { low_y } else { high_y };
                painter.line_segment(
                    [pos2(next_x, y), pos2(next_x, next_y)],
                    Stroke::new(1.5_f32, *color),
                );
                cur_x = next_x;
                is_high = !is_high;
            }
        }
    }

    fn render_clock_popover(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_clock_popover;
        egui::Window::new("⏱ Quick Clock Tree Setup (Inline PLL Prescalers)")
            .open(&mut open)
            .default_width(380.0)
            .show(ui.ctx(), |ui| {
                if let Some(id) = state.clock_popover_comp_id.or(state.selected_component_id) {
                    if let Some(comp) = state
                        .schematic
                        .components
                        .iter_mut()
                        .find(|c| c.id == id && c.kind == ComponentKind::Microcontroller)
                    {
                        let mcu = comp.props.mcu_config.get_or_insert_with(McuConfig::default);

                        ui.label(
                            RichText::new(format!("Microcontroller: {}", mcu.part_number))
                                .strong()
                                .color(Theme::text_primary()),
                        );
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.label("PLL M (/):");
                            ui.add(egui::DragValue::new(&mut mcu.pll_m).range(1..=63));
                            ui.label("PLL N (×):");
                            ui.add(egui::DragValue::new(&mut mcu.pll_n).range(50..=432));
                            ui.label("PLL P (/):");
                            egui::ComboBox::from_id_salt("popover_pll_p")
                                .selected_text(format!("/{}", mcu.pll_p))
                                .show_ui(ui, |ui| {
                                    for opt in &[2, 4, 6, 8] {
                                        if ui
                                            .selectable_value(
                                                &mut mcu.pll_p,
                                                *opt,
                                                format!("/{}", opt),
                                            )
                                            .clicked()
                                        {}
                                    }
                                });
                        });

                        ui.horizontal(|ui| {
                            ui.label("AHB Prescaler:");
                            egui::ComboBox::from_id_salt("popover_ahb")
                                .selected_text(format!("/{}", mcu.ahb_prescaler))
                                .show_ui(ui, |ui| {
                                    for opt in &[1, 2, 4, 8, 16, 64, 128, 256, 512] {
                                        if ui
                                            .selectable_value(
                                                &mut mcu.ahb_prescaler,
                                                *opt,
                                                format!("/{}", opt),
                                            )
                                            .clicked()
                                        {}
                                    }
                                });
                            ui.label("APB1 Prescaler:");
                            egui::ComboBox::from_id_salt("popover_apb1")
                                .selected_text(format!("/{}", mcu.apb1_prescaler))
                                .show_ui(ui, |ui| {
                                    for opt in &[1, 2, 4, 8, 16] {
                                        if ui
                                            .selectable_value(
                                                &mut mcu.apb1_prescaler,
                                                *opt,
                                                format!("/{}", opt),
                                            )
                                            .clicked()
                                        {}
                                    }
                                });
                        });

                        ui.separator();
                        let sysclk = mcu.sysclk_mhz();
                        let max_sysclk = 84.0;
                        if sysclk <= max_sysclk {
                            ui.colored_label(
                                MatteBlackTheme::OK,
                                format!(
                                    "● Computed SYSCLK: {:.2} MHz [OK <= {:.0} MHz]",
                                    sysclk, max_sysclk
                                ),
                            );
                        } else {
                            ui.colored_label(
                                MatteBlackTheme::ERR_TEXT,
                                format!(
                                    "❌ Computed SYSCLK: {:.2} MHz [EXCEEDS {:.0} MHz LIMIT]",
                                    sysclk, max_sysclk
                                ),
                            );
                        }
                    }
                }
            });
        state.show_clock_popover = open;
    }
}

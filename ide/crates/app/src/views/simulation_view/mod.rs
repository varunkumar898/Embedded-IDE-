//! Schematic capture canvas, interactive wiring, and SPICE simulation view.

use crate::icons::{icon_button, icon_menu_item, icon_toggle, IconKind};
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
pub enum SimContextTarget {
    Component(usize),
    Wire(usize),
    Empty(Pos2),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CanvasTool {
    Select,
    Wire,
    Place(ComponentKind),
    DrawHierarchicalSheet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HierarchicalSheetBox {
    pub id: usize,
    pub title: String,
    pub file_name: String,
    pub rect_x: f32,
    pub rect_y: f32,
    pub rect_w: f32,
    pub rect_h: f32,
}

/// Persistent UI configuration for the simulation workbench
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SimulationUiConfig {
    #[serde(default = "default_scope_visible")]
    pub scope_visible: bool,
    #[serde(default = "default_scope_height")]
    pub scope_height: f32,
    #[serde(default = "default_right_panel_width")]
    pub right_panel_width: f32,
}

fn default_scope_visible() -> bool {
    false
}

fn default_scope_height() -> f32 {
    260.0
}

fn default_right_panel_width() -> f32 {
    360.0
}

impl Default for SimulationUiConfig {
    fn default() -> Self {
        Self {
            scope_visible: false,
            scope_height: 260.0,
            right_panel_width: 360.0,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WireColorChoice {
    #[default]
    Green,
    Blue,
    Red,
    Yellow,
    White,
}

impl WireColorChoice {
    pub fn color(self) -> egui::Color32 {
        match self {
            Self::Green => MatteBlackTheme::OK_TEXT,
            Self::Blue => MatteBlackTheme::ACCENT,
            Self::Red => MatteBlackTheme::ERR_TEXT,
            Self::Yellow => MatteBlackTheme::WARN,
            Self::White => Theme::text_primary(),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Red => "Red",
            Self::Yellow => "Yellow",
            Self::White => "White",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PendingSchematicPlacement {
    Symbol(Box<core_pcb::unified_component::UnifiedComponent>),
    NetLabel(String),
    Power(String),
    NoConnect,
}

pub struct SimulationViewState {
    pub schematic: SchematicDocument,
    pub selected_component_id: Option<usize>,
    pub selected_component_ids: HashSet<usize>,
    pub selected_wire_id: Option<usize>,
    pub selected_wire_ids: HashSet<usize>,
    pub marquee_start: Option<Pos2>,
    pub marquee_current: Option<Pos2>,
    pub wiring_start_pin: Option<PinAddress>,
    pub wiring_waypoints: Vec<Pos2>,
    pub active_tool: CanvasTool,
    pub dragging_label: Option<(usize, bool)>,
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
    pub right_panel_width: f32,
    pub ui_config: SimulationUiConfig,
    pub show_clock_popover: bool,
    pub clock_popover_comp_id: Option<usize>,
    pub unit_parse_error: Option<String>,
    pub needs_auto_fit: bool,
    pub show_minimap: bool,
    pub show_quick_add: bool,
    pub quick_add_query: String,
    pub quick_add_pos: Pos2,
    pub quick_add_selected_idx: usize,
    pub quick_add_just_opened: bool,
    pub last_canvas_rect: Option<Rect>,
    pub text_edit_focused: bool,
    pub renode_status: core_simulation::renode::RenodeStatus,
    pub renode_console_lines: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    pub renode_running: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub virtual_hw_pa5_high: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub virtual_hw_uart_text: std::sync::Arc<std::sync::Mutex<String>>,
    pub renode_stdin: std::sync::Arc<std::sync::Mutex<Option<std::process::ChildStdin>>>,
    pub show_renode_console: bool,
    pub virtual_hw_elf_path: String,
    pub show_behavioral_sensors: bool,
    pub sensor_button_pressed: bool,
    pub sensor_ultrasonic_cm: f32,
    pub sensor_hand_proximity_pct: f32,
    pub show_plugin_creator: bool,
    pub plugin_draft_id: String,
    pub plugin_draft_name: String,
    pub plugin_draft_pins: String,
    pub plugin_draft_spice: String,
    pub plugin_draft_driver: String,
    pub custom_plugins: Vec<core_simulation::plugin::CustomComponentPlugin>,
    pub selection_filter: core_simulation::schematic::SelectionFilter,
    pub show_selection_filter: bool,
    pub cursor_world: (f32, f32),
    pub last_click_world: (f32, f32),
    pub display_units_mil: bool,
    pub show_print_frame: bool,
    pub unified_catalog: Vec<core_pcb::unified_component::UnifiedComponent>,
    pub recently_used_ids: Vec<String>,
    pub context_target: Option<SimContextTarget>,
    pub clipboard_component: Option<SchematicComponent>,
    pub highlighted_net: Option<String>,
    pub place_repeated_copies: bool,
    pub quick_add_footprint_override: Option<String>,
    pub switch_to_pcb_requested: bool,
    pub sheet_file: String,
    pub sheet_date: String,
    pub sheet_rev: String,
    pub sheet_id_label: String,
    pub sheet_company: String,
    pub sheet_notes: String,
    pub show_sheet_setup: bool,
    pub a4_sheet_fitted: bool,
    pub pending_placement: Option<PendingSchematicPlacement>,
    pub dragging_component_id: Option<usize>,
    pub wire_color_choice: WireColorChoice,
    pub show_wire_color_bar: bool,
    pub show_power_picker: bool,
    pub selected_power_rail: String,
    pub power_picker_query: String,
    // Requests handled by the checks/traceability integration hook.
    pub request_erc_run: bool,
    pub request_open_requirements: bool,
    pub request_record_validation_results: bool,
    pub show_assign_footprints: bool,
    pub assign_fp_selected_comp_idx: usize,
    pub assign_fp_selected_lib: String,
    pub assign_fp_filter_smd: bool,
    pub assign_fp_filter_tht: bool,
    pub assign_fp_filter_pins: bool,
    pub assign_fp_filter_lib: bool,
    pub assign_fp_search: String,
    pub assign_fp_then_to_pcb: bool,
    pub assign_fp_warning_banner: bool,
    pub imported_footprint_libs: Vec<(String, Vec<(String, usize)>)>,
    pub couple_all_environments: bool,
    pub hierarchical_sheets: Vec<HierarchicalSheetBox>,
    pub hier_sheet_drag_start: Option<Pos2>,
    pub hier_sheet_drag_current: Option<Pos2>,
    pub show_hier_sheet_modal: bool,
    pub pending_hier_sheet_rect: Option<Rect>,
    pub pending_hier_sheet_name: String,
    pub newly_created_hier_sheet: Option<String>,
    pub open_hier_sheet_requested: Option<String>,
}

impl Default for SimulationViewState {
    fn default() -> Self {
        let cfg = SimulationUiConfig::load();
        Self {
            schematic: SchematicDocument::new("Circuit Schematic"),
            selected_component_id: None,
            selected_component_ids: HashSet::new(),
            selected_wire_id: None,
            selected_wire_ids: HashSet::new(),
            marquee_start: None,
            marquee_current: None,
            wiring_start_pin: None,
            wiring_waypoints: Vec::new(),
            active_tool: CanvasTool::Select,
            pan_offset: vec2(140.0, 50.0),
            zoom: 0.62,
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
            right_panel_width: cfg.right_panel_width,
            ui_config: cfg,
            show_clock_popover: false,
            clock_popover_comp_id: None,
            unit_parse_error: None,
            needs_auto_fit: true,
            show_minimap: true,
            show_quick_add: false,
            quick_add_query: String::new(),
            quick_add_pos: pos2(400.0, 300.0),
            quick_add_selected_idx: 0,
            quick_add_just_opened: false,
            last_canvas_rect: None,
            text_edit_focused: false,
            dragging_label: None,
            renode_status: core_simulation::renode::RenodeStatus::detect(),
            renode_console_lines: std::sync::Arc::new(std::sync::Mutex::new(Vec::new())),
            renode_running: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            virtual_hw_pa5_high: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            virtual_hw_uart_text: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            renode_stdin: std::sync::Arc::new(std::sync::Mutex::new(None)),
            show_renode_console: false,
            virtual_hw_elf_path: String::new(),
            show_behavioral_sensors: false,
            sensor_button_pressed: false,
            sensor_ultrasonic_cm: 50.0,
            sensor_hand_proximity_pct: 25.0,
            selection_filter: core_simulation::schematic::SelectionFilter::default(),
            show_selection_filter: true,
            cursor_world: (0.0, 0.0),
            last_click_world: (0.0, 0.0),
            display_units_mil: false,
            show_print_frame: false,
            unified_catalog: core_pcb::unified_component::UnifiedComponentCatalog::build(),
            recently_used_ids: Vec::new(),
            context_target: None,
            clipboard_component: None,
            highlighted_net: None,
            place_repeated_copies: false,
            quick_add_footprint_override: None,
            switch_to_pcb_requested: false,
            sheet_file: "main.kicad_sch".into(),
            sheet_date: "2026-11-29".into(),
            sheet_rev: "1.0".into(),
            sheet_id_label: "1/1".into(),
            sheet_company: "Embedded Studio".into(),
            sheet_notes: String::new(),
            show_sheet_setup: false,
            a4_sheet_fitted: false,
            pending_placement: None,
            dragging_component_id: None,
            wire_color_choice: WireColorChoice::Green,
            show_wire_color_bar: false,
            show_power_picker: false,
            selected_power_rail: "+3.3V".into(),
            power_picker_query: String::new(),
            request_erc_run: false,
            request_open_requirements: false,
            request_record_validation_results: false,
            show_assign_footprints: false,
            assign_fp_selected_comp_idx: 0,
            assign_fp_selected_lib: String::new(),
            assign_fp_filter_smd: false,
            assign_fp_filter_tht: false,
            assign_fp_filter_pins: false,
            assign_fp_filter_lib: false,
            assign_fp_search: String::new(),
            assign_fp_then_to_pcb: false,
            assign_fp_warning_banner: false,
            imported_footprint_libs: Vec::new(),
            show_plugin_creator: false,
            plugin_draft_id: "custom_sensor".into(),
            plugin_draft_name: "Custom Sensor".into(),
            plugin_draft_pins: "VCC,GND,OUT".into(),
            plugin_draft_spice: "* Behavioral / SPICE subckt".into(),
            plugin_draft_driver: "// Optional C driver stub\nvoid custom_sensor_init(void) {}\n"
                .into(),
            custom_plugins: core_simulation::plugin::CustomComponentPlugin::load_all(),
            couple_all_environments: false,
            hierarchical_sheets: Vec::new(),
            hier_sheet_drag_start: None,
            hier_sheet_drag_current: None,
            show_hier_sheet_modal: false,
            pending_hier_sheet_rect: None,
            pending_hier_sheet_name: String::new(),
            newly_created_hier_sheet: None,
            open_hier_sheet_requested: None,
        }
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

    pub fn trigger_virtual_hardware(&mut self) {
        self.show_renode_console = true;
        self.renode_status = core_simulation::renode::RenodeStatus::detect();

        if let Ok(mut lines) = self.renode_console_lines.lock() {
            lines.clear();
            lines.push("[Virtual Hardware] Checking Renode installation...".into());
        }

        let renode_bin = match &self.renode_status {
            core_simulation::renode::RenodeStatus::Available(p) => p.clone(),
            core_simulation::renode::RenodeStatus::Missing { reason } => {
                if let Ok(mut lines) = self.renode_console_lines.lock() {
                    lines.push(format!("[ERROR] {}", reason));
                }
                self.status_message =
                    Some("Renode not found. See Virtual Hardware Console.".into());
                return;
            }
        };

        // Locate built ARM ELF
        let elf_path = if !self.virtual_hw_elf_path.trim().is_empty() {
            std::path::PathBuf::from(self.virtual_hw_elf_path.trim())
        } else {
            let mut found = None;
            if let Ok(entries) = std::fs::read_dir("projects") {
                for entry in entries.flatten() {
                    let build_dir = entry.path().join("build");
                    if let Ok(files) = std::fs::read_dir(&build_dir) {
                        for f in files.flatten() {
                            if f.path().extension().and_then(|e| e.to_str()) == Some("elf") {
                                found = Some(f.path());
                                break;
                            }
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
            }
            match found {
                Some(p) => {
                    self.virtual_hw_elf_path = p.to_string_lossy().to_string();
                    p
                }
                None => {
                    if let Ok(mut lines) = self.renode_console_lines.lock() {
                        lines.push("[ERROR] No built ARM ELF found under projects/*/build/*.elf. Build the STM32 project in Embedded IDE first.".into());
                    }
                    self.status_message = Some("No built ARM ELF found.".into());
                    return;
                }
            }
        };

        let resc_content = core_simulation::renode::generate_stm32f401_resc(&elf_path);
        let resc_path = std::env::temp_dir().join("embedded_studio_stm32f401.resc");
        if let Err(e) = std::fs::write(&resc_path, &resc_content) {
            if let Ok(mut lines) = self.renode_console_lines.lock() {
                lines.push(format!("[ERROR] Failed to write .resc script: {}", e));
            }
            return;
        }

        if let Ok(mut lines) = self.renode_console_lines.lock() {
            lines.push(format!(
                "[Virtual Hardware] Renode: {}",
                renode_bin.display()
            ));
            lines.push(format!("[Virtual Hardware] ELF: {}", elf_path.display()));
            lines.push(format!(
                "[Virtual Hardware] Script: {}",
                resc_path.display()
            ));
        }

        match core_simulation::renode::launch_renode_script(&renode_bin, &resc_path) {
            Ok(mut child) => {
                self.renode_running
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                self.status_message = Some("Renode Virtual Hardware started.".into());
                let lines_arc = self.renode_console_lines.clone();
                let running_arc = self.renode_running.clone();
                let stdout = child.stdout.take();
                let stderr = child.stderr.take();
                if let Ok(mut sin) = self.renode_stdin.lock() {
                    *sin = child.stdin.take();
                }

                if let Some(out) = stdout {
                    let l_arc = lines_arc.clone();
                    let pa5_arc = self.virtual_hw_pa5_high.clone();
                    std::thread::spawn(move || {
                        use std::io::BufRead;
                        let reader = std::io::BufReader::new(out);
                        for line in reader.lines().map_while(Result::ok) {
                            if let Some(high) = core_simulation::renode::parse_pa5_gpio_state(&line)
                            {
                                pa5_arc.store(high, std::sync::atomic::Ordering::SeqCst);
                            }
                            if let Ok(mut l) = l_arc.lock() {
                                l.push(line);
                            }
                        }
                    });
                }
                if let Some(err) = stderr {
                    let l_arc = lines_arc.clone();
                    std::thread::spawn(move || {
                        use std::io::BufRead;
                        let reader = std::io::BufReader::new(err);
                        for line in reader.lines().map_while(Result::ok) {
                            if let Ok(mut l) = l_arc.lock() {
                                l.push(format!("[stderr] {}", line));
                            }
                        }
                    });
                }
                std::thread::spawn(move || {
                    let _ = child.wait();
                    running_arc.store(false, std::sync::atomic::Ordering::SeqCst);
                });

                // Connect to Renode's USART2 TCP terminal bridge on 127.0.0.1:3456
                if let Ok(mut u) = self.virtual_hw_uart_text.lock() {
                    u.clear();
                }
                let uart_arc = self.virtual_hw_uart_text.clone();
                let uart_running = self.renode_running.clone();
                std::thread::spawn(move || {
                    use std::io::Read;
                    for _ in 0..20 {
                        if !uart_running.load(std::sync::atomic::Ordering::SeqCst) {
                            return;
                        }
                        if let Ok(mut stream) = std::net::TcpStream::connect("127.0.0.1:3456") {
                            let mut buf = [0u8; 512];
                            while let Ok(n) = stream.read(&mut buf) {
                                if n == 0 {
                                    break;
                                }
                                let chunk = String::from_utf8_lossy(&buf[..n]);
                                if let Ok(mut u) = uart_arc.lock() {
                                    u.push_str(&chunk);
                                }
                            }
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                });
            }
            Err(e) => {
                if let Ok(mut lines) = self.renode_console_lines.lock() {
                    lines.push(format!("[ERROR] {}", e));
                }
            }
        }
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

    /// Fit the 1188x840 world-space A4 schematic sheet cleanly into `canvas_rect`
    pub fn fit_a4_sheet(&mut self, canvas_rect: Rect) {
        let usable_w = (canvas_rect.width() - 48.0).max(200.0);
        let usable_h = (canvas_rect.height() - 48.0).max(150.0);
        self.zoom = (usable_w / 1188.0).min(usable_h / 840.0).clamp(0.25, 1.5);
        self.pan_offset = vec2(
            (canvas_rect.width() * 0.5) - 594.0 * self.zoom,
            (canvas_rect.height() * 0.5) - 420.0 * self.zoom,
        );
        self.needs_auto_fit = false;
        self.a4_sheet_fitted = true;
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

/// Build strictly horizontal/vertical polyline points from `p1` through `waypoints` to `p2`.
fn orthogonal_wire_points(p1: Pos2, waypoints: &[Pos2], p2: Pos2) -> Vec<Pos2> {
    let mut out = vec![p1];
    let mut prev = p1;
    for &wp in waypoints {
        if (wp.x - prev.x).abs() > 0.5 && (wp.y - prev.y).abs() > 0.5 {
            out.push(pos2(wp.x, prev.y));
        }
        out.push(wp);
        prev = wp;
    }
    if (p2.x - prev.x).abs() > 0.5 && (p2.y - prev.y).abs() > 0.5 {
        out.push(pos2(p2.x, prev.y));
    }
    out.push(p2);
    out
}

pub struct SimulationView;

impl SimulationView {
    pub fn render(ui: &mut Ui, state: &mut SimulationViewState) {
        // Track whether a TextEdit actually had focus in the previous frame
        // (egui's wants_keyboard_input() is true for any focused button/canvas too).
        let text_edit_active = state.text_edit_focused;
        state.text_edit_focused = false;
        let any_modal_open = state.show_quick_add
            || state.show_plugin_creator
            || state.show_clock_popover
            || state.show_renode_console
            || state.show_behavioral_sensors;
        ui.input(|input| {
            if !any_modal_open && !text_edit_active {
                if ShortcutHandler::is_run_simulation_pressed(input, state.keyboard_scheme) {
                    state.run_simulation();
                }
                if ShortcutHandler::is_cancel_pressed(input) {
                    state.active_tool = CanvasTool::Select;
                    state.wiring_start_pin = None;
                    state.wiring_waypoints.clear();
                    state.marquee_start = None;
                    state.marquee_current = None;
                }
                if ShortcutHandler::is_add_wire_pressed(input, state.keyboard_scheme) {
                    state.active_tool = CanvasTool::Wire;
                }
                if !input.modifiers.ctrl && !input.modifiers.alt {
                    if input.key_pressed(egui::Key::B) {
                        state.active_tool = CanvasTool::Wire;
                        state.status_message = Some("Draw Bus tool active (B)".into());
                    } else if input.key_pressed(egui::Key::Z) {
                        state.active_tool = CanvasTool::Wire;
                        state.status_message = Some("Wire-to-Bus Entry tool active (Z)".into());
                    } else if input.key_pressed(egui::Key::Q) {
                        let idx = state.schematic.net_labels.len() + 1;
                        state
                            .schematic
                            .add_net_label(&format!("NC_{}", idx), 220.0, 180.0, None);
                        state.status_message = Some("Placed No-Connection Flag (Q)".into());
                    } else if input.key_pressed(egui::Key::J) {
                        state.active_tool = CanvasTool::Wire;
                        state.status_message = Some("Place Junction tool active (J)".into());
                    } else if input.key_pressed(egui::Key::L) {
                        let idx = state.schematic.net_labels.len() + 1;
                        state
                            .schematic
                            .add_net_label(&format!("NET_{}", idx), 220.0, 180.0, None);
                        state.status_message = Some(format!("Placed Net Label NET_{} (L)", idx));
                    } else if input.key_pressed(egui::Key::T) {
                        state.status_message = Some("Draw Text tool active (T)".into());
                    }
                }
                if ShortcutHandler::is_rotate_pressed(input, state.keyboard_scheme) {
                    if let Some(id) = state.selected_component_id {
                        if let Some(comp) =
                            state.schematic.components.iter_mut().find(|c| c.id == id)
                        {
                            comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                        }
                    }
                }
                if input.key_pressed(egui::Key::A) && !input.modifiers.ctrl && !input.modifiers.alt
                {
                    state.unified_catalog =
                        core_pcb::unified_component::UnifiedComponentCatalog::build();
                    state.show_quick_add = true;
                    state.quick_add_query.clear();
                    state.quick_add_selected_idx = 0;
                    state.quick_add_just_opened = true;
                    let fallback = state
                        .last_canvas_rect
                        .map(|r| r.center())
                        .unwrap_or_else(|| pos2(400.0, 300.0));
                    state.quick_add_pos = match input.pointer.hover_pos() {
                        Some(p)
                            if state
                                .last_canvas_rect
                                .map(|r| r.contains(p))
                                .unwrap_or(true) =>
                        {
                            p
                        }
                        _ => fallback,
                    };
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
                    Theme::trigger_delete_shake(ui.ctx());
                }
            }
        });

        ui.vertical(|ui| {
            Self::render_top_toolbar(ui, state);
            ui.separator();

            let total_avail_h = ui.available_height().max(380.0);
            let total_avail_w = ui.available_width();

            // Main split: Left Vertical Tool Palette | Canvas + Scope | Resizable Splitter | Right Inspection & Results
            ui.allocate_ui(vec2(total_avail_w, total_avail_h), |ui| {
                ui.horizontal(|ui| {
                    // Persistent Left-Side Vertical Drawing Tool Palette (Original SVG Icons)
                    ui.vertical(|ui| {
                        ui.set_width(36.0);
                        ui.set_min_height(total_avail_h);
                        if icon_toggle(
                            ui,
                            IconKind::Select,
                            state.active_tool == CanvasTool::Select,
                            None,
                            "Select & Drag (Esc / S)",
                        )
                        .clicked()
                        {
                            state.active_tool = CanvasTool::Select;
                            state.wiring_start_pin = None;
                        }
                        if icon_toggle(
                            ui,
                            IconKind::WireRoute,
                            state.active_tool == CanvasTool::Wire,
                            None,
                            "Draw Wire (W)",
                        )
                        .clicked()
                        {
                            state.active_tool = CanvasTool::Wire;
                            state.wiring_start_pin = None;
                        }
                        if icon_button(ui, IconKind::Rotate, None, "Rotate Selected 90° (R)")
                            .clicked()
                        {
                            if let Some(id) = state.selected_component_id {
                                if let Some(comp) =
                                    state.schematic.components.iter_mut().find(|c| c.id == id)
                                {
                                    comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                                }
                            }
                        }
                        if icon_button(ui, IconKind::Delete, None, "Delete Selected (Del)")
                            .clicked()
                        {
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
                        if icon_button(ui, IconKind::ZoomFit, None, "Zoom to Fit (F)").clicked() {
                            state.needs_auto_fit = true;
                        }
                        if icon_button(ui, IconKind::ZoomIn, None, "Zoom In (+)").clicked() {
                            state.zoom = (state.zoom * 1.15).clamp(0.15, 5.0);
                        }
                        if icon_button(ui, IconKind::ZoomOut, None, "Zoom Out (-)").clicked() {
                            state.zoom = (state.zoom / 1.15).clamp(0.15, 5.0);
                        }
                    });
                    ui.separator();

                    let overhead = 56.0_f32;
                    let right_w = state
                        .right_panel_width
                        .clamp(220.0, (total_avail_w - overhead - 260.0).max(220.0));
                    let canvas_width = (total_avail_w - right_w - overhead).max(200.0);

                    ui.vertical(|ui| {
                        ui.set_width(canvas_width);
                        ui.set_min_height(total_avail_h);
                        let scope_h = if state.show_scope_panel {
                            state
                                .scope_height
                                .clamp(220.0, (total_avail_h - 160.0).max(220.0))
                        } else {
                            0.0
                        };
                        let splitter_h = if state.show_scope_panel { 6.0 } else { 0.0 };
                        let canvas_h = if state.show_scope_panel {
                            (total_avail_h - scope_h - splitter_h - 12.0).max(180.0)
                        } else {
                            total_avail_h.max(180.0)
                        };

                        ui.allocate_ui(vec2(canvas_width, canvas_h), |ui| {
                            Self::render_canvas(ui, state);
                        });

                        if state.show_scope_panel {
                            // Interactive resizable splitter between canvas and scope panel
                            let (splitter_rect, splitter_resp) = ui
                                .allocate_exact_size(vec2(canvas_width, splitter_h), Sense::drag());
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
                                    .clamp(220.0, (total_avail_h - 160.0).max(220.0));
                                state.ui_config.scope_height = state.scope_height;
                                let _ = state.ui_config.save();
                            }

                            ui.add_space(4.0);
                            Self::render_scope_panel(ui, state, canvas_width, scope_h);
                            ui.add_space(4.0);
                        }
                    });

                    // Step 5: Right-Side Vertical Drawing Tool Palette (Original SVG Icons)
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width(36.0);
                        ui.set_min_height(total_avail_h);
                        if icon_toggle(
                            ui,
                            IconKind::Select,
                            state.active_tool == CanvasTool::Select,
                            None,
                            "Select (Esc / S)",
                        )
                        .clicked()
                        {
                            state.active_tool = CanvasTool::Select;
                            state.wiring_start_pin = None;
                        }
                        if icon_button(ui, IconKind::HighlightNet, None, "Highlight Net").clicked()
                        {
                            state.status_message =
                                Some("Select a wire to inspect and highlight net.".into());
                        }
                        if icon_toggle(
                            ui,
                            IconKind::WireRoute,
                            state.active_tool == CanvasTool::Wire,
                            None,
                            "Draw Wire (W)",
                        )
                        .clicked()
                        {
                            state.active_tool = CanvasTool::Wire;
                            state.wiring_start_pin = None;
                        }
                        if icon_button(ui, IconKind::Bus, None, "Draw Bus (B)").clicked() {
                            state.active_tool = CanvasTool::Wire;
                            state.status_message = Some("Draw Bus tool active (B)".into());
                        }
                        if icon_button(ui, IconKind::BusEntry, None, "Draw Wire-to-Bus Entry (Z)")
                            .clicked()
                        {
                            state.active_tool = CanvasTool::Wire;
                            state.status_message = Some("Wire-to-Bus Entry tool active (Z)".into());
                        }
                        if icon_button(ui, IconKind::NoConnect, None, "Place No-Connect Flag (Q)")
                            .clicked()
                        {
                            let idx = state.schematic.net_labels.len() + 1;
                            state.schematic.add_net_label(
                                &format!("NC_{}", idx),
                                220.0,
                                180.0,
                                None,
                            );
                            state.status_message = Some("Placed No-Connect flag (Q)".into());
                        }
                        if icon_button(ui, IconKind::Junction, None, "Place Junction (J)").clicked()
                        {
                            state.active_tool = CanvasTool::Wire;
                            state.status_message = Some("Place Junction tool active (J)".into());
                        }
                        let gnd_resp = icon_button(
                            ui,
                            IconKind::Ground,
                            None,
                            "Place Power Symbol (+3.3V, +5V, +12V, GND, AGND, DGND)",
                        );
                        gnd_resp.context_menu(|ui| {
                            for (lbl, net) in [
                                ("+3.3V", "+3.3V"),
                                ("+5V", "+5V"),
                                ("+12V", "+12V"),
                                ("GND (0V)", "GND"),
                                ("AGND", "AGND"),
                                ("DGND", "DGND"),
                            ] {
                                if ui.button(lbl).clicked() {
                                    let id = state.schematic.add_component(
                                        ComponentKind::Ground,
                                        260.0,
                                        260.0,
                                    );
                                    if let Some(c) =
                                        state.schematic.components.iter_mut().find(|c| c.id == id)
                                    {
                                        c.props.value_str = net.to_string();
                                    }
                                    state.selected_component_id = Some(id);
                                    state.status_message =
                                        Some(format!("Placed power symbol {}", net));
                                    ui.close_menu();
                                }
                            }
                        });
                        if gnd_resp.clicked() {
                            let id =
                                state
                                    .schematic
                                    .add_component(ComponentKind::Ground, 260.0, 260.0);
                            state.selected_component_id = Some(id);
                            state.status_message = Some(
                                "Placed GND (right-click icon for +3.3V/+5V/+12V/AGND/DGND)".into(),
                            );
                        }
                        if icon_button(ui, IconKind::NetLabel, None, "Place Net Label (L)")
                            .clicked()
                        {
                            let pos = state
                                .selected_component_id
                                .and_then(|id| {
                                    state.schematic.components.iter().find(|c| c.id == id)
                                })
                                .map(|c| (c.pos_x + 30.0, c.pos_y - 20.0))
                                .unwrap_or((220.0, 180.0));
                            let idx = state.schematic.net_labels.len() + 1;
                            state.schematic.add_net_label(
                                &format!("NET_{}", idx),
                                pos.0,
                                pos.1,
                                None,
                            );
                            state.status_message = Some(format!("Placed Net Label NET_{}", idx));
                        }
                        if icon_button(ui, IconKind::Sync, None, "Choose Symbol (A)").clicked() {
                            state.unified_catalog =
                                core_pcb::unified_component::UnifiedComponentCatalog::build();
                            state.show_quick_add = true;
                            state.quick_add_query.clear();
                            state.quick_add_selected_idx = 0;
                            state.quick_add_just_opened = true;
                        }
                        if icon_toggle(
                            ui,
                            IconKind::Sheet,
                            state.active_tool == CanvasTool::DrawHierarchicalSheet,
                            None,
                            "Draw Hierarchical Sheet (Click & drag box to create sub-sheet)",
                        )
                        .clicked()
                        {
                            state.active_tool = CanvasTool::DrawHierarchicalSheet;
                            state.status_message = Some(
                                "Draw Hierarchical Sheet: click and drag a rectangle on the canvas."
                                    .into(),
                            );
                        }
                        if icon_button(ui, IconKind::TextTool, None, "Draw Text (T) / Text Box")
                            .clicked()
                        {
                            state.status_message = Some("Draw Text tool active (T)".into());
                        }
                        if icon_button(ui, IconKind::RectShape, None, "Draw Rule Area / Rectangle")
                            .clicked()
                        {
                            state.status_message =
                                Some("Draw Rectangle / Rule Area tool active.".into());
                        }
                        if icon_button(
                            ui,
                            IconKind::CircleShape,
                            None,
                            "Draw Circle / Arc / Line / Place Image",
                        )
                        .clicked()
                        {
                            state.status_message = Some("Draw Circle / Arc tool active.".into());
                        }
                        if icon_button(ui, IconKind::Rotate, None, "Rotate Selected 90° (R)")
                            .clicked()
                        {
                            if let Some(id) = state.selected_component_id {
                                if let Some(comp) =
                                    state.schematic.components.iter_mut().find(|c| c.id == id)
                                {
                                    comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                                }
                            }
                        }
                        if icon_button(ui, IconKind::Delete, None, "Delete Selected (Del)")
                            .clicked()
                        {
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

                    // Interactive horizontal-resize splitter between Canvas and Right Panel
                    let (v_splitter_rect, v_splitter_resp) =
                        ui.allocate_exact_size(vec2(6.0, total_avail_h), Sense::drag());
                    let v_hovered = v_splitter_resp.hovered() || v_splitter_resp.dragged();
                    let v_color = if v_hovered {
                        MatteBlackTheme::ACCENT_TEXT
                    } else {
                        Theme::border()
                    };
                    ui.painter()
                        .rect_filled(v_splitter_rect, CornerRadius::same(1), v_color);
                    if v_hovered {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    }
                    if v_splitter_resp.dragged() {
                        state.right_panel_width = (state.right_panel_width
                            - v_splitter_resp.drag_delta().x)
                            .clamp(240.0, (total_avail_w - 380.0).max(240.0));
                        state.ui_config.right_panel_width = state.right_panel_width;
                        let _ = state.ui_config.save();
                    }

                    // Right Panel: Component Properties, Analysis Settings & Results Plot
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        ui.set_min_height(total_avail_h);
                        Self::render_right_panel(ui, state);
                    });
                });
            });
        });

        // Popovers & Modals
        if state.show_quick_add {
            Self::render_quick_add_popup(ui, state);
        }
        if state.show_power_picker {
            Self::render_power_picker_modal(ui, state);
        }
        if state.show_assign_footprints {
            Self::render_assign_footprints_modal(ui, state);
        }
        if state.show_sheet_setup {
            let mut open = state.show_sheet_setup;
            egui::Window::new("Schematic Sheet Setup (A4)")
                .open(&mut open)
                .collapsible(false)
                .default_width(340.0)
                .show(ui.ctx(), |ui| {
                    ui.checkbox(&mut state.show_print_frame, "Show A4 Sheet Frame & Border");
                    ui.horizontal(|ui| {
                        ui.label("Title:");
                        if ui
                            .text_edit_singleline(&mut state.schematic.title)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Header:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_company)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Sheet:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_id_label)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("File:");
                        if ui.text_edit_singleline(&mut state.sheet_file).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Date:");
                        if ui.text_edit_singleline(&mut state.sheet_date).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Rev:");
                        if ui.text_edit_singleline(&mut state.sheet_rev).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.label("Content / Notes:");
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut state.sheet_notes)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text(
                                    "Type custom notes or content for the A4 title block...",
                                ),
                        )
                        .has_focus()
                    {
                        state.text_edit_focused = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Id:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_id_label)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                });
            if !open {
                state.show_sheet_setup = false;
            }
        }
        if state.show_renode_console {
            Self::render_renode_console_modal(ui, state);
        }
        if state.show_plugin_creator {
            Self::render_plugin_creator_modal(ui, state);
        }
        if state.show_behavioral_sensors {
            Self::render_behavioral_sensors_modal(ui, state);
        }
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

    /// Right-side vertical schematic drawing & symbol tool rail (with Choose Symbol right below Select)
    pub fn render_schematic_right_tool_rail(
        ui: &mut Ui,
        state: &mut SimulationViewState,
        min_height: f32,
    ) {
        ui.vertical(|ui| {
            ui.set_width(36.0);
            if min_height > 0.0 {
                ui.set_min_height(min_height);
            }
            if icon_toggle(
                ui,
                IconKind::Select,
                state.active_tool == CanvasTool::Select,
                None,
                "Select (Esc / S)",
            )
            .clicked()
            {
                state.active_tool = CanvasTool::Select;
                state.wiring_start_pin = None;
            }
            if icon_button(ui, IconKind::Sync, None, "Choose Symbol (A)").clicked() {
                state.unified_catalog =
                    core_pcb::unified_component::UnifiedComponentCatalog::build();
                state.show_quick_add = true;
                state.quick_add_query.clear();
                state.quick_add_selected_idx = 0;
                state.quick_add_just_opened = true;
            }
            if icon_button(ui, IconKind::HighlightNet, None, "Highlight Net").clicked() {
                state.status_message = Some("Select a wire to inspect and highlight net.".into());
            }
            let wire_btn = icon_toggle(
                ui,
                IconKind::WireRoute,
                state.active_tool == CanvasTool::Wire,
                None,
                "Draw Wire (W) — Left/Right-click for Wire Color",
            );
            wire_btn.context_menu(|ui| {
                for choice in [
                    WireColorChoice::Green,
                    WireColorChoice::Blue,
                    WireColorChoice::Red,
                    WireColorChoice::Yellow,
                    WireColorChoice::White,
                ] {
                    if ui
                        .selectable_label(state.wire_color_choice == choice, choice.label())
                        .clicked()
                    {
                        state.wire_color_choice = choice;
                        state.active_tool = CanvasTool::Wire;
                        ui.close_menu();
                    }
                }
            });
            if wire_btn.clicked() {
                state.active_tool = CanvasTool::Wire;
                state.wiring_start_pin = None;
                state.show_wire_color_bar = true;
            }
            if icon_button(ui, IconKind::Bus, None, "Draw Bus (B)").clicked() {
                state.active_tool = CanvasTool::Wire;
                state.status_message = Some("Draw Bus tool active (B)".into());
            }
            if icon_button(ui, IconKind::BusEntry, None, "Draw Wire-to-Bus Entry (Z)").clicked() {
                state.active_tool = CanvasTool::Wire;
                state.status_message = Some("Wire-to-Bus Entry tool active (Z)".into());
            }
            if icon_button(ui, IconKind::NoConnect, None, "Place No-Connect Flag (Q)").clicked() {
                state.pending_placement = Some(PendingSchematicPlacement::NoConnect);
                state.status_message =
                    Some("Move mouse & click on canvas to place No-Connect (Esc to cancel)".into());
            }
            if icon_button(ui, IconKind::Junction, None, "Place Junction (J)").clicked() {
                state.active_tool = CanvasTool::Wire;
                state.status_message = Some("Place Junction tool active (J)".into());
            }
            let gnd_resp = icon_button(
                ui,
                IconKind::Ground,
                None,
                "Place Power Symbol (+3.3V, +5V, +12V, GND, AGND, DGND)",
            );
            gnd_resp.context_menu(|ui| {
                for (lbl, net) in [
                    ("+3.3V", "+3.3V"),
                    ("+5V", "+5V"),
                    ("+12V", "+12V"),
                    ("GND (0V)", "GND"),
                    ("AGND", "AGND"),
                    ("DGND", "DGND"),
                ] {
                    if ui.button(lbl).clicked() {
                        state.pending_placement =
                            Some(PendingSchematicPlacement::Power(net.to_string()));
                        state.status_message = Some(format!(
                            "Move mouse & click on canvas to place {} (Esc to cancel)",
                            net
                        ));
                        ui.close_menu();
                    }
                }
            });
            if gnd_resp.clicked() {
                state.show_power_picker = true;
            }
            if icon_button(ui, IconKind::NetLabel, None, "Place Net Label (L)").clicked() {
                let idx = state.schematic.net_labels.len() + 1;
                let name = format!("NET_{}", idx);
                state.pending_placement = Some(PendingSchematicPlacement::NetLabel(name.clone()));
                state.status_message = Some(format!(
                    "Move mouse & click on canvas to place {} (Esc to cancel)",
                    name
                ));
            }
            if icon_toggle(
                ui,
                IconKind::Sheet,
                state.active_tool == CanvasTool::DrawHierarchicalSheet,
                None,
                "Draw Hierarchical Sheet (Click & drag box to create sub-sheet)",
            )
            .clicked()
            {
                state.active_tool = CanvasTool::DrawHierarchicalSheet;
                state.status_message = Some(
                    "Draw Hierarchical Sheet: click and drag a rectangle on the canvas.".into(),
                );
            }
            if icon_button(ui, IconKind::TextTool, None, "Draw Text (T) / Text Box").clicked() {
                state.status_message = Some("Draw Text tool active (T)".into());
            }
            if icon_button(ui, IconKind::RectShape, None, "Draw Rule Area / Rectangle").clicked() {
                state.status_message = Some("Draw Rectangle / Rule Area tool active.".into());
            }
            if icon_button(
                ui,
                IconKind::CircleShape,
                None,
                "Draw Circle / Arc / Line / Place Image",
            )
            .clicked()
            {
                state.status_message = Some("Draw Circle / Arc / Line tool active.".into());
            }
            if icon_button(ui, IconKind::Rotate, None, "Rotate Selection (R)").clicked() {
                if let Some(id) = state.selected_component_id {
                    if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        c.rotation_deg = (c.rotation_deg + 90) % 360;
                    }
                }
            }
            if icon_button(ui, IconKind::Delete, None, "Delete Selection (Del)").clicked() {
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
    }

    /// Renders the KiCad-style A4 Schematic Editor workspace inside PCB Design (no Simulation Properties panel)
    pub fn render_pcb_schematic_workspace(ui: &mut Ui, state: &mut SimulationViewState) {
        let prev_print_frame = state.show_print_frame;
        let prev_minimap = state.show_minimap;
        state.show_print_frame = true;
        state.show_minimap = false;

        if !state.text_edit_focused && !state.show_quick_add && !state.show_sheet_setup {
            ui.input(|i| {
                if i.key_pressed(egui::Key::A) && !i.modifiers.ctrl && !i.modifiers.alt {
                    state.unified_catalog =
                        core_pcb::unified_component::UnifiedComponentCatalog::build();
                    state.show_quick_add = true;
                    state.quick_add_query.clear();
                    state.quick_add_selected_idx = 0;
                    state.quick_add_just_opened = true;
                }
                if i.key_pressed(egui::Key::W) && !i.modifiers.ctrl && !i.modifiers.alt {
                    state.active_tool = CanvasTool::Wire;
                    state.show_wire_color_bar = true;
                }
                if i.key_pressed(egui::Key::Escape) {
                    state.active_tool = CanvasTool::Select;
                    state.wiring_start_pin = None;
                    state.show_wire_color_bar = false;
                }
            });
        }

        egui::SidePanel::right("pcb_schematic_tool_rail")
            .resizable(false)
            .exact_width(38.0)
            .frame(
                egui::Frame::NONE
                    .fill(MatteBlackTheme::BG_1)
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show_inside(ui, |ui| {
                let avail_h = ui.available_height();
                Self::render_schematic_right_tool_rail(ui, state, avail_h);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Theme::window_bg()))
            .show_inside(ui, |ui| {
                Self::render_canvas(ui, state);
            });

        if state.show_quick_add {
            Self::render_quick_add_popup(ui, state);
        }
        if state.show_power_picker {
            Self::render_power_picker_modal(ui, state);
        }
        if state.show_assign_footprints {
            Self::render_assign_footprints_modal(ui, state);
        }
        if state.show_sheet_setup {
            let mut open = state.show_sheet_setup;
            egui::Window::new("Schematic Sheet Setup (A4)")
                .open(&mut open)
                .collapsible(false)
                .default_width(340.0)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Title:");
                        if ui
                            .text_edit_singleline(&mut state.schematic.title)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Header:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_company)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Sheet:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_id_label)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("File:");
                        if ui.text_edit_singleline(&mut state.sheet_file).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Date:");
                        if ui.text_edit_singleline(&mut state.sheet_date).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Rev:");
                        if ui.text_edit_singleline(&mut state.sheet_rev).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.label("Content / Notes:");
                    if ui
                        .add(
                            egui::TextEdit::multiline(&mut state.sheet_notes)
                                .desired_rows(2)
                                .desired_width(f32::INFINITY)
                                .hint_text(
                                    "Type custom notes or content for the A4 title block...",
                                ),
                        )
                        .has_focus()
                    {
                        state.text_edit_focused = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Id:");
                        if ui
                            .text_edit_singleline(&mut state.sheet_id_label)
                            .has_focus()
                        {
                            state.text_edit_focused = true;
                        }
                    });
                });
            if !open {
                state.show_sheet_setup = false;
            }
        }

        state.show_print_frame = prev_print_frame;
        state.show_minimap = prev_minimap;
    }

    fn render_top_toolbar(ui: &mut Ui, state: &mut SimulationViewState) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("⚡ Circuit Simulation")
                    .strong()
                    .color(Theme::text_primary()),
            );
            ui.checkbox(&mut state.couple_all_environments, "🔗 Couple IDE+Sim+PCB")
                .on_hover_text("When enabled, target MCU selection is synchronized across IDE, Circuit Simulation, and PCB Design.");
            ui.separator();
            ui.label("🌡 Temp:");
            ui.add(
                egui::DragValue::new(&mut state.schematic.ambient_temp_c)
                    .range(-40.0..=150.0)
                    .speed(0.5)
                    .suffix(" °C"),
            )
            .on_hover_text("Ambient SPICE simulation temperature (.temp / tnom=27°C)");
            ui.label("☀ Light:");
            ui.add(
                egui::DragValue::new(&mut state.schematic.external_light_lux)
                    .range(0.0..=100000.0)
                    .speed(25.0)
                    .suffix(" lx"),
            )
            .on_hover_text("External ambient illuminance for optical/behavioral sensors");
            ui.separator();

            // Run Simulation Button
            let run_label = if state.is_simulating {
                "Simulating..."
            } else {
                "Run Simulation"
            };
            if icon_toggle(
                ui,
                IconKind::Play,
                state.is_simulating,
                Some(run_label),
                "Execute SPICE netlist in ngspice (F8 / F5)",
            )
            .clicked()
            {
                state.run_simulation();
            }

            if icon_button(
                ui,
                IconKind::Sync,
                Some("Run on Virtual Hardware"),
                "Launch Renode with the built STM32 ARM ELF binary",
            )
            .clicked()
            {
                state.trigger_virtual_hardware();
            }

            if icon_button(
                ui,
                IconKind::Plugin,
                Some("New Plugin"),
                "Create an external/custom component plugin (JSON + SPICE + C driver stub)",
            )
            .clicked()
            {
                state.show_plugin_creator = true;
            }

            if icon_button(
                ui,
                IconKind::Scope,
                Some("Behavioral Sensors"),
                "Behavioral (Non-Electrical) Virtual Sensors bridged to Renode firmware",
            )
            .clicked()
            {
                state.show_behavioral_sensors = true;
            }

            if icon_toggle(
                ui,
                IconKind::Sheet,
                state.show_print_frame,
                Some("Print Frame"),
                "Toggle A4 Drawing-Sheet Frame & Title Block (hidden by default)",
            )
            .clicked()
            {
                state.show_print_frame = !state.show_print_frame;
            }

            ui.separator();

            // Tool buttons: Select, Wire, Rotate, Delete
            let is_sel = state.active_tool == CanvasTool::Select;
            if icon_toggle(ui, IconKind::Select, is_sel, Some("Select"), "Select (Esc)").clicked() {
                state.active_tool = CanvasTool::Select;
                state.wiring_start_pin = None;
                state.wiring_waypoints.clear();
            }

            let is_wire = state.active_tool == CanvasTool::Wire;
            if icon_toggle(
                ui,
                IconKind::WireRoute,
                is_wire,
                Some("Wire (W)"),
                "Draw Orthogonal Wire (W)",
            )
            .clicked()
            {
                state.active_tool = CanvasTool::Wire;
            }

            if icon_button(
                ui,
                IconKind::Rotate,
                Some("Rotate (R)"),
                "Rotate Selected 90° (R)",
            )
            .clicked()
            {
                if let Some(id) = state.selected_component_id {
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        comp.rotation_deg = (comp.rotation_deg + 90) % 360;
                    }
                }
            }

            if icon_button(ui, IconKind::Rotate, None, "Rotate Counterclockwise 90°").clicked() {
                if let Some(id) = state.selected_component_id {
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        comp.rotation_deg = (comp.rotation_deg + 270) % 360;
                    }
                }
            }

            if icon_button(ui, IconKind::MirrorH, None, "Mirror Horizontally").clicked() {
                if let Some(id) = state.selected_component_id {
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        comp.flipped_h = !comp.flipped_h;
                    }
                }
            }

            if icon_button(
                ui,
                IconKind::Stackup,
                None,
                "Schematic Setup (A4 Sheet / File / Date / Rev / Id)",
            )
            .clicked()
            {
                state.show_sheet_setup = !state.show_sheet_setup;
            }

            if icon_button(ui, IconKind::Drc, None, "Electrical Rules Check (ERC)").clicked() {
                state.request_erc_run = true;
            }
            if ui
                .button("Requirements")
                .on_hover_text("Open Requirements & Traceability")
                .clicked()
            {
                state.request_open_requirements = true;
            }

            if icon_button(
                ui,
                IconKind::Via,
                None,
                "Assign Footprints (Open Unified Library)",
            )
            .clicked()
            {
                state.unified_catalog =
                    core_pcb::unified_component::UnifiedComponentCatalog::build();
                state.show_quick_add = true;
                state.quick_add_query.clear();
                state.quick_add_selected_idx = 0;
                state.quick_add_just_opened = true;
            }

            if icon_button(
                ui,
                IconKind::Sync,
                Some("Add Symbol"),
                "Choose & Place Schematic Symbol (A)",
            )
            .clicked()
            {
                state.unified_catalog =
                    core_pcb::unified_component::UnifiedComponentCatalog::build();
                state.show_quick_add = true;
                state.quick_add_query.clear();
                state.quick_add_selected_idx = 0;
                state.quick_add_just_opened = true;
            }

            if icon_button(
                ui,
                IconKind::Delete,
                Some("Delete (Del)"),
                "Delete Selected (Del)",
            )
            .clicked()
            {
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
            if icon_toggle(
                ui,
                IconKind::Scope,
                scope_active,
                Some("Oscilloscope"),
                "Toggle mixed-signal digital+analog scope",
            )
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
            if icon_toggle(
                ui,
                IconKind::Play,
                state.animate_current_flow,
                Some("Live Flow"),
                "Toggle live current-flow particle animation (paused by default to save CPU)",
            )
            .clicked()
            {
                state.animate_current_flow = !state.animate_current_flow;
            }

            ui.separator();

            // Netlist & Known-Answer Validation buttons
            if icon_button(
                ui,
                IconKind::Sheet,
                Some("Netlist"),
                "Inspect generated SPICE netlist",
            )
            .clicked()
            {
                state.show_netlist_modal = true;
            }

            if icon_button(
                ui,
                IconKind::Drc,
                Some("Known-Answer Tests"),
                "Run textbook validation test cases",
            )
            .clicked()
            {
                state.validation_results = CircuitValidator::run_all()
                    .into_iter()
                    .filter_map(|r| r.ok())
                    .collect();
                state.show_validation_modal = true;
                state.request_record_validation_results = true;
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
                                let tag = match k {
                                    ComponentKind::Resistor => "Resistor",
                                    ComponentKind::Capacitor => "Capacitor",
                                    ComponentKind::Inductor => "Inductor",
                                    ComponentKind::Diode => "Diode",
                                    ComponentKind::VoltageSource => "VoltageSource",
                                    ComponentKind::CurrentSource => "CurrentSource",
                                    ComponentKind::CurrentProbe => "CurrentProbe",
                                    ComponentKind::OpAmp => "OpAmp",
                                    ComponentKind::VoltageRegulator => "VoltageRegulator",
                                    ComponentKind::Bjt => "Bjt",
                                    ComponentKind::Mosfet => "Mosfet",
                                    ComponentKind::DcMotor => "DcMotor",
                                    ComponentKind::Ground => "Ground",
                                    ComponentKind::Microcontroller => "Microcontroller",
                                    ComponentKind::Custom(_) => "Custom",
                                };
                                let sym = core_pcb::unified_component::UnifiedComponent {
                                    id: format!("sim:{}", tag),
                                    name: k.display_name().to_string(),
                                    description: k.display_name().to_string(),
                                    category: "Simulation".into(),
                                    ref_prefix: "U".into(),
                                    default_value: k.display_name().to_string(),
                                    default_footprint: String::new(),
                                    package: "Generic".into(),
                                    package_height_mm: 1.5,
                                    manufacturer: "Generic".into(),
                                    mpn: k.display_name().to_string(),
                                    datasheet_url: String::new(),
                                    pin_count: 2,
                                    sim_kind_tag: tag.into(),
                                    spice_model: None,
                                    source: core_pcb::unified_component::ComponentSource::CuratedLibrary,
                                };
                                state.pending_placement = Some(PendingSchematicPlacement::Symbol(Box::new(sym)));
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

                        ui.add(
                            egui::TextEdit::singleline(&mut state.quick_add_query)
                                .hint_text("Search KiCad symbols...")
                                .desired_width(f32::INFINITY),
                        );
                        let sym_q = state.quick_add_query.trim().to_lowercase();
                        for sym in core_pcb::SharedLibrary::kicad_symbols()
                            .into_iter()
                            .filter(|s| {
                                sym_q.is_empty()
                                    || s.name.to_lowercase().contains(&sym_q)
                                    || s.description.to_lowercase().contains(&sym_q)
                            })
                            .take(200)
                        {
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
                            } else if sym.name.starts_with("Transistor_BJT:") {
                                ComponentKind::Bjt
                            } else if sym.name.starts_with("Transistor_FET:") {
                                ComponentKind::Mosfet
                            } else if sym.name.starts_with("Amplifier_Operational:") {
                                ComponentKind::OpAmp
                            } else if sym.name.starts_with("Regulator_Linear:") {
                                ComponentKind::VoltageRegulator
                            } else if sym.name.starts_with("MCU_")
                                || sym.name.starts_with("RF_Module:")
                            {
                                ComponentKind::Microcontroller
                            } else {
                                ComponentKind::Custom(sym.name.clone())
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
                                let tag = match kind {
                                    ComponentKind::Resistor => "Resistor",
                                    ComponentKind::Capacitor => "Capacitor",
                                    ComponentKind::Inductor => "Inductor",
                                    ComponentKind::Diode => "Diode",
                                    ComponentKind::Bjt => "Bjt",
                                    ComponentKind::Mosfet => "Mosfet",
                                    ComponentKind::OpAmp => "OpAmp",
                                    ComponentKind::VoltageRegulator => "VoltageRegulator",
                                    ComponentKind::Microcontroller => "Microcontroller",
                                    ComponentKind::Custom(_) => "Custom",
                                    _ => "Resistor",
                                };
                                let item = core_pcb::unified_component::UnifiedComponent {
                                    id: format!("kicad:{}", sym.name),
                                    name: sym.name.clone(),
                                    description: sym.description.clone(),
                                    category: "KiCad".into(),
                                    ref_prefix: sym.reference_prefix.clone(),
                                    default_value: sym.name.clone(),
                                    default_footprint: sym.default_footprint.clone(),
                                    package: "KiCad".into(),
                                    package_height_mm: 1.5,
                                    manufacturer: "KiCad".into(),
                                    mpn: sym.name.clone(),
                                    datasheet_url: String::new(),
                                    pin_count: sym.pins.len(),
                                    sim_kind_tag: tag.into(),
                                    spice_model: None,
                                    source: core_pcb::unified_component::ComponentSource::CuratedLibrary,
                                };
                                state.pending_placement = Some(PendingSchematicPlacement::Symbol(Box::new(item)));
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
}

mod canvas;
mod modals;
mod panels;

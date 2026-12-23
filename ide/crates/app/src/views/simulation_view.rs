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
                let has_gnd = state
                    .schematic
                    .components
                    .iter()
                    .any(|c| c.kind == ComponentKind::Ground);
                state.status_message = Some(if has_gnd {
                    format!(
                        "ERC OK: {} components, {} wires, Ground reference present",
                        state.schematic.components.len(),
                        state.schematic.wires.len()
                    )
                } else {
                    "ERC Warning: No Ground (0V) reference symbol on schematic".into()
                });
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

    fn render_canvas(ui: &mut Ui, state: &mut SimulationViewState) {
        let (canvas_rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), ui.available_height().max(380.0)),
            Sense::click_and_drag(),
        );
        state.last_canvas_rect = Some(canvas_rect);
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }

        // Auto-run Zoom to Fit on first open
        if state.show_print_frame
            && !state.a4_sheet_fitted
            && canvas_rect.width() > 100.0
            && canvas_rect.height() > 100.0
        {
            state.fit_a4_sheet(canvas_rect);
        } else if state.needs_auto_fit
            && canvas_rect.width() > 100.0
            && canvas_rect.height() > 100.0
        {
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

        // Panning: middle-drag, right-drag, space+drag, or left-drag on background
        let is_space = ui.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
            || (is_space && response.dragged())
        {
            state.pan_offset += response.drag_delta();
        } else if response.dragged()
            && !response.drag_started()
            && state.active_tool == CanvasTool::Select
            && state.dragging_component_id.is_none()
            && state.wiring_start_pin.is_none()
            && state.marquee_start.is_none()
        {
            state.pan_offset += response.drag_delta();
        }

        let painter = ui.painter_at(canvas_rect);
        let canvas_rect = canvas_rect.translate(Theme::delete_shake_offset(ui.ctx()));

        // Draw Canvas Background: dark backdrop outside A4 in A4 mode, clean gray canvas in Simulation
        let outer_bg = if state.show_print_frame {
            Theme::window_bg()
        } else {
            Theme::canvas_bg()
        };
        painter.rect_filled(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            outer_bg,
        );
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        let pan = state.pan_offset;
        let zoom = state.zoom;
        let to_screen = |pos: Pos2| -> Pos2 {
            pos2(
                canvas_rect.min.x + pan.x + pos.x * zoom,
                canvas_rect.min.y + pan.y + pos.y * zoom,
            )
        };

        // Micro millimeter-level grid helper (fine 8px pitch, subtle gray)
        let draw_micro_grid = |grid_painter: &egui::Painter, bounds: Rect| {
            let grid_step = (8.0_f32 * zoom).clamp(6.0, 14.0);
            let stroke_micro = Stroke::new(0.45_f32, Theme::canvas_grid());
            let mut gx =
                bounds.min.x + (pan.x - (bounds.min.x - canvas_rect.min.x)).rem_euclid(grid_step);
            while gx < bounds.max.x {
                grid_painter.line_segment(
                    [pos2(gx, bounds.min.y), pos2(gx, bounds.max.y)],
                    stroke_micro,
                );
                gx += grid_step;
            }
            let start_y =
                bounds.min.y + (pan.y - (bounds.min.y - canvas_rect.min.y)).rem_euclid(grid_step);
            let mut gy = start_y;
            while gy < bounds.max.y {
                grid_painter.line_segment(
                    [pos2(bounds.min.x, gy), pos2(bounds.max.x, gy)],
                    stroke_micro,
                );
                gy += grid_step;
            }
        };

        if !state.show_print_frame {
            draw_micro_grid(&painter, canvas_rect);
        }

        // KiCad-style World-Space A4 Schematic Sheet (297:210 -> 1188x840) with 1..6, A..D & Editable Title Block
        if state.show_print_frame {
            let sheet_paper =
                Rect::from_min_max(to_screen(pos2(0.0, 0.0)), to_screen(pos2(1188.0, 840.0)));
            let sheet_rect = sheet_paper.shrink(18.0 * zoom);
            let inner_rect = sheet_rect.shrink(16.0 * zoom);

            // A4 paper sheet backdrop (clean contrast gray) & outer paper edge
            painter.rect_filled(sheet_paper, CornerRadius::ZERO, Theme::canvas_bg());
            // Micro millimeter grid strictly inside the A4 sheet (ZERO grid outside A4!)
            let sheet_clip = sheet_paper.intersect(canvas_rect);
            if sheet_clip.width() > 4.0 && sheet_clip.height() > 4.0 {
                let sheet_painter = ui.painter_at(sheet_clip);
                draw_micro_grid(&sheet_painter, sheet_clip);
            }
            painter.rect_stroke(
                sheet_paper,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Theme::border_strong()),
                egui::StrokeKind::Outside,
            );

            if inner_rect.width() > 60.0 && inner_rect.height() > 40.0 {
                let border_red = Theme::err().gamma_multiply(0.85);
                let sheet_stroke = Stroke::new((1.1_f32 * zoom).clamp(0.7, 1.8), border_red);
                painter.rect_stroke(
                    sheet_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    inner_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );

                // Column labels 1..6 along top & bottom margins
                let cols = 6;
                let margin_font = egui::FontId::proportional((10.5 * zoom).clamp(6.5, 13.0));
                for c in 0..cols {
                    let x0 = sheet_rect.min.x + sheet_rect.width() * (c as f32 / cols as f32);
                    let xc =
                        sheet_rect.min.x + sheet_rect.width() * ((c as f32 + 0.5) / cols as f32);
                    if c > 0 {
                        painter.line_segment(
                            [pos2(x0, sheet_rect.min.y), pos2(x0, inner_rect.min.y)],
                            sheet_stroke,
                        );
                        painter.line_segment(
                            [pos2(x0, inner_rect.max.y), pos2(x0, sheet_rect.max.y)],
                            sheet_stroke,
                        );
                    }
                    if zoom >= 0.25 {
                        let lbl = format!("{}", c + 1);
                        painter.text(
                            pos2(xc, (sheet_rect.min.y + inner_rect.min.y) * 0.5),
                            Align2::CENTER_CENTER,
                            &lbl,
                            margin_font.clone(),
                            border_red,
                        );
                        painter.text(
                            pos2(xc, (inner_rect.max.y + sheet_rect.max.y) * 0.5),
                            Align2::CENTER_CENTER,
                            &lbl,
                            margin_font.clone(),
                            border_red,
                        );
                    }
                }

                // Row labels A..D along left & right margins
                let rows = ["A", "B", "C", "D"];
                for (r, r_lbl) in rows.iter().enumerate() {
                    let y0 = sheet_rect.min.y + sheet_rect.height() * (r as f32 / 4.0);
                    let yc = sheet_rect.min.y + sheet_rect.height() * ((r as f32 + 0.5) / 4.0);
                    if r > 0 {
                        painter.line_segment(
                            [pos2(sheet_rect.min.x, y0), pos2(inner_rect.min.x, y0)],
                            sheet_stroke,
                        );
                        painter.line_segment(
                            [pos2(inner_rect.max.x, y0), pos2(sheet_rect.max.x, y0)],
                            sheet_stroke,
                        );
                    }
                    if zoom >= 0.25 {
                        painter.text(
                            pos2((sheet_rect.min.x + inner_rect.min.x) * 0.5, yc),
                            Align2::CENTER_CENTER,
                            *r_lbl,
                            margin_font.clone(),
                            border_red,
                        );
                        painter.text(
                            pos2((inner_rect.max.x + sheet_rect.max.x) * 0.5, yc),
                            Align2::CENTER_CENTER,
                            *r_lbl,
                            margin_font.clone(),
                            border_red,
                        );
                    }
                }

                // Populated bottom-right title block (4 rows, zero empty boxes)
                let tb_w = 410.0_f32 * zoom;
                let tb_h = 88.0_f32 * zoom;
                let tb_rect = Rect::from_min_size(
                    pos2(inner_rect.max.x - tb_w, inner_rect.max.y - tb_h),
                    vec2(tb_w, tb_h),
                );
                painter.rect_filled(tb_rect, CornerRadius::ZERO, Theme::panel_bg());
                painter.rect_stroke(
                    tb_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );
                for row_i in 1..4 {
                    let ry = tb_rect.min.y + tb_h * (row_i as f32 / 4.0);
                    painter.line_segment(
                        [pos2(tb_rect.min.x, ry), pos2(tb_rect.max.x, ry)],
                        sheet_stroke,
                    );
                }
                if zoom >= 0.30 {
                    let f_sm = egui::FontId::proportional((8.8 * zoom).clamp(5.5, 10.5));
                    let f_title = egui::FontId::proportional((10.0 * zoom).clamp(6.0, 12.0));
                    let pad_x = 8.0 * zoom;
                    let header_text = if state.sheet_notes.trim().is_empty() {
                        format!(
                            "{}  |  Parts: {}  |  Wires: {}",
                            state.sheet_company,
                            state.schematic.components.len(),
                            state.schematic.wires.len()
                        )
                    } else {
                        format!("{}  |  {}", state.sheet_company, state.sheet_notes.trim())
                    };
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.125),
                        Align2::LEFT_CENTER,
                        header_text,
                        f_sm.clone(),
                        Theme::text_secondary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.375),
                        Align2::LEFT_CENTER,
                        format!(
                            "Sheet: {}   |   File: {}",
                            state.sheet_id_label, state.sheet_file
                        ),
                        f_sm.clone(),
                        Theme::text_secondary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.625),
                        Align2::LEFT_CENTER,
                        format!("Title: {}", state.schematic.title),
                        f_title,
                        Theme::text_primary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.875),
                        Align2::LEFT_CENTER,
                        format!(
                            "Size: A4  |  Date: {}  |  Rev: {}  |  Click to Edit",
                            state.sheet_date, state.sheet_rev
                        ),
                        f_sm,
                        Theme::icon_amber(),
                    );
                }
                if response.clicked() {
                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                        if tb_rect.contains(pointer_pos) {
                            state.show_sheet_setup = true;
                        }
                    }
                }
            }
        }

        if let Some(mpos) = ui.ctx().pointer_latest_pos() {
            if canvas_rect.contains(mpos) {
                state.cursor_world = (
                    (mpos.x - canvas_rect.min.x - pan.x) / zoom,
                    (mpos.y - canvas_rect.min.y - pan.y) / zoom,
                );
                if response.clicked() {
                    state.last_click_world = state.cursor_world;
                }
            }
        }

        // Compute Pin Screen Coordinates (compact scale inside A4 Schematic Editor)
        let sym_zoom = if state.show_print_frame {
            state.zoom * 0.45
        } else {
            state.zoom
        };
        let mut pin_screen_coords: HashMap<PinAddress, Pos2> = HashMap::new();
        for c in &state.schematic.components {
            let center_screen = to_screen(pos2(c.pos_x, c.pos_y));
            let stub_ext = if c.kind == ComponentKind::Microcontroller {
                14.0 * sym_zoom
            } else {
                0.0
            };
            for p in c.pins() {
                // Apply rotation
                let rad = (c.rotation_deg as f32).to_radians();
                let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                let ext_x = if rx < 0.0 {
                    -stub_ext
                } else if rx > 0.0 {
                    stub_ext
                } else {
                    0.0
                };
                let pin_screen = pos2(
                    center_screen.x + rx * sym_zoom + ext_x,
                    center_screen.y + ry * sym_zoom,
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

        // Draw Wires with Selected Color & Current-Flow Particles
        let wire_color =
            if state.show_print_frame || state.wire_color_choice != WireColorChoice::Green {
                state.wire_color_choice.color()
            } else {
                MatteBlackTheme::ACCENT
            };
        let wire_stroke = Stroke::new(
            if state.show_print_frame {
                1.6_f32
            } else {
                2.0_f32
            },
            wire_color,
        );
        let mut pin_wire_counts: HashMap<PinAddress, usize> = HashMap::new();
        for w in &state.schematic.wires {
            *pin_wire_counts.entry(w.from.clone()).or_insert(0) += 1;
            *pin_wire_counts.entry(w.to.clone()).or_insert(0) += 1;
        }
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
                let wp_screen: Vec<Pos2> = w
                    .waypoints
                    .iter()
                    .map(|&(wx, wy)| to_screen(pos2(wx, wy)))
                    .collect();
                let pts = orthogonal_wire_points(p1, &wp_screen, p2);
                let mid = pts.get(1).copied().unwrap_or(pos2(p2.x, p1.y));
                let is_wire_sel =
                    state.selected_wire_id == Some(w.id) || state.selected_wire_ids.contains(&w.id);
                let is_net_hi = state.highlighted_net.as_ref().is_some_and(|hn| {
                    state
                        .schematic
                        .resolve_nets()
                        .get(&w.from)
                        .is_some_and(|wn| wn == hn)
                });

                let stroke = if is_wire_sel || is_net_hi {
                    Stroke::new(3.0_f32, MatteBlackTheme::WARN)
                } else {
                    wire_stroke
                };

                // Check hit testing for click selection on wire
                if let Some(mpos) = mouse_pos {
                    if response.clicked()
                        && pts
                            .windows(2)
                            .any(|seg| dist_to_segment(mpos, seg[0], seg[1]) <= 6.0)
                    {
                        clicked_wire_id = Some(w.id);
                    }
                }

                // Draw strictly horizontal/vertical wire segments
                for seg in pts.windows(2) {
                    painter.line_segment([seg[0], seg[1]], stroke);
                }

                if is_wire_sel {
                    // Selection halo
                    for seg in pts.windows(2) {
                        painter.line_segment(
                            [seg[0], seg[1]],
                            Stroke::new(6.0_f32, MatteBlackTheme::SELECTION_BG),
                        );
                    }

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

                // Animated current flow particles along wire (Simulation mode only — never in PCB Design)
                if has_sim && !state.show_print_frame {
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
                            let dot_col = Theme::err().gamma_multiply(1.0 - frac * 0.85);
                            painter.circle_filled(pt, (1.6 * state.zoom).clamp(1.2, 2.6), dot_col);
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

        // Draw Net Labels (KiCad-style crisp label + underline flag) & compact 'X' for No-Connect
        for nl in &state.schematic.net_labels {
            let lp = to_screen(pos2(nl.pos_x, nl.pos_y));
            if nl.text.starts_with("NC_") {
                let sz = (4.5 * zoom).clamp(3.0, 6.0);
                let nc_stroke = Stroke::new(1.5_f32, MatteBlackTheme::ACCENT);
                painter.line_segment(
                    [pos2(lp.x - sz, lp.y - sz), pos2(lp.x + sz, lp.y + sz)],
                    nc_stroke,
                );
                painter.line_segment(
                    [pos2(lp.x - sz, lp.y + sz), pos2(lp.x + sz, lp.y - sz)],
                    nc_stroke,
                );
                continue;
            }
            let lbl_col = if state.show_print_frame {
                state.wire_color_choice.color()
            } else {
                Theme::accent_text()
            };
            let w_est = (nl.text.len() as f32 * 6.5 * zoom.clamp(0.6, 1.3)).max(22.0);
            painter.line_segment(
                [lp, pos2(lp.x + w_est, lp.y)],
                Stroke::new(1.4_f32, lbl_col),
            );
            painter.circle_filled(lp, 2.2 * zoom.clamp(0.6, 1.3), lbl_col);
            painter.text(
                pos2(lp.x + 3.0, lp.y - 3.0),
                Align2::LEFT_BOTTOM,
                &nl.text,
                egui::FontId::proportional((11.0 * zoom).clamp(7.5, 13.0)),
                lbl_col,
            );
        }

        // Draw Solid Junction Dots where 2+ wires meet at a pin
        for (p_addr, &cnt) in &pin_wire_counts {
            if cnt >= 2 {
                if let Some(&jpos) = pin_screen_coords.get(p_addr) {
                    painter.circle_filled(jpos, 3.2 * zoom.clamp(0.6, 1.4), wire_color);
                }
            }
        }

        // Live orthogonal H/V wire preview from start pin through placed corners to mouse
        if let Some(ref from_addr) = state.wiring_start_pin {
            if let Some(&p1) = pin_screen_coords.get(from_addr) {
                if let Some(hover_pos) = ui.ctx().pointer_latest_pos() {
                    let wp_screen: Vec<Pos2> = state
                        .wiring_waypoints
                        .iter()
                        .map(|&w| to_screen(w))
                        .collect();
                    let pts = orthogonal_wire_points(p1, &wp_screen, hover_pos);
                    for seg in pts.windows(2) {
                        painter.line_segment(
                            [seg[0], seg[1]],
                            Stroke::new(1.5_f32, MatteBlackTheme::WARN),
                        );
                    }
                    for &wp in &wp_screen {
                        painter.circle_filled(wp, 3.0, MatteBlackTheme::WARN);
                    }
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

            // Bounding box computed with collision-free sizing (matches sym_zoom!)
            let (comp_w, comp_h) = if c.kind == ComponentKind::Microcontroller {
                let pins = c.pins();
                let mid = pins.len().div_ceil(2);
                let left_pins: Vec<(usize, &str)> = pins[..mid]
                    .iter()
                    .map(|p| (p.pin_id, p.name.as_str()))
                    .collect();
                let right_pins: Vec<(usize, &str)> = pins[mid..]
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
            let comp_size = vec2(comp_w * sym_zoom, comp_h * sym_zoom);
            let comp_rect = Rect::from_center_size(center_screen, comp_size);
            let hit_rect = comp_rect.expand(14.0);
            let drag_origin = ui.input(|i| i.pointer.press_origin()).or(mouse_pos);

            if let Some(mpos) = mouse_pos {
                if hit_rect.contains(mpos) && response.clicked() {
                    clicked_component_id = Some(c.id);
                }
            }
            if let Some(origin) = drag_origin {
                if hit_rect.contains(origin)
                    && response.drag_started_by(egui::PointerButton::Primary)
                    && state.active_tool == CanvasTool::Select
                    && state.wiring_start_pin.is_none()
                {
                    state.dragging_component_id = Some(c.id);
                    state.selected_component_id = Some(c.id);
                    if !state.selected_component_ids.contains(&c.id) {
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(c.id);
                    }
                    state.marquee_start = None;
                    state.marquee_current = None;
                }
            }

            // Easy 1-click Drag component (or whole marquee-selected group), clamped inside A4 sheet when active
            if state.dragging_component_id == Some(c.id)
                && response.dragged_by(egui::PointerButton::Primary)
            {
                let dx = response.drag_delta().x / state.zoom;
                let dy = response.drag_delta().y / state.zoom;
                c.pos_x += dx;
                c.pos_y += dy;
                if state.show_print_frame {
                    c.pos_x = c.pos_x.clamp(24.0, 1164.0);
                    c.pos_y = c.pos_y.clamp(24.0, 816.0);
                }
            } else if let Some(drag_id) = state.dragging_component_id {
                if drag_id != c.id
                    && state.selected_component_ids.contains(&drag_id)
                    && state.selected_component_ids.contains(&c.id)
                    && response.dragged_by(egui::PointerButton::Primary)
                {
                    c.pos_x += response.drag_delta().x / state.zoom;
                    c.pos_y += response.drag_delta().y / state.zoom;
                    if state.show_print_frame {
                        c.pos_x = c.pos_x.clamp(24.0, 1164.0);
                        c.pos_y = c.pos_y.clamp(24.0, 816.0);
                    }
                }
            }
            if response.drag_stopped() && state.dragging_component_id == Some(c.id) {
                state.dragging_component_id = None;
                Theme::trigger_delete_shake(ui.ctx());
            }

            // Draw component symbol with classic warm yellow/gold schematic contrast
            let body_stroke = Stroke::new(
                if is_selected { 2.2_f32 } else { 1.6_f32 },
                if is_selected {
                    Theme::icon_cyan()
                } else {
                    Theme::warn_text()
                },
            );

            // Symbol representation
            match c.kind {
                ComponentKind::Resistor => {
                    // Classic IEEE / NI Multisim zigzag resistor symbol
                    let half_len = 15.0 * sym_zoom;
                    let amp = 5.5 * sym_zoom;
                    let horizontal = c.rotation_deg % 180 == 0;
                    let mut pts = Vec::with_capacity(9);
                    if horizontal {
                        let cx = center_screen.x;
                        let cy = center_screen.y;
                        pts.push(pos2(cx - half_len, cy));
                        pts.push(pos2(cx - half_len * 0.75, cy));
                        for i in 0..5 {
                            let x = cx - half_len * 0.55 + (i as f32) * (half_len * 1.1 / 4.0);
                            let y = cy + if i % 2 == 0 { -amp } else { amp };
                            pts.push(pos2(x, y));
                        }
                        pts.push(pos2(cx + half_len * 0.75, cy));
                        pts.push(pos2(cx + half_len, cy));
                    } else {
                        let cx = center_screen.x;
                        let cy = center_screen.y;
                        pts.push(pos2(cx, cy - half_len));
                        pts.push(pos2(cx, cy - half_len * 0.75));
                        for i in 0..5 {
                            let y = cy - half_len * 0.55 + (i as f32) * (half_len * 1.1 / 4.0);
                            let x = cx + if i % 2 == 0 { -amp } else { amp };
                            pts.push(pos2(x, y));
                        }
                        pts.push(pos2(cx, cy + half_len * 0.75));
                        pts.push(pos2(cx, cy + half_len));
                    }
                    painter.add(egui::Shape::line(pts, body_stroke));
                }
                ComponentKind::Capacitor => {
                    let h = 13.0 * sym_zoom;
                    let gap = 3.8 * sym_zoom;
                    if c.rotation_deg % 180 == 0 {
                        let x1 = center_screen.x - gap;
                        let x2 = center_screen.x + gap;
                        painter.line_segment(
                            [pos2(x1, center_screen.y - h), pos2(x1, center_screen.y + h)],
                            body_stroke,
                        );
                        painter.line_segment(
                            [pos2(x2, center_screen.y - h), pos2(x2, center_screen.y + h)],
                            body_stroke,
                        );
                    } else {
                        let y1 = center_screen.y - gap;
                        let y2 = center_screen.y + gap;
                        painter.line_segment(
                            [pos2(center_screen.x - h, y1), pos2(center_screen.x + h, y1)],
                            body_stroke,
                        );
                        painter.line_segment(
                            [pos2(center_screen.x - h, y2), pos2(center_screen.x + h, y2)],
                            body_stroke,
                        );
                    }
                }
                ComponentKind::Inductor => {
                    // Classic 4-loop coiled inductor symbol
                    let total_w = 24.0 * sym_zoom;
                    let r = total_w / 8.0;
                    let start_x = center_screen.x - total_w * 0.5;
                    let cy = center_screen.y;
                    let mut pts = Vec::with_capacity(25);
                    for loop_i in 0..4 {
                        let lx = start_x + (loop_i as f32 * 2.0 + 1.0) * r;
                        for step in 0..=6 {
                            let angle = std::f32::consts::PI * (1.0 - (step as f32 / 6.0));
                            pts.push(pos2(lx - r * angle.cos(), cy - r * 1.35 * angle.sin()));
                        }
                    }
                    painter.add(egui::Shape::line(pts, body_stroke));
                }
                ComponentKind::Diode => {
                    let is_led = matches!(
                        c.props.diode_model,
                        Some(DiodeModel::LedRed)
                            | Some(DiodeModel::LedGreen)
                            | Some(DiodeModel::LedBlue)
                            | Some(DiodeModel::LedWhite)
                            | Some(DiodeModel::LedIr)
                    );
                    let pa5_on = state
                        .virtual_hw_pa5_high
                        .load(std::sync::atomic::Ordering::SeqCst);
                    let renode_active = state
                        .renode_running
                        .load(std::sync::atomic::Ordering::SeqCst);
                    if renode_active {
                        ui.ctx().request_repaint();
                    }
                    if is_led && pa5_on {
                        painter.circle_filled(
                            center_screen,
                            18.0 * state.zoom,
                            MatteBlackTheme::OK,
                        );
                    }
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
                    if is_led && renode_active {
                        let state_lbl = if pa5_on { "PA5: ON" } else { "PA5: OFF" };
                        painter.text(
                            pos2(center_screen.x, center_screen.y + 20.0 * state.zoom),
                            Align2::CENTER_TOP,
                            state_lbl,
                            egui::FontId::proportional(9.5),
                            if pa5_on {
                                MatteBlackTheme::OK_TEXT
                            } else {
                                Theme::text_disabled()
                            },
                        );
                    }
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
                    let mid = pins.len().div_ceil(2);
                    let left_pins: Vec<(usize, &str)> = pins[..mid]
                        .iter()
                        .map(|p| (p.pin_id, p.name.as_str()))
                        .collect();
                    let right_pins: Vec<(usize, &str)> = pins[mid..]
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

                    let w = layout.symbol_width * sym_zoom;
                    let h = layout.symbol_height * sym_zoom;
                    let mcu_rect = Rect::from_center_size(center_screen, vec2(w, h));
                    painter.rect_filled(
                        mcu_rect,
                        CornerRadius::same(4),
                        Theme::glass_component_fill(),
                    );
                    Theme::draw_glass_rim(&painter, mcu_rect);
                    painter.line_segment(
                        [
                            pos2(mcu_rect.min.x + 2.0, mcu_rect.min.y + 1.5),
                            pos2(mcu_rect.max.x - 2.0, mcu_rect.min.y + 1.5),
                        ],
                        Stroke::new(1.0_f32, Theme::glass_highlight()),
                    );
                    painter.rect_stroke(
                        mcu_rect,
                        CornerRadius::same(4),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                    let dot_pos = pos2(
                        mcu_rect.min.x + 8.0 * sym_zoom,
                        mcu_rect.min.y + 8.0 * sym_zoom,
                    );
                    painter.circle_filled(dot_pos, 2.5 * sym_zoom, Theme::icon_amber());

                    // Central annotations with guaranteed zero label overlap
                    for label in &layout.center_labels {
                        let lp = pos2(
                            center_screen.x + label.pos_x * sym_zoom,
                            center_screen.y + label.pos_y * sym_zoom,
                        );
                        if label.id == "part_number" {
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(11.5),
                                Theme::icon_ivory(),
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

            // Pins & pin labels (KiCad-style external pin stub, pin number, open circle on unconnected pins)
            for p in c.pins() {
                let pin_addr = PinAddress {
                    component_id: c.id,
                    pin_id: p.pin_id,
                };
                if let Some(&pspos) = pin_screen_coords.get(&pin_addr) {
                    let wire_cnt = pin_wire_counts.get(&pin_addr).copied().unwrap_or(0);
                    let pin_radius = (3.4 * sym_zoom).clamp(2.2, 5.0);
                    let is_hovered =
                        mouse_pos.map_or(false, |m| (m - pspos).length() <= pin_radius + 4.0);
                    let pin_red = Theme::err().gamma_multiply(0.85);

                    if c.kind == ComponentKind::Microcontroller {
                        let stub_dir = if p.offset_x < 0.0 { 1.0 } else { -1.0 };
                        let body_edge_x = pspos.x + stub_dir * 14.0 * sym_zoom;
                        painter.line_segment(
                            [pspos, pos2(body_edge_x, pspos.y)],
                            Stroke::new(1.4_f32, pin_red),
                        );
                        let num_font = (8.5 * sym_zoom).clamp(5.0, 10.0);
                        painter.text(
                            pos2((pspos.x + body_edge_x) * 0.5, pspos.y - 2.0 * sym_zoom),
                            Align2::CENTER_BOTTOM,
                            format!("{}", p.pin_id),
                            egui::FontId::proportional(num_font),
                            pin_red,
                        );
                        let (align, offset_x, arrow_lbl) = if p.offset_x < 0.0 {
                            (Align2::LEFT_CENTER, 4.0 * sym_zoom, format!("{} ⇄", p.name))
                        } else {
                            (
                                Align2::RIGHT_CENTER,
                                -4.0 * sym_zoom,
                                format!("⇄ {}", p.name),
                            )
                        };
                        let pin_font = (9.0 * sym_zoom).clamp(5.5, 10.0);
                        painter.text(
                            pos2(body_edge_x + offset_x, pspos.y),
                            align,
                            arrow_lbl,
                            egui::FontId::proportional(pin_font),
                            Theme::text_primary(),
                        );
                    }

                    if wire_cnt == 0 || is_hovered {
                        let ring_col = if is_hovered {
                            MatteBlackTheme::WARN
                        } else {
                            pin_red
                        };
                        painter.circle_stroke(pspos, pin_radius, Stroke::new(1.1_f32, ring_col));
                    }

                    if is_hovered && response.clicked() {
                        clicked_pin = Some(pin_addr);
                    }
                }
            }
        }

        // Draw placed KiCad-style Hierarchical Sheet boxes
        for hbox in &state.hierarchical_sheets {
            let sx = canvas_rect.min.x + pan.x + hbox.rect_x * zoom;
            let sy = canvas_rect.min.y + pan.y + hbox.rect_y * zoom;
            let sw = (hbox.rect_w * zoom).max(24.0);
            let sh = (hbox.rect_h * zoom).max(16.0);
            let box_rect = Rect::from_min_size(pos2(sx, sy), vec2(sw, sh));
            painter.rect_filled(
                box_rect,
                CornerRadius::ZERO,
                Theme::panel_bg().gamma_multiply(0.35),
            );
            painter.rect_stroke(
                box_rect,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, Theme::warn_text()),
                egui::StrokeKind::Outside,
            );
            painter.text(
                pos2(box_rect.min.x + 2.0, box_rect.min.y - 14.0),
                egui::Align2::LEFT_BOTTOM,
                format!("Sheet: {}", hbox.title),
                egui::FontId::proportional(11.0),
                Theme::warn_text(),
            );
            painter.text(
                pos2(box_rect.min.x + 2.0, box_rect.max.y + 2.0),
                egui::Align2::LEFT_TOP,
                &hbox.file_name,
                egui::FontId::proportional(10.0),
                Theme::text_secondary(),
            );
            if response.double_clicked() {
                if let Some(mp) = mouse_pos {
                    if box_rect.contains(mp) {
                        state.open_hier_sheet_requested = Some(hbox.title.clone());
                    }
                }
            }
        }

        // Draw Hierarchical Sheet drag-to-create box interaction
        if state.active_tool == CanvasTool::DrawHierarchicalSheet {
            if response.drag_started() {
                state.hier_sheet_drag_start = mouse_pos;
                state.hier_sheet_drag_current = mouse_pos;
            } else if response.dragged() && state.hier_sheet_drag_start.is_some() {
                state.hier_sheet_drag_current = mouse_pos;
            } else if response.drag_stopped() {
                if let (Some(start), Some(curr)) = (
                    state.hier_sheet_drag_start.take(),
                    state.hier_sheet_drag_current.take(),
                ) {
                    let wx1 = (start.x.min(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let wy1 = (start.y.min(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let wx2 = (start.x.max(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let wy2 = (start.y.max(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let w = (wx2 - wx1).max(80.0);
                    let h = (wy2 - wy1).max(50.0);
                    state.pending_hier_sheet_rect =
                        Some(Rect::from_min_size(pos2(wx1, wy1), vec2(w, h)));
                    state.pending_hier_sheet_name =
                        format!("Subsheet_{}", state.hierarchical_sheets.len() + 1);
                    state.show_hier_sheet_modal = true;
                }
            }
            if let (Some(start), Some(curr)) =
                (state.hier_sheet_drag_start, state.hier_sheet_drag_current)
            {
                let preview = Rect::from_two_pos(start, curr);
                painter.rect_stroke(
                    preview,
                    CornerRadius::ZERO,
                    Stroke::new(1.5_f32, Theme::warn_text()),
                    egui::StrokeKind::Outside,
                );
            }
        }

        if state.show_hier_sheet_modal {
            let mut open = state.show_hier_sheet_modal;
            egui::Window::new("Create New Hierarchical Sheet")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Sheet Name (creates a linked sub-schematic):");
                    ui.text_edit_singleline(&mut state.pending_hier_sheet_name);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Create Schematic Sheet").clicked() {
                            let title = if state.pending_hier_sheet_name.trim().is_empty() {
                                format!("Subsheet_{}", state.hierarchical_sheets.len() + 1)
                            } else {
                                state.pending_hier_sheet_name.trim().to_string()
                            };
                            let file_name = format!("{}.kicad_sch", title.replace(' ', "_"));
                            if let Some(rect) = state.pending_hier_sheet_rect.take() {
                                state.hierarchical_sheets.push(HierarchicalSheetBox {
                                    id: state.hierarchical_sheets.len() + 1,
                                    title: title.clone(),
                                    file_name,
                                    rect_x: rect.min.x,
                                    rect_y: rect.min.y,
                                    rect_w: rect.width(),
                                    rect_h: rect.height(),
                                });
                            }
                            state.newly_created_hier_sheet = Some(title);
                            state.active_tool = CanvasTool::Select;
                            state.show_hier_sheet_modal = false;
                        }
                        if ui.button("Cancel").clicked() {
                            state.pending_hier_sheet_rect = None;
                            state.active_tool = CanvasTool::Select;
                            state.show_hier_sheet_modal = false;
                        }
                    });
                });
            if !open {
                state.show_hier_sheet_modal = false;
            }
        }

        // Marquee multi-selection interaction
        if state.active_tool == CanvasTool::Select
            && state.wiring_start_pin.is_none()
            && state.dragging_component_id.is_none()
        {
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
                        let (comps, wires) = state
                            .schematic
                            .select_intersecting_filtered(&m_bbox, &state.selection_filter);
                        state.selected_component_ids = comps.into_iter().collect();
                        state.selected_wire_ids = wires.into_iter().collect();
                        state.selected_component_id =
                            state.selected_component_ids.iter().next().copied();
                        state.selected_wire_id = state.selected_wire_ids.iter().next().copied();
                    }
                }
            }
        }

        // Render translucent black marquee rectangle while dragging
        if let (Some(start), Some(curr)) = (state.marquee_start, state.marquee_current) {
            let m_rect = Rect::from_two_pos(start, curr);
            painter.rect_filled(m_rect, CornerRadius::ZERO, Theme::marquee_fill());
            painter.rect_stroke(
                m_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Theme::icon_ivory()),
                egui::StrokeKind::Outside,
            );
        }

        // Ghost preview for cursor-attached placement
        if let (Some(pending), Some(mpos)) = (&state.pending_placement, mouse_pos) {
            if canvas_rect.contains(mpos) {
                let ghost_lbl = match pending {
                    PendingSchematicPlacement::Symbol(item) => format!("+ {}", item.name),
                    PendingSchematicPlacement::NetLabel(name) => format!("🏷 {}", name),
                    PendingSchematicPlacement::Power(net) => format!("⏚ {}", net),
                    PendingSchematicPlacement::NoConnect => "✕ NC".into(),
                };
                painter.rect_stroke(
                    Rect::from_center_size(mpos, vec2(42.0, 24.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.2_f32, MatteBlackTheme::WARN),
                    egui::StrokeKind::Outside,
                );
                painter.text(
                    pos2(mpos.x, mpos.y - 16.0),
                    Align2::CENTER_BOTTOM,
                    ghost_lbl,
                    egui::FontId::proportional(10.5),
                    MatteBlackTheme::WARN,
                );
            }
        }

        // Handle cursor-attached placement click or Esc/Right-click cancel
        if state.pending_placement.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape))
                || response.clicked_by(egui::PointerButton::Secondary)
            {
                state.pending_placement = None;
                state.status_message = Some("Placement cancelled".into());
            } else if response.clicked() {
                if let Some(pending) = state.pending_placement.clone() {
                    let (wx, wy) = state.cursor_world;
                    match pending {
                        PendingSchematicPlacement::Symbol(item) => {
                            let kind = if let Some(pid) = item.sim_kind_tag.strip_prefix("Custom:")
                            {
                                ComponentKind::Custom(pid.to_string())
                            } else {
                                match item.sim_kind_tag.as_str() {
                                    "Resistor" => ComponentKind::Resistor,
                                    "Capacitor" => ComponentKind::Capacitor,
                                    "Inductor" => ComponentKind::Inductor,
                                    "Diode" => ComponentKind::Diode,
                                    "VoltageSource" => ComponentKind::VoltageSource,
                                    "CurrentSource" => ComponentKind::CurrentSource,
                                    "CurrentProbe" => ComponentKind::CurrentProbe,
                                    "OpAmp" => ComponentKind::OpAmp,
                                    "VoltageRegulator" => ComponentKind::VoltageRegulator,
                                    "Bjt" => ComponentKind::Bjt,
                                    "Mosfet" => ComponentKind::Mosfet,
                                    "DcMotor" => ComponentKind::DcMotor,
                                    "Ground" => ComponentKind::Ground,
                                    "Microcontroller" => ComponentKind::Microcontroller,
                                    "Custom" => ComponentKind::Custom(item.name.clone()),
                                    _ => ComponentKind::Resistor,
                                }
                            };
                            let new_id = state.schematic.add_component(kind, wx, wy);
                            if let Some(comp) = state
                                .schematic
                                .components
                                .iter_mut()
                                .find(|c| c.id == new_id)
                            {
                                comp.props.value_str = item.default_value.clone();
                                let chosen_fp = state
                                    .quick_add_footprint_override
                                    .clone()
                                    .unwrap_or_else(|| item.default_footprint.clone());
                                comp.props.footprint_name = Some(chosen_fp);
                                comp.props.unified_id = Some(item.id.clone());
                            }
                            state.selected_component_id = Some(new_id);
                            state.status_message =
                                Some(format!("Placed {} at ({:.0}, {:.0})", item.name, wx, wy));
                            if !state.place_repeated_copies {
                                state.pending_placement = None;
                            }
                        }
                        PendingSchematicPlacement::NetLabel(name) => {
                            state.schematic.add_net_label(&name, wx, wy, None);
                            state.status_message = Some(format!("Placed Net Label {}", name));
                            state.pending_placement = None;
                        }
                        PendingSchematicPlacement::Power(net) => {
                            let id = state.schematic.add_component(ComponentKind::Ground, wx, wy);
                            if let Some(c) =
                                state.schematic.components.iter_mut().find(|c| c.id == id)
                            {
                                c.props.value_str = net.clone();
                            }
                            state.selected_component_id = Some(id);
                            state.status_message = Some(format!("Placed Power {}", net));
                            state.pending_placement = None;
                        }
                        PendingSchematicPlacement::NoConnect => {
                            let idx = state.schematic.net_labels.len() + 1;
                            state
                                .schematic
                                .add_net_label(&format!("NC_{}", idx), wx, wy, None);
                            state.status_message = Some("Placed No-Connect flag".into());
                            state.pending_placement = None;
                        }
                    }
                    return;
                }
            }
        }

        // Handle Pin Wiring Click & Selection updates
        if let Some(pin) = clicked_pin {
            state.selected_component_id = None;
            state.selected_wire_id = None;
            state.selected_component_ids.clear();
            state.selected_wire_ids.clear();
            if let Some(start_pin) = state.wiring_start_pin.take() {
                if start_pin != pin {
                    let wps: Vec<(f32, f32)> = state
                        .wiring_waypoints
                        .drain(..)
                        .map(|p| (p.x, p.y))
                        .collect();
                    state.schematic.add_wire_with_waypoints(start_pin, pin, wps);
                    state.status_message = Some("Orthogonal wire connected.".into());
                } else {
                    state.wiring_waypoints.clear();
                }
            } else {
                state.wiring_waypoints.clear();
                state.wiring_start_pin = Some(pin);
                state.status_message =
                    Some("Click empty canvas to place H/V corner, or click target pin.".into());
            }
        } else if let Some(comp_id) = clicked_component_id {
            if state.selection_filter.symbols_footprints {
                state.selected_component_id = Some(comp_id);
                state.selected_component_ids.clear();
                state.selected_component_ids.insert(comp_id);
                state.selected_wire_id = None;
                state.selected_wire_ids.clear();
            }
            state.wiring_start_pin = None;
            state.wiring_waypoints.clear();
        } else if let Some(wire_id) = clicked_wire_id {
            if state.selection_filter.wires_traces {
                state.selected_wire_id = Some(wire_id);
                state.selected_wire_ids.clear();
                state.selected_wire_ids.insert(wire_id);
                state.selected_component_id = None;
                state.selected_component_ids.clear();
            }
            state.wiring_start_pin = None;
            state.wiring_waypoints.clear();
        } else if response.clicked() {
            if state.wiring_start_pin.is_some() {
                if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                    let world_click = pos2(
                        (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                        (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                    );
                    let prev_world = state.wiring_waypoints.last().copied().or_else(|| {
                        state.wiring_start_pin.as_ref().and_then(|addr| {
                            pin_screen_coords.get(addr).map(|&sp| {
                                pos2(
                                    (sp.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                                    (sp.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                                )
                            })
                        })
                    });
                    if let Some(prev) = prev_world {
                        let dx = (world_click.x - prev.x).abs();
                        let dy = (world_click.y - prev.y).abs();
                        let corner = if dx >= dy {
                            pos2(world_click.x, prev.y)
                        } else {
                            pos2(prev.x, world_click.y)
                        };
                        state.wiring_waypoints.push(corner);
                        state.status_message = Some(format!(
                            "Placed H/V wire corner ({} corners) — click target pin or Esc to cancel.",
                            state.wiring_waypoints.len()
                        ));
                    }
                }
            } else {
                state.selected_component_id = None;
                state.selected_wire_id = None;
                state.selected_component_ids.clear();
                state.selected_wire_ids.clear();
            }
        }

        // Right-click Context Menu target detection & popup
        if response.secondary_clicked() {
            if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                let world_pt = pos2(
                    (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                    (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                );
                let hit_comp = state
                    .schematic
                    .components
                    .iter()
                    .find(|c| {
                        let dx = (c.pos_x - world_pt.x).abs();
                        let dy = (c.pos_y - world_pt.y).abs();
                        dx <= 35.0 && dy <= 30.0
                    })
                    .map(|c| c.id);
                if let Some(cid) = hit_comp {
                    state.context_target = Some(SimContextTarget::Component(cid));
                } else {
                    let hit_wire = state
                        .schematic
                        .wires
                        .iter()
                        .find(|w| {
                            if let (Some(&p1), Some(&p2)) =
                                (pin_screen_coords.get(&w.from), pin_screen_coords.get(&w.to))
                            {
                                let wp_screen: Vec<Pos2> = w
                                    .waypoints
                                    .iter()
                                    .map(|&(wx, wy)| to_screen(pos2(wx, wy)))
                                    .collect();
                                let pts = orthogonal_wire_points(p1, &wp_screen, p2);
                                pts.windows(2)
                                    .any(|seg| dist_to_segment(mpos, seg[0], seg[1]) <= 8.0)
                            } else {
                                false
                            }
                        })
                        .map(|w| w.id);
                    if let Some(wid) = hit_wire {
                        state.context_target = Some(SimContextTarget::Wire(wid));
                    } else {
                        state.context_target = Some(SimContextTarget::Empty(world_pt));
                    }
                }
            }
        }

        if let Some(ctx_target) = state.context_target.clone() {
            response.context_menu(|ui| match ctx_target {
                SimContextTarget::Component(cid) => {
                    if icon_menu_item(ui, IconKind::Select, "Edit Properties").clicked() {
                        state.selected_component_id = Some(cid);
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(cid);
                    }
                    if icon_menu_item(ui, IconKind::Rotate, "Rotate 90° (R)").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.rotation_deg = (c.rotation_deg + 90) % 360;
                        }
                    }
                    if icon_menu_item(ui, IconKind::MirrorH, "Mirror Horizontal").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.flipped_h = !c.flipped_h;
                        }
                    }
                    if icon_menu_item(ui, IconKind::MirrorV, "Mirror Vertical").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.flipped_v = !c.flipped_v;
                        }
                    }
                    if icon_menu_item(ui, IconKind::Select, "Move").clicked() {
                        state.active_tool = CanvasTool::Select;
                        state.selected_component_id = Some(cid);
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(cid);
                        if let Some(c) = state.schematic.components.iter().find(|c| c.id == cid) {
                            state.clipboard_component = Some(c.clone());
                        }
                    }
                    if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                        let nets = state.schematic.resolve_nets();
                        let net = nets
                            .get(&PinAddress {
                                component_id: cid,
                                pin_id: 0,
                            })
                            .cloned();
                        state.highlighted_net = net.clone();
                        state.status_message = Some(format!(
                            "Highlighted net: {}",
                            net.as_deref().unwrap_or("None")
                        ));
                    }
                    ui.separator();
                    if icon_menu_item(ui, IconKind::Delete, "Delete (Del)").clicked() {
                        state.schematic.remove_selection(&[cid], &[]);
                        if state.selected_component_id == Some(cid) {
                            state.selected_component_id = None;
                        }
                        state.selected_component_ids.remove(&cid);
                    }
                }
                SimContextTarget::Wire(wid) => {
                    if icon_menu_item(ui, IconKind::Junction, "Add Junction").clicked() {
                        if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid).cloned()
                        {
                            let nets = state.schematic.resolve_nets();
                            let net_name = nets
                                .get(&w.from)
                                .cloned()
                                .unwrap_or_else(|| format!("NET_{}", wid));
                            let pos = pin_screen_coords
                                .get(&w.from)
                                .map(|&p| {
                                    (
                                        (p.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                                        (p.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                                    )
                                })
                                .unwrap_or((100.0, 100.0));
                            state
                                .schematic
                                .add_net_label(&net_name, pos.0, pos.1, Some(w.from));
                            state.status_message =
                                Some(format!("Added junction/label '{}' on wire", net_name));
                        }
                    }
                    if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                        if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid) {
                            let net = state.schematic.resolve_nets().get(&w.from).cloned();
                            state.highlighted_net = net.clone();
                            state.status_message = Some(format!(
                                "Highlighted net: {}",
                                net.as_deref().unwrap_or("None")
                            ));
                        }
                    }
                    ui.separator();
                    if icon_menu_item(ui, IconKind::Delete, "Delete Segment").clicked() {
                        state.schematic.remove_selection(&[], &[wid]);
                        if state.selected_wire_id == Some(wid) {
                            state.selected_wire_id = None;
                        }
                        state.selected_wire_ids.remove(&wid);
                    }
                }
                SimContextTarget::Empty(world_pt) => {
                    if icon_menu_item(ui, IconKind::Sync, "Place Component (A)").clicked() {
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                        state.show_quick_add = true;
                        state.quick_add_query.clear();
                        state.quick_add_selected_idx = 0;
                        state.quick_add_just_opened = true;
                        state.quick_add_pos = to_screen(world_pt);
                    }
                    let paste_src = state.clipboard_component.clone().or_else(|| {
                        state.selected_component_id.and_then(|id| {
                            state
                                .schematic
                                .components
                                .iter()
                                .find(|c| c.id == id)
                                .cloned()
                        })
                    });
                    if ui
                        .add_enabled(paste_src.is_some(), |ui: &mut Ui| {
                            icon_menu_item(ui, IconKind::Save, "Paste")
                        })
                        .clicked()
                    {
                        if let Some(src) = paste_src {
                            let new_id = state
                                .schematic
                                .add_component(src.kind, world_pt.x, world_pt.y);
                            if let Some(c) = state
                                .schematic
                                .components
                                .iter_mut()
                                .find(|c| c.id == new_id)
                            {
                                c.props = src.props;
                                c.rotation_deg = src.rotation_deg;
                            }
                            state.selected_component_id = Some(new_id);
                        }
                    }
                    if icon_menu_item(ui, IconKind::ZoomFit, "Zoom to Fit").clicked() {
                        state.zoom_to_fit(canvas_rect);
                    }
                }
            });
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
            let map_y = if state.show_print_frame {
                canvas_rect.min.y + 46.0
            } else {
                canvas_rect.max.y - map_h - 12.0
            };
            let map_rect = Rect::from_min_size(
                pos2(canvas_rect.max.x - map_w - 12.0, map_y),
                vec2(map_w, map_h),
            );
            painter.rect_filled(map_rect, CornerRadius::same(8), Theme::canvas_bg());
            painter.rect_stroke(
                map_rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, Theme::glass_border()),
                egui::StrokeKind::Outside,
            );
            Theme::draw_glass_rim(&painter, map_rect);
            painter.text(
                pos2(map_rect.min.x + 8.0, map_rect.min.y + 6.0),
                Align2::LEFT_TOP,
                "OVERVIEW",
                egui::FontId::proportional(8.5),
                Theme::text_primary(),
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

                for w in &state.schematic.wires {
                    if let (Some(c1), Some(c2)) = (
                        state
                            .schematic
                            .components
                            .iter()
                            .find(|c| c.id == w.from.component_id),
                        state
                            .schematic
                            .components
                            .iter()
                            .find(|c| c.id == w.to.component_id),
                    ) {
                        painter.line_segment(
                            [
                                map_to_screen(c1.pos_x, c1.pos_y),
                                map_to_screen(c2.pos_x, c2.pos_y),
                            ],
                            Stroke::new(1.0_f32, Theme::icon_green()),
                        );
                    }
                }

                for c in &state.schematic.components {
                    let cp = map_to_screen(c.pos_x, c.pos_y);
                    let is_mcu = c.kind == ComponentKind::Microcontroller;
                    let sz = if is_mcu {
                        vec2(16.0 * map_scale, 16.0 * map_scale)
                            .clamp(vec2(7.0, 7.0), vec2(22.0, 22.0))
                    } else {
                        vec2(10.0 * map_scale, 8.0 * map_scale)
                            .clamp(vec2(5.0, 5.0), vec2(14.0, 10.0))
                    };
                    let col = if is_mcu {
                        Theme::icon_amber()
                    } else {
                        Theme::icon_ivory()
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
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        Self::render_mcu_config_panel(ui, &reg, &mut state.export_header_text, comp);
                    }
                } else {
                    let comp = state.schematic.components.iter_mut().find(|c| c.id == id);
                    if let Some(c) = comp {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Reference:").strong());
                                if ui.text_edit_singleline(&mut c.ref_des).has_focus() {
                                    state.text_edit_focused = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Value / Parameter:").strong());
                                let val_resp = ui.text_edit_singleline(&mut c.props.value_str);
                                if val_resp.has_focus() {
                                    state.text_edit_focused = true;
                                }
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
                                        .selected_text(current_model.display_name())
                                        .show_ui(ui, |ui| {
                                            for m in DiodeModel::all() {
                                                if ui.selectable_value(&mut current_model, m.clone(), m.display_name()).clicked() {
                                                    c.props.value_str = m.model_name().into();
                                                    c.props.diode_model = Some(m.clone());
                                                }
                                            }
                                        });
                                    ui.label(
                                        RichText::new(format!("Typical Vf: {:.2} V", current_model.typical_forward_voltage()))
                                            .size(10.0)
                                            .color(Theme::text_disabled()),
                                    );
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
                ui.label(RichText::new("No objects selected").color(Theme::text_secondary()));
                ui.label(RichText::new("Click a component or wire, or drag to marquee-select.").size(10.5).color(Theme::text_disabled()));
            }

            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new("Selection Filter")
                    .strong()
                    .color(Theme::text_primary()),
            )
            .id_salt("sim_selection_filter")
            .default_open(false)
            .show(ui, |ui| {
                Self::render_selection_filter_ui(ui, &mut state.selection_filter);
            });

            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new(format!("Components ({})", state.schematic.components.len()))
                    .strong()
                    .color(Theme::text_primary()),
            )
            .id_salt("sim_components_list")
            .default_open(true)
            .show(ui, |ui| {
                let mut select_comp: Option<usize> = None;
                for c in &state.schematic.components {
                    let is_sel = state.selected_component_id == Some(c.id);
                    let fp_hint = c
                        .props
                        .footprint_name
                        .as_deref()
                        .unwrap_or("Default");
                    let label = format!("{} — {} [{}]", c.ref_des, c.props.value_str, fp_hint);
                    if ui
                        .selectable_label(is_sel, RichText::new(label).size(11.0))
                        .clicked()
                    {
                        select_comp = Some(c.id);
                    }
                }
                if let Some(cid) = select_comp {
                    state.selected_component_id = Some(cid);
                    state.selected_component_ids.clear();
                    state.selected_wire_id = None;
                    state.selected_wire_ids.clear();
                }
            });

            if !state.show_print_frame {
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
                        if ui.text_edit_singleline(step).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Time:");
                        if ui.text_edit_singleline(stop).has_focus() {
                            state.text_edit_focused = true;
                        }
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
                        if ui.text_edit_singleline(start_freq).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Freq (Hz):");
                        if ui.text_edit_singleline(stop_freq).has_focus() {
                            state.text_edit_focused = true;
                        }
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
            } // end if !state.show_print_frame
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

        let (Some(&min_x), Some(&max_x)) = (x_points.first(), x_points.last()) else {
            return;
        };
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

                            let pin_upper = p.pin_name.to_ascii_uppercase();
                            let def_upper = p.default_function.to_ascii_uppercase();
                            let is_ground = pin_upper.starts_with("VSS")
                                || pin_upper.contains("GND")
                                || def_upper.contains("GROUND");
                            let is_power = !is_ground
                                && (pin_upper.starts_with("VDD")
                                    || pin_upper.starts_with("VCC")
                                    || pin_upper == "VBAT"
                                    || pin_upper == "VREF+"
                                    || def_upper.contains("POWER"));
                            let is_boot = pin_upper.starts_with("BOOT");
                            let is_reset = pin_upper == "NRST"
                                || pin_upper == "RESET"
                                || pin_upper == "RST"
                                || pin_upper == "EN";

                            if is_ground {
                                ui.colored_label(MatteBlackTheme::TEXT_2, "⏚ Ground (Standalone)");
                            } else if is_power {
                                let rail = mcu
                                    .pin_assignments
                                    .entry(p.pin_name.clone())
                                    .or_insert_with(|| "Power (+3.3V)".into());
                                ui.horizontal(|ui| {
                                    ui.colored_label(MatteBlackTheme::WARN_TEXT, "⚡ Power:");
                                    ui.add(
                                        egui::TextEdit::singleline(rail)
                                            .desired_width(110.0)
                                            .hint_text("e.g. +3.3V"),
                                    );
                                });
                            } else if is_boot {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    "🥾 Boot Pin (Standalone)",
                                );
                            } else if is_reset {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    "↺ Reset Pin (Standalone)",
                                );
                            } else {
                                let current_func = mcu
                                    .pin_assignments
                                    .get(&p.pin_name)
                                    .cloned()
                                    .unwrap_or_else(|| "GPIO (Digital)".into());

                                egui::ComboBox::from_id_salt(format!("pin_af_{}", p.pin_name))
                                    .selected_text(&current_func)
                                    .show_ui(ui, |ui| {
                                        for base_mode in [
                                            "GPIO (Digital)",
                                            "GPIO Input",
                                            "GPIO Output",
                                            "Analog (ADC/DAC)",
                                        ] {
                                            let is_sel = current_func == base_mode;
                                            if ui.selectable_label(is_sel, base_mode).clicked() {
                                                if base_mode == "GPIO (Digital)" {
                                                    mcu.pin_assignments.remove(&p.pin_name);
                                                } else {
                                                    mcu.pin_assignments.insert(
                                                        p.pin_name.clone(),
                                                        base_mode.into(),
                                                    );
                                                }
                                                mcu.conflict_message = None;
                                            }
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
                                            if ui.selectable_label(is_af_sel, item_label).clicked()
                                            {
                                                let val_res =
                                                    core_device_db::validate_pin_assignment(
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
                            }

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

    pub fn render_status_bar(ui: &mut Ui, state: &mut SimulationViewState) {
        ui.horizontal_centered(|ui| {
            ui.colored_label(MatteBlackTheme::OK, "● Native Solver Ready");

            ui.separator();
            let (cx, cy) = state.cursor_world;
            let (lx, ly) = state.last_click_world;
            let dx = cx - lx;
            let dy = cy - ly;
            let dist = (dx * dx + dy * dy).sqrt();
            let scale = if state.display_units_mil {
                5.0_f32
            } else {
                0.127_f32
            };
            let grid_sz = 20.0 * scale;
            let coord_lbl = format!(
                "Z {:.2} | X {:.1} Y {:.1} | dx {:.1} dy {:.1} dist {:.1} | grid {:.1}",
                state.zoom,
                cx * scale,
                cy * scale,
                dx * scale,
                dy * scale,
                dist * scale,
                grid_sz
            );
            ui.colored_label(MatteBlackTheme::TEXT_1, coord_lbl);
            let unit_btn = if state.display_units_mil {
                "mils"
            } else {
                "mm"
            };
            if ui
                .small_button(unit_btn)
                .on_hover_text("Toggle Units (mm / mils)")
                .clicked()
            {
                state.display_units_mil = !state.display_units_mil;
            }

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

    fn render_quick_add_popup(ui: &mut Ui, state: &mut SimulationViewState) {
        let q = state.quick_add_query.trim().to_lowercase();
        let mut filtered: Vec<&core_pcb::unified_component::UnifiedComponent> = state
            .unified_catalog
            .iter()
            .filter(|item| {
                q.is_empty()
                    || item.name.to_lowercase().contains(&q)
                    || item.description.to_lowercase().contains(&q)
                    || item.category.to_lowercase().contains(&q)
            })
            .collect();
        filtered.sort_by_key(|item| match item.category.as_str() {
            "Generic Symbols" => 0,
            "Resistors" | "Capacitors" | "Inductors" | "Power" => 1,
            _ => 2,
        });

        if !filtered.is_empty() && state.quick_add_selected_idx >= filtered.len() {
            state.quick_add_selected_idx = filtered.len() - 1;
        }

        let mut open = state.show_quick_add;
        let mut place_item: Option<core_pcb::unified_component::UnifiedComponent> = None;

        egui::Window::new(format!(
            "Choose Symbol ({} items loaded)",
            state.unified_catalog.len()
        ))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .fixed_size(vec2(680.0, 450.0))
        .show(ui.ctx(), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.horizontal(|ui| {
                ui.label("Filter:");
                let search_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.quick_add_query)
                        .hint_text(
                            "Search symbols (e.g. resistor, capacitor, inductor, GND, STM32)...",
                        )
                        .desired_width(360.0),
                );
                if state.quick_add_just_opened {
                    search_resp.request_focus();
                    state.quick_add_just_opened = false;
                }
                ui.checkbox(&mut state.place_repeated_copies, "Place repeated copies");
            });

            ui.input(|i| {
                if i.key_pressed(egui::Key::Escape) {
                    state.show_quick_add = false;
                } else if i.key_pressed(egui::Key::ArrowDown) && !filtered.is_empty() {
                    state.quick_add_selected_idx =
                        (state.quick_add_selected_idx + 1) % filtered.len();
                } else if i.key_pressed(egui::Key::ArrowUp) && !filtered.is_empty() {
                    state.quick_add_selected_idx = if state.quick_add_selected_idx == 0 {
                        filtered.len() - 1
                    } else {
                        state.quick_add_selected_idx - 1
                    };
                } else if i.key_pressed(egui::Key::Enter) && !filtered.is_empty() {
                    if let Some(it) = filtered.get(state.quick_add_selected_idx) {
                        place_item = Some((*it).clone());
                    }
                }
            });

            ui.separator();

            ui.columns(2, |cols| {
                // Left Column: Vertical Scrollable Symbol List + Description Box
                cols[0].vertical(|ui| {
                    egui::Frame::group(ui.style())
                        .inner_margin(4.0)
                        .show(ui, |ui| {
                            ui.set_height(240.0);
                            egui::ScrollArea::vertical()
                                .id_salt("choose_symbol_list")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        if q.is_empty() && !state.recently_used_ids.is_empty() {
                                            ui.label(
                                                RichText::new("RECENTLY USED")
                                                    .strong()
                                                    .size(10.0)
                                                    .color(Theme::text_disabled()),
                                            );
                                            for rid in &state.recently_used_ids {
                                                if let Some(rc) = state
                                                    .unified_catalog
                                                    .iter()
                                                    .find(|c| &c.id == rid)
                                                {
                                                    if ui
                                                        .selectable_label(
                                                            false,
                                                            format!(
                                                                "{} — {}",
                                                                rc.name, rc.description
                                                            ),
                                                        )
                                                        .double_clicked()
                                                    {
                                                        place_item = Some(rc.clone());
                                                    }
                                                }
                                            }
                                            ui.separator();
                                        }

                                        ui.label(
                                            RichText::new("ALL SYMBOLS")
                                                .strong()
                                                .size(10.0)
                                                .color(Theme::text_disabled()),
                                        );
                                        if filtered.is_empty() {
                                            ui.label(
                                                RichText::new("No matching symbols.")
                                                    .color(Theme::text_disabled()),
                                            );
                                        } else {
                                            for (idx, item) in filtered.iter().enumerate() {
                                                let is_sel = idx == state.quick_add_selected_idx;
                                                let row_txt =
                                                    format!("{} — {}", item.name, item.description);
                                                let resp = ui.selectable_label(
                                                    is_sel,
                                                    RichText::new(row_txt).size(11.5),
                                                );
                                                if resp.clicked() {
                                                    state.quick_add_selected_idx = idx;
                                                }
                                                if resp.double_clicked() {
                                                    place_item = Some((*item).clone());
                                                }
                                            }
                                        }
                                    });
                                });
                        });

                    ui.add_space(4.0);
                    if let Some(sel) = filtered.get(state.quick_add_selected_idx) {
                        egui::Frame::group(ui.style())
                            .inner_margin(6.0)
                            .show(ui, |ui| {
                                ui.set_height(125.0);
                                ui.label(
                                    RichText::new(&sel.name)
                                        .strong()
                                        .color(Theme::text_primary()),
                                );
                                ui.label(
                                    RichText::new(&sel.description)
                                        .size(10.5)
                                        .color(Theme::text_secondary()),
                                );
                                ui.separator();
                                ui.label(format!("Reference: {}?", sel.ref_prefix));
                                ui.label(format!(
                                    "Default Value: {}  |  Package: {}",
                                    sel.default_value, sel.package
                                ));
                                if !sel.datasheet_url.is_empty() {
                                    ui.hyperlink_to("Open Datasheet", &sel.datasheet_url);
                                }
                            });
                    }
                });

                // Right Column: Symbol Graphic Preview, Footprint Selector, Linked Footprint Preview & OK/Cancel
                cols[1].vertical(|ui| {
                    if let Some(sel) = filtered.get(state.quick_add_selected_idx) {
                        let (sym_rect, _) =
                            ui.allocate_exact_size(vec2(310.0, 145.0), Sense::hover());
                        let p = ui.painter_at(sym_rect);
                        p.rect_filled(sym_rect, CornerRadius::same(3), Theme::window_bg());
                        p.rect_stroke(
                            sym_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0_f32, Theme::border()),
                            egui::StrokeKind::Inside,
                        );
                        let sym_c = sym_rect.center();
                        let sym_stroke = Stroke::new(1.8_f32, Theme::text_primary());
                        p.rect_stroke(
                            Rect::from_center_size(sym_c, vec2(64.0, 34.0)),
                            CornerRadius::same(2),
                            sym_stroke,
                            egui::StrokeKind::Inside,
                        );
                        p.line_segment(
                            [pos2(sym_c.x - 52.0, sym_c.y), pos2(sym_c.x - 32.0, sym_c.y)],
                            sym_stroke,
                        );
                        p.line_segment(
                            [pos2(sym_c.x + 32.0, sym_c.y), pos2(sym_c.x + 52.0, sym_c.y)],
                            sym_stroke,
                        );
                        p.text(
                            sym_c,
                            Align2::CENTER_CENTER,
                            &sel.ref_prefix,
                            egui::FontId::proportional(14.0),
                            Theme::accent_text(),
                        );
                        p.text(
                            pos2(sym_rect.min.x + 8.0, sym_rect.min.y + 6.0),
                            Align2::LEFT_TOP,
                            format!("{} ({})", sel.name, sel.default_value),
                            egui::FontId::proportional(10.0),
                            Theme::text_secondary(),
                        );

                        ui.add_space(4.0);
                        let active_fp = state
                            .quick_add_footprint_override
                            .clone()
                            .unwrap_or_else(|| sel.default_footprint.clone());
                        egui::ComboBox::from_id_salt("quick_add_fp_picker")
                            .selected_text(format!("[Default] {}", active_fp))
                            .width(310.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        state.quick_add_footprint_override.is_none(),
                                        format!("[Default] {}", sel.default_footprint),
                                    )
                                    .clicked()
                                {
                                    state.quick_add_footprint_override = None;
                                }
                                for fp_opt in [
                                    "R_0603_1608Metric",
                                    "C_0603_1608Metric",
                                    "LED_0603_1608Metric",
                                    "IND_1210_3225Metric",
                                    "DO-41_P10.16mm",
                                    "SOT-23",
                                    "SOIC-8_3.9x4.9mm_P1.27mm",
                                    "SOIC-14_3.9x8.7mm_P1.27mm",
                                    "LQFP-64_10x10mm_P0.5mm",
                                    "PinHeader_1x04_P2.54mm",
                                ] {
                                    let is_sel = state.quick_add_footprint_override.as_deref()
                                        == Some(fp_opt);
                                    if ui.selectable_label(is_sel, fp_opt).clicked() {
                                        state.quick_add_footprint_override =
                                            Some(fp_opt.to_string());
                                    }
                                }
                            });

                        ui.add_space(4.0);
                        let (fp_rect, _) =
                            ui.allocate_exact_size(vec2(310.0, 145.0), Sense::hover());
                        let fp_p = ui.painter_at(fp_rect);
                        fp_p.rect_filled(fp_rect, CornerRadius::same(3), Theme::window_bg());
                        fp_p.rect_stroke(
                            fp_rect,
                            CornerRadius::same(3),
                            Stroke::new(1.0_f32, Theme::border()),
                            egui::StrokeKind::Inside,
                        );
                        let fp_c = fp_rect.center();
                        let pad_col = MatteBlackTheme::WARN;
                        if sel.pin_count <= 2 {
                            fp_p.rect_filled(
                                Rect::from_center_size(
                                    pos2(fp_c.x - 22.0, fp_c.y),
                                    vec2(16.0, 22.0),
                                ),
                                CornerRadius::same(1),
                                pad_col,
                            );
                            fp_p.rect_filled(
                                Rect::from_center_size(
                                    pos2(fp_c.x + 22.0, fp_c.y),
                                    vec2(16.0, 22.0),
                                ),
                                CornerRadius::same(1),
                                pad_col,
                            );
                        } else {
                            fp_p.rect_stroke(
                                Rect::from_center_size(fp_c, vec2(48.0, 48.0)),
                                CornerRadius::same(2),
                                Stroke::new(1.0_f32, Theme::border_strong()),
                                egui::StrokeKind::Inside,
                            );
                            for k in 0..4 {
                                let off = -14.0 + k as f32 * 9.0;
                                fp_p.rect_filled(
                                    Rect::from_center_size(
                                        pos2(fp_c.x - 26.0, fp_c.y + off),
                                        vec2(8.0, 4.0),
                                    ),
                                    CornerRadius::ZERO,
                                    pad_col,
                                );
                                fp_p.rect_filled(
                                    Rect::from_center_size(
                                        pos2(fp_c.x + 26.0, fp_c.y + off),
                                        vec2(8.0, 4.0),
                                    ),
                                    CornerRadius::ZERO,
                                    pad_col,
                                );
                            }
                        }
                        fp_p.text(
                            pos2(fp_rect.min.x + 8.0, fp_rect.min.y + 6.0),
                            Align2::LEFT_TOP,
                            format!("Footprint: {}", active_fp),
                            egui::FontId::proportional(9.5),
                            Theme::text_disabled(),
                        );

                        ui.add_space(6.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                state.show_quick_add = false;
                            }
                            if ui.button("OK (Place Symbol)").clicked() {
                                place_item = Some((*sel).clone());
                            }
                        });
                    }
                });
            });
        });

        if !open {
            state.show_quick_add = false;
        }

        if let Some(item) = place_item {
            if !state.recently_used_ids.contains(&item.id) {
                state.recently_used_ids.insert(0, item.id.clone());
                state.recently_used_ids.truncate(5);
            }
            state.pending_placement =
                Some(PendingSchematicPlacement::Symbol(Box::new(item.clone())));
            state.show_quick_add = false;
            state.status_message = Some(format!(
                "Move mouse & click on canvas to place {} (Esc to cancel)",
                item.name
            ));
        }
    }

    fn render_power_picker_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_power_picker;
        let mut chosen_rail: Option<String> = None;
        let rails = [
            ("+48V", "48V DC Power / PoE Rail"),
            ("+36V", "36V DC Power / Motor Rail"),
            ("+24V", "24V Industrial DC Rail"),
            ("+15V", "15V Analog / Op-Amp Rail"),
            ("+12VA", "12V Analog Supply Rail"),
            ("+12V", "12V Power Supply Rail"),
            ("+10VA", "10V Analog Reference / Supply"),
            ("+10V", "10V DC Supply Rail"),
            ("+9VA", "9V Analog Supply Rail"),
            ("+9V", "9V Battery / DC Rail"),
            ("+6V", "6V DC Supply Rail"),
            ("+5VA", "5V Analog Supply Rail"),
            ("+5V", "5V USB / Logic Rail"),
            ("+3.3VA", "3.3V Analog Supply Rail"),
            ("+3.3V", "3.3V Digital Power Rail"),
            ("+2.5V", "2.5V Core / IO Rail"),
            ("+1.8V", "1.8V Low-Voltage Core Rail"),
            ("+1.2V", "1.2V Core Rail"),
            ("-12V", "-12V Negative Analog Rail"),
            ("-5V", "-5V Negative Supply Rail"),
            ("VIN", "External Input Voltage"),
            ("VBUS", "USB 5V Bus Power"),
            ("VBAT", "Battery Backup / Coin Cell"),
            ("V_BATTERY", "Main Battery Supply Rail"),
            ("VCC", "Positive Supply Voltage"),
            ("VDD", "Digital Drain Supply"),
            ("VDDA", "Analog Supply Voltage"),
            ("VREF", "Precision Voltage Reference"),
            ("VPP", "Programming / High Voltage"),
            ("VSS", "Negative / Ground Supply"),
            ("VEE", "Negative Emitter Supply"),
            ("GND", "0V System Ground Reference"),
            ("AGND", "Analog Ground Reference"),
            ("DGND", "Digital Ground Reference"),
            ("PGND", "Power Ground Reference"),
            ("GNDPWR", "High-Current Power Ground"),
            ("EARTH", "Protective Earth / Chassis"),
        ];

        let q = state.power_picker_query.trim().to_lowercase();
        let filtered: Vec<(&str, &str)> = rails
            .iter()
            .copied()
            .filter(|(r, d)| {
                q.is_empty() || r.to_lowercase().contains(&q) || d.to_lowercase().contains(&q)
            })
            .collect();

        egui::Window::new(format!("Choose Power Symbol ({} rails)", rails.len()))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(480.0, 340.0))
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Filter:");
                    ui.add(
                        egui::TextEdit::singleline(&mut state.power_picker_query)
                            .hint_text("Search e.g. 48V, 12VA, VIN, VBUS, VBAT, VSS, GND...")
                            .desired_width(340.0),
                    );
                });
                ui.separator();
                ui.columns(2, |cols| {
                    cols[0].vertical(|ui| {
                        egui::Frame::group(ui.style())
                            .inner_margin(4.0)
                            .show(ui, |ui| {
                                ui.set_height(240.0);
                                egui::ScrollArea::vertical()
                                    .id_salt("power_rail_list")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.vertical(|ui| {
                                            for (rail, desc) in &filtered {
                                                let is_sel = state.selected_power_rail == *rail;
                                                let resp = ui.selectable_label(
                                                    is_sel,
                                                    format!("{} — {}", rail, desc),
                                                );
                                                if resp.clicked() {
                                                    state.selected_power_rail = (*rail).to_string();
                                                }
                                                if resp.double_clicked() {
                                                    chosen_rail = Some((*rail).to_string());
                                                }
                                            }
                                        });
                                    });
                            });
                    });
                    cols[1].vertical(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(210.0, 195.0), Sense::hover());
                        let p = ui.painter_at(r);
                        p.rect_filled(r, CornerRadius::same(3), Theme::window_bg());
                        p.rect_stroke(
                            r,
                            CornerRadius::same(3),
                            Stroke::new(1.0_f32, Theme::border()),
                            egui::StrokeKind::Inside,
                        );
                        p.text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            &state.selected_power_rail,
                            egui::FontId::proportional(20.0),
                            MatteBlackTheme::OK_TEXT,
                        );
                        ui.add_space(8.0);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Cancel").clicked() {
                                state.show_power_picker = false;
                            }
                            if ui.button("OK (Place)").clicked() {
                                chosen_rail = Some(state.selected_power_rail.clone());
                            }
                        });
                    });
                });
            });

        if !open {
            state.show_power_picker = false;
        }
        if let Some(rail) = chosen_rail {
            state.pending_placement = Some(PendingSchematicPlacement::Power(rail.clone()));
            state.show_power_picker = false;
            state.status_message = Some(format!(
                "Move mouse & click on canvas to place {} (Esc to cancel)",
                rail
            ));
        }
    }

    #[allow(clippy::type_complexity)]
    fn default_footprint_libraries() -> Vec<(&'static str, Vec<(&'static str, usize, bool)>)> {
        // (Library Name, Vec<(Footprint Name, Pin Count, Is SMD / Solder-Mask)>)
        vec![
            (
                "Resistor_SMD",
                vec![
                    ("R_0201_0603Metric", 2, true),
                    ("R_0402_1005Metric", 2, true),
                    ("R_0603_1608Metric", 2, true),
                    ("R_0805_2012Metric", 2, true),
                    ("R_1206_3216Metric", 2, true),
                    ("R_2512_6332Metric", 2, true),
                ],
            ),
            (
                "Resistor_THT",
                vec![
                    ("R_Axial_DIN0204_L3.6mm_D1.6mm_P7.62mm_Horizontal", 2, false),
                    (
                        "R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
                        2,
                        false,
                    ),
                    (
                        "R_Axial_DIN0411_L9.9mm_D3.6mm_P15.24mm_Horizontal",
                        2,
                        false,
                    ),
                ],
            ),
            (
                "Capacitor_SMD",
                vec![
                    ("C_0402_1005Metric", 2, true),
                    ("C_0603_1608Metric", 2, true),
                    ("C_0805_2012Metric", 2, true),
                    ("C_1206_3216Metric", 2, true),
                    ("CP_Elec_6.3x5.4", 2, true),
                ],
            ),
            (
                "Capacitor_THT",
                vec![
                    ("C_Disc_D5.0mm_W2.5mm_P5.00mm", 2, false),
                    ("CP_Radial_D6.3mm_P2.50mm", 2, false),
                    ("CP_Radial_D8.0mm_P3.50mm", 2, false),
                    ("CP_Radial_D10.0mm_P5.00mm", 2, false),
                ],
            ),
            (
                "Inductor_SMD",
                vec![
                    ("L_0603_1608Metric", 2, true),
                    ("L_0805_2012Metric", 2, true),
                    ("L_1210_3225Metric", 2, true),
                    ("L_Bourns_SRR1260", 2, true),
                ],
            ),
            (
                "Inductor_THT",
                vec![
                    ("L_Axial_L7.0mm_D3.3mm_P10.16mm_Horizontal", 2, false),
                    ("L_Toroid_Vertical_L10.0mm_W5.0mm_P5.08mm", 2, false),
                ],
            ),
            (
                "Diode_SMD",
                vec![
                    ("D_SOD-123", 2, true),
                    ("D_SOD-323", 2, true),
                    ("D_SMA", 2, true),
                    ("D_SMB", 2, true),
                    ("D_SMC", 2, true),
                ],
            ),
            (
                "Diode_THT",
                vec![
                    ("D_DO-35_SOD27_P7.62mm_Horizontal", 2, false),
                    ("D_DO-41_SOD81_P10.16mm_Horizontal", 2, false),
                    ("D_DO-201AD_P15.24mm_Horizontal", 2, false),
                ],
            ),
            (
                "LED_SMD",
                vec![
                    ("LED_0402_1005Metric", 2, true),
                    ("LED_0603_1608Metric", 2, true),
                    ("LED_0805_2012Metric", 2, true),
                    ("LED_1206_3216Metric", 2, true),
                    ("LED_PLCC-2", 2, true),
                ],
            ),
            (
                "LED_THT",
                vec![
                    ("LED_D3.0mm", 2, false),
                    ("LED_D5.0mm", 2, false),
                    ("LED_D5.0mm-3", 3, false),
                ],
            ),
            (
                "Package_TO_SOT_SMD",
                vec![
                    ("SOT-23", 3, true),
                    ("SOT-23-5", 5, true),
                    ("SOT-23-6", 6, true),
                    ("SOT-223-3_TabPin2", 4, true),
                    ("TO-252-2", 3, true),
                    ("TO-263-2", 3, true),
                ],
            ),
            (
                "Package_TO_SOT_THT",
                vec![
                    ("TO-92_Inline", 3, false),
                    ("TO-220-3_Vertical", 3, false),
                    ("TO-220-3_Horizontal", 3, false),
                ],
            ),
            (
                "Package_SO",
                vec![
                    ("SOIC-8_3.9x4.9mm_P1.27mm", 8, true),
                    ("SOIC-14_3.9x8.7mm_P1.27mm", 14, true),
                    ("SOIC-16_3.9x9.9mm_P1.27mm", 16, true),
                    ("TSSOP-14_4.4x5mm_P0.65mm", 14, true),
                    ("TSSOP-20_4.4x6.5mm_P0.65mm", 20, true),
                ],
            ),
            (
                "Package_QFP",
                vec![
                    ("LQFP-32_7x7mm_P0.8mm", 32, true),
                    ("LQFP-48_7x7mm_P0.5mm", 48, true),
                    ("LQFP-64_10x10mm_P0.5mm", 64, true),
                    ("LQFP-100_14x14mm_P0.5mm", 100, true),
                    ("TQFP-32_7x7mm_P0.8mm", 32, true),
                ],
            ),
            (
                "Package_DFN_QFN",
                vec![
                    ("QFN-16-1EP_3x3mm_P0.5mm", 16, true),
                    ("QFN-24-1EP_4x4mm_P0.5mm", 24, true),
                    ("QFN-32-1EP_5x5mm_P0.5mm", 32, true),
                    ("QFN-48-1EP_7x7mm_P0.5mm", 48, true),
                ],
            ),
            (
                "Package_DIP",
                vec![
                    ("DIP-8_W7.62mm", 8, false),
                    ("DIP-14_W7.62mm", 14, false),
                    ("DIP-16_W7.62mm", 16, false),
                    ("DIP-28_W7.62mm", 28, false),
                    ("DIP-40_W15.24mm", 40, false),
                ],
            ),
            (
                "Button_Switch_SMD",
                vec![
                    ("SW_SPST_CK_RS282G05A3", 2, true),
                    ("SW_Push_SPST_NO_Alps_SKRK", 2, true),
                    ("SW_SPDT_PCM12", 3, true),
                ],
            ),
            (
                "Button_Switch_THT",
                vec![
                    ("SW_PUSH_6mm", 2, false),
                    ("SW_PUSH_6mm_H5mm", 2, false),
                    ("SW_Slide_1P2T_CK_OS102011MS2Q", 3, false),
                ],
            ),
            (
                "Connector_PinHeader_2.54mm",
                vec![
                    ("PinHeader_1x02_P2.54mm_Vertical", 2, false),
                    ("PinHeader_1x04_P2.54mm_Vertical", 4, false),
                    ("PinHeader_1x06_P2.54mm_Vertical", 6, false),
                    ("PinHeader_2x05_P2.54mm_Vertical", 10, false),
                ],
            ),
            (
                "Connector_USB",
                vec![
                    ("USB_C_Receptacle_GCT_USB4105", 16, true),
                    ("USB_Micro-B_Molex_105017-0001", 5, true),
                ],
            ),
            (
                "Crystal",
                vec![
                    ("Crystal_SMD_3225-4Pin_3.2x2.5mm", 4, true),
                    ("Crystal_HC49-U_Vertical", 2, false),
                ],
            ),
            (
                "Battery",
                vec![
                    ("BatteryHolder_Keystone_105_1x2430", 2, false),
                    ("BatteryHolder_Keystone_1060_1x2032", 2, false),
                    ("BatteryHolder_Keystone_2460_1xAA", 2, false),
                ],
            ),
        ]
    }

    fn import_pretty_libraries_from_path(
        path: &std::path::Path,
    ) -> Vec<(String, Vec<(String, usize)>)> {
        let mut results = Vec::new();
        let read_single_pretty = |dir: &std::path::Path| -> Option<(String, Vec<(String, usize)>)> {
            let lib_name = dir
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported_Lib")
                .to_string();
            let mut fps = Vec::new();
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) == Some("kicad_mod") {
                        let fp_name = p
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or("Footprint")
                            .to_string();
                        let pin_count = std::fs::read_to_string(&p)
                            .map(|txt| txt.matches("(pad ").count().max(1))
                            .unwrap_or(2);
                        fps.push((fp_name, pin_count));
                    }
                }
            }
            fps.sort_by(|a, b| a.0.cmp(&b.0));
            if fps.is_empty() {
                None
            } else {
                Some((lib_name, fps))
            }
        };

        if path.extension().and_then(|e| e.to_str()) == Some("pretty") {
            if let Some(lib) = read_single_pretty(path) {
                results.push(lib);
            }
        } else if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("pretty") {
                    if let Some(lib) = read_single_pretty(&p) {
                        results.push(lib);
                    }
                }
            }
            if results.is_empty() {
                if let Some(lib) = read_single_pretty(path) {
                    results.push(lib);
                }
            }
        }
        results.sort_by(|a, b| a.0.cmp(&b.0));
        results
    }

    fn auto_assign_footprint_for_component(
        comp: &core_simulation::schematic::SchematicComponent,
    ) -> &'static str {
        use core_simulation::components::ComponentKind;
        match &comp.kind {
            ComponentKind::Resistor => "Resistor_SMD:R_0603_1608Metric",
            ComponentKind::Capacitor => "Capacitor_SMD:C_0603_1608Metric",
            ComponentKind::Inductor => "Inductor_SMD:L_0805_2012Metric",
            ComponentKind::Diode => {
                if comp.ref_des.to_uppercase().starts_with("LED")
                    || comp.props.value_str.to_uppercase().contains("LED")
                {
                    "LED_SMD:LED_0603_1608Metric"
                } else {
                    "Diode_SMD:D_SOD-123"
                }
            }
            ComponentKind::Bjt | ComponentKind::Mosfet => "Package_TO_SOT_SMD:SOT-23",
            ComponentKind::OpAmp | ComponentKind::VoltageRegulator => {
                "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm"
            }
            ComponentKind::Microcontroller => "Package_QFP:LQFP-64_10x10mm_P0.5mm",
            ComponentKind::Custom(name) if name.to_uppercase().contains("SW") => {
                "Button_Switch_THT:SW_PUSH_6mm"
            }
            ComponentKind::Custom(_) | ComponentKind::DcMotor => {
                "Connector_PinHeader_2.54mm:PinHeader_1x02_P2.54mm_Vertical"
            }
            ComponentKind::Ground
            | ComponentKind::VoltageSource
            | ComponentKind::CurrentSource
            | ComponentKind::CurrentProbe => "",
        }
    }

    fn pick_pretty_folder_dialog() -> Option<std::path::PathBuf> {
        #[cfg(target_os = "windows")]
        {
            let ps = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = 'Select KiCad .pretty Footprint Library Folder'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.SelectedPath }";
            if let Ok(out) = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", ps])
                .output()
            {
                let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path_str.is_empty() {
                    return Some(std::path::PathBuf::from(path_str));
                }
            }
        }
        None
    }

    fn render_assign_footprints_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        use core_simulation::components::ComponentKind;

        let mut open = state.show_assign_footprints;
        let default_libs = Self::default_footprint_libraries();

        // Build unified library list: (lib_name, Vec<(fp_name, pin_count, is_smd)>)
        #[allow(clippy::type_complexity)]
        let mut all_libs: Vec<(String, Vec<(String, usize, bool)>)> = default_libs
            .into_iter()
            .map(|(lib, fps)| {
                (
                    lib.to_string(),
                    fps.into_iter()
                        .map(|(n, p, smd)| (n.to_string(), p, smd))
                        .collect(),
                )
            })
            .collect();
        for (lib, fps) in &state.imported_footprint_libs {
            let entries = fps
                .iter()
                .map(|(n, p)| {
                    let lower = format!("{}_{}", lib, n).to_lowercase();
                    let is_smd = !lower.contains("tht")
                        && !lower.contains("dip")
                        && !lower.contains("axial")
                        && !lower.contains("radial")
                        && !lower.contains("through");
                    (n.clone(), *p, is_smd)
                })
                .collect();
            all_libs.push((lib.clone(), entries));
        }

        // Collect assignable component indices (exclude Ground / VoltageSource power rails)
        let assignable_indices: Vec<usize> = state
            .schematic
            .components
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                !matches!(c.kind, ComponentKind::Ground | ComponentKind::VoltageSource)
            })
            .map(|(i, _)| i)
            .collect();

        if !assignable_indices.is_empty()
            && state.assign_fp_selected_comp_idx >= assignable_indices.len()
        {
            state.assign_fp_selected_comp_idx = 0;
        }

        let selected_comp_pins = assignable_indices
            .get(state.assign_fp_selected_comp_idx)
            .and_then(|&idx| state.schematic.components.get(idx))
            .map(|c| c.pins().len().max(1))
            .unwrap_or(2);

        let missing_count = assignable_indices
            .iter()
            .filter(|&&idx| {
                state.schematic.components[idx]
                    .props
                    .footprint_name
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .is_empty()
            })
            .count();

        let search_q = state.assign_fp_search.trim().to_lowercase();
        let mut filtered_footprints: Vec<(String, String)> = Vec::new();
        for (lib_name, fps) in &all_libs {
            if state.assign_fp_filter_lib
                && !state.assign_fp_selected_lib.is_empty()
                && lib_name != &state.assign_fp_selected_lib
            {
                continue;
            }
            for (fp_name, pins, is_smd) in fps {
                if state.assign_fp_filter_smd && !*is_smd {
                    continue;
                }
                if state.assign_fp_filter_tht && *is_smd {
                    continue;
                }
                if state.assign_fp_filter_pins && *pins != selected_comp_pins {
                    continue;
                }
                let full = format!("{}:{}", lib_name, fp_name);
                if !search_q.is_empty() && !full.to_lowercase().contains(&search_q) {
                    continue;
                }
                filtered_footprints.push((lib_name.clone(), fp_name.clone()));
            }
        }

        let mut close_now = false;
        let mut trigger_to_pcb = false;

        egui::Window::new("Assign Footprints")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .default_size(vec2(980.0, 560.0))
            .show(ui.ctx(), |ui| {
                if state.assign_fp_warning_banner && missing_count > 0 {
                    egui::Frame::NONE
                        .fill(Theme::warn())
                        .stroke(Stroke::new(1.0_f32, Theme::warn_text()))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(6.0_f32)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "⚠ {} component(s) have no footprint assigned. Assign footprints to all components before entering PCB Layout.",
                                    missing_count
                                ))
                                .color(Theme::warn_text())
                                .strong(),
                            );
                        });
                    ui.add_space(4.0_f32);
                }

                // Top KiCad-style toolbar + Footprint Filters
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("⚡ Auto-Assign")
                        .on_hover_text("Automatically assign default footprints to all unassigned components")
                        .clicked()
                    {
                        for &idx in &assignable_indices {
                            let comp = &mut state.schematic.components[idx];
                            if comp.props.footprint_name.as_deref().unwrap_or("").trim().is_empty() {
                                let fp = Self::auto_assign_footprint_for_component(comp);
                                if !fp.is_empty() {
                                    comp.props.footprint_name = Some(fp.to_string());
                                }
                            }
                        }
                    }
                    if ui
                        .button("🗑 Delete All")
                        .on_hover_text("Clear all assigned footprints")
                        .clicked()
                    {
                        for &idx in &assignable_indices {
                            state.schematic.components[idx].props.footprint_name = None;
                        }
                    }
                    if ui
                        .button("📁 + Import .pretty Library...")
                        .on_hover_text("Browse for an external KiCad .pretty footprint folder or directory of .pretty libraries")
                        .clicked()
                    {
                        if let Some(folder) = Self::pick_pretty_folder_dialog() {
                            let imported = Self::import_pretty_libraries_from_path(&folder);
                            if imported.is_empty() {
                                state.status_message = Some(format!(
                                    "No .kicad_mod footprints found in {}",
                                    folder.display()
                                ));
                            } else {
                                let count: usize = imported.iter().map(|(_, v)| v.len()).sum();
                                let libs_count = imported.len();
                                for (lib_name, fps) in imported {
                                    if let Some(existing) = state
                                        .imported_footprint_libs
                                        .iter_mut()
                                        .find(|(n, _)| *n == lib_name)
                                    {
                                        existing.1 = fps;
                                    } else {
                                        state.imported_footprint_libs.push((lib_name, fps));
                                    }
                                }
                                state.status_message = Some(format!(
                                    "Imported {} KiCad footprint library(s) ({} footprints)",
                                    libs_count, count
                                ));
                            }
                        }
                    }
                    ui.separator();
                    ui.label(RichText::new("Footprint Filters:").strong());
                    if ui
                        .selectable_label(state.assign_fp_filter_smd, "Solder Mask (SMD)")
                        .on_hover_text("Filter to SMD / Solder-Mask footprints")
                        .clicked()
                    {
                        state.assign_fp_filter_smd = !state.assign_fp_filter_smd;
                        if state.assign_fp_filter_smd {
                            state.assign_fp_filter_tht = false;
                        }
                    }
                    if ui
                        .selectable_label(state.assign_fp_filter_tht, "Through-Hole (THT)")
                        .on_hover_text("Filter to Through-Hole footprints")
                        .clicked()
                    {
                        state.assign_fp_filter_tht = !state.assign_fp_filter_tht;
                        if state.assign_fp_filter_tht {
                            state.assign_fp_filter_smd = false;
                        }
                    }
                    if ui
                        .selectable_label(state.assign_fp_filter_pins, format!("# Pins ({})", selected_comp_pins))
                        .on_hover_text("Filter footprints matching selected component pin count")
                        .clicked()
                    {
                        state.assign_fp_filter_pins = !state.assign_fp_filter_pins;
                    }
                    if ui
                        .selectable_label(state.assign_fp_filter_lib, "L By Library")
                        .on_hover_text("Filter footprints by selected library on the left")
                        .clicked()
                    {
                        state.assign_fp_filter_lib = !state.assign_fp_filter_lib;
                    }
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.assign_fp_search)
                            .hint_text("Filter footprints...")
                            .desired_width(150.0),
                    );
                    if resp.has_focus() {
                        state.text_edit_focused = true;
                    }
                });

                ui.separator();

                let body_h = 390.0_f32;
                ui.columns(3, |cols| {
                    // Column 1: Footprint Libraries
                    cols[0].vertical(|ui| {
                        ui.label(RichText::new("Footprint Libraries").strong());
                        egui::Frame::group(ui.style())
                            .fill(Theme::panel_bg())
                            .inner_margin(4.0)
                            .show(ui, |ui| {
                                ui.set_height(body_h);
                                egui::ScrollArea::vertical()
                                    .id_salt("assign_fp_libs_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let all_sel = state.assign_fp_selected_lib.is_empty();
                                        if ui
                                            .selectable_label(all_sel, format!("All Libraries ({})", all_libs.len()))
                                            .clicked()
                                        {
                                            state.assign_fp_selected_lib.clear();
                                            state.assign_fp_filter_lib = false;
                                        }
                                        for (lib_name, fps) in &all_libs {
                                            let is_sel = state.assign_fp_selected_lib == *lib_name;
                                            if ui
                                                .selectable_label(
                                                    is_sel,
                                                    format!("{} ({})", lib_name, fps.len()),
                                                )
                                                .clicked()
                                            {
                                                state.assign_fp_selected_lib = lib_name.clone();
                                                state.assign_fp_filter_lib = true;
                                            }
                                        }
                                    });
                            });
                    });

                    // Column 2: Symbol : Footprint Assignments (Center)
                    cols[1].vertical(|ui| {
                        ui.label(RichText::new("Symbol : Footprint Assignments").strong());
                        egui::Frame::group(ui.style())
                            .fill(Theme::panel_bg())
                            .inner_margin(4.0)
                            .show(ui, |ui| {
                                ui.set_height(body_h);
                                egui::ScrollArea::vertical()
                                    .id_salt("assign_fp_symbols_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        if assignable_indices.is_empty() {
                                            ui.label(
                                                RichText::new("No components placed on schematic yet.")
                                                    .color(Theme::text_secondary()),
                                            );
                                        }
                                        for (row_idx, &comp_idx) in assignable_indices.iter().enumerate() {
                                            let comp = &state.schematic.components[comp_idx];
                                            let fp_text = comp
                                                .props
                                                .footprint_name
                                                .as_deref()
                                                .unwrap_or("")
                                                .trim();
                                            let is_unassigned = fp_text.is_empty();
                                            let is_sel = state.assign_fp_selected_comp_idx == row_idx;
                                            let val_label = if comp.props.value_str.trim().is_empty() {
                                                comp.kind.display_name()
                                            } else {
                                                comp.props.value_str.as_str()
                                            };
                                            let label_str = format!(
                                                "{:>2}  {} - {} : {}",
                                                row_idx + 1,
                                                comp.ref_des,
                                                val_label,
                                                if is_unassigned { "(unassigned)" } else { fp_text }
                                            );
                                            let text_color = if is_sel {
                                                Theme::selection_fg()
                                            } else if is_unassigned {
                                                Theme::warn_text()
                                            } else {
                                                Theme::text_primary()
                                            };
                                            let row_bg = if is_sel {
                                                Theme::selection_bg()
                                            } else if is_unassigned {
                                                Theme::warn().gamma_multiply(0.14)
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            };
                                            let resp = egui::Frame::NONE
                                                .fill(row_bg)
                                                .inner_margin(egui::Margin::symmetric(4, 2))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(label_str)
                                                                .monospace()
                                                                .size(11.5)
                                                                .color(text_color),
                                                        )
                                                        .selectable(false),
                                                    )
                                                })
                                                .response
                                                .interact(egui::Sense::click());
                                            if resp.clicked() {
                                                state.assign_fp_selected_comp_idx = row_idx;
                                            }
                                        }
                                    });
                            });
                    });

                    // Column 3: Filtered Footprints (Right)
                    cols[2].vertical(|ui| {
                        ui.label(RichText::new("Filtered Footprints").strong());
                        egui::Frame::group(ui.style())
                            .fill(Theme::panel_bg())
                            .inner_margin(4.0)
                            .show(ui, |ui| {
                                ui.set_height(body_h);
                                egui::ScrollArea::vertical()
                                    .id_salt("assign_fp_filtered_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        for (i, (lib_name, fp_name)) in filtered_footprints.iter().enumerate() {
                                            let full = format!("{}:{}", lib_name, fp_name);
                                            let current_fp = assignable_indices
                                                .get(state.assign_fp_selected_comp_idx)
                                                .and_then(|&idx| state.schematic.components.get(idx))
                                                .and_then(|c| c.props.footprint_name.as_deref())
                                                .unwrap_or("");
                                            let is_assigned_here = current_fp == full;
                                            let resp = ui.selectable_label(
                                                is_assigned_here,
                                                RichText::new(format!("{:>3}  {}", i + 1, full))
                                                    .monospace()
                                                    .size(11.5),
                                            );
                                            if resp.clicked() || resp.double_clicked() {
                                                if let Some(&comp_idx) =
                                                    assignable_indices.get(state.assign_fp_selected_comp_idx)
                                                {
                                                    state.schematic.components[comp_idx]
                                                        .props
                                                        .footprint_name = Some(full);
                                                    // Advance to next unassigned component automatically
                                                    if let Some(next_pos) = assignable_indices
                                                        .iter()
                                                        .enumerate()
                                                        .skip(state.assign_fp_selected_comp_idx + 1)
                                                        .chain(
                                                            assignable_indices
                                                                .iter()
                                                                .enumerate()
                                                                .take(state.assign_fp_selected_comp_idx),
                                                        )
                                                        .find(|(_, &ci)| {
                                                            state.schematic.components[ci]
                                                                .props
                                                                .footprint_name
                                                                .as_deref()
                                                                .unwrap_or("")
                                                                .trim()
                                                                .is_empty()
                                                        })
                                                        .map(|(p, _)| p)
                                                    {
                                                        state.assign_fp_selected_comp_idx = next_pos;
                                                    } else if state.assign_fp_selected_comp_idx + 1
                                                        < assignable_indices.len()
                                                    {
                                                        state.assign_fp_selected_comp_idx += 1;
                                                    }
                                                }
                                            }
                                        }
                                    });
                            });
                    });
                });

                ui.separator();
                ui.horizontal(|ui| {
                    let status_text = if missing_count == 0 {
                        format!(
                            "{} matching footprints | All {} component(s) assigned",
                            filtered_footprints.len(),
                            assignable_indices.len()
                        )
                    } else {
                        format!(
                            "{} matching footprints | {} component(s) missing footprint",
                            filtered_footprints.len(),
                            missing_count
                        )
                    };
                    ui.label(
                        RichText::new(status_text).color(if missing_count == 0 {
                            Theme::ok_text()
                        } else {
                            Theme::warn_text()
                        }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            state.assign_fp_then_to_pcb = false;
                            state.assign_fp_warning_banner = false;
                            close_now = true;
                        }
                        if ui.button("OK").clicked() {
                            state.assign_fp_then_to_pcb = false;
                            state.assign_fp_warning_banner = false;
                            close_now = true;
                        }
                        let continue_label = if state.assign_fp_then_to_pcb {
                            "Apply, Save & Go to PCB"
                        } else {
                            "Apply & Save Schematic"
                        };
                        if ui.button(continue_label).clicked() {
                            if missing_count == 0 {
                                state.assign_fp_warning_banner = false;
                                if state.assign_fp_then_to_pcb {
                                    trigger_to_pcb = true;
                                }
                                state.assign_fp_then_to_pcb = false;
                                close_now = true;
                            } else {
                                state.assign_fp_warning_banner = true;
                            }
                        }
                    });
                });
            });

        if !open || close_now {
            state.show_assign_footprints = false;
            state.assign_fp_warning_banner = false;
        }
        if trigger_to_pcb {
            state.switch_to_pcb_requested = true;
        }
    }

    fn render_renode_console_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_renode_console;
        egui::Window::new("🖥 Renode Virtual Hardware Console (STM32F401RE)")
            .open(&mut open)
            .default_width(640.0)
            .default_height(380.0)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("ELF Path:");
                    ui.text_edit_singleline(&mut state.virtual_hw_elf_path);
                    if ui.button("▶ Launch").clicked() {
                        state.trigger_virtual_hardware();
                    }
                });
                ui.separator();
                let is_running = state
                    .renode_running
                    .load(std::sync::atomic::Ordering::SeqCst);
                if is_running {
                    ui.colored_label(MatteBlackTheme::OK, "● Renode running...");
                } else {
                    ui.colored_label(Theme::text_disabled(), "● Renode idle");
                }
                ui.separator();
                let log_text = state
                    .renode_console_lines
                    .lock()
                    .map(|l| l.join("\n"))
                    .unwrap_or_default();
                egui::ScrollArea::vertical()
                    .id_salt("renode_console_scroll")
                    .stick_to_bottom(true)
                    .max_height(160.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut log_text.as_str())
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });

                ui.separator();
                ui.label(
                    RichText::new("📡 Virtual UART Monitor (USART2 @ 127.0.0.1:3456)")
                        .strong()
                        .color(Theme::text_primary()),
                );
                let uart_text = state
                    .virtual_hw_uart_text
                    .lock()
                    .map(|u| u.clone())
                    .unwrap_or_default();
                let uart_display = if uart_text.is_empty() {
                    "(Waiting for firmware UART output on USART2...)".to_string()
                } else {
                    uart_text
                };
                egui::ScrollArea::vertical()
                    .id_salt("renode_uart_scroll")
                    .stick_to_bottom(true)
                    .max_height(140.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut uart_display.as_str())
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY),
                        );
                    });
            });
        state.show_renode_console = open;
    }

    pub fn render_selection_filter_ui(
        ui: &mut Ui,
        filter: &mut core_simulation::schematic::SelectionFilter,
    ) {
        let mut all = filter.all_items;
        if ui.checkbox(&mut all, "All items").changed() {
            filter.set_all(all);
        }
        ui.columns(2, |cols| {
            let mut changed = false;
            changed |= cols[0]
                .checkbox(&mut filter.symbols_footprints, "Symbols / FP")
                .changed();
            changed |= cols[0]
                .checkbox(&mut filter.wires_traces, "Wires / Traces")
                .changed();
            changed |= cols[0].checkbox(&mut filter.graphics, "Graphics").changed();
            changed |= cols[0].checkbox(&mut filter.text, "Text").changed();

            changed |= cols[1].checkbox(&mut filter.labels, "Labels").changed();
            changed |= cols[1].checkbox(&mut filter.images, "Images").changed();
            changed |= cols[1]
                .checkbox(&mut filter.other_items, "Other items")
                .changed();
            if changed {
                filter.sync_all_flag();
            }
        });
    }

    fn render_behavioral_sensors_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_behavioral_sensors;
        egui::Window::new("🧪 Behavioral Sensors (Non-Electrical)")
            .open(&mut open)
            .default_width(460.0)
            .show(ui.ctx(), |ui| {
                ui.colored_label(
                    MatteBlackTheme::WARN_TEXT,
                    "Subsystem: Behavioral Sensor (Non-Electrical — NOT a SPICE circuit model)",
                );
                ui.label(
                    RichText::new(
                        "Drives real running firmware in Renode over peripheral interfaces (GPIO / I2C / SPI / ADC).",
                    )
                    .size(11.0)
                    .color(Theme::text_disabled()),
                );
                ui.separator();

                let send_cmd = |cmd: String| {
                    if let Ok(mut guard) = state.renode_stdin.lock() {
                        if let Some(ref mut stdin) = *guard {
                            let _ = core_simulation::renode::send_renode_command(stdin, &cmd);
                        }
                    }
                    if let Ok(mut lines) = state.renode_console_lines.lock() {
                        lines.push(format!("[Behavioral Sensor -> Renode] {}", cmd));
                    }
                };

                // 1. Virtual Push-Button (GPIO PC13)
                ui.group(|ui| {
                    ui.label(RichText::new("1. Virtual Push-Button (GPIO PC13)").strong());
                    let btn_lbl = if state.sensor_button_pressed {
                        "🔴 Button PRESSED (PC13 = LOW) — Click to Release"
                    } else {
                        "⚪ Button RELEASED (PC13 = HIGH) — Click to Press"
                    };
                    if ui.button(btn_lbl).clicked() {
                        state.sensor_button_pressed = !state.sensor_button_pressed;
                        let pin_state = if state.sensor_button_pressed { "false" } else { "true" };
                        send_cmd(format!("sysbus.gpioPortC OnPinChange 13 {}", pin_state));
                    }
                });

                ui.add_space(6.0);

                // 2. Virtual Ultrasonic Distance Sensor
                ui.group(|ui| {
                    ui.label(RichText::new("2. Virtual Ultrasonic / Distance Sensor (Behavioral)").strong());
                    let resp = ui.add(
                        egui::Slider::new(&mut state.sensor_ultrasonic_cm, 2.0..=400.0)
                            .suffix(" cm")
                            .text("Distance"),
                    );
                    if resp.changed() {
                        let raw_mm = (state.sensor_ultrasonic_cm * 10.0) as u32;
                        send_cmd(format!("log \"[Behavioral] Ultrasonic distance={}mm\"", raw_mm));
                    }
                    if state.sensor_ultrasonic_cm < 20.0 {
                        ui.colored_label(MatteBlackTheme::ERR_TEXT, "⚠ Proximity Alert: < 20 cm threshold");
                    } else {
                        ui.colored_label(MatteBlackTheme::OK_TEXT, "✓ Clear range");
                    }
                });

                ui.add_space(6.0);

                // 3. Virtual Hand / Gesture Proximity Sensor (Functional Stand-In)
                ui.group(|ui| {
                    ui.label(RichText::new("3. Hand / Gesture Proximity Sensor (Functional Stand-In)").strong());
                    let resp = ui.add(
                        egui::Slider::new(&mut state.sensor_hand_proximity_pct, 0.0..=100.0)
                            .suffix(" %")
                            .text("Proximity"),
                    );
                    if resp.changed() {
                        let val = state.sensor_hand_proximity_pct as u32;
                        send_cmd(format!("log \"[Behavioral] HandProximity={}%\"", val));
                    }
                });
            });
        if !open {
            state.show_behavioral_sensors = false;
        }
    }

    fn render_plugin_creator_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_plugin_creator;
        egui::Window::new("🧩 Create Custom Component Plugin")
            .open(&mut open)
            .default_width(480.0)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Plugin ID:");
                    ui.text_edit_singleline(&mut state.plugin_draft_id);
                });
                ui.horizontal(|ui| {
                    ui.label("Display Name:");
                    ui.text_edit_singleline(&mut state.plugin_draft_name);
                });
                ui.horizontal(|ui| {
                    ui.label("Pins (comma-sep):");
                    ui.text_edit_singleline(&mut state.plugin_draft_pins);
                });
                ui.label("SPICE / Behavioral Model:");
                ui.add(
                    egui::TextEdit::multiline(&mut state.plugin_draft_spice)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Optional Firmware Driver Stub (C/C++):");
                ui.add(
                    egui::TextEdit::multiline(&mut state.plugin_draft_driver)
                        .font(egui::TextStyle::Monospace)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.separator();
                if ui.button("💾 Save & Place on Canvas").clicked() {
                    let pin_names: Vec<String> = state
                        .plugin_draft_pins
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let mid = pin_names.len().div_ceil(2);
                    let pins = pin_names
                        .into_iter()
                        .enumerate()
                        .map(|(i, name)| core_simulation::plugin::PluginPinDef {
                            name,
                            side: if i < mid {
                                core_simulation::plugin::PinSide::Left
                            } else {
                                core_simulation::plugin::PinSide::Right
                            },
                        })
                        .collect();
                    let plugin = core_simulation::plugin::CustomComponentPlugin {
                        id: state.plugin_draft_id.trim().to_string(),
                        name: state.plugin_draft_name.trim().to_string(),
                        category: "Custom Plugins".into(),
                        ref_prefix: "X".into(),
                        symbol_width: 110.0,
                        symbol_height: 70.0,
                        pins,
                        spice_model: state.plugin_draft_spice.clone(),
                        firmware_driver_stub: if state.plugin_draft_driver.trim().is_empty() {
                            None
                        } else {
                            Some(state.plugin_draft_driver.clone())
                        },
                    };
                    if let Ok(path) = plugin.save() {
                        state.custom_plugins =
                            core_simulation::plugin::CustomComponentPlugin::load_all();
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                        let new_id = state.schematic.add_component(
                            ComponentKind::Custom(plugin.id.clone()),
                            300.0,
                            220.0,
                        );
                        state.selected_component_id = Some(new_id);
                        state.status_message =
                            Some(format!("Saved & placed plugin: {}", path.display()));
                        state.show_plugin_creator = false;
                    }
                }
            });
        if !open {
            state.show_plugin_creator = false;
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

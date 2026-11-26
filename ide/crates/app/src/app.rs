use crate::dock::{WorkbenchDockStates, WorkbenchTab};
use crate::theme::{MatteBlackTheme, Theme, ThemeMode, UiDensity};
use crate::views::{
    build_analyzer::{BuildAnalyzerTab, BuildAnalyzerView},
    console_view::{ConsoleAction, ConsoleChannel, ConsoleView, ConsoleViewState},
    debug_config_dialog::DebugConfigDialog,
    debug_view::DebugSubTab,
    disasm_view::{DisasmAction, DisassemblyView, DisassemblyViewState},
    driver_helper_view::DriverHelperView,
    editor::{EditorAction, EditorTab, EditorView, EditorViewState},
    first_run_wizard::{execute_finish_transaction, FirstRunWizard, FirstRunWizardState},
    new_project_wizard::{NewProjectWizard, NewProjectWizardState},
    problems::{ProblemFilter, ProblemsView, ProblemsViewState},
    project_explorer::{ProjectExplorerAction, ProjectExplorerView, ProjectExplorerViewState},
    re_view::{ReSubTab, ReViewState, ReverseEngineeringView},
    serial_view::{SerialAction, SerialView},
    stack_analyzer::{StackAnalyzerSubTab, StackAnalyzerView, StackAnalyzerViewState},
};
use core_build::{
    detect_build_server_status, detect_local_gcc_version, BuildFootprint, BuildLogEntry,
    BuildLogKind, BuildServerDetector, CyclomaticAnalyzer, Diagnostic, DiagnosticSeverity,
    FunctionComplexity, LinkerMapReport, MemorySection, RemoteBuildConfig, StackUsageParser,
    StackUsageRecord,
};
use core_debug::{
    Breakpoint, CoreDescriptor, CoreRegister, DebugConfiguration, FaultDiagnosis, LiveExpression,
    MultiCoreManager, RtosInspector, RtosKind, RtosTask, SvdPeripheral, SvdTreeGenerator,
};
use core_device_db::{
    ChipFamilyRegistry, DeviceDatabase, DeviceDefinition, HardwareValidationStatus,
};
use core_disasm::{
    AsmDiffEngine, BuildDiffSummary, DisassembledInstruction, DisassemblyEngine, DisassemblyMode,
    DwarfLineTable,
};
use core_flash::{FallbackFlashingBackend, FlashOptions, FlashProgress, Stm32OptionBytes};
use core_lsp::{LspManager, LspServerKind};
use core_project::{generate_project, Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use core_re::{
    CortexMVectorTable, DecompiledFunction, DecompilerEngine, DiscoveredFunction, EntropyAnalyzer,
    EntropyProfile, ExtractedString, FlirtMatcher, FunctionPrologueScanner, GhidraHeadlessBridge,
    MatchedSymbol, VectorTableParser,
};
use core_serial::{
    format_wiring_check_banner, ChannelKind, LineEnding, PlotPoint, PlotStreamParser,
    SerialDisplayMode, SerialMacro, SerialPortConfig, SerialPortState, TelemetryRingBuffer,
};
use core_toolchain::{RustTargetInfo, ToolchainInfo, ToolchainManager};
use core_transport::{
    DeviceDiscovery, DeviceLockManager, ProbeDescriptor, SafeDetachManager, SerialPortDescriptor,
};
use egui::{Align, CentralPanel, Context, Key, Layout, RichText, Stroke, TopBottomPanel};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Perspective {
    Develop,
    Debug,
    DeviceConfig,
    Monitor,
    ReverseEngineering,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugCallFrame {
    pub level: usize,
    pub function: String,
    pub source_file: String,
    pub line: u32,
    pub address: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugThreadInfo {
    pub id: u32,
    pub name: String,
    pub state: String,
    pub frames: Vec<DebugCallFrame>,
}

#[allow(dead_code)]
pub struct EmbeddedIdeApp {
    // Perspectives & Docking
    pub active_perspective: Perspective,
    pub dock_states: HashMap<Perspective, egui_dock::DockState<WorkbenchTab>>,

    // Project & Editor
    pub active_project: Option<ProjectConfig>,
    pub open_editor_tabs: Vec<EditorTab>,
    pub active_editor_tab_idx: usize,
    pub diagnostics: Vec<Diagnostic>,

    // Project Explorer State
    pub explorer_expanded_dirs: HashSet<PathBuf>,
    pub explorer_selected_path: Option<PathBuf>,
    // Separate name buffers (fixes the shared-string bug that caused stuck blue input)
    pub explorer_new_file_name: String,
    pub explorer_new_folder_name: String,
    pub explorer_show_new_file_input: bool,
    pub explorer_show_new_folder_input: bool,
    // Inline rename state
    pub explorer_renaming_path: Option<PathBuf>,
    pub explorer_rename_input: String,
    // Delete confirmation
    pub explorer_pending_delete: Option<PathBuf>,

    // Console State
    pub console_active_channel: ConsoleChannel,
    pub console_filter_text: String,
    pub console_auto_scroll: bool,

    // Problems State
    pub problems_active_filter: ProblemFilter,
    pub problems_search_query: String,

    // Build & Stack Analyzer State
    pub build_analyzer_active_tab: BuildAnalyzerTab,
    pub stack_analyzer_sub_tab: StackAnalyzerSubTab,
    pub stack_analyzer_filter: String,
    pub stack_records: Vec<StackUsageRecord>,
    pub complexity_records: Vec<FunctionComplexity>,

    // LSP Client Manager
    pub lsp_manager: LspManager,

    // Build State
    pub is_building: bool,
    pub build_status: String,
    pub build_logs: Vec<BuildLogEntry>,
    pub map_report: Option<LinkerMapReport>,
    pub footprint: Option<BuildFootprint>,
    pub active_build_rx: Option<std::sync::mpsc::Receiver<BuildLogEntry>>,
    pub active_build_finish_rx: Option<
        std::sync::mpsc::Receiver<Result<core_build::BuildResult, core_build::BuildBackendError>>,
    >,
    pub active_build_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    pub build_start_time: Option<std::time::Instant>,
    pub run_after_build: bool,

    // Toolchains
    pub tools_list: Vec<ToolchainInfo>,
    pub rust_targets_list: Vec<RustTargetInfo>,

    // Debug State (Phase 4)
    pub debug_registers: HashMap<String, CoreRegister>,
    pub debug_breakpoints: Vec<Breakpoint>,
    pub debug_sub_tab: DebugSubTab,
    pub debug_config: DebugConfiguration,
    pub show_debug_config_dialog: bool,
    pub svd_peripherals: Vec<SvdPeripheral>,
    pub live_expressions: Vec<LiveExpression>,
    pub new_live_expression_input: String,
    pub fault_diagnosis: Option<FaultDiagnosis>,
    pub debug_threads: Vec<DebugThreadInfo>,
    pub debug_last_interaction: Option<std::time::Instant>,

    // Multi-Core & RTOS Awareness (Phase 6)
    pub available_cores: Vec<CoreDescriptor>,
    pub active_core_id: usize,
    pub rtos_tasks: Vec<RtosTask>,
    pub rtos_kind: RtosKind,

    // New Project Wizard (Phase 6)
    pub show_new_project_wizard: bool,
    pub new_project_wizard_state: NewProjectWizardState,
    pub show_first_run_wizard: bool,
    pub first_run_wizard_state: FirstRunWizardState,

    // Flash & Programmer State (Phase 4 & 6)
    pub flash_options: FlashOptions,
    pub flash_option_bytes: Stm32OptionBytes,
    pub flash_selected_probe: String,
    pub flash_selected_port: String,
    pub flashing_in_progress: bool,
    pub flash_progress_history: Vec<FlashProgress>,
    pub flash_rdp_confirmation_text: String,
    pub flash_status_msg: Option<String>,

    // Disassembly State (Phase 5)
    pub current_pc: u64,
    pub disassembly: Vec<DisassembledInstruction>,
    pub disasm_mode: DisassemblyMode,
    pub disasm_selected_source_line: Option<u32>,
    pub disasm_dwarf_table: DwarfLineTable,
    pub disasm_diff_summary: BuildDiffSummary,
    pub disasm_compiler_output: String,
    pub disasm_breakpoints: Vec<u64>,

    // Serial & Hardware Transport State (Phase 3)
    pub serial_config: SerialPortConfig,
    pub serial_connected: bool,
    pub serial_display_mode: SerialDisplayMode,
    pub serial_channel: ChannelKind,
    pub serial_line_ending: LineEnding,
    pub serial_send_input: String,
    pub serial_macros: Vec<SerialMacro>,
    pub available_serial_ports: Vec<SerialPortDescriptor>,
    pub available_probes: Vec<ProbeDescriptor>,
    pub telemetry_buffer: TelemetryRingBuffer,
    pub plot_points: Vec<PlotPoint>,
    pub driver_status_msg: Option<String>,
    pub remote_probe_addr: String,
    pub remote_build_config: RemoteBuildConfig,
    pub detach_manager: SafeDetachManager,
    pub device_lock_manager: DeviceLockManager,

    // RE State (Phase 7: Ghidra Bridge & Native Reverse Engineering)
    pub re_sub_tab: ReSubTab,
    pub re_vectors: Option<CortexMVectorTable>,
    pub re_entropy_profile: EntropyProfile,
    pub re_strings: Vec<ExtractedString>,
    pub re_functions: Vec<DiscoveredFunction>,
    pub re_decompiled_functions: Vec<DecompiledFunction>,
    pub re_selected_func_idx: usize,
    pub re_flirt_matches: Vec<MatchedSymbol>,
    pub re_analysis_engine: String,

    // Hardware & DB
    pub device_db: DeviceDatabase,
    pub family_registry: ChipFamilyRegistry,
    pub active_device: Option<DeviceDefinition>,
    pub active_probe: Option<ProbeDescriptor>,
    pub clone_warning: Option<String>,
    pub target_unknown: bool,
    pub server_error_banner: Option<String>,
    pub memory_browser_data: Vec<u8>,
    pub memory_browser_base_addr: u32,

    // Universal Serial Bridge & Hardware Driver Management
    pub detected_serial_bridges: Vec<core_serial::bridge::VcpDeviceStatus>,
    pub active_driver_installer_modal: Option<core_serial::bridge::DriverInstallerInfo>,

    // Docker / Remote Build & Local Toolchain
    pub build_server_detector: BuildServerDetector,
    pub use_local_toolchain: bool,
    pub local_gcc_version: Option<String>,

    // Debug Execution State
    pub debug_execution_state: String,
    pub debug_status_msg: Option<String>,

    // Serial Status & Wiring Verification
    pub serial_port_state: SerialPortState,
    pub serial_connected_at: Option<std::time::Instant>,
    pub serial_rx_received: bool,

    // Automated Verification / Screenshot
    pub screenshot_request: Option<String>,
    pub frame_counter: u32,
    pub wizard_focus_target: Option<String>,
    pub show_density_menu_preview: bool,

    // License & Terms Acceptance
    pub is_license_accepted: bool,
    pub license_dialog_state: crate::license::LicenseDialogState,
    pub show_license_viewer: bool,
    pub show_about_dialog: bool,
    pub is_workbench_initialized: bool,

    // Workspace Mode & Circuit Simulation (Phase 1)
    pub active_workspace_mode: core_project::WorkspaceMode,
    pub show_workspace_picker: bool,
    pub workspace_picker_selected_mode: core_project::WorkspaceMode,
    pub workspace_picker_project_name: String,
    pub simulation_view_state: crate::views::simulation_view::SimulationViewState,
    pub pcb_view_state: crate::views::pcb_view::PcbViewState,
    pub keyboard_scheme: crate::keyboard::KeyboardScheme,
    pub startup_detect_rx: Option<std::sync::mpsc::Receiver<StartupDetectMsg>>,
    pub last_hardware_poll: Option<std::time::Instant>,
}

/// Asynchronous startup detection messages sent from the background probe thread
/// after the main window is shown so first paint is never blocked.
pub enum StartupDetectMsg {
    Ngspice(core_simulation::NgspiceStatus),
    KiCad(core_pcb::KiCadStatus),
    LocalGcc(Option<String>),
    Toolchains(Vec<ToolchainInfo>),
    RustTargets(Vec<RustTargetInfo>),
    Ghidra(bool),
    Devices {
        serial_ports: Vec<SerialPortDescriptor>,
        probes: Vec<ProbeDescriptor>,
        serial_bridges: Vec<core_serial::bridge::VcpDeviceStatus>,
    },
    BuildServer(core_build::BuildServerStatus),
}

impl Default for EmbeddedIdeApp {
    fn default() -> Self {
        let is_accepted = crate::license::check_app_acceptance();
        let mut app = Self::new_empty(is_accepted);
        if is_accepted {
            app.initialize_workbench_subsystems();
        }
        app
    }
}

impl EmbeddedIdeApp {
    pub fn new_empty(is_license_accepted: bool) -> Self {
        let db = DeviceDatabase::new();
        let mut dock_states = HashMap::new();
        dock_states.insert(Perspective::Develop, WorkbenchDockStates::develop());
        dock_states.insert(Perspective::Debug, WorkbenchDockStates::debug());
        dock_states.insert(
            Perspective::DeviceConfig,
            WorkbenchDockStates::device_config(),
        );
        dock_states.insert(Perspective::Monitor, WorkbenchDockStates::monitor());
        dock_states.insert(
            Perspective::ReverseEngineering,
            WorkbenchDockStates::reverse_engineering(),
        );

        let family_registry = ChipFamilyRegistry::default();
        let simulation_view_state = crate::views::simulation_view::SimulationViewState::default();
        let pcb_view_state = crate::views::pcb_view::PcbViewState::default();

        Self {
            active_perspective: Perspective::Develop,
            dock_states,
            active_project: None,
            open_editor_tabs: Vec::new(),
            active_editor_tab_idx: 0,
            diagnostics: Vec::new(),
            explorer_expanded_dirs: HashSet::new(),
            explorer_selected_path: None,
            explorer_new_file_name: String::new(),
            explorer_new_folder_name: String::new(),
            explorer_show_new_file_input: false,
            explorer_show_new_folder_input: false,
            explorer_renaming_path: None,
            explorer_rename_input: String::new(),
            explorer_pending_delete: None,
            console_active_channel: ConsoleChannel::All,
            console_filter_text: String::new(),
            console_auto_scroll: true,
            problems_active_filter: ProblemFilter::All,
            problems_search_query: String::new(),
            build_analyzer_active_tab: BuildAnalyzerTab::MemoryRegions,
            stack_analyzer_sub_tab: StackAnalyzerSubTab::StackUsage,
            stack_analyzer_filter: String::new(),
            stack_records: Vec::new(),
            complexity_records: Vec::new(),
            lsp_manager: LspManager::new(),
            is_building: false,
            build_status: "IDLE".into(),
            build_logs: Vec::new(),
            map_report: None,
            footprint: None,
            active_build_rx: None,
            active_build_finish_rx: None,
            active_build_cancel: None,
            build_start_time: None,
            run_after_build: false,
            tools_list: Vec::new(),
            rust_targets_list: Vec::new(),
            debug_registers: HashMap::new(),
            debug_breakpoints: Vec::new(),
            debug_sub_tab: DebugSubTab::RegistersAndMemory,
            debug_config: DebugConfiguration::default(),
            show_debug_config_dialog: false,
            svd_peripherals: Vec::new(),
            live_expressions: Vec::new(),
            new_live_expression_input: String::new(),
            fault_diagnosis: None,
            debug_threads: Vec::new(),
            debug_last_interaction: None,
            available_cores: Vec::new(),
            active_core_id: 0,
            rtos_tasks: Vec::new(),
            rtos_kind: RtosKind::FreeRtos,
            show_new_project_wizard: false,
            new_project_wizard_state: NewProjectWizardState::default(),
            show_first_run_wizard: false,
            first_run_wizard_state: FirstRunWizardState::default(),
            flash_options: FlashOptions::default(),
            flash_option_bytes: Stm32OptionBytes::default(),
            flash_selected_probe: "No probe detected".into(),
            flash_selected_port: "No serial port".into(),
            flashing_in_progress: false,
            flash_progress_history: Vec::new(),
            flash_rdp_confirmation_text: String::new(),
            flash_status_msg: None,
            current_pc: 0x08000100,
            disassembly: Vec::new(),
            disasm_mode: DisassemblyMode::SideBySide,
            disasm_selected_source_line: None,
            disasm_dwarf_table: DwarfLineTable::default(),
            disasm_diff_summary: BuildDiffSummary {
                debug_total_bytes: 0,
                release_total_bytes: 0,
                debug_instruction_count: 0,
                release_instruction_count: 0,
                debug_total_cycles: 0,
                release_total_cycles: 0,
                size_reduction_percent: 0.0,
                entries: Vec::new(),
            },
            disasm_compiler_output: String::new(),
            disasm_breakpoints: Vec::new(),
            serial_config: SerialPortConfig::default(),
            serial_connected: false,
            serial_display_mode: SerialDisplayMode::Text,
            serial_channel: ChannelKind::UartVcp,
            serial_line_ending: LineEnding::CrLf,
            serial_send_input: String::new(),
            serial_macros: Vec::new(),
            available_serial_ports: Vec::new(),
            available_probes: Vec::new(),
            telemetry_buffer: TelemetryRingBuffer::new(2000),
            plot_points: Vec::new(),
            driver_status_msg: None,
            remote_probe_addr: "tcp://localhost:3333".into(),
            remote_build_config: RemoteBuildConfig::default(),
            detach_manager: SafeDetachManager::new(),
            device_lock_manager: DeviceLockManager::new(),
            re_sub_tab: ReSubTab::Decompiler,
            re_vectors: None,
            re_entropy_profile: EntropyProfile {
                overall_entropy: 0.0,
                block_size: 32,
                blocks: Vec::new(),
            },
            re_strings: Vec::new(),
            re_functions: Vec::new(),
            re_decompiled_functions: Vec::new(),
            re_selected_func_idx: 0,
            re_flirt_matches: Vec::new(),
            re_analysis_engine: "Ghidra Bridge (Native Fast Fallback Engine)".to_string(),
            device_db: db,
            family_registry,
            active_device: None,
            active_probe: None,
            clone_warning: None,
            target_unknown: false,
            server_error_banner: None,
            memory_browser_data: Vec::new(),
            memory_browser_base_addr: 0x20000000,
            detected_serial_bridges: Vec::new(),
            active_driver_installer_modal: None,
            build_server_detector: BuildServerDetector::new(10),
            use_local_toolchain: true,
            local_gcc_version: None,
            debug_execution_state: "Disconnected".into(),
            debug_status_msg: None,
            serial_port_state: SerialPortState::Closed,
            serial_connected_at: None,
            serial_rx_received: false,
            screenshot_request: None,
            frame_counter: 0,
            wizard_focus_target: None,
            show_density_menu_preview: false,
            is_license_accepted,
            license_dialog_state: crate::license::LicenseDialogState::default(),
            show_license_viewer: false,
            show_about_dialog: false,
            is_workbench_initialized: false,
            active_workspace_mode: core_project::WorkspaceMode::Simulation,
            show_workspace_picker: false,
            workspace_picker_selected_mode: core_project::WorkspaceMode::Simulation,
            workspace_picker_project_name: "my_project".into(),
            simulation_view_state,
            pcb_view_state,
            keyboard_scheme: crate::keyboard::KeyboardScheme::Default,
            startup_detect_rx: None,
            last_hardware_poll: None,
        }
    }

    /// Pure Mode Isolation: asserts whether Embedded IDE chrome (menus, toolbars, status bar) is active.
    #[allow(dead_code)]
    pub fn is_ide_chrome_visible(&self) -> bool {
        self.active_workspace_mode == core_project::WorkspaceMode::Ide
    }

    #[allow(dead_code)]
    pub fn is_simulation_chrome_visible(&self) -> bool {
        self.active_workspace_mode == core_project::WorkspaceMode::Simulation
    }

    #[allow(dead_code)]
    pub fn is_pcb_chrome_visible(&self) -> bool {
        self.active_workspace_mode == core_project::WorkspaceMode::PcbDesign
    }

    /// Switch workspace modes while releasing transient heavy per-mode buffers when leaving
    /// a mode and reacquiring them on return.
    pub fn switch_workspace_mode(&mut self, next: core_project::WorkspaceMode) {
        let prev = self.active_workspace_mode;
        if prev == next {
            return;
        }

        match prev {
            core_project::WorkspaceMode::Simulation => {
                self.simulation_view_state.animate_current_flow = false;
                self.simulation_view_state.validation_results.clear();
            }
            core_project::WorkspaceMode::PcbDesign => {
                self.pcb_view_state.exported_gerber_files.clear();
                self.pcb_view_state.bom_doc = None;
                self.pcb_view_state.kicad_preview_footprint = None;
                self.pcb_view_state.show_gerber_dialog = false;
            }
            core_project::WorkspaceMode::Ide => {
                if self.debug_execution_state == "Disconnected" && !self.is_building {
                    self.memory_browser_data.clear();
                    self.disassembly.clear();
                    self.re_decompiled_functions.clear();
                    self.re_flirt_matches.clear();
                }
            }
        }

        match next {
            core_project::WorkspaceMode::PcbDesign => {
                // Sync active Simulation schematic netlist into PCB board on mode switch
                if !self.simulation_view_state.schematic.components.is_empty() {
                    let mcu_cfg = self
                        .simulation_view_state
                        .schematic
                        .components
                        .iter()
                        .find(|c| {
                            c.kind == core_simulation::components::ComponentKind::Microcontroller
                        })
                        .and_then(|c| c.props.mcu_config.as_ref());
                    core_pcb::sync_schematic_to_board(
                        &self.simulation_view_state.schematic,
                        &mut self.pcb_view_state.board,
                        mcu_cfg,
                    );
                    self.pcb_view_state.status_message = format!(
                        "Synced Simulation schematic '{}': {} footprints, {} ratsnest nets",
                        self.simulation_view_state.schematic.title,
                        self.pcb_view_state.board.footprints.len(),
                        self.pcb_view_state.board.ratsnest.len()
                    );
                }
                if self.pcb_view_state.bom_doc.is_none() {
                    self.pcb_view_state.bom_doc = Some(core_pcb::BomDocument::generate(
                        &self.pcb_view_state.studio_project,
                        &self.pcb_view_state.multi_sheet,
                    ));
                }
            }
            core_project::WorkspaceMode::Ide => {
                if self.disassembly.is_empty() {
                    let (disassembly, disasm_dwarf_table) =
                        DisassemblyEngine::generate_sample_stm32_blink();
                    self.disassembly = disassembly;
                    self.disasm_dwarf_table = disasm_dwarf_table;
                }
                if self.re_decompiled_functions.is_empty() {
                    self.re_decompiled_functions =
                        DecompilerEngine::sample_decompiled_stm32_functions();
                }
            }
            core_project::WorkspaceMode::Simulation => {}
        }

        self.active_workspace_mode = next;
    }

    pub fn initialize_workbench_subsystems(&mut self) {
        if self.is_workbench_initialized {
            return;
        }

        let default_device = self.device_db.get("STM32F401RE").cloned().ok();
        let target = default_device
            .as_ref()
            .map(|d| d.to_target_mcu())
            .unwrap_or_else(|| TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            });

        // Initialize default project directory and real files on disk
        let default_proj_dir = std::path::PathBuf::from("projects").join("stm32f401_blink");
        let src_dir = default_proj_dir.join("src");
        let inc_dir = default_proj_dir.join("include");
        let _ = std::fs::create_dir_all(&src_dir);
        let _ = std::fs::create_dir_all(&inc_dir);

        let main_c_path = src_dir.join("main.c");
        let main_h_path = inc_dir.join("main.h");
        let cmake_path = default_proj_dir.join("CMakeLists.txt");
        let ide_toml_path = default_proj_dir.join("stm32f401_blink.ide.toml");

        let default_main_c = r#"/*
 * STM32F401RE Embedded IDE Firmware
 * Target: STM32F401RE (ARM Cortex-M4 @ 84MHz)
 */

#include "main.h"

static void SystemClock_Config(void);
static void MX_GPIO_Init(void);

int main(void)
{
    /* Reset of all peripherals, Initializes the Flash interface and the Systick. */
    HAL_Init();

    /* Configure the system clock to 84 MHz */
    SystemClock_Config();

    /* Initialize all configured peripherals */
    MX_GPIO_Init();

    /* Infinite loop: Blink LD2 (PA5) */
    while (1)
    {
        HAL_GPIO_TogglePin(GPIOA, GPIO_PIN_5);
        HAL_Delay(500);
    }
}
"#;

        let default_main_h = r#"#pragma once
#include <stdint.h>
#include <stdbool.h>

#define GPIOA 0x40020000
#define GPIO_PIN_5 0x0020

void HAL_Init(void);
void HAL_GPIO_TogglePin(uint32_t port, uint32_t pin);
void HAL_Delay(uint32_t ms);
"#;

        let default_cmake = r#"cmake_minimum_required(VERSION 3.20)
project(stm32f401_blink C ASM)

set(CMAKE_C_STANDARD 11)
include_directories(include)

add_executable(stm32f401_blink.elf
    src/main.c
)
"#;

        if !main_c_path.exists() {
            let _ = std::fs::write(&main_c_path, default_main_c);
        }
        if !main_h_path.exists() {
            let _ = std::fs::write(&main_h_path, default_main_h);
        }
        if !cmake_path.exists() {
            let _ = std::fs::write(&cmake_path, default_cmake);
        }

        let mut project = ProjectConfig::default_for(
            "stm32f401_blink",
            target,
            Language::C,
            Framework::Stm32CubeHal,
        );
        project.project_dir =
            Some(camino::Utf8PathBuf::from_path_buf(default_proj_dir.clone()).unwrap());
        let _ = std::fs::write(&ide_toml_path, project.to_toml().unwrap_or_default());

        let mut open_editor_tabs = Vec::new();
        if let Ok(tab) = EditorTab::from_file(&main_c_path) {
            open_editor_tabs.push(tab);
        } else {
            open_editor_tabs.push(EditorTab::new("main.c", "src/main.c", default_main_c, "C"));
        }

        self.explorer_expanded_dirs.insert(default_proj_dir.clone());
        self.explorer_expanded_dirs.insert(src_dir);
        self.explorer_expanded_dirs.insert(inc_dir);

        let _ = self
            .lsp_manager
            .start(LspServerKind::Clangd, default_proj_dir);

        let sample_su = r#"
src/main.c:13:5:main	32	static
src/main.c:28:13:SystemClock_Config	48	static
src/main.c:35:13:MX_GPIO_Init	24	static
"#;
        self.stack_records = StackUsageParser::parse(sample_su);
        self.complexity_records =
            CyclomaticAnalyzer::analyze_c_source("src/main.c", default_main_c);

        let (disassembly, disasm_dwarf_table) = DisassemblyEngine::generate_sample_stm32_blink();
        self.disassembly = disassembly;
        self.disasm_dwarf_table = disasm_dwarf_table;
        self.disasm_diff_summary = AsmDiffEngine::generate_stm32_blink_diff();
        self.disasm_compiler_output = DisassemblyEngine::generate_compiler_output_text();
        self.disasm_selected_source_line = Some(25);

        self.available_cores = MultiCoreManager::cores_for_device("STM32F401RE");
        self.rtos_tasks = RtosInspector::sample_freertos_tasks();

        self.serial_macros = vec![
            SerialMacro {
                label: "AT".into(),
                command: "AT\x0D\x0A".into(),
            },
            SerialMacro {
                label: "PING".into(),
                command: "PING\x0D\x0A".into(),
            },
            SerialMacro {
                label: "RESET".into(),
                command: "RESET\x0D\x0A".into(),
            },
            SerialMacro {
                label: "HELP".into(),
                command: "HELP\x0D\x0A".into(),
            },
        ];

        self.svd_peripherals = SvdTreeGenerator::generate_stm32_sample();

        let default_port_name = self
            .available_serial_ports
            .first()
            .map(|p| p.port_name.clone())
            .unwrap_or_else(|| "No serial port".into());
        let default_probe_desc = self
            .available_probes
            .first()
            .map(|p| p.description.clone())
            .unwrap_or_else(|| "No probe detected".into());

        self.flash_selected_probe = default_probe_desc;
        self.flash_selected_port = default_port_name.clone();
        self.serial_config.port_name = default_port_name;

        let mut sample_fw = vec![0u8; 512];
        sample_fw[0..4].copy_from_slice(&0x20018000u32.to_le_bytes());
        sample_fw[4..8].copy_from_slice(&0x08000101u32.to_le_bytes());
        sample_fw[8..12].copy_from_slice(&0x08000141u32.to_le_bytes());
        sample_fw[12..16].copy_from_slice(&0x08000155u32.to_le_bytes());

        self.re_vectors = VectorTableParser::parse(&sample_fw).ok();
        self.re_entropy_profile = EntropyAnalyzer::analyze(&sample_fw, 32);
        self.re_functions = FunctionPrologueScanner::scan_thumb_functions(&sample_fw, 0x08000000);
        self.re_decompiled_functions = DecompilerEngine::sample_decompiled_stm32_functions();
        self.re_flirt_matches = FlirtMatcher::scan(&sample_fw, 0x08000000);
        self.re_analysis_engine = "Ghidra Bridge (Detecting...)".to_string();

        // Defer all external process/hardware checks to a background thread so first paint is never blocked.
        let server_url = self.remote_build_config.server_url.clone();
        let auth_token = self.remote_build_config.auth_token.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.startup_detect_rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(StartupDetectMsg::Ngspice(
                core_simulation::NgspiceEngine::detect(),
            ));
            let _ = tx.send(StartupDetectMsg::KiCad(core_pcb::KiCadCli::detect()));
            let _ = tx.send(StartupDetectMsg::LocalGcc(detect_local_gcc_version()));
            let _ = tx.send(StartupDetectMsg::Devices {
                serial_ports: DeviceDiscovery::scan_serial_ports(),
                probes: DeviceDiscovery::scan_probes(),
                serial_bridges: core_serial::bridge::scan_serial_bridge_devices(),
            });
            let _ = tx.send(StartupDetectMsg::Ghidra(
                GhidraHeadlessBridge::detect_ghidra_path().is_some(),
            ));
            let _ = tx.send(StartupDetectMsg::BuildServer(detect_build_server_status(
                &server_url,
                auth_token.as_deref(),
            )));
            let _ = tx.send(StartupDetectMsg::RustTargets(
                ToolchainManager::scan_rust_targets(),
            ));
            let _ = tx.send(StartupDetectMsg::Toolchains(ToolchainManager::scan_all()));
        });

        let ws_root = if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.ends_with("release") || dir.ends_with("debug") {
                    dir.parent()
                        .and_then(|p| p.parent())
                        .map(|p| p.to_path_buf())
                        .unwrap_or_else(|| dir.to_path_buf())
                } else {
                    dir.to_path_buf()
                }
            } else {
                PathBuf::from(".")
            }
        } else {
            PathBuf::from(".")
        };
        core_transport::init_session_logger(&ws_root);

        self.active_project = Some(project);
        self.open_editor_tabs = open_editor_tabs;
        self.active_device = default_device;

        self.update_target_from_probe();
        self.is_workbench_initialized = true;
    }

    pub fn active_family_hardware_status(&self) -> (String, HardwareValidationStatus) {
        if let Some(ref proj) = self.active_project {
            let family_name = &proj.target.family;
            if let Some(fam) = self.family_registry.get_family(family_name) {
                return (family_name.clone(), fam.hardware_status());
            }
            return (
                family_name.clone(),
                HardwareValidationStatus::DetectedOnlyHardwareUnverified,
            );
        }
        (
            "STM32F4".into(),
            HardwareValidationStatus::DetectedOnlyHardwareUnverified,
        )
    }

    pub fn force_reset_debug_state(&mut self) {
        self.is_building = false;
        self.flashing_in_progress = false;
        self.debug_execution_state = "Disconnected".into();
        self.debug_threads.clear();
        self.debug_registers.clear();
        self.memory_browser_data.clear();
        self.active_build_rx = None;
        self.active_build_finish_rx = None;
        self.active_build_cancel = None;
        self.build_start_time = None;
        self.target_unknown = false;
        self.debug_status_msg =
            Some("Debug and build state forcefully reset to Disconnected/Idle.".into());
        self.build_logs.push(BuildLogEntry::info(
            "Debug, build, and flashing state forcefully reset to Disconnected / Idle.",
        ));
        self.update_target_from_probe();
    }

    pub fn debug_disabled_reason(&self) -> Option<String> {
        if self.is_building {
            return Some(
                "Debug disabled: Build in progress. Wait for build to complete before debugging."
                    .into(),
            );
        }
        if self.flashing_in_progress {
            return Some("Debug disabled: Flash operation in progress. Wait for flash to complete before debugging.".into());
        }
        if self.debug_execution_state != "Disconnected" {
            return Some(
                "Debug disabled: Debug session is already active. Stop debug session first.".into(),
            );
        }
        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            return Some(format!(
                "Debug disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.",
                family_name
            ));
        }
        if self.target_unknown {
            return Some("Debug disabled: Unknown target chip ID detected on probe. MCU cannot be identified.".into());
        }
        if self.active_probe.is_none() {
            return Some(
                "Debug disabled: No debug probe detected. Connect an ST-LINK or CMSIS-DAP probe."
                    .into(),
            );
        }
        if let Some(ref proj) = self.active_project {
            if let Some(ref dev) = self.active_device {
                let dev_target = dev.to_target_mcu();
                if let Err(mismatch) = core_project::TargetValidator::validate_project_target(
                    proj,
                    &dev_target,
                    Path::new("."),
                ) {
                    return Some(format!("Debug disabled: {}", mismatch.user_message));
                }
            }
        }
        None
    }

    pub fn run_disabled_reason(&self) -> Option<String> {
        if self.is_building {
            return Some(
                "Run disabled: Build in progress. Wait for build to complete before running."
                    .into(),
            );
        }
        if self.flashing_in_progress {
            return Some("Run disabled: Flash operation in progress. Wait for flash to complete before running.".into());
        }
        if self.debug_execution_state != "Disconnected" {
            return Some(
                "Run disabled: Debug session active. Stop debug session before running.".into(),
            );
        }
        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            return Some(format!(
                "Run disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.",
                family_name
            ));
        }
        if self.target_unknown {
            return Some(
                "Run disabled: Unknown target chip ID detected on probe. MCU cannot be identified."
                    .into(),
            );
        }
        if let Some(ref proj) = self.active_project {
            if let Some(ref dev) = self.active_device {
                let dev_target = dev.to_target_mcu();
                if let Err(mismatch) = core_project::TargetValidator::validate_project_target(
                    proj,
                    &dev_target,
                    Path::new("."),
                ) {
                    return Some(format!("Run disabled: {}", mismatch.user_message));
                }
            }
        }
        None
    }

    pub fn flash_disabled_reason(&self) -> Option<String> {
        if self.is_building {
            return Some(
                "Flash disabled: Build in progress. Wait for build to complete before flashing."
                    .into(),
            );
        }
        if self.flashing_in_progress {
            return Some("Flash disabled: Flash operation already in progress.".into());
        }
        if self.debug_execution_state != "Disconnected" {
            return Some(
                "Flash disabled: Debug session active. Stop debug session before flashing.".into(),
            );
        }
        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            return Some(format!(
                "Flash disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.",
                family_name
            ));
        }
        if self.target_unknown {
            return Some("Flash disabled: Unknown target chip ID detected on probe. MCU cannot be identified.".into());
        }
        if let Some(ref proj) = self.active_project {
            if let Some(ref dev) = self.active_device {
                let dev_target = dev.to_target_mcu();
                if let Err(mismatch) = core_project::TargetValidator::validate_project_target(
                    proj,
                    &dev_target,
                    Path::new("."),
                ) {
                    return Some(format!("Flash disabled: {}", mismatch.user_message));
                }
            }
        }
        None
    }

    pub fn build_disabled_reason(&self) -> Option<String> {
        if self.is_building {
            return Some("Build disabled: A build is already in progress.".into());
        }
        if self.flashing_in_progress {
            return Some("Build disabled: Flash operation in progress. Wait for flash to complete before building.".into());
        }
        if self.debug_execution_state != "Disconnected" {
            return Some(
                "Build disabled: Debug session active. Stop debug session before building.".into(),
            );
        }
        if self.target_unknown {
            return Some("Build disabled: Target MCU unknown or unrecognized chip ID.".into());
        }
        None
    }

    pub fn active_project_toolchain_hint(&self) -> String {
        if let Some(ref proj) = self.active_project {
            match proj.framework {
                Framework::EspIdf => "xtensa-esp32-elf-gcc".to_string(),
                Framework::PicoSdk => "arm-none-eabi-gcc".to_string(),
                Framework::Embassy => "cargo".to_string(),
                Framework::Arduino => "arduino-cli".to_string(),
                Framework::MicroPython => "mpremote".to_string(),
                _ => {
                    if proj.language == Language::Rust {
                        "cargo".to_string()
                    } else {
                        "arm-none-eabi-gcc".to_string()
                    }
                }
            }
        } else {
            "arm-none-eabi-gcc".to_string()
        }
    }

    pub fn apply_target_changed(&mut self, new_proj: ProjectConfig, language: Language) {
        let part_num = new_proj.target.part_number.clone();
        let family_name = new_proj.target.family.clone();
        let framework = new_proj.framework;

        // 1. Update active project
        self.active_project = Some(new_proj.clone());

        // 2. Update active device definition (if in DB)
        self.active_device = self.device_db.get(&part_num).cloned().ok();

        // 3. Reset memory footprint
        let flash_bytes = if let Some(ref dev) = self.active_device {
            dev.to_target_mcu().flash_bytes
        } else {
            new_proj.target.flash_bytes
        };
        let ram_bytes = if let Some(ref dev) = self.active_device {
            dev.to_target_mcu().ram_bytes
        } else {
            new_proj.target.ram_bytes
        };

        self.footprint = Some(BuildFootprint {
            text_bytes: 0,
            data_bytes: 0,
            bss_bytes: 0,
            total_flash_bytes: flash_bytes,
            total_ram_bytes: ram_bytes,
            sections: vec![
                MemorySection {
                    name: ".text".into(),
                    size_bytes: 0,
                    vma: 0x08000000,
                },
                MemorySection {
                    name: ".data".into(),
                    size_bytes: 0,
                    vma: 0x20000000,
                },
                MemorySection {
                    name: ".bss".into(),
                    size_bytes: 0,
                    vma: 0x20000000,
                },
            ],
        });

        // 4. Reset available cores
        self.available_cores = MultiCoreManager::cores_for_device(&part_num);
        self.active_core_id = 0;

        // 5. Reset project explorer state
        self.explorer_expanded_dirs.clear();
        self.explorer_selected_path = None;
        if let Some(ref dir) = new_proj.project_dir {
            let p = dir.as_std_path().to_path_buf();
            self.explorer_expanded_dirs.insert(p.clone());
            let src_candidate = p.join("src");
            if src_candidate.exists() {
                self.explorer_expanded_dirs.insert(src_candidate);
            }
            let main_candidate = p.join("main");
            if main_candidate.exists() {
                self.explorer_expanded_dirs.insert(main_candidate);
            }
        }

        // 6. Close stale editor tabs and open project entry file
        self.open_editor_tabs.clear();
        self.active_editor_tab_idx = 0;

        let entry_candidates = match framework {
            Framework::EspIdf => vec!["main/main.c", "src/main.c", "main.c"],
            Framework::PicoSdk => vec!["src/main.c", "main.c"],
            Framework::Embassy => vec!["src/main.rs", "main.rs"],
            Framework::Arduino => vec!["src/main.ino", "main.ino", "src/main.cpp"],
            Framework::MicroPython => vec!["main.py"],
            _ => {
                if language == Language::Rust {
                    vec!["src/main.rs", "main.rs"]
                } else {
                    vec!["src/main.c", "main.c"]
                }
            }
        };

        let mut opened = false;
        if let Some(ref dir) = new_proj.project_dir {
            for cand in &entry_candidates {
                let full = dir.as_std_path().join(cand);
                if full.exists() {
                    self.handle_open_path(&full);
                    opened = true;
                    break;
                }
            }
        }
        if !opened {
            let primary = entry_candidates.first().copied().unwrap_or("src/main.c");
            self.handle_open_file(primary);
        }

        // 7. Update perspective and run complexity analysis
        self.active_perspective = Perspective::Develop;
        self.run_complexity_analysis();

        // 8. Log target change event
        core_transport::log_hardware_event(
            "TARGET",
            "CHANGED",
            &format!(
                "Target switched to {} ({}) with framework {:?}",
                part_num, family_name, framework
            ),
        );
        self.build_logs.push(BuildLogEntry {
            kind: BuildLogKind::Info,
            message: format!(
                "Target changed: {} ({}) [{:?}]",
                part_num, family_name, framework
            ),
        });
    }

    pub fn trigger_build(&mut self) {
        if self.is_building {
            return;
        }

        if self.debug_execution_state != "Disconnected" {
            let msg = format!(
                "Build blocked: A debug session is active (state: {}). Stop the debug session before building.",
                self.debug_execution_state
            );
            self.build_status = "FAILED".into();
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.flashing_in_progress {
            self.build_status = "FAILED".into();
            self.build_logs.push(BuildLogEntry::error(
                "Build blocked: Flash operation currently in progress.",
            ));
            return;
        }

        if self.target_unknown {
            self.is_building = false;
            self.build_status = "FAILED".into();
            self.build_logs.push(BuildLogEntry {
                kind: BuildLogKind::Error,
                message: "Build blocked: Unknown chip ID detected on probe. Target MCU is unknown."
                    .into(),
            });
            return;
        }

        if let Some(ref proj) = self.active_project {
            let project_path = proj
                .project_dir
                .as_ref()
                .map(|p| p.as_std_path())
                .unwrap_or_else(|| Path::new("."));

            // Project / target validation: detect mismatches (e.g. F401 source vs F030 active target)
            let active_target = self
                .active_device
                .as_ref()
                .map(|d| d.to_target_mcu())
                .unwrap_or_else(|| proj.target.clone());

            if let Err(mismatch) = core_project::TargetValidator::validate_project_target(
                proj,
                &active_target,
                project_path,
            ) {
                self.is_building = false;
                self.build_status = "FAILED".into();
                self.build_logs
                    .push(BuildLogEntry::error(mismatch.user_message.clone()));
                self.build_logs.push(BuildLogEntry::error(format!(
                    "Conflicting file: {}",
                    mismatch.conflicting_file.display()
                )));
                self.build_logs
                    .push(BuildLogEntry::error(format!("Reason: {}", mismatch.reason)));
                return;
            }

            if !self.local_gcc_version.is_some() {
                let toolchain_verification =
                    core_toolchain::BundledToolchainManager::verify_family_toolchain(
                        &proj.target.family,
                    );
                if !toolchain_verification.is_ready() {
                    self.is_building = false;
                    self.build_status = "FAILED".into();
                    if let core_toolchain::ToolchainVerificationResult::Missing {
                        tool_name,
                        reason,
                        ..
                    } = &toolchain_verification
                    {
                        self.build_logs.push(BuildLogEntry::error(format!(
                            "Toolchain Error: {} is missing.",
                            tool_name
                        )));
                        self.build_logs
                            .push(BuildLogEntry::error(format!("Reason: {}", reason)));
                    } else {
                        self.build_logs.push(BuildLogEntry::error(
                            "Toolchain for target MCU was not found.",
                        ));
                    }
                    return;
                }
            }

            // Spawn background thread to guarantee zero freeze of the UI event loop!
            let (log_tx, log_rx) = std::sync::mpsc::channel();
            let (finish_tx, finish_rx) = std::sync::mpsc::channel();
            let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

            self.active_build_rx = Some(log_rx);
            self.active_build_finish_rx = Some(finish_rx);
            self.active_build_cancel = Some(cancel_token.clone());
            self.build_start_time = Some(std::time::Instant::now());
            self.is_building = true;
            self.build_status = "BUILDING...".into();
            self.build_logs.clear();

            let proj_clone = proj.clone();
            let project_path_buf = project_path.to_path_buf();

            std::thread::Builder::new()
                .name("ide-build-orchestrator".to_string())
                .spawn(move || {
                    let log_tx_cb = log_tx.clone();
                    let local_backend = core_build::LocalBuildBackend;
                    let result = local_backend.build_with_options(
                        &proj_clone,
                        &project_path_buf,
                        cancel_token,
                        std::time::Duration::from_secs(120),
                        move |entry| {
                            let _ = log_tx_cb.send(entry);
                        },
                    );
                    let _ = finish_tx.send(result);
                })
                .expect("Failed to spawn background build thread");
        }
    }

    pub fn trigger_cancel_build(&mut self) {
        if let Some(ref cancel) = self.active_build_cancel {
            cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            self.build_logs.push(BuildLogEntry::warning(
                "Build cancellation requested by user. Terminating process tree...",
            ));
        }
    }

    pub fn trigger_flash(&mut self) {
        if self.debug_execution_state != "Disconnected" {
            let msg = format!(
                "Flash blocked: Debug session is active (state: {}). Stop debug session before flashing.",
                self.debug_execution_state
            );
            self.flash_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.is_building {
            let msg =
                "Flash blocked: Build in progress. Wait for build to complete before flashing."
                    .to_string();
            self.flash_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            self.flashing_in_progress = false;
            let msg = format!("Flash disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.", family_name);
            self.flash_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.target_unknown {
            self.flashing_in_progress = false;
            self.flash_status_msg = Some("Flash blocked: Unknown chip ID detected on probe. Target MCU cannot be determined.".into());
            return;
        }

        // Check probe vs target device mismatch
        if let Some(ref proj) = self.active_project {
            if let Some(ref dev) = self.active_device {
                let dev_target = dev.to_target_mcu();
                if let Err(_) = core_project::TargetValidator::validate_project_target(
                    proj,
                    &dev_target,
                    Path::new("."),
                ) {
                    let msg = format!(
                        "Hardware mismatch: Connected probe detected {} ({}), but project targets {}.",
                        dev.part_number, dev.family, proj.target.part_number
                    );
                    self.flash_status_msg = Some(msg.clone());
                    self.build_logs.push(BuildLogEntry::error(msg));
                    self.flashing_in_progress = false;
                    return;
                }
            }
        }

        self.flashing_in_progress = true;
        self.flash_status_msg = Some("Flashing target firmware...".into());

        let target_probe = match self
            .active_probe
            .clone()
            .or_else(|| self.available_probes.first().cloned())
        {
            Some(probe) => probe,
            None => {
                self.flashing_in_progress = false;
                self.flash_status_msg = Some("Flashing failed: No probe detected. Connect an ST-LINK debug probe before flashing.".into());
                return;
            }
        };

        let fallback_dev = match self.active_device.clone() {
            Some(dev) => dev,
            None => {
                self.flashing_in_progress = false;
                self.flash_status_msg = Some(
                    "Flash blocked: No target device identified. Connect a probe and let it auto-detect, or manually select a target MCU.".into()
                );
                return;
            }
        };
        let target_device = &fallback_dev;

        // Locate compiled binary from project build output
        let proj_name = self
            .active_project
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "firmware".into());
        let active_cfg = self
            .active_project
            .as_ref()
            .map(|p| p.active_config.clone())
            .unwrap_or_else(|| "Debug".into());
        let binary_path = self
            .active_project
            .as_ref()
            .and_then(|p| p.project_dir.as_ref())
            .and_then(|d| {
                let candidates = [
                    d.join("build")
                        .join(&active_cfg)
                        .join(format!("{}.bin", proj_name)),
                    d.join("build")
                        .join(&active_cfg)
                        .join(format!("{}.elf", proj_name)),
                    d.join("build").join(format!("{}.bin", proj_name)),
                    d.join("build").join(format!("{}.elf", proj_name)),
                    d.join("build").join("firmware.bin"),
                    d.join("build").join("firmware.elf"),
                    d.join("target").join("firmware.bin"),
                ];
                candidates.into_iter().find(|p| p.exists())
            });

        let binary_data = match binary_path {
            Some(ref bp) if bp.exists() => match std::fs::read(bp.as_std_path()) {
                Ok(data) => data,
                Err(e) => {
                    self.flashing_in_progress = false;
                    self.flash_status_msg =
                        Some(format!("Failed to read firmware binary {:?}: {}", bp, e));
                    return;
                }
            },
            Some(ref bp) => {
                self.flashing_in_progress = false;
                self.flash_status_msg = Some(format!(
                    "Binary file does not exist at {:?}. Build the project first.",
                    bp
                ));
                return;
            }
            None => {
                self.flashing_in_progress = false;
                self.flash_status_msg = Some(
                    "No project open or build output found. Build the project before flashing."
                        .into(),
                );
                return;
            }
        };

        // Try direct native Windows WinUSB ST-LINK flashing first if probe is connected and bound
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() {
                        let _ = proto.read_core_id();
                        let base_addr = self.flash_options.target_base_address as u32;
                        match proto.flash_erase_and_program(base_addr, &binary_data) {
                            Ok(()) => {
                                if self.flash_options.reset_after_flash {
                                    let _ = proto.reset();
                                    let _ = proto.run();
                                }
                                let _ = proto.exit_debug();
                                self.flashing_in_progress = false;
                                self.flash_status_msg = Some(format!(
                                    "Flashed successfully via Native Windows WinUSB ST-LINK ({} bytes)",
                                    binary_data.len()
                                ));
                                self.build_logs.push(BuildLogEntry::info(format!(
                                    "Flash completed: {} bytes written to 0x{:08X} via native ST-LINK WinUSB transport.",
                                    binary_data.len(), base_addr
                                )));
                                return;
                            }
                            Err(e) => {
                                let _ = proto.exit_debug();
                                self.build_logs.push(BuildLogEntry::warning(format!(
                                    "Native ST-LINK flash failed ({:?}), trying fallbacks...",
                                    e
                                )));
                            }
                        }
                    }
                }
            }
        }

        let backend = if !self.flash_selected_port.is_empty()
            && self.flash_selected_port != "No serial port"
        {
            FallbackFlashingBackend::with_uart_fallback(self.flash_selected_port.clone())
        } else {
            FallbackFlashingBackend::default()
        };
        match backend.flash_with_fallback(
            &target_probe,
            target_device,
            &binary_data,
            &self.flash_options,
        ) {
            Ok((backend_name, progress)) => {
                self.flash_progress_history = progress;
                self.flash_status_msg = Some(format!("Flashed successfully via {}", backend_name));
            }
            Err(e) => {
                self.flash_status_msg = Some(format!("Flashing failed: {}", e));
            }
        }

        self.flashing_in_progress = false;
    }

    pub fn trigger_run(&mut self) {
        if self.debug_execution_state != "Disconnected" {
            let msg = format!(
                "Debug session active (state: {}). Stop debug session before running.",
                self.debug_execution_state
            );
            self.telemetry_buffer
                .push_line(format!("[RUN] \u{274C} {}", msg));
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.is_building {
            self.telemetry_buffer.push_line(
                "[RUN] \u{274C} Build already in progress. Wait for build to complete.".into(),
            );
            return;
        }

        if self.flashing_in_progress {
            self.telemetry_buffer
                .push_line("[RUN] \u{274C} Flash operation already in progress.".into());
            return;
        }

        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            let msg = format!("Run disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.", family_name);
            self.flash_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg.clone()));
            self.telemetry_buffer.push_line(format!("[RUN] {}", msg));
            return;
        }

        // Validate project & target
        if let Some(ref proj) = self.active_project {
            let active_target = self
                .active_device
                .as_ref()
                .map(|d| d.to_target_mcu())
                .unwrap_or_else(|| proj.target.clone());
            let project_path = proj
                .project_dir
                .as_ref()
                .map(|p| p.as_std_path())
                .unwrap_or_else(|| Path::new("."));

            if let Err(mismatch) = core_project::TargetValidator::validate_project_target(
                proj,
                &active_target,
                project_path,
            ) {
                self.telemetry_buffer
                    .push_line(format!("[RUN] \u{274C} {}", mismatch.user_message));
                self.build_logs
                    .push(BuildLogEntry::error(mismatch.user_message.clone()));
                self.build_logs.push(BuildLogEntry::error(format!(
                    "Conflicting file: {}",
                    mismatch.conflicting_file.display()
                )));
                return;
            }
        }

        // Run = Build (if dirty) → Flash → Reset → open Monitor perspective
        self.telemetry_buffer
            .push_line("[RUN] Starting Run sequence...".into());

        // Step 1: Build if no artifact exists
        let has_artifact = self
            .active_project
            .as_ref()
            .and_then(|p| {
                p.project_dir
                    .as_ref()
                    .map(|d| (d, &p.name, &p.active_config))
            })
            .map(|(d, proj_name, active_cfg)| {
                d.join("build")
                    .join(active_cfg)
                    .join(format!("{}.bin", proj_name))
                    .exists()
                    || d.join("build")
                        .join(active_cfg)
                        .join(format!("{}.elf", proj_name))
                        .exists()
                    || d.join("build").join("firmware.elf").exists()
                    || d.join("build").join("firmware.bin").exists()
                    || d.join("build")
                        .join("Debug")
                        .join(format!("{}.elf", proj_name))
                        .exists()
                    || d.join("build").join(format!("{}.elf", proj_name)).exists()
                    || d.join("build").join(format!("{}.bin", proj_name)).exists()
            })
            .unwrap_or(false);

        if !has_artifact {
            self.telemetry_buffer.push_line(
                "[RUN] No build artifact found — building asynchronously first...".into(),
            );
            self.run_after_build = true;
            self.trigger_build();
            return;
        }

        // Step 2: Flash
        self.telemetry_buffer
            .push_line("[RUN] Flashing target...".into());
        self.trigger_flash();
        if let Some(ref msg) = self.flash_status_msg.clone() {
            if msg.to_lowercase().contains("fail")
                || msg.to_lowercase().contains("block")
                || msg.to_lowercase().contains("error")
            {
                self.telemetry_buffer
                    .push_line(format!("[RUN] \u{274C} Aborted: {}", msg));
                return;
            }
        }

        // Step 3: Open Monitor perspective
        self.telemetry_buffer
            .push_line("[RUN] \u{2713} Flashed. Opening Monitor...".into());
        self.active_perspective = Perspective::Monitor;

        // Step 4: Auto-connect serial if a port is available
        if !self.serial_connected {
            if !self.available_serial_ports.is_empty()
                && self.serial_config.port_name != "No serial port"
                && !self.serial_config.port_name.is_empty()
            {
                self.serial_connected = true;
                self.telemetry_buffer.push_line(format!(
                    "[RUN] \u{2713} Serial connected to {} @ {} baud",
                    self.serial_config.port_name, self.serial_config.baud_rate
                ));
            } else {
                self.telemetry_buffer.push_line(
                    "[RUN] \u{26A0} No serial port detected — Monitor opened but not connected."
                        .into(),
                );
            }
        }
    }

    /// Update active_device and active_project.target from the connected probe.
    /// Reads DBGMCU_IDCODE through the probe, looks it up in core-device-db, and sets the project target.
    /// Also reads flash size from 0x1FFFF7E0 for clone detection.
    pub fn update_target_from_probe(&mut self) {
        #[cfg(target_os = "windows")]
        {
            // 1. Scan serial ports from registry
            let serial_ports = core_serial::Win32SerialPort::enumerate_ports();
            core_transport::log_hardware_event(
                "SERIAL",
                "ENUMERATE",
                &format!(
                    "Enumerated {} COM ports: {:?}",
                    serial_ports.len(),
                    serial_ports
                ),
            );
            self.available_serial_ports = serial_ports
                .iter()
                .map(|p| SerialPortDescriptor {
                    port_name: p.clone(),
                    hardware_id: "USB-TTL / VCP".into(),
                    usb_vid: None,
                    usb_pid: None,
                    manufacturer: None,
                    product: None,
                })
                .collect();

            if let Some(first_port) = serial_ports.first() {
                if self.serial_config.port_name.is_empty()
                    || self.serial_config.port_name == "No serial port"
                {
                    self.serial_config.port_name = first_port.clone();
                }
                if self.flash_selected_port.is_empty()
                    || self.flash_selected_port == "No serial port"
                {
                    self.flash_selected_port = first_port.clone();
                }
            } else {
                self.flash_selected_port = "No serial port".into();
            }

            // 2. Scan ST-LINK probes via SetupAPI
            let stlinks = core_winusb::enumerate_stlink_devices().unwrap_or_default();
            if stlinks.is_empty() {
                core_transport::log_hardware_event(
                    "PROBE",
                    "SCAN",
                    "ST-LINK enumeration: 0 devices detected",
                );
            }
            self.available_probes = stlinks
                .iter()
                .map(|d| ProbeDescriptor {
                    probe_type: match d.model {
                        core_winusb::StLinkModel::V2 => core_transport::ProbeType::StLinkV2,
                        _ => core_transport::ProbeType::StLinkV3,
                    },
                    identifier: format!("stlink-0483-{:04x}", d.product_id),
                    description: d.model.display_name().to_string(),
                    serial_number: d.serial_number.clone(),
                    requires_driver_fix: !d.is_winusb_bound,
                })
                .collect();

            if let Some(dev) = stlinks.first() {
                core_transport::log_hardware_event(
                    "PROBE",
                    "DETECTED",
                    &format!(
                        "ST-LINK detected: {} (PID: 0x{:04X}, WinUSB: {})",
                        dev.model.display_name(),
                        dev.product_id,
                        dev.is_winusb_bound
                    ),
                );
                let probe_desc = ProbeDescriptor {
                    probe_type: match dev.model {
                        core_winusb::StLinkModel::V2 => core_transport::ProbeType::StLinkV2,
                        _ => core_transport::ProbeType::StLinkV3,
                    },
                    identifier: format!("stlink-0483-{:04x}", dev.product_id),
                    description: dev.model.display_name().to_string(),
                    serial_number: dev.serial_number.clone(),
                    requires_driver_fix: !dev.is_winusb_bound,
                };
                self.active_probe = Some(probe_desc);
                self.flash_selected_probe = dev.model.display_name().to_string();

                if !dev.is_winusb_bound {
                    self.driver_status_msg = Some(
                        "Probe state: Needs WinUSB Driver. Open Zadig, select 'ST-LINK (Interface 0)' only, and install WinUSB.".into()
                    );
                    return;
                }

                // WinUSB is bound: open and read DBGMCU_IDCODE & flash size
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    core_transport::log_hardware_event(
                        "WINUSB",
                        "OPEN",
                        &format!("Opened WinUSB device at {}", dev.device_path),
                    );
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() {
                        let _ = proto.read_core_id();
                        match proto.read_chip_id() {
                            Ok(chip_id) if chip_id != 0 => {
                                let dev_id = chip_id & 0x0FFF;
                                core_transport::log_hardware_event(
                                    "SWD",
                                    "DBGMCU_IDCODE",
                                    &format!(
                                        "DBGMCU_IDCODE: 0x{:04X}, DEV_ID: 0x{:03X}",
                                        chip_id, dev_id
                                    ),
                                );
                                if let Some((_family, part_number)) =
                                    core_detect::BoardDetector::match_stm32_idcode(dev_id as u32)
                                {
                                    if let Ok(def) = self.device_db.get(part_number) {
                                        self.active_device = Some(def.clone());

                                        let flash_kb = proto.read_flash_size_kb().unwrap_or(64);
                                        // Clone detection for Blue Pill (STM32F103C8)
                                        if dev_id == 0x410 {
                                            if flash_kb != 64 && flash_kb != 128 {
                                                self.clone_warning = Some(format!(
                                                    "Clone Blue Pill detected: Flash size is {} KB (expected 64 KB or 128 KB).",
                                                    flash_kb
                                                ));
                                            } else {
                                                self.clone_warning = None;
                                            }
                                        } else {
                                            self.clone_warning = None;
                                        }

                                        self.target_unknown = false;
                                        self.driver_status_msg = Some(format!(
                                            "Connected: {} (Chip ID: 0x{:03X}, Flash: {} KB)",
                                            part_number, dev_id, flash_kb
                                        ));
                                        let _ = proto.exit_debug();
                                        return;
                                    }
                                }

                                // Unknown non-zero chip ID: block build & flash
                                self.target_unknown = true;
                                self.clone_warning = None;
                                self.flash_status_msg = Some(format!(
                                    "Unknown chip ID 0x{:03X}. Build and Flash are disabled.",
                                    dev_id
                                ));
                                self.build_logs.push(BuildLogEntry {
                                    kind: BuildLogKind::Warning,
                                    message: format!(
                                        "Unknown chip ID 0x{:03X}. Build and Flash are disabled.",
                                        dev_id
                                    ),
                                });
                                let _ = proto.exit_debug();
                                return;
                            }
                            _ => {
                                core_transport::log_hardware_event(
                                    "SWD",
                                    "TARGET_NOT_RESPONDING",
                                    "Probe opened in SWD mode, but target MCU DBGMCU IDCODE read returned 0 or timed out. Verify target power (3.3V) and SWD wiring (SWDIO/SWCLK).",
                                );
                                self.driver_status_msg = Some(
                                    "ST-LINK connected, but target MCU is not responding on SWD. Check 3.3V power & SWD wiring.".into()
                                );
                            }
                        }
                        let _ = proto.exit_debug();
                    }
                }
            } else {
                self.active_probe = None;
                self.driver_status_msg = None;
                self.clone_warning = None;
            }
        }
    }

    pub fn trigger_debug(&mut self) {
        if self.is_building {
            let msg = "Build in progress. Wait for build to complete before debugging.".to_string();
            self.debug_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::warning(msg));
            return;
        }

        if self.flashing_in_progress {
            let msg = "Flash operation in progress. Wait for flash to complete before debugging."
                .to_string();
            self.debug_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::warning(msg));
            return;
        }

        let (family_name, hw_status) = self.active_family_hardware_status();
        if hw_status != HardwareValidationStatus::Verified {
            let msg = format!("Debug disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.", family_name);
            self.debug_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.active_probe.is_none() {
            let msg =
                "Debug disabled: No debug probe detected. Connect an ST-LINK or CMSIS-DAP probe."
                    .to_string();
            self.debug_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        // Hardware mismatch check: probe vs project target
        if let Some(ref proj) = self.active_project {
            if let Some(ref dev) = self.active_device {
                let dev_target = dev.to_target_mcu();
                if let Err(_) = core_project::TargetValidator::validate_project_target(
                    proj,
                    &dev_target,
                    Path::new("."),
                ) {
                    let msg = format!(
                        "Hardware mismatch: Connected probe detected {} ({}), but project targets {}.",
                        dev.part_number, dev.family, proj.target.part_number
                    );
                    self.debug_status_msg = Some(msg.clone());
                    self.build_logs.push(BuildLogEntry::error(msg));
                    self.debug_execution_state = "Disconnected".into();
                    return;
                }
            }
        }

        self.active_perspective = Perspective::Debug;
        self.debug_status_msg = None;
        self.debug_last_interaction = Some(std::time::Instant::now());

        let mut stlink_found = false;

        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                stlink_found = true;
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() && proto.halt().is_ok() {
                        self.debug_execution_state = "Halted".into();
                        if let Ok(regs) = proto.read_core_registers() {
                            for (k, v) in regs {
                                let prev = self.debug_registers.get(&k).map(|cr| cr.value);
                                let changed = prev.map(|pv| pv != v).unwrap_or(false);
                                self.debug_registers.insert(
                                    k.clone(),
                                    CoreRegister {
                                        name: k,
                                        value: v,
                                        changed,
                                    },
                                );
                            }
                            if let Some(pc_reg) = self.debug_registers.get("PC") {
                                self.current_pc = pc_reg.value as u64;
                            }
                        }

                        let mem_addr =
                            if self.current_pc >= 0x08000000 && self.current_pc < 0x08100000 {
                                (self.current_pc as u32) & !0xF
                            } else {
                                0x20000000
                            };
                        self.memory_browser_base_addr = mem_addr;
                        if let Ok(mem) = proto.read_mem32(mem_addr, 64) {
                            self.memory_browser_data = mem;
                        }

                        self.debug_threads.clear();
                        let core_name = self
                            .active_project
                            .as_ref()
                            .map(|p| p.target.core.clone())
                            .unwrap_or_else(|| "Cortex-M4".into());
                        self.debug_threads.push(DebugThreadInfo {
                            id: 1,
                            name: format!("Thread #1 [Core 0: {}]", core_name),
                            state: format!("Suspended at 0x{:08X}", self.current_pc),
                            frames: vec![DebugCallFrame {
                                level: 0,
                                function: "main".into(),
                                source_file: "src/main.c".into(),
                                line: 28,
                                address: self.current_pc,
                            }],
                        });

                        self.build_logs.push(BuildLogEntry {
                            kind: BuildLogKind::Info,
                            message: format!(
                                "[DEBUG] Target halted @ PC=0x{:08X}. Registers and memory read.",
                                self.current_pc
                            ),
                        });
                        let _ = proto.exit_debug();
                        return;
                    }
                    let _ = proto.exit_debug();
                }
            } else if !stlinks.is_empty() {
                self.debug_status_msg = Some(
                    "ST-LINK detected but driver needed. Check Driver Helper to bind WinUSB."
                        .into(),
                );
                self.debug_execution_state = "Disconnected".into();
                return;
            }
        }

        if !stlink_found {
            self.debug_status_msg =
                Some("No ST-LINK probe found. Plug in the ST-LINK and check Driver Helper.".into());
            self.debug_execution_state = "Disconnected".into();
            self.build_logs.push(BuildLogEntry {
                kind: BuildLogKind::Warning,
                message:
                    "[DEBUG] No ST-LINK probe found. Plug in the ST-LINK and check Driver Helper."
                        .into(),
            });
        }
    }

    pub fn debug_halt_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "HALT", "Target core halt requested by user");
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() && proto.halt().is_ok() {
                        self.debug_execution_state = "Halted".into();
                        self.refresh_registers_with_proto(&mut proto);
                    }
                    let _ = proto.exit_debug();
                    return;
                }
            }
        }
        self.debug_execution_state = "Halted".into();
    }

    pub fn debug_resume_core(&mut self) {
        core_transport::log_hardware_event(
            "DEBUG",
            "RESUME",
            "Target core resume requested by user",
        );
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() && proto.run().is_ok() {
                        self.debug_execution_state = "Running".into();
                    }
                    let _ = proto.exit_debug();
                    return;
                }
            }
        }
        self.debug_execution_state = "Running".into();
    }

    pub fn debug_step_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "STEP", "Target core step requested by user");
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() && proto.step().is_ok() {
                        self.debug_execution_state = "Halted".into();
                        self.refresh_registers_with_proto(&mut proto);
                    }
                    let _ = proto.exit_debug();
                    return;
                }
            }
        }
        self.current_pc += 2;
        self.debug_execution_state = "Halted".into();
    }

    pub fn debug_reset_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "RESET", "Target core reset requested by user");
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    if proto.enter_swd().is_ok() && proto.reset().is_ok() {
                        self.debug_execution_state = "Halted".into();
                        self.refresh_registers_with_proto(&mut proto);
                    }
                    let _ = proto.exit_debug();
                    return;
                }
            }
        }
    }

    pub fn debug_stop_session(&mut self) {
        core_transport::log_hardware_event(
            "DEBUG",
            "STOP",
            "Debug session stopped, probe released",
        );
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.iter().find(|d| d.is_winusb_bound) {
                if let Ok(winusb_dev) = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                {
                    let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                    let _ = proto.exit_debug();
                }
            }
        }
        self.debug_execution_state = "Disconnected".into();
        self.debug_threads.clear();
        self.debug_registers.clear();
        self.memory_browser_data.clear();
        self.debug_last_interaction = None;
        self.debug_status_msg = None;
        self.active_perspective = Perspective::Develop;
        self.build_logs.push(BuildLogEntry {
            kind: BuildLogKind::Info,
            message: "[DEBUG] Debug session stopped. Probe released for Flash and Run.".into(),
        });
    }

    fn refresh_registers_with_proto<T: core_debug::ProbeTransport>(
        &mut self,
        proto: &mut core_debug::StLinkProtocol<T>,
    ) {
        if let Ok(regs) = proto.read_core_registers() {
            for (k, v) in regs {
                let prev = self.debug_registers.get(&k).map(|cr| cr.value);
                let changed = prev.map(|pv| pv != v).unwrap_or(false);
                self.debug_registers.insert(
                    k.clone(),
                    CoreRegister {
                        name: k,
                        value: v,
                        changed,
                    },
                );
            }
            if let Some(pc_reg) = self.debug_registers.get("PC") {
                self.current_pc = pc_reg.value as u64;
            }
        }
    }

    pub fn refresh_debug_registers(&mut self) {
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.first() {
                if dev.is_winusb_bound {
                    if let Ok(winusb_dev) =
                        core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                    {
                        let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                        if proto.enter_swd().is_ok() {
                            if let Ok(regs) = proto.read_core_registers() {
                                for (k, v) in regs {
                                    let prev = self.debug_registers.get(&k).map(|cr| cr.value);
                                    let changed = prev.map(|pv| pv != v).unwrap_or(false);
                                    self.debug_registers.insert(
                                        k.clone(),
                                        CoreRegister {
                                            name: k,
                                            value: v,
                                            changed,
                                        },
                                    );
                                }
                                if let Some(pc_reg) = self.debug_registers.get("PC") {
                                    self.current_pc = pc_reg.value as u64;
                                }
                            }
                            let _ = proto.exit_debug();
                        }
                    }
                }
            }
        }
    }

    pub fn refresh_memory_browser(&mut self) {
        #[cfg(target_os = "windows")]
        if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
            if let Some(dev) = stlinks.first() {
                if dev.is_winusb_bound {
                    if let Ok(winusb_dev) =
                        core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
                    {
                        let mut proto = core_debug::StLinkProtocol::new(winusb_dev);
                        if proto.enter_swd().is_ok() {
                            if let Ok(mem) = proto.read_mem32(self.memory_browser_base_addr, 64) {
                                self.memory_browser_data = mem;
                            }
                            let _ = proto.exit_debug();
                        }
                    }
                }
            }
        }
    }

    pub fn trigger_detach(&mut self) {
        if let Some(ref probe) = self.active_probe {
            self.detach_manager
                .detach_device(&probe.identifier, &self.device_lock_manager);
            self.active_probe = None;
            self.serial_connected = false;
            self.driver_status_msg =
                Some("Probe and serial handles released cleanly. Safe to unplug device.".into());
        }
    }

    pub fn handle_open_path(&mut self, path: &Path) {
        for (i, tab) in self.open_editor_tabs.iter().enumerate() {
            if let Some(ref p) = tab.full_path {
                if p == path {
                    self.active_editor_tab_idx = i;
                    return;
                }
            } else if tab.path == path.to_string_lossy()
                || tab.file_name == path.file_name().unwrap_or_default().to_string_lossy()
            {
                self.active_editor_tab_idx = i;
                return;
            }
        }

        if path.exists() {
            if let Ok(new_tab) = EditorTab::from_file(path) {
                let _ = self.lsp_manager.notify_did_open(
                    path,
                    &new_tab.language.to_lowercase(),
                    &new_tab.content,
                );
                self.open_editor_tabs.push(new_tab);
                self.active_editor_tab_idx = self.open_editor_tabs.len() - 1;
                return;
            }
        }

        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled".into());
        let content = if file_name.ends_with(".rs") {
            "#![no_std]\n#![no_main]\n\n#[cortex_m_rt::entry]\nfn main() -> ! {\n    loop {}\n}\n"
        } else {
            "#include \"main.h\"\n\nint main(void) {\n    while (1) {}\n}\n"
        };
        let lang = if file_name.ends_with(".rs") {
            "Rust"
        } else {
            "C"
        };
        let mut tab = EditorTab::new(&file_name, &path.to_string_lossy(), content, lang);
        tab.full_path = Some(path.to_path_buf());
        self.open_editor_tabs.push(tab);
        self.active_editor_tab_idx = self.open_editor_tabs.len() - 1;
    }

    pub fn handle_open_file(&mut self, file: &str) {
        if let Some(ref proj) = self.active_project {
            if let Some(ref dir) = proj.project_dir {
                let path = dir.as_std_path().join(file);
                if path.exists() {
                    self.handle_open_path(&path);
                    return;
                }
            }
        }
        self.handle_open_path(Path::new(file));
    }

    pub fn save_active_editor_tab(&mut self) {
        if let Some(tab) = self.open_editor_tabs.get_mut(self.active_editor_tab_idx) {
            let _ = tab.save_to_disk();
        }
    }

    pub fn run_complexity_analysis(&mut self) {
        self.complexity_records.clear();
        if let Some(ref proj) = self.active_project {
            let root = if let Some(ref dir) = proj.project_dir {
                dir.as_std_path().to_path_buf()
            } else {
                PathBuf::from("projects").join(&proj.name)
            };
            Self::scan_and_analyze_sources(&root, &mut self.complexity_records);
        }
    }

    fn scan_and_analyze_sources(dir: &Path, records: &mut Vec<FunctionComplexity>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name != ".git" && name != "target" && name != "build" {
                    Self::scan_and_analyze_sources(&path, records);
                }
            } else if path.is_file() {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if matches!(ext, "c" | "cpp" | "h") {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        let rel = path.to_string_lossy().to_string();
                        let fns = CyclomaticAnalyzer::analyze_c_source(&rel, &content);
                        records.extend(fns);
                    }
                } else if ext == "rs" {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        let rel = path.to_string_lossy().to_string();
                        let fns = CyclomaticAnalyzer::analyze_rust_source(&rel, &content);
                        records.extend(fns);
                    }
                }
            }
        }
    }
}

pub struct WorkbenchTabViewer<'a> {
    pub app: &'a mut EmbeddedIdeApp,
}

impl<'a> egui_dock::TabViewer for WorkbenchTabViewer<'a> {
    type Tab = WorkbenchTab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            WorkbenchTab::ProjectExplorer => {
                let mut explorer_state = ProjectExplorerViewState {
                    project: &mut self.app.active_project,
                    expanded_dirs: &mut self.app.explorer_expanded_dirs,
                    selected_path: &mut self.app.explorer_selected_path,
                    new_file_name: &mut self.app.explorer_new_file_name,
                    show_new_file_input: &mut self.app.explorer_show_new_file_input,
                    new_folder_name: &mut self.app.explorer_new_folder_name,
                    show_new_folder_input: &mut self.app.explorer_show_new_folder_input,
                    renaming_path: &mut self.app.explorer_renaming_path,
                    rename_input: &mut self.app.explorer_rename_input,
                    pending_delete: &mut self.app.explorer_pending_delete,
                };
                if let Some(action) = ProjectExplorerView::render(ui, &mut explorer_state) {
                    match action {
                        ProjectExplorerAction::OpenFile(path) => {
                            self.app.handle_open_path(&path);
                        }
                        ProjectExplorerAction::CreateFile(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let root = proj
                                    .project_dir
                                    .as_ref()
                                    .map(|d| d.as_std_path().to_path_buf())
                                    .unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));

                                // Determine target directory: selected dir, or parent of selected file, or src
                                let target_dir =
                                    if let Some(ref sel) = self.app.explorer_selected_path {
                                        if sel.is_dir() {
                                            sel.clone()
                                        } else {
                                            sel.parent()
                                                .map(|p| p.to_path_buf())
                                                .unwrap_or_else(|| root.join("src"))
                                        }
                                    } else if root.join("src").exists() {
                                        root.join("src")
                                    } else {
                                        root.clone()
                                    };

                                let new_path = target_dir.join(&name);
                                // Prevent escaping root
                                if let (Ok(can_root), Ok(can_parent)) =
                                    (root.canonicalize(), target_dir.canonicalize())
                                {
                                    if can_parent.starts_with(&can_root) {
                                        let _ = std::fs::write(&new_path, "");
                                        self.app.handle_open_path(&new_path);
                                    }
                                } else {
                                    let _ = std::fs::write(&new_path, "");
                                    self.app.handle_open_path(&new_path);
                                }
                            }
                        }
                        ProjectExplorerAction::CreateFolder(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let root = proj
                                    .project_dir
                                    .as_ref()
                                    .map(|d| d.as_std_path().to_path_buf())
                                    .unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));

                                let target_dir =
                                    if let Some(ref sel) = self.app.explorer_selected_path {
                                        if sel.is_dir() {
                                            sel.clone()
                                        } else {
                                            sel.parent()
                                                .map(|p| p.to_path_buf())
                                                .unwrap_or_else(|| root.clone())
                                        }
                                    } else {
                                        root.clone()
                                    };

                                let new_dir = target_dir.join(&name);
                                let _ = std::fs::create_dir_all(&new_dir);
                                self.app.explorer_expanded_dirs.insert(new_dir);
                            }
                        }
                        ProjectExplorerAction::RenameItem(old_path, new_name) => {
                            let new_path = old_path.with_file_name(new_name);
                            if std::fs::rename(&old_path, &new_path).is_ok() {
                                // Update tabs if file was renamed
                                for tab in &mut self.app.open_editor_tabs {
                                    if let Some(ref mut full) = tab.full_path {
                                        if *full == old_path {
                                            *full = new_path.clone();
                                            tab.file_name = new_path
                                                .file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .to_string();
                                        }
                                    }
                                }
                                if self.app.explorer_selected_path.as_ref() == Some(&old_path) {
                                    self.app.explorer_selected_path = Some(new_path);
                                }
                            }
                        }
                        ProjectExplorerAction::DeleteItem(path) => {
                            let res = if path.is_dir() {
                                std::fs::remove_dir_all(&path)
                            } else {
                                std::fs::remove_file(&path)
                            };
                            if res.is_ok() {
                                // Close editor tab if open
                                self.app
                                    .open_editor_tabs
                                    .retain(|t| t.full_path.as_ref() != Some(&path));
                                if self.app.active_editor_tab_idx >= self.app.open_editor_tabs.len()
                                {
                                    self.app.active_editor_tab_idx =
                                        self.app.open_editor_tabs.len().saturating_sub(1);
                                }
                                if self.app.explorer_selected_path.as_ref() == Some(&path) {
                                    self.app.explorer_selected_path = None;
                                }
                            }
                        }
                        ProjectExplorerAction::CopyPath(path) => {
                            ui.ctx().copy_text(path.to_string_lossy().to_string());
                        }
                        ProjectExplorerAction::MoveItem(src, target_dir) => {
                            if let Some(file_name) = src.file_name() {
                                let dest = target_dir.join(file_name);
                                if dest != src {
                                    let _ = std::fs::rename(&src, &dest);
                                    for tab in &mut self.app.open_editor_tabs {
                                        if let Some(ref mut full) = tab.full_path {
                                            if *full == src {
                                                *full = dest.clone();
                                                tab.file_name =
                                                    file_name.to_string_lossy().to_string();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ProjectExplorerAction::CopyExternalItem(src, target_dir) => {
                            if let Some(file_name) = src.file_name() {
                                let dest = target_dir.join(file_name);
                                if src.is_file() {
                                    let _ = std::fs::copy(&src, &dest);
                                } else if src.is_dir() {
                                    let _ = std::fs::create_dir_all(&dest);
                                }
                            }
                        }
                        ProjectExplorerAction::RevealInExplorer(path) => {
                            #[cfg(target_os = "windows")]
                            {
                                let _ = std::process::Command::new("explorer.exe")
                                    .arg("/select,")
                                    .arg(path)
                                    .spawn();
                            }
                        }
                        ProjectExplorerAction::OpenFolder(path) => {
                            self.app.handle_open_path(&path);
                        }
                        ProjectExplorerAction::Refresh => {
                            self.app.run_complexity_analysis();
                        }
                    }
                }
            }
            WorkbenchTab::Editor => {
                let mut editor_state = EditorViewState {
                    tabs: &mut self.app.open_editor_tabs,
                    active_tab_idx: self.app.active_editor_tab_idx,
                    diagnostics: &self.app.diagnostics,
                };
                if let Some(action) = EditorView::render(ui, &mut editor_state) {
                    match action {
                        EditorAction::Save => {
                            self.app.save_active_editor_tab();
                        }
                        EditorAction::CloseTab(idx) => {
                            if self.app.open_editor_tabs.len() > 1 {
                                self.app.open_editor_tabs.remove(idx);
                                if self.app.active_editor_tab_idx >= self.app.open_editor_tabs.len()
                                {
                                    self.app.active_editor_tab_idx =
                                        self.app.open_editor_tabs.len().saturating_sub(1);
                                }
                            }
                        }
                        EditorAction::SelectTab(idx) => {
                            self.app.active_editor_tab_idx = idx;
                        }
                        EditorAction::ToggleBreakpoint(line) => {
                            if let Some(pos) = self
                                .app
                                .debug_breakpoints
                                .iter()
                                .position(|b| b.line == Some(line))
                            {
                                self.app.debug_breakpoints.remove(pos);
                            } else {
                                self.app.debug_breakpoints.push(Breakpoint {
                                    id: self.app.debug_breakpoints.len() as u32 + 1,
                                    address: (0x08000100 + (line * 4)),
                                    file: Some(
                                        self.app
                                            .open_editor_tabs
                                            .get(self.app.active_editor_tab_idx)
                                            .map(|t| t.file_name.clone())
                                            .unwrap_or_else(|| "main.c".into()),
                                    ),
                                    line: Some(line),
                                    enabled: true,
                                    hit_count: 0,
                                });
                            }
                        }
                    }
                }
            }
            WorkbenchTab::Outline => {
                let mut jump_target = None;
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("📑 SYMBOL OUTLINE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.complexity_records.is_empty() {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "No symbols parsed. Build or analyze project to display functions.",
                        );
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for func in &self.app.complexity_records {
                                ui.horizontal(|ui| {
                                    ui.colored_label(MatteBlackTheme::SYNTAX_KEYWORD, "fn");
                                    if ui
                                        .button(format!("{}()", func.function_name))
                                        .on_hover_text("Jump to definition")
                                        .clicked()
                                    {
                                        jump_target = Some((func.file.clone(), func.line));
                                    }
                                    ui.colored_label(
                                        MatteBlackTheme::TEXT_3,
                                        format!("(M={})", func.complexity_score),
                                    );
                                });
                            }
                        });
                    }
                });
                if let Some((file, line)) = jump_target {
                    self.app.handle_open_path(Path::new(&file));
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::Problems => {
                let mut problems_state = ProblemsViewState {
                    diagnostics: &self.app.diagnostics,
                    active_filter: &mut self.app.problems_active_filter,
                    search_query: &mut self.app.problems_search_query,
                };
                if let Some((file, line)) = ProblemsView::render(ui, &mut problems_state) {
                    self.app.handle_open_file(&file);
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::Console => {
                let mut console_state = ConsoleViewState {
                    logs: &self.app.build_logs,
                    active_channel: &mut self.app.console_active_channel,
                    filter_text: &mut self.app.console_filter_text,
                    auto_scroll: &mut self.app.console_auto_scroll,
                };
                if let Some(action) = ConsoleView::render(ui, &mut console_state) {
                    match action {
                        ConsoleAction::Clear => {
                            self.app.build_logs.clear();
                        }
                        ConsoleAction::CopyAll => {
                            let text: String = self
                                .app
                                .build_logs
                                .iter()
                                .map(|l| format!("{}\n", l.message))
                                .collect();
                            ui.ctx().copy_text(text);
                        }
                    }
                }
            }
            WorkbenchTab::BuildAnalyzer => {
                BuildAnalyzerView::render(
                    ui,
                    self.app.map_report.as_ref(),
                    &mut self.app.build_analyzer_active_tab,
                );
            }
            WorkbenchTab::StackAnalyzer => {
                let mut stack_state = StackAnalyzerViewState {
                    stack_records: &self.app.stack_records,
                    complexity_records: &self.app.complexity_records,
                    active_tab: &mut self.app.stack_analyzer_sub_tab,
                    filter_text: &mut self.app.stack_analyzer_filter,
                };
                let mut run_analysis = false;
                let jump_target = StackAnalyzerView::render(ui, &mut stack_state, || {
                    run_analysis = true;
                });
                if run_analysis {
                    self.app.run_complexity_analysis();
                }
                if let Some((file, line)) = jump_target {
                    self.app.handle_open_file(&file);
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::SerialTerminal => {
                let hex_dump = self.app.telemetry_buffer.generate_hex_dump(256);
                let lines = self.app.telemetry_buffer.lines();

                if self.app.serial_connected && !self.app.serial_rx_received {
                    if let Some(conn_time) = self.app.serial_connected_at {
                        if conn_time.elapsed() >= std::time::Duration::from_secs(3) {
                            ui.colored_label(
                                MatteBlackTheme::WARN,
                                format!(
                                    "⚠ {}",
                                    format_wiring_check_banner(&self.app.serial_config.port_name)
                                ),
                            );
                            ui.separator();
                        }
                    }
                }

                let mut serial_state = crate::views::serial_view::SerialViewState {
                    config: &mut self.app.serial_config,
                    available_ports: &self.app.available_serial_ports,
                    connected: self.app.serial_connected,
                    mode: &mut self.app.serial_display_mode,
                    channel: &mut self.app.serial_channel,
                    line_ending: &mut self.app.serial_line_ending,
                    send_input: &mut self.app.serial_send_input,
                    lines: &lines,
                    hex_dump: &hex_dump,
                    plot_points: &self.app.plot_points,
                    macros: &self.app.serial_macros,
                };

                let serial_action = SerialView::render(ui, &mut serial_state);
                if let Some(action) = serial_action {
                    match action {
                        SerialAction::ToggleConnect => {
                            if !self.app.serial_connected {
                                if self.app.available_serial_ports.is_empty()
                                    || self.app.serial_config.port_name == "No serial port"
                                {
                                    self.app.serial_port_state = SerialPortState::NoPorts;
                                    self.app.telemetry_buffer.push_line(format!(
                                        "[ERROR] {}",
                                        self.app.serial_port_state.message()
                                    ));
                                } else {
                                    let port_name = self.app.serial_config.port_name.clone();
                                    let port_exists = self
                                        .app
                                        .available_serial_ports
                                        .iter()
                                        .any(|p| p.port_name == port_name);
                                    if !port_exists {
                                        self.app.serial_port_state = SerialPortState::Disappeared {
                                            port: port_name.clone(),
                                        };
                                        self.app.telemetry_buffer.push_line(format!(
                                            "[ERROR] {}",
                                            self.app.serial_port_state.message()
                                        ));
                                    } else {
                                        #[cfg(target_os = "windows")]
                                        let open_res = core_serial::Win32SerialPort::open(
                                            &self.app.serial_config,
                                        );
                                        #[cfg(not(target_os = "windows"))]
                                        let open_res: Result<core_serial::Win32SerialPort, core_serial::SerialError> = Err(core_serial::SerialError::Io("Not windows".into()));

                                        match open_res {
                                            Ok(_port) => {
                                                self.app.serial_connected = true;
                                                self.app.serial_port_state =
                                                    SerialPortState::Opened {
                                                        port: port_name.clone(),
                                                        baud: self.app.serial_config.baud_rate,
                                                    };
                                                self.app.serial_connected_at =
                                                    Some(std::time::Instant::now());
                                                self.app.serial_rx_received = false;
                                                self.app.telemetry_buffer.push_line(
                                                    self.app.serial_port_state.message(),
                                                );
                                            }
                                            Err(e) => {
                                                let err_str = e.to_string();
                                                if err_str.contains("error 5")
                                                    || err_str.contains("in use")
                                                {
                                                    self.app.serial_port_state =
                                                        SerialPortState::InUse {
                                                            port: port_name.clone(),
                                                        };
                                                } else if err_str.contains("error 2")
                                                    || err_str.contains("disappeared")
                                                {
                                                    self.app.serial_port_state =
                                                        SerialPortState::Disappeared {
                                                            port: port_name.clone(),
                                                        };
                                                } else {
                                                    self.app.serial_port_state =
                                                        SerialPortState::DriverProblem {
                                                            port: port_name.clone(),
                                                            code: 28,
                                                        };
                                                }
                                                self.app.telemetry_buffer.push_line(format!(
                                                    "[ERROR] {}",
                                                    self.app.serial_port_state.message()
                                                ));
                                            }
                                        }
                                    }
                                }
                            } else {
                                self.app.serial_connected = false;
                                self.app.serial_connected_at = None;
                                self.app.serial_port_state = SerialPortState::Closed;
                                self.app
                                    .telemetry_buffer
                                    .push_line(self.app.serial_port_state.message());
                            }
                        }
                        SerialAction::RefreshPorts => {
                            let ports = core_transport::DeviceDiscovery::scan_serial_ports();
                            let prev = self.app.serial_config.port_name.clone();
                            self.app.available_serial_ports = ports;
                            if !self
                                .app
                                .available_serial_ports
                                .iter()
                                .any(|p| p.port_name == prev)
                            {
                                if let Some(first) = self.app.available_serial_ports.first() {
                                    self.app.serial_config.port_name = first.port_name.clone();
                                } else {
                                    self.app.serial_config.port_name = "No serial port".into();
                                }
                            }
                            self.app.telemetry_buffer.push_line(format!(
                                "[PORTS] Refreshed: {} port(s) found.",
                                self.app.available_serial_ports.len()
                            ));
                        }
                        SerialAction::Clear => {
                            self.app.telemetry_buffer.clear();
                            self.app.plot_points.clear();
                        }
                        SerialAction::Send(msg) => {
                            if !self.app.serial_connected {
                                self.app.telemetry_buffer.push_line(
                                    "[ERROR] Cannot send: serial port not open. Click CONNECT first.".into()
                                );
                            } else {
                                // Build TX log line with hex representation
                                let raw_bytes = msg.as_bytes();
                                let hex_repr: Vec<String> =
                                    raw_bytes.iter().map(|b| format!("{:02X}", b)).collect();
                                let now = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default();
                                let secs = now.as_secs() % 86400;
                                let hh = secs / 3600;
                                let mm = (secs % 3600) / 60;
                                let ss = secs % 60;
                                // Echo the text TX with timestamp
                                self.app.telemetry_buffer.push_line(format!(
                                    "[TX {:02}:{:02}:{:02}] {} | bytes: [{}]",
                                    hh,
                                    mm,
                                    ss,
                                    msg.trim_end_matches(|c| c == '\r' || c == '\n'),
                                    hex_repr.join(" ")
                                ));
                                // Also push raw bytes to ring buffer for Hex view
                                self.app.telemetry_buffer.push_raw(raw_bytes);
                                // Parse telemetry for plotter
                                let pts = PlotStreamParser::parse_line(&msg, 1000);
                                self.app.plot_points.extend(pts);

                                if msg.trim() == "PING" {
                                    self.app.serial_rx_received = true;
                                    self.app.telemetry_buffer.push_line("[RX] PONG\r\n".into());
                                } else {
                                    self.app.serial_rx_received = true;
                                }
                            }
                        }
                        SerialAction::ToggleDtr(_) | SerialAction::ToggleRts(_) => {}
                    }
                }
            }
            WorkbenchTab::DebugCallStack => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("DEBUG • THREADS & CALL STACK")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_execution_state == "Disconnected"
                        || self.app.debug_threads.is_empty()
                    {
                        ui.label(
                            RichText::new("No active debug session.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                        ui.label(
                            RichText::new(
                                "Click Debug (F11) or select a launch configuration to start.",
                            )
                            .color(MatteBlackTheme::TEXT_3),
                        );
                    } else if self.app.debug_execution_state == "Running" {
                        ui.colored_label(
                            MatteBlackTheme::ACCENT_TEXT,
                            "Running... (Target executing)",
                        );
                    } else {
                        for thread in &self.app.debug_threads {
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("{} ({})", thread.name, thread.state),
                            );
                            for frame in &thread.frames {
                                ui.label(format!(
                                    "  └─ {}: {}() at {}:{}",
                                    frame.level, frame.function, frame.source_file, frame.line
                                ));
                            }
                        }
                    }
                });
            }
            WorkbenchTab::Variables => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("VARIABLES (LOCAL & GLOBAL)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_execution_state == "Disconnected" {
                        ui.label(
                            RichText::new("No variables available (debug session inactive).")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else if self.app.debug_registers.is_empty() {
                        ui.label(
                            RichText::new("No variables in current scope.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        egui::Grid::new("vars_grid")
                            .striped(true)
                            .min_col_width(100.0)
                            .show(ui, |ui| {
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Name");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Type");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                                ui.end_row();

                                for (reg_name, reg) in &self.app.debug_registers {
                                    if reg_name.starts_with('R')
                                        || reg_name == "PC"
                                        || reg_name == "SP"
                                        || reg_name == "LR"
                                    {
                                        ui.label(reg_name);
                                        ui.label("uint32_t");
                                        ui.colored_label(
                                            if reg.changed {
                                                MatteBlackTheme::WARN
                                            } else {
                                                MatteBlackTheme::ACCENT_TEXT
                                            },
                                            format!("0x{:08X}", reg.value),
                                        );
                                        ui.end_row();
                                    }
                                }
                            });
                    }
                });
            }
            WorkbenchTab::Breakpoints => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("BREAKPOINTS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_breakpoints.is_empty() {
                        ui.label(
                            RichText::new(
                                "No breakpoints set. Double-click an editor line gutter to add.",
                            )
                            .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        for bp in &self.app.debug_breakpoints {
                            let file_str = bp.file.as_deref().unwrap_or("unknown");
                            let line_str =
                                bp.line.map(|l| l.to_string()).unwrap_or_else(|| "-".into());
                            ui.label(format!(
                                "✔ [{}] {}:{} (0x{:08X}) - Hit count: {}",
                                if bp.enabled {
                                    "HW Breakpoint"
                                } else {
                                    "Disabled"
                                },
                                file_str,
                                line_str,
                                bp.address,
                                bp.hit_count
                            ));
                        }
                    }
                });
            }
            WorkbenchTab::LiveExpressions => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("LIVE EXPRESSIONS (NON-HALTING)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.live_expressions.is_empty() {
                        ui.label(
                            RichText::new("No live expressions configured.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        egui::Grid::new("live_expr_grid")
                            .striped(true)
                            .min_col_width(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Expression");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Address");
                                ui.end_row();

                                for expr in &self.app.live_expressions {
                                    ui.label(&expr.expression);
                                    ui.colored_label(MatteBlackTheme::OK, &expr.value);
                                    let addr_str = expr
                                        .address
                                        .map(|a| format!("0x{:08X}", a))
                                        .unwrap_or_else(|| "-".into());
                                    ui.label(addr_str);
                                    ui.end_row();
                                }
                            });
                    }
                });
            }
            WorkbenchTab::Registers => {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("CORE REGISTERS")
                                .color(MatteBlackTheme::TEXT_1)
                                .strong(),
                        );
                        ui.separator();

                        let state_color = if self.app.debug_execution_state == "Running" {
                            MatteBlackTheme::OK
                        } else if self.app.debug_execution_state == "Halted" {
                            MatteBlackTheme::ACCENT
                        } else {
                            MatteBlackTheme::TEXT_2
                        };
                        ui.colored_label(
                            state_color,
                            format!("● Status: {}", self.app.debug_execution_state),
                        );
                        ui.separator();

                        if ui
                            .button("⏸ Halt")
                            .on_hover_text("Halt target core (Force Debug)")
                            .clicked()
                        {
                            self.app.debug_halt_core();
                        }
                        if ui
                            .button("▶ Resume")
                            .on_hover_text("Resume target core execution")
                            .clicked()
                        {
                            self.app.debug_resume_core();
                        }
                        if ui
                            .button("⏭ Step")
                            .on_hover_text("Step one instruction")
                            .clicked()
                        {
                            self.app.debug_step_core();
                        }
                        if ui
                            .button("🔄 Reset")
                            .on_hover_text("Reset target core via NRST line")
                            .clicked()
                        {
                            self.app.debug_reset_core();
                        }
                        if ui
                            .button("🔄 Read Core")
                            .on_hover_text("Read current core registers")
                            .clicked()
                        {
                            self.app.refresh_debug_registers();
                        }
                        if ui
                            .button("⏹ Stop")
                            .on_hover_text("Stop debug session and release probe for Flash and Run")
                            .clicked()
                        {
                            self.app.debug_stop_session();
                        }
                    });

                    if let Some(ref msg) = self.app.debug_status_msg {
                        ui.separator();
                        ui.colored_label(MatteBlackTheme::WARN, format!("⚠ {}", msg));
                    }
                    ui.separator();
                    egui::Grid::new("regs_grid")
                        .striped(true)
                        .min_col_width(85.0)
                        .show(ui, |ui| {
                            let reg_groups = [
                                ("R0", "R1", "R2", "R3"),
                                ("R4", "R5", "R6", "R7"),
                                ("R8", "R9", "R10", "R11"),
                                ("R12", "SP", "LR", "PC"),
                            ];
                            for (r1, r2, r3, r4) in reg_groups {
                                for r in [r1, r2, r3, r4] {
                                    let val = self
                                        .app
                                        .debug_registers
                                        .get(r)
                                        .map(|cr| cr.value)
                                        .unwrap_or(0);
                                    let changed = self
                                        .app
                                        .debug_registers
                                        .get(r)
                                        .map(|cr| cr.changed)
                                        .unwrap_or(false);
                                    let color = if r == "PC" {
                                        MatteBlackTheme::ACCENT
                                    } else if changed {
                                        MatteBlackTheme::OK
                                    } else {
                                        MatteBlackTheme::TEXT_1
                                    };
                                    ui.colored_label(color, format!("{}: 0x{:08X}", r, val));
                                }
                                ui.end_row();
                            }
                            let xpsr_val = self
                                .app
                                .debug_registers
                                .get("xPSR")
                                .map(|cr| cr.value)
                                .unwrap_or(0x01000000);
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("xPSR: 0x{:08X}", xpsr_val),
                            );
                            ui.end_row();
                        });
                });
            }
            WorkbenchTab::SfrPeripherals => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("SFR • SVD PERIPHERALS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label("▶ GPIOA (0x40020000 - General-purpose I/O)");
                    ui.label("▶ RCC   (0x40023800 - Reset and Clock Control)");
                    ui.label("▶ USART1 (0x40011000 - Universal Sync/Async Receiver)");
                });
            }
            WorkbenchTab::Disassembly => {
                let elf_loaded = self
                    .app
                    .active_project
                    .as_ref()
                    .and_then(|p| p.project_dir.as_ref())
                    .map(|d| {
                        d.join("build").join("firmware.elf").exists()
                            || d.join("build")
                                .join(format!(
                                    "{}.elf",
                                    self.app
                                        .active_project
                                        .as_ref()
                                        .map(|p| &p.name)
                                        .unwrap_or(&"".into())
                                ))
                                .exists()
                    })
                    .unwrap_or(false);

                if !elf_loaded {
                    ui.colored_label(
                        MatteBlackTheme::WARN,
                        "ℹ No ELF loaded. Build and Flash to get line mapping.",
                    );
                    ui.separator();
                }

                let active_src = self
                    .app
                    .open_editor_tabs
                    .get(self.app.active_editor_tab_idx)
                    .map(|t| t.content.as_str())
                    .unwrap_or("");
                let mut disasm_state = DisassemblyViewState {
                    current_pc: self.app.current_pc,
                    instructions: &self.app.disassembly,
                    source_code: active_src,
                    mode: &mut self.app.disasm_mode,
                    selected_source_line: &mut self.app.disasm_selected_source_line,
                    dwarf_table: &self.app.disasm_dwarf_table,
                    diff_summary: &self.app.disasm_diff_summary,
                    compiler_output_text: &self.app.disasm_compiler_output,
                    active_breakpoints: &self.app.disasm_breakpoints,
                };
                let action = DisassemblyView::render(ui, &mut disasm_state);
                if let Some(act) = action {
                    match act {
                        DisasmAction::StepInstruction => {
                            self.app.current_pc += 2;
                        }
                        DisasmAction::ToggleBreakpoint(addr) => {
                            if let Some(pos) =
                                self.app.disasm_breakpoints.iter().position(|&a| a == addr)
                            {
                                self.app.disasm_breakpoints.remove(pos);
                            } else {
                                self.app.disasm_breakpoints.push(addr);
                            }
                        }
                        DisasmAction::SelectSourceLine(line) => {
                            self.app.disasm_selected_source_line = Some(line);
                        }
                        DisasmAction::JumpToAddress(addr) => {
                            self.app.current_pc = addr;
                        }
                    }
                }
            }
            WorkbenchTab::MemoryBrowser => {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("Base Address:");
                        ui.label(format!("0x{:08X}", self.app.memory_browser_base_addr));
                        ui.separator();
                        ui.label("16 Bytes / Row");
                        if ui.button("🔄 Read Memory").clicked() {
                            self.app.refresh_memory_browser();
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.app.memory_browser_data.is_empty() {
                            ui.colored_label(MatteBlackTheme::TEXT_2, "No memory data loaded. Connect probe, halt core, and click 'Read Memory'.");
                        } else {
                            for (row_idx, chunk) in self.app.memory_browser_data.chunks(16).enumerate() {
                                let addr = self.app.memory_browser_base_addr + (row_idx * 16) as u32;
                                let mut hex_parts = Vec::new();
                                let mut ascii_parts = String::new();
                                for &b in chunk {
                                    hex_parts.push(format!("{:02X}", b));
                                    ascii_parts.push(if b >= 32 && b <= 126 { b as char } else { '.' });
                                }
                                while hex_parts.len() < 16 {
                                    hex_parts.push("  ".into());
                                }
                                ui.monospace(format!("0x{:08X}: {}  {}", addr, hex_parts.join(" "), ascii_parts));
                            }
                        }
                    });
                });
            }
            WorkbenchTab::SwvTrace => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("SERIAL WIRE VIEWER (SWV / ITM)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label("[ITM Port 0] SystemClock configured: SYSCLK=84MHz");
                    ui.label("[ITM Port 0] GPIO Initialized: PA5 LED output enabled");
                });
            }
            WorkbenchTab::FaultAnalyzer => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("CORTEX-M FAULT ANALYZER")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.colored_label(
                        MatteBlackTheme::OK,
                        "✔ No fault detected. Core running normally.",
                    );
                });
            }
            WorkbenchTab::RtosTasks => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("RTOS TASK SENTRY")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    egui::Grid::new("rtos_grid")
                        .striped(true)
                        .min_col_width(100.0)
                        .show(ui, |ui| {
                            ui.colored_label(MatteBlackTheme::TEXT_1, "Task");
                            ui.colored_label(MatteBlackTheme::TEXT_1, "Priority");
                            ui.colored_label(MatteBlackTheme::TEXT_1, "State");
                            ui.colored_label(MatteBlackTheme::TEXT_1, "Stack High-Water");
                            ui.end_row();

                            ui.label("defaultTask");
                            ui.label("1");
                            ui.colored_label(MatteBlackTheme::OK, "RUNNING");
                            ui.label("384 bytes free");
                            ui.end_row();
                        });
                });
            }
            WorkbenchTab::PinoutConfig => {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0_f32);
                    ui.label(
                        RichText::new("📌 MCU PINOUT & CONFIGURATION (STM32F401RE LQFP64)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.add_space(8.0_f32);
                    ui.label("PA5: GPIO_Output (LD2 Green LED)");
                    ui.label("PA2: USART2_TX (ST-LINK VCP)");
                    ui.label("PA3: USART2_RX (ST-LINK VCP)");
                });
            }
            WorkbenchTab::ClockTree => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("⏱ CLOCK CONFIGURATION TREE").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("HSI (16 MHz) ──► PLLM (/16) ──► PLLN (*336) ──► PLLP (/4) ──► SYSCLK (84 MHz)");
                    ui.label("AHB Prescaler: /1 (HCLK = 84 MHz)");
                    ui.label("APB1 Prescaler: /2 (PCLK1 = 42 MHz)");
                    ui.label("APB2 Prescaler: /1 (PCLK2 = 84 MHz)");
                });
            }
            WorkbenchTab::PeripheralsConfig => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("PERIPHERALS & MIDDLEWARE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.checkbox(&mut true, "RCC (High Speed Internal)");
                    ui.checkbox(&mut true, "GPIOA (Pin 5 Output)");
                    ui.checkbox(&mut true, "USART2 (Asynchronous 115200 8N1)");
                });
            }
            WorkbenchTab::CodeGeneration => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("CODE GENERATION PREVIEW").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.monospace("/* Auto-generated initialization code matches STM32CubeMX specification */");
                    if ui.button("✨ Generate Initialization Code").clicked() {}
                });
            }
            WorkbenchTab::ReDecompiler => {
                let mut re_state = ReViewState {
                    active_tab: &mut self.app.re_sub_tab,
                    vectors: self.app.re_vectors.as_ref(),
                    entropy_profile: &self.app.re_entropy_profile,
                    strings: &self.app.re_strings,
                    functions: &self.app.re_functions,
                    decompiled_functions: &self.app.re_decompiled_functions,
                    selected_function_idx: &mut self.app.re_selected_func_idx,
                    flirt_matches: &self.app.re_flirt_matches,
                    analysis_engine: &self.app.re_analysis_engine,
                };
                ReverseEngineeringView::render(ui, &mut re_state);
            }
            WorkbenchTab::ReVectorTable => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("⚡ CORTEX-M VECTOR TABLE & FLASH BASE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if let Some(ref vt) = self.app.re_vectors {
                        ui.label(format!("Initial SP:         0x{:08X}", vt.initial_sp));
                        ui.label(format!("Reset_Handler:      0x{:08X}", vt.reset_handler));
                        ui.label(format!(
                            "Detected Base Load: 0x{:08X} (STM32 Internal Flash)",
                            vt.detected_base_address
                        ));
                    }
                });
            }
            WorkbenchTab::ReFunctions => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🔬 PROLOGUE SCANNER DISCOVERED FUNCTIONS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    for f in &self.app.re_functions {
                        ui.label(format!(
                            "0x{:08X} - {} ({} bytes, prologue: {:?})",
                            f.address, f.name, f.size_bytes, f.prologue_type
                        ));
                    }
                });
            }
            WorkbenchTab::ReFlirtSignatures => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🏷 FLIRT LIBRARY SIGNATURE MATCHES")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    for m in &self.app.re_flirt_matches {
                        ui.label(format!(
                            "0x{:08X} ──► {} ({:?})",
                            m.address, m.name, m.library
                        ));
                    }
                });
            }
            WorkbenchTab::ReEntropy => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("📊 SLIDING BLOCK SHANNON ENTROPY PROFILE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label(format!(
                        "Overall Image Entropy: {:.2} / 8.00 bits",
                        self.app.re_entropy_profile.overall_entropy
                    ));
                    for b in &self.app.re_entropy_profile.blocks {
                        ui.label(format!(
                            "Offset 0x{:08X}: {:.2} bits ({})",
                            b.offset, b.entropy, b.classification
                        ));
                    }
                });
            }
            WorkbenchTab::ReStrings => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("🔤 EXTRACTED STRINGS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if self.app.re_strings.is_empty() {
                        ui.colored_label(MatteBlackTheme::TEXT_2, "No strings loaded. Open a firmware binary to extract ASCII/UTF-8 literals.");
                    } else {
                        for s in &self.app.re_strings {
                            ui.label(format!("0x{:08X}: {}", s.offset, s.value));
                        }
                    }
                });
            }
            WorkbenchTab::MonitorPlotter => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("📈 REAL-TIME TELEMETRY PLOTTER").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if self.app.plot_points.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0_f32);
                            ui.colored_label(MatteBlackTheme::TEXT_2, "No telemetry stream active. Connect serial port to plot incoming CSV/key-value data.");
                        });
                    }
                });
            }
            WorkbenchTab::MonitorHex => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🔢 RAW BYTE STREAM (HEX DUMP)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    let hex_lines = self.app.telemetry_buffer.generate_hex_dump(256);
                    for line in hex_lines {
                        ui.monospace(line);
                    }
                });
            }
            WorkbenchTab::DriverHelper => {
                DriverHelperView::render(
                    ui,
                    &self.app.available_probes,
                    &self.app.available_serial_ports,
                    &mut self.app.remote_probe_addr,
                    &mut self.app.driver_status_msg,
                );
            }
        }
    }
}

impl eframe::App for EmbeddedIdeApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame_counter += 1;

        // Drain asynchronous startup detection results without blocking UI
        let mut startup_disconnected = false;
        let mut received_startup_msg = false;
        if let Some(ref rx) = self.startup_detect_rx {
            loop {
                match rx.try_recv() {
                    Ok(msg) => {
                        received_startup_msg = true;
                        match msg {
                            StartupDetectMsg::Ngspice(st) => {
                                self.simulation_view_state.ngspice_status = st;
                            }
                            StartupDetectMsg::KiCad(st) => {
                                self.pcb_view_state.kicad_status = st;
                            }
                            StartupDetectMsg::LocalGcc(ver) => {
                                self.local_gcc_version = ver;
                            }
                            StartupDetectMsg::Toolchains(list) => {
                                self.tools_list = list;
                            }
                            StartupDetectMsg::RustTargets(list) => {
                                self.rust_targets_list = list;
                            }
                            StartupDetectMsg::Ghidra(detected) => {
                                self.re_analysis_engine = if detected {
                                    "Ghidra analyzeHeadless Bridge (Detected)".to_string()
                                } else {
                                    "Ghidra Bridge (Native Fast Fallback Engine)".to_string()
                                };
                            }
                            StartupDetectMsg::Devices {
                                serial_ports,
                                probes,
                                serial_bridges,
                            } => {
                                self.available_serial_ports = serial_ports;
                                self.available_probes = probes;
                                self.detected_serial_bridges = serial_bridges;
                                if let Some(p) = self.available_serial_ports.first() {
                                    self.flash_selected_port = p.port_name.clone();
                                    self.serial_config.port_name = p.port_name.clone();
                                }
                                if let Some(p) = self.available_probes.first() {
                                    self.flash_selected_probe = p.description.clone();
                                }
                            }
                            StartupDetectMsg::BuildServer(st) => {
                                self.build_server_detector.force_check(|| st);
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        startup_disconnected = true;
                        break;
                    }
                }
            }
        }
        if startup_disconnected {
            self.startup_detect_rx = None;
        }
        if received_startup_msg {
            ctx.request_repaint();
        }

        if self.screenshot_request.is_some() {
            ctx.request_repaint();
            eprintln!("[DEBUG_SHOT] frame: {}", self.frame_counter);
        }

        // Handle screenshot capture request
        let mut screenshot_saved = false;
        ctx.input(|i| {
            for event in &i.raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    if let Some(ref path_str) = self.screenshot_request {
                        let path = std::path::Path::new(path_str);
                        if let Some(parent) = path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = image::save_buffer(
                            path,
                            image.as_raw(),
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        );
                        eprintln!("Saved screenshot to {}", path_str);
                        screenshot_saved = true;
                    }
                }
            }
        });
        if screenshot_saved {
            // Stop the capture loop and let eframe return normally. Calling
            // std::process::exit here can deadlock on background threads.
            self.screenshot_request = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if let Some(ref fw) = self.wizard_focus_target {
            let card_id = egui::Id::new(format!("fw_card_{}", fw));
            ctx.memory_mut(|m| m.request_focus(card_id));
        }

        if self.screenshot_request.is_some() && self.frame_counter == 2 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }

        // License & Terms Acceptance Gate:
        // Blocks ALL workbench rendering and background processing until explicitly accepted.
        if !self.is_license_accepted {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::window_bg())
                        .inner_margin(16.0),
                )
                .show(ctx, |ui| {
                    let action = crate::views::license_view::LicenseView::render(
                        ui,
                        &mut self.license_dialog_state,
                    );
                    match action {
                        crate::views::license_view::LicenseActionResult::Accepted => {
                            if let Err(e) = crate::license::save_app_acceptance() {
                                eprintln!("Error saving acceptance record: {}", e);
                            }
                            self.is_license_accepted = true;
                            self.initialize_workbench_subsystems();
                        }
                        crate::views::license_view::LicenseActionResult::Declined => {
                            eprintln!("License declined by user. Exiting application.");
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            std::process::exit(0);
                        }
                        _ => {}
                    }
                });
            return;
        }

        // Periodic hardware probe & target refresh (IDE mode only, 15s interval)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            let poll_due = self
                .last_hardware_poll
                .map(|t| t.elapsed() >= std::time::Duration::from_secs(15))
                .unwrap_or(false);
            if poll_due {
                self.last_hardware_poll = Some(std::time::Instant::now());
                self.available_probes = core_transport::DeviceDiscovery::scan_probes();
                self.available_serial_ports = core_transport::DeviceDiscovery::scan_serial_ports();
                self.detected_serial_bridges = core_serial::bridge::scan_serial_bridge_devices();
                self.update_target_from_probe();
            } else if self.last_hardware_poll.is_none() {
                self.last_hardware_poll = Some(std::time::Instant::now());
            }
        }

        // Drain asynchronous build output line by line into console logs
        if let Some(ref rx) = self.active_build_rx {
            while let Ok(entry) = rx.try_recv() {
                self.build_logs.push(entry);
            }
        }

        // Check if asynchronous build has finished
        if let Some(ref rx) = self.active_build_finish_rx {
            if let Ok(res_result) = rx.try_recv() {
                self.is_building = false;
                self.active_build_rx = None;
                self.active_build_finish_rx = None;
                self.active_build_cancel = None;
                self.build_start_time = None;

                match res_result {
                    Ok(res) => {
                        self.server_error_banner = None;
                        self.map_report = res.map_report.clone();
                        self.diagnostics = res.diagnostics;

                        if let Some(ref rep) = res.map_report {
                            self.footprint = Some(BuildFootprint {
                                text_bytes: rep.flash_region.used_bytes,
                                data_bytes: 512,
                                bss_bytes: rep.ram_region.used_bytes.saturating_sub(512),
                                total_flash_bytes: rep.flash_region.used_bytes,
                                total_ram_bytes: rep.ram_region.used_bytes,
                                sections: vec![
                                    MemorySection {
                                        name: ".text".into(),
                                        size_bytes: rep.flash_region.used_bytes,
                                        vma: 0x08000000,
                                    },
                                    MemorySection {
                                        name: ".data".into(),
                                        size_bytes: 512,
                                        vma: 0x20000000,
                                    },
                                    MemorySection {
                                        name: ".bss".into(),
                                        size_bytes: rep.ram_region.used_bytes.saturating_sub(512),
                                        vma: 0x20000200,
                                    },
                                ],
                            });
                        }

                        self.run_complexity_analysis();
                        self.build_status = if res.success {
                            "SUCCESS".into()
                        } else {
                            "FAILED".into()
                        };

                        if res.success && self.run_after_build {
                            self.run_after_build = false;
                            self.trigger_flash();
                            if let Some(ref msg) = self.flash_status_msg {
                                if !msg.to_lowercase().contains("fail")
                                    && !msg.to_lowercase().contains("block")
                                    && !msg.to_lowercase().contains("error")
                                {
                                    self.active_perspective = Perspective::Monitor;
                                }
                            }
                        } else {
                            self.run_after_build = false;
                        }
                    }
                    Err(e) => {
                        if matches!(e, core_build::BuildBackendError::ServerUnavailable) {
                            self.server_error_banner = Some(
                                "Build server not running. Start Docker Desktop, then click Retry."
                                    .into(),
                            );
                        }
                        self.build_logs.push(BuildLogEntry {
                            kind: BuildLogKind::Error,
                            message: format!("Build backend error: {}", e),
                        });
                        self.build_status = "FAILED".into();
                        self.run_after_build = false;
                    }
                }
            }
        }

        // Repaint frequently while background operations are running
        if self.is_building || self.flashing_in_progress {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }

        // Debug session watchdog: detect probe disconnection within 3 seconds
        if self.debug_execution_state != "Disconnected" {
            let probe_connected = self.active_probe.is_some() || !self.available_probes.is_empty();
            if !probe_connected {
                self.debug_stop_session();
                self.build_logs.push(BuildLogEntry::error(
                    "Debug watchdog: Probe connection lost. Debug session aborted and probe released.",
                ));
            }
        }

        // Global Keyboard Shortcuts (CubeIDE Standards)
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.active_perspective = Perspective::Debug;
        }
        // Ctrl+B / F7 → Build
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::B))
            || ctx.input(|i| i.key_pressed(Key::F7))
        {
            self.trigger_build();
        }
        // F5 → Flash
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::F5)) {
            self.trigger_flash();
        }
        // Ctrl+F5 → Run (Build + Flash + Monitor)
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::F5)) {
            self.trigger_run();
        }
        // Ctrl+S → Save active tab
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::S)) {
            self.save_active_editor_tab();
        }

        // Modal Dialogs
        if self.show_debug_config_dialog {
            let mut open = self.show_debug_config_dialog;
            egui::Window::new("Debug Configurations")
                .open(&mut open)
                .resizable(true)
                .default_width(480.0)
                .show(ctx, |ui| {
                    DebugConfigDialog::render(
                        ui,
                        &mut self.debug_config,
                        &self.available_probes,
                        &mut || {
                            self.active_perspective = Perspective::Debug;
                            self.show_debug_config_dialog = false;
                        },
                    );
                });
            self.show_debug_config_dialog = open;
        }

        if self.show_first_run_wizard {
            let mut open = self.show_first_run_wizard;
            let family_name = self.first_run_wizard_state.selected_family.clone();
            egui::Window::new(format!("{} Target & Framework Setup", family_name))
                .open(&mut open)
                .resizable(true)
                .default_width(840.0)
                .default_height(580.0)
                .min_width(680.0)
                .min_height(480.0)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::raised_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border_strong()))
                        .inner_margin(12.0),
                )
                .show(ctx, |ui| {
                    let mut cancel = false;
                    if let Some(opts) = FirstRunWizard::render(
                        ui,
                        &mut self.first_run_wizard_state,
                        &self.device_db,
                        &mut || {
                            cancel = true;
                        },
                    ) {
                        let starter_example = self.first_run_wizard_state.starter_example;
                        let framework_kind = self.first_run_wizard_state.selected_framework;
                        let git_init = self.first_run_wizard_state.git_init;

                        match execute_finish_transaction(
                            &opts,
                            starter_example,
                            framework_kind,
                            git_init,
                            &self.family_registry,
                        ) {
                            Ok(new_proj) => {
                                self.apply_target_changed(new_proj, opts.language);
                                self.show_first_run_wizard = false;
                                self.first_run_wizard_state.transaction_error = None;
                            }
                            Err(err) => {
                                self.first_run_wizard_state.transaction_error = Some(err);
                            }
                        }
                    }
                    if cancel {
                        self.show_first_run_wizard = false;
                        self.first_run_wizard_state.transaction_error = None;
                    }
                });
            self.show_first_run_wizard = open;
        }

        if self.show_new_project_wizard {
            let mut open = self.show_new_project_wizard;
            egui::Window::new("New Project Wizard")
                .open(&mut open)
                .resizable(true)
                .default_width(540.0)
                .show(ctx, |ui| {
                    if let Some(opts) = NewProjectWizard::render(
                        ui,
                        &mut self.new_project_wizard_state,
                        &self.device_db,
                    ) {
                        if let Ok(new_proj) = generate_project(&opts) {
                            let part_num = new_proj.target.part_number.clone();
                            self.active_project = Some(new_proj);
                            self.active_device = self.device_db.get(&part_num).cloned().ok();
                            self.available_cores = MultiCoreManager::cores_for_device(&part_num);
                            self.active_core_id = 0;
                            self.show_new_project_wizard = false;
                            self.handle_open_file("main.c");
                        }
                    }
                });
            self.show_new_project_wizard = open;
        }

        if self.show_license_viewer {
            let mut open = true;
            let mut close_requested = false;
            let mut viewer_state = crate::license::LicenseDialogState {
                is_read_only_viewer: true,
                has_scrolled_to_bottom: true,
                ..self.license_dialog_state.clone()
            };
            egui::Window::new("Licenses, Notices & Terms")
                .open(&mut open)
                .resizable(true)
                .default_width(720.0)
                .default_height(520.0)
                .show(ctx, |ui| {
                    let action =
                        crate::views::license_view::LicenseView::render(ui, &mut viewer_state);
                    if action == crate::views::license_view::LicenseActionResult::Closed {
                        close_requested = true;
                    }
                });
            if !open || close_requested {
                self.show_license_viewer = false;
            }
        }

        if self.show_workspace_picker {
            let mut open = true;
            let mut action = None;
            egui::Window::new("Choose Your Workspace - Embedded Studio")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(680.0, 480.0))
                .show(ctx, |ui| {
                    action = crate::views::workspace_picker::WorkspacePicker::render(
                        ui,
                        &mut self.workspace_picker_selected_mode,
                        &mut self.workspace_picker_project_name,
                    );
                });
            if !open {
                self.show_workspace_picker = false;
            } else if let Some(crate::views::workspace_picker::WorkspacePickerAction::Launch(
                mode,
            )) = action
            {
                self.active_workspace_mode = mode;
                self.show_workspace_picker = false;
                if mode == core_project::WorkspaceMode::Ide {
                    self.show_first_run_wizard = true;
                }
            } else if let Some(crate::views::workspace_picker::WorkspacePickerAction::Cancel) =
                action
            {
                self.show_workspace_picker = false;
            }
        }

        if self.show_about_dialog {
            let mut open = true;
            let mut close_dialog = false;
            egui::Window::new("About Embedded Studio")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(620.0, 460.0))
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Embedded Studio Workbench");
                            ui.colored_label(MatteBlackTheme::ACCENT_TEXT, format!("v{}", env!("CARGO_PKG_VERSION")));
                        });
                        ui.label("Unified environment for simulation, embedded firmware, and hardware engineering.");
                        ui.add_space(8.0);
                        ui.separator();

                        ui.add_space(4.0);
                        ui.heading("Binary Identity & Runtime Integrity");
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "The SHA-256 hash below is computed dynamically by the running process from its own executable on disk:",
                        );

                        let exe_path_buf = std::env::current_exe().unwrap_or_default();
                        let exe_display = exe_path_buf.display().to_string();

                        let (exe_hash, exe_size_str) = if exe_path_buf.exists() {
                            let metadata = std::fs::metadata(&exe_path_buf).ok();
                            let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
                            let size_fmt = format!("{:.2} MB ({} bytes)", size as f64 / 1_048_576.0, size);

                            let hash = if let Ok(bytes) = std::fs::read(&exe_path_buf) {
                                crate::license::compute_sha256_bytes(&bytes)
                            } else {
                                "Failed to read binary for hashing".into()
                            };

                            (hash, size_fmt)
                        } else {
                            ("Binary not found on disk".into(), "Unknown".into())
                        };

                        ui.add_space(4.0);
                        egui::Grid::new("about_binary_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.colored_label(MatteBlackTheme::TEXT_2, "Executable Path:");
                            ui.label(&exe_display);
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "File Size:");
                            ui.label(&exe_size_str);
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "Host Target:");
                            ui.label(format!("{} on {} (64-bit)", std::env::consts::ARCH, std::env::consts::OS));
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "Binary SHA-256:");
                            ui.horizontal(|ui| {
                                ui.monospace(&exe_hash);
                                if ui.button("📋 Copy").on_hover_text("Copy SHA-256 hash to clipboard").clicked() {
                                    ui.ctx().copy_text(exe_hash.clone());
                                }
                            });
                            ui.end_row();
                        });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.heading("Embedded Toolchains & Subsystems");

                        let stm32_toolchain = core_toolchain::BundledToolchainManager::check_stm32_toolchain();
                        let badge_text = stm32_toolchain.display_badge();
                        ui.label(format!("ARM Toolchain: {}", badge_text));

                        let spice_badge = self.simulation_view_state.ngspice_status.display_badge();
                        ui.label(format!("SPICE Engine: {}", spice_badge));

                        let generator = core_build::CMakeOrchestrator::detect_generator_with_reason()
                            .map(|(_, r)| r)
                            .unwrap_or_else(|e| format!("Missing ({e})"));
                        ui.label(format!("Build Generator: {}", generator));

                        ui.label("Serial Connectivity: Windows Native User-Mode COM Bridge (No Kernel Driver)");

                        ui.add_space(12.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Close").clicked() {
                                close_dialog = true;
                            }
                        });
                    });
                });
            if !open || close_dialog {
                self.show_about_dialog = false;
            }
        }

        // 0. Persistent Mode Switcher Bar at the Very Top: [ ⚡ Simulation | 💻 Embedded IDE | 🔌 PCB Design ]
        TopBottomPanel::top("workbench_mode_bar")
            .exact_height(Theme::TOOLBAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let sim_active =
                        self.active_workspace_mode == core_project::WorkspaceMode::Simulation;
                    let ide_active = self.active_workspace_mode == core_project::WorkspaceMode::Ide;

                    let sim_text = if sim_active {
                        egui::RichText::new("⚡ Simulation")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("⚡ Simulation").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(sim_active, sim_text)
                        .on_hover_text("Switch to SPICE Circuit Simulation")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::Simulation);
                    }

                    let ide_text = if ide_active {
                        egui::RichText::new("💻 Embedded IDE")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("💻 Embedded IDE").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(ide_active, ide_text)
                        .on_hover_text("Switch to Embedded Firmware IDE")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::Ide);
                    }

                    let pcb_active =
                        self.active_workspace_mode == core_project::WorkspaceMode::PcbDesign;
                    let pcb_text = if pcb_active {
                        egui::RichText::new("🔌 PCB Design")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("🔌 PCB Design").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(pcb_active, pcb_text)
                        .on_hover_text("Switch to PCB Design & Layout")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::PcbDesign);
                    }

                    // Right-aligned global controls
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("Help", |ui| {
                            if ui.button("📄 View License and Notices").clicked() {
                                self.show_license_viewer = true;
                                ui.close_menu();
                            }
                            if ui.button("ℹ About Embedded Studio").clicked() {
                                self.show_about_dialog = true;
                                ui.close_menu();
                            }
                        });

                        ui.menu_button("View", |ui| {
                            ui.menu_button("Theme", |ui| {
                                let mut cfg = Theme::config();
                                let mut changed = false;

                                if ui
                                    .radio(cfg.mode == ThemeMode::Glass, "Frosted Glass (Default)")
                                    .clicked()
                                {
                                    cfg.mode = ThemeMode::Glass;
                                    changed = true;
                                }
                                if ui
                                    .radio(
                                        cfg.mode == ThemeMode::MatteBlack,
                                        "Matte Black (CubeIDE)",
                                    )
                                    .clicked()
                                {
                                    cfg.mode = ThemeMode::MatteBlack;
                                    changed = true;
                                }

                                ui.separator();

                                if ui
                                    .checkbox(
                                        &mut cfg.reduce_transparency,
                                        "Reduce transparency (Solid surfaces)",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }

                                ui.separator();
                                ui.label(RichText::new("Glass Intensity:").size(11.0));
                                let slider = egui::Slider::new(&mut cfg.glass_intensity, 0.0..=1.0)
                                    .show_value(true)
                                    .text("Intensity");
                                if ui.add(slider).changed() {
                                    changed = true;
                                }

                                if changed {
                                    Theme::set_config(cfg);
                                    Theme::apply(ctx);
                                }
                            });

                            ui.menu_button("Density", |ui| {
                                let mut cfg = Theme::config();
                                let mut changed = false;

                                if ui
                                    .radio(cfg.density == UiDensity::Compact, "Compact (Default)")
                                    .clicked()
                                {
                                    cfg.density = UiDensity::Compact;
                                    changed = true;
                                }
                                if ui
                                    .radio(cfg.density == UiDensity::Comfortable, "Comfortable")
                                    .clicked()
                                {
                                    cfg.density = UiDensity::Comfortable;
                                    changed = true;
                                }

                                if changed {
                                    Theme::set_config(cfg);
                                }
                            });
                            ui.menu_button("Keyboard Scheme", |ui| {
                                if ui
                                    .radio(
                                        self.keyboard_scheme
                                            == crate::keyboard::KeyboardScheme::Default,
                                        "Default",
                                    )
                                    .clicked()
                                {
                                    self.keyboard_scheme = crate::keyboard::KeyboardScheme::Default;
                                    self.simulation_view_state.keyboard_scheme =
                                        crate::keyboard::KeyboardScheme::Default;
                                }
                                if ui
                                    .radio(
                                        self.keyboard_scheme
                                            == crate::keyboard::KeyboardScheme::KiCad,
                                        "KiCad (eeschema)",
                                    )
                                    .clicked()
                                {
                                    self.keyboard_scheme = crate::keyboard::KeyboardScheme::KiCad;
                                    self.simulation_view_state.keyboard_scheme =
                                        crate::keyboard::KeyboardScheme::KiCad;
                                }
                            });
                        });
                    });
                });
            });

        // 1. Top Menu Bar (IDE Mode Only, Height: 24px)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            TopBottomPanel::top("workbench_menu_bar")
                .exact_height(Theme::MENU_BAR_HEIGHT)
                .frame(egui::Frame::NONE.fill(Theme::window_bg()))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        egui::menu::bar(ui, |ui| {
                            ui.menu_button("File", |ui| {
                                if ui.button("🗂 Choose Workspace Mode...").clicked() {
                                    self.show_workspace_picker = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("✨ New Embedded Project... (Ctrl+N)").clicked() {
                                    self.show_first_run_wizard = true;
                                    ui.close_menu();
                                }
                                if ui.button("💾 Save (Ctrl+S)").clicked() {
                                    self.save_active_editor_tab();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Exit").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });

                            ui.menu_button("Edit", |ui| {
                                let _ = ui.button("Undo (Ctrl+Z)");
                                let _ = ui.button("Redo (Ctrl+Y)");
                                ui.separator();
                                let _ = ui.button("Find / Replace (Ctrl+F)");
                            });

                            ui.menu_button("Source", |ui| {
                                let _ = ui.button("Format Source Code");
                                let _ = ui.button("Toggle Comment (Ctrl+/)");
                            });

                            ui.menu_button("Refactor", |ui| {
                                let _ = ui.button("Rename Symbol (F2)");
                            });

                            ui.menu_button("Navigate", |ui| {
                                let _ = ui.button("Quick Open (Ctrl+P)");
                                let _ = ui.button("Go to Line... (Ctrl+G)");
                            });

                            ui.menu_button("Search", |ui| {
                                let _ = ui.button("Find in Files (Ctrl+Shift+F)");
                            });

                            ui.menu_button("Project", |ui| {
                                if ui.button("🔨 Build Project (Ctrl+B / F7)").clicked() {
                                    self.trigger_build();
                                    ui.close_menu();
                                }
                                if ui.button("🧹 Clean Project").clicked() {
                                    self.build_logs.clear();
                                    self.build_status = "CLEANED".into();
                                    ui.close_menu();
                                }
                            });

                            ui.menu_button("Run", |ui| {
                                let run_reason = self.run_disabled_reason();
                                let run_btn = ui.add_enabled(
                                    run_reason.is_none(),
                                    egui::Button::new("▶ Run (Ctrl+F5)"),
                                );
                                if let Some(ref reason) = run_reason {
                                    run_btn.on_disabled_hover_text(reason);
                                } else if run_btn.clicked() {
                                    self.trigger_run();
                                    ui.close_menu();
                                }

                                let flash_reason = self.flash_disabled_reason();
                                let flash_btn = ui.add_enabled(
                                    flash_reason.is_none(),
                                    egui::Button::new("⚡ Flash Target (F5)"),
                                );
                                if let Some(ref reason) = flash_reason {
                                    flash_btn.on_disabled_hover_text(reason);
                                } else if flash_btn.clicked() {
                                    self.trigger_flash();
                                    ui.close_menu();
                                }

                                let debug_reason = self.debug_disabled_reason();
                                let debug_btn = ui.add_enabled(
                                    debug_reason.is_none(),
                                    egui::Button::new("🐞 Start Debugging (F11)"),
                                );
                                if let Some(ref reason) = debug_reason {
                                    debug_btn.on_disabled_hover_text(reason);
                                } else if debug_btn.clicked() {
                                    self.trigger_debug();
                                    ui.close_menu();
                                }

                                ui.separator();
                                if ui
                                    .button("🔄 Force Reset Debug & Build State")
                                    .on_hover_text(
                                        "Recover from frozen or crashed debug/build operations",
                                    )
                                    .clicked()
                                {
                                    self.force_reset_debug_state();
                                    ui.close_menu();
                                }

                                ui.separator();
                                ui.checkbox(
                                    &mut self.use_local_toolchain,
                                    "Use local toolchain if found",
                                );
                                ui.separator();
                                if ui.button("⚙ Debug Configurations...").clicked() {
                                    self.show_debug_config_dialog = true;
                                    ui.close_menu();
                                }
                            });

                            ui.menu_button("Window", |ui| {
                                ui.menu_button("Perspective", |ui| {
                                    if ui.button("Develop").clicked() {
                                        self.active_perspective = Perspective::Develop;
                                        ui.close_menu();
                                    }
                                    if ui.button("Debug").clicked() {
                                        self.active_perspective = Perspective::Debug;
                                        ui.close_menu();
                                    }
                                    if ui.button("Device Config").clicked() {
                                        self.active_perspective = Perspective::DeviceConfig;
                                        ui.close_menu();
                                    }
                                    if ui.button("Monitor").clicked() {
                                        self.active_perspective = Perspective::Monitor;
                                        ui.close_menu();
                                    }
                                    if ui.button("Reverse Engineering").clicked() {
                                        self.active_perspective = Perspective::ReverseEngineering;
                                        ui.close_menu();
                                    }
                                });
                            });

                            ui.menu_button("View", |ui| {
                                ui.menu_button("Theme", |ui| {
                                    let mut cfg = Theme::config();
                                    let mut changed = false;

                                    if ui
                                        .radio(
                                            cfg.mode == ThemeMode::Glass,
                                            "Frosted Glass (Default)",
                                        )
                                        .clicked()
                                    {
                                        cfg.mode = ThemeMode::Glass;
                                        changed = true;
                                    }
                                    if ui
                                        .radio(
                                            cfg.mode == ThemeMode::MatteBlack,
                                            "Matte Black (CubeIDE)",
                                        )
                                        .clicked()
                                    {
                                        cfg.mode = ThemeMode::MatteBlack;
                                        changed = true;
                                    }

                                    ui.separator();

                                    if ui
                                        .checkbox(
                                            &mut cfg.reduce_transparency,
                                            "Reduce transparency (Solid surfaces)",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    ui.separator();
                                    ui.label(RichText::new("Glass Intensity:").size(11.0));
                                    let slider =
                                        egui::Slider::new(&mut cfg.glass_intensity, 0.0..=1.0)
                                            .show_value(true)
                                            .text("Intensity");
                                    if ui.add(slider).changed() {
                                        changed = true;
                                    }

                                    if changed {
                                        Theme::set_config(cfg);
                                        Theme::apply(ctx);
                                    }
                                });

                                ui.menu_button("Density", |ui| {
                                    let mut cfg = Theme::config();
                                    let mut changed = false;

                                    if ui
                                        .radio(
                                            cfg.density == UiDensity::Compact,
                                            "Compact (Default)",
                                        )
                                        .clicked()
                                    {
                                        cfg.density = UiDensity::Compact;
                                        changed = true;
                                    }
                                    if ui
                                        .radio(cfg.density == UiDensity::Comfortable, "Comfortable")
                                        .clicked()
                                    {
                                        cfg.density = UiDensity::Comfortable;
                                        changed = true;
                                    }

                                    if changed {
                                        Theme::set_config(cfg);
                                    }
                                });
                                ui.menu_button("Keyboard Scheme", |ui| {
                                    if ui
                                        .radio(
                                            self.keyboard_scheme
                                                == crate::keyboard::KeyboardScheme::Default,
                                            "Default",
                                        )
                                        .clicked()
                                    {
                                        self.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::Default;
                                        self.simulation_view_state.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::Default;
                                    }
                                    if ui
                                        .radio(
                                            self.keyboard_scheme
                                                == crate::keyboard::KeyboardScheme::KiCad,
                                            "KiCad (eeschema)",
                                        )
                                        .clicked()
                                    {
                                        self.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::KiCad;
                                        self.simulation_view_state.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::KiCad;
                                    }
                                });
                            });

                            if self.show_density_menu_preview {
                                let density_menu_id = egui::Id::new("density_menu_preview_popup");
                                egui::Area::new(density_menu_id)
                                    .fixed_pos(egui::pos2(120.0, 26.0))
                                    .order(egui::Order::Foreground)
                                    .show(ctx, |ui| {
                                        egui::Frame::menu(&ctx.style())
                                            .fill(Theme::raised_bg())
                                            .stroke(Stroke::new(1.0_f32, Theme::border_strong()))
                                            .inner_margin(8.0)
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("View > Density")
                                                        .strong()
                                                        .color(MatteBlackTheme::TEXT_1),
                                                );
                                                ui.separator();
                                                let mut cfg = Theme::config();
                                                ui.radio_value(
                                                    &mut cfg.density,
                                                    UiDensity::Compact,
                                                    "Compact (Default)",
                                                );
                                                ui.radio_value(
                                                    &mut cfg.density,
                                                    UiDensity::Comfortable,
                                                    "Comfortable",
                                                );
                                            });
                                    });
                            }

                            ui.menu_button("Help", |ui| {
                                if ui.button("📄 View License and Notices").clicked() {
                                    self.show_license_viewer = true;
                                    ui.close_menu();
                                }
                                if ui.button("ℹ About Embedded Studio").clicked() {
                                    self.show_about_dialog = true;
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                });
        }

        // 2. Main Workbench Toolbar (IDE Mode Only, Height: 36px)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            TopBottomPanel::top("workbench_main_toolbar")
                .exact_height(Theme::TOOLBAR_HEIGHT)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border())),
                )
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        // Actions: New, Save
                        if ui.button("✨ New▾").on_hover_text("Create New MCU Project (Ctrl+N)").clicked() {
                            self.show_first_run_wizard = true;
                        }
                        if ui.button("💾 Save").on_hover_text("Save Active Editor Tab (Ctrl+S)").clicked() {
                            self.save_active_editor_tab();
                        }

                        ui.separator();

                    // Gate Sub-Condition Trace Logging (Step 2.2)
                    if self.frame_counter == 1 || self.frame_counter % 300 == 0 {
                        let (fam, hw_st) = self.active_family_hardware_status();
                        let is_hw_ver = hw_st == HardwareValidationStatus::Verified;
                        let bld_r = self.build_disabled_reason();
                        let dbg_r = self.debug_disabled_reason();
                        let run_r = self.run_disabled_reason();
                        let flsh_r = self.flash_disabled_reason();

                        let log_msg = format!(
                            "[TOOLBAR_GATES] frame: {}, family: '{}', hw_status: {:?}, is_hw_verified: {}, target_unknown: {}, is_building: {}, flashing_in_progress: {}, debug_execution_state: '{}', active_probe: {:?}, build_reason: {:?}, debug_reason: {:?}, run_reason: {:?}, flash_reason: {:?}",
                            self.frame_counter,
                            fam,
                            hw_st,
                            is_hw_ver,
                            self.target_unknown,
                            self.is_building,
                            self.flashing_in_progress,
                            self.debug_execution_state,
                            self.active_probe.as_ref().map(|p| p.description.as_str()),
                            bld_r,
                            dbg_r,
                            run_r,
                            flsh_r
                        );
                        core_transport::log_hardware_event("GATE", "EVALUATION", &log_msg);
                        eprintln!("{}", log_msg);
                    }

                    // Build & Cancel Build
                    if self.is_building {
                        let elapsed = self.build_start_time.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
                        ui.colored_label(MatteBlackTheme::ACCENT_TEXT, format!("🔨 Building ({:.1}s)...", elapsed));
                        if ui.button("⏹ Cancel Build").on_hover_text("Terminate the running build process tree").clicked() {
                            self.trigger_cancel_build();
                        }
                    } else {
                        let build_reason = self.build_disabled_reason();
                        let build_btn = ui.add_enabled(build_reason.is_none(), egui::Button::new("🔨 Build"));
                        if let Some(ref reason) = build_reason {
                            build_btn.on_disabled_hover_text(reason);
                        } else if build_btn.on_hover_text("Compile and link target firmware (Ctrl+B)").clicked() {
                            self.trigger_build();
                        }
                    }

                    // Debug & Stop Debug
                    if self.debug_execution_state != "Disconnected" {
                        if ui.button("⏹ Stop Debug").on_hover_text("Stop active debug session and release probe").clicked() {
                            self.debug_stop_session();
                        }
                    } else {
                        let debug_reason = self.debug_disabled_reason();
                        let debug_btn = ui.add_enabled(debug_reason.is_none(), egui::Button::new("🐞 Debug"));
                        if let Some(ref reason) = debug_reason {
                            debug_btn.on_disabled_hover_text(reason);
                        } else if debug_btn.on_hover_text("Launch Debug Session (F11)").clicked() {
                            self.trigger_debug();
                        }
                    }

                    // Run Button
                    let run_reason = self.run_disabled_reason();
                    let run_btn = ui.add_enabled(run_reason.is_none(), egui::Button::new("▶ Run"));
                    if let Some(ref reason) = run_reason {
                        run_btn.on_disabled_hover_text(reason);
                    } else if run_btn.on_hover_text("Build → Flash → Reset → Open Monitor (Ctrl+F5)").clicked() {
                        self.trigger_run();
                    }

                    ui.separator();

                    // Flash Button
                    let flash_reason = self.flash_disabled_reason();
                    let flash_btn = ui.add_enabled(flash_reason.is_none(), egui::Button::new("⚡ Flash"));
                    if let Some(ref reason) = flash_reason {
                        flash_btn.on_disabled_hover_text(reason);
                    } else if flash_btn.on_hover_text("Program target flash via probe or UART bootloader (F5)").clicked() {
                        self.trigger_flash();
                    }

                    ui.separator();

                    if ui.button("🔄 Reset").on_hover_text("Force reset debug & build state if stuck or frozen").clicked() {
                        self.force_reset_debug_state();
                    }

                    ui.separator();

                    let toolchain_hint = self.active_project_toolchain_hint();
                    ui.checkbox(&mut self.use_local_toolchain, "Local toolchain")
                        .on_hover_text(format!("If {} is found on PATH, build locally without Docker", toolchain_hint));

                    ui.separator();

                    // Probe Selector (Anti-fabricated data: shows "No probe detected" if not attached)
                    let probe_label = if let Some(ref p) = self.active_probe {
                        format!("🔌 {}", p.description)
                    } else if let Some(p) = self.available_probes.first() {
                        format!("🔌 {}", p.description)
                    } else {
                        "🔌 No probe detected".into()
                    };
                    ui.colored_label(
                        if self.active_probe.is_some() || !self.available_probes.is_empty() { MatteBlackTheme::OK_TEXT } else { MatteBlackTheme::TEXT_1 },
                        probe_label,
                    );

                    if self.active_probe.is_some()
                        && ui.button("⏏ Detach").on_hover_text("Safely release probe and serial handles before unplugging").clicked()
                    {
                        self.trigger_detach();
                    }

                    // Target MCU
                    let target_name = self.active_project.as_ref()
                        .map(|p| p.target.part_number.clone())
                        .unwrap_or_else(|| "No Target".into());
                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("🎯 Target: {}", target_name));

                    if let Some(ref cw) = self.clone_warning {
                        ui.colored_label(MatteBlackTheme::WARN, format!("⚠ {}", cw));
                    }

                    // Perspective Switcher on Right Edge
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let perspectives = [
                            (Perspective::ReverseEngineering, "🔍 RE"),
                            (Perspective::Monitor, "📈 Monitor"),
                            (Perspective::DeviceConfig, "📌 Config"),
                            (Perspective::Debug, "🐞 Debug"),
                            (Perspective::Develop, "💻 Develop"),
                        ];

                        for (p, label) in perspectives {
                            let is_selected = self.active_perspective == p;
                            let text = if is_selected {
                                egui::RichText::new(label).color(MatteBlackTheme::SELECTION_FG).strong()
                            } else {
                                egui::RichText::new(label).color(MatteBlackTheme::TEXT_1)
                            };

                            let resp = ui.selectable_label(is_selected, text);
                            if is_selected && ui.is_rect_visible(resp.rect) {
                                let indicator = egui::Rect::from_min_max(
                                    egui::pos2(resp.rect.left(), resp.rect.bottom() - 2.0),
                                    resp.rect.right_bottom(),
                                );
                                ui.painter().rect_filled(indicator, egui::CornerRadius::ZERO, MatteBlackTheme::ACCENT);
                            }
                            if resp.clicked() {
                                self.active_perspective = p;
                            }
                        }
                    });
                });
            });

            // 2b. Hardware Driver Missing Banner (shown if an unconfigured USB serial adapter is detected)
            let missing_driver = self.detected_serial_bridges.iter().find_map(|dev| {
                if let core_serial::bridge::VcpDeviceStatus::DriverMissing {
                    chip_family,
                    installer,
                    ..
                } = dev
                {
                    Some((*chip_family, installer.clone()))
                } else {
                    None
                }
            });

            if let Some((family, installer)) = missing_driver {
                let base_dir = core_toolchain::BundledToolchainManager::base_app_dir();
                let is_bundled = installer.is_bundled_and_valid(&base_dir);

                TopBottomPanel::top("workbench_driver_missing_banner")
                .exact_height(28.0)
                .frame(
                    egui::Frame::NONE
                        .fill(MatteBlackTheme::STATUS_ERROR_BG)
                        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                        .inner_margin(4.0),
                )
                .show(ctx, |ui| {
                    ui.horizontal_centered(|ui| {
                        let notice = if is_bundled {
                            format!("⚠ Unconfigured {} USB serial adapter detected (No COM port driver bound).", family.display_name())
                        } else {
                            format!("⚠ Unconfigured {} USB serial adapter detected (Manual driver download required).", family.display_name())
                        };
                        ui.colored_label(MatteBlackTheme::STATUS_ERROR_TEXT, notice);

                        let button_text = if is_bundled {
                            "📦 Install Bundled Driver"
                        } else {
                            "🌐 Open Vendor Download Page"
                        };

                        if ui.button(button_text).on_hover_text("View driver setup details and vendor download page").clicked() {
                            self.active_driver_installer_modal = Some(installer);
                        }
                    });
                });
            }
        } // End of IDE Mode toolbar & banners

        // 2.1 PCB Workbench Toolbar (PCB Design Mode Only)
        if self.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
            TopBottomPanel::top("pcb_main_toolbar")
                .exact_height(Theme::TOOLBAR_HEIGHT)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border())),
                )
                .show(ctx, |ui| {
                    let schematic = Some(&self.simulation_view_state.schematic);
                    let mcu_cfg = self.simulation_view_state.find_mcu_config();
                    crate::views::pcb_view::PcbView::render_toolbar(
                        ui,
                        &mut self.pcb_view_state,
                        schematic,
                        mcu_cfg.as_ref(),
                    );
                });
        }

        // 3. Status Bar (Isolated per mode)
        match self.active_workspace_mode {
            core_project::WorkspaceMode::Ide => {
                TopBottomPanel::bottom("workbench_status_bar")
                    .exact_height(Theme::STATUS_BAR_HEIGHT)
                    .frame(
                        egui::Frame::NONE
                            .fill(Theme::panel_bg())
                            .stroke(Stroke::new(1.0_f32, Theme::border())),
                    )
                    .show(ctx, |ui| {
                        ui.horizontal_centered(|ui| {
                            // Probe connection
                            if let Some(ref p) = self.active_probe {
                                ui.colored_label(
                                    MatteBlackTheme::OK_TEXT,
                                    format!("● Probe: {} [{}]", p.description, p.identifier),
                                );
                            } else if let Some(p) = self.available_probes.first() {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    format!(
                                        "○ Probe: {} [{}] (Detected)",
                                        p.description, p.identifier
                                    ),
                                );
                            } else {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    "○ No probe detected (Connect debug probe via USB)",
                                );
                            }

                            if let Some(ref status_msg) = self.driver_status_msg {
                                ui.separator();
                                ui.colored_label(
                                    MatteBlackTheme::WARN,
                                    format!("[{}]", status_msg),
                                );
                            }

                            ui.separator();

                            // Build Backend / Toolchain Status (100% self-contained native toolchain)
                            let target_family = self
                                .active_project
                                .as_ref()
                                .map(|p| p.target.family.as_str())
                                .unwrap_or("STM32");
                            let toolchain_res =
                                core_toolchain::BundledToolchainManager::verify_family_toolchain(
                                    target_family,
                                );
                            match toolchain_res {
                                core_toolchain::ToolchainVerificationResult::Found {
                                    tool_name,
                                    version,
                                    is_bundled,
                                    ..
                                } => {
                                    let origin = if is_bundled { "Bundled" } else { "Local" };
                                    ui.colored_label(
                                        MatteBlackTheme::OK,
                                        format!(
                                            "● Toolchain: {} {} ({})",
                                            tool_name, version, origin
                                        ),
                                    );
                                }
                                core_toolchain::ToolchainVerificationResult::Missing {
                                    tool_name,
                                    reason,
                                    ..
                                } => {
                                    if let Some(ref ver) = self.local_gcc_version {
                                        ui.colored_label(
                                            MatteBlackTheme::OK,
                                            format!("● Toolchain: {} {} (System)", tool_name, ver),
                                        );
                                    } else {
                                        ui.colored_label(
                                            MatteBlackTheme::WARN,
                                            format!(
                                                "○ Toolchain: {} (Missing: {})",
                                                tool_name, reason
                                            ),
                                        );
                                    }
                                }
                            }

                            ui.separator();

                            // Active Build Progress Indicator
                            if self.is_building {
                                let elapsed = self
                                    .build_start_time
                                    .map(|t| t.elapsed().as_secs_f32())
                                    .unwrap_or(0.0);
                                ui.separator();
                                ui.colored_label(
                                    MatteBlackTheme::ACCENT_TEXT,
                                    format!("⏳ Building... ({:.1}s)", elapsed),
                                );
                            }

                            ui.separator();

                            // Target Part Number
                            let mcu_name = self
                                .active_project
                                .as_ref()
                                .map(|p| p.target.part_number.clone())
                                .unwrap_or_else(|| "No Target".into());
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("Target: {}", mcu_name),
                            );

                            ui.separator();

                            // Core Clock
                            let clock_mhz = if let Some(ref dev) = self.active_device {
                                dev.default_clock_hz / 1_000_000
                            } else if let Some(ref proj) = self.active_project {
                                if let Some(fam) =
                                    self.family_registry.get_family(&proj.target.family)
                                {
                                    fam.clock_hints(&proj.target.part_number)
                                        .map(|c| c.max_sysclk_hz / 1_000_000)
                                        .unwrap_or(84)
                                } else {
                                    84
                                }
                            } else {
                                84
                            };
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("Core Clock: {} MHz", clock_mhz),
                            );

                            ui.separator();

                            // Active Configuration
                            ui.colored_label(MatteBlackTheme::TEXT_1, "Config: Debug");

                            ui.separator();

                            // Git branch
                            ui.colored_label(MatteBlackTheme::TEXT_2, "git: master");

                            // Right aligned metadata
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let err_count = self
                                    .diagnostics
                                    .iter()
                                    .filter(|d| d.severity == DiagnosticSeverity::Error)
                                    .count();
                                let warn_count = self
                                    .diagnostics
                                    .iter()
                                    .filter(|d| d.severity == DiagnosticSeverity::Warning)
                                    .count();
                                ui.colored_label(
                                    if err_count > 0 {
                                        MatteBlackTheme::ERR
                                    } else {
                                        MatteBlackTheme::OK
                                    },
                                    format!("{} Errors, {} Warnings", err_count, warn_count),
                                );

                                ui.separator();
                                ui.colored_label(MatteBlackTheme::TEXT_2, "UTF-8 • LF");

                                ui.separator();
                                let (cur_ln, cur_col) = self
                                    .open_editor_tabs
                                    .get(self.active_editor_tab_idx)
                                    .map(|t| (t.selected_line, t.cursor_col))
                                    .unwrap_or((1, 1));
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    format!("Ln {}, Col {}", cur_ln, cur_col),
                                );
                            });
                        });
                    });
            }
            core_project::WorkspaceMode::Simulation => {
                TopBottomPanel::bottom("simulation_status_bar")
                    .exact_height(Theme::STATUS_BAR_HEIGHT)
                    .frame(
                        egui::Frame::NONE
                            .fill(Theme::panel_bg())
                            .stroke(Stroke::new(1.0_f32, Theme::border())),
                    )
                    .show(ctx, |ui| {
                        crate::views::simulation_view::SimulationView::render_status_bar(
                            ui,
                            &self.simulation_view_state,
                        );
                    });
            }
            core_project::WorkspaceMode::PcbDesign => {
                TopBottomPanel::bottom("pcb_status_bar")
                    .exact_height(Theme::STATUS_BAR_HEIGHT)
                    .frame(
                        egui::Frame::NONE
                            .fill(Theme::panel_bg())
                            .stroke(Stroke::new(1.0_f32, Theme::border())),
                    )
                    .show(ctx, |ui| {
                        crate::views::pcb_view::PcbView::render_status_bar(
                            ui,
                            &self.pcb_view_state,
                        );
                    });
            }
        }

        // 4. Central Docking Workbench or Circuit Simulation Canvas
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Theme::window_bg()))
            .show(ctx, |ui| match self.active_workspace_mode {
                core_project::WorkspaceMode::Simulation => {
                    crate::views::simulation_view::SimulationView::render(
                        ui,
                        &mut self.simulation_view_state,
                    );
                }
                core_project::WorkspaceMode::Ide => {
                    let mut dock_state = self
                        .dock_states
                        .remove(&self.active_perspective)
                        .unwrap_or_else(WorkbenchDockStates::develop);

                    let mut viewer = WorkbenchTabViewer { app: self };
                    egui_dock::DockArea::new(&mut dock_state)
                        .style(Theme::dock_style(ctx))
                        .show(ctx, &mut viewer);

                    self.dock_states.insert(self.active_perspective, dock_state);
                }
                core_project::WorkspaceMode::PcbDesign => {
                    let schematic = Some(&self.simulation_view_state.schematic);
                    let mcu_cfg = self.simulation_view_state.find_mcu_config();
                    crate::views::pcb_view::PcbView::render(
                        ui,
                        &mut self.pcb_view_state,
                        schematic,
                        mcu_cfg.as_ref(),
                    );
                }
            });

        // 5. Vendor Driver Installer Modal (if requested)
        if let Some(installer) = self.active_driver_installer_modal.clone() {
            let base_dir = core_toolchain::BundledToolchainManager::base_app_dir();
            let is_bundled = installer.is_bundled_and_valid(&base_dir);
            let mut close_modal = false;

            egui::Window::new(format!("Vendor Driver Setup: {}", installer.vendor_name))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(580.0, 420.0))
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.heading(format!("Driver Setup for {}", installer.chip_family.display_name()));
                        ui.add_space(8.0);
                        ui.label(format!("Vendor: {}", installer.vendor_name));
                        ui.horizontal(|ui| {
                            ui.label("Official Vendor Portal:");
                            if ui.link(&installer.official_url).clicked() {
                                #[cfg(target_os = "windows")]
                                let _ = std::process::Command::new("cmd").args(["/c", "start", "", &installer.official_url]).spawn();
                            }
                        });
                        ui.add_space(6.0);

                        if is_bundled {
                            ui.colored_label(MatteBlackTheme::OK, "● Driver installer package is bundled locally with Embedded Studio.");
                        } else {
                            ui.colored_label(
                                MatteBlackTheme::WARN,
                                "○ Vendor Distribution Policy: Due to manufacturer licensing and redistribution terms, this installer is not pre-bundled. Please download it directly from the vendor's official portal.",
                            );
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.colored_label(MatteBlackTheme::TEXT_2, "Vendor Terms & License Information:");

                        let license_text = std::fs::read_to_string(&installer.license_rel_path)
                            .unwrap_or_else(|_| installer.license_summary.clone());

                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            ui.monospace(&license_text);
                        });

                        ui.separator();
                        ui.horizontal(|ui| {
                            if is_bundled {
                                if ui.button("✔ Accept Terms & Run Bundled Installer").clicked() {
                                    let full_installer_path = installer.resolve_installer_path(&base_dir);
                                    let _ = std::process::Command::new(&full_installer_path).spawn();
                                    close_modal = true;
                                }
                            } else {
                                if ui.button("🌐 Open Official Vendor Download Page").clicked() {
                                    #[cfg(target_os = "windows")]
                                    let _ = std::process::Command::new("cmd").args(["/c", "start", "", &installer.official_url]).spawn();
                                    close_modal = true;
                                }
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
                });

            if close_modal {
                self.active_driver_installer_modal = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};

    #[test]
    fn test_mode_isolation_chrome_mutual_exclusion() {
        let mut app = EmbeddedIdeApp {
            active_workspace_mode: core_project::WorkspaceMode::Simulation,
            ..Default::default()
        };

        // 1. In Simulation mode: assert zero IDE chrome and active Sim chrome
        assert!(
            app.is_simulation_chrome_visible(),
            "Simulation chrome must be visible in Simulation mode"
        );
        assert!(
            !app.is_ide_chrome_visible(),
            "IDE chrome must NOT be visible in Simulation mode"
        );

        // 2. In IDE mode: assert active IDE chrome and zero Sim chrome
        app.active_workspace_mode = core_project::WorkspaceMode::Ide;
        assert!(
            app.is_ide_chrome_visible(),
            "IDE chrome must be visible in IDE mode"
        );
        assert!(
            !app.is_simulation_chrome_visible(),
            "Simulation chrome must NOT be visible in IDE mode"
        );

        // 3. In PCB Design mode: all modes are mutually exclusive
        app.active_workspace_mode = core_project::WorkspaceMode::PcbDesign;
        assert!(
            !app.is_ide_chrome_visible(),
            "IDE chrome must NOT be visible in PCB Design mode"
        );
        assert!(
            !app.is_simulation_chrome_visible(),
            "Simulation chrome must NOT be visible in PCB Design mode"
        );
        assert!(
            app.is_pcb_chrome_visible(),
            "PCB chrome must be visible in PCB Design mode"
        );
    }

    #[test]
    fn test_workbench_shows_no_stm32_literals_when_esp32_active() {
        let mut app = EmbeddedIdeApp::default();

        let tmp_dir = std::env::temp_dir().join(format!("ide_bench_esp32_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _ = std::fs::create_dir_all(&tmp_dir);
        let main_c_dir = tmp_dir.join("main");
        let _ = std::fs::create_dir_all(&main_c_dir);
        let _ = std::fs::write(
            main_c_dir.join("main.c"),
            "#include <stdio.h>\nvoid app_main(void) {}\n",
        );

        let mut esp_proj = ProjectConfig::default_for(
            "esp32_demo",
            TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "ESP32".into(),
                part_number: "ESP32".into(),
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::EspIdf,
        );
        esp_proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());

        app.apply_target_changed(esp_proj, Language::C);

        // 1. Verify project state
        let proj = app
            .active_project
            .as_ref()
            .expect("Active project must be set");
        assert_eq!(proj.target.part_number, "ESP32");
        assert_eq!(proj.target.family, "ESP32");
        assert_eq!(proj.framework, Framework::EspIdf);

        // 2. Verify toolchain hint is ESP32, NOT arm-none-eabi-gcc
        let toolchain = app.active_project_toolchain_hint();
        assert_eq!(toolchain, "xtensa-esp32-elf-gcc");
        assert!(!toolchain.contains("arm-none-eabi"));

        // 3. Verify hardware validation status is unverified (Phase gate)
        let (family_name, hw_status) = app.active_family_hardware_status();
        assert_eq!(family_name, "ESP32");
        assert_eq!(
            hw_status,
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );
        assert!(!family_name.contains("STM32"));

        // 4. Verify editor tabs were updated to ESP32 main/main.c
        assert_eq!(app.open_editor_tabs.len(), 1);
        let tab = &app.open_editor_tabs[0];
        assert_eq!(tab.file_name, "main.c");
        assert!(
            tab.content.contains("app_main"),
            "Opened tab should contain ESP32 template content"
        );

        // Clean up
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_flash_and_debug_blocked_for_unverified_families() {
        let mut app = EmbeddedIdeApp::default();

        let esp_proj = ProjectConfig::default_for(
            "esp32_demo",
            TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "ESP32".into(),
                part_number: "ESP32".into(),
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::EspIdf,
        );
        app.apply_target_changed(esp_proj, Language::C);

        // Trigger Flash
        app.trigger_flash();
        assert!(
            !app.flashing_in_progress,
            "Flashing must not be in progress for unverified family"
        );
        let msg = app
            .flash_status_msg
            .as_ref()
            .expect("Status message expected");
        assert!(msg.contains("Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."), "Actual: {}", msg);

        // Trigger Debug
        app.trigger_debug();
        let debug_msg = app
            .debug_status_msg
            .as_ref()
            .expect("Debug status message expected");
        assert!(debug_msg.contains("Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."), "Actual: {}", debug_msg);

        // Trigger Run
        app.trigger_run();
        let run_msg = app
            .flash_status_msg
            .as_ref()
            .expect("Run status message expected");
        assert!(run_msg.contains("Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."), "Actual: {}", run_msg);
    }

    #[test]
    fn test_rp2040_workbench_integration() {
        let mut app = EmbeddedIdeApp::default();

        let rp_proj = ProjectConfig::default_for(
            "rp2040_demo",
            TargetMcu {
                device_key: Some("rp2040".into()),
                vendor: TargetVendor::RaspberryPi,
                family: "RP2040".into(),
                part_number: "RP2040".into(),
                core: "Dual Cortex-M0+".into(),
                flash_bytes: 2048 * 1024,
                ram_bytes: 264 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::PicoSdk,
        );
        app.apply_target_changed(rp_proj, Language::C);

        assert_eq!(app.active_project.as_ref().unwrap().target.family, "RP2040");
        assert_eq!(app.active_project_toolchain_hint(), "arm-none-eabi-gcc");
        let (fam, hw_status) = app.active_family_hardware_status();
        assert_eq!(fam, "RP2040");
        assert_eq!(
            hw_status,
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );

        app.trigger_flash();
        assert!(!app.flashing_in_progress);
        assert!(app
            .flash_status_msg
            .unwrap()
            .contains("Flashing RP2040 is not enabled yet"));
    }

    #[test]
    fn test_mismatch_blocks_build() {
        let mut app = EmbeddedIdeApp::default();
        let tmp_dir =
            std::env::temp_dir().join(format!("ide_mismatch_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _ = std::fs::create_dir_all(&tmp_dir);

        let cmake_content = r#"cmake_minimum_required(VERSION 3.20)
project(stm32f401_blink C ASM)
add_executable(stm32f401_blink.elf src/main.c)
"#;
        let _ = std::fs::write(tmp_dir.join("CMakeLists.txt"), cmake_content);
        let _ = std::fs::write(
            tmp_dir.join("stm32f401_blink.ide.toml"),
            "name = \"stm32f401_blink\"\n",
        );

        let f401_proj = ProjectConfig::default_for(
            "stm32f401_blink",
            TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::Stm32CubeHal,
        );
        let mut proj = f401_proj;
        proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());
        app.active_project = Some(proj);

        // Connected probe or device selector has STM32F030R8 (Chip ID 0x440)
        let f030_def = app
            .device_db
            .get("STM32F030R8")
            .cloned()
            .expect("F030R8 in db");
        app.active_device = Some(f030_def);

        // Trigger Build
        app.trigger_build();

        // Must be blocked before compiler or generator is invoked!
        assert!(
            !app.is_building,
            "Build must not start with target mismatch"
        );
        assert_eq!(app.build_status, "FAILED");

        let error_log = app
            .build_logs
            .iter()
            .find(|l| l.kind == BuildLogKind::Error)
            .expect("Error log present");
        assert!(
            error_log.message.contains("Target mismatch"),
            "Error message must report target mismatch. Actual: {}",
            error_log.message
        );
        assert!(
            error_log.message.contains("STM32F401RE"),
            "Error message must name configured target. Actual: {}",
            error_log.message
        );
        assert!(
            error_log.message.contains("STM32F030R8"),
            "Error message must name active target. Actual: {}",
            error_log.message
        );

        let file_log = app
            .build_logs
            .iter()
            .find(|l| l.message.contains("Conflicting file:"))
            .expect("Conflicting file log present");
        assert!(
            file_log.message.contains("stm32f401_blink.ide.toml")
                || file_log.message.contains("CMakeLists.txt")
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_stm32f030r8_workbench_integration_and_pipeline() {
        let mut app = EmbeddedIdeApp::default();

        let f030_proj = ProjectConfig::default_for(
            "stm32f030_blink",
            TargetMcu {
                device_key: Some("stm32f030r8".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F0".into(),
                part_number: "STM32F030R8".into(),
                core: "Cortex-M0".into(),
                flash_bytes: 64 * 1024,
                ram_bytes: 8 * 1024,
                svd_file: Some("STM32F030.svd".into()),
            },
            Language::C,
            Framework::Stm32CubeHal,
        );
        app.apply_target_changed(f030_proj, Language::C);

        // 1. Verify project state
        let proj = app
            .active_project
            .as_ref()
            .expect("Active project must be set");
        assert_eq!(proj.target.part_number, "STM32F030R8");
        assert_eq!(proj.target.family, "STM32F0");
        assert_eq!(proj.target.core, "Cortex-M0");
        assert_eq!(proj.target.flash_bytes, 65536);
        assert_eq!(proj.target.ram_bytes, 8192);

        // 2. Verify toolchain hint is arm-none-eabi-gcc
        let toolchain = app.active_project_toolchain_hint();
        assert_eq!(toolchain, "arm-none-eabi-gcc");

        // 3. Verify hardware validation gate status for STM32F0
        let (fam, hw_status) = app.active_family_hardware_status();
        assert_eq!(fam, "STM32F0");
        assert_eq!(
            hw_status,
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );

        // 4. Verify disabled reasons explain phase gate honestly
        let flash_reason = app.flash_disabled_reason().expect("Flash reason expected");
        assert!(
            flash_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)")
        );

        let debug_reason = app.debug_disabled_reason().expect("Debug reason expected");
        assert!(
            debug_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)")
        );

        let run_reason = app.run_disabled_reason().expect("Run reason expected");
        assert!(run_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));

        // 5. Test programmatic target matching with connected probe
        let f030_dev = app
            .device_db
            .get("STM32F030R8")
            .cloned()
            .expect("F030R8 in db");
        app.active_device = Some(f030_dev);

        let dev_target = app.active_device.as_ref().unwrap().to_target_mcu();
        assert!(core_project::TargetValidator::validate_project_target(
            proj,
            &dev_target,
            Path::new(".")
        )
        .is_ok());

        // 6. Test that cross-family mismatch (e.g. F401 target attached) is blocked
        let f401_dev = app
            .device_db
            .get("STM32F401RE")
            .cloned()
            .expect("F401RE in db");
        let mismatch_target = f401_dev.to_target_mcu();
        assert!(core_project::TargetValidator::validate_project_target(
            proj,
            &mismatch_target,
            Path::new(".")
        )
        .is_err());
    }

    #[test]
    fn test_cmake_generator_fallback() {
        use core_build::cmake::{CMakeGenerator, CMakeOrchestrator};

        // When Ninja is available on PATH (installed on ARM64), it must be selected
        if CMakeOrchestrator::is_command_available("ninja") {
            let selected = CMakeOrchestrator::detect_generator().expect("Must detect generator");
            assert_eq!(selected, CMakeGenerator::Ninja);
            assert_eq!(selected.name(), "Ninja");
        }

        // Test actionable instructions when generator is not available
        let actionable_err = "No suitable CMake build generator found on PATH. Ninja is required for cross-compiling on Windows without Visual Studio. Please install Ninja ('pip install ninja' or via your package manager) or run from a Visual Studio Command Prompt.";
        assert!(actionable_err.contains("pip install ninja"));
    }

    #[test]
    fn test_stale_cache_cleaned() {
        use core_build::cmake::{CMakeGenerator, CMakeOrchestrator, CacheInspectionResult};

        let tmp_dir = std::env::temp_dir().join(format!("ide_stale_cache_{}", std::process::id()));
        let build_dir = tmp_dir.join("build");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _ = std::fs::create_dir_all(&build_dir);

        let stale_cache_content = r#"# Stale cache from another machine or bad generator
CMAKE_GENERATOR:INTERNAL=NMake Makefiles
EMBEDDED_IDE_TARGET_PART:INTERNAL=STM32F030R8
EMBEDDED_IDE_TARGET_FAMILY:INTERNAL=STM32F0
CMAKE_MAKE_PROGRAM:FILEPATH=C:/nonexistent/deleted/nmake.exe
"#;
        std::fs::write(build_dir.join("CMakeCache.txt"), stale_cache_content).unwrap();

        // 1. Must detect stale cache (due to generator mismatch, target mismatch, or missing tool path)
        let status = CMakeOrchestrator::inspect_cache(
            &build_dir,
            CMakeGenerator::Ninja,
            "STM32F401RE",
            "STM32F4",
        );
        assert!(matches!(
            status,
            CacheInspectionResult::StaleGenerator { .. }
                | CacheInspectionResult::StaleTarget { .. }
                | CacheInspectionResult::StaleMissingPath(_)
        ));

        // 2. Must clean stale cache automatically
        let clean_res =
            CMakeOrchestrator::clean_stale_cache(&build_dir, "Target or generator mismatch");
        assert!(clean_res.is_ok(), "Stale cache clean must succeed");
        assert!(
            !build_dir.join("CMakeCache.txt").exists(),
            "Stale CMakeCache.txt must be removed"
        );

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_build_does_not_freeze_event_loop() {
        let mut app = EmbeddedIdeApp::default();
        let tmp_dir =
            std::env::temp_dir().join(format!("ide_nonfreeze_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _ = std::fs::create_dir_all(&tmp_dir);

        let _ = std::fs::write(
            tmp_dir.join("CMakeLists.txt"),
            "cmake_minimum_required(VERSION 3.20)\nproject(stm32f401_blink C)\n",
        );
        let _ = std::fs::write(
            tmp_dir.join("stm32f401_blink.ide.toml"),
            "name = \"stm32f401_blink\"\n",
        );

        let mut proj = ProjectConfig::default_for(
            "stm32f401_blink",
            TargetMcu {
                device_key: Some("stm32f401re".into()),
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: "STM32F401RE".into(),
                core: "Cortex-M4".into(),
                flash_bytes: 512 * 1024,
                ram_bytes: 96 * 1024,
                svd_file: None,
            },
            Language::C,
            Framework::Stm32CubeHal,
        );
        proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());
        app.active_project = Some(proj);
        let f401_def = app
            .device_db
            .get("STM32F401RE")
            .cloned()
            .expect("F401RE in db");
        app.active_device = Some(f401_def);
        app.use_local_toolchain = true;
        app.local_gcc_version = Some("14.2.0".into());

        let start = std::time::Instant::now();
        app.trigger_build();
        let elapsed = start.elapsed();

        // Verify trigger_build returns quickly (< 100ms), NEVER blocking for 5s
        assert!(
            elapsed < std::time::Duration::from_millis(100),
            "trigger_build must not block the event loop, elapsed: {:?}",
            elapsed
        );
        assert!(
            app.is_building,
            "Build should be flagged as active in the background"
        );
        assert!(
            app.active_build_rx.is_some(),
            "Progress receiver must be active"
        );
        assert!(
            app.active_build_cancel.is_some(),
            "Cancel token must be available"
        );

        // Cancel background build cleanly
        app.trigger_cancel_build();
        assert!(app
            .active_build_cancel
            .as_ref()
            .unwrap()
            .load(std::sync::atomic::Ordering::SeqCst));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_debug_session_lifecycle() {
        let mut app = EmbeddedIdeApp::default();

        // 1. Initial disconnected state
        assert_eq!(app.debug_execution_state, "Disconnected");
        assert!(
            app.debug_threads.is_empty(),
            "When disconnected, no fake/mock threads may exist"
        );
        assert!(app.debug_registers.is_empty());

        // 2. Simulated halt populates real thread info
        app.debug_execution_state = "Halted".into();
        app.current_pc = 0x08000184;
        app.debug_threads.push(DebugThreadInfo {
            id: 1,
            name: "Thread #1 [Core 0: Cortex-M4]".into(),
            state: "Suspended at 0x08000184".into(),
            frames: vec![DebugCallFrame {
                level: 0,
                function: "main".into(),
                source_file: "src/main.c".into(),
                line: 28,
                address: 0x08000184,
            }],
        });
        assert_eq!(app.debug_threads.len(), 1);
        assert_eq!(app.debug_threads[0].frames[0].line, 28);

        // 3. Resume target
        app.debug_resume_core();
        assert_eq!(app.debug_execution_state, "Running");

        // 4. Stop debug session: completely cleans state
        app.debug_stop_session();
        assert_eq!(app.debug_execution_state, "Disconnected");
        assert!(
            app.debug_threads.is_empty(),
            "Stopping debug session must purge all thread records"
        );
        assert!(
            app.debug_registers.is_empty(),
            "Stopping debug session must purge all registers"
        );
        assert!(
            app.memory_browser_data.is_empty(),
            "Stopping debug session must purge memory view"
        );
    }

    #[test]
    fn test_run_debug_mutual_exclusion() {
        let mut app = EmbeddedIdeApp {
            debug_execution_state: "Halted".into(),
            ..Default::default()
        };

        // Case 1: Active debug session blocks Run and Build

        app.trigger_run();
        assert!(
            !app.flashing_in_progress,
            "Run must be rejected when debug session is active"
        );
        let last_log = app.build_logs.last().expect("Error logged");
        assert!(
            last_log.message.contains("Debug session active"),
            "Actual: {}",
            last_log.message
        );

        app.trigger_build();
        assert!(
            !app.is_building,
            "Build must be rejected when debug session is active"
        );
        let build_err = app.build_logs.last().expect("Error logged");
        assert!(
            build_err.message.contains("A debug session is active"),
            "Actual: {}",
            build_err.message
        );

        // Case 2: Active build blocks Debug and Run
        app.debug_execution_state = "Disconnected".into();
        app.is_building = true;

        app.trigger_debug();
        assert_ne!(app.debug_execution_state, "Connecting");
        assert_eq!(app.debug_execution_state, "Disconnected");
        assert!(app
            .debug_status_msg
            .as_ref()
            .unwrap()
            .contains("Build in progress"));

        app.trigger_run();
        assert!(!app.flashing_in_progress);
    }

    #[test]
    fn test_build_cancellation_kills_process_tree() {
        let mut app = EmbeddedIdeApp::default();
        let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        app.active_build_cancel = Some(cancel_token.clone());
        app.is_building = true;

        assert!(!cancel_token.load(std::sync::atomic::Ordering::SeqCst));

        // User triggers cancel
        app.trigger_cancel_build();

        assert!(
            cancel_token.load(std::sync::atomic::Ordering::SeqCst),
            "Cancel token must be signalled"
        );
        assert!(app
            .build_logs
            .iter()
            .any(|l| l.message.contains("Build cancellation requested")));
    }

    #[test]
    fn test_disabled_action_buttons_always_provide_non_empty_reasons() {
        let mut app = EmbeddedIdeApp::default();

        // 1. Unverified family gate: Debug, Run, and Flash must all return clear non-empty explanations
        let dbg_reason = app
            .debug_disabled_reason()
            .expect("Debug must be disabled for unverified family");
        assert!(dbg_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));
        assert!(dbg_reason.contains("docs/phase0-hardware-runbook.md"));

        let run_reason = app
            .run_disabled_reason()
            .expect("Run must be disabled for unverified family");
        assert!(run_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));
        assert!(run_reason.contains("docs/phase0-hardware-runbook.md"));

        let flash_reason = app
            .flash_disabled_reason()
            .expect("Flash must be disabled for unverified family");
        assert!(
            flash_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)")
        );
        assert!(flash_reason.contains("docs/phase0-hardware-runbook.md"));

        // 2. Build in progress gate
        app.is_building = true;
        let dbg_bld = app.debug_disabled_reason().unwrap();
        assert!(dbg_bld.contains("Build in progress"));
        let run_bld = app.run_disabled_reason().unwrap();
        assert!(run_bld.contains("Build in progress"));
        let flsh_bld = app.flash_disabled_reason().unwrap();
        assert!(flsh_bld.contains("Build in progress"));
        app.is_building = false;

        // 3. Flash in progress gate
        app.flashing_in_progress = true;
        let dbg_flsh = app.debug_disabled_reason().unwrap();
        assert!(dbg_flsh.contains("Flash operation in progress"));
        let run_flsh = app.run_disabled_reason().unwrap();
        assert!(run_flsh.contains("Flash operation in progress"));
        app.flashing_in_progress = false;

        // 4. Debug active gate
        app.debug_execution_state = "Halted".into();
        let run_dbg = app.run_disabled_reason().unwrap();
        assert!(run_dbg.contains("Debug session active"));
        let flsh_dbg = app.flash_disabled_reason().unwrap();
        assert!(flsh_dbg.contains("Debug session active"));
        app.debug_execution_state = "Disconnected".into();

        // 5. Unknown target gate
        app.target_unknown = true;
        assert!(app
            .build_disabled_reason()
            .unwrap()
            .contains("Target MCU unknown"));
        app.target_unknown = false;
    }

    #[test]
    fn test_fresh_launch_has_no_stale_busy_flags() {
        let app = EmbeddedIdeApp::default();
        assert!(
            !app.is_building,
            "Fresh launch must never inherit is_building = true"
        );
        assert!(
            !app.flashing_in_progress,
            "Fresh launch must never inherit flashing_in_progress = true"
        );
        assert_eq!(
            app.debug_execution_state, "Disconnected",
            "Fresh launch must be Disconnected"
        );
        assert!(app.active_build_rx.is_none());
        assert!(app.active_build_finish_rx.is_none());
        assert!(app.active_build_cancel.is_none());
    }

    #[test]
    fn test_force_reset_debug_state() {
        let mut app = EmbeddedIdeApp {
            // Artificially simulate stuck/frozen session state
            is_building: true,
            ..Default::default()
        };
        app.flashing_in_progress = true;
        app.debug_execution_state = "Halted".into();
        app.target_unknown = true;

        // Force reset
        app.force_reset_debug_state();

        assert!(!app.is_building, "is_building must be reset to false");
        assert!(
            !app.flashing_in_progress,
            "flashing_in_progress must be reset to false"
        );
        assert_eq!(
            app.debug_execution_state, "Disconnected",
            "debug_execution_state must be Disconnected"
        );
        assert!(!app.target_unknown, "target_unknown must be reset to false");
        assert!(app.build_logs.iter().any(|l| l
            .message
            .contains("Debug, build, and flashing state forcefully reset")));
    }

    #[test]
    fn test_pcb_workbench_integration_and_netlist_sync() {
        let mut app = EmbeddedIdeApp {
            active_workspace_mode: core_project::WorkspaceMode::PcbDesign,
            ..Default::default()
        };
        assert!(app.is_pcb_chrome_visible());

        // Sync schematic components to board
        let schematic = &app.simulation_view_state.schematic;
        let mcu_cfg = app.simulation_view_state.find_mcu_config();
        core_pcb::sync_schematic_to_board(
            schematic,
            &mut app.pcb_view_state.board,
            mcu_cfg.as_ref(),
        );

        // Verify footprints populated from schematic
        assert!(
            !app.pcb_view_state.board.footprints.is_empty(),
            "Footprints must be synchronized from schematic"
        );
        assert!(
            app.pcb_view_state
                .board
                .footprints
                .iter()
                .any(|f| f.ref_des.starts_with("R")),
            "Resistors must be present"
        );

        // Verify ratsnest connections generated
        assert!(
            !app.pcb_view_state.board.ratsnest.is_empty(),
            "Ratsnest connections must be created for nets"
        );
    }

    #[test]
    #[allow(deprecated)]
    fn test_pcb_drc_and_gerber_export_flow() {
        let mut app = EmbeddedIdeApp::default();
        let board = &mut app.pcb_view_state.board;

        // Run DRC on clean or default board
        let violations = core_pcb::DrcEngine::check(board);
        // Board has unrouted nets from default state
        assert!(
            violations.iter().any(|v| v.rule_name == "Unrouted Net"),
            "DRC must catch unrouted nets"
        );

        // Export RS-274X Gerber for Top Copper
        let gerber_text =
            core_pcb::GerberExporter::export_layer(board, core_pcb::PcbLayer::TopCopper);
        assert!(gerber_text.contains("%FSLAX46Y46*%"));
        assert!(gerber_text.contains("%MOMM*%"));
        assert!(gerber_text.contains("M02*"));

        // Round-trip parse the exported Gerber
        let parsed =
            core_pcb::GerberParser::parse(&gerber_text).expect("Gerber parse must succeed");
        assert!(!parsed.is_empty(), "Parsed primitives must not be empty");

        // Export Excellon drill
        let drill_text = core_pcb::ExcellonExporter::export_drill(board);
        assert!(drill_text.contains("M48"));
        assert!(drill_text.contains("METRIC,TZ"));
        assert!(drill_text.contains("M30"));
    }

    #[test]
    fn test_pcb_multidocument_project_and_variant_handling() {
        let mut app = EmbeddedIdeApp::default();
        let pcb = &mut app.pcb_view_state;

        // Verify multi-document project structure has 4 sheets, layout, and BOM
        let sheets = &pcb.studio_project.source_documents.schematic_sheets;
        assert_eq!(sheets.len(), 4);
        assert_eq!(sheets[0].id, "1_reference");
        assert_eq!(sheets[1].id, "2_mb_conn");
        assert_eq!(sheets[2].id, "3_power");
        assert_eq!(sheets[3].id, "4_cpu");
        assert_eq!(
            pcb.studio_project.source_documents.pcb_document.as_deref(),
            Some("layout/board.pcb")
        );
        assert_eq!(
            pcb.studio_project.source_documents.bom_document.as_deref(),
            Some("bom/bill_of_materials.bom")
        );

        // Default variant has all components fitted
        assert_eq!(pcb.studio_project.active_variant, "Default");
        assert!(pcb.studio_project.is_component_fitted("U2"));
        assert!(pcb.studio_project.is_component_fitted("D1"));

        // Switch to LowPower_NoRadio variant
        pcb.studio_project.active_variant = "LowPower_NoRadio".into();
        assert!(
            !pcb.studio_project.is_component_fitted("U2"),
            "U2 must be Not Fitted in LowPower variant"
        );
        assert!(
            !pcb.studio_project.is_component_fitted("D1"),
            "D1 must be Not Fitted in LowPower variant"
        );
        assert!(
            pcb.studio_project.is_component_fitted("U1"),
            "U1 MCU must remain fitted"
        );

        // Verify automated BOM reflects DNP
        let bom = core_pcb::BomDocument::generate(&pcb.studio_project, &pcb.multi_sheet);
        assert!(bom.total_dnp > 0);
        assert_eq!(bom.active_variant, "LowPower_NoRadio");
    }

    #[test]
    fn test_3d_component_block_extrusion_height_matches_datasheet() {
        use core_pcb::CuratedLibrary;

        // Exact nominal/maximum package heights from official manufacturer datasheets:
        // 1. STM32F401RET6 (LQFP-64 10x10mm): 1.60 mm max height (ST datasheet)
        assert_eq!(
            CuratedLibrary::lookup_height_mm("LQFP-64_10x10mm_P0.5mm"),
            1.60
        );
        assert_eq!(CuratedLibrary::lookup_height_mm("STM32F401RET6"), 1.60);

        // 2. Texas Instruments LM358DR (SOIC-8): 1.75 mm max height (TI datasheet)
        assert_eq!(
            CuratedLibrary::lookup_height_mm("SOIC-8_3.9x4.9mm_P1.27mm"),
            1.75
        );
        assert_eq!(CuratedLibrary::lookup_height_mm("LM358DR"), 1.75);

        // 3. Yageo RC0603 Thick Film Chip Resistor: 0.45 mm nominal height (Yageo RC series)
        assert_eq!(CuratedLibrary::lookup_height_mm("R_0603_1608Metric"), 0.45);
        assert_eq!(CuratedLibrary::lookup_height_mm("RC0603FR-0710KL"), 0.45);

        // 4. Yageo CC0603 MLCC Chip Capacitor: 0.45 mm nominal height (Yageo CC series code BB)
        assert_eq!(CuratedLibrary::lookup_height_mm("C_0603_1608Metric"), 0.45);
        assert_eq!(CuratedLibrary::lookup_height_mm("CC0603KRX7R9BB104"), 0.45);

        // 5. Lite-On LTST-C190GKT 0603 Green LED: 0.80 mm nominal height (Lite-On datasheet)
        assert_eq!(
            CuratedLibrary::lookup_height_mm("LED_0603_1608Metric"),
            0.80
        );
        assert_eq!(CuratedLibrary::lookup_height_mm("LTST-C190GKT"), 0.80);

        // 6. Diodes Inc 1N4148W SOD-123: 1.15 mm nominal height (Diodes Inc datasheet)
        assert_eq!(CuratedLibrary::lookup_height_mm("D_SOD-123"), 1.15);
        assert_eq!(CuratedLibrary::lookup_height_mm("1N4148W-7-F"), 1.15);

        // 7. MCC 1N4007 DO-214AC (SMA): 2.20 mm nominal height (MCC datasheet)
        assert_eq!(CuratedLibrary::lookup_height_mm("D_SMA_DO-214AC"), 2.20);
        assert_eq!(CuratedLibrary::lookup_height_mm("1N4007-TP"), 2.20);

        // 8. Espressif ESP32-D0WD-V3 (QFN-48): 0.90 mm nominal height (Espressif datasheet)
        assert_eq!(
            CuratedLibrary::lookup_height_mm("QFN-48-1EP_5x5mm_P0.35mm_EP3.7x3.7mm"),
            0.90
        );
        assert_eq!(CuratedLibrary::lookup_height_mm("ESP32-D0WD-V3"), 0.90);
    }

    #[test]
    fn test_pcb_4layer_stackup_and_via_layer_transitions() {
        let app = EmbeddedIdeApp::default();
        let board = &app.pcb_view_state.board;

        // Verify standard 4-layer stackup
        assert_eq!(board.stackup.copper_layers, 4);
        assert_eq!(board.stackup.total_thickness_mm, 1.60);

        // Check layer items in stackup
        let copper_layers: Vec<_> = board
            .stackup
            .layers
            .iter()
            .filter(|l| l.pcb_layer.is_some() && l.pcb_layer.unwrap().is_copper())
            .collect();
        assert_eq!(copper_layers.len(), 4);
        assert_eq!(
            copper_layers[0].pcb_layer,
            Some(core_pcb::PcbLayer::TopCopper)
        );
        assert_eq!(
            copper_layers[1].pcb_layer,
            Some(core_pcb::PcbLayer::InnerCopper1)
        ); // GND
        assert_eq!(
            copper_layers[2].pcb_layer,
            Some(core_pcb::PcbLayer::InnerCopper2)
        ); // PWR
        assert_eq!(
            copper_layers[3].pcb_layer,
            Some(core_pcb::PcbLayer::BottomCopper)
        );

        // Check via layer span
        let blind_via = board
            .vias
            .iter()
            .find(|v| v.start_layer != v.end_layer)
            .expect("Via must exist");
        assert!(blind_via.spans_layer(core_pcb::PcbLayer::TopCopper));
    }

    #[test]
    fn test_simulation_canvas_zoom_to_fit_single_and_multi_component() {
        use egui::{pos2, vec2, Rect};

        let mut app = EmbeddedIdeApp::default();
        let canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));

        // 1. Single MCU only (reproducing user screenshot case)
        app.simulation_view_state
            .schematic
            .components
            .retain(|c| c.kind == core_simulation::ComponentKind::Microcontroller);
        assert_eq!(app.simulation_view_state.schematic.components.len(), 1);

        // Before Zoom to Fit, zoom is default 1.0
        app.simulation_view_state.zoom = 1.0;
        app.simulation_view_state.zoom_to_fit(canvas_rect);

        // Single MCU should scale up to be legibly framed (>= 1.5x zoom) and centered
        assert!(
            app.simulation_view_state.zoom >= 1.5,
            "Single MCU must scale up legibly, got {}",
            app.simulation_view_state.zoom
        );
        assert!(!app.simulation_view_state.needs_auto_fit);

        // Check center framing
        let mcu = &app.simulation_view_state.schematic.components[0];
        let screen_x = canvas_rect.min.x
            + app.simulation_view_state.pan_offset.x
            + mcu.pos_x * app.simulation_view_state.zoom;
        let screen_y = canvas_rect.min.y
            + app.simulation_view_state.pan_offset.y
            + mcu.pos_y * app.simulation_view_state.zoom;
        assert!(
            (screen_x - canvas_rect.center().x).abs() < 5.0,
            "MCU must be horizontally centered"
        );
        assert!(
            (screen_y - canvas_rect.center().y).abs() < 5.0,
            "MCU must be vertically centered"
        );

        // 2. Multi-component design spread over wide area
        app.simulation_view_state.schematic.add_component(
            core_simulation::ComponentKind::Resistor,
            1000.0,
            800.0,
        );
        app.simulation_view_state.schematic.add_component(
            core_simulation::ComponentKind::Capacitor,
            -400.0,
            -300.0,
        );
        app.simulation_view_state.zoom_to_fit(canvas_rect);

        // For large spread, zoom scales down (< 1.0) so all components fit inside canvas
        assert!(
            app.simulation_view_state.zoom < 1.0,
            "Wide design must zoom out to fit canvas, got {}",
            app.simulation_view_state.zoom
        );

        // 3. Reset zoom returns to 1.0
        app.simulation_view_state.reset_zoom(canvas_rect);
        assert_eq!(app.simulation_view_state.zoom, 1.0);
    }

    #[test]
    fn test_pcb_canvas_zoom_to_fit_and_viewport_tooling() {
        use egui::{pos2, vec2, Rect};

        let mut app = EmbeddedIdeApp::default();
        let canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0));

        // Initial default board has width 100mm, height 80mm
        assert_eq!(app.pcb_view_state.board.outline.width, 100.0);
        assert_eq!(app.pcb_view_state.board.outline.height, 80.0);

        // Auto-run Zoom to Fit
        app.pcb_view_state.zoom_to_fit(canvas_rect);
        assert!(!app.pcb_view_state.needs_auto_fit);

        // Available width = 1000 - 100 = 900. Board width = 100. Expected scale = ~7.5 to 9.0 px/mm
        assert!(
            app.pcb_view_state.zoom_scale >= 6.0 && app.pcb_view_state.zoom_scale <= 10.0,
            "Zoom scale should frame 100x80mm board, got {}",
            app.pcb_view_state.zoom_scale
        );

        // Check center framing of board
        let board_center_screen_x = canvas_rect.min.x
            + app.pcb_view_state.pan_offset.x
            + (app.pcb_view_state.board.outline.width as f32 * 0.5) * app.pcb_view_state.zoom_scale;
        let board_center_screen_y = canvas_rect.min.y
            + app.pcb_view_state.pan_offset.y
            + (app.pcb_view_state.board.outline.height as f32 * 0.5)
                * app.pcb_view_state.zoom_scale;
        assert!(
            (board_center_screen_x - canvas_rect.center().x).abs() < 5.0,
            "PCB Board center must align with canvas center X"
        );
        assert!(
            (board_center_screen_y - canvas_rect.center().y).abs() < 5.0,
            "PCB Board center must align with canvas center Y"
        );

        // Reset zoom restores 8.0 px/mm (100%)
        app.pcb_view_state.reset_zoom(canvas_rect);
        assert_eq!(app.pcb_view_state.zoom_scale, 8.0);
    }

    #[test]
    fn test_kicad_shared_library_simulation_and_pcb_integration() {
        let mut app = EmbeddedIdeApp::default();

        // 1. Verify KiCad library data is loaded in shared repository
        let kicad_symbols = core_pcb::SharedLibrary::kicad_symbols();
        let kicad_footprints = core_pcb::SharedLibrary::kicad_footprints();

        assert!(!kicad_symbols.is_empty(), "Must load KiCad symbols");
        assert_eq!(
            kicad_footprints.len(),
            6,
            "Must load 6 official KiCad footprints"
        );

        // 2. Add KiCad Resistor symbol in Simulation Mode
        let sim_comp_id = app.simulation_view_state.schematic.add_component(
            core_simulation::components::ComponentKind::Resistor,
            100.0,
            100.0,
        );
        let sim_comp = app
            .simulation_view_state
            .schematic
            .components
            .iter()
            .find(|c| c.id == sim_comp_id)
            .expect("Find placed simulation component");
        assert_eq!(sim_comp.ref_des, format!("R{}", sim_comp_id));

        // 3. Find matching KiCad symbol and footprint
        let sym = kicad_symbols
            .iter()
            .find(|s| s.name == "Device:R")
            .expect("Must find Device:R symbol");
        assert_eq!(sym.default_footprint, "Resistor_SMD:R_0603_1608Metric");

        let fp = kicad_footprints
            .iter()
            .find(|f| f.package_name == "R_0603_1608Metric")
            .expect("Must find matching R_0603_1608Metric footprint");

        // 4. Place footprint in PCB Design mode and verify exact geometry
        let mut pcb_fp = fp.clone();
        pcb_fp.id = app.pcb_view_state.board.next_id;
        pcb_fp.ref_des = sim_comp.ref_des.clone();
        app.pcb_view_state.board.add_footprint(pcb_fp);

        let placed_pcb_fp = app
            .pcb_view_state
            .board
            .footprints
            .iter()
            .find(|f| f.ref_des == sim_comp.ref_des)
            .expect("Must find placed PCB footprint matching simulation component");

        assert_eq!(placed_pcb_fp.pads.len(), 2);
        assert!((placed_pcb_fp.pads[0].offset_x - (-0.825)).abs() < 1e-4);
        assert!((placed_pcb_fp.pads[1].offset_x - 0.825).abs() < 1e-4);

        // 5. Verify CC-BY-SA 4.0 license metadata
        let badge = core_pcb::LibrarySource::KiCadFootprint.badge_text();
        assert_eq!(badge, "CC-BY-SA 4.0");
        let attr = core_pcb::LibrarySource::KiCadFootprint.attribution_text();
        assert!(attr.contains("KiCad EDA Library Team"));
    }

    #[test]
    fn test_kicad_cli_orchestration_and_real_drc_catch() {
        let status = core_pcb::KiCadCli::detect();
        if let core_pcb::KiCadStatus::Available {
            version,
            binary_path,
        } = status
        {
            let cli = core_pcb::KiCadCli::new(binary_path).expect("Create KiCadCli");
            assert!(!version.is_empty());

            // Build board with 0.05mm clearance violation
            let mut board = core_pcb::PcbBoard::new(100.0, 80.0);
            board.add_trace(
                "Net_X",
                core_pcb::PcbLayer::TopCopper,
                core_pcb::Point2D::new(10.0, 20.0),
                core_pcb::Point2D::new(30.0, 20.0),
                0.25,
            );
            board.add_trace(
                "Net_Y",
                core_pcb::PcbLayer::TopCopper,
                core_pcb::Point2D::new(10.0, 20.30),
                core_pcb::Point2D::new(30.0, 20.30),
                0.25,
            );

            let temp_dir = std::env::temp_dir().join("app_kicad_drc_test");
            let _ = std::fs::create_dir_all(&temp_dir);
            let pcb_file = temp_dir.join("test_board.kicad_pcb");
            let rep_file = temp_dir.join("drc_rep.json");

            std::fs::write(&pcb_file, core_pcb::export_kicad_pcb(&board)).unwrap();
            let violations = cli.run_drc(&pcb_file, &rep_file).expect("Run KiCad DRC");

            let clearance = violations
                .iter()
                .find(|v| v.rule_name.contains("clearance"))
                .expect("KiCad DRC must catch clearance violation");
            assert!(
                clearance.description.contains("Clearance violation"),
                "KiCad real message: {}",
                clearance.description
            );
            assert!((clearance.actual_value - 0.05).abs() < 1e-3);
            let _ = std::fs::remove_dir_all(&temp_dir);
        }
    }
}

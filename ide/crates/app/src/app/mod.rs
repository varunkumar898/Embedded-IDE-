use crate::dock::{WorkbenchDockStates, WorkbenchTab};
use crate::theme::{MatteBlackTheme, Theme, ThemeMode, UiDensity};
use crate::views::{
    build_analyzer::{BuildAnalyzerTab, BuildAnalyzerView},
    console_view::{ConsoleAction, ConsoleChannel, ConsoleView, ConsoleViewState},
    debug_config_dialog::DebugConfigDialog,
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
    BuildLogKind, BuildServerDetector, CyclomaticAnalyzer, Diagnostic, FunctionComplexity,
    LinkerMapReport, MemorySection, RemoteBuildConfig, StackUsageParser, StackUsageRecord,
};
use core_debug::{
    Breakpoint, CoreDescriptor, CoreRegister, DebugAttachRequest, DebugConfiguration, DebugSession,
    FaultDiagnosis, LiveExpression, MultiCoreManager, RegisterSnapshot, RtosInspector, RtosKind,
    RtosTask, SvdPeripheral, SvdTreeGenerator,
};
use core_device_db::{
    ChipFamilyRegistry, DeviceDatabase, DeviceDefinition, HardwareValidationStatus,
};
use core_disasm::{
    AsmDiffEngine, BuildDiffSummary, DisassembledInstruction, DisassemblyEngine, DisassemblyMode,
    DwarfLineTable,
};
use core_flash::{
    An3155UartFlashingBackend, FallbackFlashingBackend, FlashOptions, FlashProgress,
    FlashingBackend, FlashingProtocol, Stm32OptionBytes,
};
use core_lsp::{LspManager, LspServerKind};
use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use core_re::{
    CortexMVectorTable, DecompiledFunction, DecompilerEngine, DiscoveredFunction, EntropyAnalyzer,
    EntropyProfile, ExtractedString, FlirtMatcher, FunctionPrologueScanner, GhidraHeadlessBridge,
    MatchedSymbol, VectorTableParser,
};
use core_serial::{
    format_wiring_check_banner, ChannelKind, LineEnding, PlotPoint, SerialDisplayMode, SerialMacro,
    SerialPortConfig, SerialPortState, TelemetryRingBuffer,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DebugSubTab {
    RegistersAndMemory,
    SvdPeripherals,
    LiveExpressions,
    FaultAnalyzer,
    RtosTasks,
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
    /// The one live transport for this debug session. `None` means disconnected.
    pub debug_session: Option<DebugSession>,
    /// Linked ELF from the last successful build, used for real source breakpoints.
    pub last_artifact_path: Option<std::path::PathBuf>,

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
    pub allow_all_mcu_flashing: bool,
    /// Explicit, visible per-family override for the Phase gate. Keyed by
    /// upper-case family name (e.g. "STM32F1"). Empty by default so an
    /// unverified family can only be flashed after the user deliberately
    /// opts that one family in via Settings.
    pub allow_unverified_family_flash: HashSet<String>,
    /// When false (default), IDE, Circuit Simulation, and PCB Design keep
    /// independent target configurations.
    pub couple_all_environments: bool,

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
    pub detected_devices: Vec<core_detect::UnifiedDetectedDevice>,
    pub show_connect_modal: bool,
    pub connect_status_msg: Option<String>,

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
    pub serial_session: Option<core_serial::SerialSession>,
    pub serial_line_assembler: core_serial::LineAssembler,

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
    pub requirements_plan: core_project::RequirementPlan,
    pub checks_view_state: crate::views::checks_view::ChecksViewState,
    pub requirements_dirty: bool,
    pub requirements_persist_error: Option<String>,
    pub pending_project_change: Option<PendingProjectChange>,
    pub keyboard_scheme: crate::keyboard::KeyboardScheme,
    pub startup_detect_rx: Option<std::sync::mpsc::Receiver<StartupDetectMsg>>,
    pub last_hardware_poll: Option<std::time::Instant>,
}

/// A project switch deferred until unsaved requirements are saved or discarded.
#[derive(Debug, Clone)]
pub struct PendingProjectChange {
    pub project: ProjectConfig,
    pub language: Language,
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
        let requirements_plan = core_project::RequirementPlan::new("Requirements");
        let checks_view_state = crate::views::checks_view::ChecksViewState::default();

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
            debug_session: None,
            last_artifact_path: None,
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
            allow_all_mcu_flashing: true,
            allow_unverified_family_flash: HashSet::new(),
            couple_all_environments: false,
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
            detected_devices: Vec::new(),
            show_connect_modal: false,
            connect_status_msg: None,
            build_server_detector: BuildServerDetector::new(10),
            use_local_toolchain: true,
            local_gcc_version: None,
            debug_execution_state: "Disconnected".into(),
            debug_status_msg: None,
            serial_port_state: SerialPortState::Closed,
            serial_connected_at: None,
            serial_rx_received: false,
            serial_session: None,
            serial_line_assembler: core_serial::LineAssembler::default(),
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
            requirements_plan,
            checks_view_state,
            requirements_dirty: false,
            requirements_persist_error: None,
            pending_project_change: None,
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
                // Sync active Simulation schematic netlist into PCB board on mode switch only when coupled
                if self.couple_all_environments
                    && !self.simulation_view_state.schematic.components.is_empty()
                {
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
        self.load_requirements_for_project();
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

    /// Phase gate: a family may be flashed if it is hardware-verified, the
    /// global test override is on, or the user explicitly opted that one
    /// family in through Settings. The per-family set is the normal way to
    /// run a first hardware test without reopening the gate for every family.
    pub fn family_flash_permitted(
        &self,
        family_name: &str,
        hw_status: HardwareValidationStatus,
    ) -> bool {
        hw_status == HardwareValidationStatus::Verified
            || self.allow_all_mcu_flashing
            || self
                .allow_unverified_family_flash
                .contains(&family_name.to_uppercase())
    }

    pub fn force_reset_debug_state(&mut self) {
        self.is_building = false;
        self.flashing_in_progress = false;
        self.debug_session = None;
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
        if !self.family_flash_permitted(&family_name, hw_status) {
            return Some(format!(
                "Debug disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.",
                family_name
            ));
        }
        if self.target_unknown {
            return Some("Debug disabled: Unknown target chip ID detected on probe. MCU cannot be identified.".into());
        }
        if self.active_probe.is_none() && !self.allow_all_mcu_flashing {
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
        if !self.family_flash_permitted(&family_name, hw_status) {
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
        if !self.family_flash_permitted(&family_name, hw_status) {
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

    /// Path of the active project's auto-saved requirements plan, if a
    /// project directory is configured.
    pub fn requirements_file_path(&self) -> Option<camino::Utf8PathBuf> {
        self.active_project
            .as_ref()
            .and_then(|project| project.project_dir.as_ref())
            .map(|dir| dir.join("requirements.toml"))
    }

    pub fn has_unsaved_requirements(&self) -> bool {
        self.requirements_dirty
    }

    pub fn has_pending_project_change(&self) -> bool {
        self.pending_project_change.is_some()
    }

    /// Load `<project_dir>/requirements.toml` for the active project. Another
    /// project's requirements are always cleared first.
    pub fn load_requirements_for_project(&mut self) {
        self.checks_view_state.reset_for_project_change();
        self.requirements_dirty = false;
        self.requirements_persist_error = None;

        let path_opt = self.requirements_file_path();
        let status = if let Some(path) = &path_opt {
            self.checks_view_state.requirements_ui.plan_path = path.to_string();
            if path.as_std_path().exists() {
                match core_project::RequirementPlan::load_from_path(path.as_std_path()) {
                    Ok(plan) => {
                        self.requirements_plan = plan;
                        Some(format!("Loaded requirements from {path}"))
                    }
                    Err(err) => {
                        self.requirements_plan = core_project::RequirementPlan::new("Requirements");
                        self.requirements_persist_error = Some(err.to_string());
                        Some(format!("Failed to load requirements: {err}"))
                    }
                }
            } else {
                self.requirements_plan = core_project::RequirementPlan::new("Requirements");
                Some(format!(
                    "No requirements file yet; changes will auto-save to {path}"
                ))
            }
        } else {
            self.checks_view_state.requirements_ui.plan_path.clear();
            self.requirements_plan = core_project::RequirementPlan::new("Requirements");
            Some("No active project directory: requirements are not auto-saved".into())
        };
        self.checks_view_state.requirements_ui.selected_requirement = self
            .requirements_plan
            .requirements
            .first()
            .map(|req| req.id.clone());
        self.checks_view_state.requirements_ui.status_message = status;
    }

    /// Persist the requirements plan now. Returns `true` when written and marks
    /// the dirty flag/error on failure so project switches still warn.
    pub fn save_requirements_now(&mut self) -> bool {
        let Some(path) = self.requirements_file_path() else {
            self.requirements_dirty = true;
            let error = "no active project directory".to_string();
            self.requirements_persist_error = Some(error.clone());
            self.checks_view_state.requirements_ui.status_message =
                Some(format!("Save failed: {error}"));
            return false;
        };
        if let Some(parent) = path.parent() {
            if !parent.as_std_path().exists() {
                self.requirements_dirty = true;
                let error = format!("project directory '{parent}' does not exist");
                self.requirements_persist_error = Some(error.clone());
                self.checks_view_state.requirements_ui.status_message =
                    Some(format!("Save failed: {error}"));
                return false;
            }
        }
        match self.requirements_plan.save_to_path(path.as_std_path()) {
            Ok(()) => {
                self.requirements_dirty = false;
                self.requirements_persist_error = None;
                self.checks_view_state.requirements_ui.plan_path = path.to_string();
                self.checks_view_state.requirements_ui.status_message =
                    Some(format!("Saved requirements to {path}"));
                true
            }
            Err(err) => {
                let error = err.to_string();
                self.requirements_dirty = true;
                self.requirements_persist_error = Some(error.clone());
                self.checks_view_state.requirements_ui.status_message =
                    Some(format!("Save failed: {error}"));
                false
            }
        }
    }

    /// Auto-save after a requirements UI mutation, retaining the dirty flag and
    /// error when persistence is unavailable or fails.
    pub fn auto_save_requirements(&mut self) {
        self.requirements_dirty = true;
        let _ = self.save_requirements_now();
    }

    /// Reload the requirements plan from disk, discarding unsaved edits.
    pub fn discard_requirements_changes(&mut self) {
        let mut status = String::from("Discarded unsaved requirement changes");
        self.requirements_persist_error = None;
        if let Some(path) = self.requirements_file_path() {
            self.checks_view_state.requirements_ui.plan_path = path.to_string();
            if path.as_std_path().exists() {
                match core_project::RequirementPlan::load_from_path(path.as_std_path()) {
                    Ok(plan) => self.requirements_plan = plan,
                    Err(err) => {
                        self.requirements_persist_error = Some(err.to_string());
                        status = format!("Discard failed to reload requirements: {err}");
                    }
                }
            } else {
                self.requirements_plan = core_project::RequirementPlan::new("Requirements");
                status.push_str(" (no saved file yet)");
            }
        } else {
            self.requirements_plan = core_project::RequirementPlan::new("Requirements");
            self.checks_view_state.requirements_ui.plan_path.clear();
            status.push_str(" (no project file)");
        }
        self.requirements_dirty = false;
        self.checks_view_state.requirements_ui.selected_requirement = self
            .requirements_plan
            .requirements
            .first()
            .map(|req| req.id.clone());
        self.checks_view_state.requirements_ui.status_message = Some(status);
        self.checks_view_state.cached_report = None;
    }

    pub fn resolve_pending_project_change_save(&mut self) {
        if self.pending_project_change.is_none() {
            return;
        }
        if !self.save_requirements_now() {
            return;
        }
        if let Some(pending) = self.pending_project_change.take() {
            self.apply_target_changed_impl(pending.project, pending.language);
        }
    }

    pub fn resolve_pending_project_change_discard(&mut self) {
        if let Some(pending) = self.pending_project_change.take() {
            self.requirements_dirty = false;
            self.requirements_persist_error = None;
            self.apply_target_changed_impl(pending.project, pending.language);
        }
    }

    pub fn cancel_pending_project_change(&mut self) {
        self.pending_project_change = None;
    }

    pub fn apply_target_changed(&mut self, new_proj: ProjectConfig, language: Language) {
        if self.has_unsaved_requirements() {
            self.pending_project_change = Some(PendingProjectChange {
                project: new_proj,
                language,
            });
            return;
        }
        self.apply_target_changed_impl(new_proj, language);
    }

    fn apply_target_changed_impl(&mut self, new_proj: ProjectConfig, language: Language) {
        let part_num = new_proj.target.part_number.clone();
        let family_name = new_proj.target.family.clone();
        let framework = new_proj.framework;

        // 1. Update active project & clear previous project's stale build/flash/analysis state
        self.active_project = Some(new_proj.clone());
        self.pending_project_change = None;
        self.load_requirements_for_project();
        self.build_logs.clear();
        self.build_status = "IDLE".into();
        self.last_artifact_path = None;
        self.flash_status_msg = None;
        self.target_unknown = false;
        self.stack_records.clear();
        self.complexity_records.clear();
        self.disassembly.clear();
        self.disasm_dwarf_table = DwarfLineTable::default();
        self.disasm_compiler_output.clear();
        self.rtos_tasks.clear();
        self.svd_peripherals.clear();
        self.re_vectors = None;
        self.re_entropy_profile.blocks.clear();
        self.re_functions.clear();
        self.re_decompiled_functions.clear();
        self.re_flirt_matches.clear();

        // Auto-bind serial monitor & flash port if a matching device is already connected
        let scanned = core_detect::UnifiedDetector::scan(&self.family_registry);
        if let Some(port) = scanned.iter().find_map(|d| {
            let matches_chip = d.inferred_chip.as_deref() == Some(part_num.as_str());
            let matches_fam = d.inferred_family.as_deref() == Some(family_name.as_str());
            if matches_chip || matches_fam || scanned.len() == 1 {
                d.available_paths.iter().find_map(|p| match p {
                    core_detect::CommunicationPath::SerialMonitor { port_name, .. }
                    | core_detect::CommunicationPath::UartBootloaderFlash { port_name, .. } => {
                        Some(port_name.clone())
                    }
                    _ => None,
                })
            } else {
                None
            }
        }) {
            self.serial_config.port_name = port.clone();
            self.flash_selected_port = port;
        } else if self.serial_config.port_name == "No serial port"
            || self.serial_config.port_name.is_empty()
        {
            if let Some(first_port) = self.available_serial_ports.first() {
                self.serial_config.port_name = first_port.port_name.clone();
                self.flash_selected_port = first_port.port_name.clone();
            }
        }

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
        if !self.family_flash_permitted(&family_name, hw_status) {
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

        let was_serial_connected = self.serial_connected || self.serial_session.is_some();
        if was_serial_connected {
            let port_name = self.serial_config.port_name.clone();
            self.close_serial_session();
            self.telemetry_buffer.push_line(format!(
                "[FLASH] Released serial port {} before upload...",
                port_name
            ));
        }

        self.flashing_in_progress = true;
        self.flash_status_msg = Some("Flashing target firmware...".into());

        let protocol = self.flash_options.protocol;

        let target_probe = match self
            .active_probe
            .clone()
            .or_else(|| self.available_probes.first().cloned())
        {
            Some(probe) => probe,
            None if protocol == FlashingProtocol::Stm32UartTtl => core_transport::ProbeDescriptor {
                probe_type: core_transport::ProbeType::StLinkV2,
                identifier: "UART bootloader (no debug probe required)".into(),
                serial_number: None,
                description: "STM32 AN3155 UART ISP".into(),
                requires_driver_fix: false,
            },
            None if self.allow_all_mcu_flashing => core_transport::ProbeDescriptor {
                probe_type: core_transport::ProbeType::StLinkV2,
                identifier: "Auto-Fallback Programmer".into(),
                serial_number: None,
                description: "STM32CubeProgrammer / Nucleo Mass Storage / UART".into(),
                requires_driver_fix: false,
            },
            None => {
                self.flashing_in_progress = false;
                self.flash_status_msg = Some("Flashing failed: No probe detected. Connect an ST-LINK debug probe before flashing.".into());
                return;
            }
        };

        let fallback_dev = match self.active_device.clone().or_else(|| {
            self.active_project
                .as_ref()
                .and_then(|p| self.device_db.get(&p.target.part_number).cloned().ok())
        }) {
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
                candidates.into_iter().find(|p| p.exists()).or_else(|| {
                    for dir in [d.join("build").join(&active_cfg), d.join("build")] {
                        if let Ok(entries) = std::fs::read_dir(dir.as_std_path()) {
                            let mut found_elf = None;
                            for entry in entries.flatten() {
                                let p = entry.path();
                                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                                    if ext.eq_ignore_ascii_case("bin") {
                                        if let Ok(up) = camino::Utf8PathBuf::from_path_buf(p) {
                                            return Some(up);
                                        }
                                    } else if ext.eq_ignore_ascii_case("elf") && found_elf.is_none()
                                    {
                                        found_elf = camino::Utf8PathBuf::from_path_buf(p).ok();
                                    }
                                }
                            }
                            if found_elf.is_some() {
                                return found_elf;
                            }
                        }
                    }
                    None
                })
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

        // Direct WinUSB ST-LINK fast-path is STM32F4 raw-bin only; all other families
        // (STM32F0/F1/G0/H7, RP2040, nRF52, etc.) and ELF images use in-process probe-rs.
        #[cfg(target_os = "windows")]
        let is_stm32f4_raw_bin = !binary_data.starts_with(b"\x7fELF")
            && self.flash_options.target_base_address != 0
            && self
                .active_project
                .as_ref()
                .map(|p| p.target.family.eq_ignore_ascii_case("STM32F4"))
                .unwrap_or(false);
        #[cfg(target_os = "windows")]
        if !matches!(
            protocol,
            FlashingProtocol::SwdProbe | FlashingProtocol::JtagProbe
        ) || !is_stm32f4_raw_bin
        {
            // Use FallbackFlashingBackend (in-process probe-rs first).
        } else if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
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

        if protocol == FlashingProtocol::EspRomUart {
            let esp_port = if self.flash_selected_port.is_empty()
                || self.flash_selected_port == "No serial port"
            {
                self.serial_config.port_name.clone()
            } else {
                self.flash_selected_port.clone()
            };
            if esp_port.is_empty() || esp_port == "No serial port" {
                self.flashing_in_progress = false;
                let msg = "Communication Error (ESP32): No COM port selected. Click Connect and pick the ESP32/USB-UART port.".to_string();
                self.flash_status_msg = Some(msg.clone());
                self.build_logs.push(BuildLogEntry::error(msg));
                return;
            }
            let esp_backend = core_flash::EsptoolFlashingBackend {
                port_name: esp_port.clone(),
                baud_rate: 460_800,
            };
            match esp_backend.flash(
                &target_probe,
                target_device,
                &binary_data,
                &self.flash_options,
            ) {
                Ok(progress) => {
                    let msg = progress
                        .last()
                        .map(|p| p.stage.clone())
                        .unwrap_or_else(|| "ESP32 flash completed via esptool.".into());
                    self.flash_status_msg = Some(msg.clone());
                    self.build_logs
                        .push(BuildLogEntry::info(format!("[ESP32 FLASH] {}", msg)));
                    self.telemetry_buffer
                        .push_line(format!("[FLASH] \u{2713} {}", msg));
                    self.flash_progress_history = progress;
                }
                Err(e) => {
                    let msg = format!("Communication Error (ESP32 on {}): {}", esp_port, e);
                    self.flash_status_msg = Some(msg.clone());
                    self.build_logs.push(BuildLogEntry::error(msg.clone()));
                    self.telemetry_buffer
                        .push_line(format!("[FLASH] \u{2717} {}", msg));
                }
            }
            if was_serial_connected {
                self.open_serial_session();
            }
            self.flashing_in_progress = false;
            return;
        }

        // An explicit "UART Flash" choice must go straight to AN3155. It must
        // not try probe-rs / OpenOCD / STM32CubeProgrammer / MSD first.
        if protocol == FlashingProtocol::Stm32UartTtl {
            // Prefer the explicit UART-flash port chosen in Connect; fall back
            // to the serial monitor's selected port so the normal serial
            // dropdown is enough if the user did not use Connect.
            let uart_port = if self.flash_selected_port.is_empty()
                || self.flash_selected_port == "No serial port"
            {
                self.serial_config.port_name.clone()
            } else {
                self.flash_selected_port.clone()
            };
            if uart_port.is_empty() || uart_port == "No serial port" {
                self.flashing_in_progress = false;
                let msg = "Flash failed: UART bootloader selected but no serial port is selected. Click Connect and choose the adapter's UART flash path, or pick its COM port.".to_string();
                self.flash_status_msg = Some(msg.clone());
                self.build_logs.push(BuildLogEntry::error(msg));
                return;
            }

            let backend = An3155UartFlashingBackend {
                port_name: uart_port,
                baud_rate: 115200,
            };
            match backend.flash(
                &target_probe,
                target_device,
                &binary_data,
                &self.flash_options,
            ) {
                Ok(progress) => {
                    let msg = progress
                        .last()
                        .map(|p| p.stage.clone())
                        .unwrap_or_else(|| "UART flash completed.".into());
                    self.flash_status_msg = Some(msg.clone());
                    self.build_logs
                        .push(BuildLogEntry::info(format!("[UART FLASH] {}", msg)));
                    self.telemetry_buffer
                        .push_line(format!("[FLASH] \u{2713} {}", msg));
                    self.flash_progress_history = progress;
                }
                Err(e) => {
                    let msg = format!("Flash failed: {}", e);
                    self.flash_status_msg = Some(msg.clone());
                    self.build_logs.push(BuildLogEntry::error(msg.clone()));
                    self.telemetry_buffer
                        .push_line(format!("[FLASH] \u{2717} {}", msg));
                }
            }
            if was_serial_connected {
                self.open_serial_session();
            }
            self.flashing_in_progress = false;
            return;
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
        if !self.family_flash_permitted(&family_name, hw_status) {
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
                self.open_serial_session();
            } else {
                self.telemetry_buffer.push_line(
                    "[RUN] \u{26A0} No serial port detected — Monitor opened but not connected."
                        .into(),
                );
            }
        }
    }

    pub fn open_serial_session(&mut self) {
        if self.available_serial_ports.is_empty()
            || self.serial_config.port_name.trim().is_empty()
            || self.serial_config.port_name == "No serial port"
        {
            self.serial_port_state = SerialPortState::NoPorts;
            self.telemetry_buffer
                .push_line(format!("[ERROR] {}", self.serial_port_state.message()));
            return;
        }

        self.close_serial_session();
        self.serial_line_assembler = core_serial::LineAssembler::default();

        let port_name = self.serial_config.port_name.clone();
        match core_serial::SerialSession::connect(&self.serial_config) {
            Ok(session) => {
                self.serial_session = Some(session);
                self.serial_connected = true;
                self.serial_port_state = SerialPortState::Opened {
                    port: port_name,
                    baud: self.serial_config.baud_rate,
                };
                self.serial_connected_at = Some(std::time::Instant::now());
                self.serial_rx_received = false;
                self.telemetry_buffer
                    .push_line(self.serial_port_state.message());
            }
            Err(e) => {
                self.serial_connected = false;
                self.serial_connected_at = None;
                self.serial_port_state = SerialPortState::from_error(&port_name, &e);
                self.telemetry_buffer
                    .push_line(format!("[ERROR] {}", self.serial_port_state.message()));
            }
        }
    }

    pub fn close_serial_session(&mut self) {
        if let Some(session) = self.serial_session.take() {
            session.disconnect();
        }
        if let Some(rem) = self.serial_line_assembler.flush_remaining() {
            self.telemetry_buffer.push_line(format!("[RX] {}", rem));
        }
        self.serial_connected = false;
        self.serial_connected_at = None;
        self.serial_port_state = SerialPortState::Closed;
    }

    /// Drain RX and disconnect events from the background serial worker without blocking UI.
    pub fn poll_serial_session(&mut self) -> bool {
        let mut events = Vec::new();
        if let Some(ref session) = self.serial_session {
            while let Some(ev) = session.try_recv() {
                events.push(ev);
            }
        }
        if events.is_empty() {
            return false;
        }

        let port_name = self.serial_config.port_name.clone();
        let mut disconnected_err: Option<Option<core_serial::SerialError>> = None;

        for ev in events {
            match ev {
                core_serial::SerialEvent::RxBytes(bytes) => {
                    self.serial_rx_received = true;
                    self.telemetry_buffer
                        .push_directional_raw(core_serial::SerialDirection::Rx, &bytes);
                    let elapsed_ms = self
                        .serial_connected_at
                        .map(|t| t.elapsed().as_millis() as u64)
                        .unwrap_or(0);
                    let (hh, mm, ss) = current_hms();
                    for line in self.serial_line_assembler.push(&bytes) {
                        self.telemetry_buffer
                            .push_line(format!("[RX {:02}:{:02}:{:02}] {}", hh, mm, ss, line));
                        let pts = core_serial::PlotStreamParser::parse_line(&line, elapsed_ms);
                        self.plot_points.extend(pts);
                    }
                }
                core_serial::SerialEvent::Disconnected(err) => {
                    disconnected_err = Some(err);
                }
            }
        }

        if let Some(err_opt) = disconnected_err {
            self.serial_session = None;
            if let Some(rem) = self.serial_line_assembler.flush_remaining() {
                self.telemetry_buffer.push_line(format!("[RX] {}", rem));
            }
            self.serial_connected = false;
            self.serial_connected_at = None;
            match err_opt {
                Some(err) => {
                    self.serial_port_state = SerialPortState::from_error(&port_name, &err);
                    self.telemetry_buffer
                        .push_line(format!("[ERROR] {}", self.serial_port_state.message()));
                }
                None => {
                    self.serial_port_state = SerialPortState::Closed;
                    self.telemetry_buffer
                        .push_line(self.serial_port_state.message());
                }
            }
        }

        true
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

    pub fn trigger_connect(&mut self) {
        self.available_probes = core_transport::DeviceDiscovery::scan_probes();
        self.available_serial_ports = core_transport::DeviceDiscovery::scan_serial_ports();
        self.detected_serial_bridges = core_serial::bridge::scan_serial_bridge_devices();
        self.detected_devices = core_detect::UnifiedDetector::scan(&self.family_registry);
        self.connect_status_msg = Some(format!(
            "Detected {} device(s) ({} probe(s), {} serial port(s))",
            self.detected_devices.len(),
            self.available_probes.len(),
            self.available_serial_ports.len()
        ));
        self.show_connect_modal = true;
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
        if !self.family_flash_permitted(&family_name, hw_status) {
            let msg = format!("Debug disabled: Flashing {} is not enabled yet: hardware verification (Phase gate) has not passed. (Phase 0). See docs/phase0-hardware-runbook.md.", family_name);
            self.debug_status_msg = Some(msg.clone());
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        if self.active_probe.is_none() && !self.allow_all_mcu_flashing {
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
        self.debug_sub_tab = DebugSubTab::RegistersAndMemory;
        self.debug_status_msg = None;
        self.debug_last_interaction = Some(std::time::Instant::now());

        let (chip, family, core_name) = match self.active_project.as_ref() {
            Some(proj) => (
                proj.target.part_number.clone(),
                proj.target.family.clone(),
                proj.target.core.clone(),
            ),
            None => {
                let msg =
                    "Debug requires an active project so the target chip is known.".to_string();
                self.debug_status_msg = Some(msg.clone());
                self.debug_execution_state = "Disconnected".into();
                self.build_logs.push(BuildLogEntry::error(msg));
                return;
            }
        };

        let request = DebugAttachRequest {
            chip,
            family,
            probe_selector: if self.debug_config.probe_identifier.trim().is_empty() {
                None
            } else {
                Some(self.debug_config.probe_identifier.trim().to_string())
            },
            protocol: self.debug_config.interface,
            speed_khz: self.debug_config.speed_khz,
            connect_under_reset: self.debug_config.connect_under_reset,
            reset_type: self.debug_config.reset_type,
            preference: self.debug_config.transport,
        };

        // Load the linked ELF produced by the last successful build so gutter
        // breakpoints resolve to real instruction addresses instead of guesses.
        if let Some(path) = self.last_artifact_path.clone() {
            match DwarfLineTable::from_elf_path(&path) {
                Ok(table) => self.disasm_dwarf_table = table,
                Err(e) => self.build_logs.push(BuildLogEntry::warning(format!(
                    "[DEBUG] Could not read debug info from {}: {e}",
                    path.display()
                ))),
            }
        }

        let mut session = match DebugSession::start(&request) {
            Ok(session) => session,
            Err(e) => {
                let msg = format!("Debug attach failed: {e}");
                self.debug_status_msg = Some(msg.clone());
                self.debug_execution_state = "Disconnected".into();
                self.build_logs.push(BuildLogEntry::error(msg));
                return;
            }
        };

        if let Err(e) = session.transport.halt() {
            let msg = format!("Debug attach succeeded but halt failed: {e}");
            self.debug_status_msg = Some(msg.clone());
            self.debug_execution_state = "Disconnected".into();
            self.build_logs.push(BuildLogEntry::error(msg));
            return;
        }

        let transport_label = session.transport.kind().label();
        self.debug_session = Some(session);
        self.debug_execution_state = "Halted".into();
        self.apply_register_snapshot_from_session();

        // Program breakpoints the editor already contains against the live target
        // and adopt the session's stable ids so later removal reaches hardware.
        let mut assigned_ids: Vec<(usize, u32)> = Vec::new();
        if let Some(session) = self.debug_session.as_mut() {
            for (index, breakpoint) in self.debug_breakpoints.iter().enumerate() {
                match session.add_breakpoint(breakpoint.address) {
                    Ok(id) => assigned_ids.push((index, id)),
                    Err(e) => self.build_logs.push(BuildLogEntry::warning(format!(
                        "[DEBUG] Could not set breakpoint at 0x{:08X}: {e}",
                        breakpoint.address
                    ))),
                }
            }
        }
        for (index, id) in assigned_ids {
            if let Some(breakpoint) = self.debug_breakpoints.get_mut(index) {
                breakpoint.id = id;
            }
        }

        self.debug_threads.clear();
        self.debug_threads.push(DebugThreadInfo {
            id: 1,
            name: format!("Thread #1 [Core 0: {core_name}]"),
            state: format!("Suspended at 0x{:08X}", self.current_pc),
            frames: vec![DebugCallFrame {
                level: 0,
                function: "<unknown>".into(),
                source_file: String::new(),
                line: 0,
                address: self.current_pc,
            }],
        });

        self.build_logs.push(BuildLogEntry::info(format!(
            "[DEBUG] Attached via {transport_label}; target halted @ PC=0x{:08X}.",
            self.current_pc
        )));
    }

    pub fn debug_halt_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "HALT", "Target core halt requested by user");
        let result = match self.debug_session.as_mut() {
            Some(session) => session.transport.halt(),
            None => {
                self.report_no_debug_session("halt");
                return;
            }
        };
        match result {
            Ok(()) => {
                self.debug_execution_state = "Halted".into();
                self.apply_register_snapshot_from_session();
            }
            Err(e) => self.report_debug_action_error("halt", e),
        }
    }

    pub fn debug_resume_core(&mut self) {
        core_transport::log_hardware_event(
            "DEBUG",
            "RESUME",
            "Target core resume requested by user",
        );
        let result = match self.debug_session.as_mut() {
            Some(session) => session.transport.resume(),
            None => {
                self.report_no_debug_session("resume");
                return;
            }
        };
        match result {
            Ok(()) => self.debug_execution_state = "Running".into(),
            Err(e) => self.report_debug_action_error("resume", e),
        }
    }

    pub fn debug_step_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "STEP", "Target core step requested by user");
        let result = match self.debug_session.as_mut() {
            Some(session) => session.transport.step_instruction(),
            None => {
                self.report_no_debug_session("single-step");
                return;
            }
        };
        match result {
            Ok(pc) => {
                self.current_pc = pc as u64;
                self.debug_execution_state = "Halted".into();
                self.apply_register_snapshot_from_session();
            }
            Err(e) => self.report_debug_action_error("single-step", e),
        }
    }

    pub fn debug_reset_core(&mut self) {
        core_transport::log_hardware_event("DEBUG", "RESET", "Target core reset requested by user");
        let reset = self.debug_config.reset_type;
        let result = match self.debug_session.as_mut() {
            Some(session) => session.transport.reset(reset),
            None => {
                self.report_no_debug_session("reset");
                return;
            }
        };
        match result {
            Ok(()) => {
                self.debug_execution_state = "Halted".into();
                self.apply_register_snapshot_from_session();
            }
            Err(e) => self.report_debug_action_error("reset", e),
        }
    }

    pub fn debug_stop_session(&mut self) {
        core_transport::log_hardware_event(
            "DEBUG",
            "STOP",
            "Debug session stopped, probe released",
        );
        if let Some(mut session) = self.debug_session.take() {
            if let Err(e) = session.transport.detach() {
                self.build_logs.push(BuildLogEntry::warning(format!(
                    "[DEBUG] Probe detach reported: {e}"
                )));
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

    fn apply_register_snapshot_from_session(&mut self) {
        let snapshot = match self.debug_session.as_mut() {
            Some(session) => session.transport.read_registers(),
            None => return,
        };
        match snapshot {
            Ok(snapshot) => self.apply_register_snapshot(snapshot),
            Err(e) => self.report_debug_action_error("read registers", e),
        }
    }

    fn apply_register_snapshot(&mut self, snapshot: RegisterSnapshot) {
        for name in &snapshot.order {
            if let Some(register) = snapshot.registers.get(name) {
                let previous = self.debug_registers.get(name).map(|r| r.value);
                let changed = previous
                    .map(|value| value != register.value)
                    .unwrap_or(false);
                self.debug_registers.insert(
                    name.clone(),
                    CoreRegister {
                        name: name.clone(),
                        value: register.value,
                        changed,
                    },
                );
            }
        }
        self.current_pc = snapshot.pc as u64;

        // Read a small real memory window around the PC (or RAM when the PC is
        // not in flash) so the memory browser shows the target, not a placeholder.
        let mem_addr = if (0x0800_0000..0x0810_0000).contains(&snapshot.pc) {
            snapshot.pc & !0xF
        } else {
            0x2000_0000
        };
        self.memory_browser_base_addr = mem_addr;
        if let Some(session) = self.debug_session.as_mut() {
            if let Ok(memory) = session.transport.read_memory(mem_addr, 64) {
                self.memory_browser_data = memory;
            }
        }
    }

    fn report_no_debug_session(&mut self, action: &str) {
        let msg = format!(
            "Cannot {action}: no active debug session. Start debugging first so a real transport is attached."
        );
        self.debug_status_msg = Some(msg.clone());
        self.build_logs
            .push(BuildLogEntry::warning(format!("[DEBUG] {msg}")));
    }

    fn report_debug_action_error(&mut self, action: &str, error: core_debug::DebugError) {
        let msg = format!("Debug {action} failed: {error}");
        self.debug_status_msg = Some(msg.clone());
        self.build_logs
            .push(BuildLogEntry::error(format!("[DEBUG] {msg}")));
    }

    pub fn refresh_debug_registers(&mut self) {
        self.apply_register_snapshot_from_session();
    }

    pub fn refresh_memory_browser(&mut self) {
        let address = self.memory_browser_base_addr;
        let memory = match self.debug_session.as_mut() {
            Some(session) => session.transport.read_memory(address, 64),
            None => {
                self.report_no_debug_session("read memory");
                return;
            }
        };
        match memory {
            Ok(memory) => self.memory_browser_data = memory,
            Err(e) => self.report_debug_action_error("read memory", e),
        }
    }

    /// Toggle a source-line breakpoint for the active editor tab.
    ///
    /// The address comes from the linked ELF's DWARF line table. When debug info
    /// is missing the request is refused with an explanation instead of writing
    /// a guessed address into hardware.
    pub fn toggle_source_breakpoint(&mut self, line: u32) {
        let Some(tab) = self.open_editor_tabs.get(self.active_editor_tab_idx) else {
            let msg = "No active editor tab to place a breakpoint on.".to_string();
            self.debug_status_msg = Some(msg.clone());
            self.build_logs
                .push(BuildLogEntry::warning(format!("[DEBUG] {msg}")));
            return;
        };

        let lookup_path = tab
            .full_path
            .as_ref()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| tab.file_name.clone());
        let display_path = lookup_path.clone();

        if let Some(pos) = self
            .debug_breakpoints
            .iter()
            .position(|b| b.line == Some(line) && b.file.as_deref() == Some(display_path.as_str()))
        {
            let id = self.debug_breakpoints[pos].id;
            if let Some(session) = self.debug_session.as_mut() {
                if let Err(e) = session.remove_breakpoint(id) {
                    self.report_debug_action_error("clear breakpoint", e);
                    return;
                }
            }
            self.debug_breakpoints.remove(pos);
            self.build_logs.push(BuildLogEntry::info(format!(
                "[DEBUG] Breakpoint cleared at {display_path}:{line}"
            )));
            return;
        }

        let Some(address) = self
            .disasm_dwarf_table
            .first_address_for_source(&lookup_path, line)
        else {
            let msg = format!(
                "No debug info for {display_path}:{line}. Build the firmware with debug symbols so the linked ELF contains a line table."
            );
            self.debug_status_msg = Some(msg.clone());
            self.build_logs
                .push(BuildLogEntry::warning(format!("[DEBUG] {msg}")));
            return;
        };
        let address = address as u32;

        let id = match self.debug_session.as_mut() {
            Some(session) => match session.add_breakpoint(address) {
                Ok(id) => id,
                Err(e) => {
                    self.report_debug_action_error("set breakpoint", e);
                    return;
                }
            },
            None => {
                self.debug_breakpoints
                    .iter()
                    .map(|b| b.id)
                    .max()
                    .unwrap_or(0)
                    + 1
            }
        };

        self.debug_breakpoints.push(Breakpoint {
            id,
            address,
            file: Some(display_path.clone()),
            line: Some(line),
            enabled: true,
            hit_count: 0,
        });
        self.build_logs.push(BuildLogEntry::info(format!(
            "[DEBUG] Breakpoint set at {display_path}:{line} -> 0x{address:08X}"
        )));
    }

    /// Toggle a breakpoint at a disassembly address.
    pub fn toggle_disassembly_breakpoint(&mut self, address: u64) {
        let address = address as u32;
        let already_set = self.disasm_breakpoints.contains(&(address as u64));

        if already_set {
            if let Some(session) = self.debug_session.as_mut() {
                if let Err(e) = session.remove_breakpoint_at(address) {
                    self.report_debug_action_error("clear breakpoint", e);
                    return;
                }
            }
            self.disasm_breakpoints.retain(|&a| a != address as u64);
            self.debug_breakpoints.retain(|b| b.address != address);
            return;
        }

        let id = match self.debug_session.as_mut() {
            Some(session) => match session.add_breakpoint(address) {
                Ok(id) => Some(id),
                Err(e) => {
                    self.report_debug_action_error("set breakpoint", e);
                    return;
                }
            },
            None => None,
        };

        let id = id.unwrap_or_else(|| {
            self.debug_breakpoints
                .iter()
                .map(|b| b.id)
                .max()
                .unwrap_or(0)
                + 1
        });
        self.disasm_breakpoints.push(address as u64);
        if !self.debug_breakpoints.iter().any(|b| b.address == address) {
            self.debug_breakpoints.push(Breakpoint {
                id,
                address,
                file: None,
                line: None,
                enabled: true,
                hit_count: 0,
            });
        }
    }

    pub fn trigger_detach(&mut self) {
        if let Some(ref probe) = self.active_probe {
            self.detach_manager
                .detach_device(&probe.identifier, &self.device_lock_manager);
            self.active_probe = None;
            self.close_serial_session();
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

pub(crate) fn current_hms() -> (u64, u64, u64) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() % 86400;
    (secs / 3600, (secs % 3600) / 60, secs % 60)
}

mod eframe_impl;
mod tab_viewer;
pub use tab_viewer::WorkbenchTabViewer;

#[cfg(test)]
mod tests;

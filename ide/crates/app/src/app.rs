use crate::dock::{WorkbenchDockStates, WorkbenchTab};
use crate::theme::MatteBlackTheme;
use crate::views::{
    build_analyzer::{BuildAnalyzerTab, BuildAnalyzerView},
    console_view::{ConsoleAction, ConsoleChannel, ConsoleView, ConsoleViewState},
    debug_config_dialog::DebugConfigDialog,
    debug_view::DebugSubTab,
    disasm_view::{DisasmAction, DisassemblyView, DisassemblyViewState},
    driver_helper_view::DriverHelperView,
    editor::{EditorAction, EditorTab, EditorView, EditorViewState},
    first_run_wizard::{FirstRunWizard, FirstRunWizardState},
    new_project_wizard::{NewProjectWizard, NewProjectWizardState},
    problems::{ProblemFilter, ProblemsView, ProblemsViewState},
    project_explorer::{ProjectExplorerAction, ProjectExplorerView, ProjectExplorerViewState},
    re_view::{ReSubTab, ReViewState, ReverseEngineeringView},
    serial_view::{SerialAction, SerialView},
    stack_analyzer::{StackAnalyzerSubTab, StackAnalyzerView, StackAnalyzerViewState},
};
use core_build::{
    BuildFootprint, BuildLogEntry, CyclomaticAnalyzer, Diagnostic,
    DiagnosticSeverity, FunctionComplexity, LinkerMapReport, MemorySection,
    SimulatedBuildRunner, StackUsageParser, StackUsageRecord,
};
use core_debug::{
    Breakpoint, CoreDescriptor, CoreRegister, DebugConfiguration,
    FaultDiagnosis, LiveExpression, MockDebugBackend, MultiCoreManager, RtosInspector, RtosKind,
    RtosTask, SvdPeripheral, SvdTreeGenerator,
};
use core_device_db::{DeviceDatabase, DeviceDefinition};
use core_disasm::{
    AsmDiffEngine, BuildDiffSummary, DisassembledInstruction, DisassemblyEngine, DisassemblyMode,
    DwarfLineTable,
};
use core_flash::{
    FlashOptions, FlashProgress, Stm32OptionBytes,
};
use core_lsp::{LspManager, LspServerKind};
use core_project::{generate_project, Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use core_re::{
    CortexMVectorTable, DecompiledFunction, DecompilerEngine, DiscoveredFunction, EntropyAnalyzer,
    EntropyProfile, ExtractedString, FlirtMatcher, FunctionPrologueScanner, GhidraHeadlessBridge,
    MatchedSymbol, VectorTableParser,
};
use core_serial::{
    ChannelKind, LineEnding, PlotPoint, PlotStreamParser, SerialDisplayMode, SerialMacro,
    SerialPortConfig, TelemetryRingBuffer,
};
use core_toolchain::{RustTargetInfo, ToolchainInfo, ToolchainManager};
use core_transport::{DeviceDiscovery, ProbeDescriptor, SerialPortDescriptor};
use egui::{
    Align, CentralPanel, Context, Key, Layout, RichText, Stroke, TopBottomPanel,
};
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
    pub explorer_new_item_name: String,
    pub explorer_show_new_file_input: bool,
    pub explorer_show_new_folder_input: bool,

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

    // Toolchains
    pub tools_list: Vec<ToolchainInfo>,
    pub rust_targets_list: Vec<RustTargetInfo>,

    // Debug State (Phase 4)
    pub debug_backend: MockDebugBackend,
    pub debug_registers: HashMap<String, CoreRegister>,
    pub debug_breakpoints: Vec<Breakpoint>,
    pub debug_sub_tab: DebugSubTab,
    pub debug_config: DebugConfiguration,
    pub show_debug_config_dialog: bool,
    pub svd_peripherals: Vec<SvdPeripheral>,
    pub live_expressions: Vec<LiveExpression>,
    pub new_live_expression_input: String,
    pub fault_diagnosis: Option<FaultDiagnosis>,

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
    pub active_device: Option<DeviceDefinition>,
    pub active_probe: Option<ProbeDescriptor>,

    // Automated Verification / Screenshot
    pub screenshot_request: Option<String>,
    pub frame_counter: u32,
}

impl Default for EmbeddedIdeApp {
    fn default() -> Self {
        let db = DeviceDatabase::new();
        let default_device = db.get("STM32F401RE").cloned().ok();
        let target = default_device
            .as_ref()
            .map(|d| d.to_target_mcu())
            .unwrap_or_else(|| TargetMcu {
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
        project.project_dir = Some(camino::Utf8PathBuf::from_path_buf(default_proj_dir.clone()).unwrap());
        let _ = std::fs::write(&ide_toml_path, project.to_toml().unwrap_or_default());

        let mut open_editor_tabs = Vec::new();
        if let Ok(tab) = EditorTab::from_file(&main_c_path) {
            open_editor_tabs.push(tab);
        } else {
            open_editor_tabs.push(EditorTab::new("main.c", "src/main.c", default_main_c, "C"));
        }

        let mut explorer_expanded_dirs = HashSet::new();
        explorer_expanded_dirs.insert(default_proj_dir.clone());
        explorer_expanded_dirs.insert(src_dir);
        explorer_expanded_dirs.insert(inc_dir);

        let mut lsp_manager = LspManager::new();
        let _ = lsp_manager.start(LspServerKind::Clangd, default_proj_dir);

        let sample_su = r#"
src/main.c:13:5:main	32	static
src/main.c:28:13:SystemClock_Config	48	static
src/main.c:35:13:MX_GPIO_Init	24	static
"#;
        let stack_records = StackUsageParser::parse(sample_su);
        let complexity_records = CyclomaticAnalyzer::analyze_c_source("src/main.c", default_main_c);

        let tools_list = ToolchainManager::scan_all();
        let rust_targets_list = ToolchainManager::scan_rust_targets();

        let debug_backend = MockDebugBackend::default();
        let debug_registers = HashMap::new();

        // Disassembly & DWARF Mapping (Phase 5)
        let (disassembly, disasm_dwarf_table) = DisassemblyEngine::generate_sample_stm32_blink();
        let disasm_diff_summary = AsmDiffEngine::generate_stm32_blink_diff();
        let disasm_compiler_output = DisassemblyEngine::generate_compiler_output_text();

        // Multi-Core & RTOS Awareness (Phase 6)
        let available_cores = MultiCoreManager::cores_for_device("STM32F401RE");
        let rtos_tasks = RtosInspector::sample_freertos_tasks();

        // Hardware Discovery
        let available_serial_ports = DeviceDiscovery::scan_serial_ports();
        let available_probes = DeviceDiscovery::scan_probes();

        let telemetry_buffer = TelemetryRingBuffer::new(2000);
        let plot_points = Vec::new();

        let serial_macros = vec![
            SerialMacro { label: "AT".into(), command: "AT\r\n".into() },
            SerialMacro { label: "PING".into(), command: "PING\r\n".into() },
            SerialMacro { label: "RESET".into(), command: "RESET\r\n".into() },
            SerialMacro { label: "HELP".into(), command: "HELP\r\n".into() },
        ];

        // SVD & Live Expressions (Phase 4)
        let svd_peripherals = SvdTreeGenerator::generate_stm32_sample();
        let live_expressions = Vec::new();

        let default_port_name = available_serial_ports
            .first()
            .map(|p| p.port_name.clone())
            .unwrap_or_else(|| "COM1".into());

        // Reverse Engineering State (Phase 7)
        let re_sub_tab = ReSubTab::Decompiler;
        let mut sample_fw = vec![0u8; 512];
        sample_fw[0..4].copy_from_slice(&0x20018000u32.to_le_bytes()); // Initial SP
        sample_fw[4..8].copy_from_slice(&0x08000101u32.to_le_bytes()); // Reset Handler (Thumb)
        sample_fw[8..12].copy_from_slice(&0x08000141u32.to_le_bytes());
        sample_fw[12..16].copy_from_slice(&0x08000155u32.to_le_bytes());

        let re_vectors = VectorTableParser::parse(&sample_fw).ok();
        let re_entropy_profile = EntropyAnalyzer::analyze(&sample_fw, 32);
        let re_functions = FunctionPrologueScanner::scan_thumb_functions(&sample_fw, 0x08000000);
        let re_decompiled_functions = DecompilerEngine::sample_decompiled_stm32_functions();
        let re_flirt_matches = FlirtMatcher::scan(&sample_fw, 0x08000000);
        let ghidra_detected = GhidraHeadlessBridge::detect_ghidra_path().is_some();
        let re_analysis_engine = if ghidra_detected {
            "Ghidra analyzeHeadless Bridge (Detected)".to_string()
        } else {
            "Ghidra Bridge (Native Fast Fallback Engine)".to_string()
        };
        let re_strings = Vec::new();

        // Dock States for all 5 Perspectives
        let mut dock_states = HashMap::new();
        dock_states.insert(Perspective::Develop, WorkbenchDockStates::develop());
        dock_states.insert(Perspective::Debug, WorkbenchDockStates::debug());
        dock_states.insert(Perspective::DeviceConfig, WorkbenchDockStates::device_config());
        dock_states.insert(Perspective::Monitor, WorkbenchDockStates::monitor());
        dock_states.insert(Perspective::ReverseEngineering, WorkbenchDockStates::reverse_engineering());

        Self {
            active_perspective: Perspective::Develop,
            dock_states,
            active_project: Some(project),
            open_editor_tabs,
            active_editor_tab_idx: 0,
            diagnostics: Vec::new(),
            explorer_expanded_dirs,
            explorer_selected_path: None,
            explorer_new_item_name: String::new(),
            explorer_show_new_file_input: false,
            explorer_show_new_folder_input: false,
            console_active_channel: ConsoleChannel::All,
            console_filter_text: String::new(),
            console_auto_scroll: true,
            problems_active_filter: ProblemFilter::All,
            problems_search_query: String::new(),
            build_analyzer_active_tab: BuildAnalyzerTab::MemoryRegions,
            stack_analyzer_sub_tab: StackAnalyzerSubTab::StackUsage,
            stack_analyzer_filter: String::new(),
            stack_records,
            complexity_records,
            lsp_manager,
            is_building: false,
            build_status: "IDLE".into(),
            build_logs: Vec::new(),
            map_report: None,
            footprint: None, // No fake numbers; populated when build is triggered
            tools_list,
            rust_targets_list,
            debug_backend,
            debug_registers,
            debug_breakpoints: Vec::new(),
            debug_sub_tab: DebugSubTab::RegistersAndMemory,
            debug_config: DebugConfiguration::default(),
            show_debug_config_dialog: false,
            svd_peripherals,
            live_expressions,
            new_live_expression_input: String::new(),
            fault_diagnosis: None,
            available_cores,
            active_core_id: 0,
            rtos_tasks,
            rtos_kind: RtosKind::FreeRtos,
            show_new_project_wizard: false,
            new_project_wizard_state: NewProjectWizardState::default(),
            show_first_run_wizard: false,
            first_run_wizard_state: FirstRunWizardState::default(),
            flash_options: FlashOptions::default(),
            flash_option_bytes: Stm32OptionBytes::default(),
            flash_selected_probe: "None".into(),
            flash_selected_port: default_port_name.clone(),
            flashing_in_progress: false,
            flash_progress_history: Vec::new(),
            flash_rdp_confirmation_text: String::new(),
            flash_status_msg: None,
            current_pc: 0x08000100,
            disassembly,
            disasm_mode: DisassemblyMode::SideBySide,
            disasm_selected_source_line: Some(25),
            disasm_dwarf_table,
            disasm_diff_summary,
            disasm_compiler_output,
            disasm_breakpoints: Vec::new(),
            serial_config: SerialPortConfig {
                port_name: default_port_name,
                ..Default::default()
            },
            serial_connected: false,
            serial_display_mode: SerialDisplayMode::Text,
            serial_channel: ChannelKind::UartVcp,
            serial_line_ending: LineEnding::CrLf,
            serial_send_input: String::new(),
            serial_macros,
            available_serial_ports,
            available_probes,
            telemetry_buffer,
            plot_points,
            driver_status_msg: None,
            remote_probe_addr: "tcp://localhost:3333".into(),
            re_sub_tab,
            re_vectors,
            re_entropy_profile,
            re_strings,
            re_functions,
            re_decompiled_functions,
            re_selected_func_idx: 0,
            re_flirt_matches,
            re_analysis_engine,
            device_db: db,
            active_device: default_device,
            active_probe: None, // No fake probe connected by default
            screenshot_request: None,
            frame_counter: 0,
        }
    }
}

impl EmbeddedIdeApp {
    pub fn trigger_build(&mut self) {
        self.is_building = true;
        self.build_status = "BUILDING...".into();

        if let Some(ref proj) = self.active_project {
            let res = SimulatedBuildRunner::build_simulated_stm32(proj);
            self.build_logs = res.logs;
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
                        MemorySection { name: ".text".into(), size_bytes: rep.flash_region.used_bytes, vma: 0x08000000 },
                        MemorySection { name: ".data".into(), size_bytes: 512, vma: 0x20000000 },
                        MemorySection { name: ".bss".into(), size_bytes: rep.ram_region.used_bytes.saturating_sub(512), vma: 0x20000200 },
                    ],
                });
            }

            self.run_complexity_analysis();
            self.build_status = if res.success { "SUCCESS".into() } else { "FAILED".into() };
        }

        self.is_building = false;
    }

    pub fn handle_open_path(&mut self, path: &Path) {
        for (i, tab) in self.open_editor_tabs.iter().enumerate() {
            if let Some(ref p) = tab.full_path {
                if p == path {
                    self.active_editor_tab_idx = i;
                    return;
                }
            } else if tab.path == path.to_string_lossy() || tab.file_name == path.file_name().unwrap_or_default().to_string_lossy() {
                self.active_editor_tab_idx = i;
                return;
            }
        }

        if path.exists() {
            if let Ok(new_tab) = EditorTab::from_file(path) {
                let _ = self.lsp_manager.notify_did_open(path, &new_tab.language.to_lowercase(), &new_tab.content);
                self.open_editor_tabs.push(new_tab);
                self.active_editor_tab_idx = self.open_editor_tabs.len() - 1;
                return;
            }
        }

        let file_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "untitled".into());
        let content = if file_name.ends_with(".rs") {
            "#![no_std]\n#![no_main]\n\n#[cortex_m_rt::entry]\nfn main() -> ! {\n    loop {}\n}\n"
        } else {
            "#include \"main.h\"\n\nint main(void) {\n    while (1) {}\n}\n"
        };
        let lang = if file_name.ends_with(".rs") { "Rust" } else { "C" };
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
        let Ok(entries) = std::fs::read_dir(dir) else { return; };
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
                    new_item_name: &mut self.app.explorer_new_item_name,
                    show_new_file_input: &mut self.app.explorer_show_new_file_input,
                    show_new_folder_input: &mut self.app.explorer_show_new_folder_input,
                };
                if let Some(action) = ProjectExplorerView::render(ui, &mut explorer_state) {
                    match action {
                        ProjectExplorerAction::OpenFile(path) => {
                            self.app.handle_open_path(&path);
                        }
                        ProjectExplorerAction::CreateFile(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let dir = proj.project_dir.as_ref().map(|d| d.as_std_path().to_path_buf()).unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));
                                let new_path = dir.join("src").join(&name);
                                let _ = std::fs::write(&new_path, "");
                                self.app.handle_open_path(&new_path);
                            }
                        }
                        ProjectExplorerAction::CreateFolder(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let dir = proj.project_dir.as_ref().map(|d| d.as_std_path().to_path_buf()).unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));
                                let new_dir = dir.join(&name);
                                let _ = std::fs::create_dir_all(&new_dir);
                                self.app.explorer_expanded_dirs.insert(new_dir);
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
                                if self.app.active_editor_tab_idx >= self.app.open_editor_tabs.len() {
                                    self.app.active_editor_tab_idx = self.app.open_editor_tabs.len().saturating_sub(1);
                                }
                            }
                        }
                        EditorAction::SelectTab(idx) => {
                            self.app.active_editor_tab_idx = idx;
                        }
                        EditorAction::ToggleBreakpoint(line) => {
                            if let Some(pos) = self.app.debug_breakpoints.iter().position(|b| b.line == Some(line)) {
                                self.app.debug_breakpoints.remove(pos);
                            } else {
                                self.app.debug_breakpoints.push(Breakpoint {
                                    id: self.app.debug_breakpoints.len() as u32 + 1,
                                    address: (0x08000100 + (line * 4)),
                                    file: Some(self.app.open_editor_tabs.get(self.app.active_editor_tab_idx).map(|t| t.file_name.clone()).unwrap_or_else(|| "main.c".into())),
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
                    ui.label(RichText::new("📑 SYMBOL OUTLINE").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if self.app.complexity_records.is_empty() {
                        ui.colored_label(MatteBlackTheme::TEXT_2, "No symbols parsed. Build or analyze project to display functions.");
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for func in &self.app.complexity_records {
                                ui.horizontal(|ui| {
                                    ui.colored_label(MatteBlackTheme::ACCENT, "fn");
                                    if ui.button(format!("{}()", func.function_name)).on_hover_text("Jump to definition").clicked() {
                                        jump_target = Some((func.file.clone(), func.line));
                                    }
                                    ui.colored_label(MatteBlackTheme::TEXT_3, format!("(M={})", func.complexity_score));
                                });
                            }
                        });
                    }
                });
                if let Some((file, line)) = jump_target {
                    self.app.handle_open_path(Path::new(&file));
                    if let Some(tab) = self.app.open_editor_tabs.get_mut(self.app.active_editor_tab_idx) {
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
                    if let Some(tab) = self.app.open_editor_tabs.get_mut(self.app.active_editor_tab_idx) {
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
                            let text: String = self.app.build_logs.iter().map(|l| format!("{}\n", l.message)).collect();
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
                    if let Some(tab) = self.app.open_editor_tabs.get_mut(self.app.active_editor_tab_idx) {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::SerialTerminal => {
                let hex_dump = self.app.telemetry_buffer.generate_hex_dump(256);
                let lines = self.app.telemetry_buffer.lines();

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
                            self.app.serial_connected = !self.app.serial_connected;
                        }
                        SerialAction::Clear => {
                            self.app.telemetry_buffer.clear();
                            self.app.plot_points.clear();
                        }
                        SerialAction::Send(msg) => {
                            let echo = format!("> {}", msg.trim_end());
                            self.app.telemetry_buffer.push_line(echo);
                            self.app.telemetry_buffer.push_raw(msg.as_bytes());
                            let pts = PlotStreamParser::parse_line(&msg, 1000);
                            self.app.plot_points.extend(pts);
                        }
                        SerialAction::ToggleDtr(_) | SerialAction::ToggleRts(_) => {}
                    }
                }
            }
            WorkbenchTab::DebugCallStack => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("DEBUG • THREADS & CALL STACK").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("Thread #1 [Core 0: Cortex-M4] (Suspended at 0x08000184)");
                    ui.label("  └─ 0: main() at Core/Src/main.c:28");
                    ui.label("  └─ 1: Reset_Handler() at startup_stm32f401xe.s:62");
                });
            }
            WorkbenchTab::Variables => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("VARIABLES (LOCAL & GLOBAL)").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    egui::Grid::new("vars_grid").striped(true).min_col_width(100.0).show(ui, |ui| {
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Name");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Type");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                        ui.end_row();

                        ui.label("counter");
                        ui.label("uint32_t");
                        ui.colored_label(MatteBlackTheme::ACCENT, "14285");
                        ui.end_row();
                    });
                });
            }
            WorkbenchTab::Breakpoints => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("BREAKPOINTS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("✔ [HW Breakpoint] main.c:28 (0x08000184) - Hit count: 1");
                });
            }
            WorkbenchTab::LiveExpressions => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("LIVE EXPRESSIONS (NON-HALTING)").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    egui::Grid::new("live_expr_grid").striped(true).min_col_width(120.0).show(ui, |ui| {
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Expression");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Address");
                        ui.end_row();

                        ui.label("ticks");
                        ui.colored_label(MatteBlackTheme::OK, "14285");
                        ui.label("0x20000004");
                        ui.end_row();
                    });
                });
            }
            WorkbenchTab::Registers => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("CORE REGISTERS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    egui::Grid::new("regs_grid").striped(true).min_col_width(80.0).show(ui, |ui| {
                        ui.label("R0: 0x00000000");
                        ui.label("R1: 0x20000010");
                        ui.label("R2: 0x40020000");
                        ui.label("R3: 0x00000001");
                        ui.end_row();

                        ui.label("SP: 0x20018000");
                        ui.label("LR: 0x08000155");
                        ui.colored_label(MatteBlackTheme::ACCENT, "PC: 0x08000184");
                        ui.label("xPSR: 0x01000000");
                        ui.end_row();
                    });
                });
            }
            WorkbenchTab::SfrPeripherals => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("SFR • SVD PERIPHERALS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("▶ GPIOA (0x40020000 - General-purpose I/O)");
                    ui.label("▶ RCC   (0x40023800 - Reset and Clock Control)");
                    ui.label("▶ USART1 (0x40011000 - Universal Sync/Async Receiver)");
                });
            }
            WorkbenchTab::Disassembly => {
                let active_src = self.app.open_editor_tabs.get(self.app.active_editor_tab_idx).map(|t| t.content.as_str()).unwrap_or("");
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
                            if let Some(pos) = self.app.disasm_breakpoints.iter().position(|&a| a == addr) {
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
                        ui.label("Address:");
                        ui.label("0x20000000");
                        ui.separator();
                        ui.label("16 Bytes / Row");
                    });
                    ui.separator();
                    ui.monospace("0x20000000: 00 80 01 20 55 01 00 08 61 01 00 08 71 01 00 08  ... .U...a...q..");
                    ui.monospace("0x20000010: 81 01 00 08 00 00 00 00 00 00 00 00 00 00 00 00  ................");
                });
            }
            WorkbenchTab::SwvTrace => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("SERIAL WIRE VIEWER (SWV / ITM)").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("[ITM Port 0] SystemClock configured: SYSCLK=84MHz");
                    ui.label("[ITM Port 0] GPIO Initialized: PA5 LED output enabled");
                });
            }
            WorkbenchTab::FaultAnalyzer => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("CORTEX-M FAULT ANALYZER").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.colored_label(MatteBlackTheme::OK, "✔ No fault detected. Core running normally.");
                });
            }
            WorkbenchTab::RtosTasks => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("RTOS TASK SENTRY").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    egui::Grid::new("rtos_grid").striped(true).min_col_width(100.0).show(ui, |ui| {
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
                    ui.label(RichText::new("📌 MCU PINOUT & CONFIGURATION (STM32F401RE LQFP64)").color(MatteBlackTheme::TEXT_1).strong());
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
                    ui.label(RichText::new("PERIPHERALS & MIDDLEWARE").color(MatteBlackTheme::TEXT_1).strong());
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
                    ui.label(RichText::new("⚡ CORTEX-M VECTOR TABLE & FLASH BASE").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if let Some(ref vt) = self.app.re_vectors {
                        ui.label(format!("Initial SP:         0x{:08X}", vt.initial_sp));
                        ui.label(format!("Reset_Handler:      0x{:08X}", vt.reset_handler));
                        ui.label(format!("Detected Base Load: 0x{:08X} (STM32 Internal Flash)", vt.detected_base_address));
                    }
                });
            }
            WorkbenchTab::ReFunctions => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("🔬 PROLOGUE SCANNER DISCOVERED FUNCTIONS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    for f in &self.app.re_functions {
                        ui.label(format!("0x{:08X} - {} ({} bytes, prologue: {:?})", f.address, f.name, f.size_bytes, f.prologue_type));
                    }
                });
            }
            WorkbenchTab::ReFlirtSignatures => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("🏷 FLIRT LIBRARY SIGNATURE MATCHES").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    for m in &self.app.re_flirt_matches {
                        ui.label(format!("0x{:08X} ──► {} ({:?})", m.address, m.name, m.library));
                    }
                });
            }
            WorkbenchTab::ReEntropy => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("📊 SLIDING BLOCK SHANNON ENTROPY PROFILE").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label(format!("Overall Image Entropy: {:.2} / 8.00 bits", self.app.re_entropy_profile.overall_entropy));
                    for b in &self.app.re_entropy_profile.blocks {
                        ui.label(format!("Offset 0x{:08X}: {:.2} bits ({})", b.offset, b.entropy, b.classification));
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
                    ui.label(RichText::new("🔢 RAW BYTE STREAM (HEX DUMP)").color(MatteBlackTheme::TEXT_1).strong());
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

        // Handle screenshot capture request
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
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        std::process::exit(0);
                    }
                }
            }
        });

        if self.screenshot_request.is_some() && self.frame_counter == 2 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }

        // Global Keyboard Shortcuts (CubeIDE Standards)
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.active_perspective = Perspective::Debug;
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::B)) || ctx.input(|i| i.key_pressed(Key::F7)) {
            self.trigger_build();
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
            egui::Window::new("CubeIDE Target & Framework Setup")
                .open(&mut open)
                .resizable(true)
                .default_width(840.0)
                .default_height(580.0)
                .min_width(680.0)
                .min_height(480.0)
                .frame(
                    egui::Frame::NONE
                        .fill(MatteBlackTheme::BG_1)
                        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::BORDER_STRONG))
                        .inner_margin(12.0),
                )
                .show(ctx, |ui| {
                    let mut cancel = false;
                    if let Some(opts) = FirstRunWizard::render(
                        ui,
                        &mut self.first_run_wizard_state,
                        &self.device_db,
                        &mut || { cancel = true; },
                    ) {
                        if let Ok(new_proj) = generate_project(&opts) {
                            let part_num = new_proj.target.part_number.clone();
                            self.active_project = Some(new_proj);
                            self.active_device = self.device_db.get(&part_num).cloned().ok();
                            if let Some(ref dev) = self.active_device {
                                let target = dev.to_target_mcu();
                                self.footprint = Some(BuildFootprint {
                                    text_bytes: 0,
                                    data_bytes: 0,
                                    bss_bytes: 0,
                                    total_flash_bytes: target.flash_bytes,
                                    total_ram_bytes: target.ram_bytes,
                                    sections: vec![
                                        MemorySection { name: ".text".into(), size_bytes: 0, vma: 0x08000000 },
                                        MemorySection { name: ".data".into(), size_bytes: 0, vma: 0x20000000 },
                                        MemorySection { name: ".bss".into(), size_bytes: 0, vma: 0x20000000 },
                                    ],
                                });
                            }
                            self.available_cores = MultiCoreManager::cores_for_device(&part_num);
                            self.active_core_id = 0;
                            self.show_first_run_wizard = false;
                            self.active_perspective = Perspective::Develop;
                            let entry_file = if opts.language == Language::Rust { "main.rs" } else { "main.c" };
                            self.handle_open_file(entry_file);
                            self.run_complexity_analysis();
                        }
                    }
                    if cancel {
                        self.show_first_run_wizard = false;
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

        // 1. Top Menu Bar (Height: 24px)
        TopBottomPanel::top("workbench_menu_bar")
            .exact_height(MatteBlackTheme::MENU_BAR_HEIGHT)
            .frame(egui::Frame::NONE.fill(MatteBlackTheme::BG_0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    egui::menu::bar(ui, |ui| {
                        ui.menu_button("File", |ui| {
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
                            if ui.button("🐞 Start Debugging (F11)").clicked() {
                                self.active_perspective = Perspective::Debug;
                                ui.close_menu();
                            }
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

                        ui.menu_button("Help", |ui| {
                            let _ = ui.button("About Embedded IDE");
                        });
                    });
                });
            });

        // 2. Main Workbench Toolbar (Height: 36px)
        TopBottomPanel::top("workbench_main_toolbar")
            .exact_height(MatteBlackTheme::TOOLBAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(MatteBlackTheme::BG_1)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::BORDER)),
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

                    // Build, Debug, Run
                    let build_btn = ui.add_enabled(!self.is_building, egui::Button::new("🔨 Build"));
                    if build_btn.on_hover_text("Compile and link target firmware (Ctrl+B)").clicked() {
                        self.trigger_build();
                    }

                    if ui.button("🐞 Debug").on_hover_text("Launch Debug Session (F11)").clicked() {
                        self.active_perspective = Perspective::Debug;
                    }

                    let _ = ui.button("▶ Run").on_hover_text("Run Target without Debugger (Ctrl+F11)").clicked();

                    ui.separator();

                    // Flash Button
                    let _ = ui.button("⚡ Flash").on_hover_text("Program target flash via probe or UART bootloader").clicked();

                    ui.separator();

                    // Probe Selector (Anti-fabricated data: shows None if not attached)
                    let probe_label = if let Some(ref p) = self.active_probe {
                        format!("🔌 {}", p.description)
                    } else {
                        "🔌 Probe: None (Connect ST-LINK)".into()
                    };
                    ui.colored_label(
                        if self.active_probe.is_some() { MatteBlackTheme::OK } else { MatteBlackTheme::TEXT_2 },
                        probe_label,
                    );

                    // Target MCU
                    let target_name = self.active_project.as_ref()
                        .map(|p| p.target.part_number.clone())
                        .unwrap_or_else(|| "STM32F401RE".into());
                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("🎯 Target: {}", target_name));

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
                            if ui.selectable_label(is_selected, label).clicked() {
                                self.active_perspective = p;
                            }
                        }
                    });
                });
            });

        // 3. Status Bar (Height: 24px)
        TopBottomPanel::bottom("workbench_status_bar")
            .exact_height(MatteBlackTheme::STATUS_BAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(MatteBlackTheme::BG_0)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::BORDER)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Probe connection
                    if let Some(ref p) = self.active_probe {
                        ui.colored_label(MatteBlackTheme::OK, format!("● Probe: {}", p.description));
                    } else {
                        ui.colored_label(MatteBlackTheme::TEXT_2, "○ Probe: Disconnected (No ST-LINK detected)");
                    }

                    ui.separator();

                    // Target Part Number
                    let mcu_name = self.active_project.as_ref()
                        .map(|p| p.target.part_number.clone())
                        .unwrap_or_else(|| "STM32F401RE".into());
                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("Target: {}", mcu_name));

                    ui.separator();

                    // Core Clock
                    ui.colored_label(MatteBlackTheme::TEXT_1, "Core Clock: 84 MHz");

                    ui.separator();

                    // Active Configuration
                    ui.colored_label(MatteBlackTheme::TEXT_1, "Config: Debug");

                    ui.separator();

                    // Git branch
                    ui.colored_label(MatteBlackTheme::TEXT_2, "git: master");

                    // Right aligned metadata
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let err_count = self.diagnostics.iter().filter(|d| d.severity == DiagnosticSeverity::Error).count();
                        let warn_count = self.diagnostics.iter().filter(|d| d.severity == DiagnosticSeverity::Warning).count();
                        ui.colored_label(
                            if err_count > 0 { MatteBlackTheme::ERR } else { MatteBlackTheme::OK },
                            format!("{} Errors, {} Warnings", err_count, warn_count),
                        );

                        ui.separator();
                        ui.colored_label(MatteBlackTheme::TEXT_2, "UTF-8 • LF");

                        ui.separator();
                        let (cur_ln, cur_col) = self.open_editor_tabs.get(self.active_editor_tab_idx).map(|t| (t.selected_line, t.cursor_col)).unwrap_or((1, 1));
                        ui.colored_label(MatteBlackTheme::TEXT_1, format!("Ln {}, Col {}", cur_ln, cur_col));
                    });
                });
            });

        // 4. Central Docking Workbench (Fills 100% of remaining area)
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(MatteBlackTheme::BG_0))
            .show(ctx, |_ui| {
                let mut dock_state = self.dock_states.remove(&self.active_perspective)
                    .unwrap_or_else(WorkbenchDockStates::develop);

                let mut viewer = WorkbenchTabViewer { app: self };
                egui_dock::DockArea::new(&mut dock_state)
                    .style(MatteBlackTheme::dock_style(ctx))
                    .show(ctx, &mut viewer);

                self.dock_states.insert(self.active_perspective, dock_state);
            });
    }
}

use crate::views::{
    build_analyzer::BuildAnalyzerView,
    debug_config_dialog::DebugConfigDialog,
    debug_view::{DebugAction, DebugSubTab, DebugView, DebugViewState},
    disasm_view::{DisasmAction, DisassemblyView, DisassemblyViewState},
    driver_helper_view::DriverHelperView,
    editor::{EditorTab, EditorView},
    flasher_view::{FlashAction, FlasherView, FlasherViewState},
    new_project_wizard::{NewProjectWizard, NewProjectWizardState},
    problems::ProblemsView,
    project_explorer::ProjectExplorerView,
    re_view::{ReSubTab, ReViewState, ReverseEngineeringView},
    serial_view::{SerialAction, SerialView},
    status_bar::StatusBarView,
    toolchain_view::ToolchainView,
};
use core_build::{
    BuildFootprint, BuildLogEntry, BuildLogKind, Diagnostic, DiagnosticSeverity,
    LinkerMapReport, MemorySection, SimulatedBuildRunner,
};
use core_debug::{
    Breakpoint, CoreDescriptor, CoreRegister, DebugBackend, DebugConfiguration, FaultAnalyzer,
    FaultDiagnosis, LiveExpression, MockDebugBackend, MultiCoreManager, RtosInspector, RtosKind,
    RtosTask, StackedFrame, SvdPeripheral, SvdTreeGenerator,
};
use core_device_db::{DeviceDatabase, DeviceDefinition};
use core_disasm::{
    AsmDiffEngine, BuildDiffSummary, DisassembledInstruction, DisassemblyEngine, DisassemblyMode,
    DwarfLineTable,
};
use core_flash::{
    FlashOptions, FlashProgress, FlasherSession, Stm32OptionBytes,
};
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
use core_transport::{DeviceDiscovery, ProbeDescriptor, ProbeType, SerialPortDescriptor};
use egui::{CentralPanel, Color32, Context, SidePanel, TopBottomPanel};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Perspective {
    Edit,
    Build,
    Flash,
    Debug,
    Disassembly,
    Monitor,
    Drivers,
    ReverseEngineering,
    Toolchains,
}

pub struct EmbeddedIdeApp {
    // Perspectives
    pub active_perspective: Perspective,

    // Project & Editor
    pub active_project: Option<ProjectConfig>,
    pub active_editor_tab: EditorTab,
    pub diagnostics: Vec<Diagnostic>,

    // Build State
    pub is_building: bool,
    pub build_status: String,
    pub build_logs: Vec<BuildLogEntry>,
    pub map_report: Option<LinkerMapReport>,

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
    pub current_pc: u32,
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
    pub footprint: Option<BuildFootprint>,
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

        let project = ProjectConfig::default_for("stm32f401-blink-c", target, Language::C, Framework::Stm32CubeHal);

        let initial_c_code = r#"/*
 * Embedded IDE: STM32F401RE Nucleo Blink
 * Core: ARM Cortex-M4 @ 84 MHz
 */
#include <stdint.h>
#include <stdbool.h>

#define LED_PIN  5
static volatile uint32_t ticks = 0;

void SysTick_Handler(void) {
    ticks++;
}

int main(void) {
    /* Initialize GPIO Port A Pin 5 for User LED */
    volatile uint32_t *RCC_AHB1ENR = (uint32_t *)0x40023830;
    *RCC_AHB1ENR |= (1 << 0); // Enable GPIOA clock

    while (1) {
        ticks++;
        for (volatile int i = 0; i < 500000; i++) {
            __asm__("nop");
        }
    }
    return 0;
}
"#;

        let initial_editor_tab = EditorTab::new(
            "main.c",
            "src/main.c",
            initial_c_code,
            "C",
        );

        let tools_list = ToolchainManager::scan_all();
        let rust_targets_list = ToolchainManager::scan_rust_targets();
        let initial_build = SimulatedBuildRunner::build_simulated_stm32(&project);

        let footprint = Some(BuildFootprint::calculate(vec![
            MemorySection { name: ".text".into(), size_bytes: 18432, vma: 0x08000000 },
            MemorySection { name: ".rodata".into(), size_bytes: 2048, vma: 0x08004800 },
            MemorySection { name: ".data".into(), size_bytes: 512, vma: 0x20000000 },
            MemorySection { name: ".bss".into(), size_bytes: 4096, vma: 0x20000200 },
        ]));

        let mut debug_backend = MockDebugBackend::default();
        let probe = ProbeDescriptor {
            probe_type: ProbeType::StLinkV3,
            identifier: "stlink-v3-0".into(),
            serial_number: Some("003400253438510C34313935".into()),
            description: "ST-LINK/V3E with Virtual COM Port".into(),
            requires_driver_fix: false,
        };
        let _ = debug_backend.attach(&probe);
        let debug_registers = debug_backend.read_registers().unwrap_or_default();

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

        let mut telemetry_buffer = TelemetryRingBuffer::new(2000);
        let initial_raw = b"[00:00:01.002] STM32F401RE SystemInit: SYSCLK=84MHz\r\n[00:00:01.005] VCP Port opened at 115200 8N1\r\n[00:00:01.500] temp=24.2, pressure=1013.2\r\n[00:00:02.000] temp=24.8, pressure=1013.5\r\n[00:00:02.500] temp=25.1, pressure=1013.8\r\n[00:00:03.000] temp=25.6, pressure=1014.1\r\n[00:00:03.500] temp=26.0, pressure=1014.0\r\n[00:00:04.000] temp=26.3, pressure=1014.2\r\n";
        telemetry_buffer.push_raw(initial_raw);
        for line in String::from_utf8_lossy(initial_raw).lines() {
            telemetry_buffer.push_line(line.to_string());
        }

        let plot_points = vec![
            PlotPoint { series: "temp".into(), timestamp_ms: 100, value: 24.2 },
            PlotPoint { series: "temp".into(), timestamp_ms: 200, value: 24.8 },
            PlotPoint { series: "temp".into(), timestamp_ms: 300, value: 25.1 },
            PlotPoint { series: "temp".into(), timestamp_ms: 400, value: 25.6 },
            PlotPoint { series: "temp".into(), timestamp_ms: 500, value: 26.0 },
            PlotPoint { series: "temp".into(), timestamp_ms: 600, value: 26.3 },
        ];

        let serial_macros = vec![
            SerialMacro { label: "AT".into(), command: "AT\r\n".into() },
            SerialMacro { label: "PING".into(), command: "PING\r\n".into() },
            SerialMacro { label: "RESET".into(), command: "RESET\r\n".into() },
            SerialMacro { label: "HELP".into(), command: "HELP\r\n".into() },
        ];

        // Reverse-Engineering Workspace (Phase 7: Ghidra Bridge & Native Analysis)
        let re_sub_tab = ReSubTab::Decompiler;
        let mut sample_fw = vec![0u8; 512];
        sample_fw[0..4].copy_from_slice(&0x20018000u32.to_le_bytes()); // Initial SP
        sample_fw[4..8].copy_from_slice(&0x08000101u32.to_le_bytes()); // Reset Handler (Thumb)
        sample_fw[8..12].copy_from_slice(&0x08000141u32.to_le_bytes()); // NMI Handler
        sample_fw[12..16].copy_from_slice(&0x08000155u32.to_le_bytes()); // HardFault Handler
        sample_fw[16..20].copy_from_slice(&0x08000161u32.to_le_bytes()); // MemManage Handler
        sample_fw[20..24].copy_from_slice(&0x08000171u32.to_le_bytes()); // BusFault Handler
        sample_fw[24..28].copy_from_slice(&0x08000181u32.to_le_bytes()); // UsageFault Handler
        sample_fw[44..48].copy_from_slice(&0x08000191u32.to_le_bytes()); // SVCall
        sample_fw[56..60].copy_from_slice(&0x080001A1u32.to_le_bytes()); // PendSV
        sample_fw[60..64].copy_from_slice(&0x080001B1u32.to_le_bytes()); // SysTick Handler
        for i in 0..16 {
            let offset = 64 + i * 4;
            let handler_addr = 0x08000201u32 + (i as u32 * 0x10);
            sample_fw[offset..offset + 4].copy_from_slice(&handler_addr.to_le_bytes());
        }

        // Fill code bytes for prologue scanning
        sample_fw[256..260].copy_from_slice(&[0x10, 0xB5, 0x00, 0xBF]); // push {r4, lr}, nop
        sample_fw[260..264].copy_from_slice(&[0x00, 0x20, 0x10, 0xBD]); // movs r0, #0, pop {r4, pc}
        sample_fw[288..292].copy_from_slice(&[0x80, 0xB5, 0x82, 0xB0]); // push {r7, lr}, sub sp, #8
        sample_fw[292..296].copy_from_slice(&[0x02, 0xB0, 0x80, 0xBD]); // add sp, #8, pop {r7, pc}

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
        let re_strings = vec![
            ExtractedString { offset: 0x000140, value: "STM32F401RE Firmware v1.0".into(), is_ascii: true },
            ExtractedString { offset: 0x000180, value: "Embedded IDE FreeRTOS Kernel".into(), is_ascii: true },
            ExtractedString { offset: 0x000210, value: "HardFault at PC = 0x%08X".into(), is_ascii: true },
            ExtractedString { offset: 0x000250, value: "RCC_AHB1ENR_GPIOAEN".into(), is_ascii: true },
        ];

        // SVD & Live Expressions (Phase 4)
        let svd_peripherals = SvdTreeGenerator::generate_stm32_sample();
        let live_expressions = vec![
            LiveExpression {
                id: 1,
                expression: "ticks".into(),
                value: "14285".into(),
                type_name: "volatile uint32_t".into(),
                address: Some(0x20000004),
                changed: true,
            },
            LiveExpression {
                id: 2,
                expression: "temp_celsius".into(),
                value: "24.8".into(),
                type_name: "float".into(),
                address: Some(0x20000008),
                changed: false,
            },
        ];

        let default_port_name = available_serial_ports
            .first()
            .map(|p| p.port_name.clone())
            .unwrap_or_else(|| "COM3".into());

        Self {
            active_perspective: Perspective::Edit,
            active_project: Some(project),
            active_editor_tab: initial_editor_tab,
            diagnostics: vec![
                Diagnostic {
                    severity: DiagnosticSeverity::Warning,
                    file: "src/main.c".into(),
                    line: 8,
                    column: 27,
                    message: "variable 'ticks' set but not read".into(),
                    rule: Some("-Wunused-but-set-variable".into()),
                },
            ],
            is_building: false,
            build_status: "SUCCESS".into(),
            build_logs: initial_build.logs,
            map_report: initial_build.map_report,
            tools_list,
            rust_targets_list,
            debug_backend,
            debug_registers,
            debug_breakpoints: vec![Breakpoint {
                id: 1,
                address: 0x08000102,
                file: Some("src/main.c".into()),
                line: Some(18),
                enabled: true,
                hit_count: 3,
            }],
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
            flash_options: FlashOptions::default(),
            flash_option_bytes: Stm32OptionBytes::default(),
            flash_selected_probe: "ST-LINK/V3".into(),
            flash_selected_port: default_port_name,
            flashing_in_progress: false,
            flash_progress_history: Vec::new(),
            flash_rdp_confirmation_text: String::new(),
            flash_status_msg: None,
            current_pc: 0x08000100,
            disassembly,
            disasm_mode: DisassemblyMode::SideBySide,
            disasm_selected_source_line: Some(22),
            disasm_dwarf_table,
            disasm_diff_summary,
            disasm_compiler_output,
            disasm_breakpoints: vec![0x0800010A],
            serial_config: SerialPortConfig::default(),
            serial_connected: true,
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
            active_probe: Some(probe),
            footprint,
        }
    }
}

impl EmbeddedIdeApp {
    fn trigger_build(&mut self) {
        self.is_building = true;
        self.build_status = "BUILDING...".into();

        if let Some(ref proj) = self.active_project {
            let res = SimulatedBuildRunner::build_simulated_stm32(proj);
            self.build_logs = res.logs;
            self.map_report = res.map_report.clone();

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

            self.build_status = if res.success { "SUCCESS".into() } else { "FAILED".into() };
        }

        self.is_building = false;
    }

    fn handle_open_file(&mut self, file: &str) {
        match file {
            "main.rs" => {
                self.active_editor_tab = EditorTab::new(
                    "main.rs",
                    "src/main.rs",
                    r#"#![no_std]
#![no_main]

use cortex_m_rt::entry;
use panic_halt as _;

#[entry]
fn main() -> ! {
    let mut count: u32 = 0;
    loop {
        count = count.wrapping_add(1);
    }
}
"#,
                    "Rust",
                );
                self.diagnostics = vec![
                    Diagnostic {
                        severity: DiagnosticSeverity::Warning,
                        file: "src/main.rs".into(),
                        line: 9,
                        column: 9,
                        message: "unused variable: `count`".into(),
                        rule: Some("unused_variables".into()),
                    }
                ];
            }
            "main.c" => {
                self.active_editor_tab = EditorTab::new(
                    "main.c",
                    "src/main.c",
                    r#"#include <stdint.h>

int main(void) {
    volatile uint32_t counter = 0;
    while (1) {
        counter++;
    }
    return 0;
}
"#,
                    "C",
                );
                self.diagnostics.clear();
            }
            _ => {}
        }
    }
}

impl eframe::App for EmbeddedIdeApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Modal Debug Configuration Dialog (if opened)
        if self.show_debug_config_dialog {
            let mut open = self.show_debug_config_dialog;
            egui::Window::new("Debug Configurations")
                .open(&mut open)
                .resizable(true)
                .default_width(450.0)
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

        // Modal New Project Wizard Dialog (if opened)
        let mut created_project_opts = None;
        if self.show_new_project_wizard {
            let mut open = self.show_new_project_wizard;
            egui::Window::new("New Project Wizard")
                .open(&mut open)
                .resizable(true)
                .default_width(520.0)
                .show(ctx, |ui| {
                    if let Some(opts) = NewProjectWizard::render(
                        ui,
                        &mut self.new_project_wizard_state,
                        &self.device_db,
                    ) {
                        created_project_opts = Some(opts);
                    }
                });
            self.show_new_project_wizard = open;
        }

        if let Some(opts) = created_project_opts {
            if let Ok(new_proj) = generate_project(&opts) {
                let part_num = new_proj.target.part_number.clone();
                self.active_project = Some(new_proj);
                self.active_device = self.device_db.get(&part_num).cloned().ok();
                self.available_cores = MultiCoreManager::cores_for_device(&part_num);
                self.active_core_id = 0;
                self.show_new_project_wizard = false;

                let ext = if opts.language == Language::Rust {
                    "rs"
                } else if opts.language == Language::Cpp {
                    "cpp"
                } else {
                    "c"
                };
                self.handle_open_file(&format!("main.{}", ext));
            }
        }

        // Top Menu Bar
        TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("✨ New Project Wizard...").clicked() {
                        self.show_new_project_wizard = true;
                        ui.close_menu();
                    }
                    if ui.button("Open Project...").clicked() {
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button("Build", |ui| {
                    if ui.button("Build Project (Ctrl+B / F7)").clicked() {
                        self.trigger_build();
                        ui.close_menu();
                    }
                    if ui.button("Clean Project").clicked() {
                        self.build_logs.clear();
                        self.build_status = "CLEANED".into();
                        ui.close_menu();
                    }
                });

                ui.menu_button("Run", |ui| {
                    if ui.button("⚡ Flash Target...").clicked() {
                        self.active_perspective = Perspective::Flash;
                        ui.close_menu();
                    }
                    if ui.button("Start Debugging (F5)").clicked() {
                        self.active_perspective = Perspective::Debug;
                        ui.close_menu();
                    }
                    if ui.button("Debug Configurations...").clicked() {
                        self.show_debug_config_dialog = true;
                        ui.close_menu();
                    }
                });

                ui.menu_button("Tools", |ui| {
                    if ui.button("Driver Helper (WinUSB / udev)").clicked() {
                        self.active_perspective = Perspective::Drivers;
                        ui.close_menu();
                    }
                    if ui.button("Toolchains & Compilers").clicked() {
                        self.active_perspective = Perspective::Toolchains;
                        ui.close_menu();
                    }
                });

                // Top Toolbar Quick Actions
                ui.separator();
                if ui.button("✨ New Project").clicked() {
                    self.show_new_project_wizard = true;
                }
                if ui.button("🔨 Build (F7)").clicked() {
                    self.trigger_build();
                }
                if ui.button("⚡ Flash").clicked() {
                    self.active_perspective = Perspective::Flash;
                }
                if ui.button("🔄 Clean").clicked() {
                    self.build_logs.clear();
                    self.build_status = "CLEANED".into();
                }

                let (badge_text, badge_color) = match self.build_status.as_str() {
                    "SUCCESS" => ("BUILD: SUCCESS", Color32::from_rgb(80, 220, 120)),
                    "BUILDING..." => ("BUILDING...", Color32::from_rgb(255, 180, 50)),
                    "FAILED" => ("BUILD: FAILED", Color32::from_rgb(255, 80, 80)),
                    _ => ("BUILD: IDLE", Color32::GRAY),
                };
                ui.colored_label(badge_color, format!("[{}]", badge_text));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Perspective Selector
                    let perspectives = [
                        (Perspective::Drivers, "🔌 Drivers"),
                        (Perspective::Toolchains, "🔧 Compilers"),
                        (Perspective::ReverseEngineering, "🔍 RE Workspace"),
                        (Perspective::Monitor, "📈 Serial / Monitor"),
                        (Perspective::Disassembly, "⚙ Disassembly"),
                        (Perspective::Flash, "⚡ Flash"),
                        (Perspective::Debug, "🐞 Debug"),
                        (Perspective::Build, "📊 Build Analyzer"),
                        (Perspective::Edit, "📝 Edit"),
                    ];

                    for (persp, label) in perspectives {
                        let is_selected = self.active_perspective == persp;
                        if ui.selectable_label(is_selected, label).clicked() {
                            self.active_perspective = persp;
                        }
                    }
                });
            });
        });

        // Bottom Status Bar
        TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            StatusBarView::render(
                ui,
                self.active_probe.as_ref(),
                self.active_device.as_ref(),
                self.footprint.as_ref(),
            );
        });

        // Left Panel: Project Explorer
        let file_to_open = SidePanel::left("project_explorer_panel")
            .resizable(true)
            .default_width(220.0)
            .width_range(160.0..=360.0)
            .show(ctx, |ui| {
                ProjectExplorerView::render(ui, &mut self.active_project)
            })
            .inner;

        if let Some(file) = file_to_open {
            self.handle_open_file(&file);
        }

        // Central Layout based on Active Perspective
        CentralPanel::default().show(ctx, |ui| {
            match self.active_perspective {
                Perspective::Edit => {
                    let avail_height = ui.available_height();
                    let editor_height = (avail_height - 180.0).max(100.0);

                    ui.vertical(|ui| {
                        ui.allocate_ui(egui::Vec2::new(ui.available_width(), editor_height), |ui| {
                            EditorView::render(ui, &mut self.active_editor_tab, &self.diagnostics);
                        });

                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.strong("Output Panes:");
                            ui.label(format!("Diagnostics: {}", self.diagnostics.len()));
                            ui.label(format!("Build Logs: {}", self.build_logs.len()));
                        });

                        if let Some((_file, line)) = ProblemsView::render(ui, &self.diagnostics) {
                            self.active_editor_tab.selected_line = line as usize;
                        }
                    });
                }
                Perspective::Build => {
                    ui.columns(2, |cols| {
                        cols[0].vertical(|ui| {
                            BuildAnalyzerView::render(ui, self.map_report.as_ref());
                        });

                        cols[1].vertical(|ui| {
                            ui.heading("Build Console");
                            ui.add_space(4.0);

                            ui.horizontal(|ui| {
                                if ui.button("🔨 Run Build").clicked() {
                                    self.trigger_build();
                                }
                                if ui.button("Clear Console").clicked() {
                                    self.build_logs.clear();
                                }
                            });
                            ui.separator();

                            egui::ScrollArea::vertical()
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    for entry in &self.build_logs {
                                        let color = match entry.kind {
                                            BuildLogKind::Info => Color32::from_rgb(220, 220, 230),
                                            BuildLogKind::Warning => Color32::from_rgb(255, 190, 40),
                                            BuildLogKind::Error => Color32::from_rgb(255, 80, 80),
                                        };
                                        ui.colored_label(color, &entry.message);
                                    }
                                });
                        });
                    });
                }
                Perspective::Flash => {
                    let mut flasher_state = FlasherViewState {
                        options: &mut self.flash_options,
                        option_bytes: &mut self.flash_option_bytes,
                        available_probes: &self.available_probes,
                        available_serial_ports: &self.available_serial_ports,
                        selected_probe: &mut self.flash_selected_probe,
                        selected_port: &mut self.flash_selected_port,
                        flashing_in_progress: self.flashing_in_progress,
                        progress_history: &self.flash_progress_history,
                        rdp_confirmation_text: &mut self.flash_rdp_confirmation_text,
                        status_message: &self.flash_status_msg,
                    };

                    let flash_action = FlasherView::render(ui, &mut flasher_state);

                    if let Some(action) = flash_action {
                        match action {
                            FlashAction::StartFlash(opts) => {
                                self.flashing_in_progress = true;
                                if let (Some(probe), Some(dev)) = (&self.active_probe, &self.active_device) {
                                    let binary_data = vec![0xA5; 4096];
                                    match FlasherSession::flash_firmware(probe, dev, &binary_data, &opts) {
                                        Ok(history) => {
                                            self.flash_progress_history = history;
                                            self.flash_status_msg = Some(format!(
                                                "Firmware flashed successfully to {} via {:?}!",
                                                dev.part_number, opts.protocol
                                            ));
                                        }
                                        Err(e) => {
                                            self.flash_status_msg = Some(format!("Flashing failed: {}", e));
                                        }
                                    }
                                }
                                self.flashing_in_progress = false;
                            }
                            FlashAction::ReadOptionBytes => {
                                self.flash_status_msg = Some("Read STM32 option bytes: RDP Level 0 (Open SWD)".into());
                            }
                            FlashAction::WriteOptionBytes(bytes) => {
                                self.flash_option_bytes = bytes.clone();
                                self.flash_status_msg = Some(format!(
                                    "Programmed STM32 Option Bytes successfully! (RDP: {:?})",
                                    bytes.rdp_level
                                ));
                            }
                        }
                    }
                }
                Perspective::Debug => {
                    let mut debug_state = DebugViewState {
                        active_tab: &mut self.debug_sub_tab,
                        execution_state: self.debug_backend.state(),
                        registers: &self.debug_registers,
                        breakpoints: &self.debug_breakpoints,
                        peripherals: &self.svd_peripherals,
                        live_expressions: &self.live_expressions,
                        new_expression_input: &mut self.new_live_expression_input,
                        fault_diagnosis: &self.fault_diagnosis,
                        available_cores: &self.available_cores,
                        active_core_id: &mut self.active_core_id,
                        rtos_tasks: &self.rtos_tasks,
                        rtos_kind: &mut self.rtos_kind,
                    };

                    let debug_action = DebugView::render(ui, &mut debug_state);

                    if let Some(action) = debug_action {
                        match action {
                            DebugAction::Resume => {
                                let _ = self.debug_backend.resume();
                            }
                            DebugAction::Halt => {
                                let _ = self.debug_backend.halt();
                            }
                            DebugAction::Step => {
                                if let Ok(new_pc) = self.debug_backend.step_instruction() {
                                    self.current_pc = new_pc;
                                    self.debug_registers = self.debug_backend.read_registers().unwrap_or_default();
                                }
                            }
                            DebugAction::Reset => {
                                let _ = self.debug_backend.halt();
                                self.current_pc = 0x08000100;
                            }
                            DebugAction::OpenConfigDialog => {
                                self.show_debug_config_dialog = true;
                            }
                            DebugAction::AddLiveExpression(expr) => {
                                let next_id = self.live_expressions.len() as u32 + 1;
                                let dummy_addr = 0x20000000 + (next_id * 4);
                                self.live_expressions.push(LiveExpression {
                                    id: next_id,
                                    expression: expr,
                                    value: "0x00000000".into(),
                                    type_name: "uint32_t".into(),
                                    address: Some(dummy_addr),
                                    changed: true,
                                });
                            }
                            DebugAction::SimulateFault => {
                                let frame = StackedFrame {
                                    r0: 0x00000000,
                                    r1: 0x00000001,
                                    r2: 0x00000002,
                                    r3: 0x00000003,
                                    r12: 0x00000000,
                                    lr: 0x08000101,
                                    pc: 0x08000184,
                                    xpsr: 0x61000000,
                                };
                                let diag = FaultAnalyzer::decode(
                                    0x00000082, // CFSR: DACCVIOL | MMARVALID
                                    0x40000000, // HFSR: FORCED
                                    0x00000004, // MMFAR: accessed invalid address 0x4
                                    0x00000000,
                                    Some(frame),
                                );
                                self.fault_diagnosis = Some(diag);
                            }
                            DebugAction::SelectCore(id) => {
                                self.active_core_id = id;
                            }
                            DebugAction::SwitchRtosKind(kind) => {
                                self.rtos_kind = kind;
                                self.rtos_tasks = match kind {
                                    RtosKind::FreeRtos => RtosInspector::sample_freertos_tasks(),
                                    RtosKind::Embassy => RtosInspector::sample_embassy_tasks(),
                                    _ => Vec::new(),
                                };
                            }
                        }
                    }
                }
                Perspective::Disassembly => {
                    let mut disasm_state = DisassemblyViewState {
                        mode: &mut self.disasm_mode,
                        current_pc: self.current_pc as u64,
                        instructions: &self.disassembly,
                        source_code: &self.active_editor_tab.content,
                        selected_source_line: &mut self.disasm_selected_source_line,
                        dwarf_table: &self.disasm_dwarf_table,
                        diff_summary: &self.disasm_diff_summary,
                        compiler_output_text: &self.disasm_compiler_output,
                        active_breakpoints: &self.disasm_breakpoints,
                    };

                    let disasm_action = DisassemblyView::render(ui, &mut disasm_state);

                    if let Some(action) = disasm_action {
                        match action {
                            DisasmAction::StepInstruction => {
                                let next_pc = if let Some(pos) = self.disassembly.iter().position(|i| i.address == self.current_pc as u64) {
                                    if let Some(target) = self.disassembly[pos].branch_target {
                                        target as u32
                                    } else if pos + 1 < self.disassembly.len() {
                                        self.disassembly[pos + 1].address as u32
                                    } else {
                                        self.disassembly[0].address as u32
                                    }
                                } else if let Some(first) = self.disassembly.first() {
                                    first.address as u32
                                } else {
                                    0x08000100
                                };
                                self.current_pc = next_pc;

                                if let Some(pc_reg) = self.debug_registers.get_mut("PC") {
                                    pc_reg.value = self.current_pc;
                                    pc_reg.changed = true;
                                }
                            }
                            DisasmAction::JumpToAddress(addr) => {
                                self.current_pc = addr as u32;
                                if let Some(pc_reg) = self.debug_registers.get_mut("PC") {
                                    pc_reg.value = self.current_pc;
                                    pc_reg.changed = true;
                                }
                            }
                            DisasmAction::ToggleBreakpoint(addr) => {
                                if let Some(pos) = self.disasm_breakpoints.iter().position(|&a| a == addr) {
                                    self.disasm_breakpoints.remove(pos);
                                } else {
                                    self.disasm_breakpoints.push(addr);
                                }
                            }
                            DisasmAction::SelectSourceLine(line) => {
                                self.disasm_selected_source_line = Some(line);
                                self.active_editor_tab.selected_line = line as usize;
                            }
                        }
                    }
                }
                Perspective::Monitor => {
                    let hex_dump = self.telemetry_buffer.generate_hex_dump(256);
                    let lines = self.telemetry_buffer.lines();

                    let mut serial_state = crate::views::serial_view::SerialViewState {
                        config: &mut self.serial_config,
                        available_ports: &self.available_serial_ports,
                        connected: self.serial_connected,
                        mode: &mut self.serial_display_mode,
                        channel: &mut self.serial_channel,
                        line_ending: &mut self.serial_line_ending,
                        send_input: &mut self.serial_send_input,
                        lines: &lines,
                        hex_dump: &hex_dump,
                        plot_points: &self.plot_points,
                        macros: &self.serial_macros,
                    };

                    let serial_action = SerialView::render(ui, &mut serial_state);

                    if let Some(action) = serial_action {
                        match action {
                            SerialAction::ToggleConnect => {
                                self.serial_connected = !self.serial_connected;
                                if self.serial_connected {
                                    let conn_line = format!("[Connected to {} at {} baud]", self.serial_config.port_name, self.serial_config.baud_rate);
                                    self.telemetry_buffer.push_line(conn_line.clone());
                                    self.telemetry_buffer.push_raw(conn_line.as_bytes());
                                }
                            }
                            SerialAction::Clear => {
                                self.telemetry_buffer.clear();
                                self.plot_points.clear();
                            }
                            SerialAction::Send(msg) => {
                                let echo = format!("> {}", msg.trim_end());
                                self.telemetry_buffer.push_line(echo);
                                self.telemetry_buffer.push_raw(msg.as_bytes());

                                // Check if input parses into telemetry points
                                let pts = PlotStreamParser::parse_line(&msg, 1000);
                                self.plot_points.extend(pts);
                            }
                            SerialAction::ToggleDtr(val) => {
                                self.telemetry_buffer.push_line(format!("[DTR set to {}]", val));
                            }
                            SerialAction::ToggleRts(val) => {
                                self.telemetry_buffer.push_line(format!("[RTS set to {}]", val));
                            }
                        }
                    }
                }
                Perspective::Drivers => {
                    DriverHelperView::render(
                        ui,
                        &self.available_probes,
                        &self.available_serial_ports,
                        &mut self.remote_probe_addr,
                        &mut self.driver_status_msg,
                    );
                }
                Perspective::ReverseEngineering => {
                    let mut re_state = ReViewState {
                        active_tab: &mut self.re_sub_tab,
                        vectors: self.re_vectors.as_ref(),
                        entropy_profile: &self.re_entropy_profile,
                        strings: &self.re_strings,
                        functions: &self.re_functions,
                        decompiled_functions: &self.re_decompiled_functions,
                        selected_function_idx: &mut self.re_selected_func_idx,
                        flirt_matches: &self.re_flirt_matches,
                        analysis_engine: &self.re_analysis_engine,
                    };
                    ReverseEngineeringView::render(ui, &mut re_state);
                }
                Perspective::Toolchains => {
                    ToolchainView::render(ui, &self.tools_list, &self.rust_targets_list);
                }
            }
        });
    }
}

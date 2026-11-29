import re

file_path = "ide/crates/app/src/app.rs"
with open(file_path, "r", encoding="utf-8") as f:
    content = f.read()

# 1. Replace impl Default for EmbeddedIdeApp { ... }
default_block_pattern = r"impl Default for EmbeddedIdeApp \{[\s\S]*?app\.update_target_from_probe\(\);\s*app\s*\}\s*\}"

replacement_default_and_methods = """impl Default for EmbeddedIdeApp {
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
        dock_states.insert(Perspective::DeviceConfig, WorkbenchDockStates::device_config());
        dock_states.insert(Perspective::Monitor, WorkbenchDockStates::monitor());
        dock_states.insert(Perspective::ReverseEngineering, WorkbenchDockStates::reverse_engineering());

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
            active_device: None,
            active_probe: None,
            clone_warning: None,
            target_unknown: false,
            server_error_banner: None,
            memory_browser_data: Vec::new(),
            memory_browser_base_addr: 0x20000000,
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
            is_license_accepted,
            license_dialog_state: crate::license::LicenseDialogState::default(),
            show_license_viewer: false,
            is_workbench_initialized: false,
        }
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
        project.project_dir = Some(camino::Utf8PathBuf::from_path_buf(default_proj_dir.clone()).unwrap());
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

        let _ = self.lsp_manager.start(LspServerKind::Clangd, default_proj_dir);

        let sample_su = r#"
src/main.c:13:5:main\t32\tstatic
src/main.c:28:13:SystemClock_Config\t48\tstatic
src/main.c:35:13:MX_GPIO_Init\t24\tstatic
"#;
        self.stack_records = StackUsageParser::parse(sample_su);
        self.complexity_records = CyclomaticAnalyzer::analyze_c_source("src/main.c", default_main_c);

        self.tools_list = ToolchainManager::scan_all();
        self.rust_targets_list = ToolchainManager::scan_rust_targets();

        let (disassembly, disasm_dwarf_table) = DisassemblyEngine::generate_sample_stm32_blink();
        self.disassembly = disassembly;
        self.disasm_dwarf_table = disasm_dwarf_table;
        self.disasm_diff_summary = AsmDiffEngine::generate_stm32_blink_diff();
        self.disasm_compiler_output = DisassemblyEngine::generate_compiler_output_text();
        self.disasm_selected_source_line = Some(25);

        self.available_cores = MultiCoreManager::cores_for_device("STM32F401RE");
        self.rtos_tasks = RtosInspector::sample_freertos_tasks();

        self.available_serial_ports = DeviceDiscovery::scan_serial_ports();
        self.available_probes = DeviceDiscovery::scan_probes();

        self.serial_macros = vec![
            SerialMacro { label: "AT".into(), command: "AT\\r\\n".into() },
            SerialMacro { label: "PING".into(), command: "PING\\r\\n".into() },
            SerialMacro { label: "RESET".into(), command: "RESET\\r\\n".into() },
            SerialMacro { label: "HELP".into(), command: "HELP\\r\\n".into() },
        ];

        self.svd_peripherals = SvdTreeGenerator::generate_stm32_sample();

        let default_port_name = self.available_serial_ports
            .first()
            .map(|p| p.port_name.clone())
            .unwrap_or_else(|| "No serial port".into());
        let default_probe_desc = self.available_probes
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
        let ghidra_detected = GhidraHeadlessBridge::detect_ghidra_path().is_some();
        self.re_analysis_engine = if ghidra_detected {
            "Ghidra analyzeHeadless Bridge (Detected)".to_string()
        } else {
            "Ghidra Bridge (Native Fast Fallback Engine)".to_string()
        };

        let server_url = self.remote_build_config.server_url.clone();
        let auth_token = self.remote_build_config.auth_token.clone();
        self.build_server_detector.force_check(|| detect_build_server_status(&server_url, auth_token.as_deref()));
        self.local_gcc_version = detect_local_gcc_version();

        let ws_root = if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.ends_with("release") || dir.ends_with("debug") {
                    dir.parent().and_then(|p| p.parent()).map(|p| p.to_path_buf()).unwrap_or_else(|| dir.to_path_buf())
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
    }"""

assert re.search(default_block_pattern, content), "default_block_pattern did not match"
content = re.sub(default_block_pattern, replacement_default_and_methods, content, count=1)

# Now update update() in impl eframe::App for EmbeddedIdeApp
old_update_start = """impl eframe::App for EmbeddedIdeApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame_counter += 1;

        // Periodic hardware probe & target refresh
        if self.frame_counter % 120 == 0 {
            self.available_probes = core_transport::DeviceDiscovery::scan_probes();
            self.available_serial_ports = core_transport::DeviceDiscovery::scan_serial_ports();
            self.update_target_from_probe();
        }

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
        }"""

new_update_start = """impl eframe::App for EmbeddedIdeApp {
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

        // License & Terms Acceptance Gate:
        // Blocks ALL workbench rendering and background processing until explicitly accepted.
        if !self.is_license_accepted {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(MatteBlackTheme::BG_0).inner_margin(16.0))
                .show(ctx, |ui| {
                    let action = crate::views::license_view::LicenseView::render(ui, &mut self.license_dialog_state);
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

        // Periodic hardware probe & target refresh (workbench active only)
        if self.frame_counter % 120 == 0 {
            self.available_probes = core_transport::DeviceDiscovery::scan_probes();
            self.available_serial_ports = core_transport::DeviceDiscovery::scan_serial_ports();
            self.update_target_from_probe();
        }"""

assert old_update_start in content, "old_update_start did not match"
content = content.replace(old_update_start, new_update_start, 1)

# Add license viewer window before top menu bar
old_top_menu = """        // 1. Top Menu Bar (Height: 24px)
        TopBottomPanel::top("workbench_menu_bar")"""

new_top_menu = """        if self.show_license_viewer {
            let mut open = self.show_license_viewer;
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
                    let action = crate::views::license_view::LicenseView::render(ui, &mut viewer_state);
                    if action == crate::views::license_view::LicenseActionResult::Closed {
                        open = false;
                    }
                });
            self.show_license_viewer = open;
        }

        // 1. Top Menu Bar (Height: 24px)
        TopBottomPanel::top("workbench_menu_bar")"""

assert old_top_menu in content, "old_top_menu did not match"
content = content.replace(old_top_menu, new_top_menu, 1)

# Add View License and Notices to Help menu
old_help_menu = """                        ui.menu_button("Help", |ui| {
                            let _ = ui.button("About Embedded IDE");
                        });"""

new_help_menu = """                        ui.menu_button("Help", |ui| {
                            if ui.button("📄 View License and Notices").clicked() {
                                self.show_license_viewer = true;
                                ui.close_menu();
                            }
                            let _ = ui.button("About Embedded IDE");
                        });"""

assert old_help_menu in content, "old_help_menu did not match"
content = content.replace(old_help_menu, new_help_menu, 1)

with open(file_path, "w", encoding="utf-8") as f:
    f.write(content)

print("Successfully patched app.rs!")

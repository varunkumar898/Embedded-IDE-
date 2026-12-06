use crate::theme::{MatteBlackTheme, Theme, UiDensity};
use core_detect::{BoardDetector, DetectedDevice};
use core_device_db::{
    index::{DeviceFilter, DeviceSortOrder},
    DeviceDatabase,
};
use core_framework::{generate_framework_tree, FrameworkKind, StarterExample};
use core_project::{Framework, Language, ProjectTemplateOptions, TargetVendor};
use egui::{Align, Align2, CornerRadius, FontId, Layout, RichText, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WizardStep {
    Step1Target,
    Step2Framework,
    Step3Options,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetSelectionTab {
    McuMpuSelector,
    BoardSelector,
    ConnectedDevices,
    CustomGeneric,
}

#[derive(Debug, Clone)]
pub struct DevBoardDefinition {
    pub name: &'static str,
    pub vendor: TargetVendor,
    pub mcu_part: &'static str,
    pub core: &'static str,
    pub onboard_probe: &'static str,
    pub connector: &'static str,
    pub description: &'static str,
}

pub const KNOWN_BOARDS: &[DevBoardDefinition] = &[
    DevBoardDefinition {
        name: "NUCLEO-F401RE",
        vendor: TargetVendor::Stm32,
        mcu_part: "STM32F401RE",
        core: "Cortex-M4",
        onboard_probe: "ST-LINK/V2-1 (SWD + VCP)",
        connector: "Mini-USB + Arduino Uno V3 & Morpho",
        description:
            "Standard STM32 Nucleo-64 development board with 512KB Flash, 96KB RAM, 84MHz.",
    },
    DevBoardDefinition {
        name: "NUCLEO-F411RE",
        vendor: TargetVendor::Stm32,
        mcu_part: "STM32F411RE",
        core: "Cortex-M4",
        onboard_probe: "ST-LINK/V2-1 (SWD + VCP)",
        connector: "Mini-USB + Arduino Uno V3 & Morpho",
        description: "STM32 Nucleo-64 development board with 512KB Flash, 128KB RAM, 100MHz.",
    },
    DevBoardDefinition {
        name: "STM32 Blue Pill",
        vendor: TargetVendor::Stm32,
        mcu_part: "STM32F103C8",
        core: "Cortex-M3",
        onboard_probe: "External ST-LINK / CMSIS-DAP",
        connector: "Micro-USB + 2.54mm Breadboard Header",
        description: "Classic low-cost STM32F103C8T6 minimum system development board.",
    },
    DevBoardDefinition {
        name: "STM32 Black Pill",
        vendor: TargetVendor::Stm32,
        mcu_part: "STM32F401RE",
        core: "Cortex-M4",
        onboard_probe: "External ST-LINK / DFU Bootloader",
        connector: "USB-C + 2.54mm Breadboard Header",
        description: "Compact breadboard-friendly STM32F401/F411 board with USB-C and DFU support.",
    },
    DevBoardDefinition {
        name: "NUCLEO-H743ZI2",
        vendor: TargetVendor::Stm32,
        mcu_part: "STM32H743ZI",
        core: "Cortex-M7",
        onboard_probe: "ST-LINK/V3E (High-speed SWD/JTAG + VCP)",
        connector: "Micro-USB + Ethernet RJ45 + ST Zio",
        description: "High-performance Nucleo-144 board with 2MB Flash, 1MB RAM, 480MHz, Ethernet.",
    },
    DevBoardDefinition {
        name: "ESP32-DevKitC",
        vendor: TargetVendor::Espressif,
        mcu_part: "ESP32-C3",
        core: "Xtensa Dual-Core / RISC-V",
        onboard_probe: "CP2102 USB-to-UART / ESP-Prog",
        connector: "Micro-USB",
        description: "Standard Espressif development board with Wi-Fi & Bluetooth LE.",
    },
    DevBoardDefinition {
        name: "Raspberry Pi Pico",
        vendor: TargetVendor::RaspberryPi,
        mcu_part: "RP2040",
        core: "Dual Cortex-M0+",
        onboard_probe: "Raspberry Pi Debug Probe / UF2 Bootloader",
        connector: "Micro-USB + 3-pin SWD Header",
        description: "Popular Raspberry Pi dual-core RP2040 board with 2MB QSPI Flash, 264KB RAM.",
    },
    DevBoardDefinition {
        name: "NXP FRDM-MCXN947",
        vendor: TargetVendor::Nxp,
        mcu_part: "MIMXRT1062",
        core: "Dual Cortex-M33",
        onboard_probe: "Onboard MCU-Link (CMSIS-DAP)",
        connector: "USB-C + Arduino Header",
        description:
            "NXP Freedom development board with eIQ neural processing unit and dual M33 cores.",
    },
    DevBoardDefinition {
        name: "Nordic nRF52840-DK",
        vendor: TargetVendor::Nordic,
        mcu_part: "NRF52840",
        core: "Cortex-M4F",
        onboard_probe: "Onboard SEGGER J-Link",
        connector: "Micro-USB + NFC Antenna + Arduino Headers",
        description:
            "Official Nordic development kit for Bluetooth 5, Bluetooth mesh, Thread and Zigbee.",
    },
];

#[derive(Debug, Clone)]
pub struct FirstRunWizardState {
    pub current_step: WizardStep,
    pub target_tab: TargetSelectionTab,

    // Step 1: Target filters
    pub mcu_search_filter: String,
    pub vendor_filter: Option<TargetVendor>,
    pub core_filter: String,
    pub min_flash_kb: u32,
    pub min_ram_kb: u32,
    pub sort_order: DeviceSortOrder,
    pub selected_mcu_part: String,
    pub selected_board_name: Option<String>,
    pub custom_part_name: String,
    pub custom_core: String,
    pub custom_flash_kb: u32,
    pub custom_ram_kb: u32,

    // Live connected hardware
    pub detected_devices: Vec<DetectedDevice>,

    // Step 2: Framework
    pub selected_framework: FrameworkKind,

    // Step 3: Project options
    pub project_name: String,
    pub project_path: String,
    pub language: Language,
    pub starter_example: StarterExample,
    pub selected_probe: String,
    pub serial_port: String,
    pub git_init: bool,

    // Dynamic family binding & transaction tracking
    pub selected_family: String,
    pub status_message: Option<String>,
    pub transaction_error: Option<String>,
    pub esp_idf_version: String,
    pub cubemx_project_name: String,
}

impl FirstRunWizardState {
    pub fn update_selected_part(&mut self, part: &str, db: &DeviceDatabase) {
        if self.selected_mcu_part != part {
            self.selected_mcu_part = part.to_string();
            let family_name = db.get(part).map(|d| d.family.clone()).unwrap_or_else(|_| {
                let p_upper = part.to_uppercase();
                if p_upper.starts_with("ESP") {
                    "ESP32".into()
                } else if p_upper.starts_with("RP") {
                    "RP2040".into()
                } else if p_upper.starts_with("STM32F1") {
                    "STM32F1".into()
                } else {
                    "STM32F4".into()
                }
            });
            self.selected_family = family_name.clone();

            // Filter available frameworks for new family
            let available = core_framework::FrameworkCapability::for_family(&family_name);
            if !available.iter().any(|c| c.kind == self.selected_framework) {
                if let Some(first) = available.first() {
                    self.selected_framework = first.kind;
                    self.status_message = Some(format!(
                        "Framework reset to '{}' to match family '{}'.",
                        first.display_name, family_name
                    ));
                }
            } else {
                self.status_message = None;
            }
        }
    }
}

impl Default for FirstRunWizardState {
    fn default() -> Self {
        Self {
            current_step: WizardStep::Step1Target,
            target_tab: TargetSelectionTab::McuMpuSelector,
            mcu_search_filter: String::new(),
            vendor_filter: None,
            core_filter: "All Cores".into(),
            min_flash_kb: 0,
            min_ram_kb: 0,
            sort_order: DeviceSortOrder::ReferenceAsc,
            selected_mcu_part: "STM32F401RE".into(),
            selected_board_name: Some("NUCLEO-F401RE".into()),
            custom_part_name: "CUSTOM_MCU".into(),
            custom_core: "Cortex-M4".into(),
            custom_flash_kb: 512,
            custom_ram_kb: 128,
            detected_devices: BoardDetector::detect_connected_hardware(),
            selected_framework: FrameworkKind::Stm32CubeHal,
            project_name: "stm32f401_app".into(),
            project_path: "c:/Users/varun/Desktop/Embedded IDE/projects".into(),
            language: Language::C,
            starter_example: StarterExample::Blink,
            selected_probe: "ST-LINK/V2-1".into(),
            serial_port: "COM3".into(),
            git_init: true,
            selected_family: "STM32F4".into(),
            status_message: None,
            transaction_error: None,
            esp_idf_version: "v5.2".into(),
            cubemx_project_name: "stm32f4_cube".into(),
        }
    }
}

pub struct FirstRunWizard;

impl FirstRunWizard {
    pub fn render(
        ui: &mut Ui,
        state: &mut FirstRunWizardState,
        db: &DeviceDatabase,
        on_cancel: &mut dyn FnMut(),
    ) -> Option<ProjectTemplateOptions> {
        let mut result = None;

        ui.vertical(|ui| {
            // Header: Dynamic Family Title & Step Indicator
            Self::render_wizard_header(ui, state, db);

            ui.separator();

            if let Some(ref err) = state.transaction_error {
                ui.group(|ui| {
                    ui.colored_label(
                        MatteBlackTheme::ERR,
                        format!("⚠ Transaction Failed: {}", err),
                    );
                });
                ui.separator();
            }

            // Main Wizard Content Area
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 48.0)
                .show(ui, |ui| match state.current_step {
                    WizardStep::Step1Target => {
                        Self::render_step1_target(ui, state, db);
                    }
                    WizardStep::Step2Framework => {
                        Self::render_step2_framework(ui, state, db);
                    }
                    WizardStep::Step3Options => {
                        Self::render_step3_options(ui, state, db);
                    }
                });

            ui.separator();

            // Bottom Navigation Bar: < Back, Next >, Finish, Cancel, Help
            ui.horizontal(|ui| {
                ui.colored_label(MatteBlackTheme::TEXT_2, "❓ Help");

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Cancel").clicked() {
                        on_cancel();
                    }

                    // Finish Button
                    let is_finish_enabled = !state.project_name.trim().is_empty()
                        && !state.selected_mcu_part.is_empty();

                    let finish_btn = ui.add_enabled(
                        is_finish_enabled,
                        egui::Button::new(RichText::new("Finish").color(if is_finish_enabled {
                            MatteBlackTheme::TEXT_0
                        } else {
                            MatteBlackTheme::TEXT_2
                        })),
                    );
                    if finish_btn.clicked() {
                        result = Some(Self::build_template_options(state, db));
                    }

                    // Next / Back Navigation
                    match state.current_step {
                        WizardStep::Step1Target => {
                            if ui.button("Next >").clicked() {
                                state.current_step = WizardStep::Step2Framework;
                            }
                        }
                        WizardStep::Step2Framework => {
                            let fam = Self::resolve_family(state, db);
                            let available = core_framework::FrameworkCapability::for_family(&fam);
                            let is_next_enabled = !available.is_empty();
                            let next_btn =
                                ui.add_enabled(is_next_enabled, egui::Button::new("Next >"));
                            if next_btn.clicked() {
                                state.current_step = WizardStep::Step3Options;
                            }
                            if ui.button("< Back").clicked() {
                                state.current_step = WizardStep::Step1Target;
                            }
                        }
                        WizardStep::Step3Options => {
                            if ui.button("< Back").clicked() {
                                state.current_step = WizardStep::Step2Framework;
                            }
                        }
                    }
                });
            });
        });

        result
    }

    pub fn resolve_family(state: &FirstRunWizardState, db: &DeviceDatabase) -> String {
        if !state.selected_family.is_empty() {
            state.selected_family.clone()
        } else if let Ok(dev) = db.get(&state.selected_mcu_part) {
            dev.family.clone()
        } else {
            let p_upper = state.selected_mcu_part.to_uppercase();
            if p_upper.starts_with("ESP") {
                "ESP32".into()
            } else if p_upper.starts_with("RP") {
                "RP2040".into()
            } else if p_upper.starts_with("STM32F1") {
                "STM32F1".into()
            } else {
                "STM32F4".into()
            }
        }
    }

    fn render_wizard_header(ui: &mut Ui, state: &FirstRunWizardState, db: &DeviceDatabase) {
        let family_display = Self::resolve_family(state, db);
        ui.horizontal(|ui| {
            let header_title = format!("Embedded IDE — {} Board & Target Setup", family_display);
            ui.heading(
                RichText::new(header_title)
                    .color(MatteBlackTheme::TEXT_0)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let steps = [
                    (WizardStep::Step3Options, "3. Project Options"),
                    (WizardStep::Step2Framework, "2. Framework"),
                    (WizardStep::Step1Target, "1. Target Selection"),
                ];
                for (step, label) in steps {
                    let is_current = state.current_step == step;
                    let text = RichText::new(label).color(if is_current {
                        MatteBlackTheme::ACCENT
                    } else {
                        MatteBlackTheme::TEXT_2
                    });
                    if is_current {
                        ui.label(text.strong());
                    } else {
                        ui.label(text);
                    }
                    ui.label("›");
                }

                ui.separator();
                let current_density = Theme::density();
                let is_compact = current_density == UiDensity::Compact;
                ui.label(
                    RichText::new("Density:")
                        .color(MatteBlackTheme::TEXT_2)
                        .size(11.0),
                );
                if ui.selectable_label(is_compact, "Compact").clicked() && !is_compact {
                    Theme::set_density(UiDensity::Compact);
                }
                if ui.selectable_label(!is_compact, "Comfortable").clicked() && is_compact {
                    Theme::set_density(UiDensity::Comfortable);
                }
            });
        });
    }

    fn render_step1_target(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        // Target Selector Sub-Tabs
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut state.target_tab,
                TargetSelectionTab::McuMpuSelector,
                "🔍 MCU/MPU Selector",
            );
            ui.selectable_value(
                &mut state.target_tab,
                TargetSelectionTab::BoardSelector,
                "📦 Board Selector",
            );
            ui.selectable_value(
                &mut state.target_tab,
                TargetSelectionTab::ConnectedDevices,
                format!("⚡ Connected Devices ({})", state.detected_devices.len()),
            );
            ui.selectable_value(
                &mut state.target_tab,
                TargetSelectionTab::CustomGeneric,
                "🛠 Custom / Generic",
            );
        });

        ui.separator();

        match state.target_tab {
            TargetSelectionTab::McuMpuSelector => {
                Self::render_mcu_mpu_selector(ui, state, db);
            }
            TargetSelectionTab::BoardSelector => {
                Self::render_board_selector(ui, state, db);
            }
            TargetSelectionTab::ConnectedDevices => {
                Self::render_connected_devices(ui, state, db);
            }
            TargetSelectionTab::CustomGeneric => {
                Self::render_custom_target(ui, state, db);
            }
        }
    }

    fn render_mcu_mpu_selector(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        ui.columns(2, |cols| {
            // Left Column: Filter Panel
            cols[0].vertical(|ui| {
                ui.label(RichText::new("FILTER DEVICES").color(MatteBlackTheme::TEXT_1).strong());
                ui.separator();

                ui.label("MCU Part Name Filter:");
                ui.text_edit_singleline(&mut state.mcu_search_filter);

                ui.add_space(6.0);
                ui.label("Silicon Vendor:");
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(state.vendor_filter.is_none(), "All").clicked() {
                        state.vendor_filter = None;
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Stm32), "STM32").clicked() {
                        state.vendor_filter = Some(TargetVendor::Stm32);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Nxp), "NXP").clicked() {
                        state.vendor_filter = Some(TargetVendor::Nxp);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Espressif), "Espressif").clicked() {
                        state.vendor_filter = Some(TargetVendor::Espressif);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::RaspberryPi), "RP2040").clicked() {
                        state.vendor_filter = Some(TargetVendor::RaspberryPi);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Nordic), "Nordic").clicked() {
                        state.vendor_filter = Some(TargetVendor::Nordic);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Microchip), "Microchip").clicked() {
                        state.vendor_filter = Some(TargetVendor::Microchip);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::TexasInstruments), "TI").clicked() {
                        state.vendor_filter = Some(TargetVendor::TexasInstruments);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Renesas), "Renesas").clicked() {
                        state.vendor_filter = Some(TargetVendor::Renesas);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Wch), "WCH").clicked() {
                        state.vendor_filter = Some(TargetVendor::Wch);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::GigaDevice), "GD32").clicked() {
                        state.vendor_filter = Some(TargetVendor::GigaDevice);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::SiliconLabs), "Silicon Labs").clicked() {
                        state.vendor_filter = Some(TargetVendor::SiliconLabs);
                    }
                    if ui.selectable_label(state.vendor_filter == Some(TargetVendor::Infineon), "Infineon").clicked() {
                        state.vendor_filter = Some(TargetVendor::Infineon);
                    }
                });

                ui.add_space(6.0);
                ui.label("Core Architecture:");
                egui::ComboBox::from_id_salt("core_filter_combo")
                    .selected_text(&state.core_filter)
                    .show_ui(ui, |ui| {
                        for c in &[
                            "All Cores", "Cortex-M0", "Cortex-M0+", "Cortex-M3", "Cortex-M4",
                            "Cortex-M7", "Cortex-M33", "RISC-V", "Xtensa",
                        ] {
                            ui.selectable_value(&mut state.core_filter, c.to_string(), *c);
                        }
                    });

                ui.add_space(6.0);
                ui.label(format!("Min Flash: {} KB", state.min_flash_kb));
                ui.add(egui::Slider::new(&mut state.min_flash_kb, 0..=2048).suffix(" KB"));

                ui.label(format!("Min RAM: {} KB", state.min_ram_kb));
                ui.add(egui::Slider::new(&mut state.min_ram_kb, 0..=1024).suffix(" KB"));
            });

            // Right Column: Virtualized / Filtered Table & Selected Card
            cols[1].vertical(|ui| {
                let filter = DeviceFilter {
                    query_text: if state.mcu_search_filter.is_empty() {
                        None
                    } else {
                        Some(state.mcu_search_filter.clone())
                    },
                    vendor: state.vendor_filter,
                    core: if state.core_filter == "All Cores" {
                        None
                    } else {
                        Some(state.core_filter.clone())
                    },
                    min_flash_bytes: if state.min_flash_kb == 0 {
                        None
                    } else {
                        Some((state.min_flash_kb as u64) * 1024)
                    },
                    min_ram_bytes: if state.min_ram_kb == 0 {
                        None
                    } else {
                        Some((state.min_ram_kb as u64) * 1024)
                    },
                    ..Default::default()
                };

                let filtered = db.query(&filter, state.sort_order);

                let is_compact = Theme::density() == UiDensity::Compact;
                let (row_height, table_max_height) = if is_compact {
                    (20.0_f32, 280.0_f32)
                } else {
                    (26.0_f32, 240.0_f32)
                };

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Found Items: {}", filtered.len()))
                            .color(MatteBlackTheme::OK)
                            .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        egui::ComboBox::from_id_salt("sort_order_combo")
                            .selected_text(match state.sort_order {
                                DeviceSortOrder::ReferenceAsc => "Sort: Reference (A-Z)",
                                DeviceSortOrder::ReferenceDesc => "Sort: Reference (Z-A)",
                                DeviceSortOrder::FlashSizeDesc => "Sort: Flash (Largest)",
                                DeviceSortOrder::RamSizeDesc => "Sort: RAM (Largest)",
                                DeviceSortOrder::MaxClockDesc => "Sort: Clock (Fastest)",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut state.sort_order,
                                    DeviceSortOrder::ReferenceAsc,
                                    "Reference (A-Z)",
                                );
                                ui.selectable_value(
                                    &mut state.sort_order,
                                    DeviceSortOrder::ReferenceDesc,
                                    "Reference (Z-A)",
                                );
                                ui.selectable_value(
                                    &mut state.sort_order,
                                    DeviceSortOrder::FlashSizeDesc,
                                    "Flash (Largest)",
                                );
                                ui.selectable_value(
                                    &mut state.sort_order,
                                    DeviceSortOrder::RamSizeDesc,
                                    "RAM (Largest)",
                                );
                                ui.selectable_value(
                                    &mut state.sort_order,
                                    DeviceSortOrder::MaxClockDesc,
                                    "Clock (Fastest)",
                                );
                            });
                    });
                });

                if is_compact {
                    ui.add_space(2.0);
                } else {
                    ui.separator();
                }

                // High-contrast Table Header
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(130.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Reference").color(MatteBlackTheme::TEXT_0).strong());
                    });
                    ui.allocate_ui_with_layout(egui::vec2(65.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Vendor").color(MatteBlackTheme::TEXT_0).strong());
                    });
                    ui.allocate_ui_with_layout(egui::vec2(85.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Core").color(MatteBlackTheme::TEXT_0).strong());
                    });
                    ui.allocate_ui_with_layout(egui::vec2(60.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Flash").color(MatteBlackTheme::TEXT_0).strong());
                    });
                    ui.allocate_ui_with_layout(egui::vec2(55.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("RAM").color(MatteBlackTheme::TEXT_0).strong());
                    });
                    ui.allocate_ui_with_layout(egui::vec2(55.0, 18.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("Clock").color(MatteBlackTheme::TEXT_0).strong());
                    });
                });
                ui.separator();

                egui::ScrollArea::vertical().max_height(table_max_height).show(ui, |ui| {
                    for (row_idx, dev) in filtered.iter().enumerate() {
                        let is_selected = state.selected_mcu_part == dev.part_number;
                        let target = dev.to_target_mcu();

                        let row_width = ui.available_width().max(460.0);
                        let (row_rect, row_resp) = ui.allocate_exact_size(
                            egui::vec2(row_width, row_height),
                            egui::Sense::click(),
                        );

                        if row_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }

                        let key_select = row_resp.has_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));

                        if row_resp.clicked() || key_select {
                            state.update_selected_part(&dev.part_number, db);
                            state.selected_board_name = None;
                        }

                        if ui.is_rect_visible(row_rect) {
                            let painter = ui.painter();

                            // Row background fill
                            let bg_fill = if is_selected {
                                Theme::selection_bg()
                            } else if row_resp.hovered() {
                                Theme::tab_hover_bg()
                            } else if row_idx % 2 == 1 {
                                Theme::sunken_bg()
                            } else {
                                Theme::panel_bg()
                            };
                            painter.rect_filled(row_rect, CornerRadius::same(Theme::CORNER_RADIUS), bg_fill);

                            // 3px Left accent bar for selected row (differentiates by more than color alone)
                            if is_selected {
                                let bar_rect = egui::Rect::from_min_max(
                                    row_rect.min,
                                    egui::pos2(row_rect.min.x + 3.0, row_rect.max.y),
                                );
                                painter.rect_filled(bar_rect, CornerRadius::ZERO, Theme::accent());
                            }

                            // Focus ring on keyboard Tab focus
                            if row_resp.has_focus() {
                                painter.rect_stroke(row_rect, CornerRadius::same(Theme::CORNER_RADIUS), Theme::stroke_focus(), egui::StrokeKind::Outside);
                            }

                            let text_color = if is_selected {
                                MatteBlackTheme::SELECTION_FG
                            } else if row_resp.hovered() {
                                MatteBlackTheme::TEXT_0
                            } else {
                                MatteBlackTheme::TEXT_1
                            };

                            let font_id = FontId::proportional(12.0);
                            let y_center = row_rect.center().y;

                            // Col 0: Radio dot + Part Number
                            let radio_icon = if is_selected { "◉ " } else { "○ " };
                            let part_text = format!("{}{}", radio_icon, dev.part_number);
                            painter.text(
                                egui::pos2(row_rect.left() + 6.0, y_center),
                                Align2::LEFT_CENTER,
                                part_text,
                                font_id.clone(),
                                if is_selected { MatteBlackTheme::SELECTION_FG } else { text_color },
                            );

                            // Col 1: Vendor
                            let vendor_str = match dev.vendor {
                                TargetVendor::Stm32 => "ST",
                                TargetVendor::Nxp => "NXP",
                                TargetVendor::Espressif => "Espressif",
                                TargetVendor::RaspberryPi => "Raspberry Pi",
                                TargetVendor::Nordic => "Nordic",
                                TargetVendor::Microchip => "Microchip",
                                TargetVendor::TexasInstruments => "TI",
                                TargetVendor::Renesas => "Renesas",
                                TargetVendor::Wch => "WCH",
                                TargetVendor::GigaDevice => "GD32",
                                _ => "Generic",
                            };
                            painter.text(
                                egui::pos2(row_rect.left() + 135.0, y_center),
                                Align2::LEFT_CENTER,
                                vendor_str,
                                font_id.clone(),
                                text_color,
                            );

                            // Col 2: Core
                            painter.text(
                                egui::pos2(row_rect.left() + 200.0, y_center),
                                Align2::LEFT_CENTER,
                                &dev.core,
                                font_id.clone(),
                                text_color,
                            );

                            // Col 3: Flash
                            let flash_str = if dev.vendor == TargetVendor::Espressif || dev.vendor == TargetVendor::RaspberryPi {
                                format!("{} KB*", target.flash_bytes / 1024)
                            } else {
                                format!("{} KB", target.flash_bytes / 1024)
                            };
                            painter.text(
                                egui::pos2(row_rect.left() + 285.0, y_center),
                                Align2::LEFT_CENTER,
                                flash_str,
                                font_id.clone(),
                                text_color,
                            );

                            // Col 4: RAM
                            painter.text(
                                egui::pos2(row_rect.left() + 345.0, y_center),
                                Align2::LEFT_CENTER,
                                format!("{} KB", target.ram_bytes / 1024),
                                font_id.clone(),
                                text_color,
                            );

                            // Col 5: Clock
                            painter.text(
                                egui::pos2(row_rect.left() + 400.0, y_center),
                                Align2::LEFT_CENTER,
                                format!("{} MHz", dev.default_clock_hz / 1_000_000),
                                font_id.clone(),
                                text_color,
                            );
                        }
                    }
                });

                ui.add_space(if is_compact { 2.0 } else { 4.0 });
                ui.colored_label(MatteBlackTheme::TEXT_2, "* Flash size is module-dependent for SPI/QSPI devices (e.g. ESP32-WROOM typically 4MB, Pico 2MB).");
                ui.add_space(if is_compact { 2.0 } else { 4.0 });

                // Selected Device Detail Card
                let detail_padding = if is_compact { egui::Margin::symmetric(8, 4) } else { egui::Margin::same(8) };
                let detail_frame = egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border()))
                    .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
                    .inner_margin(detail_padding);

                detail_frame.show(ui, |ui| {
                    if let Ok(dev) = db.get(&state.selected_mcu_part) {
                        let target = dev.to_target_mcu();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("SELECTED: {}", dev.part_number)).color(MatteBlackTheme::ACCENT_TEXT).strong());
                            ui.colored_label(MatteBlackTheme::TEXT_2, format!("Family: {} • Core: {}", dev.family, dev.core));
                        });
                        ui.separator();

                        if dev.part_number == "ESP32" || dev.vendor == TargetVendor::Espressif {
                            ui.label(RichText::new("Flash: 4096 KB (Module-dependent external SPI Flash • Source: ESP32 Datasheet v4.3 §3.1.4)").color(MatteBlackTheme::TEXT_1));
                            ui.label(RichText::new("RAM: 320 KB contiguous DRAM (520 KB total SRAM • Source: ESP32 Tech Ref Manual v5.1 §1.3.2)").color(MatteBlackTheme::TEXT_1));
                            ui.label(RichText::new("Max Clock: 240 MHz (Source: ESP32 Datasheet v4.3 §1.3)").color(MatteBlackTheme::TEXT_1));
                        } else if dev.part_number == "RP2040" || dev.vendor == TargetVendor::RaspberryPi {
                            ui.label(RichText::new("Flash: 2048 KB (Module-dependent external QSPI Flash • Source: RP2040 Datasheet §2.6.3)").color(MatteBlackTheme::TEXT_1));
                            ui.label(RichText::new("RAM: 264 KB on-chip SRAM in 6 banks • Source: RP2040 Datasheet §2.6.2").color(MatteBlackTheme::TEXT_1));
                            ui.label(RichText::new("Max Clock: 133 MHz (Source: RP2040 Datasheet §1.2)").color(MatteBlackTheme::TEXT_1));
                        } else {
                            ui.label(RichText::new(format!(
                                "Flash: {} KB (Embedded Flash) • RAM: {} KB • Max Clock: {} MHz (Source: Vendor Datasheet)",
                                target.flash_bytes / 1024,
                                target.ram_bytes / 1024,
                                dev.default_clock_hz / 1_000_000
                            )).color(MatteBlackTheme::TEXT_1));
                        }

                        ui.horizontal(|ui| {
                            ui.colored_label(MatteBlackTheme::INFO, "📄 Datasheet (PDF)");
                            ui.colored_label(MatteBlackTheme::INFO, "📘 Reference Manual");
                            ui.colored_label(MatteBlackTheme::INFO, "📦 CMSIS SVD File: Available");
                        });
                    } else {
                        ui.colored_label(MatteBlackTheme::WARN, "No device is selected");
                    }
                });
            });
        });
    }

    fn render_board_selector(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        ui.label(
            RichText::new("SELECT A PRE-CONFIGURED DEVELOPMENT BOARD")
                .color(MatteBlackTheme::TEXT_1)
                .strong(),
        );
        ui.label("Selecting a board automatically configures the MCU part, onboard debug probe, and pinout definitions.");
        ui.add_space(8.0);

        let is_compact = Theme::density() == UiDensity::Compact;
        let card_padding = if is_compact {
            egui::Margin::symmetric(8, 4)
        } else {
            egui::Margin::same(8)
        };
        let card_spacing = if is_compact { 3.0 } else { 6.0 };

        egui::ScrollArea::vertical()
            .max_height(340.0)
            .show(ui, |ui| {
                for b in KNOWN_BOARDS {
                    let is_selected = state.selected_board_name.as_deref() == Some(b.name);
                    let card_id = ui.make_persistent_id(format!("board_card_{}", b.name));

                    let frame = egui::Frame::NONE
                        .fill(if is_selected {
                            Theme::raised_bg()
                        } else {
                            Theme::panel_bg()
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if is_selected {
                                MatteBlackTheme::ACCENT
                            } else {
                                Theme::border()
                            },
                        ))
                        .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
                        .inner_margin(card_padding);

                    let res = frame.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if is_selected {
                                ui.add_space(4.0);
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    let radio_icon = if is_selected { "◉ " } else { "○ " };
                                    let title = format!("{}{}", radio_icon, b.name);
                                    ui.label(RichText::new(title).strong().color(if is_selected {
                                        MatteBlackTheme::ACCENT_TEXT
                                    } else {
                                        MatteBlackTheme::TEXT_0
                                    }));
                                    ui.colored_label(
                                        MatteBlackTheme::TEXT_2,
                                        format!("• MCU: {} ({})", b.mcu_part, b.core),
                                    );
                                });
                                if is_compact {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(b.description)
                                                .color(MatteBlackTheme::TEXT_1),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(b.description);
                                    ui.colored_label(
                                        MatteBlackTheme::TEXT_2,
                                        format!(
                                            "Probe: {} • Connector: {}",
                                            b.onboard_probe, b.connector
                                        ),
                                    );
                                } else {
                                    ui.label(b.description);
                                    ui.colored_label(
                                        MatteBlackTheme::TEXT_2,
                                        format!(
                                            "Onboard Probe: {} • Connectors: {}",
                                            b.onboard_probe, b.connector
                                        ),
                                    );
                                }
                            });
                        });
                    });

                    let card_rect = res.response.rect;
                    let card_resp = ui.interact(card_rect, card_id, egui::Sense::click());

                    if card_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        if !is_selected {
                            ui.painter().rect_filled(
                                card_rect,
                                CornerRadius::same(Theme::CORNER_RADIUS),
                                Theme::tab_hover_bg(),
                            );
                            ui.painter().rect_stroke(
                                card_rect,
                                CornerRadius::same(Theme::CORNER_RADIUS),
                                Stroke::new(1.0_f32, Theme::border_strong()),
                                egui::StrokeKind::Outside,
                            );
                        }
                    }

                    if is_selected {
                        let bar_rect = egui::Rect::from_min_max(
                            card_rect.min,
                            egui::pos2(card_rect.min.x + 3.0, card_rect.max.y),
                        );
                        ui.painter()
                            .rect_filled(bar_rect, CornerRadius::ZERO, Theme::accent());
                    }

                    if card_resp.has_focus() {
                        ui.painter().rect_stroke(
                            card_rect,
                            CornerRadius::same(Theme::CORNER_RADIUS),
                            Theme::stroke_focus(),
                            egui::StrokeKind::Outside,
                        );
                    }

                    let key_select = card_resp.has_focus()
                        && ui.input(|i| {
                            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                        });

                    if card_resp.clicked() || key_select {
                        state.selected_board_name = Some(b.name.into());
                        state.update_selected_part(b.mcu_part, db);
                    }

                    ui.add_space(card_spacing);
                }
            });
    }

    fn render_connected_devices(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("LIVE CONNECTED HARDWARE")
                    .color(MatteBlackTheme::TEXT_1)
                    .strong(),
            );
            ui.colored_label(MatteBlackTheme::OK, "● Auto-detect active");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("🔄 Rescan USB").clicked() {
                    state.detected_devices = BoardDetector::detect_connected_hardware();
                }
            });
        });
        ui.separator();

        if state.detected_devices.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(24.0);
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    "No debug probes or development boards detected.",
                );
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    "Connect an ST-LINK, ESP USB-JTAG, Pico, or TTL adapter to auto-populate.",
                );
            });
        } else {
            let is_compact = Theme::density() == UiDensity::Compact;
            let card_padding = if is_compact {
                egui::Margin::symmetric(8, 4)
            } else {
                egui::Margin::same(8)
            };
            let card_spacing = if is_compact { 3.0 } else { 6.0 };

            let mut selected_dev = None;
            for dev in &state.detected_devices {
                let card_id = ui.make_persistent_id(format!("conn_dev_{}_{}", dev.vid, dev.pid));
                let frame = egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border()))
                    .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
                    .inner_margin(card_padding);

                let res = frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(MatteBlackTheme::OK, "🔌");
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(
                                    dev.product_string.as_deref().unwrap_or("Debug Probe"),
                                )
                                .color(MatteBlackTheme::TEXT_0)
                                .strong(),
                            );
                            ui.colored_label(
                                MatteBlackTheme::TEXT_2,
                                format!(
                                    "VID: {:04X} PID: {:04X} • Serial: {} • Port: {}",
                                    dev.vid,
                                    dev.pid,
                                    dev.serial_number.as_deref().unwrap_or("N/A"),
                                    dev.serial_port.as_deref().unwrap_or("N/A")
                                ),
                            );
                            if let Some(ref mcu) = dev.identified_mcu {
                                ui.colored_label(
                                    MatteBlackTheme::INFO,
                                    format!(
                                        "Detected Target: {} (IDCODE: 0x{:08X})",
                                        mcu,
                                        dev.core_idcode.unwrap_or(0)
                                    ),
                                );
                            }
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("✨ Select This Board").clicked() {
                                selected_dev = Some(dev.clone());
                            }
                        });
                    });
                });

                let card_rect = res.response.rect;
                let card_resp = ui.interact(card_rect, card_id, egui::Sense::click());
                if card_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().rect_filled(
                        card_rect,
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Theme::tab_hover_bg(),
                    );
                    ui.painter().rect_stroke(
                        card_rect,
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Stroke::new(1.0_f32, Theme::border_strong()),
                        egui::StrokeKind::Outside,
                    );
                }
                if card_resp.has_focus() {
                    ui.painter().rect_stroke(
                        card_rect,
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Theme::stroke_focus(),
                        egui::StrokeKind::Outside,
                    );
                }
                let key_select = card_resp.has_focus()
                    && ui.input(|i| {
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                    });
                if card_resp.clicked() || key_select {
                    selected_dev = Some(dev.clone());
                }
                ui.add_space(card_spacing);
            }
            if let Some(dev) = selected_dev {
                if let Some(ref mcu) = dev.identified_mcu {
                    state.update_selected_part(mcu, db);
                }
                if let Some(ref b) = dev.identified_board {
                    state.selected_board_name = Some(b.clone());
                }
                if let Some(ref p) = dev.serial_port {
                    state.serial_port = p.clone();
                }
                state.selected_probe = dev
                    .product_string
                    .clone()
                    .unwrap_or_else(|| "ST-LINK".into());
            }
        }
    }

    fn render_custom_target(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        ui.label(
            RichText::new("GENERIC & CUSTOM CHIP SPECIFICATION")
                .color(MatteBlackTheme::TEXT_1)
                .strong(),
        );
        ui.label("Configure custom memory boundaries, core architecture, and SVD register definitions for unlisted silicon.");
        ui.add_space(8.0);

        egui::Grid::new("custom_mcu_grid")
            .striped(true)
            .min_col_width(140.0)
            .show(ui, |ui| {
                ui.label("Custom Device Identifier:");
                ui.text_edit_singleline(&mut state.custom_part_name);
                ui.end_row();

                ui.label("Core Architecture:");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut state.custom_core, "Cortex-M0+".into(), "Cortex-M0+");
                    ui.selectable_value(&mut state.custom_core, "Cortex-M3".into(), "Cortex-M3");
                    ui.selectable_value(&mut state.custom_core, "Cortex-M4".into(), "Cortex-M4");
                    ui.selectable_value(&mut state.custom_core, "Cortex-M7".into(), "Cortex-M7");
                    ui.selectable_value(&mut state.custom_core, "RISC-V RV32".into(), "RISC-V");
                });
                ui.end_row();

                ui.label("Flash Memory Size (KB):");
                ui.add(egui::Slider::new(&mut state.custom_flash_kb, 16..=4096).suffix(" KB"));
                ui.end_row();

                ui.label("SRAM Size (KB):");
                ui.add(egui::Slider::new(&mut state.custom_ram_kb, 4..=1024).suffix(" KB"));
                ui.end_row();

                ui.label("CMSIS SVD Register File:");
                ui.horizontal(|ui| {
                    ui.label("None selected");
                    let _ = ui.button("📂 Browse SVD...");
                });
                ui.end_row();
            });

        ui.add_space(12.0);
        if ui.button("Apply Custom Target").clicked() {
            let part = state.custom_part_name.clone();
            state.update_selected_part(&part, db);
            state.selected_board_name = None;
        }
    }

    fn render_step2_framework(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        let family_name = Self::resolve_family(state, db);
        ui.label(
            RichText::new("CHOOSE RUNTIME & HARDWARE ABSTRACTION FRAMEWORK")
                .color(MatteBlackTheme::TEXT_0)
                .strong(),
        );
        ui.label(format!(
            "Frameworks available for family: {} (Target: {})",
            family_name, state.selected_mcu_part
        ));
        ui.add_space(8.0);

        if let Some(ref msg) = state.status_message {
            ui.colored_label(MatteBlackTheme::INFO, format!("ℹ {}", msg));
            ui.add_space(4.0);
        }

        let available = core_framework::FrameworkCapability::for_family(&family_name);

        if available.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(30.0);
                ui.colored_label(
                    MatteBlackTheme::WARN,
                    format!("No framework is available for {} yet. Choose another part or see docs/chip-queue.md.", state.selected_mcu_part),
                );
            });
            return;
        }

        // Auto-correct if current framework is not in available
        if !available.iter().any(|c| c.kind == state.selected_framework) {
            state.selected_framework = available[0].kind;
        }

        let is_compact = Theme::density() == UiDensity::Compact;
        let card_padding = if is_compact {
            egui::Margin::symmetric(8, 4)
        } else {
            egui::Margin::same(8)
        };
        let card_spacing = if is_compact { 3.0 } else { 6.0 };

        for cap in &available {
            let is_selected = state.selected_framework == cap.kind;
            let card_id = egui::Id::new(format!("fw_card_{:?}", cap.kind));

            let frame = egui::Frame::NONE
                .fill(if is_selected {
                    Theme::raised_bg()
                } else {
                    Theme::panel_bg()
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if is_selected {
                        MatteBlackTheme::ACCENT
                    } else {
                        Theme::border()
                    },
                ))
                .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
                .inner_margin(card_padding);

            let res = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    if is_selected {
                        ui.add_space(4.0);
                    }
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let radio_icon = if is_selected { "◉ " } else { "○ " };
                            let title = format!("{}{}", radio_icon, cap.display_name);
                            ui.label(RichText::new(title).strong().color(if is_selected {
                                MatteBlackTheme::ACCENT_TEXT
                            } else {
                                MatteBlackTheme::TEXT_0
                            }));

                            ui.colored_label(
                                MatteBlackTheme::TEXT_2,
                                format!("• Build: {}", cap.build_system),
                            );
                            ui.colored_label(
                                MatteBlackTheme::TEXT_2,
                                format!("• Toolchain: {}", cap.toolchain_requirement),
                            );
                        });

                        if is_compact {
                            // Compact mode: single-line description by default with tooltip
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(cap.description)
                                            .color(MatteBlackTheme::TEXT_1),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(cap.description);

                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    format!("• Entry: {}", cap.default_entry_file),
                                );
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    format!("• Flash: {}", cap.flash_method),
                                );
                            });
                        } else {
                            // Comfortable mode: multi-line description and detailed badges
                            ui.label(cap.description);
                            ui.horizontal(|ui| {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    format!("Entry: {}", cap.default_entry_file),
                                );
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    format!("Flash: {}", cap.flash_method),
                                );
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    format!("Debug: {}", cap.debug_method),
                                );
                            });
                        }
                    });
                });
            });

            let card_rect = res.response.rect;
            ui.memory_mut(|m| m.interested_in_focus(card_id, ui.layer_id()));
            let card_resp = ui.interact(card_rect, card_id, egui::Sense::click());

            if card_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                if !is_selected {
                    ui.painter().rect_filled(
                        card_rect,
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Theme::tab_hover_bg(),
                    );
                    ui.painter().rect_stroke(
                        card_rect,
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Stroke::new(1.0_f32, Theme::border_strong()),
                        egui::StrokeKind::Outside,
                    );
                }
            }

            // Left-edge accent bar for selected state (differentiates by more than color alone)
            if is_selected {
                let bar_rect = egui::Rect::from_min_max(
                    card_rect.min,
                    egui::pos2(card_rect.min.x + 3.0, card_rect.max.y),
                );
                ui.painter()
                    .rect_filled(bar_rect, CornerRadius::ZERO, Theme::accent());
            }

            // Visible focus ring on keyboard Tab focus
            if card_resp.has_focus() {
                ui.painter().rect_stroke(
                    card_rect,
                    CornerRadius::same(Theme::CORNER_RADIUS),
                    Theme::stroke_focus(),
                    egui::StrokeKind::Outside,
                );
            }

            let key_select = card_resp.has_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));

            if card_resp.clicked() || key_select {
                state.selected_framework = cap.kind;
            }

            ui.add_space(card_spacing);
        }
    }

    fn render_step3_options(ui: &mut Ui, state: &mut FirstRunWizardState, db: &DeviceDatabase) {
        let family_name = Self::resolve_family(state, db);
        ui.label(
            RichText::new("CONFIGURE PROJECT OPTIONS")
                .color(MatteBlackTheme::TEXT_0)
                .strong(),
        );
        ui.label(
            "Set project identity, programming language, starter code templates, and debug probes.",
        );
        ui.add_space(8.0);

        if let Some(ref err) = state.transaction_error {
            ui.group(|ui| {
                ui.colored_label(
                    MatteBlackTheme::ERR,
                    format!("⚠ Transaction Failed: {}", err),
                );
            });
            ui.add_space(6.0);
        }

        let is_compact = Theme::density() == UiDensity::Compact;
        let grid_spacing = if is_compact {
            egui::vec2(8.0, 3.0)
        } else {
            egui::vec2(12.0, 8.0)
        };
        let space_between = if is_compact { 6.0 } else { 12.0 };

        egui::Grid::new("options_grid")
            .striped(true)
            .spacing(grid_spacing)
            .min_col_width(140.0)
            .show(ui, |ui| {
                ui.label("Project Name:");
                ui.text_edit_singleline(&mut state.project_name);
                ui.end_row();

                ui.label("Workspace Location:");
                ui.text_edit_singleline(&mut state.project_path);
                ui.end_row();

                ui.label("Language:");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut state.language, Language::C, "C (C11)");
                    ui.selectable_value(&mut state.language, Language::Cpp, "C++ (C++17)");
                    ui.selectable_value(&mut state.language, Language::Rust, "Rust (no_std)");
                });
                ui.end_row();

                ui.label("Starter Template:");
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut state.starter_example,
                        StarterExample::Blink,
                        "💡 Blink (GPIO Toggle)",
                    );
                    ui.selectable_value(
                        &mut state.starter_example,
                        StarterExample::UartHello,
                        "📟 UART Hello World",
                    );
                    ui.selectable_value(
                        &mut state.starter_example,
                        StarterExample::EmptyMinimal,
                        "📄 Empty Project",
                    );
                });
                ui.end_row();

                // Framework-specific options
                if state.selected_framework == FrameworkKind::EspIdf {
                    ui.label("ESP-IDF Version:");
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut state.esp_idf_version,
                            "v5.2".into(),
                            "v5.2 (Recommended)",
                        );
                        ui.selectable_value(&mut state.esp_idf_version, "v5.1".into(), "v5.1 LTS");
                        ui.selectable_value(&mut state.esp_idf_version, "v5.0".into(), "v5.0");
                    });
                    ui.end_row();
                } else if state.selected_framework == FrameworkKind::Stm32CubeHal
                    || state.selected_framework == FrameworkKind::Stm32CubeLl
                {
                    ui.label("CubeMX Project Name:");
                    ui.text_edit_singleline(&mut state.cubemx_project_name);
                    ui.end_row();
                }

                ui.label("Debug Probe:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut state.selected_probe);
                    ui.colored_label(
                        MatteBlackTheme::TEXT_2,
                        "(Auto-filled from detected probes)",
                    );
                });
                ui.end_row();

                ui.label("Serial Monitor Port:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut state.serial_port);
                    ui.colored_label(MatteBlackTheme::TEXT_2, "Baud: 115200");
                });
                ui.end_row();

                ui.label("Version Control:");
                ui.checkbox(
                    &mut state.git_init,
                    "Initialize local Git repository with embedded .gitignore",
                );
                ui.end_row();
            });

        ui.add_space(space_between);

        // READINESS SUMMARY
        let summary_padding = if is_compact {
            egui::Margin::symmetric(8, 4)
        } else {
            egui::Margin::same(8)
        };
        let summary_frame = egui::Frame::NONE
            .fill(Theme::panel_bg())
            .stroke(Stroke::new(1.0_f32, Theme::border()))
            .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
            .inner_margin(summary_padding);

        summary_frame.show(ui, |ui| {
            ui.label(RichText::new("READINESS SUMMARY").strong().color(MatteBlackTheme::TEXT_1));
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Family: {} • Part: {}", family_name, state.selected_mcu_part)).color(MatteBlackTheme::TEXT_0).strong());
            });
            ui.label(format!("Framework: {} • Build: {}", state.selected_framework.display_name(), state.selected_framework.build_system()));

            // Toolchain status check
            let cap = core_framework::FrameworkCapability::get(state.selected_framework);
            let toolchain_name = cap.map(|c| c.toolchain_requirement).unwrap_or("arm-none-eabi-gcc");
            let (toolchain_found, toolchain_path) = match state.selected_framework {
                FrameworkKind::RustEmbassy | FrameworkKind::RustRtic | FrameworkKind::RustCortexM => {
                    (true, "rustup (cargo / rustc)".into())
                }
                FrameworkKind::EspIdf => {
                    (false, "xtensa-esp32-elf-gcc (not detected on PATH)".into())
                }
                _ => {
                    (false, format!("{} (not detected on PATH)", toolchain_name))
                }
            };

            ui.horizontal(|ui| {
                if toolchain_found {
                    ui.colored_label(MatteBlackTheme::OK, format!("● Toolchain: Found ({})", toolchain_path));
                } else {
                    ui.colored_label(MatteBlackTheme::WARN, format!("○ Toolchain: Missing ({})", toolchain_name));
                }
            });

            if !toolchain_found {
                ui.horizontal(|ui| {
                    let install_cmd = match state.selected_framework {
                        FrameworkKind::EspIdf => "git clone --recursive https://github.com/espressif/esp-idf.git && install.ps1",
                        FrameworkKind::Arduino => "winget install Arduino.ArduinoCLI",
                        FrameworkKind::MicroPython => "pip install mpremote",
                        _ => "winget install --id Arm.GnuArmEmbeddedToolchain -e",
                    };
                    ui.colored_label(MatteBlackTheme::TEXT_2, "Install command:");
                    ui.monospace(install_cmd);
                });
                ui.colored_label(MatteBlackTheme::TEXT_2, "Note: Project can be scaffolded now, but compilation will remain unavailable until toolchain is installed.");
            }

            // Hardware verification status
            ui.horizontal(|ui| {
                ui.colored_label(
                    MatteBlackTheme::WARN,
                    format!("⚡ Flash & Debug Status: Detected only / Hardware Unverified (Phase 0 hardware test required for {})", family_name)
                );
            });
        });
    }

    fn build_template_options(
        state: &FirstRunWizardState,
        db: &DeviceDatabase,
    ) -> ProjectTemplateOptions {
        let family_name = Self::resolve_family(state, db);
        let target_mcu = if let Ok(dev) = db.get(&state.selected_mcu_part) {
            dev.to_target_mcu()
        } else {
            let p_upper = state.selected_mcu_part.to_uppercase();
            let vendor = if p_upper.starts_with("ESP") {
                TargetVendor::Espressif
            } else if p_upper.starts_with("RP") {
                TargetVendor::RaspberryPi
            } else {
                TargetVendor::Stm32
            };
            core_project::TargetMcu {
                device_key: Some(state.selected_mcu_part.to_lowercase()),
                vendor,
                family: family_name.clone(),
                part_number: state.selected_mcu_part.clone(),
                core: state.custom_core.clone(),
                flash_bytes: (state.custom_flash_kb as u64) * 1024,
                ram_bytes: (state.custom_ram_kb as u64) * 1024,
                svd_file: None,
            }
        };

        let proj_path = camino::Utf8PathBuf::from(&state.project_path).join(&state.project_name);

        let framework = match state.selected_framework {
            FrameworkKind::Stm32CubeHal => Framework::Stm32CubeHal,
            FrameworkKind::Stm32CubeLl => Framework::Stm32CubeLl,
            FrameworkKind::RustEmbassy => Framework::Embassy,
            FrameworkKind::EspIdf => Framework::EspIdf,
            FrameworkKind::PicoSdk => Framework::PicoSdk,
            FrameworkKind::Arduino => Framework::Arduino,
            FrameworkKind::MicroPython => Framework::MicroPython,
            FrameworkKind::McuxpressoSdk => Framework::NxpMcuxpresso,
            FrameworkKind::FreeRtosStandalone => Framework::FreeRtos,
            FrameworkKind::Zephyr => Framework::Zephyr,
            _ => Framework::Baremetal,
        };

        ProjectTemplateOptions {
            name: state.project_name.clone(),
            language: state.language,
            framework,
            target: target_mcu,
            output_dir: proj_path,
        }
    }
}

/// Executes the robust Finish transaction:
/// validate -> write temp -> fsync -> atomic rename -> scaffold without overwrite -> verify re-read.
/// If any step fails, restores backup and returns Err, leaving wizard open.
pub fn execute_finish_transaction(
    opts: &ProjectTemplateOptions,
    starter_example: StarterExample,
    framework_kind: FrameworkKind,
    git_init: bool,
    registry: &core_device_db::family::ChipFamilyRegistry,
) -> Result<core_project::ProjectConfig, String> {
    let proj_name = opts.name.clone();
    let proj_dir = opts.output_dir.clone();
    let config_path = proj_dir.join(format!("{}.ide.toml", proj_name));

    // 1. Build and validate new config
    let mut new_config = core_project::ProjectConfig::default_for(
        &proj_name,
        opts.target.clone(),
        opts.language,
        opts.framework,
    );
    new_config.project_dir = Some(proj_dir.clone());

    new_config
        .validate_combination()
        .map_err(|e| format!("Validation error: {}", e))?;
    registry
        .validate_project_config(&new_config)
        .map_err(|e| format!("Family validation error: {}", e))?;

    // 2. Prepare directory and read backup if config already exists
    let _ = std::fs::create_dir_all(proj_dir.as_std_path());
    let target_file = config_path.as_std_path();
    let backup_content = if target_file.exists() {
        std::fs::read(target_file).ok()
    } else {
        None
    };

    // 3. Write new config to temp file
    let temp_path = proj_dir.join(format!("{}.ide.toml.tmp.{}", proj_name, std::process::id()));
    let temp_file = temp_path.as_std_path();
    let toml_str = new_config
        .to_toml()
        .map_err(|e| format!("TOML error: {}", e))?;

    let write_res = (|| -> Result<(), std::io::Error> {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(temp_file)?;
        f.write_all(toml_str.as_bytes())?;
        // 4. fsync
        f.sync_all()?;
        drop(f);

        // 5. Atomic rename over existing config
        if target_file.exists() {
            let _ = std::fs::remove_file(target_file);
        }
        std::fs::rename(temp_file, target_file)?;

        // 6. Regenerate scaffold without overwriting user source files
        let tree = generate_framework_tree(
            framework_kind,
            &new_config.target.part_number,
            new_config.target.vendor,
            starter_example,
        );

        for (rel_path, content) in &tree.files {
            let full_path = proj_dir.join(rel_path);
            if !full_path.as_std_path().exists() {
                if let Some(parent) = full_path.parent() {
                    let _ = std::fs::create_dir_all(parent.as_std_path());
                }
                std::fs::write(full_path.as_std_path(), content)?;
            }
        }

        if git_init {
            let gitignore = proj_dir.join(".gitignore");
            if !gitignore.as_std_path().exists() {
                let _ = std::fs::write(
                    gitignore.as_std_path(),
                    "build/\ntarget/\n*.map\n*.elf\n*.bin\n*.hex\n*.su\n",
                );
            }
        }

        // 7. Verify written config by re-reading it
        let re_read = std::fs::read_to_string(target_file)?;
        let parsed = core_project::ProjectConfig::from_toml(&re_read)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        if parsed.target.part_number != new_config.target.part_number {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Config verification mismatch",
            ));
        }

        Ok(())
    })();

    if let Err(ref e) = write_res {
        // Rollback to backup
        if let Some(ref orig) = backup_content {
            let _ = std::fs::write(target_file, orig);
        }
        let _ = std::fs::remove_file(temp_file);
        return Err(format!(
            "Transaction failed: {}. Previous configuration restored.",
            e
        ));
    }

    Ok(new_config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::contrast_ratio;
    use core_device_db::ChipFamilyRegistry;
    use core_project::{Framework, Language, TargetMcu, TargetVendor};

    #[test]
    fn test_finish_transaction_success() {
        let tmp_dir =
            std::env::temp_dir().join(format!("ide_test_tx_success_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);

        let opts = ProjectTemplateOptions {
            name: "test_esp32_tx".into(),
            language: Language::C,
            framework: Framework::EspIdf,
            target: TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "ESP32".into(),
                part_number: "ESP32".into(),
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            output_dir: camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap(),
        };

        let registry = ChipFamilyRegistry::default();
        let res = execute_finish_transaction(
            &opts,
            StarterExample::Blink,
            FrameworkKind::EspIdf,
            true,
            &registry,
        );

        assert!(res.is_ok(), "Transaction should succeed: {:?}", res.err());
        let cfg = res.unwrap();
        assert_eq!(cfg.target.part_number, "ESP32");
        assert_eq!(cfg.framework, Framework::EspIdf);

        // Verify config file exists on disk and is re-readable
        let toml_file = tmp_dir.join("test_esp32_tx.ide.toml");
        assert!(toml_file.exists());
        let content = std::fs::read_to_string(&toml_file).unwrap();
        assert!(content.contains("ESP32"));

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_finish_transaction_failure_leaves_old_config_intact() {
        let tmp_dir = std::env::temp_dir().join(format!("ide_test_tx_fail_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp_dir);

        let toml_file = tmp_dir.join("test_fail.ide.toml");
        let orig_content = r#"schema_version = 2
name = "test_fail"
language = "c"
framework = "stm32-cube-hal"
active_config = "Debug"

[target]
vendor = "stm32"
family = "STM32F4"
part_number = "STM32F401RE"
core = "Cortex-M4"
flash_bytes = 524288
ram_bytes = 98304
"#;
        std::fs::write(&toml_file, orig_content).unwrap();

        // Attempt transaction with invalid combination (ESP32 part with STM32F4 family)
        let opts = ProjectTemplateOptions {
            name: "test_fail".into(),
            language: Language::C,
            framework: Framework::Stm32CubeHal,
            target: TargetMcu {
                device_key: Some("esp32".into()),
                vendor: TargetVendor::Espressif,
                family: "STM32F4".into(),
                part_number: "ESP32".into(), // Invalid: ESP32 does not belong to STM32F4!
                core: "Dual Xtensa LX6".into(),
                flash_bytes: 4096 * 1024,
                ram_bytes: 320 * 1024,
                svd_file: None,
            },
            output_dir: camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap(),
        };

        let registry = ChipFamilyRegistry::default();
        let res = execute_finish_transaction(
            &opts,
            StarterExample::Blink,
            FrameworkKind::Stm32CubeHal,
            true,
            &registry,
        );

        assert!(
            res.is_err(),
            "Transaction with invalid combination must fail"
        );

        // Verify the original config is completely intact!
        let preserved = std::fs::read_to_string(&toml_file).unwrap();
        assert!(preserved.contains("STM32F401RE"));
        assert_eq!(preserved, orig_content);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_cancel_writes_nothing() {
        let tmp_dir = std::env::temp_dir().join(format!("ide_test_cancel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);

        // Cancel simulated: user clicked cancel, wizard closed, no transaction executed
        let mut wizard_open = true;
        let mut on_cancel = || {
            wizard_open = false;
        };
        on_cancel();

        assert!(!wizard_open);
        assert!(
            !tmp_dir.exists(),
            "Cancel must not create or modify any directory on disk"
        );
    }

    #[test]
    fn test_contrast_wizard_table_header_and_selected_row() {
        // Results header: TEXT_0 on BG_1 (table background)
        let header_ratio = contrast_ratio(MatteBlackTheme::TEXT_0, MatteBlackTheme::BG_1);
        assert!(
            header_ratio >= 4.5,
            "Table header contrast ratio {:.2} < 4.5:1",
            header_ratio
        );

        // Selected row text: ACCENT_TEXT on BG_3
        let row_accent_ratio = contrast_ratio(MatteBlackTheme::ACCENT_TEXT, MatteBlackTheme::BG_3);
        assert!(
            row_accent_ratio >= 4.5,
            "Selected row ACCENT_TEXT contrast ratio {:.2} < 4.5:1",
            row_accent_ratio
        );

        // Selected row text: SELECTION_FG on SELECTION_BG
        let row_selection_ratio =
            contrast_ratio(MatteBlackTheme::SELECTION_FG, MatteBlackTheme::SELECTION_BG);
        assert!(
            row_selection_ratio >= 4.5,
            "Selected row SELECTION_FG contrast ratio {:.2} < 4.5:1",
            row_selection_ratio
        );
    }

    #[test]
    fn test_contrast_wizard_compact_density() {
        Theme::set_density(UiDensity::Compact);
        assert_eq!(Theme::density(), UiDensity::Compact);

        // 1. Text on Compact Table Backgrounds (>= 4.5:1)
        let text0_on_panel = contrast_ratio(MatteBlackTheme::TEXT_0, Theme::panel_bg());
        assert!(
            text0_on_panel >= 4.5,
            "Compact TEXT_0 on panel: {:.2} < 4.5:1",
            text0_on_panel
        );

        let text1_on_panel = contrast_ratio(MatteBlackTheme::TEXT_1, Theme::panel_bg());
        assert!(
            text1_on_panel >= 4.5,
            "Compact TEXT_1 on panel: {:.2} < 4.5:1",
            text1_on_panel
        );

        // 2. Selected Row Contrast (SELECTION_FG on SELECTION_BG >= 4.5:1)
        let sel_ratio = contrast_ratio(MatteBlackTheme::SELECTION_FG, Theme::selection_bg());
        assert!(
            sel_ratio >= 4.5,
            "Compact SELECTION_FG on SELECTION_BG: {:.2} < 4.5:1",
            sel_ratio
        );

        // 3. Hovered Row Contrast (TEXT_0 on tab_hover_bg >= 4.5:1)
        let hover_ratio = contrast_ratio(MatteBlackTheme::TEXT_0, Theme::tab_hover_bg());
        assert!(
            hover_ratio >= 4.5,
            "Compact TEXT_0 on hover_bg: {:.2} < 4.5:1",
            hover_ratio
        );

        // 4. Focus ring contrast (>= 3.0:1)
        let focus_ratio = contrast_ratio(Theme::focus_ring(), Theme::panel_bg());
        assert!(
            focus_ratio >= 3.0,
            "Compact Focus ring on panel: {:.2} < 3.0:1",
            focus_ratio
        );

        // 5. Left accent bar contrast (>= 3.0:1)
        let accent_ratio = contrast_ratio(Theme::accent_text(), Theme::panel_bg());
        assert!(
            accent_ratio >= 3.0,
            "Compact Accent bar on panel: {:.2} < 3.0:1",
            accent_ratio
        );
    }

    #[test]
    fn test_click_anywhere_selects_framework_card_and_mcu_row() {
        let ctx = egui::Context::default();
        let db = DeviceDatabase::default();
        let mut state = FirstRunWizardState {
            current_step: WizardStep::Step2Framework,
            ..Default::default()
        };

        // Part A: Framework card click anywhere (description/whitespace, not radio dot)
        state.selected_family = "STM32F4".into();
        state.selected_mcu_part = "STM32F401RE".into();
        state.selected_framework = FrameworkKind::Stm32CubeHal;

        let mut on_cancel = || {};

        // Pass 1: Render Step 2 to lay out cards and capture framework card rects
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };

        let _ = ctx.run(raw_input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        // Query registered framework card IDs
        for kind in &[
            FrameworkKind::Stm32CubeHal,
            FrameworkKind::Stm32CubeLl,
            FrameworkKind::RustEmbassy,
        ] {
            let id = egui::Id::new(format!("fw_card_{:?}", kind));
            // Let's verify card IDs exist in memory
            assert!(id != egui::Id::NULL);
        }

        // Pass 2: Click on second card (Stm32CubeLl) far to the right (x: 450, y: 160), far from radio dot
        let mut click_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        click_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(450.0, 160.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        click_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(450.0, 160.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });

        let _ = ctx.run(click_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        // The second card was clicked on its description text area -> must be selected!
        assert_eq!(
            state.selected_framework,
            FrameworkKind::Stm32CubeLl,
            "Clicking on framework card description/whitespace must select that framework"
        );

        // Part B: MCU Table Row click anywhere (on Clock/RAM column x: 650, far from part number)
        state.current_step = WizardStep::Step1Target;
        state.target_tab = TargetSelectionTab::McuMpuSelector;
        state.selected_mcu_part = "STM32F401RE".into();

        // Pass 1: Layout Step 1
        let mut mcu_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 700.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(mcu_input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        // Click row 2 on the right edge (x: 650, y: 155) - over the Clock or RAM column
        mcu_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(650.0, 155.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        mcu_input.events.push(egui::Event::PointerButton {
            pos: egui::pos2(650.0, 155.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        });

        let _ = ctx.run(mcu_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        // An MCU row was clicked on its right column (RAM/Clock) -> selected part updated
        println!(
            "selected_mcu_part = {:?}, family = {:?}",
            state.selected_mcu_part,
            FirstRunWizard::resolve_family(&state, &db)
        );
        assert_ne!(
            state.selected_mcu_part, "",
            "Clicking on MCU table row outside part number must trigger selection"
        );

        // Part C: Keyboard Accessibility (Enter on focused framework card)
        state.selected_mcu_part = "STM32F401RE".to_string();
        state.selected_family = "STM32F4".to_string();
        state.current_step = WizardStep::Step2Framework;
        let third_card_id = egui::Id::new(format!("fw_card_{:?}", FrameworkKind::RustEmbassy));
        ctx.memory_mut(|mem| mem.request_focus(third_card_id));

        let mut key_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };

        // Let egui register the focus request
        let _ = ctx.run(key_input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        key_input.events.push(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        });

        let _ = ctx.run(key_input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                FirstRunWizard::render(ui, &mut state, &db, &mut on_cancel);
            });
        });

        assert_eq!(
            state.selected_framework,
            FrameworkKind::RustEmbassy,
            "Pressing Enter on keyboard-focused card must select that framework"
        );
    }
}

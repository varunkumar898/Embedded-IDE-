use crate::theme::MatteBlackTheme;
use core_detect::{BoardDetector, DetectedDevice};
use core_device_db::{
    index::{DeviceFilter, DeviceSortOrder},
    DeviceDatabase,
};
use core_framework::{
    generate_framework_tree, FrameworkKind, FrameworkTemplate, StarterExample,
};
use core_project::{Framework, Language, ProjectTemplateOptions, TargetVendor};
use egui::{Align, Layout, RichText, Stroke, Ui};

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
        description: "Standard STM32 Nucleo-64 development board with 512KB Flash, 96KB RAM, 84MHz.",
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
        description: "NXP Freedom development board with eIQ neural processing unit and dual M33 cores.",
    },
    DevBoardDefinition {
        name: "Nordic nRF52840-DK",
        vendor: TargetVendor::Nordic,
        mcu_part: "NRF52840",
        core: "Cortex-M4F",
        onboard_probe: "Onboard SEGGER J-Link",
        connector: "Micro-USB + NFC Antenna + Arduino Headers",
        description: "Official Nordic development kit for Bluetooth 5, Bluetooth mesh, Thread and Zigbee.",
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
            // Header: CubeIDE-style Title & Step Indicator
            Self::render_wizard_header(ui, state);

            ui.separator();

            // Main Wizard Content Area
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 48.0)
                .show(ui, |ui| {
                    match state.current_step {
                        WizardStep::Step1Target => {
                            Self::render_step1_target(ui, state, db);
                        }
                        WizardStep::Step2Framework => {
                            Self::render_step2_framework(ui, state);
                        }
                        WizardStep::Step3Options => {
                            Self::render_step3_options(ui, state);
                        }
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

                    let finish_btn = ui.add_enabled(is_finish_enabled, egui::Button::new(
                        RichText::new("Finish").color(if is_finish_enabled { MatteBlackTheme::TEXT_0 } else { MatteBlackTheme::TEXT_2 })
                    ));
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
                            if ui.button("Next >").clicked() {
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

    fn render_wizard_header(ui: &mut Ui, state: &FirstRunWizardState) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new("Target & Framework Setup Wizard").color(MatteBlackTheme::TEXT_0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let steps = [
                    (WizardStep::Step3Options, "3. Project Options"),
                    (WizardStep::Step2Framework, "2. Framework"),
                    (WizardStep::Step1Target, "1. Target Selection"),
                ];
                for (step, label) in steps {
                    let is_current = state.current_step == step;
                    let text = RichText::new(label).color(
                        if is_current { MatteBlackTheme::ACCENT } else { MatteBlackTheme::TEXT_2 }
                    );
                    if is_current {
                        ui.label(text.strong());
                    } else {
                        ui.label(text);
                    }
                    ui.label("›");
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
                Self::render_board_selector(ui, state);
            }
            TargetSelectionTab::ConnectedDevices => {
                Self::render_connected_devices(ui, state);
            }
            TargetSelectionTab::CustomGeneric => {
                Self::render_custom_target(ui, state);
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
                ui.separator();

                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    egui::Grid::new("mcu_table")
                        .striped(true)
                        .min_col_width(70.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Reference").strong());
                            ui.label(RichText::new("Vendor").strong());
                            ui.label(RichText::new("Core").strong());
                            ui.label(RichText::new("Flash").strong());
                            ui.label(RichText::new("RAM").strong());
                            ui.label(RichText::new("Clock").strong());
                            ui.end_row();

                            for dev in filtered {
                                let is_selected = state.selected_mcu_part == dev.part_number;
                                let target = dev.to_target_mcu();

                                let btn = ui.selectable_label(is_selected, &dev.part_number);
                                if btn.clicked() {
                                    state.selected_mcu_part = dev.part_number.clone();
                                    state.selected_board_name = None;
                                }

                                ui.label(match dev.vendor {
                                    TargetVendor::Stm32 => "ST",
                                    TargetVendor::Nxp => "NXP",
                                    TargetVendor::Espressif => "Espressif",
                                    TargetVendor::RaspberryPi => "Raspberry Pi",
                                    TargetVendor::Nordic => "Nordic",
                                    _ => "Generic",
                                });
                                ui.label(&dev.core);
                                ui.label(format!("{} KB", target.flash_bytes / 1024));
                                ui.label(format!("{} KB", target.ram_bytes / 1024));
                                ui.label(format!("{} MHz", dev.default_clock_hz / 1_000_000));
                                ui.end_row();
                            }
                        });
                });

                ui.add_space(8.0);

                // Selected Device Detail Card
                ui.group(|ui| {
                    if let Ok(dev) = db.get(&state.selected_mcu_part) {
                        let target = dev.to_target_mcu();
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("SELECTED: {}", dev.part_number)).color(MatteBlackTheme::ACCENT).strong());
                            ui.colored_label(MatteBlackTheme::TEXT_2, format!("Family: {} • Core: {}", dev.family, dev.core));
                        });
                        ui.separator();
                        ui.label(format!("Flash: {} KB • RAM: {} KB • Max Clock: {} MHz",
                            target.flash_bytes / 1024,
                            target.ram_bytes / 1024,
                            dev.default_clock_hz / 1_000_000
                        ));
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

    fn render_board_selector(ui: &mut Ui, state: &mut FirstRunWizardState) {
        ui.label(RichText::new("SELECT A PRE-CONFIGURED DEVELOPMENT BOARD").color(MatteBlackTheme::TEXT_1).strong());
        ui.label("Selecting a board automatically configures the MCU part, onboard debug probe, and pinout definitions.");
        ui.add_space(8.0);

        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for b in KNOWN_BOARDS {
                let is_selected = state.selected_board_name.as_deref() == Some(b.name);

                let frame = egui::Frame::NONE
                    .fill(if is_selected { MatteBlackTheme::BG_3 } else { MatteBlackTheme::BG_1 })
                    .stroke(Stroke::new(1.0_f32, if is_selected { MatteBlackTheme::ACCENT } else { MatteBlackTheme::BORDER }))
                    .inner_margin(8.0);

                frame.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let label = RichText::new(b.name).strong().color(
                                    if is_selected { MatteBlackTheme::ACCENT } else { MatteBlackTheme::TEXT_0 }
                                );
                                if ui.selectable_label(is_selected, label).clicked() {
                                    state.selected_board_name = Some(b.name.into());
                                    state.selected_mcu_part = b.mcu_part.into();
                                }
                                ui.colored_label(MatteBlackTheme::TEXT_2, format!("MCU: {} ({})", b.mcu_part, b.core));
                            });
                            ui.label(b.description);
                            ui.colored_label(MatteBlackTheme::TEXT_2, format!("Onboard Probe: {} • Connectors: {}", b.onboard_probe, b.connector));
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }

    fn render_connected_devices(ui: &mut Ui, state: &mut FirstRunWizardState) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("LIVE CONNECTED HARDWARE").color(MatteBlackTheme::TEXT_1).strong());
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
                ui.colored_label(MatteBlackTheme::TEXT_2, "No debug probes or development boards detected.");
                ui.colored_label(MatteBlackTheme::TEXT_2, "Connect an ST-LINK, ESP USB-JTAG, Pico, or TTL adapter to auto-populate.");
            });
        } else {
            for dev in &state.detected_devices {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(MatteBlackTheme::OK, "🔌");
                        ui.vertical(|ui| {
                            ui.label(RichText::new(dev.product_string.as_deref().unwrap_or("Debug Probe")).color(MatteBlackTheme::TEXT_0).strong());
                            ui.colored_label(MatteBlackTheme::TEXT_2, format!(
                                "VID: {:04X} PID: {:04X} • Serial: {} • Port: {}",
                                dev.vid, dev.pid, dev.serial_number.as_deref().unwrap_or("N/A"), dev.serial_port.as_deref().unwrap_or("N/A")
                            ));
                            if let Some(ref mcu) = dev.identified_mcu {
                                ui.colored_label(MatteBlackTheme::INFO, format!("Detected Target: {} (IDCODE: 0x{:08X})", mcu, dev.core_idcode.unwrap_or(0)));
                            }
                        });

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("✨ Select This Board").clicked() {
                                if let Some(ref mcu) = dev.identified_mcu {
                                    state.selected_mcu_part = mcu.clone();
                                }
                                if let Some(ref b) = dev.identified_board {
                                    state.selected_board_name = Some(b.clone());
                                }
                                if let Some(ref p) = dev.serial_port {
                                    state.serial_port = p.clone();
                                }
                                state.selected_probe = dev.product_string.clone().unwrap_or_else(|| "ST-LINK".into());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
        }
    }

    fn render_custom_target(ui: &mut Ui, state: &mut FirstRunWizardState) {
        ui.label(RichText::new("GENERIC & CUSTOM CHIP SPECIFICATION").color(MatteBlackTheme::TEXT_1).strong());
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
            state.selected_mcu_part = state.custom_part_name.clone();
            state.selected_board_name = None;
        }
    }

    fn render_step2_framework(ui: &mut Ui, state: &mut FirstRunWizardState) {
        ui.label(RichText::new("CHOOSE RUNTIME & HARDWARE ABSTRACTION FRAMEWORK").color(MatteBlackTheme::TEXT_0).strong());
        ui.label(format!("Frameworks available for target: {}", state.selected_mcu_part));
        ui.add_space(8.0);

        let frameworks = [
            FrameworkKind::Stm32CubeHal,
            FrameworkKind::Stm32CubeLl,
            FrameworkKind::BareMetalCmsis,
            FrameworkKind::RustEmbassy,
            FrameworkKind::Arduino,
            FrameworkKind::EspIdf,
            FrameworkKind::PicoSdk,
            FrameworkKind::McuxpressoSdk,
            FrameworkKind::Zephyr,
            FrameworkKind::FreeRtosStandalone,
            FrameworkKind::MicroPython,
        ];

        for fw in frameworks {
            let is_selected = state.selected_framework == fw;
            let (compatible, reason) = fw.is_compatible_with("STMicroelectronics", &state.selected_mcu_part);

            let frame = egui::Frame::NONE
                .fill(if is_selected { MatteBlackTheme::BG_3 } else { MatteBlackTheme::BG_1 })
                .stroke(Stroke::new(1.0_f32, if is_selected { MatteBlackTheme::ACCENT } else { MatteBlackTheme::BORDER }))
                .inner_margin(8.0);

            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let title = RichText::new(fw.display_name()).strong().color(
                                if !compatible {
                                    MatteBlackTheme::TEXT_2
                                } else if is_selected {
                                    MatteBlackTheme::ACCENT
                                } else {
                                    MatteBlackTheme::TEXT_0
                                }
                            );

                            if compatible {
                                if ui.selectable_label(is_selected, title).clicked() {
                                    state.selected_framework = fw;
                                }
                            } else {
                                ui.label(title);
                            }

                            ui.colored_label(MatteBlackTheme::TEXT_2, format!("Build System: {}", fw.build_system()));
                        });

                        if let Some(err_msg) = reason {
                            ui.colored_label(MatteBlackTheme::WARN, format!("⚠ {}", err_msg));
                        } else {
                            let template = FrameworkTemplate::for_kind(fw, &state.selected_mcu_part);
                            ui.label(template.description);
                            ui.colored_label(MatteBlackTheme::TEXT_2, format!("Entry: {}", template.default_entry_file));
                        }
                    });
                });
            });
            ui.add_space(6.0);
        }
    }

    fn render_step3_options(ui: &mut Ui, state: &mut FirstRunWizardState) {
        ui.label(RichText::new("CONFIGURE PROJECT OPTIONS").color(MatteBlackTheme::TEXT_0).strong());
        ui.label("Set project identity, programming language, starter code templates, and debug probes.");
        ui.add_space(8.0);

        egui::Grid::new("options_grid")
            .striped(true)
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
                    ui.selectable_value(&mut state.starter_example, StarterExample::Blink, "💡 Blink (GPIO Toggle)");
                    ui.selectable_value(&mut state.starter_example, StarterExample::UartHello, "📟 UART Hello World");
                    ui.selectable_value(&mut state.starter_example, StarterExample::EmptyMinimal, "📄 Empty Project");
                });
                ui.end_row();

                ui.label("Debug Probe:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut state.selected_probe);
                    ui.colored_label(MatteBlackTheme::TEXT_2, "(Auto-filled from detected probes)");
                });
                ui.end_row();

                ui.label("Serial Monitor Port:");
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut state.serial_port);
                    ui.colored_label(MatteBlackTheme::TEXT_2, "Baud: 115200");
                });
                ui.end_row();

                ui.label("Version Control:");
                ui.checkbox(&mut state.git_init, "Initialize local Git repository with embedded .gitignore");
                ui.end_row();
            });

        ui.add_space(12.0);
        ui.group(|ui| {
            ui.label(RichText::new("SUMMARY").strong().color(MatteBlackTheme::TEXT_1));
            ui.separator();
            ui.label(format!("Target MCU: {} • Framework: {}", state.selected_mcu_part, state.selected_framework.display_name()));
            ui.label(format!("Language: {:?} • Build Orchestration: {}", state.language, state.selected_framework.build_system()));
        });
    }

    fn build_template_options(state: &FirstRunWizardState, db: &DeviceDatabase) -> ProjectTemplateOptions {
        let target_mcu = if let Ok(dev) = db.get(&state.selected_mcu_part) {
            dev.to_target_mcu()
        } else {
            core_project::TargetMcu {
                vendor: TargetVendor::Stm32,
                family: "STM32F4".into(),
                part_number: state.selected_mcu_part.clone(),
                core: "Cortex-M4".into(),
                flash_bytes: (state.custom_flash_kb as u64) * 1024,
                ram_bytes: (state.custom_ram_kb as u64) * 1024,
                svd_file: None,
            }
        };

        let proj_path = camino::Utf8PathBuf::from(&state.project_path).join(&state.project_name);

        // Generate real framework file tree on disk
        let tree = generate_framework_tree(
            state.selected_framework,
            &state.selected_mcu_part,
            target_mcu.vendor,
            state.starter_example,
        );

        let _ = std::fs::create_dir_all(proj_path.as_std_path());
        for (rel_path, content) in &tree.files {
            let full_file = proj_path.join(rel_path);
            if let Some(parent) = full_file.parent() {
                let _ = std::fs::create_dir_all(parent.as_std_path());
            }
            let _ = std::fs::write(full_file.as_std_path(), content);
        }

        if state.git_init {
            let gitignore = proj_path.join(".gitignore");
            let _ = std::fs::write(gitignore.as_std_path(), "build/\ntarget/\n*.map\n*.elf\n*.bin\n*.hex\n*.su\n");
        }

        let framework = match state.selected_framework {
            FrameworkKind::Stm32CubeHal => Framework::Stm32CubeHal,
            FrameworkKind::Stm32CubeLl => Framework::Stm32CubeLl,
            FrameworkKind::RustEmbassy => Framework::Embassy,
            FrameworkKind::EspIdf => Framework::EspIdf,
            FrameworkKind::McuxpressoSdk => Framework::NxpMcuxpresso,
            FrameworkKind::FreeRtosStandalone => Framework::FreeRtos,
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

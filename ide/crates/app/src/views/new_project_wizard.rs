use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_device_db::{DeviceDatabase, DeviceDefinition};
use core_project::{Framework, Language, ProjectTemplateOptions, TargetVendor};
use egui::Ui;

#[derive(Debug, Clone)]
pub struct NewProjectWizardState {
    pub project_name: String,
    pub selected_vendor: TargetVendor,
    pub selected_part: String,
    pub selected_language: Language,
    pub selected_framework: Framework,
    pub output_dir: String,
}

impl Default for NewProjectWizardState {
    fn default() -> Self {
        Self {
            project_name: "nxp-rt1060-demo".into(),
            selected_vendor: TargetVendor::Nxp,
            selected_part: "MIMXRT1062".into(),
            selected_language: Language::C,
            selected_framework: Framework::NxpMcuxpresso,
            output_dir: "c:/Users/varun/Desktop/Embedded IDE/projects".into(),
        }
    }
}

pub struct NewProjectWizard;

impl NewProjectWizard {
    pub fn render(
        ui: &mut Ui,
        state: &mut NewProjectWizardState,
        db: &DeviceDatabase,
    ) -> Option<ProjectTemplateOptions> {
        let mut created_opts = None;

        ui.vertical(|ui| {
            ui.heading("✨ New Embedded Project Wizard");
            ui.label("Configure target vendor, microcontroller part number, toolchain language, and HAL / RTOS.");
            ui.add_space(8.0);

            ui.group(|ui| {
                ui.strong("Project Identity");
                ui.separator();

                egui::Grid::new("new_proj_identity_grid")
                    .striped(true)
                    .min_col_width(130.0)
                    .show(ui, |ui| {
                        ui.label("Project Name:");
                        ui.text_edit_singleline(&mut state.project_name);
                        ui.end_row();

                        ui.label("Workspace Path:");
                        ui.text_edit_singleline(&mut state.output_dir);
                        ui.end_row();
                    });
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.strong("Target Microcontroller Selection");
                ui.separator();

                egui::Grid::new("new_proj_target_grid")
                    .striped(true)
                    .min_col_width(130.0)
                    .show(ui, |ui| {
                        ui.label("Silicon Vendor:");
                        ui.horizontal(|ui| {
                            if ui.selectable_value(&mut state.selected_vendor, TargetVendor::Stm32, "STMicroelectronics (STM32)").clicked() {
                                state.selected_part = "STM32F401RE".into();
                                state.selected_framework = Framework::Stm32CubeHal;
                            }
                            if ui.selectable_value(&mut state.selected_vendor, TargetVendor::Nxp, "NXP (i.MX RT / LPC / MCX)").clicked() {
                                state.selected_part = "MIMXRT1062".into();
                                state.selected_framework = Framework::NxpMcuxpresso;
                            }
                            if ui.selectable_value(&mut state.selected_vendor, TargetVendor::Espressif, "Espressif (ESP32)").clicked() {
                                state.selected_part = "ESP32-C3".into();
                                state.selected_framework = Framework::EspIdf;
                            }
                            if ui.selectable_value(&mut state.selected_vendor, TargetVendor::RaspberryPi, "Raspberry Pi (RP2040)").clicked() {
                                state.selected_part = "RP2040".into();
                                state.selected_framework = Framework::Baremetal;
                            }
                            if ui.selectable_value(&mut state.selected_vendor, TargetVendor::Nordic, "Nordic (nRF52)").clicked() {
                                state.selected_part = "NRF52840".into();
                                state.selected_framework = Framework::Baremetal;
                            }
                        });
                        ui.end_row();

                        ui.label("Microcontroller Part:");
                        let available_devices = db.list_by_vendor(state.selected_vendor);
                        egui::ComboBox::from_id_salt("wizard_part_select")
                            .selected_text(state.selected_part.as_str())
                            .show_ui(ui, |ui| {
                                for dev in &available_devices {
                                    let label = format!("{} ({} - {})", dev.part_number, dev.family, dev.core);
                                    ui.selectable_value(&mut state.selected_part, dev.part_number.clone(), label);
                                }
                            });
                        ui.end_row();
                    });

                // Display Chip Specification Summary Card
                if let Ok(dev) = db.get(&state.selected_part) {
                    ui.add_space(6.0);
                    Self::render_chip_spec_badge(ui, dev);
                }
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.strong("Language & Runtime Framework");
                ui.separator();

                egui::Grid::new("new_proj_lang_grid")
                    .striped(true)
                    .min_col_width(130.0)
                    .show(ui, |ui| {
                        ui.label("Primary Language:");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut state.selected_language, Language::C, "C (C11)");
                            ui.selectable_value(&mut state.selected_language, Language::Cpp, "C++ (C++17)");
                            ui.selectable_value(&mut state.selected_language, Language::Rust, "Rust (no_std)");
                        });
                        ui.end_row();

                        ui.label("HAL & RTOS Framework:");
                        egui::ComboBox::from_id_salt("wizard_framework_select")
                            .selected_text(match state.selected_framework {
                                Framework::Baremetal => "Bare-metal (No RTOS)",
                                Framework::Stm32CubeHal => "STM32Cube HAL",
                                Framework::Stm32CubeLl => "STM32Cube LL (Low-Layer)",
                                Framework::NxpMcuxpresso => "NXP MCUXpresso SDK",
                                Framework::EspIdf => "Espressif ESP-IDF",
                                Framework::EmbeddedHal => "Rust embedded-hal",
                                Framework::Embassy => "Embassy (Rust Async)",
                                Framework::FreeRtos => "FreeRTOS Kernel",
                                Framework::Zephyr => "Zephyr RTOS",
                                Framework::PicoSdk => "Raspberry Pi Pico SDK",
                                Framework::Arduino => "Arduino Framework",
                                Framework::MicroPython => "MicroPython",
                            })
                            .show_ui(ui, |ui| {
                                match state.selected_vendor {
                                    TargetVendor::Stm32 => {
                                        ui.selectable_value(&mut state.selected_framework, Framework::Stm32CubeHal, "STM32Cube HAL");
                                        ui.selectable_value(&mut state.selected_framework, Framework::Stm32CubeLl, "STM32Cube LL");
                                        ui.selectable_value(&mut state.selected_framework, Framework::FreeRtos, "FreeRTOS");
                                    }
                                    TargetVendor::Nxp => {
                                        ui.selectable_value(&mut state.selected_framework, Framework::NxpMcuxpresso, "NXP MCUXpresso SDK");
                                        ui.selectable_value(&mut state.selected_framework, Framework::FreeRtos, "FreeRTOS");
                                    }
                                    TargetVendor::Espressif => {
                                        ui.selectable_value(&mut state.selected_framework, Framework::EspIdf, "ESP-IDF");
                                        ui.selectable_value(&mut state.selected_framework, Framework::FreeRtos, "FreeRTOS");
                                    }
                                    _ => {}
                                }
                                ui.selectable_value(&mut state.selected_framework, Framework::Baremetal, "Bare-metal (No RTOS)");
                                if state.selected_language == Language::Rust {
                                    ui.selectable_value(&mut state.selected_framework, Framework::Embassy, "Embassy (Rust Async)");
                                    ui.selectable_value(&mut state.selected_framework, Framework::EmbeddedHal, "embedded-hal");
                                }
                            });
                        ui.end_row();
                    });
            });

            ui.add_space(ObsidianTokens::SPACE_12);

            ui.horizontal(|ui| {
                if GlassPrimitives::glass_button(ui, "🚀 Create & Initialize Project").clicked() {
                    if let Ok(dev) = db.get(&state.selected_part) {
                        let target_mcu = dev.to_target_mcu();
                        let proj_path = camino::Utf8PathBuf::from(&state.output_dir).join(&state.project_name);
                        created_opts = Some(ProjectTemplateOptions {
                            name: state.project_name.clone(),
                            language: state.selected_language,
                            framework: state.selected_framework,
                            target: target_mcu,
                            output_dir: proj_path,
                        });
                    }
                }
                ui.colored_label(ObsidianTokens::TEXT_3, "Generates linker script, startup code, CMake/Cargo presets");
            });
        });

        created_opts
    }

    fn render_chip_spec_badge(ui: &mut Ui, dev: &DeviceDefinition) {
        ui.horizontal(|ui| {
            let target = dev.to_target_mcu();
            let clock_mhz = dev.default_clock_hz / 1_000_000;
            let summary = format!(
                "{} • {}MHz • {}KB Flash • {}KB RAM",
                dev.core,
                clock_mhz,
                target.flash_bytes / 1024,
                target.ram_bytes / 1024
            );
            GlassPrimitives::glass_pill(ui, &summary, true);
        });
    }
}

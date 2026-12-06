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
    pub mcu_filter: String,
    pub selected_language: Language,
    pub selected_framework: Framework,
    pub output_dir: String,
    pub use_custom_linker: bool,
    pub custom_linker_path: String,
    pub custom_flash_kb: u32,
    pub custom_ram_kb: u32,
}

impl Default for NewProjectWizardState {
    fn default() -> Self {
        Self {
            project_name: "new_project".into(),
            selected_vendor: TargetVendor::Stm32,
            selected_part: "STM32F030R8".into(),
            mcu_filter: String::new(),
            selected_language: Language::C,
            selected_framework: Framework::Stm32CubeHal,
            output_dir: "c:/Users/varun/Desktop/Embedded IDE/projects".into(),
            use_custom_linker: false,
            custom_linker_path: String::new(),
            custom_flash_kb: 64,
            custom_ram_kb: 8,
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
            ui.label("Pick any microcontroller from the device database. Vendor, core, memory, and the default framework are filled in automatically.");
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

                ui.label("Microcontroller (all vendors):");
                ui.add(
                    egui::TextEdit::singleline(&mut state.mcu_filter)
                        .hint_text("Filter by part number, family, or vendor"),
                );

                let filter = state.mcu_filter.trim().to_ascii_lowercase();
                let matching: Vec<&DeviceDefinition> = db
                    .list()
                    .into_iter()
                    .filter(|dev| {
                        filter.is_empty()
                            || dev.part_number.to_ascii_lowercase().contains(&filter)
                            || dev.family.to_ascii_lowercase().contains(&filter)
                            || dev.core.to_ascii_lowercase().contains(&filter)
                            || vendor_label(dev.vendor).to_ascii_lowercase().contains(&filter)
                    })
                    .collect();

                let selected_label = db
                    .get(&state.selected_part)
                    .map(|dev| {
                        format!(
                            "{} — {} {} ({})",
                            dev.part_number,
                            vendor_label(dev.vendor),
                            dev.family,
                            dev.core
                        )
                    })
                    .unwrap_or_else(|_| state.selected_part.clone());

                egui::ComboBox::from_id_salt("wizard_all_mcu_select")
                    .selected_text(selected_label)
                    .width(430.0)
                    .show_ui(ui, |ui| {
                        if matching.is_empty() {
                            ui.label("No matching microcontroller.");
                        }
                        for dev in &matching {
                            let label = format!(
                                "{} — {} {} ({})",
                                dev.part_number,
                                vendor_label(dev.vendor),
                                dev.family,
                                dev.core
                            );
                            if ui
                                .selectable_label(state.selected_part == dev.part_number, label)
                                .clicked()
                            {
                                state.selected_part = dev.part_number.clone();
                                state.selected_vendor = dev.vendor;
                                state.selected_framework = framework_for_vendor(dev.vendor);
                                if state.project_name == "new_project"
                                    || state.project_name.ends_with("_app")
                                {
                                    state.project_name =
                                        format!("{}_app", dev.part_number.to_lowercase());
                                }
                            }
                        }
                    });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(format!("Vendor: {}", vendor_label(state.selected_vendor)));
                    ui.separator();
                    if let Ok(dev) = db.get(&state.selected_part) {
                        ui.label(format!("Family: {}", dev.family));
                    }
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
                            .selected_text(framework_label(state.selected_framework))
                            .show_ui(ui, |ui| {
                                for framework in [
                                    Framework::Baremetal,
                                    Framework::Stm32CubeHal,
                                    Framework::Stm32CubeLl,
                                    Framework::NxpMcuxpresso,
                                    Framework::EspIdf,
                                    Framework::PicoSdk,
                                    Framework::FreeRtos,
                                    Framework::Zephyr,
                                    Framework::Arduino,
                                    Framework::MicroPython,
                                ] {
                                    ui.selectable_value(
                                        &mut state.selected_framework,
                                        framework,
                                        framework_label(framework),
                                    );
                                }
                                if state.selected_language == Language::Rust {
                                    ui.selectable_value(
                                        &mut state.selected_framework,
                                        Framework::Embassy,
                                        framework_label(Framework::Embassy),
                                    );
                                    ui.selectable_value(
                                        &mut state.selected_framework,
                                        Framework::EmbeddedHal,
                                        framework_label(Framework::EmbeddedHal),
                                    );
                                }
                            });
                        ui.end_row();
                    });
            });

            ui.add_space(6.0);

            ui.group(|ui| {
                ui.checkbox(
                    &mut state.use_custom_linker,
                    "Custom Board / Custom Linker Script (.ld)",
                );
                if state.use_custom_linker {
                    egui::Grid::new("wizard_custom_linker_grid")
                        .min_col_width(130.0)
                        .show(ui, |ui| {
                            ui.label("Linker Script (.ld):");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.custom_linker_path)
                                    .hint_text("Optional path to custom .ld (or leave blank to generate)"),
                            );
                            ui.end_row();

                            if state.custom_linker_path.trim().is_empty() {
                                ui.label("Custom Flash / RAM (KB):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut state.custom_flash_kb).range(4..=16384).suffix(" KB Flash"));
                                    ui.add(egui::DragValue::new(&mut state.custom_ram_kb).range(2..=4096).suffix(" KB RAM"));
                                });
                                ui.end_row();
                            }
                        });
                }
            });

            ui.add_space(ObsidianTokens::SPACE_12);

            ui.horizontal(|ui| {
                if GlassPrimitives::glass_button(ui, "🚀 Create & Initialize Project").clicked() {
                    if let Ok(dev) = db.get(&state.selected_part) {
                        let mut target_mcu = dev.to_target_mcu();
                        if state.use_custom_linker && state.custom_linker_path.trim().is_empty() {
                            target_mcu.flash_bytes = u64::from(state.custom_flash_kb) * 1024;
                            target_mcu.ram_bytes = u64::from(state.custom_ram_kb) * 1024;
                        }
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

fn vendor_label(vendor: TargetVendor) -> &'static str {
    match vendor {
        TargetVendor::Stm32 => "STMicroelectronics",
        TargetVendor::Nxp => "NXP",
        TargetVendor::Espressif => "Espressif",
        TargetVendor::Nordic => "Nordic",
        TargetVendor::RaspberryPi => "Raspberry Pi",
        TargetVendor::Microchip => "Microchip",
        TargetVendor::TexasInstruments => "Texas Instruments",
        TargetVendor::Renesas => "Renesas",
        TargetVendor::GigaDevice => "GigaDevice",
        TargetVendor::Wch => "WCH",
        TargetVendor::SiliconLabs => "Silicon Labs",
        TargetVendor::Infineon => "Infineon",
        TargetVendor::GenericArm => "Generic Arm",
        TargetVendor::GenericRiscV => "Generic RISC-V",
        TargetVendor::Generic => "Generic",
    }
}

fn framework_for_vendor(vendor: TargetVendor) -> Framework {
    match vendor {
        TargetVendor::Stm32 => Framework::Stm32CubeHal,
        TargetVendor::Nxp => Framework::NxpMcuxpresso,
        TargetVendor::Espressif => Framework::EspIdf,
        TargetVendor::RaspberryPi => Framework::PicoSdk,
        _ => Framework::Baremetal,
    }
}

fn framework_label(framework: Framework) -> &'static str {
    match framework {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_selector_covers_every_database_vendor() {
        let db = DeviceDatabase::new();
        let devices = db.list();
        assert!(
            devices.len() >= 40,
            "single selector must expose the full database, found {} devices",
            devices.len()
        );
        let vendors: std::collections::HashSet<TargetVendor> =
            devices.iter().map(|dev| dev.vendor).collect();
        assert!(
            vendors.len() >= 10,
            "single selector must cover every vendor, found {}",
            vendors.len()
        );
        assert!(devices.iter().any(|dev| dev.part_number == "STM32F401RE"));
        assert!(devices.iter().any(|dev| dev.part_number == "ESP32-S3"));
        assert!(devices.iter().any(|dev| dev.part_number == "RP2040"));
        assert!(devices.iter().any(|dev| dev.part_number == "ATSAMD21G18A"));
    }

    #[test]
    fn test_default_framework_follows_selected_vendor() {
        assert_eq!(
            framework_for_vendor(TargetVendor::Stm32),
            Framework::Stm32CubeHal
        );
        assert_eq!(
            framework_for_vendor(TargetVendor::Nxp),
            Framework::NxpMcuxpresso
        );
        assert_eq!(
            framework_for_vendor(TargetVendor::Espressif),
            Framework::EspIdf
        );
        assert_eq!(
            framework_for_vendor(TargetVendor::RaspberryPi),
            Framework::PicoSdk
        );
        assert_eq!(
            framework_for_vendor(TargetVendor::Microchip),
            Framework::Baremetal
        );
    }
}

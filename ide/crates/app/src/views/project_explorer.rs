use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use egui::Ui;

pub struct ProjectExplorerView;

impl ProjectExplorerView {
    pub fn render(
        ui: &mut Ui,
        project: &mut Option<ProjectConfig>,
    ) -> Option<String> {
        let mut file_to_open = None;

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "📁 PROJECT EXPLORER");
            });
            ui.add_space(ObsidianTokens::SPACE_4);

            if let Some(cfg) = project {
                ui.horizontal(|ui| {
                    ui.colored_label(ObsidianTokens::TEXT_1, &cfg.name);
                    ui.add_space(ObsidianTokens::SPACE_4);
                    GlassPrimitives::glass_pill(ui, &cfg.active_config, true);
                });

                ui.add_space(ObsidianTokens::SPACE_4);
                ui.colored_label(
                    ObsidianTokens::TEXT_3,
                    format!("{} • {} (Flash: {}KB / RAM: {}KB)",
                        cfg.target.part_number,
                        cfg.target.core,
                        cfg.target.flash_bytes / 1024,
                        cfg.target.ram_bytes / 1024,
                    ),
                );

                ui.add_space(ObsidianTokens::SPACE_8);

                egui::CollapsingHeader::new(format!("📁 {}", cfg.name))
                    .default_open(true)
                    .show(ui, |ui| {
                        egui::CollapsingHeader::new("📁 src")
                            .default_open(true)
                            .show(ui, |ui| {
                                let main_ext = match cfg.language {
                                    Language::C => "main.c",
                                    Language::Cpp => "main.cpp",
                                    Language::Rust => "main.rs",
                                };

                                if ui.button(format!("📄 {}", main_ext)).clicked() {
                                    file_to_open = Some(main_ext.to_string());
                                }
                            });

                        match cfg.language {
                            Language::C | Language::Cpp => {
                                if ui.button("📄 CMakeLists.txt").clicked() {
                                    file_to_open = Some("CMakeLists.txt".to_string());
                                }
                            }
                            Language::Rust => {
                                if ui.button("📄 Cargo.toml").clicked() {
                                    file_to_open = Some("Cargo.toml".to_string());
                                }
                                if ui.button("📄 memory.x").clicked() {
                                    file_to_open = Some("memory.x".to_string());
                                }
                            }
                        }

                        if ui.button(format!("⚙ {}.ide.toml", cfg.name)).clicked() {
                            file_to_open = Some(format!("{}.ide.toml", cfg.name));
                        }
                    });
            } else {
                ui.label("No project open.");
            }

            ui.add_space(8.0);
            ui.separator();
            ui.strong("STM32 Microcontroller Families:");

            if ui.button("Nucleo-F401RE (C / Cube HAL)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Stm32,
                    family: "STM32F4".into(),
                    part_number: "STM32F401RE".into(),
                    core: "Cortex-M4".into(),
                    flash_bytes: 512 * 1024,
                    ram_bytes: 96 * 1024,
                    svd_file: Some("STM32F401.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "stm32f401-blink-c",
                    target,
                    Language::C,
                    Framework::Stm32CubeHal,
                ));
                file_to_open = Some("main.c".to_string());
            }

            if ui.button("Nucleo-F401RE (Rust / Embassy)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Stm32,
                    family: "STM32F4".into(),
                    part_number: "STM32F401RE".into(),
                    core: "Cortex-M4".into(),
                    flash_bytes: 512 * 1024,
                    ram_bytes: 96 * 1024,
                    svd_file: Some("STM32F401.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "stm32f401-blink-rust",
                    target,
                    Language::Rust,
                    Framework::Embassy,
                ));
                file_to_open = Some("main.rs".to_string());
            }

            if ui.button("Blue Pill STM32F103 (C / Baremetal)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Stm32,
                    family: "STM32F1".into(),
                    part_number: "STM32F103C8".into(),
                    core: "Cortex-M3".into(),
                    flash_bytes: 64 * 1024,
                    ram_bytes: 20 * 1024,
                    svd_file: Some("STM32F103.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "stm32f103-bluepill-c",
                    target,
                    Language::C,
                    Framework::Baremetal,
                ));
                file_to_open = Some("main.c".to_string());
            }

            if ui.button("Nucleo-H743ZI (C / High-Performance)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Stm32,
                    family: "STM32H7".into(),
                    part_number: "STM32H743ZI".into(),
                    core: "Cortex-M7".into(),
                    flash_bytes: 2048 * 1024,
                    ram_bytes: 1024 * 1024,
                    svd_file: Some("STM32H743.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "stm32h743-cube-c",
                    target,
                    Language::C,
                    Framework::Stm32CubeHal,
                ));
                file_to_open = Some("main.c".to_string());
            }

            if ui.button("Nucleo-G431KB (C / Mixed Signal)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Stm32,
                    family: "STM32G4".into(),
                    part_number: "STM32G431KB".into(),
                    core: "Cortex-M4".into(),
                    flash_bytes: 128 * 1024,
                    ram_bytes: 32 * 1024,
                    svd_file: Some("STM32G431.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "stm32g431-cube-c",
                    target,
                    Language::C,
                    Framework::Stm32CubeHal,
                ));
                file_to_open = Some("main.c".to_string());
            }

            ui.add_space(6.0);
            ui.strong("Other MCU Platforms:");

            if ui.button("NXP MIMXRT1062 (C / MCUXpresso)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Nxp,
                    family: "i.MX RT1060".into(),
                    part_number: "MIMXRT1062".into(),
                    core: "Cortex-M7".into(),
                    flash_bytes: 8192 * 1024,
                    ram_bytes: 1024 * 1024,
                    svd_file: Some("MIMXRT1062.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "nxp-imxrt1062-blink-c",
                    target,
                    Language::C,
                    Framework::NxpMcuxpresso,
                ));
                file_to_open = Some("main.c".to_string());
            }

            if ui.button("ESP32-C3 (Rust / RISC-V)").clicked() {
                let target = TargetMcu {
                    vendor: TargetVendor::Espressif,
                    family: "ESP32-C3".into(),
                    part_number: "ESP32-C3".into(),
                    core: "RISC-V RV32IMC".into(),
                    flash_bytes: 4096 * 1024,
                    ram_bytes: 400 * 1024,
                    svd_file: Some("esp32c3.svd".into()),
                };
                *project = Some(ProjectConfig::default_for(
                    "esp32c3-blink-rust",
                    target,
                    Language::Rust,
                    Framework::Baremetal,
                ));
                file_to_open = Some("main.rs".to_string());
            }
        });

        file_to_open
    }
}

use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_toolchain::{RustTargetInfo, ToolchainInfo};
use egui::Ui;

pub struct ToolchainView;

impl ToolchainView {
    pub fn render(ui: &mut Ui, tools: &[ToolchainInfo], rust_targets: &[RustTargetInfo]) {
        ui.vertical(|ui| {
            ui.colored_label(ObsidianTokens::TEXT_1, "TOOLCHAINS & COMPILERS");
            ui.colored_label(
                ObsidianTokens::TEXT_3,
                "Cross-compiler discovery for ARM GCC, Clang, Cargo, CMake, and target triples.",
            );
            ui.add_space(ObsidianTokens::SPACE_8);

            GlassPrimitives::glass_card(ui, "tools_card", |ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "Cross-Compilers & Build Utilities");
                ui.add_space(ObsidianTokens::SPACE_8);

                egui::ScrollArea::vertical()
                    .max_height(250.0)
                    .show(ui, |ui| {
                        egui::Grid::new("tools_grid")
                            .striped(true)
                            .min_col_width(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(ObsidianTokens::TEXT_3, "Tool Name");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Status");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Version");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Path");
                                ui.end_row();

                                for tool in tools {
                                    ui.colored_label(
                                        ObsidianTokens::TEXT_1,
                                        tool.kind.display_name(),
                                    );

                                    if tool.available {
                                        ui.colored_label(ObsidianTokens::OK_TEXT, "✔ Installed");
                                        ui.colored_label(ObsidianTokens::TEXT_2, &tool.version);
                                        ui.monospace(tool.path.to_string_lossy().to_string());
                                    } else {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "✘ Not Found");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "-");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "-");
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });

            ui.add_space(ObsidianTokens::PANEL_GAP);

            GlassPrimitives::glass_card(ui, "rust_targets_card", |ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "Embedded Rust Target Architectures");
                ui.add_space(ObsidianTokens::SPACE_8);

                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        egui::Grid::new("rust_targets_grid")
                            .striped(true)
                            .min_col_width(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(ObsidianTokens::TEXT_3, "Target Triple");
                                ui.colored_label(ObsidianTokens::TEXT_3, "MCU Architecture");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Status");
                                ui.end_row();

                                for target in rust_targets {
                                    ui.monospace(&target.triple);
                                    ui.colored_label(ObsidianTokens::TEXT_2, &target.description);
                                    if target.installed {
                                        ui.colored_label(ObsidianTokens::OK_TEXT, "✔ Ready");
                                    } else {
                                        ui.colored_label(
                                            ObsidianTokens::TEXT_3,
                                            "Optional (rustup)",
                                        );
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });
        });
    }
}

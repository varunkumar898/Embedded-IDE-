use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_build::LinkerMapReport;
use egui::{Color32, CornerRadius, Rect, Ui, Vec2};

pub struct BuildAnalyzerView;

impl BuildAnalyzerView {
    pub fn render(ui: &mut Ui, report: Option<&LinkerMapReport>) {
        ui.vertical(|ui| {
            ui.colored_label(ObsidianTokens::TEXT_1, "BUILD ANALYZER • MEMORY & FOOTPRINT");
            ui.add_space(ObsidianTokens::SPACE_4);

            let Some(rep) = report else {
                GlassPrimitives::glass_card_inner(ui, "no_report", |ui| {
                    ui.colored_label(
                        ObsidianTokens::TEXT_3,
                        "No build artifact loaded. Trigger 'Build (F7)' to compile and parse memory layout.",
                    );
                });
                return;
            };

            // Memory Gauges (Flash & RAM) in Glass Card
            GlassPrimitives::glass_card(ui, "memory_gauges", |ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "Target Memory Footprint");
                ui.add_space(ObsidianTokens::SPACE_8);

                // Flash Gauge
                let flash_pct = rep.flash_region.percentage.clamp(0.0, 100.0);
                let flash_used_kb = rep.flash_region.used_bytes as f64 / 1024.0;
                let flash_tot_kb = rep.flash_region.length as f64 / 1024.0;
                let flash_free_kb = rep.flash_region.free_bytes as f64 / 1024.0;

                ui.horizontal(|ui| {
                    ui.colored_label(
                        ObsidianTokens::TEXT_2,
                        format!(
                            "⚡ FLASH: {:.2} KB / {:.0} KB ({:.1}% used, {:.2} KB free)",
                            flash_used_kb, flash_tot_kb, flash_pct, flash_free_kb
                        ),
                    );
                });
                ui.add_space(ObsidianTokens::SPACE_4);
                render_memory_bar(ui, flash_pct, Color32::from_rgb(120, 200, 255));

                ui.add_space(ObsidianTokens::SPACE_12);

                // RAM Gauge
                let ram_pct = rep.ram_region.percentage.clamp(0.0, 100.0);
                let ram_used_kb = rep.ram_region.used_bytes as f64 / 1024.0;
                let ram_tot_kb = rep.ram_region.length as f64 / 1024.0;
                let ram_free_kb = rep.ram_region.free_bytes as f64 / 1024.0;

                ui.horizontal(|ui| {
                    ui.colored_label(
                        ObsidianTokens::TEXT_2,
                        format!(
                            "💾 RAM:   {:.2} KB / {:.0} KB ({:.1}% used, {:.2} KB free)",
                            ram_used_kb, ram_tot_kb, ram_pct, ram_free_kb
                        ),
                    );
                });
                ui.add_space(ObsidianTokens::SPACE_4);
                render_memory_bar(ui, ram_pct, ObsidianTokens::ACCENT);
            });

            ui.add_space(ObsidianTokens::PANEL_GAP);

            // Two-column breakdown: Object Contributions | Top Symbols
            ui.columns(2, |cols| {
                // Left Column: Object File Contribution
                cols[0].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "object_contrib", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "Object File Contributions");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        egui::ScrollArea::vertical()
                            .max_height(280.0)
                            .show(ui, |ui| {
                                egui::Grid::new("object_contrib_grid")
                                    .striped(true)
                                    .min_col_width(70.0)
                                    .show(ui, |ui| {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Object File");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Flash (B)");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "RAM (B)");
                                        ui.end_row();

                                        for obj in &rep.object_contributions {
                                            ui.colored_label(ObsidianTokens::TEXT_2, &obj.object_file);
                                            ui.monospace(format!("{}", obj.flash_bytes));
                                            ui.monospace(format!("{}", obj.ram_bytes));
                                            ui.end_row();
                                        }
                                    });
                            });
                    });
                });

                // Right Column: Top Symbols by Size
                cols[1].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "top_symbols", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "Top Symbols by Size");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        egui::ScrollArea::vertical()
                            .max_height(280.0)
                            .show(ui, |ui| {
                                egui::Grid::new("top_symbols_grid")
                                    .striped(true)
                                    .min_col_width(70.0)
                                    .show(ui, |ui| {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Symbol");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Section");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Address");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Size (B)");
                                        ui.end_row();

                                        for sym in &rep.top_symbols {
                                            ui.colored_label(ObsidianTokens::TEXT_2, &sym.name);
                                            ui.colored_label(ObsidianTokens::TEXT_3, &sym.section);
                                            ui.colored_label(
                                                ObsidianTokens::ACCENT,
                                                format!("0x{:08X}", sym.address),
                                            );
                                            ui.monospace(format!("{}", sym.size_bytes));
                                            ui.end_row();
                                        }
                                    });
                            });
                    });
                });
            });
        });
    }
}

fn render_memory_bar(ui: &mut Ui, percentage: f32, fill_color: Color32) {
    let bar_height = 10.0_f32;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), bar_height),
        egui::Sense::hover(),
    );
    let painter = ui.painter();
    let rounding = CornerRadius::same(5);

    // Background track (Glass-3)
    painter.rect_filled(rect, rounding, ObsidianTokens::GLASS_3);
    painter.rect_stroke(
        rect,
        rounding,
        ObsidianTokens::stroke_glass(),
        egui::StrokeKind::Inside,
    );

    // Filled portion
    let fill_width = (rect.width() * (percentage / 100.0)).clamp(0.0, rect.width());
    if fill_width > 0.0 {
        let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_width, bar_height));
        let warn_color = if percentage > 90.0 {
            Color32::from_rgb(255, 70, 70) // Red warning
        } else if percentage > 75.0 {
            Color32::from_rgb(255, 180, 40) // Orange caution
        } else {
            fill_color
        };
        painter.rect_filled(fill_rect, rounding, warn_color);
    }
}

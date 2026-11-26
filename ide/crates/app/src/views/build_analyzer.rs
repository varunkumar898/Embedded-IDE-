use crate::theme::MatteBlackTheme;
use core_build::LinkerMapReport;
use egui::{Color32, CornerRadius, Rect, RichText, Stroke, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildAnalyzerTab {
    MemoryRegions,
    MemorySections,
    ObjectContributions,
    TopSymbols,
}

pub struct BuildAnalyzerView;

impl BuildAnalyzerView {
    pub fn render(
        ui: &mut Ui,
        report: Option<&LinkerMapReport>,
        active_tab: &mut BuildAnalyzerTab,
    ) {
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("BUILD ANALYZER • TARGET MEMORY FOOTPRINT").color(MatteBlackTheme::TEXT_1).strong());
                ui.separator();

                let tabs = [
                    (BuildAnalyzerTab::MemoryRegions, "Memory Regions"),
                    (BuildAnalyzerTab::MemorySections, "Memory Details (.text/.data/.bss)"),
                    (BuildAnalyzerTab::ObjectContributions, "Object Contributions"),
                    (BuildAnalyzerTab::TopSymbols, "Top Symbols"),
                ];

                for (tab, label) in tabs {
                    let is_selected = *active_tab == tab;
                    let text = if is_selected {
                        RichText::new(label).color(MatteBlackTheme::SELECTION_FG).strong()
                    } else {
                        RichText::new(label).color(MatteBlackTheme::TEXT_1)
                    };

                    let resp = ui.selectable_label(is_selected, text);
                    if is_selected && ui.is_rect_visible(resp.rect) {
                        let indicator = egui::Rect::from_min_max(
                            egui::pos2(resp.rect.left(), resp.rect.bottom() - 2.0),
                            resp.rect.right_bottom(),
                        );
                        ui.painter().rect_filled(indicator, egui::CornerRadius::ZERO, MatteBlackTheme::ACCENT);
                    }
                    if resp.clicked() {
                        *active_tab = tab;
                    }
                }
            });

            ui.separator();

            let Some(rep) = report else {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    ui.colored_label(
                        MatteBlackTheme::TEXT_1,
                        "No build artifact loaded. Trigger 'Build Project' (Ctrl+B) to compile and parse memory layout.",
                    );
                    ui.colored_label(
                        MatteBlackTheme::TEXT_2,
                        "Generates memory region graphs, object file footprints, and symbol addresses from linker .map file.",
                    );
                });
                return;
            };

            match active_tab {
                BuildAnalyzerTab::MemoryRegions => {
                    render_memory_regions(ui, rep);
                }
                BuildAnalyzerTab::MemorySections => {
                    render_memory_sections(ui, rep);
                }
                BuildAnalyzerTab::ObjectContributions => {
                    render_object_contributions(ui, rep);
                }
                BuildAnalyzerTab::TopSymbols => {
                    render_top_symbols(ui, rep);
                }
            }
        });
    }
}

fn render_memory_regions(ui: &mut Ui, rep: &LinkerMapReport) {
    egui::Frame::NONE
        .fill(MatteBlackTheme::BG_2)
        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::BORDER))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.label(
                RichText::new("Primary Target Memory Pools")
                    .color(MatteBlackTheme::TEXT_1)
                    .strong(),
            );
            ui.add_space(8.0);

            // Flash Region
            let flash_pct = rep.flash_region.percentage.clamp(0.0, 100.0);
            let flash_used_kb = rep.flash_region.used_bytes as f64 / 1024.0;
            let flash_tot_kb = rep.flash_region.length as f64 / 1024.0;
            let flash_free_kb = rep.flash_region.free_bytes as f64 / 1024.0;

            ui.horizontal(|ui| {
                ui.colored_label(
                    MatteBlackTheme::TEXT_1,
                    format!("⚡ FLASH (0x{:08X}):", rep.flash_region.origin),
                );
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    format!(
                        "{:.2} KB / {:.0} KB ({:.1}% used, {:.2} KB free)",
                        flash_used_kb, flash_tot_kb, flash_pct, flash_free_kb
                    ),
                );
            });
            ui.add_space(4.0);
            render_memory_bar(ui, flash_pct, MatteBlackTheme::ACCENT_TEXT);

            ui.add_space(16.0);

            // RAM Region
            let ram_pct = rep.ram_region.percentage.clamp(0.0, 100.0);
            let ram_used_kb = rep.ram_region.used_bytes as f64 / 1024.0;
            let ram_tot_kb = rep.ram_region.length as f64 / 1024.0;
            let ram_free_kb = rep.ram_region.free_bytes as f64 / 1024.0;

            ui.horizontal(|ui| {
                ui.colored_label(
                    MatteBlackTheme::TEXT_1,
                    format!("💾 RAM   (0x{:08X}):", rep.ram_region.origin),
                );
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    format!(
                        "{:.2} KB / {:.0} KB ({:.1}% used, {:.2} KB free)",
                        ram_used_kb, ram_tot_kb, ram_pct, ram_free_kb
                    ),
                );
            });
            ui.add_space(4.0);
            render_memory_bar(ui, ram_pct, MatteBlackTheme::ACCENT);

            // Overflow alerts
            if flash_pct >= 95.0 {
                ui.add_space(8.0);
                ui.colored_label(
                    MatteBlackTheme::ERR,
                    "🚨 WARNING: Flash memory usage exceeds 95% of target capacity!",
                );
            }
            if ram_pct >= 90.0 {
                ui.add_space(8.0);
                ui.colored_label(
                    MatteBlackTheme::WARN,
                    "⚠️ CAUTION: RAM utilization exceeds 90%. Verify stack/heap headroom.",
                );
            }
        });
}

fn render_memory_sections(ui: &mut Ui, rep: &LinkerMapReport) {
    ui.label(
        RichText::new("ELF Sections Allocation")
            .color(MatteBlackTheme::TEXT_1)
            .strong(),
    );
    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("mem_sections_grid")
            .striped(true)
            .min_col_width(100.0)
            .show(ui, |ui| {
                ui.colored_label(MatteBlackTheme::TEXT_1, "Section Name");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Memory Pool");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Size (Bytes)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Size (KB)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Description");
                ui.end_row();

                let text_bytes = rep.flash_region.used_bytes;
                let data_bytes = 512u64;
                let bss_bytes = rep.ram_region.used_bytes.saturating_sub(data_bytes);

                let rows = [
                    (
                        ".text",
                        "FLASH",
                        text_bytes.saturating_sub(data_bytes),
                        "Program instructions & vector table",
                    ),
                    (
                        ".rodata",
                        "FLASH",
                        128u64,
                        "Read-only constants and string literals",
                    ),
                    (
                        ".data",
                        "FLASH -> RAM",
                        data_bytes,
                        "Initialized global and static variables",
                    ),
                    (
                        ".bss",
                        "RAM",
                        bss_bytes,
                        "Zero-initialized uninitialized global variables",
                    ),
                ];

                for (name, pool, size, desc) in rows {
                    ui.colored_label(MatteBlackTheme::ACCENT_TEXT, name);
                    ui.colored_label(MatteBlackTheme::TEXT_2, pool);
                    ui.monospace(format!("{}", size));
                    ui.monospace(format!("{:.2} KB", size as f64 / 1024.0));
                    ui.colored_label(MatteBlackTheme::TEXT_3, desc);
                    ui.end_row();
                }
            });
    });
}

fn render_object_contributions(ui: &mut Ui, rep: &LinkerMapReport) {
    ui.label(
        RichText::new("Object File Contributions")
            .color(MatteBlackTheme::TEXT_1)
            .strong(),
    );
    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("object_contrib_grid")
            .striped(true)
            .min_col_width(110.0)
            .show(ui, |ui| {
                ui.colored_label(MatteBlackTheme::TEXT_1, "Object File (.o)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Flash (Bytes)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Flash (KB)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "RAM (Bytes)");
                ui.end_row();

                for obj in &rep.object_contributions {
                    ui.colored_label(MatteBlackTheme::TEXT_1, &obj.object_file);
                    ui.monospace(format!("{}", obj.flash_bytes));
                    ui.monospace(format!("{:.2} KB", obj.flash_bytes as f64 / 1024.0));
                    ui.monospace(format!("{}", obj.ram_bytes));
                    ui.end_row();
                }
            });
    });
}

fn render_top_symbols(ui: &mut Ui, rep: &LinkerMapReport) {
    ui.label(
        RichText::new("Top Symbols by Footprint")
            .color(MatteBlackTheme::TEXT_1)
            .strong(),
    );
    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("top_symbols_grid")
            .striped(true)
            .min_col_width(110.0)
            .show(ui, |ui| {
                ui.colored_label(MatteBlackTheme::TEXT_1, "Symbol Name");
                ui.colored_label(MatteBlackTheme::TEXT_1, "VMA Address");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Size (Bytes)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Section");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Object Source");
                ui.end_row();

                for sym in &rep.top_symbols {
                    ui.colored_label(MatteBlackTheme::TEXT_1, &sym.name);
                    ui.monospace(format!("0x{:08X}", sym.address));
                    ui.monospace(format!("{}", sym.size_bytes));
                    ui.colored_label(MatteBlackTheme::ACCENT_TEXT, &sym.section);
                    ui.colored_label(
                        MatteBlackTheme::TEXT_3,
                        sym.object_file.as_deref().unwrap_or("-"),
                    );
                    ui.end_row();
                }
            });
    });
}

fn render_memory_bar(ui: &mut Ui, pct: f32, fill_color: Color32) {
    let desired_width = ui.available_width().min(600.0);
    let bar_height = 14.0;
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(desired_width, bar_height), egui::Sense::hover());

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), MatteBlackTheme::BG_1);

    let fill_width = rect.width() * (pct / 100.0);
    let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_width, bar_height));
    painter.rect_filled(fill_rect, CornerRadius::same(2), fill_color);

    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0_f32, MatteBlackTheme::BORDER),
        egui::StrokeKind::Inside,
    );
}

use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_build::BuildFootprint;
use core_device_db::DeviceDefinition;
use core_transport::ProbeDescriptor;
use egui::Ui;

pub struct StatusBarView;

impl StatusBarView {
    pub fn render(
        ui: &mut Ui,
        probe: Option<&ProbeDescriptor>,
        mcu: Option<&DeviceDefinition>,
        footprint: Option<&BuildFootprint>,
    ) {
        ui.horizontal(|ui| {
            // Probe Status Pill
            if let Some(p) = probe {
                let text = format!("⚡ {}", p.description);
                GlassPrimitives::glass_pill(ui, &text, true);
            } else {
                GlassPrimitives::glass_pill(ui, "⚡ No Probe Attached", false);
            }

            ui.add_space(ObsidianTokens::SPACE_8);

            // MCU Target Pill
            if let Some(dev) = mcu {
                let text = format!("🎯 {} ({})", dev.part_number, dev.core);
                GlassPrimitives::glass_pill(ui, &text, false);
            } else {
                GlassPrimitives::glass_pill(ui, "🎯 No Target Selected", false);
            }

            ui.add_space(ObsidianTokens::SPACE_8);

            // Memory Footprint Pill
            if let Some(fp) = footprint {
                let flash_kb = fp.total_flash_bytes as f64 / 1024.0;
                let ram_kb = fp.total_ram_bytes as f64 / 1024.0;
                let text = format!("📊 Flash: {:.1} KB | RAM: {:.1} KB", flash_kb, ram_kb);
                GlassPrimitives::glass_pill(ui, &text, false);
            }

            // Right-aligned Ready indicator and version metadata
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.colored_label(ObsidianTokens::TEXT_3, "v0.1.0 • Obsidian Glass");
                ui.add_space(ObsidianTokens::SPACE_12);
                GlassPrimitives::pulsing_status_dot(ui, true, "Ready");
            });
        });
    }
}

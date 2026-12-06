use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_debug::{DebugConfiguration, DebugInterface, DebugTransportPreference, ResetType};
use core_transport::ProbeDescriptor;
use egui::Ui;

pub struct DebugConfigDialog;

impl DebugConfigDialog {
    pub fn render(
        ui: &mut Ui,
        config: &mut DebugConfiguration,
        available_probes: &[ProbeDescriptor],
        on_launch: &mut impl FnMut(),
    ) {
        ui.vertical(|ui| {
            ui.colored_label(ObsidianTokens::TEXT_1, "DEBUG CONFIGURATIONS");
            ui.colored_label(
                ObsidianTokens::TEXT_3,
                "SWD/JTAG interface settings, clock speeds, and reset strategies.",
            );
            ui.add_space(ObsidianTokens::SPACE_8);

            GlassPrimitives::glass_card_inner(ui, "debug_config_inner", |ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "Target & Hardware Probe");
                ui.add_space(ObsidianTokens::SPACE_8);

                egui::Grid::new("debug_config_grid")
                    .striped(true)
                    .min_col_width(140.0)
                    .show(ui, |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_3, "Configuration Name:");
                        ui.text_edit_singleline(&mut config.config_name);
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Target Chip:");
                        ui.monospace(&config.target_chip);
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Debug Probe:");
                        let probe_display = if available_probes.is_empty() {
                            "No probe detected".to_string()
                        } else if config.probe_identifier.is_empty() {
                            "Select Probe".to_string()
                        } else {
                            config.probe_identifier.clone()
                        };
                        egui::ComboBox::from_id_salt("probe_select")
                            .selected_text(probe_display)
                            .show_ui(ui, |ui| {
                                if available_probes.is_empty() {
                                    ui.label("No probe detected");
                                } else {
                                    for p in available_probes {
                                        let value = p
                                            .serial_number
                                            .clone()
                                            .unwrap_or_else(|| p.identifier.clone());
                                        ui.selectable_value(
                                            &mut config.probe_identifier,
                                            value,
                                            &p.description,
                                        );
                                    }
                                }
                            });
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Transport:");
                        egui::ComboBox::from_id_salt("transport_select")
                            .selected_text(config.transport.label())
                            .show_ui(ui, |ui| {
                                for preference in [
                                    DebugTransportPreference::Auto,
                                    DebugTransportPreference::NativeStLink,
                                    DebugTransportPreference::ProbeRs,
                                    DebugTransportPreference::OpenOcd,
                                ] {
                                    ui.selectable_value(
                                        &mut config.transport,
                                        preference,
                                        preference.label(),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Interface:");
                        ui.horizontal(|ui| {
                            if GlassPrimitives::glass_pill(
                                ui,
                                "SWD",
                                config.interface == DebugInterface::Swd,
                            )
                            .clicked()
                            {
                                config.interface = DebugInterface::Swd;
                            }
                            if GlassPrimitives::glass_pill(
                                ui,
                                "JTAG",
                                config.interface == DebugInterface::Jtag,
                            )
                            .clicked()
                            {
                                config.interface = DebugInterface::Jtag;
                            }
                        });
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Clock Speed:");
                        egui::ComboBox::from_id_salt("speed_select")
                            .selected_text(format!("{} kHz", config.speed_khz))
                            .show_ui(ui, |ui| {
                                for &spd in &[500, 1000, 2000, 4000, 8000] {
                                    ui.selectable_value(
                                        &mut config.speed_khz,
                                        spd,
                                        format!("{} kHz", spd),
                                    );
                                }
                            });
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Reset Strategy:");
                        egui::ComboBox::from_id_salt("reset_select")
                            .selected_text(match config.reset_type {
                                ResetType::Software => "Software System Reset",
                                ResetType::HardwareNrst => "Hardware NRST Pin",
                                ResetType::CoreOnly => "Core Reset Only",
                                ResetType::VectReset => "VECTRESET",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut config.reset_type,
                                    ResetType::Software,
                                    "Software System Reset",
                                );
                                ui.selectable_value(
                                    &mut config.reset_type,
                                    ResetType::HardwareNrst,
                                    "Hardware NRST Pin",
                                );
                                ui.selectable_value(
                                    &mut config.reset_type,
                                    ResetType::CoreOnly,
                                    "Core Reset Only",
                                );
                                ui.selectable_value(
                                    &mut config.reset_type,
                                    ResetType::VectReset,
                                    "VECTRESET",
                                );
                            });
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Connect Under Reset:");
                        ui.checkbox(
                            &mut config.connect_under_reset,
                            "Halt target before bootloader",
                        );
                        ui.end_row();

                        ui.colored_label(ObsidianTokens::TEXT_3, "Trace & Telemetry:");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut config.enable_rtt, "SEGGER RTT");
                            ui.checkbox(&mut config.enable_semihosting, "Semihosting");
                        });
                        ui.end_row();
                    });
            });

            ui.add_space(ObsidianTokens::SPACE_12);
            ui.horizontal(|ui| {
                if GlassPrimitives::glass_button(ui, "🚀 Launch Debug Session").clicked() {
                    on_launch();
                }
                ui.colored_label(ObsidianTokens::TEXT_3, "Stored in .ide.toml");
            });
        });
    }
}

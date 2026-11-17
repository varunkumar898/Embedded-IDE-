use core_debug::{DebugConfiguration, DebugInterface, ResetType};
use core_transport::ProbeDescriptor;
use egui::{Color32, Ui};

pub struct DebugConfigDialog;

impl DebugConfigDialog {
    pub fn render(
        ui: &mut Ui,
        config: &mut DebugConfiguration,
        available_probes: &[ProbeDescriptor],
        on_launch: &mut impl FnMut(),
    ) {
        ui.vertical(|ui| {
            ui.heading("Debug Configurations (STM32CubeIDE Style)");
            ui.label("Configure SWD/JTAG debug probes, reset strategies, and trace options.");
            ui.add_space(8.0);

            ui.group(|ui| {
                ui.strong("Target & Hardware Probe");
                ui.separator();

                egui::Grid::new("debug_config_grid")
                    .striped(true)
                    .min_col_width(140.0)
                    .show(ui, |ui| {
                        ui.label("Configuration Name:");
                        ui.text_edit_singleline(&mut config.config_name);
                        ui.end_row();

                        ui.label("Target Microcontroller:");
                        ui.monospace(&config.target_chip);
                        ui.end_row();

                        ui.label("Debug Probe:");
                        egui::ComboBox::from_id_salt("probe_select")
                            .selected_text(&config.probe_identifier)
                            .show_ui(ui, |ui| {
                                for p in available_probes {
                                    ui.selectable_value(
                                        &mut config.probe_identifier,
                                        p.description.clone(),
                                        &p.description,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label("Debug Interface:");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut config.interface, DebugInterface::Swd, "SWD (Serial Wire)");
                            ui.selectable_value(&mut config.interface, DebugInterface::Jtag, "JTAG");
                        });
                        ui.end_row();

                        ui.label("Interface Clock Speed:");
                        egui::ComboBox::from_id_salt("speed_select")
                            .selected_text(format!("{} kHz", config.speed_khz))
                            .show_ui(ui, |ui| {
                                for &spd in &[500, 1000, 2000, 4000, 8000] {
                                    ui.selectable_value(&mut config.speed_khz, spd, format!("{} kHz", spd));
                                }
                            });
                        ui.end_row();

                        ui.label("Reset Strategy:");
                        egui::ComboBox::from_id_salt("reset_select")
                            .selected_text(match config.reset_type {
                                ResetType::Software => "Software System Reset",
                                ResetType::HardwareNrst => "Hardware NRST Pin",
                                ResetType::CoreOnly => "Core Reset Only",
                                ResetType::VectReset => "VECTRESET",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut config.reset_type, ResetType::Software, "Software System Reset");
                                ui.selectable_value(&mut config.reset_type, ResetType::HardwareNrst, "Hardware NRST Pin");
                                ui.selectable_value(&mut config.reset_type, ResetType::CoreOnly, "Core Reset Only");
                                ui.selectable_value(&mut config.reset_type, ResetType::VectReset, "VECTRESET");
                            });
                        ui.end_row();

                        ui.label("Connect Under Reset:");
                        ui.checkbox(&mut config.connect_under_reset, "Halt target before executing bootloader");
                        ui.end_row();

                        ui.label("Startup Breakpoint:");
                        ui.checkbox(&mut config.run_to_main, "Break at main() function automatically");
                        ui.end_row();

                        ui.label("Trace & Telemetry:");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut config.enable_rtt, "SEGGER RTT");
                            ui.checkbox(&mut config.enable_semihosting, "Semihosting");
                        });
                        ui.end_row();
                    });
            });

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("🚀 Start Debug Session").clicked() {
                    on_launch();
                }
                ui.colored_label(Color32::from_rgb(100, 200, 255), "Settings automatically saved to .ide.toml");
            });
        });
    }
}

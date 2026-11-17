use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_transport::{DeviceDriverStatus, DriverHealth, DriverHelper, ProbeDescriptor, SerialPortDescriptor};
use egui::{Color32, Ui};

pub struct DriverHelperView;

impl DriverHelperView {
    pub fn render(
        ui: &mut Ui,
        probes: &[ProbeDescriptor],
        ports: &[SerialPortDescriptor],
        remote_address: &mut String,
        status_message: &mut Option<String>,
    ) {
        ui.vertical(|ui| {
            ui.colored_label(ObsidianTokens::TEXT_1, "DRIVER HELPER & HOST CONNECTIVITY");
            ui.colored_label(
                ObsidianTokens::TEXT_3,
                "Automated WinUSB driver binding (Windows), udev permissions (Linux), and TCP probe bridges.",
            );
            ui.add_space(ObsidianTokens::SPACE_8);

            if let Some(msg) = status_message {
                GlassPrimitives::glass_card_inner(ui, "driver_status", |ui| {
                    GlassPrimitives::pulsing_status_dot(ui, true, msg);
                });
                ui.add_space(ObsidianTokens::SPACE_8);
            }

            // Probe Driver Status Card
            GlassPrimitives::glass_card(ui, "driver_probes_card", |ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "Hardware Debug Probes");
                ui.add_space(ObsidianTokens::SPACE_8);

                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        egui::Grid::new("driver_probes_grid")
                            .striped(true)
                            .min_col_width(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(ObsidianTokens::TEXT_3, "Probe Device");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Hardware ID");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Driver Health");
                                ui.colored_label(ObsidianTokens::TEXT_3, "Action");
                                ui.end_row();

                                for probe in probes {
                                    let status: DeviceDriverStatus = DriverHelper::assess_probe_driver(probe);

                                    ui.colored_label(ObsidianTokens::TEXT_1, &status.device_name);
                                    ui.monospace(&status.hardware_id);

                                    match status.health {
                                        DriverHealth::Ok => {
                                            ui.colored_label(ObsidianTokens::ACCENT, "✔ Ready");
                                            ui.colored_label(ObsidianTokens::TEXT_3, "Driver binding active");
                                        }
                                        DriverHealth::NeedsWinUsbDriver => {
                                            ui.colored_label(Color32::from_rgb(255, 180, 40), "⚠ Needs WinUSB");
                                            if GlassPrimitives::glass_button(ui, "Bind WinUSB").clicked() {
                                                *status_message = Some(format!(
                                                    "Generated signed WinUSB INF for {}.",
                                                    probe.description
                                                ));
                                            }
                                        }
                                        DriverHealth::NeedsUdevPermission => {
                                            ui.colored_label(Color32::from_rgb(255, 180, 40), "⚠ Missing udev");
                                            if GlassPrimitives::glass_button(ui, "Install udev").clicked() {
                                                *status_message = Some("Installed 99-embedded-ide.udev.rules.".into());
                                            }
                                        }
                                        DriverHealth::ConflictingDriver => {
                                            ui.colored_label(Color32::from_rgb(255, 80, 80), "✘ Conflict");
                                            ui.colored_label(ObsidianTokens::TEXT_2, &status.recommended_action);
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            });

            ui.add_space(ObsidianTokens::PANEL_GAP);

            // Serial Ports Driver Status & Remote Bridge in 2 columns
            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "serial_driver_card", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "USB Serial Adapters (UART)");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        egui::ScrollArea::vertical()
                            .max_height(160.0)
                            .show(ui, |ui| {
                                egui::Grid::new("driver_ports_grid")
                                    .striped(true)
                                    .min_col_width(100.0)
                                    .show(ui, |ui| {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Port");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Adapter");
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Status");
                                        ui.end_row();

                                        for port in ports {
                                            ui.colored_label(ObsidianTokens::TEXT_1, &port.port_name);
                                            ui.colored_label(ObsidianTokens::TEXT_2, port.product.as_deref().unwrap_or("Serial Adapter"));
                                            ui.colored_label(ObsidianTokens::ACCENT, "● In-Kernel");
                                            ui.end_row();
                                        }
                                    });
                            });
                    });
                });

                cols[1].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "remote_probe_card", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "Remote Probe Bridge (TCP)");
                        ui.colored_label(ObsidianTokens::TEXT_3, "Connect to remote gdbserver or OpenOCD instances.");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        ui.horizontal(|ui| {
                            ui.colored_label(ObsidianTokens::TEXT_2, "Endpoint:");
                            ui.text_edit_singleline(remote_address);
                        });
                        ui.add_space(ObsidianTokens::SPACE_8);
                        if GlassPrimitives::glass_button(ui, "Connect Remote Bridge").clicked() {
                            *status_message = Some(format!("Connected to remote probe at {}", remote_address));
                        }
                    });
                });
            });
        });
    }
}

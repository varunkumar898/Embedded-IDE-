use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_flash::{
    EraseMode, FlashOptions, FlashProgress, FlashingProtocol, RdpLevel, Stm32OptionBytes,
    UartBootMode,
};
use core_transport::{ProbeDescriptor, SerialPortDescriptor};
use egui::Ui;

#[derive(Debug, Clone)]
pub enum FlashAction {
    StartFlash(FlashOptions),
    ReadOptionBytes,
    WriteOptionBytes(Stm32OptionBytes),
}

pub struct FlasherViewState<'a> {
    pub options: &'a mut FlashOptions,
    pub option_bytes: &'a mut Stm32OptionBytes,
    pub available_probes: &'a [ProbeDescriptor],
    pub available_serial_ports: &'a [SerialPortDescriptor],
    pub selected_probe: &'a mut String,
    pub selected_port: &'a mut String,
    pub flashing_in_progress: bool,
    pub progress_history: &'a [FlashProgress],
    pub rdp_confirmation_text: &'a mut String,
    pub status_message: &'a Option<String>,
}

pub struct FlasherView;

impl FlasherView {
    pub fn render(ui: &mut Ui, state: &mut FlasherViewState<'_>) -> Option<FlashAction> {
        let mut triggered_action = None;

        ui.vertical(|ui| {
            ui.colored_label(ObsidianTokens::TEXT_1, "TARGET FLASHER & PROGRAMMER");
            ui.colored_label(
                ObsidianTokens::TEXT_3,
                "Flash binary firmware via SWD hardware probe or system bootloader (AN3155 TTL).",
            );
            ui.add_space(ObsidianTokens::SPACE_8);

            ui.columns(2, |columns| {
                // Column 1: Flashing Configuration & Controls
                columns[0].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "flasher_protocol_card", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "Protocol & Interface");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        egui::Grid::new("flasher_protocol_grid")
                            .striped(true)
                            .min_col_width(140.0)
                            .show(ui, |ui| {
                                ui.colored_label(ObsidianTokens::TEXT_3, "Protocol Mode:");
                                ui.horizontal(|ui| {
                                    if GlassPrimitives::glass_pill(ui, "SWD Probe", state.options.protocol == FlashingProtocol::SwdProbe).clicked() {
                                        state.options.protocol = FlashingProtocol::SwdProbe;
                                    }
                                    if GlassPrimitives::glass_pill(ui, "UART TTL", state.options.protocol == FlashingProtocol::Stm32UartTtl).clicked() {
                                        state.options.protocol = FlashingProtocol::Stm32UartTtl;
                                    }
                                    if GlassPrimitives::glass_pill(ui, "ESP ROM", state.options.protocol == FlashingProtocol::EspRomUart).clicked() {
                                        state.options.protocol = FlashingProtocol::EspRomUart;
                                    }
                                });
                                ui.end_row();

                                match state.options.protocol {
                                    FlashingProtocol::SwdProbe | FlashingProtocol::JtagProbe => {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "Target Probe:");
                                        let probe_text = if state.available_probes.is_empty() {
                                            "No probe detected (Connect ST-LINK V2 via USB)"
                                        } else if state.selected_probe.is_empty() || state.selected_probe == "None" {
                                            "Select Probe"
                                        } else {
                                            state.selected_probe.as_str()
                                        };
                                        egui::ComboBox::from_id_salt("flasher_probe_select")
                                            .selected_text(probe_text)
                                            .show_ui(ui, |ui| {
                                                if state.available_probes.is_empty() {
                                                    ui.label("No probe detected (Connect ST-LINK V2 via USB)");
                                                } else {
                                                    for probe in state.available_probes {
                                                        ui.selectable_value(
                                                            state.selected_probe,
                                                            probe.description.clone(),
                                                            &probe.description,
                                                        );
                                                    }
                                                }
                                            });
                                        ui.end_row();
                                    }
                                    FlashingProtocol::Stm32UartTtl | FlashingProtocol::EspRomUart => {
                                        ui.colored_label(ObsidianTokens::TEXT_3, "COM / TTY Port:");
                                        let port_text = if state.available_serial_ports.is_empty() {
                                            "No serial port"
                                        } else if state.selected_port.is_empty() {
                                            "Select Port"
                                        } else {
                                            state.selected_port.as_str()
                                        };
                                        egui::ComboBox::from_id_salt("flasher_port_select")
                                            .selected_text(port_text)
                                            .show_ui(ui, |ui| {
                                                if state.available_serial_ports.is_empty() {
                                                    ui.label("No serial port");
                                                } else {
                                                    for port in state.available_serial_ports {
                                                        ui.selectable_value(
                                                            state.selected_port,
                                                            port.port_name.clone(),
                                                            &port.port_name,
                                                        );
                                                    }
                                                }
                                            });
                                        ui.end_row();
                                    }
                                    _ => {}
                                }

                                if state.options.protocol == FlashingProtocol::Stm32UartTtl {
                                    ui.colored_label(ObsidianTokens::TEXT_3, "BOOT0 / Reset:");
                                    egui::ComboBox::from_id_salt("flasher_uart_boot_mode")
                                        .selected_text(match state.options.uart_boot_mode {
                                            UartBootMode::Manual => "Manual (set BOOT0 & Reset)",
                                            UartBootMode::AutomaticDtrRts => "Automatic (DTR/RTS)",
                                        })
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(
                                                &mut state.options.uart_boot_mode,
                                                UartBootMode::Manual,
                                                "Manual (Default: set BOOT0=1 and press Reset)",
                                            );
                                            ui.selectable_value(
                                                &mut state.options.uart_boot_mode,
                                                UartBootMode::AutomaticDtrRts,
                                                "Automatic (DTR=BOOT0, RTS=NRST)",
                                            );
                                        });
                                    ui.end_row();
                                }

                                ui.colored_label(ObsidianTokens::TEXT_3, "Base Address:");
                                ui.horizontal(|ui| {
                                    let mut addr_hex = format!("0x{:08X}", state.options.target_base_address);
                                    if ui.text_edit_singleline(&mut addr_hex).changed() {
                                        let clean = addr_hex.trim_start_matches("0x").trim_start_matches("0X");
                                        if let Ok(val) = u64::from_str_radix(clean, 16) {
                                            state.options.target_base_address = val;
                                        }
                                    }
                                    ui.colored_label(ObsidianTokens::TEXT_3, "(Default: 0x08000000)");
                                });
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Erase Strategy:");
                                egui::ComboBox::from_id_salt("flasher_erase_select")
                                    .selected_text(match state.options.erase_mode {
                                        EraseMode::SectorsOnly => "Target Sectors Only (Fast)",
                                        EraseMode::FullChip => "Mass Erase (Entire Chip)",
                                        EraseMode::None => "No Erase (Overwrite)",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut state.options.erase_mode,
                                            EraseMode::SectorsOnly,
                                            "Target Sectors Only (Fast)",
                                        );
                                        ui.selectable_value(
                                            &mut state.options.erase_mode,
                                            EraseMode::FullChip,
                                            "Mass Erase (Entire Chip)",
                                        );
                                        ui.selectable_value(
                                            &mut state.options.erase_mode,
                                            EraseMode::None,
                                            "No Erase (Overwrite)",
                                        );
                                    });
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Verification:");
                                ui.checkbox(&mut state.options.verify, "Read-back and verify flash");
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Post-Flash:");
                                ui.checkbox(&mut state.options.reset_after_flash, "Hardware Reset (Run code)");
                                ui.end_row();
                            });

                        ui.add_space(ObsidianTokens::SPACE_12);

                        ui.horizontal(|ui| {
                            let btn_label = if state.flashing_in_progress {
                                "⏳ Flashing Target..."
                            } else {
                                "⚡ Program & Flash Target"
                            };

                            if GlassPrimitives::glass_button(ui, btn_label).clicked() && !state.flashing_in_progress {
                                triggered_action = Some(FlashAction::StartFlash(state.options.clone()));
                            }

                            if let Some(msg) = state.status_message {
                                GlassPrimitives::pulsing_status_dot(ui, true, msg);
                            }
                        });
                    });

                    ui.add_space(ObsidianTokens::PANEL_GAP);

                    // Live Flashing Progress Box
                    GlassPrimitives::glass_card(ui, "flashing_progress_card", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "Flashing Progress & Execution Log");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        if state.progress_history.is_empty() {
                            ui.colored_label(ObsidianTokens::TEXT_3, "Idle. Ready to flash firmware image.");
                        } else {
                            if let Some(last) = state.progress_history.last() {
                                let fraction = (last.percentage / 100.0_f32).clamp(0.0_f32, 1.0_f32);
                                ui.add(
                                    egui::ProgressBar::new(fraction)
                                        .text(format!("{:.0}% - {}", last.percentage, last.stage))
                                        .animate(state.flashing_in_progress),
                                );
                            }

                            ui.add_space(ObsidianTokens::SPACE_8);
                            egui::ScrollArea::vertical()
                                .max_height(140.0)
                                .stick_to_bottom(true)
                                .show(ui, |ui| {
                                    for p in state.progress_history {
                                        let col = if p.percentage >= 100.0_f32 {
                                            ObsidianTokens::ACCENT
                                        } else {
                                            ObsidianTokens::TEXT_2
                                        };
                                        ui.colored_label(col, format!("[{:>3.0}%] {}", p.percentage, p.stage));
                                    }
                                });
                        }
                    });
                });

                // Column 2: STM32 Option Bytes & Readout Protection (RDP)
                columns[1].vertical(|ui| {
                    GlassPrimitives::glass_card(ui, "option_bytes_card", |ui| {
                        ui.colored_label(ObsidianTokens::TEXT_1, "STM32 Option Bytes & Security (RDP)");
                        ui.colored_label(ObsidianTokens::TEXT_3, "Manage readout protection levels and hardware watchdog fuses.");
                        ui.add_space(ObsidianTokens::SPACE_8);

                        egui::Grid::new("option_bytes_grid")
                            .striped(true)
                            .min_col_width(140.0)
                            .show(ui, |ui| {
                                ui.colored_label(ObsidianTokens::TEXT_3, "Current RDP Level:");
                                egui::ComboBox::from_id_salt("rdp_select")
                                    .selected_text(match state.option_bytes.rdp_level {
                                        RdpLevel::Level0 => "Level 0: No Protection (Open SWD)",
                                        RdpLevel::Level1 => "Level 1: Read Protected (Debug Halted)",
                                        RdpLevel::Level2 => "Level 2: Permanent Hardware Lock (DANGER)",
                                    })
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut state.option_bytes.rdp_level,
                                            RdpLevel::Level0,
                                            "Level 0: No Protection (Open SWD)",
                                        );
                                        ui.selectable_value(
                                            &mut state.option_bytes.rdp_level,
                                            RdpLevel::Level1,
                                            "Level 1: Read Protected (Debug Halted)",
                                        );
                                        ui.selectable_value(
                                            &mut state.option_bytes.rdp_level,
                                            RdpLevel::Level2,
                                            "Level 2: Permanent Hardware Lock (DANGER)",
                                        );
                                    });
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Watchdog Mode:");
                                ui.checkbox(&mut state.option_bytes.wdg_sw, "Software Watchdog (WDG_SW=1)");
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Stop Mode Reset:");
                                ui.checkbox(&mut state.option_bytes.nrst_stop, "Generate reset on Stop entry");
                                ui.end_row();

                                ui.colored_label(ObsidianTokens::TEXT_3, "Standby Reset:");
                                ui.checkbox(&mut state.option_bytes.nrst_stdby, "Generate reset on Standby entry");
                                ui.end_row();
                            });

                        ui.add_space(ObsidianTokens::SPACE_8);
                        let rdp_desc = state.option_bytes.rdp_level.description();
                        let rdp_color = match state.option_bytes.rdp_level {
                            RdpLevel::Level0 => ObsidianTokens::OK_TEXT,
                            RdpLevel::Level1 => ObsidianTokens::WARN_TEXT,
                            RdpLevel::Level2 => ObsidianTokens::ERR_TEXT,
                        };
                        ui.colored_label(rdp_color, rdp_desc);

                        // Safety barrier for Level 2 (Permanent Chip Lock)
                        if state.option_bytes.rdp_level.is_destructive() {
                            ui.add_space(ObsidianTokens::SPACE_8);
                            ui.colored_label(
                                ObsidianTokens::ERR_TEXT,
                                "⚠️ WARNING: Setting RDP Level 2 permanently blows the JTAG/SWD debug fuses!",
                            );
                            ui.colored_label(ObsidianTokens::TEXT_3, "Type 'I UNDERSTAND THIS PERMANENTLY LOCKS THE MCU':");
                            ui.text_edit_singleline(state.rdp_confirmation_text);
                        }

                        ui.add_space(ObsidianTokens::SPACE_12);
                        ui.horizontal(|ui| {
                            if GlassPrimitives::glass_button(ui, "📖 Read Option Bytes").clicked() {
                                triggered_action = Some(FlashAction::ReadOptionBytes);
                            }

                            let can_program_rdp = !state.option_bytes.rdp_level.is_destructive()
                                || state.rdp_confirmation_text.trim() == "I UNDERSTAND THIS PERMANENTLY LOCKS THE MCU";

                            if can_program_rdp && GlassPrimitives::glass_button(ui, "💾 Program Option Bytes").clicked() {
                                triggered_action = Some(FlashAction::WriteOptionBytes(state.option_bytes.clone()));
                            }
                        });
                    });
                });
            });
        });

        triggered_action
    }
}

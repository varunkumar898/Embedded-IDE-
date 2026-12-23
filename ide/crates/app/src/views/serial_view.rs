use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_serial::{
    ChannelKind, FlowControl, LineEnding, Parity, PlotPoint, SerialDisplayMode, SerialMacro,
    SerialPortConfig, StopBits,
};
use core_transport::SerialPortDescriptor;
use egui::{CornerRadius, Pos2, Stroke, Ui, Vec2};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SerialAction {
    ToggleConnect,
    Clear,
    Send(String),
    ToggleDtr(bool),
    ToggleRts(bool),
    RefreshPorts,
}

pub struct SerialViewState<'a> {
    pub config: &'a mut SerialPortConfig,
    pub available_ports: &'a [SerialPortDescriptor],
    pub connected: bool,
    pub mode: &'a mut SerialDisplayMode,
    pub channel: &'a mut ChannelKind,
    pub line_ending: &'a mut LineEnding,
    pub send_input: &'a mut String,
    pub lines: &'a [String],
    pub hex_dump: &'a [String],
    pub plot_points: &'a [PlotPoint],
    pub macros: &'a [SerialMacro],
}

pub struct SerialView;

impl SerialView {
    pub fn render(ui: &mut Ui, state: &mut SerialViewState) -> Option<SerialAction> {
        let mut action = None;

        ui.vertical(|ui| {
            // Header Bar
            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "SERIAL & TELEMETRY MONITOR");
                ui.add_space(ObsidianTokens::SPACE_12);

                if GlassPrimitives::glass_pill(ui, if state.connected { "⏹ DISCONNECT" } else { "▶ CONNECT" }, state.connected).clicked() {
                    action = Some(SerialAction::ToggleConnect);
                }

                if GlassPrimitives::glass_pill(ui, "🧹 Clear", false).clicked() {
                    action = Some(SerialAction::Clear);
                }

                ui.add_space(ObsidianTokens::SPACE_8);

                // Hardware Signals
                let dtr_label = if state.config.dtr { "DTR: HIGH" } else { "DTR: LOW" };
                if GlassPrimitives::glass_pill(ui, dtr_label, state.config.dtr).clicked() {
                    state.config.dtr = !state.config.dtr;
                    action = Some(SerialAction::ToggleDtr(state.config.dtr));
                }

                let rts_label = if state.config.rts { "RTS: HIGH" } else { "RTS: LOW" };
                if GlassPrimitives::glass_pill(ui, rts_label, state.config.rts).clicked() {
                    state.config.rts = !state.config.rts;
                    action = Some(SerialAction::ToggleRts(state.config.rts));
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if GlassPrimitives::glass_pill(ui, "📈 Plotter", *state.mode == SerialDisplayMode::Plotter).clicked() {
                        *state.mode = SerialDisplayMode::Plotter;
                    }
                    if GlassPrimitives::glass_pill(ui, "🔢 Hex", *state.mode == SerialDisplayMode::Hex).clicked() {
                        *state.mode = SerialDisplayMode::Hex;
                    }
                    if GlassPrimitives::glass_pill(ui, "📝 Text", *state.mode == SerialDisplayMode::Text).clicked() {
                        *state.mode = SerialDisplayMode::Text;
                    }
                });
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Channel, Port, Baud configuration bar
            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_3, "Channel:");
                egui::ComboBox::from_id_salt("channel_select")
                    .selected_text(state.channel.display_name())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(state.channel, ChannelKind::UartVcp, "UART / VCP (Default)");
                        ui.selectable_value(state.channel, ChannelKind::Rtt(0), "SEGGER RTT (Ch 0)");
                        ui.selectable_value(state.channel, ChannelKind::SwoItm(0), "SWO / ITM (Port 0)");
                        ui.selectable_value(state.channel, ChannelKind::Defmt, "Rust defmt Decoder");
                    });

                ui.add_space(ObsidianTokens::SPACE_8);
                ui.colored_label(ObsidianTokens::TEXT_3, "Port:");
                let port_display = if state.available_ports.is_empty() {
                    "No serial port".to_string()
                } else if state.config.port_name.is_empty() {
                    "Select Port".to_string()
                } else {
                    state.config.port_name.clone()
                };
                egui::ComboBox::from_id_salt("port_select")
                    .selected_text(port_display)
                    .show_ui(ui, |ui| {
                        if state.available_ports.is_empty() {
                            ui.label("No serial port detected");
                        } else {
                            for p in state.available_ports {
                                ui.selectable_value(
                                    &mut state.config.port_name,
                                    p.port_name.clone(),
                                    p.display_label(),
                                );
                            }
                        }
                    });

                if ui.button("🔄 Refresh").on_hover_text("Re-scan serial and USB-TTL ports").clicked() {
                    action = Some(SerialAction::RefreshPorts);
                }

                ui.add_space(ObsidianTokens::SPACE_8);
                ui.colored_label(ObsidianTokens::TEXT_3, "Baud:");
                egui::ComboBox::from_id_salt("baud_select")
                    .selected_text(format!("{}", state.config.baud_rate))
                    .show_ui(ui, |ui| {
                        let bauds = [9600, 19200, 38400, 57600, 115200, 230400, 460800, 921600, 1000000, 2000000, 3000000];
                        for b in bauds {
                            ui.selectable_value(&mut state.config.baud_rate, b, format!("{}", b));
                        }
                    });

                ui.add_space(ObsidianTokens::SPACE_8);
                ui.colored_label(ObsidianTokens::TEXT_3, "Frame:");
                egui::ComboBox::from_id_salt("databits_select")
                    .width(42.0)
                    .selected_text(format!("{}b", state.config.data_bits))
                    .show_ui(ui, |ui| {
                        for bits in [5u8, 6, 7, 8] {
                            ui.selectable_value(&mut state.config.data_bits, bits, format!("{} bits", bits));
                        }
                    });
                egui::ComboBox::from_id_salt("parity_select")
                    .width(56.0)
                    .selected_text(match state.config.parity {
                        Parity::None => "N",
                        Parity::Even => "E",
                        Parity::Odd => "O",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.config.parity, Parity::None, "None (N)");
                        ui.selectable_value(&mut state.config.parity, Parity::Even, "Even (E)");
                        ui.selectable_value(&mut state.config.parity, Parity::Odd, "Odd (O)");
                    });
                egui::ComboBox::from_id_salt("stopbits_select")
                    .width(46.0)
                    .selected_text(match state.config.stop_bits {
                        StopBits::One => "1",
                        StopBits::Two => "2",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.config.stop_bits, StopBits::One, "1 stop");
                        ui.selectable_value(&mut state.config.stop_bits, StopBits::Two, "2 stop");
                    });
                egui::ComboBox::from_id_salt("flow_select")
                    .width(80.0)
                    .selected_text(match state.config.flow_control {
                        FlowControl::None => "No Flow",
                        FlowControl::Software => "XON/XOFF",
                        FlowControl::Hardware => "RTS/CTS",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.config.flow_control, FlowControl::None, "None");
                        ui.selectable_value(&mut state.config.flow_control, FlowControl::Software, "Software (XON/XOFF)");
                        ui.selectable_value(&mut state.config.flow_control, FlowControl::Hardware, "Hardware (RTS/CTS)");
                    });
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Main Display Pane inside Glass Card
            GlassPrimitives::glass_card(ui, "serial_display_card", |ui| {
                match state.mode {
                    SerialDisplayMode::Text => {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(320.0)
                            .show(ui, |ui| {
                                if state.connected && state.lines.is_empty() {
                                    ui.colored_label(
                                        ObsidianTokens::TEXT_3,
                                        "ℹ Port opened, but no bytes received from board yet. Check baud rate (default 115200), RX/TX crossover wiring, or reset the target board.",
                                    );
                                } else {
                                    for line in state.lines {
                                        ui.monospace(line);
                                    }
                                }
                            });
                    }
                    SerialDisplayMode::Hex => {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .max_height(320.0)
                            .show(ui, |ui| {
                                for h in state.hex_dump {
                                    ui.monospace(h);
                                }
                            });
                    }
                    SerialDisplayMode::Plotter => {
                        ui.vertical(|ui| {
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), 260.0),
                                egui::Sense::hover(),
                            );
                            let painter = ui.painter();
                            let rounding = CornerRadius::same(12);

                            painter.rect_filled(rect, rounding, ObsidianTokens::BG_BASE);
                            painter.rect_stroke(
                                rect,
                                rounding,
                                ObsidianTokens::stroke_glass(),
                                egui::StrokeKind::Inside,
                            );

                            // Grid lines
                            for i in 1..5 {
                                let y = rect.top() + (i as f32) * (rect.height() / 5.0);
                                painter.line_segment(
                                    [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                                    ObsidianTokens::stroke_glass(),
                                );
                            }

                            if state.plot_points.is_empty() {
                                painter.text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "Waiting for numeric telemetry stream (e.g. 'temp=24.5', 'ch1,ch2')",
                                    egui::FontId::proportional(14.0),
                                    ObsidianTokens::TEXT_3,
                                );
                            } else {
                                let max_points = 60.min(state.plot_points.len());
                                let slice = &state.plot_points[state.plot_points.len() - max_points..];

                                for i in 0..slice.len() - 1 {
                                    let p1 = &slice[i];
                                    let p2 = &slice[i + 1];

                                    let x1 = rect.left() + (i as f32 / max_points as f32) * rect.width();
                                    let x2 = rect.left() + ((i + 1) as f32 / max_points as f32) * rect.width();

                                    let norm_y = |val: f64| -> f32 {
                                        let clamped = (val as f32).clamp(0.0_f32, 100.0_f32);
                                        rect.bottom() - (clamped / 100.0_f32) * rect.height()
                                    };

                                    painter.line_segment(
                                        [Pos2::new(x1, norm_y(p1.value)), Pos2::new(x2, norm_y(p2.value))],
                                        Stroke::new(2.0_f32, ObsidianTokens::ACCENT),
                                    );
                                }

                                if let Some(last) = slice.last() {
                                    painter.text(
                                        Pos2::new(rect.right() - 12.0, rect.top() + 12.0),
                                        egui::Align2::RIGHT_TOP,
                                        format!("{}: {:.2}", last.series, last.value),
                                        egui::FontId::monospace(14.0),
                                        ObsidianTokens::ACCENT,
                                    );
                                }
                            }
                        });
                    }
                }
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Bottom Command Transmission Bar & Macros in Glass Card
            GlassPrimitives::glass_card_inner(ui, "serial_send_card", |ui| {
                ui.horizontal(|ui| {
                    ui.colored_label(ObsidianTokens::TEXT_3, "Send:");
                    let text_resp = ui.text_edit_singleline(state.send_input);
                    if text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !state.send_input.is_empty() {
                        let cmd = format!("{}{}", state.send_input, String::from_utf8_lossy(state.line_ending.as_bytes()));
                        action = Some(SerialAction::Send(cmd));
                        state.send_input.clear();
                    }

                    egui::ComboBox::from_id_salt("ending_select")
                        .selected_text(state.line_ending.display_label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(state.line_ending, LineEnding::CrLf, "CRLF (\\r\\n)");
                            ui.selectable_value(state.line_ending, LineEnding::Lf, "LF (\\n)");
                            ui.selectable_value(state.line_ending, LineEnding::Cr, "CR (\\r)");
                            ui.selectable_value(state.line_ending, LineEnding::None, "None");
                        });

                    if GlassPrimitives::glass_button(ui, "Send ⏎").clicked() && !state.send_input.is_empty() {
                        let cmd = format!("{}{}", state.send_input, String::from_utf8_lossy(state.line_ending.as_bytes()));
                        action = Some(SerialAction::Send(cmd));
                        state.send_input.clear();
                    }

                    ui.add_space(ObsidianTokens::SPACE_12);
                    ui.colored_label(ObsidianTokens::TEXT_3, "Macros:");
                    for m in state.macros {
                        if GlassPrimitives::glass_pill(ui, &m.label, false).clicked() {
                            action = Some(SerialAction::Send(m.command.clone()));
                        }
                    }
                });
            });
        });

        action
    }
}

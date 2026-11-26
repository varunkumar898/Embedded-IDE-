use crate::theme::MatteBlackTheme;
use core_build::{BuildLogEntry, BuildLogKind};
use egui::{RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleChannel {
    All,
    Toolchain,
    Build,
    GdbProbe,
    Flash,
}

impl ConsoleChannel {
    pub fn label(&self) -> &'static str {
        match self {
            ConsoleChannel::All => "All Logs",
            ConsoleChannel::Toolchain => "Toolchain",
            ConsoleChannel::Build => "Build & Compiler",
            ConsoleChannel::GdbProbe => "GDB / Probe",
            ConsoleChannel::Flash => "Flash / Programmer",
        }
    }
}

pub struct ConsoleViewState<'a> {
    pub logs: &'a [BuildLogEntry],
    pub active_channel: &'a mut ConsoleChannel,
    pub filter_text: &'a mut String,
    pub auto_scroll: &'a mut bool,
}

pub struct ConsoleView;

impl ConsoleView {
    pub fn render(ui: &mut Ui, state: &mut ConsoleViewState) -> Option<ConsoleAction> {
        let mut action = None;

        ui.vertical(|ui| {
            // Channel & Action Toolbar
            ui.horizontal(|ui| {
                ui.label(RichText::new("CONSOLE").color(MatteBlackTheme::TEXT_1).strong());
                ui.separator();

                // Channel buttons
                let channels = [
                    ConsoleChannel::All,
                    ConsoleChannel::Toolchain,
                    ConsoleChannel::Build,
                    ConsoleChannel::GdbProbe,
                    ConsoleChannel::Flash,
                ];

                for chan in channels {
                    let is_selected = *state.active_channel == chan;
                    let text = if is_selected {
                        RichText::new(chan.label()).color(MatteBlackTheme::SELECTION_FG).strong()
                    } else {
                        RichText::new(chan.label()).color(MatteBlackTheme::TEXT_1)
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
                        *state.active_channel = chan;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("🧹 Clear").on_hover_text("Clear console buffer").clicked() {
                        action = Some(ConsoleAction::Clear);
                    }
                    if ui.button("📋 Copy").on_hover_text("Copy visible logs to clipboard").clicked() {
                        action = Some(ConsoleAction::CopyAll);
                    }
                    ui.checkbox(state.auto_scroll, "Auto-scroll");
                    ui.add(
                        egui::TextEdit::singleline(state.filter_text)
                            .hint_text("🔍 Filter console...")
                            .desired_width(140.0),
                    );
                });
            });

            ui.separator();

            // Filter logs by channel and filter text
            let filtered_logs: Vec<&BuildLogEntry> = state
                .logs
                .iter()
                .filter(|entry| {
                    // Channel filtering
                    let matches_channel = match state.active_channel {
                        ConsoleChannel::All => true,
                        ConsoleChannel::Toolchain => {
                            entry.message.contains("toolchain")
                                || entry.message.contains("gcc")
                                || entry.message.contains("clang")
                                || entry.message.contains("cargo")
                                || entry.message.contains("rustc")
                        }
                        ConsoleChannel::Build => {
                            entry.message.contains("Building")
                                || entry.message.contains("Compiling")
                                || entry.message.contains("Linking")
                                || entry.message.contains("Finished")
                                || entry.message.contains("CMakeFiles")
                        }
                        ConsoleChannel::GdbProbe => {
                            entry.message.contains("probe")
                                || entry.message.contains("gdb")
                                || entry.message.contains("ST-LINK")
                                || entry.message.contains("J-Link")
                                || entry.message.contains("SWD")
                        }
                        ConsoleChannel::Flash => {
                            entry.message.contains("flash")
                                || entry.message.contains("erase")
                                || entry.message.contains("program")
                                || entry.message.contains("verify")
                        }
                    };

                    if !matches_channel {
                        return false;
                    }

                    if state.filter_text.is_empty() {
                        true
                    } else {
                        entry.message.to_lowercase().contains(&state.filter_text.to_lowercase())
                    }
                })
                .collect();

            if filtered_logs.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    if state.logs.is_empty() {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "Console idle. Trigger a build (Ctrl+B) or debug session (F5) to stream toolchain output.",
                        );
                    } else {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            format!("No logs matching filter '{}' in channel {:?}", state.filter_text, state.active_channel),
                        );
                    }
                });
                return;
            }

            let text_style = egui::TextStyle::Monospace;
            let row_height = ui.text_style_height(&text_style);
            let num_rows = filtered_logs.len();

            let scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);

            let scroll = if *state.auto_scroll {
                scroll.stick_to_bottom(true)
            } else {
                scroll
            };

            scroll.show_rows(ui, row_height, num_rows, |ui, row_range| {
                for i in row_range {
                    let log = filtered_logs[i];
                    let (color, prefix) = match log.kind {
                        BuildLogKind::Info => (MatteBlackTheme::TEXT_1, "ℹ"),
                        BuildLogKind::Warning => (MatteBlackTheme::WARN, "⚠"),
                        BuildLogKind::Error => (MatteBlackTheme::ERR, "✖"),
                    };

                    ui.horizontal(|ui| {
                        ui.colored_label(color, prefix);
                        ui.colored_label(color, RichText::new(&log.message).monospace());
                    });
                }
            });
        });

        action
    }
}

pub enum ConsoleAction {
    Clear,
    CopyAll,
}

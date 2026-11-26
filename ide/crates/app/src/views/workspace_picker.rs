//! "Choose your workspace" picker for Embedded Studio.
//!
//! Provides a first-run / new project selection between:
//! 1. Circuit Simulation (Active)
//! 2. Embedded Firmware IDE (Active)
//! 3. PCB Design (Disabled, "Coming in a future release")
//!
//! Uses existing theme tokens, WCAG contrast, and click-anywhere card pattern.

use crate::theme::{MatteBlackTheme, Theme, UiDensity};
use core_project::WorkspaceMode;
use egui::{CornerRadius, Layout, RichText, Sense, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspacePickerAction {
    Launch(WorkspaceMode),
    Cancel,
}

pub struct WorkspacePicker;

impl WorkspacePicker {
    pub fn render(
        ui: &mut Ui,
        selected_mode: &mut WorkspaceMode,
        project_name: &mut String,
    ) -> Option<WorkspacePickerAction> {
        let is_compact = Theme::density() == UiDensity::Compact;
        let card_padding = if is_compact {
            egui::Margin::symmetric(14, 10)
        } else {
            egui::Margin::same(18)
        };
        let card_spacing = if is_compact { 8.0 } else { 14.0 };
        let mut action = None;

        ui.vertical_centered(|ui| {
            ui.add_space(8.0);
            ui.heading(
                RichText::new("Choose Your Workspace")
                    .size(22.0)
                    .strong()
                    .color(Theme::text_primary()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Select the primary environment for this project. You can switch or combine modes anytime from the toolbar.")
                    .color(Theme::text_secondary()),
            );
            ui.add_space(16.0);
        });

        // Project Name input
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Project Name:")
                    .strong()
                    .color(Theme::text_primary()),
            );
            ui.add(egui::TextEdit::singleline(project_name).desired_width(280.0));
        });
        ui.add_space(12.0);

        // Three Workspace Cards
        let options = [
            (
                WorkspaceMode::Simulation,
                "⚡",
                "Circuit Simulation",
                "Professional SPICE-accurate schematic capture and simulation engine powered by ngspice. Analyze DC operating points, transient dynamics, and AC frequency response with textbook accuracy.",
                true,
                "",
            ),
            (
                WorkspaceMode::Ide,
                "💻",
                "Embedded Firmware (IDE)",
                "Full-featured embedded development environment: C/C++ and Rust editors, LLVM/GCC toolchains, live hardware flashing, peripheral registers, and GDB/SWD debugging.",
                true,
                "",
            ),
            (
                WorkspaceMode::PcbDesign,
                "🔌",
                "PCB Design & Layout",
                "Printed circuit board layout, component routing, multi-layer stackups, design rule checking (DRC), and manufacturing Gerber export.",
                true,
                "",
            ),
        ];

        for (mode, icon, title, desc, enabled, disabled_tooltip) in options {
            let is_selected = *selected_mode == mode;
            let card_id = egui::Id::new(format!("ws_picker_card_{:?}", mode));

            let frame = egui::Frame::NONE
                .fill(if !enabled {
                    Theme::window_bg()
                } else if is_selected {
                    Theme::raised_bg()
                } else {
                    Theme::panel_bg()
                })
                .stroke(Stroke::new(
                    if is_selected { 1.5_f32 } else { 1.0_f32 },
                    if !enabled {
                        Theme::border()
                    } else if is_selected {
                        MatteBlackTheme::ACCENT
                    } else {
                        Theme::border()
                    },
                ))
                .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
                .inner_margin(card_padding);

            let res = frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    if is_selected && enabled {
                        ui.add_space(4.0);
                    }

                    // Icon badge
                    ui.label(RichText::new(icon).size(28.0).color(if enabled {
                        MatteBlackTheme::ACCENT
                    } else {
                        Theme::text_disabled()
                    }));
                    ui.add_space(12.0);

                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            let title_color = if !enabled {
                                Theme::text_disabled()
                            } else if is_selected {
                                MatteBlackTheme::ACCENT_TEXT
                            } else {
                                Theme::text_primary()
                            };

                            let radio_symbol = if !enabled {
                                "⊘ "
                            } else if is_selected {
                                "◉ "
                            } else {
                                "○ "
                            };

                            ui.label(
                                RichText::new(format!("{}{}", radio_symbol, title))
                                    .size(15.0)
                                    .strong()
                                    .color(title_color),
                            );

                            if !enabled {
                                ui.colored_label(
                                    MatteBlackTheme::WARN,
                                    format!("• {}", disabled_tooltip),
                                );
                            }
                        });

                        ui.add_space(3.0);
                        ui.label(RichText::new(desc).size(12.0).color(if enabled {
                            Theme::text_secondary()
                        } else {
                            Theme::text_disabled()
                        }));
                    });
                });
            });

            let card_rect = res.response.rect;

            if enabled {
                let card_resp = ui.interact(card_rect, card_id, Sense::click());

                // WCAG 2.4.7 keyboard focus ring
                if card_resp.has_focus() {
                    ui.painter().rect_stroke(
                        card_rect.expand(2.0),
                        CornerRadius::same(Theme::CORNER_RADIUS),
                        Stroke::new(1.0_f32, Theme::border_strong()),
                        egui::StrokeKind::Outside,
                    );
                }

                let key_select = card_resp.has_focus()
                    && ui.input(|i| {
                        i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
                    });

                if card_resp.clicked() || key_select {
                    *selected_mode = mode;
                }
            } else {
                // Disabled PCB Design card hover tooltip
                let card_resp = ui.interact(card_rect, card_id, Sense::hover());
                card_resp.on_hover_text(disabled_tooltip);
            }

            ui.add_space(card_spacing);
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(8.0);

        // Action buttons
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                action = Some(WorkspacePickerAction::Cancel);
            }

            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let can_confirm =
                    !project_name.trim().is_empty() && *selected_mode != WorkspaceMode::PcbDesign;
                let btn = ui.add_enabled(
                    can_confirm,
                    egui::Button::new(RichText::new("Open Selected Workspace →").strong().color(
                        if can_confirm {
                            Theme::text_primary()
                        } else {
                            Theme::text_disabled()
                        },
                    )),
                );
                if btn.clicked() {
                    action = Some(WorkspacePickerAction::Launch(*selected_mode));
                }
            });
        });

        action
    }
}

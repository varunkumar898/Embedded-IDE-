use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_build::{Diagnostic, DiagnosticSeverity};
use egui::{Color32, Ui};

pub struct ProblemsView;

impl ProblemsView {
    pub fn render(
        ui: &mut Ui,
        diagnostics: &[Diagnostic],
    ) -> Option<(String, u32)> {
        let mut jump_target = None;

        ui.vertical(|ui| {
            let error_count = diagnostics.iter().filter(|d| d.severity == DiagnosticSeverity::Error).count();
            let warn_count = diagnostics.iter().filter(|d| d.severity == DiagnosticSeverity::Warning).count();

            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "DIAGNOSTICS");
                ui.add_space(ObsidianTokens::SPACE_4);
                if error_count > 0 {
                    GlassPrimitives::glass_pill(ui, &format!("{} Errors", error_count), false);
                }
                if warn_count > 0 {
                    GlassPrimitives::glass_pill(ui, &format!("{} Warnings", warn_count), false);
                }
                if error_count == 0 && warn_count == 0 {
                    GlassPrimitives::glass_pill(ui, "0 Issues", true);
                }
            });

            ui.add_space(ObsidianTokens::SPACE_4);

            if diagnostics.is_empty() {
                ui.colored_label(ObsidianTokens::TEXT_3, "No problems detected in workspace.");
                return;
            }

            egui::ScrollArea::vertical().show(ui, |ui| {
                for diag in diagnostics {
                    let (badge_text, badge_color) = match diag.severity {
                        DiagnosticSeverity::Error => ("ERROR", Color32::from_rgb(255, 80, 80)),
                        DiagnosticSeverity::Warning => ("WARN", Color32::from_rgb(255, 190, 40)),
                        DiagnosticSeverity::Note => ("NOTE", ObsidianTokens::ACCENT),
                    };

                    ui.horizontal(|ui| {
                        ui.colored_label(badge_color, format!("[{}]", badge_text));
                        if let Some(rule) = &diag.rule {
                            ui.colored_label(ObsidianTokens::TEXT_3, format!("({})", rule));
                        }
                        ui.colored_label(ObsidianTokens::TEXT_1, &diag.message);

                        let loc_str = format!("{}:{}:{}", diag.file, diag.line, diag.column);
                        if ui.button(&loc_str).clicked() {
                            jump_target = Some((diag.file.clone(), diag.line));
                        }
                    });
                }
            });
        });

        jump_target
    }
}

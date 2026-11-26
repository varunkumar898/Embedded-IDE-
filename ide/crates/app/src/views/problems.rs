use crate::theme::MatteBlackTheme;
use core_build::{Diagnostic, DiagnosticSeverity};
use egui::{RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemFilter {
    All,
    Errors,
    Warnings,
    Notes,
}

pub struct ProblemsViewState<'a> {
    pub diagnostics: &'a [Diagnostic],
    pub active_filter: &'a mut ProblemFilter,
    pub search_query: &'a mut String,
}

pub struct ProblemsView;

impl ProblemsView {
    pub fn render(ui: &mut Ui, state: &mut ProblemsViewState) -> Option<(String, u32)> {
        let mut jump_target = None;

        ui.vertical(|ui| {
            let total_errors = state
                .diagnostics
                .iter()
                .filter(|d| d.severity == DiagnosticSeverity::Error)
                .count();
            let total_warnings = state
                .diagnostics
                .iter()
                .filter(|d| d.severity == DiagnosticSeverity::Warning)
                .count();
            let total_notes = state
                .diagnostics
                .iter()
                .filter(|d| d.severity == DiagnosticSeverity::Note)
                .count();

            // Header toolbar
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PROBLEMS")
                        .color(MatteBlackTheme::TEXT_1)
                        .strong(),
                );
                ui.separator();

                let tabs = [
                    (
                        ProblemFilter::All,
                        format!("All ({})", state.diagnostics.len()),
                        MatteBlackTheme::TEXT_1,
                    ),
                    (
                        ProblemFilter::Errors,
                        format!("Errors ({})", total_errors),
                        if total_errors > 0 {
                            MatteBlackTheme::ERR_TEXT
                        } else {
                            MatteBlackTheme::TEXT_1
                        },
                    ),
                    (
                        ProblemFilter::Warnings,
                        format!("Warnings ({})", total_warnings),
                        if total_warnings > 0 {
                            MatteBlackTheme::WARN_TEXT
                        } else {
                            MatteBlackTheme::TEXT_1
                        },
                    ),
                    (
                        ProblemFilter::Notes,
                        format!("Info ({})", total_notes),
                        MatteBlackTheme::INFO_TEXT,
                    ),
                ];

                for (filter, label, color) in tabs {
                    let is_selected = *state.active_filter == filter;
                    let text = if is_selected {
                        RichText::new(label)
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        RichText::new(label).color(color)
                    };

                    let resp = ui.selectable_label(is_selected, text);
                    if is_selected && ui.is_rect_visible(resp.rect) {
                        let indicator = egui::Rect::from_min_max(
                            egui::pos2(resp.rect.left(), resp.rect.bottom() - 2.0),
                            resp.rect.right_bottom(),
                        );
                        ui.painter().rect_filled(
                            indicator,
                            egui::CornerRadius::ZERO,
                            MatteBlackTheme::ACCENT,
                        );
                    }
                    if resp.clicked() {
                        *state.active_filter = filter;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(state.search_query)
                            .hint_text("🔍 Filter problems...")
                            .desired_width(150.0),
                    );
                });
            });

            ui.separator();

            let filtered_diags: Vec<&Diagnostic> = state
                .diagnostics
                .iter()
                .filter(|d| {
                    let matches_severity = match state.active_filter {
                        ProblemFilter::All => true,
                        ProblemFilter::Errors => d.severity == DiagnosticSeverity::Error,
                        ProblemFilter::Warnings => d.severity == DiagnosticSeverity::Warning,
                        ProblemFilter::Notes => d.severity == DiagnosticSeverity::Note,
                    };

                    if !matches_severity {
                        return false;
                    }

                    if state.search_query.is_empty() {
                        true
                    } else {
                        let q = state.search_query.to_lowercase();
                        d.message.to_lowercase().contains(&q)
                            || d.file.to_lowercase().contains(&q)
                            || d.rule.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    }
                })
                .collect();

            if filtered_diags.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    if state.diagnostics.is_empty() {
                        ui.colored_label(
                            MatteBlackTheme::OK,
                            "✔ No problems detected in workspace.",
                        );
                    } else {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            format!("No diagnostics matching filter '{}'", state.search_query),
                        );
                    }
                });
                return;
            }

            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("problems_grid")
                    .striped(true)
                    .min_col_width(70.0)
                    .show(ui, |ui| {
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Severity");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Description");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Rule");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Resource");
                        ui.colored_label(MatteBlackTheme::TEXT_1, "Location");
                        ui.end_row();

                        for diag in filtered_diags {
                            let (badge_text, badge_color) = match diag.severity {
                                DiagnosticSeverity::Error => ("✖ Error", MatteBlackTheme::ERR_TEXT),
                                DiagnosticSeverity::Warning => {
                                    ("⚠ Warning", MatteBlackTheme::WARN_TEXT)
                                }
                                DiagnosticSeverity::Note => ("ℹ Note", MatteBlackTheme::INFO_TEXT),
                            };

                            ui.colored_label(badge_color, badge_text);
                            ui.colored_label(MatteBlackTheme::TEXT_1, &diag.message);

                            if let Some(ref rule) = diag.rule {
                                ui.colored_label(MatteBlackTheme::TEXT_2, rule);
                            } else {
                                ui.colored_label(MatteBlackTheme::TEXT_3, "-");
                            }

                            // Extract filename
                            let file_name = std::path::Path::new(&diag.file)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(&diag.file);

                            ui.colored_label(MatteBlackTheme::TEXT_1, file_name);

                            let loc_str = format!("{}:{}:{}", diag.file, diag.line, diag.column);
                            if ui
                                .button(&loc_str)
                                .on_hover_text("Click to jump to line in editor")
                                .clicked()
                            {
                                jump_target = Some((diag.file.clone(), diag.line));
                            }

                            ui.end_row();
                        }
                    });
            });
        });

        jump_target
    }
}

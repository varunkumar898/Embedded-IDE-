use crate::theme::MatteBlackTheme;
use core_build::{ComplexityRisk, FunctionComplexity, StackUsageRecord};
use egui::{RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackAnalyzerSubTab {
    StackUsage,
    CyclomaticComplexity,
    HighRiskAlerts,
}

pub struct StackAnalyzerViewState<'a> {
    pub stack_records: &'a [StackUsageRecord],
    pub complexity_records: &'a [FunctionComplexity],
    pub active_tab: &'a mut StackAnalyzerSubTab,
    pub filter_text: &'a mut String,
}

pub struct StackAnalyzerView;

impl StackAnalyzerView {
    pub fn render(
        ui: &mut Ui,
        state: &mut StackAnalyzerViewState,
        mut trigger_analysis: impl FnMut(),
    ) -> Option<(String, u32)> {
        let mut jump_target = None;

        ui.vertical(|ui| {
            // Header bar
            ui.horizontal(|ui| {
                ui.label(RichText::new("STATIC STACK & COMPLEXITY ANALYZER").color(MatteBlackTheme::TEXT_1).strong());
                ui.separator();

                let sub_tabs = [
                    (StackAnalyzerSubTab::StackUsage, format!("Stack Usage ({})", state.stack_records.len())),
                    (StackAnalyzerSubTab::CyclomaticComplexity, format!("Complexity ({})", state.complexity_records.len())),
                    (StackAnalyzerSubTab::HighRiskAlerts, "⚠️ High Risk Sentry".to_string()),
                ];

                for (tab, label) in sub_tabs {
                    let is_selected = *state.active_tab == tab;
                    let text = if is_selected {
                        RichText::new(label).color(MatteBlackTheme::SELECTION_FG).strong()
                    } else {
                        RichText::new(label).color(MatteBlackTheme::TEXT_1)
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
                        *state.active_tab = tab;
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("⚡ Run Analysis").on_hover_text("Re-analyze source code and .su stack files").clicked() {
                        trigger_analysis();
                    }
                    ui.add(
                        egui::TextEdit::singleline(state.filter_text)
                            .hint_text("🔍 Filter functions...")
                            .desired_width(150.0),
                    );
                });
            });

            ui.separator();

            let has_data = !state.stack_records.is_empty() || !state.complexity_records.is_empty();

            if !has_data {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    ui.colored_label(
                        MatteBlackTheme::TEXT_1,
                        "No static stack usage (.su) or complexity metrics available.",
                    );
                    ui.add_space(8.0);
                    ui.colored_label(
                        MatteBlackTheme::TEXT_2,
                        "Compile with GCC/Clang '-fstack-usage' flag to generate stack frame reports,\nor click below to analyze active project sources for cyclomatic complexity.",
                    );
                    ui.add_space(16.0);
                    if ui.button("⚡ Analyze Workspace Complexity Now").clicked() {
                        trigger_analysis();
                    }
                });
                return;
            }

            match state.active_tab {
                StackAnalyzerSubTab::StackUsage => {
                    render_stack_usage_table(ui, state.stack_records, state.filter_text, &mut jump_target);
                }
                StackAnalyzerSubTab::CyclomaticComplexity => {
                    render_complexity_table(ui, state.complexity_records, state.filter_text, &mut jump_target);
                }
                StackAnalyzerSubTab::HighRiskAlerts => {
                    render_high_risk_sentry(ui, state.stack_records, state.complexity_records, &mut jump_target);
                }
            }
        });

        jump_target
    }
}

fn render_stack_usage_table(
    ui: &mut Ui,
    records: &[StackUsageRecord],
    filter: &str,
    jump_target: &mut Option<(String, u32)>,
) {
    if records.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.colored_label(
                MatteBlackTheme::TEXT_2,
                "No .su stack usage records generated yet. Run build with -fstack-usage.",
            );
        });
        return;
    }

    let filtered: Vec<&StackUsageRecord> = records
        .iter()
        .filter(|r| {
            filter.is_empty()
                || r.function_name
                    .to_lowercase()
                    .contains(&filter.to_lowercase())
        })
        .collect();

    let total_bytes: u32 = filtered.iter().map(|r| r.stack_bytes).sum();
    let max_bytes: u32 = filtered.iter().map(|r| r.stack_bytes).max().unwrap_or(0);

    ui.horizontal(|ui| {
        ui.colored_label(
            MatteBlackTheme::TEXT_2,
            format!("Functions: {}", filtered.len()),
        );
        ui.colored_label(
            MatteBlackTheme::TEXT_2,
            format!("• Max Frame: {} bytes", max_bytes),
        );
        ui.colored_label(
            MatteBlackTheme::TEXT_2,
            format!("• Total Stack Recorded: {} bytes", total_bytes),
        );
    });

    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("stack_usage_grid")
            .striped(true)
            .min_col_width(90.0)
            .show(ui, |ui| {
                ui.colored_label(MatteBlackTheme::TEXT_1, "Function");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Frame Size");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Allocation Type");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Risk Assessment");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Source Location");
                ui.end_row();

                for r in filtered {
                    let is_dynamic = r.qualifier.eq_ignore_ascii_case("dynamic");
                    let is_high_frame = r.stack_bytes >= 256;

                    let (risk_color, risk_label) = if is_dynamic {
                        (MatteBlackTheme::ERR_TEXT, "🚨 Dynamic (Unbounded Hazard)")
                    } else if is_high_frame {
                        (MatteBlackTheme::WARN_TEXT, "⚠️ High Frame (>256 B)")
                    } else if r.stack_bytes >= 64 {
                        (MatteBlackTheme::WARN_TEXT, "Moderate")
                    } else {
                        (MatteBlackTheme::OK_TEXT, "Safe (<64 B)")
                    };

                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("{}()", r.function_name));
                    ui.monospace(format!("{} bytes", r.stack_bytes));
                    ui.colored_label(
                        if is_dynamic {
                            MatteBlackTheme::ERR
                        } else {
                            MatteBlackTheme::TEXT_2
                        },
                        &r.qualifier,
                    );
                    ui.colored_label(risk_color, risk_label);

                    let loc_str = format!("{}:{}", r.file, r.line);
                    if ui.button(&loc_str).clicked() {
                        *jump_target = Some((r.file.clone(), r.line));
                    }
                    ui.end_row();
                }
            });
    });
}

fn render_complexity_table(
    ui: &mut Ui,
    records: &[FunctionComplexity],
    filter: &str,
    jump_target: &mut Option<(String, u32)>,
) {
    if records.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(24.0);
            ui.colored_label(
                MatteBlackTheme::TEXT_2,
                "No complexity records calculated. Click '⚡ Run Analysis' to scan source code.",
            );
        });
        return;
    }

    let filtered: Vec<&FunctionComplexity> = records
        .iter()
        .filter(|r| {
            filter.is_empty()
                || r.function_name
                    .to_lowercase()
                    .contains(&filter.to_lowercase())
        })
        .collect();

    let avg_score = if !filtered.is_empty() {
        filtered.iter().map(|r| r.complexity_score).sum::<u32>() as f32 / filtered.len() as f32
    } else {
        0.0
    };

    ui.horizontal(|ui| {
        ui.colored_label(
            MatteBlackTheme::TEXT_2,
            format!("Functions Analyzed: {}", filtered.len()),
        );
        ui.colored_label(
            MatteBlackTheme::TEXT_2,
            format!("• Avg Complexity M: {:.1}", avg_score),
        );
    });

    ui.add_space(4.0);

    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("complexity_grid")
            .striped(true)
            .min_col_width(90.0)
            .show(ui, |ui| {
                ui.colored_label(MatteBlackTheme::TEXT_1, "Function");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Complexity (M)");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Decisions");
                ui.colored_label(MatteBlackTheme::TEXT_1, "LOC");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Risk Tier");
                ui.colored_label(MatteBlackTheme::TEXT_1, "Source");
                ui.end_row();

                for r in filtered {
                    let (risk_color, risk_text) = match r.risk {
                        ComplexityRisk::Low => (MatteBlackTheme::OK_TEXT, "Low (1-10)"),
                        ComplexityRisk::Moderate => {
                            (MatteBlackTheme::WARN_TEXT, "Moderate (11-20)")
                        }
                        ComplexityRisk::High => (MatteBlackTheme::WARN_TEXT, "High (21-50)"),
                        ComplexityRisk::VeryHigh => (MatteBlackTheme::ERR_TEXT, "Untestable (>50)"),
                    };

                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("{}()", r.function_name));
                    ui.monospace(format!("{}", r.complexity_score));
                    ui.monospace(format!("{}", r.decision_points));
                    ui.monospace(format!("{}", r.lines_of_code));
                    ui.colored_label(risk_color, risk_text);

                    let loc_str = format!("{}:{}", r.file, r.line);
                    if ui.button(&loc_str).clicked() {
                        *jump_target = Some((r.file.clone(), r.line));
                    }
                    ui.end_row();
                }
            });
    });
}

fn render_high_risk_sentry(
    ui: &mut Ui,
    stack_records: &[StackUsageRecord],
    complexity_records: &[FunctionComplexity],
    jump_target: &mut Option<(String, u32)>,
) {
    ui.colored_label(
        MatteBlackTheme::TEXT_1,
        "High Risk Sentry detects critical firmware vulnerabilities: dynamic stack allocations, excessive call frames, and high cyclomatic complexity.",
    );
    ui.add_space(8.0);

    let high_stack: Vec<&StackUsageRecord> = stack_records
        .iter()
        .filter(|r| r.qualifier.eq_ignore_ascii_case("dynamic") || r.stack_bytes >= 128)
        .collect();

    let high_complexity: Vec<&FunctionComplexity> = complexity_records
        .iter()
        .filter(|r| r.complexity_score > 10)
        .collect();

    if high_stack.is_empty() && high_complexity.is_empty() {
        ui.vertical_centered(|ui| {
            ui.add_space(32.0);
            ui.colored_label(
                MatteBlackTheme::OK,
                "✔ No high-risk stack or complexity hazards detected!",
            );
            ui.colored_label(
                MatteBlackTheme::TEXT_2,
                "All analyzed functions operate within safe embedded bounds.",
            );
        });
        return;
    }

    if !high_stack.is_empty() {
        ui.label(
            RichText::new("🚨 Stack Vulnerabilities")
                .color(MatteBlackTheme::ERR)
                .strong(),
        );
        for s in high_stack {
            ui.horizontal(|ui| {
                ui.colored_label(MatteBlackTheme::ERR, "•");
                ui.colored_label(MatteBlackTheme::TEXT_1, format!("{}():", s.function_name));
                ui.colored_label(
                    MatteBlackTheme::WARN,
                    format!("{} bytes ({})", s.stack_bytes, s.qualifier),
                );
                if ui.button(format!("{}:{}", s.file, s.line)).clicked() {
                    *jump_target = Some((s.file.clone(), s.line));
                }
            });
        }
        ui.add_space(8.0);
    }

    if !high_complexity.is_empty() {
        ui.label(
            RichText::new("⚠️ High Complexity Functions")
                .color(MatteBlackTheme::WARN)
                .strong(),
        );
        for c in high_complexity {
            ui.horizontal(|ui| {
                ui.colored_label(MatteBlackTheme::WARN, "•");
                ui.colored_label(MatteBlackTheme::TEXT_1, format!("{}():", c.function_name));
                ui.colored_label(
                    MatteBlackTheme::WARN,
                    format!("Score M = {} ({})", c.complexity_score, c.risk.label()),
                );
                if ui.button(format!("{}:{}", c.file, c.line)).clicked() {
                    *jump_target = Some((c.file.clone(), c.line));
                }
            });
        }
    }
}

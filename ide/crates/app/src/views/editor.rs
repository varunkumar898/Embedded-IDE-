use crate::glass::GlassPrimitives;
use crate::theme::ObsidianTokens;
use core_build::{Diagnostic, DiagnosticSeverity};
use egui::{
    text::LayoutJob, Color32, FontId, Rect, Sense, TextFormat, Ui, Vec2,
};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct EditorTab {
    pub file_name: String,
    #[allow(dead_code)]
    pub path: String,
    pub content: String,
    pub language: String,
    pub is_dirty: bool,
    pub breakpoints: HashSet<u32>,
    pub selected_line: usize,
}

impl EditorTab {
    pub fn new(file_name: &str, path: &str, content: &str, language: &str) -> Self {
        Self {
            file_name: file_name.to_string(),
            path: path.to_string(),
            content: content.to_string(),
            language: language.to_string(),
            is_dirty: false,
            breakpoints: HashSet::new(),
            selected_line: 1,
        }
    }
}

pub struct EditorView;

impl EditorView {
    pub fn render(
        ui: &mut Ui,
        tab: &mut EditorTab,
        diagnostics: &[Diagnostic],
    ) {
        ui.vertical(|ui| {
            // Header bar
            ui.horizontal(|ui| {
                let tab_label = format!("{} {}", if tab.is_dirty { "●" } else { "" }, tab.file_name);
                GlassPrimitives::glass_pill(ui, &tab_label, true);

                ui.colored_label(ObsidianTokens::TEXT_3, format!("• {}", tab.language));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(ObsidianTokens::TEXT_3, format!("{}:{}", tab.selected_line, 1));
                    ui.colored_label(ObsidianTokens::TEXT_3, "UTF-8 • LF");
                });
            });

            ui.add_space(ObsidianTokens::SPACE_4);

            // Editor body: Line gutter + Code text
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let lines: Vec<&str> = tab.content.lines().collect();
                    let font_id = FontId::monospace(13.0);
                    let line_height = ui.fonts(|f| f.row_height(&font_id));

                    ui.horizontal_top(|ui| {
                        // Gutter: Breakpoint dots & Line numbers
                        let gutter_width = 48.0;
                        let (gutter_rect, _) = ui.allocate_exact_size(
                            Vec2::new(gutter_width, lines.len() as f32 * line_height),
                            Sense::click(),
                        );

                        let painter = ui.painter();
                        let mut toggle_bp_line = None;

                        for (i, _) in lines.iter().enumerate() {
                            let line_num = (i + 1) as u32;
                            let line_y = gutter_rect.top() + (i as f32) * line_height;
                            let line_box = Rect::from_min_size(
                                egui::pos2(gutter_rect.left(), line_y),
                                Vec2::new(gutter_width, line_height),
                            );

                            // Check hover / click on gutter for breakpoint toggle
                            if ui.rect_contains_pointer(line_box) {
                                painter.rect_filled(
                                    line_box,
                                    0.0,
                                    ObsidianTokens::GLASS_2,
                                );
                                if ui.input(|i| i.pointer.primary_clicked()) {
                                    toggle_bp_line = Some(line_num);
                                }
                            }

                            // Render breakpoint dot
                            if tab.breakpoints.contains(&line_num) {
                                painter.circle_filled(
                                    egui::pos2(gutter_rect.left() + 10.0, line_y + line_height / 2.0),
                                    5.0,
                                    Color32::from_rgb(230, 60, 60),
                                );
                            }

                            // Render diagnostic indicator in gutter
                            let has_error = diagnostics.iter().any(|d| d.line == line_num && d.severity == DiagnosticSeverity::Error);
                            let has_warning = diagnostics.iter().any(|d| d.line == line_num && d.severity == DiagnosticSeverity::Warning);
                            if has_error {
                                painter.circle_filled(
                                    egui::pos2(gutter_rect.left() + 10.0, line_y + line_height / 2.0),
                                    3.0,
                                    Color32::from_rgb(255, 70, 70),
                                );
                            } else if has_warning {
                                painter.circle_filled(
                                    egui::pos2(gutter_rect.left() + 10.0, line_y + line_height / 2.0),
                                    3.0,
                                    Color32::from_rgb(255, 190, 40),
                                );
                            }

                            // Render line number text
                            painter.text(
                                egui::pos2(gutter_rect.right() - 8.0, line_y),
                                egui::Align2::RIGHT_TOP,
                                format!("{}", line_num),
                                font_id.clone(),
                                ObsidianTokens::TEXT_3,
                            );
                        }

                        if let Some(line) = toggle_bp_line {
                            if tab.breakpoints.contains(&line) {
                                tab.breakpoints.remove(&line);
                            } else {
                                tab.breakpoints.insert(line);
                            }
                        }

                        // Gutter separator line
                        painter.line_segment(
                            [
                                egui::pos2(gutter_rect.right(), gutter_rect.top()),
                                egui::pos2(gutter_rect.right(), gutter_rect.bottom()),
                            ],
                            ObsidianTokens::stroke_glass(),
                        );

                        ui.add_space(8.0);

                        // Code area with syntax highlighting
                        ui.vertical(|ui| {
                            for (i, line) in lines.iter().enumerate() {
                                let line_num = (i + 1) as u32;
                                let is_active = tab.selected_line == (i + 1);

                                let job = highlight_code_line(line, font_id.clone());

                                ui.horizontal(|ui| {
                                    if is_active {
                                        ui.painter().rect_filled(
                                            Rect::from_min_size(
                                                ui.cursor().min,
                                                Vec2::new(ui.available_width(), line_height),
                                            ),
                                            0.0,
                                            ObsidianTokens::ACCENT_SOFT,
                                        );
                                    }

                                    let resp = ui.label(job);
                                    if resp.clicked() {
                                        tab.selected_line = i + 1;
                                    }

                                    // Check if this line has diagnostic annotations
                                    for diag in diagnostics.iter().filter(|d| d.line == line_num) {
                                        let (color, icon) = match diag.severity {
                                            DiagnosticSeverity::Error => (Color32::from_rgb(255, 80, 80), "ⓧ"),
                                            DiagnosticSeverity::Warning => (Color32::from_rgb(255, 190, 40), "⚠"),
                                            DiagnosticSeverity::Note => (ObsidianTokens::ACCENT, "ℹ"),
                                        };
                                        ui.colored_label(color, format!("{} {}", icon, diag.message));
                                    }
                                });
                            }
                        });
                    });
                });
        });
    }
}

fn highlight_code_line(line: &str, font_id: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();

    let text_format = |color: Color32| TextFormat {
        font_id: font_id.clone(),
        color,
        ..Default::default()
    };

    let kw_color = ObsidianTokens::TEXT_1;
    let type_color = Color32::from_rgb(140, 200, 255);
    let string_color = ObsidianTokens::ACCENT;
    let comment_color = ObsidianTokens::TEXT_3;
    let number_color = Color32::from_rgb(180, 230, 200);
    let default_color = ObsidianTokens::TEXT_2;

    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
        job.append(line, 0.0, text_format(comment_color));
        return job;
    }

    if trimmed.starts_with('"') {
        job.append(line, 0.0, text_format(string_color));
        return job;
    }

    let words = line.split_inclusive(|c: char| !c.is_alphanumeric() && c != '_');
    for word in words {
        let clean = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
        let trailing = &word[clean.len()..];

        let is_keyword = matches!(
            clean,
            "fn" | "let" | "mut" | "pub" | "struct" | "enum" | "impl" | "use" | "mod"
                | "if" | "else" | "match" | "loop" | "while" | "for" | "in" | "return"
                | "int" | "void" | "char" | "volatile" | "static" | "const" | "uint32_t"
                | "uint16_t" | "uint8_t" | "extern" | "auto" | "break" | "continue"
        );

        let is_type = matches!(
            clean,
            "u8" | "u16" | "u32" | "u64" | "usize" | "i8" | "i16" | "i32" | "i64"
                | "bool" | "String" | "Option" | "Result" | "Vec" | "PanicInfo"
        );

        let is_number = clean.chars().next().is_some_and(|c| c.is_ascii_digit());

        let color = if is_keyword {
            kw_color
        } else if is_type {
            type_color
        } else if is_number {
            number_color
        } else {
            default_color
        };

        job.append(clean, 0.0, text_format(color));
        if !trailing.is_empty() {
            job.append(trailing, 0.0, text_format(default_color));
        }
    }

    job
}

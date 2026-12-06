use crate::theme::MatteBlackTheme;
use core_build::{Diagnostic, DiagnosticSeverity};
use egui::{
    text::LayoutJob, Color32, FontId, Key, Modifiers, Rect, RichText, Sense, Stroke, TextFormat,
    Ui, Vec2,
};
use std::collections::HashSet;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct EditorTab {
    pub file_name: String,
    pub path: String,
    pub full_path: Option<PathBuf>,
    pub content: String,
    pub language: String,
    pub is_dirty: bool,
    pub breakpoints: HashSet<u32>,
    pub selected_line: usize,
    pub cursor_col: usize,
    pub scroll_to_line: Option<usize>,
}

impl EditorTab {
    pub fn new(file_name: &str, path: &str, content: &str, language: &str) -> Self {
        Self {
            file_name: file_name.to_string(),
            path: path.to_string(),
            full_path: None,
            content: content.to_string(),
            language: language.to_string(),
            is_dirty: false,
            breakpoints: HashSet::new(),
            selected_line: 1,
            cursor_col: 1,
            scroll_to_line: None,
        }
    }

    pub fn from_file(path: &std::path::Path) -> Result<Self, std::io::Error> {
        let content = std::fs::read_to_string(path)?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("untitled")
            .to_string();

        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let language = match ext {
            "c" | "h" => "C",
            "cpp" | "hpp" | "cc" => "C++",
            "rs" => "Rust",
            "s" | "S" | "asm" => "Assembly",
            "ld" | "x" => "Linker Script",
            "toml" => "TOML",
            "json" => "JSON",
            "md" => "Markdown",
            _ => "Plain Text",
        };

        Ok(Self {
            file_name,
            path: path.to_string_lossy().to_string(),
            full_path: Some(path.to_path_buf()),
            content,
            language: language.to_string(),
            is_dirty: false,
            breakpoints: HashSet::new(),
            selected_line: 1,
            cursor_col: 1,
            scroll_to_line: None,
        })
    }

    pub fn save_to_disk(&mut self) -> Result<(), std::io::Error> {
        if let Some(ref p) = self.full_path {
            std::fs::write(p, &self.content)?;
            self.is_dirty = false;
        }
        Ok(())
    }
}

pub enum EditorAction {
    Save,
    CloseTab(usize),
    SelectTab(usize),
    ToggleBreakpoint(u32),
}

pub struct EditorViewState<'a> {
    pub tabs: &'a mut [EditorTab],
    pub active_tab_idx: usize,
    pub diagnostics: &'a [Diagnostic],
}

pub struct EditorView;

impl EditorView {
    pub fn render(ui: &mut Ui, state: &mut EditorViewState) -> Option<EditorAction> {
        let mut action = None;

        if state.tabs.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(48.0);
                ui.colored_label(MatteBlackTheme::TEXT_1, "No files open in editor.");
                ui.colored_label(
                    MatteBlackTheme::TEXT_2,
                    "Select a file in the Project Explorer or use File ▸ Open File to begin editing.",
                );
            });
            return None;
        }

        let active_idx = state.active_tab_idx.min(state.tabs.len().saturating_sub(1));

        // Keyboard Shortcut: Ctrl+S saves active tab
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            action = Some(EditorAction::Save);
        }

        ui.vertical(|ui| {
            // Tab Strip Row
            ui.horizontal(|ui| {
                for (idx, tab) in state.tabs.iter().enumerate() {
                    let is_active = idx == active_idx;
                    let tab_title =
                        format!("{}{}", if tab.is_dirty { "● " } else { "" }, tab.file_name);

                    let (bg, border) = if is_active {
                        (MatteBlackTheme::BG_3, MatteBlackTheme::BORDER_STRONG)
                    } else {
                        (MatteBlackTheme::BG_1, MatteBlackTheme::BORDER)
                    };

                    let frame_resp = egui::Frame::NONE
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(egui::CornerRadius::same(2))
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let text_widget = if is_active {
                                    RichText::new(&tab_title)
                                        .color(MatteBlackTheme::TEXT_0)
                                        .strong()
                                } else {
                                    RichText::new(&tab_title).color(MatteBlackTheme::TEXT_1)
                                };

                                if ui.selectable_label(is_active, text_widget).clicked() {
                                    action = Some(EditorAction::SelectTab(idx));
                                }

                                if ui.small_button("×").on_hover_text("Close tab").clicked() {
                                    action = Some(EditorAction::CloseTab(idx));
                                }
                            });
                        });

                    if is_active && ui.is_rect_visible(frame_resp.response.rect) {
                        let top_bar = egui::Rect::from_min_max(
                            frame_resp.response.rect.left_top(),
                            egui::pos2(
                                frame_resp.response.rect.right(),
                                frame_resp.response.rect.top() + 2.0,
                            ),
                        );
                        ui.painter().rect_filled(
                            top_bar,
                            egui::CornerRadius::ZERO,
                            MatteBlackTheme::ACCENT,
                        );
                    }
                }

                // Right-aligned status indicators
                let cur_tab = &state.tabs[active_idx];
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("💾 Save (Ctrl+S)").clicked() {
                        action = Some(EditorAction::Save);
                    }
                    ui.colored_label(
                        MatteBlackTheme::TEXT_3,
                        format!("{}:{}", cur_tab.selected_line, cur_tab.cursor_col),
                    );
                    ui.colored_label(MatteBlackTheme::TEXT_3, format!("• {}", cur_tab.language));
                    ui.colored_label(MatteBlackTheme::TEXT_3, "UTF-8 • LF");
                });
            });

            ui.separator();

            // Active Tab Content
            let tab = &mut state.tabs[active_idx];
            let font_id = FontId::monospace(13.0);
            let line_height = ui.fonts(|f| f.row_height(&font_id));

            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let line_count = tab.content.lines().count().max(1);

                    ui.horizontal_top(|ui| {
                        // Gutter: Breakpoints & Line numbers
                        let gutter_width = 52.0;
                        let total_height = (line_count as f32) * line_height;
                        let (gutter_rect, _) = ui.allocate_exact_size(
                            Vec2::new(gutter_width, total_height),
                            Sense::click(),
                        );

                        let painter = ui.painter();
                        let mut clicked_bp_line = None;

                        for i in 0..line_count {
                            let line_num = (i + 1) as u32;
                            let line_y = gutter_rect.top() + (i as f32) * line_height;
                            let line_box = Rect::from_min_size(
                                egui::pos2(gutter_rect.left(), line_y),
                                Vec2::new(gutter_width, line_height),
                            );

                            if ui.rect_contains_pointer(line_box) {
                                painter.rect_filled(line_box, 0.0, MatteBlackTheme::BG_3);
                                if ui.input(|inp| inp.pointer.primary_clicked()) {
                                    clicked_bp_line = Some(line_num);
                                }
                            }

                            // Render Breakpoint
                            if tab.breakpoints.contains(&line_num) {
                                painter.circle_filled(
                                    egui::pos2(
                                        gutter_rect.left() + 10.0,
                                        line_y + line_height / 2.0,
                                    ),
                                    5.0,
                                    MatteBlackTheme::BREAKPOINT,
                                );
                            }

                            // Render Diagnostic Indicator
                            let has_error = state.diagnostics.iter().any(|d| {
                                d.line == line_num && d.severity == DiagnosticSeverity::Error
                            });
                            let has_warn = state.diagnostics.iter().any(|d| {
                                d.line == line_num && d.severity == DiagnosticSeverity::Warning
                            });

                            if has_error {
                                painter.circle_filled(
                                    egui::pos2(
                                        gutter_rect.left() + 20.0,
                                        line_y + line_height / 2.0,
                                    ),
                                    3.5,
                                    MatteBlackTheme::ERR,
                                );
                            } else if has_warn {
                                painter.circle_filled(
                                    egui::pos2(
                                        gutter_rect.left() + 20.0,
                                        line_y + line_height / 2.0,
                                    ),
                                    3.5,
                                    MatteBlackTheme::WARN,
                                );
                            }

                            // Line number text
                            painter.text(
                                egui::pos2(gutter_rect.right() - 6.0, line_y),
                                egui::Align2::RIGHT_TOP,
                                format!("{}", line_num),
                                font_id.clone(),
                                MatteBlackTheme::TEXT_3,
                            );
                        }

                        if let Some(line) = clicked_bp_line {
                            if tab.breakpoints.contains(&line) {
                                tab.breakpoints.remove(&line);
                            } else {
                                tab.breakpoints.insert(line);
                            }
                            action = Some(EditorAction::ToggleBreakpoint(line));
                        }

                        // Gutter border
                        painter.line_segment(
                            [
                                egui::pos2(gutter_rect.right(), gutter_rect.top()),
                                egui::pos2(gutter_rect.right(), gutter_rect.bottom()),
                            ],
                            Stroke::new(1.0_f32, MatteBlackTheme::BORDER),
                        );

                        ui.add_space(8.0);

                        // Multiline Code Editor
                        let prev_content = tab.content.clone();
                        let mut layouter = |ui: &egui::Ui, text: &str, wrap_width: f32| {
                            let mut job = highlight_code(text, font_id.clone());
                            job.wrap.max_width = wrap_width;
                            ui.fonts(|f| f.layout_job(job))
                        };

                        let output = egui::TextEdit::multiline(&mut tab.content)
                            .font(font_id.clone())
                            .text_color(MatteBlackTheme::TEXT_1)
                            .frame(false)
                            .layouter(&mut layouter)
                            .desired_width(f32::INFINITY)
                            .show(ui);

                        if tab.content != prev_content {
                            tab.is_dirty = true;
                        }

                        // Update cursor line/col (char-safe without panicking on UTF-8 boundaries)
                        if let Some(cursor_range) = output.cursor_range {
                            let idx = cursor_range.primary.ccursor.index;
                            let mut line = 1usize;
                            let mut col = 1usize;
                            for ch in tab.content.chars().take(idx) {
                                if ch == '\n' {
                                    line += 1;
                                    col = 1;
                                } else {
                                    col += 1;
                                }
                            }
                            tab.selected_line = line;
                            tab.cursor_col = col;
                        }
                    });
                });
        });

        action
    }
}

fn highlight_code(code: &str, font_id: FontId) -> LayoutJob {
    let mut job = LayoutJob::default();

    let text_format = |color: Color32| TextFormat {
        font_id: font_id.clone(),
        color,
        ..Default::default()
    };

    let kw_color = MatteBlackTheme::SYNTAX_KEYWORD;
    let type_color = MatteBlackTheme::SYNTAX_TYPE;
    let string_color = MatteBlackTheme::SYNTAX_STRING;
    let comment_color = MatteBlackTheme::SYNTAX_COMMENT;
    let number_color = MatteBlackTheme::SYNTAX_NUMBER;
    let default_color = MatteBlackTheme::TEXT_1;

    for line in code.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
            job.append(line, 0.0, text_format(comment_color));
            job.append("\n", 0.0, text_format(default_color));
            continue;
        }

        let words = line.split_inclusive(|c: char| !c.is_alphanumeric() && c != '_');
        for word in words {
            let clean = word.trim_end_matches(|c: char| !c.is_alphanumeric() && c != '_');
            let trailing = &word[clean.len()..];

            let is_keyword = matches!(
                clean,
                "fn" | "let"
                    | "mut"
                    | "pub"
                    | "struct"
                    | "enum"
                    | "impl"
                    | "use"
                    | "mod"
                    | "if"
                    | "else"
                    | "match"
                    | "loop"
                    | "while"
                    | "for"
                    | "in"
                    | "return"
                    | "int"
                    | "void"
                    | "char"
                    | "volatile"
                    | "static"
                    | "const"
                    | "uint32_t"
                    | "uint16_t"
                    | "uint8_t"
                    | "int32_t"
                    | "extern"
                    | "auto"
                    | "break"
                    | "continue"
            );

            let is_type = matches!(
                clean,
                "u8" | "u16"
                    | "u32"
                    | "u64"
                    | "usize"
                    | "i8"
                    | "i16"
                    | "i32"
                    | "i64"
                    | "bool"
                    | "String"
                    | "Option"
                    | "Result"
                    | "Vec"
                    | "HAL_StatusTypeDef"
                    | "GPIO_InitTypeDef"
                    | "UART_HandleTypeDef"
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
                let tr_color = if trailing.contains('"') {
                    string_color
                } else {
                    default_color
                };
                job.append(trailing, 0.0, text_format(tr_color));
            }
        }
        job.append("\n", 0.0, text_format(default_color));
    }

    job
}

//! Workbench UI Primitives (Matte Black Design System)
//!
//! Replaces all glassmorphic, rounded-card, and gradient styling with a
//! dense, quiet, professional workbench UI (JetBrains / STM32CubeIDE Dark).
//!
//! - Flat panels with 1px borders (#26262B)
//! - Corner radius <= 2px
//! - Zero blur, zero decorative shapes, zero gradients
//! - High contrast WCAG AA compliant typography

use crate::theme::MatteBlackTheme;
use egui::{
    vec2, Align2, Color32, CornerRadius, FontId, Margin, Response, Sense, Stroke, Ui,
};

pub struct GlassPrimitives;
pub type WorkbenchPrimitives = GlassPrimitives;

impl GlassPrimitives {
    /// Paints the solid matte black base background (#0B0B0C).
    /// Strictly flat: zero circles, zero gradients, zero vignettes.
    pub fn paint_obsidian_background(ui: &mut Ui) {
        let painter = ui.painter();
        let rect = ui.max_rect();
        painter.rect_filled(rect, CornerRadius::ZERO, MatteBlackTheme::BG_0);
    }

    /// Clean workbench panel frame with 1px border and flat background
    pub fn glass_card<R>(ui: &mut Ui, _id_source: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        Self::workbench_panel(ui, MatteBlackTheme::BG_1, MatteBlackTheme::BORDER, 4.0_f32, add_contents)
    }

    /// Clean inner panel frame (e.g. editor, console, input fields)
    pub fn glass_card_inner<R>(ui: &mut Ui, _id_source: &str, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
        Self::workbench_panel(ui, MatteBlackTheme::BG_2, MatteBlackTheme::BORDER, 4.0_f32, add_contents)
    }

    /// Configurable flat workbench panel
    pub fn glass_card_custom<R>(
        ui: &mut Ui,
        _id_source: &str,
        _corner_radius: u8,
        padding: f32,
        _enable_glow: bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::workbench_panel(ui, MatteBlackTheme::BG_1, MatteBlackTheme::BORDER, padding, add_contents)
    }

    fn workbench_panel<R>(
        ui: &mut Ui,
        fill: Color32,
        border_stroke: Color32,
        padding: f32,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        egui::Frame::NONE
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border_stroke))
            .corner_radius(CornerRadius::same(MatteBlackTheme::CORNER_RADIUS))
            .inner_margin(Margin::same(padding as i8))
            .show(ui, |ui| add_contents(ui))
            .inner
    }

    /// Compact, dense workbench pill button
    pub fn glass_pill(ui: &mut Ui, label: &str, is_active: bool) -> Response {
        let text_color = if is_active {
            Color32::WHITE
        } else {
            MatteBlackTheme::TEXT_1
        };

        let bg_fill = if is_active {
            MatteBlackTheme::ACCENT
        } else {
            MatteBlackTheme::BG_3
        };

        let stroke = if is_active {
            Stroke::new(1.0_f32, MatteBlackTheme::ACCENT)
        } else {
            Stroke::new(1.0_f32, MatteBlackTheme::BORDER)
        };

        let font_id = FontId::proportional(12.0_f32);
        let padding = vec2(8.0_f32, 3.0_f32);
        let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, text_color);
        let desired_size = galley.size() + padding * 2.0_f32;
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let final_bg = if response.hovered() && !is_active {
                MatteBlackTheme::BG_4
            } else {
                bg_fill
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(MatteBlackTheme::CORNER_RADIUS),
                final_bg,
                stroke,
                egui::StrokeKind::Outside,
            );

            let text_pos = rect.min + padding;
            ui.painter().galley(text_pos, galley, text_color);
        }

        response
    }

    /// Compact primary workbench button
    pub fn glass_button(ui: &mut Ui, label: &str) -> Response {
        let font_id = FontId::proportional(12.0_f32);
        let padding = vec2(10.0_f32, 4.0_f32);
        let text_color = MatteBlackTheme::TEXT_0;
        let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, text_color);
        let desired_size = galley.size() + padding * 2.0_f32;
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let (bg_fill, border_color) = if response.is_pointer_button_down_on() {
                (MatteBlackTheme::ACCENT, MatteBlackTheme::ACCENT)
            } else if response.hovered() {
                (MatteBlackTheme::BG_4, MatteBlackTheme::BORDER_STRONG)
            } else {
                (MatteBlackTheme::BG_3, MatteBlackTheme::BORDER)
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(MatteBlackTheme::CORNER_RADIUS),
                bg_fill,
                Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Outside,
            );

            let text_pos = rect.min + padding;
            ui.painter().galley(text_pos, galley, text_color);
        }

        response
    }

    /// Compact 24px icon button
    pub fn glass_icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
        let size = vec2(24.0_f32, 24.0_f32);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());

        if ui.is_rect_visible(rect) {
            let (bg_fill, border_color) = if response.is_pointer_button_down_on() {
                (MatteBlackTheme::ACCENT, MatteBlackTheme::ACCENT)
            } else if response.hovered() {
                (MatteBlackTheme::BG_4, MatteBlackTheme::BORDER_STRONG)
            } else {
                (MatteBlackTheme::BG_3, MatteBlackTheme::BORDER)
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(MatteBlackTheme::CORNER_RADIUS),
                bg_fill,
                Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Outside,
            );

            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(12.0_f32),
                MatteBlackTheme::TEXT_0,
            );
        }

        if !tooltip.is_empty() {
            response.on_hover_text(tooltip)
        } else {
            response
        }
    }

    /// Single compact status dot (5px, no large glow)
    pub fn pulsing_status_dot(ui: &mut Ui, is_positive: bool, label: &str) {
        ui.horizontal(|ui| {
            let color = if is_positive {
                MatteBlackTheme::OK
            } else {
                MatteBlackTheme::ERR
            };

            let (rect, _) = ui.allocate_exact_size(vec2(10.0_f32, 12.0_f32), Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.5_f32, color);

            ui.colored_label(MatteBlackTheme::TEXT_1, label);
        });
    }

    /// Compact metric tile
    pub fn glass_stat_tile(ui: &mut Ui, label: &str, value: &str, accent: Option<Color32>) {
        Self::glass_card_inner(ui, "stat_tile", |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(label).color(MatteBlackTheme::TEXT_1).size(11.0_f32));
                ui.label(
                    egui::RichText::new(value)
                        .color(accent.unwrap_or(MatteBlackTheme::TEXT_0))
                        .size(12.0_f32)
                        .strong(),
                );
            });
        });
    }
}

//! Workbench UI Primitives (Adaptive Matte Black & Frosted Glass Design System)
//!
//! Provides dense, quiet, professional workbench UI primitives:
//! - Frosted translucent glass with 1px specular highlight when Glass theme is active
//! - Flat opaque panels with 1px borders when Matte Black or Reduce Transparency is active
//! - Corner radius <= 2px
//! - Strictly high contrast WCAG AA compliant typography (>= 4.5:1 text, >= 3.0:1 UI)
//! - Zero hardcoded colors: all tokens queried dynamically from `Theme`

use crate::theme::Theme;
use egui::{vec2, Align2, Color32, CornerRadius, FontId, Margin, Response, Sense, Stroke, Ui};

pub struct GlassPrimitives;
pub type WorkbenchPrimitives = GlassPrimitives;

impl GlassPrimitives {
    /// Paints the adaptive workbench base background.
    /// In Glass mode: translucent frosted base.
    /// In Matte Black / Solid mode: solid base (#0B0B0C).
    pub fn paint_obsidian_background(ui: &mut Ui) {
        let painter = ui.painter();
        let rect = ui.max_rect();
        painter.rect_filled(rect, CornerRadius::ZERO, Theme::window_bg());
    }

    /// Clean workbench panel frame with 1px border, dynamic glass translucency, and top specular sheen
    pub fn glass_card<R>(
        ui: &mut Ui,
        _id_source: &str,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::workbench_panel(
            ui,
            Theme::panel_bg(),
            Theme::border(),
            4.0_f32,
            add_contents,
        )
    }

    /// Clean inner sunken panel frame (e.g. editor, console, input fields)
    pub fn glass_card_inner<R>(
        ui: &mut Ui,
        _id_source: &str,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::workbench_panel(
            ui,
            Theme::sunken_bg(),
            Theme::border(),
            4.0_f32,
            add_contents,
        )
    }

    /// Configurable workbench panel
    pub fn glass_card_custom<R>(
        ui: &mut Ui,
        _id_source: &str,
        _corner_radius: u8,
        padding: f32,
        _enable_glow: bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::workbench_panel(
            ui,
            Theme::panel_bg(),
            Theme::border(),
            padding,
            add_contents,
        )
    }

    fn workbench_panel<R>(
        ui: &mut Ui,
        fill: Color32,
        border_stroke: Color32,
        padding: f32,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let res = egui::Frame::NONE
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border_stroke))
            .corner_radius(CornerRadius::same(Theme::CORNER_RADIUS))
            .inner_margin(Margin::same(padding as i8))
            .show(ui, |ui| add_contents(ui));

        // Glass highlight: 1px specular line along the top edge of panels
        let highlight = Theme::highlight();
        if highlight != Color32::TRANSPARENT {
            let r = res.response.rect;
            if r.width() > 4.0 && r.height() > 4.0 {
                let p1 = egui::pos2(r.left() + 2.0, r.top() + 0.5);
                let p2 = egui::pos2(r.right() - 2.0, r.top() + 0.5);
                ui.painter()
                    .line_segment([p1, p2], Stroke::new(1.0_f32, highlight));
            }
        }

        res.inner
    }

    /// Compact, dense workbench pill button with high contrast and 2px accessibility indicator
    pub fn glass_pill(ui: &mut Ui, label: &str, is_active: bool) -> Response {
        let text_color = if is_active {
            Theme::selection_fg()
        } else {
            Theme::text_secondary()
        };

        let bg_fill = if is_active {
            Theme::selection_bg()
        } else {
            Theme::tab_inactive_bg()
        };

        let stroke = if is_active {
            Stroke::new(1.0_f32, Theme::accent())
        } else {
            Stroke::new(1.0_f32, Theme::border())
        };

        let font_id = FontId::proportional(12.0_f32);
        let padding = vec2(8.0_f32, 3.0_f32);
        let galley = ui
            .painter()
            .layout_no_wrap(label.to_string(), font_id.clone(), text_color);
        let desired_size = galley.size() + padding * 2.0_f32;
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let (final_bg, final_text) = if response.hovered() && !is_active {
                (Theme::tab_hover_bg(), Theme::text_primary())
            } else {
                (bg_fill, text_color)
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(Theme::CORNER_RADIUS),
                final_bg,
                stroke,
                egui::StrokeKind::Outside,
            );

            // 1px specular highlight on top edge in Glass mode
            let highlight = Theme::highlight();
            if highlight != Color32::TRANSPARENT && !is_active {
                let p1 = egui::pos2(rect.left() + 1.0, rect.top() + 0.5);
                let p2 = egui::pos2(rect.right() - 1.0, rect.top() + 0.5);
                ui.painter()
                    .line_segment([p1, p2], Stroke::new(1.0_f32, highlight));
            }

            // 2px accent indicator bar for active selection (colorblind accessible)
            if is_active {
                let indicator = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x + 2.0, rect.max.y - 2.0),
                    egui::pos2(rect.max.x - 2.0, rect.max.y),
                );
                ui.painter()
                    .rect_filled(indicator, CornerRadius::same(1), Theme::accent());
            }

            let text_pos = rect.min + padding;
            if final_text != text_color {
                let hovered_galley =
                    ui.painter()
                        .layout_no_wrap(label.to_string(), font_id, final_text);
                ui.painter().galley(text_pos, hovered_galley, final_text);
            } else {
                ui.painter().galley(text_pos, galley, text_color);
            }
        }

        response
    }

    /// Compact primary workbench button
    pub fn glass_button(ui: &mut Ui, label: &str) -> Response {
        let font_id = FontId::proportional(12.0_f32);
        let desired_size = vec2(70.0_f32, 22.0_f32);
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let (bg_fill, border_color, text_color) = if response.is_pointer_button_down_on() {
                (Theme::accent(), Theme::accent(), Theme::on_accent())
            } else if response.hovered() {
                (
                    Theme::overlay_bg(),
                    Theme::border_strong(),
                    Theme::text_primary(),
                )
            } else {
                (
                    Theme::button_secondary_bg(),
                    Theme::border(),
                    Theme::text_secondary(),
                )
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(Theme::CORNER_RADIUS),
                bg_fill,
                Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Outside,
            );

            let highlight = Theme::highlight();
            if highlight != Color32::TRANSPARENT && !response.is_pointer_button_down_on() {
                let p1 = egui::pos2(rect.left() + 1.0, rect.top() + 0.5);
                let p2 = egui::pos2(rect.right() - 1.0, rect.top() + 0.5);
                ui.painter()
                    .line_segment([p1, p2], Stroke::new(1.0_f32, highlight));
            }

            let galley =
                ui.painter()
                    .layout_no_wrap(label.to_string(), font_id.clone(), text_color);
            let text_pos = egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.center().y - galley.size().y / 2.0,
            );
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
                (Theme::accent(), Theme::accent())
            } else if response.hovered() {
                (Theme::overlay_bg(), Theme::border_strong())
            } else {
                (Theme::button_secondary_bg(), Theme::border())
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(Theme::CORNER_RADIUS),
                bg_fill,
                Stroke::new(1.0_f32, border_color),
                egui::StrokeKind::Outside,
            );

            let highlight = Theme::highlight();
            if highlight != Color32::TRANSPARENT && !response.is_pointer_button_down_on() {
                let p1 = egui::pos2(rect.left() + 1.0, rect.top() + 0.5);
                let p2 = egui::pos2(rect.right() - 1.0, rect.top() + 0.5);
                ui.painter()
                    .line_segment([p1, p2], Stroke::new(1.0_f32, highlight));
            }

            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(12.0_f32),
                Theme::text_primary(),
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
                Theme::ok()
            } else {
                Theme::err()
            };

            let (rect, _) = ui.allocate_exact_size(vec2(10.0_f32, 12.0_f32), Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.5_f32, color);

            ui.colored_label(Theme::text_secondary(), label);
        });
    }

    /// Compact metric tile
    pub fn glass_stat_tile(ui: &mut Ui, label: &str, value: &str, accent: Option<Color32>) {
        Self::glass_card_inner(ui, "stat_tile", |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(label)
                        .color(Theme::text_secondary())
                        .size(11.0_f32),
                );
                ui.label(
                    egui::RichText::new(value)
                        .color(accent.unwrap_or(Theme::text_primary()))
                        .size(12.0_f32)
                        .strong(),
                );
            });
        });
    }
}

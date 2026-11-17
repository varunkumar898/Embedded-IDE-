//! Reusable Obsidian Glass Primitives
//!
//! Provides the core design components:
//! - `glass_card`: Floating translucent container with top highlight, glass border, and shadow
//! - `glass_pill`: Pill chips with glass-3 fill and pill radius
//! - `glass_button`: Primary button with glass-3 fill and hover accent glow
//! - `glass_icon_button`: Circular 36-40px button in glass-2
//! - `glass_search_input`: Input field with glass-3 fill and focus accent glow ring
//! - `glass_stat_tile`: Metrics card with muted label and bold tabular value
//! - `paint_obsidian_background`: Root canvas painting the radial gradient & vignette

use crate::theme::ObsidianTokens;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Margin, Rect, Response, Sense,
    Stroke, Ui,
};

pub struct GlassPrimitives;

impl GlassPrimitives {
    /// Paints the Obsidian Glass root background:
    /// Radial gradient from #121816 (top-center) to #07090A (base) and #040505 (deep vignette).
    pub fn paint_obsidian_background(ui: &mut Ui) {
        let painter = ui.painter();
        let rect = ui.max_rect();

        // 1. Base Dark Ground (#07090A)
        painter.rect_filled(rect, CornerRadius::ZERO, ObsidianTokens::BG_BASE);

        // 2. Soft Ambient Radial Light (#121816 at 50% 30%)
        let center = pos2(rect.center().x, rect.min.y + rect.height() * 0.30);
        let max_dim = rect.width().max(rect.height());

        // Multi-ring soft dissipation for buttery gradient without banding
        let rings = [
            (max_dim * 0.15, Color32::from_rgba_premultiplied(18, 24, 22, 60)),
            (max_dim * 0.30, Color32::from_rgba_premultiplied(14, 18, 16, 40)),
            (max_dim * 0.50, Color32::from_rgba_premultiplied(9, 12, 11, 25)),
            (max_dim * 0.75, Color32::from_rgba_premultiplied(5, 7, 6, 15)),
        ];

        for (radius, color) in rings {
            painter.circle_filled(center, radius, color);
        }

        // 3. Vignette (Darkened edges)
        let vignette_color = Color32::from_rgba_premultiplied(0, 0, 0, 80);
        let edge_thickness = 40.0;
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), edge_thickness)),
            CornerRadius::ZERO,
            vignette_color,
        );
        painter.rect_filled(
            Rect::from_min_size(pos2(rect.min.x, rect.max.y - edge_thickness), vec2(rect.width(), edge_thickness)),
            CornerRadius::ZERO,
            vignette_color,
        );
    }

    /// Renders a floating Glass Card container
    pub fn glass_card<R>(
        ui: &mut Ui,
        id_source: impl std::hash::Hash,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::glass_card_custom(ui, id_source, ObsidianTokens::R_CARD, 16.0, false, add_contents)
    }

    /// Renders an inner / secondary Glass Card (radius 18px)
    pub fn glass_card_inner<R>(
        ui: &mut Ui,
        id_source: impl std::hash::Hash,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        Self::glass_card_custom(ui, id_source, ObsidianTokens::R_INNER, 12.0, false, add_contents)
    }

    /// Custom Glass Card builder with hover lift effect, inset highlight, and fallback layering
    pub fn glass_card_custom<R>(
        ui: &mut Ui,
        _id_source: impl std::hash::Hash,
        corner_radius: u8,
        padding: f32,
        interactive: bool,
        add_contents: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let rounding = CornerRadius::same(corner_radius);

        let frame = egui::Frame::new()
            .fill(ObsidianTokens::BG_FALLBACK) // Fallback solid layer to ensure text contrast >= 4.5:1
            .stroke(ObsidianTokens::stroke_glass())
            .corner_radius(rounding)
            .inner_margin(Margin::same(padding as i8))
            .shadow(ObsidianTokens::shadow_glass());

        let response = frame.show(ui, |ui| {
            // Overlay translucent glass layer
            let rect = ui.max_rect();
            let is_hovered = interactive && ui.rect_contains_pointer(rect);
            let fill = if is_hovered {
                ObsidianTokens::GLASS_2
            } else {
                ObsidianTokens::GLASS_1
            };

            ui.painter().rect_filled(rect, rounding, fill);

            // Inset top-edge highlight: 1px light reflection line
            let top_line_y = rect.min.y + 0.5;
            let inset_x = (corner_radius as f32) * 0.4;
            if rect.width() > inset_x * 2.0 {
                ui.painter().line_segment(
                    [
                        pos2(rect.min.x + inset_x, top_line_y),
                        pos2(rect.max.x - inset_x, top_line_y),
                    ],
                    Stroke::new(1.0_f32, ObsidianTokens::BORDER_TOP_HIGHLIGHT),
                );
            }

            add_contents(ui)
        });

        response.inner
    }

    /// Renders a Pill / Chip (height 28-32px, radius 999px, border-glass)
    pub fn glass_pill(ui: &mut Ui, text: &str, is_active: bool) -> Response {
        let font_id = FontId::proportional(12.0);
        let padding = vec2(12.0, 5.0);
        let text_size = ui.painter().layout_no_wrap(text.to_string(), font_id.clone(), Color32::WHITE).size();
        let desired_size = text_size + padding * 2.0;
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let is_hovered = response.hovered();
            let (fill, text_color, stroke) = if is_active {
                (
                    ObsidianTokens::ACCENT_SOFT,
                    ObsidianTokens::ACCENT,
                    Stroke::new(1.0_f32, ObsidianTokens::ACCENT),
                )
            } else if is_hovered {
                (
                    ObsidianTokens::GLASS_2,
                    ObsidianTokens::TEXT_1,
                    ObsidianTokens::stroke_glass(),
                )
            } else {
                (
                    ObsidianTokens::GLASS_3,
                    ObsidianTokens::TEXT_2,
                    ObsidianTokens::stroke_glass(),
                )
            };

            let rounding = CornerRadius::same(ObsidianTokens::R_PILL);
            ui.painter().rect_filled(rect, rounding, fill);
            ui.painter().rect_stroke(rect, rounding, stroke, egui::StrokeKind::Inside);

            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                font_id,
                text_color,
            );
        }

        response
    }

    /// Renders a Primary Glass Button (Glass-3 fill + border + faint accent glow on hover)
    pub fn glass_button(ui: &mut Ui, label: &str) -> Response {
        let font_id = FontId::proportional(14.0);
        let padding = vec2(16.0, 8.0);
        let text_size = ui.painter().layout_no_wrap(label.to_string(), font_id.clone(), Color32::WHITE).size();
        let desired_size = text_size + padding * 2.0;
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());

        if ui.is_rect_visible(rect) {
            let is_hovered = response.hovered();
            let is_active = response.is_pointer_button_down_on();

            let (fill, stroke) = if is_active {
                (ObsidianTokens::GLASS_3, Stroke::new(1.0_f32, ObsidianTokens::ACCENT))
            } else if is_hovered {
                (ObsidianTokens::GLASS_2, Stroke::new(1.0_f32, ObsidianTokens::ACCENT_GLOW))
            } else {
                (ObsidianTokens::GLASS_3, ObsidianTokens::stroke_glass())
            };

            let rounding = CornerRadius::same(ObsidianTokens::R_INNER);

            // Subtle translateY on hover
            let draw_rect = if is_hovered && !is_active {
                rect.translate(vec2(0.0, -1.5))
            } else {
                rect
            };

            ui.painter().rect_filled(draw_rect, rounding, fill);
            ui.painter().rect_stroke(draw_rect, rounding, stroke, egui::StrokeKind::Inside);

            // Inset top highlight
            ui.painter().line_segment(
                [
                    pos2(draw_rect.min.x + 6.0, draw_rect.min.y + 0.5),
                    pos2(draw_rect.max.x - 6.0, draw_rect.min.y + 0.5),
                ],
                Stroke::new(1.0_f32, ObsidianTokens::BORDER_TOP_HIGHLIGHT),
            );

            let text_color = if is_hovered {
                ObsidianTokens::TEXT_1
            } else {
                ObsidianTokens::TEXT_2
            };

            ui.painter().text(
                draw_rect.center(),
                Align2::CENTER_CENTER,
                label,
                font_id,
                text_color,
            );
        }

        response
    }

    /// Renders a 36-40px circular Icon Button
    pub fn glass_icon_button(ui: &mut Ui, icon: &str, tooltip: &str) -> Response {
        let size = vec2(36.0, 36.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());

        if ui.is_rect_visible(rect) {
            let is_hovered = response.hovered();
            let is_active = response.is_pointer_button_down_on();

            let fill = if is_active {
                ObsidianTokens::GLASS_3
            } else if is_hovered {
                ObsidianTokens::GLASS_2
            } else {
                ObsidianTokens::GLASS_1
            };

            let stroke = if is_hovered {
                Stroke::new(1.0_f32, ObsidianTokens::ACCENT_GLOW)
            } else {
                ObsidianTokens::stroke_glass()
            };

            let radius = rect.width() / 2.0;
            let center = rect.center();

            ui.painter().circle_filled(center, radius, fill);
            ui.painter().circle_stroke(center, radius, stroke);

            // Top rim highlight arc
            ui.painter().line_segment(
                [
                    pos2(center.x - radius * 0.6, center.y - radius * 0.7),
                    pos2(center.x + radius * 0.6, center.y - radius * 0.7),
                ],
                Stroke::new(1.0_f32, ObsidianTokens::BORDER_TOP_HIGHLIGHT),
            );

            let text_color = if is_hovered {
                ObsidianTokens::TEXT_1
            } else {
                ObsidianTokens::TEXT_2
            };

            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                icon,
                FontId::proportional(15.0),
                text_color,
            );
        }

        response.on_hover_text(tooltip)
    }

    /// Renders a Glass Stat Tile (Label in text-3, Value in text-1, tabular nums)
    pub fn glass_stat_tile(
        ui: &mut Ui,
        label: &str,
        value: &str,
        accent_hint: Option<Color32>,
    ) {
        Self::glass_card_inner(ui, ("stat", label), |ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    if let Some(color) = accent_hint {
                        ui.painter().circle_filled(
                            pos2(ui.cursor().min.x + 4.0, ui.cursor().min.y + 7.0),
                            3.5,
                            color,
                        );
                        ui.add_space(10.0);
                    }
                    ui.colored_label(ObsidianTokens::TEXT_3, label);
                });
                ui.add_space(2.0);
                ui.colored_label(ObsidianTokens::TEXT_1, value);
            });
        });
    }

    /// Renders a pulsing accent status dot
    pub fn pulsing_status_dot(ui: &mut Ui, is_positive: bool, label: &str) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            let center = rect.center();
            let base_color = if is_positive {
                ObsidianTokens::ACCENT
            } else {
                Color32::from_rgb(255, 120, 120)
            };

            // Soft outer glow ring
            let glow_color = if is_positive {
                ObsidianTokens::ACCENT_GLOW
            } else {
                Color32::from_rgba_premultiplied(100, 40, 40, 80)
            };
            ui.painter().circle_filled(center, 7.0, glow_color);
            ui.painter().circle_filled(center, 3.5, base_color);

            ui.colored_label(
                if is_positive {
                    ObsidianTokens::TEXT_1
                } else {
                    ObsidianTokens::TEXT_3
                },
                label,
            );
        });
    }
}

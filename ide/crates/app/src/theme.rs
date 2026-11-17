//! Obsidian Glass Design Tokens & egui Theme Configuration
//!
//! Theme Name: "Obsidian Glass"
//! Mood: Calm, premium, futuristic, quiet. Dark, translucent, softly lit.
//! Near-monochrome with emerald/mint green accent (#4ADE80).

use egui::{Color32, Stroke};

pub struct ObsidianTokens;

impl ObsidianTokens {
    // ------------------------------------------------------------------------
    // Background Tokens
    // ------------------------------------------------------------------------
    /// Near-black, slight green-gray tint: #07090A
    pub const BG_BASE: Color32 = Color32::from_rgb(0x07, 0x09, 0x0A);
    /// Radial gradient center tint: #121816
    pub const BG_GRADIENT_CENTER: Color32 = Color32::from_rgb(0x12, 0x18, 0x16);
    /// Radial gradient edge tint: #040505
    pub const BG_GRADIENT_EDGE: Color32 = Color32::from_rgb(0x04, 0x05, 0x05);
    /// Solid fallback underlay for non-composite / low-spec devices: rgba(20, 24, 22, 0.92)
    pub const BG_FALLBACK: Color32 = Color32::from_rgba_premultiplied(20, 24, 22, 235);

    // ------------------------------------------------------------------------
    // Glass Surface Fills & Insets
    // ------------------------------------------------------------------------
    /// Default card: rgba(255, 255, 255, 0.045)
    pub const GLASS_1: Color32 = Color32::from_rgba_premultiplied(11, 11, 11, 11);
    /// Raised / hover / selected: rgba(255, 255, 255, 0.075)
    pub const GLASS_2: Color32 = Color32::from_rgba_premultiplied(19, 19, 19, 19);
    /// Pills, chips, inputs: rgba(255, 255, 255, 0.11)
    pub const GLASS_3: Color32 = Color32::from_rgba_premultiplied(28, 28, 28, 28);

    /// Glass border: 1px solid rgba(255, 255, 255, 0.08)
    pub const BORDER_GLASS: Color32 = Color32::from_rgba_premultiplied(20, 20, 20, 20);
    /// Top-edge highlight: inset 0 1px 0 rgba(255, 255, 255, 0.12)
    pub const BORDER_TOP_HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(31, 31, 31, 31);
    /// Focused input border: rgba(255, 255, 255, 0.25)
    pub const BORDER_FOCUS: Color32 = Color32::from_rgba_premultiplied(64, 64, 64, 64);

    // ------------------------------------------------------------------------
    // Text Hierarchy (Size + Opacity, never extra colors)
    // ------------------------------------------------------------------------
    /// Headings, key values: rgba(255, 255, 255, 0.92)
    pub const TEXT_1: Color32 = Color32::from_rgba_premultiplied(235, 235, 235, 235);
    /// Body, labels: rgba(255, 255, 255, 0.60)
    pub const TEXT_2: Color32 = Color32::from_rgba_premultiplied(153, 153, 153, 153);
    /// Metadata, placeholders: rgba(255, 255, 255, 0.38)
    pub const TEXT_3: Color32 = Color32::from_rgba_premultiplied(97, 97, 97, 97);

    // ------------------------------------------------------------------------
    // Accent Tokens (Emerald Green #4ADE80, used sparingly)
    // ------------------------------------------------------------------------
    /// Primary accent: #4ADE80
    pub const ACCENT: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);
    /// Soft accent tint: rgba(74, 222, 128, 0.14)
    pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(10, 31, 18, 36);
    /// Soft accent glow: rgba(74, 222, 128, 0.35)
    pub const ACCENT_GLOW: Color32 = Color32::from_rgba_premultiplied(26, 78, 45, 89);
    /// Secondary pin glow: rgba(96, 165, 250, 0.35)
    pub const INFO_GLOW: Color32 = Color32::from_rgba_premultiplied(34, 58, 88, 89);

    // ------------------------------------------------------------------------
    // Radii (Card = 26px, Inner = 18px, Pill = 255 (max u8))
    // ------------------------------------------------------------------------
    pub const R_CARD: u8 = 26;
    pub const R_INNER: u8 = 18;
    pub const R_PILL: u8 = 255;
    pub const R_ICON: f32 = 18.0;

    // ------------------------------------------------------------------------
    // Spacing
    // ------------------------------------------------------------------------
    pub const SPACE_4: f32 = 4.0;
    pub const SPACE_8: f32 = 8.0;
    pub const SPACE_12: f32 = 12.0;
    pub const SPACE_16: f32 = 16.0;
    pub const SPACE_20: f32 = 20.0;
    pub const SPACE_24: f32 = 24.0;
    pub const SPACE_32: f32 = 32.0;
    pub const PANEL_GAP: f32 = 16.0;

    pub fn stroke_glass() -> Stroke {
        Stroke::new(1.0_f32, Self::BORDER_GLASS)
    }

    pub fn stroke_focus() -> Stroke {
        Stroke::new(1.0_f32, Self::BORDER_FOCUS)
    }

    pub fn stroke_accent() -> Stroke {
        Stroke::new(1.0_f32, Self::ACCENT)
    }

    pub fn corner_radius_card() -> egui::CornerRadius {
        egui::CornerRadius::same(Self::R_CARD)
    }

    pub fn corner_radius_inner() -> egui::CornerRadius {
        egui::CornerRadius::same(Self::R_INNER)
    }

    pub fn corner_radius_pill() -> egui::CornerRadius {
        egui::CornerRadius::same(Self::R_PILL)
    }

    pub fn shadow_glass() -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: [0, 10],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_premultiplied(0, 0, 0, 115),
        }
    }

    /// Applies the Obsidian Glass theme to an egui context
    pub fn apply(ctx: &egui::Context) {
        let mut visuals = egui::Visuals::dark();

        visuals.override_text_color = Some(Self::TEXT_1);
        visuals.panel_fill = Color32::TRANSPARENT; // Let liquid background shine through
        visuals.window_fill = Self::BG_FALLBACK;
        visuals.window_stroke = Self::stroke_glass();
        visuals.window_corner_radius = Self::corner_radius_card();
        visuals.window_shadow = Self::shadow_glass();
        visuals.popup_shadow = Self::shadow_glass();

        visuals.widgets.noninteractive.bg_fill = Self::GLASS_1;
        visuals.widgets.noninteractive.weak_bg_fill = Self::GLASS_1;
        visuals.widgets.noninteractive.bg_stroke = Self::stroke_glass();
        visuals.widgets.noninteractive.corner_radius = Self::corner_radius_inner();
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_2);

        visuals.widgets.inactive.bg_fill = Self::GLASS_2;
        visuals.widgets.inactive.weak_bg_fill = Self::GLASS_1;
        visuals.widgets.inactive.bg_stroke = Self::stroke_glass();
        visuals.widgets.inactive.corner_radius = Self::corner_radius_inner();
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_1);

        visuals.widgets.hovered.bg_fill = Self::GLASS_2;
        visuals.widgets.hovered.weak_bg_fill = Self::GLASS_2;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Self::ACCENT_GLOW);
        visuals.widgets.hovered.corner_radius = Self::corner_radius_inner();
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_1);

        visuals.widgets.active.bg_fill = Self::GLASS_3;
        visuals.widgets.active.weak_bg_fill = Self::GLASS_3;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Self::ACCENT);
        visuals.widgets.active.corner_radius = Self::corner_radius_inner();
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Self::ACCENT);

        visuals.widgets.open = visuals.widgets.active;
        visuals.selection.bg_fill = Self::ACCENT_SOFT;
        visuals.selection.stroke = Stroke::new(1.0_f32, Self::ACCENT);
        visuals.extreme_bg_color = Self::GLASS_1;
        visuals.code_bg_color = Self::GLASS_1;
        visuals.faint_bg_color = Self::GLASS_1;

        let mut style = (*ctx.style()).clone();
        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);

        ctx.set_style(style);
    }
}

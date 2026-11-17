//! Matte Black Workbench Design Tokens & egui Theme Configuration
//!
//! Style: Dense, quiet, professional IDE workbench (JetBrains / VS Code / STM32CubeIDE Dark).
//! Zero blur, zero decorative shapes, zero gradients. Strict 1px borders and high contrast.

use egui::{Color32, CornerRadius, Stroke, Visuals};
use egui_dock::Style as DockStyle;

pub struct MatteBlackTheme;
pub type ObsidianTokens = MatteBlackTheme;

impl MatteBlackTheme {
    // ------------------------------------------------------------------------
    // Core Matte Black Palette
    // ------------------------------------------------------------------------
    /// Window background / deepest base: #0B0B0C
    pub const BG_0: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
    /// Panel background: #101012
    pub const BG_1: Color32 = Color32::from_rgb(0x10, 0x10, 0x12);
    /// Editor, inputs, text areas: #151518
    pub const BG_2: Color32 = Color32::from_rgb(0x15, 0x15, 0x18);
    /// Inactive tabs, hover rows: #1B1B1F
    pub const BG_3: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1F);
    /// Selected rows, active tabs, header bar: #232328
    pub const BG_4: Color32 = Color32::from_rgb(0x23, 0x23, 0x28);

    // Compatibility aliases
    pub const BG_BASE: Color32 = Self::BG_0;
    pub const GLASS_1: Color32 = Self::BG_1;
    pub const GLASS_2: Color32 = Self::BG_3;
    pub const GLASS_3: Color32 = Self::BG_2;
    pub const BORDER_GLASS: Color32 = Self::BORDER;
    pub const BORDER_FOCUS: Color32 = Self::BORDER_STRONG;

    // ------------------------------------------------------------------------
    // Borders
    // ------------------------------------------------------------------------
    /// Standard subtle 1px divider: #26262B
    pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x2B);
    pub const BORDER_SUBTLE: Color32 = Self::BORDER;
    /// Stronger border for active frames and inputs: #34343B
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x34, 0x34, 0x3B);

    // ------------------------------------------------------------------------
    // Text Hierarchy (High Contrast, WCAG AA >= 4.5:1)
    // ------------------------------------------------------------------------
    /// Primary text: #E6E6EA
    pub const TEXT_0: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xEA);
    /// Secondary text (labels, metadata): #A8A8B0
    pub const TEXT_1: Color32 = Color32::from_rgb(0xA8, 0xA8, 0xB0);
    /// Disabled hints and placeholders: #6F6F78
    pub const TEXT_2: Color32 = Color32::from_rgb(0x6F, 0x6F, 0x78);

    // Compatibility text aliases
    pub const TEXT_1_COLOR: Color32 = Self::TEXT_0;
    pub const TEXT_2_COLOR: Color32 = Self::TEXT_1;
    pub const TEXT_3: Color32 = Self::TEXT_2;

    // ------------------------------------------------------------------------
    // Accent Tokens (Professional Blue, Single Accent)
    // ------------------------------------------------------------------------
    /// Single accent: #4C8DFF
    pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xFF);
    /// Soft accent for selection backgrounds: #4C8DFF22
    pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(0x4C, 0x8D, 0xFF, 0x22);
    pub const ACCENT_GLOW: Color32 = Self::ACCENT_SOFT;

    // ------------------------------------------------------------------------
    // Status Indicators
    // ------------------------------------------------------------------------
    pub const OK: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
    pub const WARN: Color32 = Color32::from_rgb(0xD2, 0x99, 0x22);
    pub const ERR: Color32 = Color32::from_rgb(0xF8, 0xF1, 0x49);
    pub const INFO: Color32 = Color32::from_rgb(0x58, 0xA6, 0xFF);

    pub const BREAKPOINT: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
    pub const PC_LINE: Color32 = Color32::from_rgba_premultiplied(0xD2, 0x99, 0x22, 0x33);

    // ------------------------------------------------------------------------
    // Geometry & Compact Spacing
    // ------------------------------------------------------------------------
    pub const CORNER_RADIUS: u8 = 2; // Clean, dense, <= 4px
    pub const R_CARD: u8 = 2;
    pub const R_INNER: u8 = 2;
    pub const R_PILL: u8 = 2;

    pub const ROW_HEIGHT: f32 = 24.0_f32;
    pub const TOOLBAR_HEIGHT: f32 = 36.0_f32;
    pub const STATUS_BAR_HEIGHT: f32 = 24.0_f32;
    pub const MENU_BAR_HEIGHT: f32 = 24.0_f32;
    pub const PANEL_GAP: f32 = 6.0_f32;

    // Spacing constants
    pub const SPACE_4: f32 = 4.0_f32;
    pub const SPACE_8: f32 = 8.0_f32;
    pub const SPACE_12: f32 = 12.0_f32;
    pub const SPACE_16: f32 = 16.0_f32;

    // Helper strokes
    pub fn stroke_glass() -> Stroke {
        Stroke::new(1.0_f32, Self::BORDER)
    }

    pub fn stroke_top_highlight() -> Stroke {
        Stroke::new(1.0_f32, Self::BORDER_STRONG)
    }

    pub fn stroke_accent() -> Stroke {
        Stroke::new(1.0_f32, Self::ACCENT)
    }

    pub fn stroke_focus() -> Stroke {
        Stroke::new(1.0_f32, Self::ACCENT)
    }

    /// Configures global `egui::Visuals` for the Matte Black design system
    pub fn apply(ctx: &egui::Context) {
        let mut visuals = Visuals::dark();

        visuals.override_text_color = Some(Self::TEXT_0);
        visuals.panel_fill = Self::BG_1;
        visuals.window_fill = Self::BG_0;
        visuals.faint_bg_color = Self::BG_2;
        visuals.extreme_bg_color = Self::BG_2;
        visuals.code_bg_color = Self::BG_2;

        visuals.window_stroke = Stroke::new(1.0_f32, Self::BORDER);
        visuals.window_corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Non-interactive widgets
        visuals.widgets.noninteractive.bg_fill = Self::BG_1;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Self::BORDER);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_1);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Inactive widgets (buttons, inputs idle)
        visuals.widgets.inactive.bg_fill = Self::BG_3;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Self::BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_0);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Hovered widgets
        visuals.widgets.hovered.bg_fill = Self::BG_4;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Self::BORDER_STRONG);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_0);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Active / Pressed widgets
        visuals.widgets.active.bg_fill = Self::ACCENT;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Self::ACCENT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
        visuals.widgets.active.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Open widgets (e.g. combo box open)
        visuals.widgets.open.bg_fill = Self::BG_4;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, Self::BORDER_STRONG);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_0);
        visuals.widgets.open.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        visuals.selection.bg_fill = Self::ACCENT;
        visuals.selection.stroke = Stroke::new(1.0_f32, Self::ACCENT);

        ctx.set_visuals(visuals);
    }

    /// Builds the dock style for `egui_dock` matching Matte Black
    pub fn dock_style(ctx: &egui::Context) -> DockStyle {
        let mut style = DockStyle::from_egui(ctx.style().as_ref());

        style.main_surface_border_stroke = Stroke::new(1.0_f32, Self::BORDER);
        style.main_surface_border_rounding = CornerRadius::same(Self::CORNER_RADIUS);

        style.separator.width = 2.0_f32;
        style.separator.color_idle = Self::BORDER;
        style.separator.color_hovered = Self::BORDER_STRONG;
        style.separator.color_dragged = Self::ACCENT;

        // Tab bar container
        style.tab_bar.bg_fill = Self::BG_0;
        style.tab_bar.height = 26.0_f32;

        // Tab item styling
        style.tab.active.bg_fill = Self::BG_1;
        style.tab.active.text_color = Self::TEXT_0;
        style.tab.active.outline_color = Self::ACCENT;
        style.tab.active.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.inactive.bg_fill = Self::BG_0;
        style.tab.inactive.text_color = Self::TEXT_1;
        style.tab.inactive.outline_color = Color32::TRANSPARENT;
        style.tab.inactive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.focused.bg_fill = Self::BG_1;
        style.tab.focused.text_color = Self::TEXT_0;
        style.tab.focused.outline_color = Self::ACCENT;
        style.tab.focused.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.hovered.bg_fill = Self::BG_3;
        style.tab.hovered.text_color = Self::TEXT_0;
        style.tab.hovered.outline_color = Self::BORDER_STRONG;
        style.tab.hovered.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style
    }
}

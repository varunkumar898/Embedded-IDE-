//! Matte Black Workbench Design Tokens & egui Theme Configuration
//!
//! Style: Dense, quiet, professional IDE workbench (JetBrains / VS Code / STM32CubeIDE Dark).
//! Zero blur, zero decorative shapes, zero gradients. Strict 1px borders and high contrast.
//!
//! All colors and contrast pairings strictly satisfy WCAG 2.1 AA standards:
//! - Normal text: >= 4.5:1
//! - Large text & UI graphical components: >= 3.0:1

use egui::{Color32, CornerRadius, Stroke, Visuals};
use egui_dock::Style as DockStyle;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

pub struct MatteBlackTheme;
pub type ObsidianTokens = MatteBlackTheme;

impl MatteBlackTheme {
    // ------------------------------------------------------------------------
    // 1. Surface Roles
    // ------------------------------------------------------------------------
    /// Window background / deepest base: #0B0B0C
    pub const BG_0: Color32 = Color32::from_rgb(0x0B, 0x0B, 0x0C);
    pub const SURFACE_BASE: Color32 = Self::BG_0;

    /// Panel background: #101012
    pub const BG_1: Color32 = Color32::from_rgb(0x10, 0x10, 0x12);
    pub const SURFACE_PANEL: Color32 = Self::BG_1;

    /// Editor, inputs, text areas (sunken): #151518
    pub const BG_2: Color32 = Color32::from_rgb(0x15, 0x15, 0x18);
    pub const SURFACE_SUNKEN: Color32 = Self::BG_2;

    /// Inactive tabs, hover rows, card frames (raised): #1B1B1F
    pub const BG_3: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1F);
    pub const SURFACE_RAISED: Color32 = Self::BG_3;

    /// Selected rows, active tabs, header bar, popups (overlay): #232328
    pub const BG_4: Color32 = Color32::from_rgb(0x23, 0x23, 0x28);
    pub const SURFACE_OVERLAY: Color32 = Self::BG_4;

    // Compatibility surface aliases
    pub const BG_BASE: Color32 = Self::BG_0;
    pub const GLASS_1: Color32 = Self::BG_1;
    pub const GLASS_2: Color32 = Self::BG_3;
    pub const GLASS_3: Color32 = Self::BG_2;

    // ------------------------------------------------------------------------
    // 2. Borders & Dividers
    // ------------------------------------------------------------------------
    /// Standard subtle 1px divider: #26262B (contrast 1.2:1 against base, purely structural)
    pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x26, 0x2B);
    pub const BORDER_SUBTLE: Color32 = Self::BORDER;
    pub const BORDER_GLASS: Color32 = Self::BORDER;

    /// Stronger border for active frames and inputs: #5E5E6B (>= 3.0:1 on BG_0)
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x5E, 0x5E, 0x6B);
    pub const BORDER_FOCUS: Color32 = Self::BORDER_STRONG;

    // ------------------------------------------------------------------------
    // 3. Text Hierarchy (WCAG AA Compliant >= 4.5:1)
    // ------------------------------------------------------------------------
    /// Primary text: #ECEAE3 (Ivory Gray, WCAG contrast > 14:1 on BG_0/BG_1)
    pub const TEXT_0: Color32 = Color32::from_rgb(0xEC, 0xEA, 0xE3);
    pub const TEXT_PRIMARY: Color32 = Self::TEXT_0;
    pub const TEXT_1_COLOR: Color32 = Self::TEXT_0;

    /// Secondary text (labels, metadata): #B8B5AC (Warm Ivory Gray)
    pub const TEXT_1: Color32 = Color32::from_rgb(0xB8, 0xB5, 0xAC);
    pub const TEXT_SECONDARY: Color32 = Self::TEXT_1;
    pub const TEXT_2_COLOR: Color32 = Self::TEXT_1;

    /// Disabled hints and placeholders: #8E8B82 (Muted Ivory Gray, > 4.5:1 on BG_4)
    pub const TEXT_2: Color32 = Color32::from_rgb(0x8E, 0x8B, 0x82);
    pub const TEXT_DISABLED: Color32 = Self::TEXT_2;
    pub const TEXT_3: Color32 = Self::TEXT_2;

    /// Hyperlink and reference text: #DFDDD4 (Ivory Gray)
    pub const TEXT_LINK: Color32 = Color32::from_rgb(0xDF, 0xDD, 0xD4);

    // ------------------------------------------------------------------------
    // 4. Accent & Selection Tokens (WCAG AA/AAA Compliant - Black/Neutral)
    // ------------------------------------------------------------------------
    /// Primary accent fill: #18181C (near-black)
    pub const ACCENT: Color32 = Color32::from_rgb(0x18, 0x18, 0x1C);
    pub const ACCENT_FILL: Color32 = Self::ACCENT;

    /// High-contrast text on accent fill: #F5F5F7 (WCAG contrast > 16:1 on ACCENT)
    pub const ON_ACCENT: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF7);

    /// Accent text on dark workbench backgrounds: #E6E6EA (WCAG contrast > 14:1 on BG_1)
    pub const ACCENT_TEXT: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xEA);

    /// Selection highlight fill: #26262C (charcoal/near-black)
    pub const SELECTION_BG: Color32 = Color32::from_rgb(0x26, 0x26, 0x2C);

    /// High-contrast text on selection highlight: #FFFFFF (WCAG contrast > 14:1 on SELECTION_BG)
    pub const SELECTION_FG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

    /// Soft accent for borders and highlights (neutral translucent)
    pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(0xE6, 0xE6, 0xEA, 0x22);
    pub const ACCENT_GLOW: Color32 = Self::ACCENT_SOFT;

    // ------------------------------------------------------------------------
    // 5. Focus Tokens
    // ------------------------------------------------------------------------
    /// 2px focus ring: #B0B0B8 (neutral silver, non-blue, visible on dark surfaces)
    pub const FOCUS_RING: Color32 = Color32::from_rgb(0xB0, 0xB0, 0xB8);
    pub const FOCUS_WIDTH: f32 = 2.0_f32;

    // ------------------------------------------------------------------------
    // 6. Status Indicators & Badges (WCAG AA Compliant)
    // ------------------------------------------------------------------------
    /// Success indicator fill: #3FB950
    pub const OK: Color32 = Color32::from_rgb(0x3F, 0xB9, 0x50);
    pub const ON_OK: Color32 = Color32::from_rgb(0x05, 0x0A, 0x14); // 8.1:1 on OK
    pub const OK_TEXT: Color32 = Color32::from_rgb(0x56, 0xD3, 0x64); // 9.8:1 on BG_1

    /// Warning indicator fill: #D29922
    pub const WARN: Color32 = Color32::from_rgb(0xD2, 0x99, 0x22);
    pub const ON_WARN: Color32 = Color32::from_rgb(0x05, 0x0A, 0x14); // 7.1:1 on WARN
    pub const WARN_TEXT: Color32 = Color32::from_rgb(0xE3, 0xB3, 0x41); // 8.4:1 on BG_1

    /// Error indicator fill: #F85149
    pub const ERR: Color32 = Color32::from_rgb(0xF8, 0x51, 0x49);
    pub const ON_ERR: Color32 = Color32::from_rgb(0x05, 0x0A, 0x14); // 5.1:1 on ERR
    pub const ERR_TEXT: Color32 = Color32::from_rgb(0xFF, 0x7B, 0x72); // 6.8:1 on BG_1

    /// Information indicator fill: #2A2A30 (neutral charcoal)
    pub const INFO: Color32 = Color32::from_rgb(0x2A, 0x2A, 0x30);
    pub const ON_INFO: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF7); // > 12:1 on INFO
    pub const INFO_TEXT: Color32 = Color32::from_rgb(0xD4, 0xD4, 0xDC); // > 12:1 on BG_1

    /// Hardware breakpoint & execution markers
    pub const BREAKPOINT: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
    pub const PC_LINE: Color32 = Color32::from_rgba_premultiplied(0xD2, 0x99, 0x22, 0x33);

    /// Status banner backgrounds & borders
    pub const STATUS_ERROR_BG: Color32 = Color32::from_rgb(0x38, 0x16, 0x16);
    pub const STATUS_ERROR_BORDER: Color32 = Color32::from_rgb(0x8C, 0x2E, 0x2E);
    pub const STATUS_ERROR_TEXT: Color32 = Color32::from_rgb(0xFF, 0x7B, 0x72);

    pub const STATUS_WARN_BG: Color32 = Color32::from_rgb(0x33, 0x25, 0x08);
    pub const STATUS_WARN_BORDER: Color32 = Color32::from_rgb(0x7A, 0x58, 0x10);
    pub const STATUS_WARN_TEXT: Color32 = Color32::from_rgb(0xE3, 0xB3, 0x41);

    pub const STATUS_OK_BG: Color32 = Color32::from_rgb(0x0F, 0x2D, 0x18);
    pub const STATUS_OK_BORDER: Color32 = Color32::from_rgb(0x1C, 0x60, 0x30);
    pub const STATUS_OK_TEXT: Color32 = Color32::from_rgb(0x56, 0xD3, 0x64);

    // ------------------------------------------------------------------------
    // 7. Code & Disassembly Syntax Highlighting Tokens (WCAG AA Compliant on BG_2)
    // ------------------------------------------------------------------------
    pub const SYNTAX_KEYWORD: Color32 = Color32::from_rgb(0xC6, 0x78, 0xDD); // 5.34:1 on BG_2
    pub const SYNTAX_TYPE: Color32 = Color32::from_rgb(0x4E, 0xC9, 0xB0); // 8.97:1 on BG_2
    pub const SYNTAX_STRING: Color32 = Color32::from_rgb(0xCE, 0x91, 0x78); // 6.55:1 on BG_2
    pub const SYNTAX_NUMBER: Color32 = Color32::from_rgb(0xB5, 0xCE, 0xA8); // 8.52:1 on BG_2
    pub const SYNTAX_NUM: Color32 = Self::SYNTAX_NUMBER;
    pub const SYNTAX_COMMENT: Color32 = Color32::from_rgb(0x8E, 0x8E, 0x96); // 5.52:1 on BG_2
    pub const SYNTAX_INSTR: Color32 = Color32::from_rgb(0x79, 0xB8, 0xFF); // 8.60:1 on BG_2
    pub const SYNTAX_REG: Color32 = Color32::from_rgb(0x7E, 0xE7, 0x87); // 11.38:1 on BG_2

    // ------------------------------------------------------------------------
    // 8. Oscilloscope & Circuit Simulation Tokens
    // ------------------------------------------------------------------------
    pub const SCOPE_SCREEN_BG: Color32 = Color32::from_rgb(0x06, 0x0E, 0x09);
    pub const SCOPE_BORDER: Color32 = Color32::from_rgb(0x18, 0x36, 0x22);
    pub const SCOPE_GRID: Color32 = Color32::from_rgb(0x12, 0x28, 0x1A);

    // ------------------------------------------------------------------------
    // 8.1 EDA & PCB Design Tokens (Standard Layer Stackup Colors)
    // ------------------------------------------------------------------------
    pub const PCB_SUBSTRATE: Color32 = Color32::from_rgb(0x11, 0x18, 0x14); // FR4 substrate
    pub const PCB_TOP_COPPER: Color32 = Color32::from_rgb(0xCF, 0x48, 0x44); // Red F.Cu
    pub const PCB_INNER_COPPER_1: Color32 = Color32::from_rgb(0xD4, 0xA3, 0x73); // Amber In1.Cu (GND)
    pub const PCB_INNER_COPPER_2: Color32 = Color32::from_rgb(0xA3, 0x70, 0xF7); // Purple In2.Cu (PWR)
    pub const PCB_INNER_COPPER_3: Color32 = Color32::from_rgb(0x39, 0xC5, 0xBB); // Cyan In3.Cu
    pub const PCB_INNER_COPPER_4: Color32 = Color32::from_rgb(0xF0, 0x88, 0x3E); // Orange In4.Cu
    pub const PCB_BOTTOM_COPPER: Color32 = Color32::from_rgb(0x3B, 0x78, 0xDE); // Blue B.Cu
    pub const PCB_SILKSCREEN: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6); // White silkscreen
    pub const PCB_SOLDERMASK: Color32 = Color32::from_rgb(0x1F, 0x5C, 0x34); // Green soldermask
    pub const PCB_PAD_COPPER: Color32 = Color32::from_rgb(0xD8, 0x96, 0x3E); // Copper pad
    pub const PCB_PAD_THRU: Color32 = Color32::from_rgb(0xB8, 0xB8, 0xC4); // Tinned drill hole
    pub const PCB_RATSNEST: Color32 = Color32::from_rgb(0xE5, 0xB0, 0x38); // Amber ratsnest
    pub const PCB_COURTYARD: Color32 = Color32::from_rgb(0x6E, 0x76, 0x81); // Courtyard gray
    pub const PCB_GRID: Color32 = Color32::from_rgb(0x22, 0x2A, 0x25); // Subtle EDA grid
    pub const PCB_EDGE_CUTS: Color32 = Color32::from_rgb(0xE3, 0xB3, 0x41); // Yellow board outline
    pub const PCB_SELECTION: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xEA); // Neutral selection highlight
    pub const PCB_3D_SUBSTRATE_SIDE: Color32 = Color32::from_rgb(0x07, 0x15, 0x0C); // Dark FR4 edge
    pub const PCB_3D_IC_BODY: Color32 = Color32::from_rgb(0x1E, 0x20, 0x24); // Molded black IC body
    pub const PCB_3D_IC_LEAD: Color32 = Color32::from_rgb(0xC8, 0xCC, 0xD0); // Metallic leadframe
    pub const PCB_3D_RESISTOR_BODY: Color32 = Color32::from_rgb(0x18, 0x18, 0x1A); // Black ceramic
    pub const PCB_3D_CAPACITOR_BODY: Color32 = Color32::from_rgb(0x8B, 0x5E, 0x3C); // MLCC tan/brown
    pub const PCB_3D_LED_LENS: Color32 = Color32::from_rgb(0x2E, 0xCC, 0x71); // Emerald LED lens
    pub const PCB_3D_DIODE_BODY: Color32 = Color32::from_rgb(0x14, 0x14, 0x16); // Diode epoxy
    pub const PCB_DNP_OVERLAY: Color32 = Color32::from_rgb(0xE5, 0x53, 0x4B); // DNP red crosshatch

    // ------------------------------------------------------------------------
    // 9. Geometry & Compact Spacing
    // ------------------------------------------------------------------------
    pub const CORNER_RADIUS: u8 = 2; // Strict 2px corner radius across all widgets
    pub const R_CARD: u8 = 2;
    pub const R_INNER: u8 = 2;
    pub const R_PILL: u8 = 2;

    pub const ROW_HEIGHT: f32 = 24.0_f32;
    pub const TOOLBAR_HEIGHT: f32 = 36.0_f32;
    pub const STATUS_BAR_HEIGHT: f32 = 24.0_f32;
    pub const MENU_BAR_HEIGHT: f32 = 24.0_f32;
    pub const PANEL_GAP: f32 = 6.0_f32;

    // Strict 4/8/12/16px spacing scale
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
        Stroke::new(Self::FOCUS_WIDTH, Self::FOCUS_RING)
    }

    /// Dynamically selects the text color that achieves highest WCAG contrast for `fill`.
    /// Guarantees >= 4.5:1 for all standard fills.
    pub fn best_on_color(fill: Color32) -> Color32 {
        let dark = Self::BG_0; // #0B0B0C
        let light = Self::ON_ACCENT; // #F5F5F7
        let c_dark = contrast_ratio(fill, dark);
        let c_light = contrast_ratio(fill, light);
        if c_dark >= c_light {
            dark
        } else {
            light
        }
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
        visuals.widgets.hovered.expansion = 1.0_f32;

        // Active / Pressed widgets
        visuals.widgets.active.bg_fill = Self::ACCENT;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Self::ACCENT);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Self::ON_ACCENT);
        visuals.widgets.active.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);
        visuals.widgets.active.expansion = -1.0_f32;

        // Open widgets (e.g. combo box open)
        visuals.widgets.open.bg_fill = Self::BG_4;
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, Self::BORDER_STRONG);
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Self::TEXT_0);
        visuals.widgets.open.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Selection configuration
        visuals.selection.bg_fill = Self::SELECTION_BG;
        visuals.selection.stroke = Stroke::new(Self::FOCUS_WIDTH, Self::ACCENT);

        ctx.set_visuals(visuals);
        ctx.style_mut(|s| {
            s.animation_time = 0.12_f32;
        });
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

/// Computes WCAG 2.1 relative luminance for an sRGB Color32
pub fn relative_luminance(color: Color32) -> f64 {
    let to_linear = |c: u8| -> f64 {
        let v = (c as f64) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * to_linear(color.r()) + 0.7152 * to_linear(color.g()) + 0.0722 * to_linear(color.b())
}

/// Computes WCAG 2.1 contrast ratio between two colors
pub fn contrast_ratio(c1: Color32, c2: Color32) -> f64 {
    let l1 = relative_luminance(c1);
    let l2 = relative_luminance(c2);
    let lighter = l1.max(l2);
    let darker = l1.min(l2);
    (lighter + 0.05) / (darker + 0.05)
}

/// Simulates alpha-blending an sRGB foreground color with alpha over an opaque sRGB background.
pub fn blend_over(fg: Color32, bg: Color32) -> Color32 {
    let a = fg.a() as f64 / 255.0;
    let r = ((fg.r() as f64 * a) + (bg.r() as f64 * (1.0 - a))).round() as u8;
    let g = ((fg.g() as f64 * a) + (bg.g() as f64 * (1.0 - a))).round() as u8;
    let b = ((fg.b() as f64 * a) + (bg.b() as f64 * (1.0 - a))).round() as u8;
    Color32::from_rgb(r, g, b)
}

/// Queries Windows 11 / 10 system transparency effect setting from registry
pub fn is_windows_transparency_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let output = Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "EnableTransparency",
            ])
            .output();
        if let Ok(out) = output {
            let text = String::from_utf8_lossy(&out.stdout);
            if text.contains("0x0") {
                return false;
            } else if text.contains("0x1") {
                return true;
            }
        }
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

// ----------------------------------------------------------------------------
// Theme Mode & Persistent Configuration
// ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    MatteBlack,
    Glass,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Glass
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UiDensity {
    Compact,
    Comfortable,
}

impl Default for UiDensity {
    fn default() -> Self {
        Self::Compact
    }
}

pub const MIN_GLASS_INTENSITY: f32 = 0.0;
pub const MAX_GLASS_INTENSITY: f32 = 1.0;
pub const DEFAULT_GLASS_INTENSITY: f32 = 1.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ThemeConfig {
    pub mode: ThemeMode,
    pub reduce_transparency: bool,
    pub glass_intensity: f32,
    #[serde(default)]
    pub density: UiDensity,
    #[serde(default = "default_blur_value")]
    pub blur_value: f32,
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    #[serde(default = "default_glass_depth")]
    pub glass_depth: f32,
}

fn default_blur_value() -> f32 {
    9.0
}
fn default_glass_opacity() -> f32 {
    0.08
}
fn default_glass_depth() -> f32 {
    2.0
}

impl Default for ThemeConfig {
    fn default() -> Self {
        let reduce = !is_windows_transparency_enabled();
        Self {
            mode: ThemeMode::Glass,
            reduce_transparency: reduce,
            glass_intensity: DEFAULT_GLASS_INTENSITY,
            density: UiDensity::Compact,
            blur_value: 9.0,
            glass_opacity: 0.08,
            glass_depth: 2.0,
        }
    }
}

impl ThemeConfig {
    pub fn config_path() -> std::path::PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("EmbeddedIDE").join("theme_config.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(data) = std::fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&data) {
                    return cfg;
                }
            }
        }
        let default_cfg = Self::default();
        let _ = default_cfg.save();
        default_cfg
    }

    pub fn save(&self) -> Result<(), std::io::Error> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        std::fs::write(path, json)
    }
}

// ----------------------------------------------------------------------------
// Glass Theme Token Constants
// ----------------------------------------------------------------------------

pub struct GlassTheme;

impl GlassTheme {
    // Glass base color tints (Metallic Black — zero blue)
    pub const WINDOW_TINT: Color32 = Color32::from_rgb(0x0A, 0x0B, 0x0D); // #0A0B0D Metallic Black
    pub const PANEL_TINT: Color32 = Color32::from_rgb(0x11, 0x12, 0x14); // #111214 Metallic Charcoal
    pub const RAISED_TINT: Color32 = Color32::from_rgb(0x1A, 0x1B, 0x1E); // #1A1B1E Brushed Metallic
    pub const SUNKEN_TINT: Color32 = Color32::from_rgb(0x0D, 0x0E, 0x10); // #0D0E10

    // Glass opacities (alpha 0-255) for crisp frosted glassmorphism + WCAG AA >= 4.5:1
    pub const ALPHA_WINDOW_BASE: u8 = 240;
    pub const ALPHA_PANEL_BASE: u8 = 238;
    pub const ALPHA_RAISED_BASE: u8 = 235;
    pub const ALPHA_SUNKEN_BASE: u8 = 244;

    // Glass borders and specular ivory-gray highlights
    pub const BORDER_GLASS: Color32 = Color32::from_rgba_premultiplied(235, 232, 224, 34);
    pub const BORDER_STRONG_GLASS: Color32 = Color32::from_rgb(0x7E, 0x7C, 0x76);
    pub const HIGHLIGHT_GLASS: Color32 = Color32::from_rgba_premultiplied(235, 232, 224, 48);
    pub const SHADOW_GLASS: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 150);

    // Tab fills (Metallic Black + Ivory Gray)
    pub const TAB_ACTIVE: Color32 = Color32::from_rgba_premultiplied(36, 37, 40, 235);
    pub const TAB_INACTIVE: Color32 = Color32::from_rgba_premultiplied(14, 15, 17, 190);
    pub const TAB_HOVER: Color32 = Color32::from_rgba_premultiplied(48, 49, 53, 240);

    // Button fills (Metallic Black + Ivory Gray)
    pub const BUTTON_SECONDARY: Color32 = Color32::from_rgba_premultiplied(32, 33, 36, 225);
    pub const BUTTON_HOVER: Color32 = Color32::from_rgba_premultiplied(48, 49, 53, 240);
}

// ----------------------------------------------------------------------------
// Unified Dynamic Theme Engine
// ----------------------------------------------------------------------------

static CURRENT_CONFIG: RwLock<Option<ThemeConfig>> = RwLock::new(None);

pub struct Theme;

impl Theme {
    pub fn config() -> ThemeConfig {
        let lock = CURRENT_CONFIG.read().unwrap();
        if let Some(ref cfg) = *lock {
            cfg.clone()
        } else {
            drop(lock);
            let mut write_lock = CURRENT_CONFIG.write().unwrap();
            let cfg = ThemeConfig::load();
            *write_lock = Some(cfg.clone());
            cfg
        }
    }

    pub fn set_config(cfg: ThemeConfig) {
        let _ = cfg.save();
        let mut lock = CURRENT_CONFIG.write().unwrap();
        *lock = Some(cfg);
    }

    pub fn set_mode(mode: ThemeMode) {
        let mut cfg = Self::config();
        cfg.mode = mode;
        Self::set_config(cfg);
    }

    pub fn set_reduce_transparency(val: bool) {
        let mut cfg = Self::config();
        cfg.reduce_transparency = val;
        Self::set_config(cfg);
    }

    pub fn set_glass_intensity(intensity: f32) {
        let mut cfg = Self::config();
        cfg.glass_intensity = intensity.clamp(MIN_GLASS_INTENSITY, MAX_GLASS_INTENSITY);
        Self::set_config(cfg);
    }

    pub fn density() -> UiDensity {
        Self::config().density
    }

    pub fn set_density(density: UiDensity) {
        let mut cfg = Self::config();
        cfg.density = density;
        Self::set_config(cfg);
    }

    pub fn focus_ring() -> Color32 {
        MatteBlackTheme::FOCUS_RING
    }

    pub fn stroke_focus() -> Stroke {
        Stroke::new(MatteBlackTheme::FOCUS_WIDTH, MatteBlackTheme::FOCUS_RING)
    }

    pub fn is_glass_active() -> bool {
        let cfg = Self::config();
        cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency
    }

    pub fn window_bg() -> Color32 {
        let cfg = Self::config();
        if cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency {
            let intensity = cfg
                .glass_intensity
                .clamp(MIN_GLASS_INTENSITY, MAX_GLASS_INTENSITY);
            let alpha =
                (255.0 - (255 - GlassTheme::ALPHA_WINDOW_BASE) as f32 * intensity).round() as u8;
            Color32::from_rgba_unmultiplied(
                GlassTheme::WINDOW_TINT.r(),
                GlassTheme::WINDOW_TINT.g(),
                GlassTheme::WINDOW_TINT.b(),
                alpha,
            )
        } else {
            MatteBlackTheme::BG_0
        }
    }

    pub fn panel_bg() -> Color32 {
        let cfg = Self::config();
        if cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency {
            let intensity = cfg
                .glass_intensity
                .clamp(MIN_GLASS_INTENSITY, MAX_GLASS_INTENSITY);
            let alpha =
                (255.0 - (255 - GlassTheme::ALPHA_PANEL_BASE) as f32 * intensity).round() as u8;
            Color32::from_rgba_unmultiplied(
                GlassTheme::PANEL_TINT.r(),
                GlassTheme::PANEL_TINT.g(),
                GlassTheme::PANEL_TINT.b(),
                alpha,
            )
        } else {
            MatteBlackTheme::BG_1
        }
    }

    pub fn raised_bg() -> Color32 {
        let cfg = Self::config();
        if cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency {
            let intensity = cfg
                .glass_intensity
                .clamp(MIN_GLASS_INTENSITY, MAX_GLASS_INTENSITY);
            let alpha =
                (255.0 - (255 - GlassTheme::ALPHA_RAISED_BASE) as f32 * intensity).round() as u8;
            Color32::from_rgba_unmultiplied(
                GlassTheme::RAISED_TINT.r(),
                GlassTheme::RAISED_TINT.g(),
                GlassTheme::RAISED_TINT.b(),
                alpha,
            )
        } else {
            MatteBlackTheme::BG_3
        }
    }

    pub fn sunken_bg() -> Color32 {
        let cfg = Self::config();
        if cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency {
            let intensity = cfg
                .glass_intensity
                .clamp(MIN_GLASS_INTENSITY, MAX_GLASS_INTENSITY);
            let alpha =
                (255.0 - (255 - GlassTheme::ALPHA_SUNKEN_BASE) as f32 * intensity).round() as u8;
            Color32::from_rgba_unmultiplied(
                GlassTheme::SUNKEN_TINT.r(),
                GlassTheme::SUNKEN_TINT.g(),
                GlassTheme::SUNKEN_TINT.b(),
                alpha,
            )
        } else {
            MatteBlackTheme::BG_2
        }
    }

    pub fn overlay_bg() -> Color32 {
        let cfg = Self::config();
        if cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency {
            GlassTheme::TAB_HOVER
        } else {
            MatteBlackTheme::BG_4
        }
    }

    pub fn border() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::BORDER_GLASS
        } else {
            MatteBlackTheme::BORDER
        }
    }

    pub fn border_strong() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::BORDER_STRONG_GLASS
        } else {
            MatteBlackTheme::BORDER_STRONG
        }
    }

    pub fn highlight() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::HIGHLIGHT_GLASS
        } else {
            Color32::TRANSPARENT
        }
    }

    pub fn shadow_color() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::SHADOW_GLASS
        } else {
            Color32::TRANSPARENT
        }
    }

    pub fn tab_active_bg() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::TAB_ACTIVE
        } else {
            MatteBlackTheme::BG_1
        }
    }

    pub fn tab_inactive_bg() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::TAB_INACTIVE
        } else {
            MatteBlackTheme::BG_0
        }
    }

    pub fn tab_hover_bg() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::TAB_HOVER
        } else {
            MatteBlackTheme::BG_3
        }
    }

    pub fn button_primary_bg() -> Color32 {
        MatteBlackTheme::ACCENT
    }

    pub fn button_secondary_bg() -> Color32 {
        if Self::is_glass_active() {
            GlassTheme::BUTTON_SECONDARY
        } else {
            MatteBlackTheme::BG_3
        }
    }

    pub fn button_ghost_bg() -> Color32 {
        Color32::TRANSPARENT
    }

    pub fn input_bg() -> Color32 {
        Self::sunken_bg()
    }

    pub fn input_border() -> Color32 {
        Self::border()
    }

    // Pass-through text & status tokens
    pub fn text_primary() -> Color32 {
        MatteBlackTheme::TEXT_0
    }
    pub fn text_secondary() -> Color32 {
        MatteBlackTheme::TEXT_1
    }
    pub fn text_disabled() -> Color32 {
        MatteBlackTheme::TEXT_2
    }
    pub fn text_link() -> Color32 {
        MatteBlackTheme::TEXT_LINK
    }
    pub fn accent() -> Color32 {
        MatteBlackTheme::ACCENT
    }
    pub fn on_accent() -> Color32 {
        MatteBlackTheme::ON_ACCENT
    }
    pub fn accent_text() -> Color32 {
        MatteBlackTheme::ACCENT_TEXT
    }
    pub fn selection_bg() -> Color32 {
        MatteBlackTheme::SELECTION_BG
    }
    pub fn selection_fg() -> Color32 {
        MatteBlackTheme::SELECTION_FG
    }
    pub fn ok() -> Color32 {
        MatteBlackTheme::OK
    }
    pub fn on_ok() -> Color32 {
        MatteBlackTheme::ON_OK
    }
    pub fn ok_text() -> Color32 {
        MatteBlackTheme::OK_TEXT
    }
    pub fn warn() -> Color32 {
        MatteBlackTheme::WARN
    }
    pub fn on_warn() -> Color32 {
        MatteBlackTheme::ON_WARN
    }
    pub fn warn_text() -> Color32 {
        MatteBlackTheme::WARN_TEXT
    }
    pub fn err() -> Color32 {
        MatteBlackTheme::ERR
    }
    pub fn on_err() -> Color32 {
        MatteBlackTheme::ON_ERR
    }
    pub fn err_text() -> Color32 {
        MatteBlackTheme::ERR_TEXT
    }
    pub fn canvas_bg() -> Color32 {
        Color32::from_rgb(0x2B, 0x2D, 0x31)
    }
    pub fn canvas_grid() -> Color32 {
        Color32::from_rgb(0x39, 0x3C, 0x42)
    }
    pub fn icon_green() -> Color32 {
        Color32::from_rgb(0x4A, 0xDE, 0x80)
    }
    pub fn icon_amber() -> Color32 {
        Color32::from_rgb(0xF5, 0xB0, 0x41)
    }
    pub fn icon_red() -> Color32 {
        Color32::from_rgb(0xF8, 0x71, 0x71)
    }
    pub fn icon_cyan() -> Color32 {
        Color32::from_rgb(0x38, 0xBD, 0xF8)
    }
    pub fn icon_ivory() -> Color32 {
        Color32::from_rgb(0xEC, 0xEA, 0xE3)
    }
    pub fn glass_component_fill() -> Color32 {
        let cfg = Self::config();
        let alpha = (205.0 + cfg.glass_opacity * 120.0).clamp(180.0, 248.0) as u8;
        let lift = (18.0 + cfg.glass_opacity * 60.0).clamp(18.0, 48.0) as u8;
        Color32::from_rgba_premultiplied(lift, lift + 2, lift + 6, alpha)
    }
    pub fn glass_highlight() -> Color32 {
        let cfg = Self::config();
        let alpha = (24.0 + cfg.glass_depth * 22.0).clamp(16.0, 140.0) as u8;
        Color32::from_rgba_premultiplied(0xEC, 0xEA, 0xE3, alpha)
    }
    pub fn marquee_fill() -> Color32 {
        Color32::from_rgba_premultiplied(0x0A, 0x0B, 0x0E, 72)
    }
    /// `.glass-card` 1px outer border (`rgba(255, 255, 255, 0.30)`)
    pub fn glass_border() -> Color32 {
        let cfg = Self::config();
        let alpha = (48.0 + cfg.glass_depth * 18.0).clamp(36.0, 140.0) as u8;
        Color32::from_rgba_premultiplied(0xFF, 0xFF, 0xFF, alpha)
    }
    /// Draws liquid-glass top-left specular glint & subtle bottom-right rim reflection
    pub fn draw_glass_rim(painter: &egui::Painter, rect: egui::Rect) {
        let cfg = Self::config();
        let top_a = (95.0 + cfg.glass_depth * 30.0).clamp(50.0, 225.0) as u8;
        let left_a = (65.0 + cfg.glass_depth * 24.0).clamp(35.0, 175.0) as u8;
        let top_col = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, top_a);
        let left_col = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, left_a);
        let bot_col = Color32::from_rgba_unmultiplied(0xE0, 0xE6, 0xEC, (left_a / 2).max(20));
        painter.line_segment(
            [
                egui::pos2(rect.min.x + 2.0, rect.min.y + 1.0),
                egui::pos2(rect.max.x - 2.0, rect.min.y + 1.0),
            ],
            Stroke::new(1.1_f32, top_col),
        );
        painter.line_segment(
            [
                egui::pos2(rect.min.x + 1.0, rect.min.y + 2.0),
                egui::pos2(rect.min.x + 1.0, rect.max.y - 2.0),
            ],
            Stroke::new(1.0_f32, left_col),
        );
        painter.line_segment(
            [
                egui::pos2(rect.min.x + 4.0, rect.max.y - 1.0),
                egui::pos2(rect.max.x - 2.0, rect.max.y - 1.0),
            ],
            Stroke::new(0.8_f32, bot_col),
        );
    }

    /// Paints a subtle brushed-silver/metallic ambient backdrop behind translucent glass panels.
    pub fn paint_glass_backdrop(ctx: &egui::Context) {
        if !Self::is_glass_active() {
            return;
        }
        let cfg = Self::config();
        let rect = ctx.screen_rect();
        if rect.width() <= 0.0 || rect.height() <= 0.0 {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::background());
        let blur_scale = (0.65 + cfg.blur_value / 18.0).clamp(0.5, 1.8);
        let opacity_scale = (cfg.glass_opacity * 6.0 * cfg.glass_intensity).clamp(0.15, 1.6);

        // Two soft diffused metallic-pearl orbs (bottom-right & mid-left) like smoked chrome glass
        let orbs = [
            (
                egui::pos2(
                    rect.max.x - rect.width() * 0.18,
                    rect.max.y - rect.height() * 0.22,
                ),
                rect.height().min(rect.width()) * 0.42 * blur_scale,
            ),
            (
                egui::pos2(
                    rect.min.x + rect.width() * 0.14,
                    rect.min.y + rect.height() * 0.58,
                ),
                rect.height().min(rect.width()) * 0.30 * blur_scale,
            ),
        ];
        for (center, max_r) in orbs {
            for step in (1..=6).rev() {
                let frac = step as f32 / 6.0;
                let r = max_r * frac;
                let alpha = ((1.0 - frac * 0.82) * 26.0 * opacity_scale).clamp(2.0, 48.0) as u8;
                painter.circle_filled(
                    center,
                    r,
                    Color32::from_rgba_unmultiplied(0xEC, 0xEA, 0xE3, alpha),
                );
            }
        }
    }

    /// Triggers a short damped tactile shake animation on deletion across IDE/Simulation/PCB.
    pub fn trigger_delete_shake(ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("delete_shake_start"), now));
        ctx.request_repaint();
    }

    /// Returns the current damped micro-shake offset if a deletion animation is active.
    pub fn delete_shake_offset(ctx: &egui::Context) -> egui::Vec2 {
        let now = ctx.input(|i| i.time);
        let start: Option<f64> = ctx.data(|d| d.get_temp(egui::Id::new("delete_shake_start")));
        if let Some(t0) = start {
            let dt = (now - t0) as f32;
            if (0.0..0.18).contains(&dt) {
                ctx.request_repaint();
                let decay = 1.0 - (dt / 0.18);
                let dx = (dt * 115.0).sin() * 3.5 * decay;
                let dy = (dt * 85.0).cos() * 1.5 * decay;
                return egui::vec2(dx, dy);
            }
        }
        egui::Vec2::ZERO
    }
    pub fn info() -> Color32 {
        MatteBlackTheme::INFO
    }
    pub fn on_info() -> Color32 {
        MatteBlackTheme::ON_INFO
    }
    pub fn info_text() -> Color32 {
        MatteBlackTheme::INFO_TEXT
    }

    // Geometry constants
    pub const CORNER_RADIUS: u8 = MatteBlackTheme::CORNER_RADIUS;
    pub const MENU_BAR_HEIGHT: f32 = MatteBlackTheme::MENU_BAR_HEIGHT;
    pub const TOOLBAR_HEIGHT: f32 = MatteBlackTheme::TOOLBAR_HEIGHT;
    pub const STATUS_BAR_HEIGHT: f32 = MatteBlackTheme::STATUS_BAR_HEIGHT;

    pub fn apply(ctx: &egui::Context) {
        let is_glass = Self::is_glass_active();
        let mut visuals = Visuals::dark();

        visuals.override_text_color = Some(Self::text_primary());
        visuals.panel_fill = Self::panel_bg();
        visuals.window_fill = if is_glass {
            Self::raised_bg()
        } else {
            Self::window_bg()
        };
        visuals.faint_bg_color = Self::sunken_bg();
        visuals.extreme_bg_color = Self::sunken_bg();
        visuals.code_bg_color = Self::sunken_bg();

        visuals.window_stroke = Stroke::new(1.0_f32, Self::border());
        visuals.window_corner_radius = CornerRadius::same(Self::CORNER_RADIUS);
        visuals.window_shadow = if is_glass {
            egui::Shadow {
                offset: [0, 8],
                blur: 16,
                spread: 0,
                color: GlassTheme::SHADOW_GLASS,
            }
        } else {
            egui::Shadow::NONE
        };

        // Non-interactive widgets
        visuals.widgets.noninteractive.bg_fill = Self::panel_bg();
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Self::border());
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Self::text_secondary());
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Inactive widgets (buttons, inputs idle) - distinct metallic glass surface
        visuals.widgets.inactive.bg_fill = Color32::from_rgba_premultiplied(0x26, 0x28, 0x2F, 228);
        visuals.widgets.inactive.bg_stroke = Stroke::new(
            1.0_f32,
            Color32::from_rgba_premultiplied(0xEC, 0xEA, 0xE3, 46),
        );
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Self::text_primary());
        visuals.widgets.inactive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Hovered widgets
        visuals.widgets.hovered.bg_fill = Self::overlay_bg();
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Self::border_strong());
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Self::text_primary());
        visuals.widgets.hovered.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);
        visuals.widgets.hovered.expansion = 1.0_f32;

        // Active / Pressed widgets
        visuals.widgets.active.bg_fill = Self::accent();
        visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Self::accent());
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Self::on_accent());
        visuals.widgets.active.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);
        visuals.widgets.active.expansion = -1.0_f32;

        // Open widgets (e.g. combo box open)
        visuals.widgets.open.bg_fill = Self::overlay_bg();
        visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, Self::border_strong());
        visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, Self::text_primary());
        visuals.widgets.open.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        // Selection configuration
        visuals.selection.bg_fill = Self::selection_bg();
        visuals.selection.stroke = Stroke::new(MatteBlackTheme::FOCUS_WIDTH, Self::accent());

        ctx.set_visuals(visuals);
        ctx.style_mut(|s| {
            s.animation_time = 0.12_f32;
        });
    }

    pub fn dock_style(ctx: &egui::Context) -> egui_dock::Style {
        let mut style = egui_dock::Style::from_egui(ctx.style().as_ref());

        style.main_surface_border_stroke = Stroke::new(1.0_f32, Self::border());
        style.main_surface_border_rounding = CornerRadius::same(Self::CORNER_RADIUS);

        style.separator.width = 2.0_f32;
        style.separator.color_idle = Self::border();
        style.separator.color_hovered = Self::border_strong();
        style.separator.color_dragged = Self::accent();

        // Tab bar container
        style.tab_bar.bg_fill = Self::window_bg();
        style.tab_bar.height = 26.0_f32;

        // Tab item styling
        style.tab.active.bg_fill = Self::tab_active_bg();
        style.tab.active.text_color = Self::text_primary();
        style.tab.active.outline_color = Self::accent();
        style.tab.active.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.inactive.bg_fill = Self::tab_inactive_bg();
        style.tab.inactive.text_color = Self::text_secondary();
        style.tab.inactive.outline_color = Color32::TRANSPARENT;
        style.tab.inactive.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.focused.bg_fill = Self::tab_active_bg();
        style.tab.focused.text_color = Self::text_primary();
        style.tab.focused.outline_color = Self::accent();
        style.tab.focused.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style.tab.hovered.bg_fill = Self::tab_hover_bg();
        style.tab.hovered.text_color = Self::text_primary();
        style.tab.hovered.outline_color = Self::border_strong();
        style.tab.hovered.corner_radius = CornerRadius::same(Self::CORNER_RADIUS);

        style
    }
}

// ----------------------------------------------------------------------------
// Automated Verification & WCAG Unit Tests
// ----------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    static THEME_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct ContrastPair {
        name: &'static str,
        foreground: Color32,
        background: Color32,
        min_required: f64,
    }

    #[test]
    fn test_wcag_theme_contrast_tokens() {
        let pairs = [
            // Text on surfaces
            ContrastPair {
                name: "TEXT_0 on BG_0",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::BG_0,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_0 on BG_1",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_0 on BG_2",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_0 on BG_3",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::BG_3,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_0 on BG_4",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::BG_4,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_1 on BG_0",
                foreground: MatteBlackTheme::TEXT_1,
                background: MatteBlackTheme::BG_0,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_1 on BG_1",
                foreground: MatteBlackTheme::TEXT_1,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_1 on BG_2",
                foreground: MatteBlackTheme::TEXT_1,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_1 on BG_3",
                foreground: MatteBlackTheme::TEXT_1,
                background: MatteBlackTheme::BG_3,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_1 on BG_4",
                foreground: MatteBlackTheme::TEXT_1,
                background: MatteBlackTheme::BG_4,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_2 (disabled) on BG_0",
                foreground: MatteBlackTheme::TEXT_2,
                background: MatteBlackTheme::BG_0,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_2 (disabled) on BG_1",
                foreground: MatteBlackTheme::TEXT_2,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_2 (disabled) on BG_2",
                foreground: MatteBlackTheme::TEXT_2,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_2 (disabled) on BG_4",
                foreground: MatteBlackTheme::TEXT_2,
                background: MatteBlackTheme::BG_4,
                min_required: 4.5,
            },
            // Accent & Selection pairings
            ContrastPair {
                name: "ON_ACCENT on ACCENT",
                foreground: MatteBlackTheme::ON_ACCENT,
                background: MatteBlackTheme::ACCENT,
                min_required: 4.5,
            },
            ContrastPair {
                name: "ACCENT_TEXT on BG_1",
                foreground: MatteBlackTheme::ACCENT_TEXT,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SELECTION_FG on SELECTION_BG",
                foreground: MatteBlackTheme::SELECTION_FG,
                background: MatteBlackTheme::SELECTION_BG,
                min_required: 4.5,
            },
            ContrastPair {
                name: "TEXT_0 on SELECTION_BG",
                foreground: MatteBlackTheme::TEXT_0,
                background: MatteBlackTheme::SELECTION_BG,
                min_required: 4.5,
            },
            // Status indicator on-text
            ContrastPair {
                name: "ON_OK on OK",
                foreground: MatteBlackTheme::ON_OK,
                background: MatteBlackTheme::OK,
                min_required: 4.5,
            },
            ContrastPair {
                name: "OK_TEXT on BG_1",
                foreground: MatteBlackTheme::OK_TEXT,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "ON_WARN on WARN",
                foreground: MatteBlackTheme::ON_WARN,
                background: MatteBlackTheme::WARN,
                min_required: 4.5,
            },
            ContrastPair {
                name: "WARN_TEXT on BG_1",
                foreground: MatteBlackTheme::WARN_TEXT,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "ON_ERR on ERR",
                foreground: MatteBlackTheme::ON_ERR,
                background: MatteBlackTheme::ERR,
                min_required: 4.5,
            },
            ContrastPair {
                name: "ERR_TEXT on BG_1",
                foreground: MatteBlackTheme::ERR_TEXT,
                background: MatteBlackTheme::BG_1,
                min_required: 4.5,
            },
            ContrastPair {
                name: "STATUS_ERROR_TEXT on STATUS_ERROR_BG",
                foreground: MatteBlackTheme::STATUS_ERROR_TEXT,
                background: MatteBlackTheme::STATUS_ERROR_BG,
                min_required: 4.5,
            },
            // Syntax highlighting on editor sunken surface (BG_2)
            ContrastPair {
                name: "SYNTAX_KEYWORD on BG_2",
                foreground: MatteBlackTheme::SYNTAX_KEYWORD,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_TYPE on BG_2",
                foreground: MatteBlackTheme::SYNTAX_TYPE,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_STRING on BG_2",
                foreground: MatteBlackTheme::SYNTAX_STRING,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_NUMBER on BG_2",
                foreground: MatteBlackTheme::SYNTAX_NUMBER,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_COMMENT on BG_2",
                foreground: MatteBlackTheme::SYNTAX_COMMENT,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_INSTR on BG_2",
                foreground: MatteBlackTheme::SYNTAX_INSTR,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            ContrastPair {
                name: "SYNTAX_REG on BG_2",
                foreground: MatteBlackTheme::SYNTAX_REG,
                background: MatteBlackTheme::BG_2,
                min_required: 4.5,
            },
            // Focus ring & UI components (min 3.0:1)
            ContrastPair {
                name: "FOCUS_RING on BG_0",
                foreground: MatteBlackTheme::FOCUS_RING,
                background: MatteBlackTheme::BG_0,
                min_required: 3.0,
            },
            ContrastPair {
                name: "FOCUS_RING on BG_1",
                foreground: MatteBlackTheme::FOCUS_RING,
                background: MatteBlackTheme::BG_1,
                min_required: 3.0,
            },
            ContrastPair {
                name: "BORDER_STRONG on BG_0",
                foreground: MatteBlackTheme::BORDER_STRONG,
                background: MatteBlackTheme::BG_0,
                min_required: 3.0,
            },
        ];

        for pair in pairs {
            let ratio = contrast_ratio(pair.foreground, pair.background);
            assert!(
                ratio >= pair.min_required,
                "WCAG failure for {}: ratio {:.2} < required {:.2}:1",
                pair.name,
                ratio,
                pair.min_required
            );
        }
    }

    #[test]
    fn test_best_on_color() {
        let fills = [
            ("ACCENT", MatteBlackTheme::ACCENT),
            ("SELECTION_BG", MatteBlackTheme::SELECTION_BG),
            ("OK", MatteBlackTheme::OK),
            ("WARN", MatteBlackTheme::WARN),
            ("ERR", MatteBlackTheme::ERR),
            ("BG_0", MatteBlackTheme::BG_0),
            ("BG_1", MatteBlackTheme::BG_1),
            ("BG_2", MatteBlackTheme::BG_2),
            ("BG_3", MatteBlackTheme::BG_3),
            ("BG_4", MatteBlackTheme::BG_4),
        ];

        for (name, fill) in fills {
            let on_color = MatteBlackTheme::best_on_color(fill);
            let ratio = contrast_ratio(on_color, fill);
            assert!(
                ratio >= 4.5,
                "best_on_color for {} produced ratio {:.2} < 4.5:1",
                name,
                ratio
            );
        }
    }

    #[test]
    fn test_wcag_glass_theme_contrast_worst_case() {
        let _lock = THEME_TEST_MUTEX.lock().unwrap();
        // Test environments:
        // 1. Pure black (#000000)
        // 2. Pure white (#FFFFFF)
        // 3. Saturated vibrant cyan (#00E5FF)
        // 4. Saturated vibrant magenta (#FF007F)
        let backgrounds = [
            ("Pure Black", Color32::from_rgb(0, 0, 0)),
            ("Pure White", Color32::from_rgb(255, 255, 255)),
            ("Saturated Cyan", Color32::from_rgb(0, 229, 255)),
            ("Saturated Magenta", Color32::from_rgb(255, 0, 127)),
        ];

        // Ensure Glass theme is active with full intensity
        Theme::set_config(ThemeConfig {
            mode: ThemeMode::Glass,
            reduce_transparency: false,
            glass_intensity: 1.0,
            density: UiDensity::Compact,
            ..Default::default()
        });

        let panel_glass = Theme::panel_bg();
        let sunken_glass = Theme::sunken_bg();
        let raised_glass = Theme::raised_bg();

        for (bg_name, bg_color) in backgrounds {
            let panel_comp = blend_over(panel_glass, bg_color);
            let sunken_comp = blend_over(sunken_glass, bg_color);
            let raised_comp = blend_over(raised_glass, bg_color);

            // 1. Standard text on glass panel surfaces (>= 4.5:1)
            let cr_text0 = contrast_ratio(Theme::text_primary(), panel_comp);
            assert!(
                cr_text0 >= 4.5,
                "Glass TEXT_0 on panel over {}: {:.2} < 4.5:1",
                bg_name,
                cr_text0
            );

            let cr_text1 = contrast_ratio(Theme::text_secondary(), panel_comp);
            assert!(
                cr_text1 >= 4.5,
                "Glass TEXT_1 on panel over {}: {:.2} < 4.5:1",
                bg_name,
                cr_text1
            );

            let cr_text2 = contrast_ratio(Theme::text_disabled(), panel_comp);
            assert!(
                cr_text2 >= 4.5,
                "Glass TEXT_2 (disabled) on panel over {}: {:.2} < 4.5:1",
                bg_name,
                cr_text2
            );

            // 2. Syntax highlighting on sunken glass surface (>= 4.5:1)
            let syntax_tokens = [
                ("SYNTAX_KEYWORD", MatteBlackTheme::SYNTAX_KEYWORD),
                ("SYNTAX_TYPE", MatteBlackTheme::SYNTAX_TYPE),
                ("SYNTAX_STRING", MatteBlackTheme::SYNTAX_STRING),
                ("SYNTAX_NUMBER", MatteBlackTheme::SYNTAX_NUMBER),
                ("SYNTAX_COMMENT", MatteBlackTheme::SYNTAX_COMMENT),
                ("SYNTAX_INSTR", MatteBlackTheme::SYNTAX_INSTR),
                ("SYNTAX_REG", MatteBlackTheme::SYNTAX_REG),
            ];

            for (syn_name, syn_color) in syntax_tokens {
                let cr = contrast_ratio(syn_color, sunken_comp);
                assert!(
                    cr >= 4.5,
                    "Glass {} on sunken over {}: {:.2} < 4.5:1",
                    syn_name,
                    bg_name,
                    cr
                );
            }

            // 3. Status text on glass panel (>= 4.5:1)
            let status_tokens = [
                ("OK_TEXT", Theme::ok_text()),
                ("WARN_TEXT", Theme::warn_text()),
                ("ERR_TEXT", Theme::err_text()),
                ("INFO_TEXT", Theme::info_text()),
                ("ACCENT_TEXT", Theme::accent_text()),
            ];

            for (st_name, st_color) in status_tokens {
                let cr = contrast_ratio(st_color, panel_comp);
                assert!(
                    cr >= 4.5,
                    "Glass {} on panel over {}: {:.2} < 4.5:1",
                    st_name,
                    bg_name,
                    cr
                );
            }

            // 4. Modal / Dialog raised text (>= 4.5:1)
            let cr_raised = contrast_ratio(Theme::text_primary(), raised_comp);
            assert!(
                cr_raised >= 4.5,
                "Glass TEXT_0 on raised over {}: {:.2} < 4.5:1",
                bg_name,
                cr_raised
            );

            // 5. Focus & UI strong borders (>= 3.0:1)
            let cr_focus = contrast_ratio(Theme::focus_ring(), panel_comp);
            assert!(
                cr_focus >= 3.0,
                "Glass Focus ring on panel over {}: {:.2} < 3.0:1",
                bg_name,
                cr_focus
            );

            let cr_border_strong = contrast_ratio(Theme::border_strong(), panel_comp);
            assert!(
                cr_border_strong >= 3.0,
                "Glass BORDER_STRONG on panel over {}: {:.2} < 3.0:1",
                bg_name,
                cr_border_strong
            );
        }
    }

    #[test]
    fn test_reduce_transparency_fallback_contrast() {
        let _lock = THEME_TEST_MUTEX.lock().unwrap();
        Theme::set_config(ThemeConfig {
            mode: ThemeMode::Glass,
            reduce_transparency: true,
            glass_intensity: 1.0,
            density: UiDensity::Compact,
            ..Default::default()
        });

        // Surfaces must be 100% opaque
        assert_eq!(Theme::panel_bg().a(), 255);
        assert_eq!(Theme::window_bg().a(), 255);
        assert_eq!(Theme::sunken_bg().a(), 255);
        assert_eq!(Theme::raised_bg().a(), 255);

        // Border and highlight fallbacks
        assert_eq!(Theme::highlight(), Color32::TRANSPARENT);
        assert_eq!(Theme::border(), MatteBlackTheme::BORDER);

        // Contrast verification on opaque fallback
        let cr0 = contrast_ratio(Theme::text_primary(), Theme::panel_bg());
        assert!(cr0 >= 4.5, "Fallback TEXT_0 contrast: {:.2} < 4.5:1", cr0);

        let cr1 = contrast_ratio(Theme::text_secondary(), Theme::panel_bg());
        assert!(cr1 >= 4.5, "Fallback TEXT_1 contrast: {:.2} < 4.5:1", cr1);

        let cr2 = contrast_ratio(Theme::text_disabled(), Theme::panel_bg());
        assert!(cr2 >= 4.5, "Fallback TEXT_2 contrast: {:.2} < 4.5:1", cr2);
    }

    #[test]
    fn test_theme_switching_updates_surface_tokens() {
        let _lock = THEME_TEST_MUTEX.lock().unwrap();
        // 1. Set to Matte Black
        Theme::set_config(ThemeConfig {
            mode: ThemeMode::MatteBlack,
            reduce_transparency: false,
            glass_intensity: 1.0,
            density: UiDensity::Compact,
            ..Default::default()
        });
        assert!(!Theme::is_glass_active());
        assert_eq!(Theme::highlight(), Color32::TRANSPARENT);
        assert_eq!(Theme::border(), MatteBlackTheme::BORDER);
        assert_eq!(Theme::panel_bg(), MatteBlackTheme::BG_1);

        // 2. Switch to Glass
        Theme::set_config(ThemeConfig {
            mode: ThemeMode::Glass,
            reduce_transparency: false,
            glass_intensity: 1.0,
            density: UiDensity::Compact,
            ..Default::default()
        });
        assert!(Theme::is_glass_active());
        assert_ne!(Theme::highlight(), Color32::TRANSPARENT);
        assert_ne!(Theme::border(), MatteBlackTheme::BORDER);
        assert_eq!(Theme::border(), GlassTheme::BORDER_GLASS);
        assert_eq!(Theme::panel_bg().a(), GlassTheme::ALPHA_PANEL_BASE);

        // 3. Switch to Reduce Transparency
        Theme::set_reduce_transparency(true);
        assert!(!Theme::is_glass_active());
        assert_eq!(Theme::highlight(), Color32::TRANSPARENT);
        assert_eq!(Theme::border(), MatteBlackTheme::BORDER);
        assert_eq!(Theme::panel_bg(), MatteBlackTheme::BG_1);

        // 4. Verify geometry invariants remain strictly identical
        assert_eq!(Theme::CORNER_RADIUS, MatteBlackTheme::CORNER_RADIUS);
        assert_eq!(Theme::TOOLBAR_HEIGHT, MatteBlackTheme::TOOLBAR_HEIGHT);
        assert_eq!(Theme::STATUS_BAR_HEIGHT, MatteBlackTheme::STATUS_BAR_HEIGHT);
        assert_eq!(Theme::MENU_BAR_HEIGHT, MatteBlackTheme::MENU_BAR_HEIGHT);
    }

    #[test]
    fn test_theme_config_persistence() {
        let temp_dir = std::env::temp_dir().join("embedded_ide_test_theme_cfg");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = std::fs::create_dir_all(&temp_dir);
        let test_path = temp_dir.join("theme_config.json");

        let cfg = ThemeConfig {
            mode: ThemeMode::Glass,
            reduce_transparency: false,
            glass_intensity: 0.95,
            density: UiDensity::Compact,
            ..Default::default()
        };

        let json = serde_json::to_string_pretty(&cfg).expect("serialize");
        std::fs::write(&test_path, &json).expect("write");

        let loaded_str = std::fs::read_to_string(&test_path).expect("read");
        let loaded_cfg: ThemeConfig = serde_json::from_str(&loaded_str).expect("deserialize");

        assert_eq!(cfg, loaded_cfg);
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_density_config_persistence() {
        let temp_dir = std::env::temp_dir().join("embedded_ide_test_density_cfg");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let _ = std::fs::create_dir_all(&temp_dir);
        let test_path = temp_dir.join("theme_config.json");

        // 1. Test Comfortable density persistence
        let cfg_comfortable = ThemeConfig {
            mode: ThemeMode::MatteBlack,
            reduce_transparency: true,
            glass_intensity: 0.8,
            density: UiDensity::Comfortable,
            ..Default::default()
        };
        let json_comfortable =
            serde_json::to_string_pretty(&cfg_comfortable).expect("serialize comfortable");
        std::fs::write(&test_path, &json_comfortable).expect("write comfortable");

        let read_back: ThemeConfig =
            serde_json::from_str(&std::fs::read_to_string(&test_path).unwrap())
                .expect("deserialize comfortable");
        assert_eq!(read_back.density, UiDensity::Comfortable);

        // 2. Test Compact density persistence
        let cfg_compact = ThemeConfig {
            mode: ThemeMode::Glass,
            reduce_transparency: false,
            glass_intensity: 1.0,
            density: UiDensity::Compact,
            ..Default::default()
        };
        let json_compact = serde_json::to_string_pretty(&cfg_compact).expect("serialize compact");
        std::fs::write(&test_path, &json_compact).expect("write compact");

        let read_back_compact: ThemeConfig =
            serde_json::from_str(&std::fs::read_to_string(&test_path).unwrap())
                .expect("deserialize compact");
        assert_eq!(read_back_compact.density, UiDensity::Compact);

        // 3. Backward compatibility: JSON without density field defaults to Compact
        let legacy_json = r#"{
            "mode": "Glass",
            "reduce_transparency": false,
            "glass_intensity": 1.0
        }"#;
        let legacy_cfg: ThemeConfig =
            serde_json::from_str(legacy_json).expect("deserialize legacy");
        assert_eq!(
            legacy_cfg.density,
            UiDensity::Compact,
            "Legacy configs without density must default to Compact"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_no_hardcoded_colors_outside_theme() {
        use std::fs;
        use std::path::Path;

        let manifest_dir = env!("CARGO_MANIFEST_DIR");
        let src_dir = Path::new(manifest_dir).join("src");

        fn visit_dirs(dir: &Path, files: &mut Vec<std::path::PathBuf>) {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        visit_dirs(&path, files);
                    } else if path.extension().map_or(false, |ext| ext == "rs") {
                        files.push(path);
                    }
                }
            }
        }

        let mut rs_files = Vec::new();
        visit_dirs(&src_dir, &mut rs_files);
        assert!(
            !rs_files.is_empty(),
            "Failed to find any .rs source files in {}",
            src_dir.display()
        );

        let mut violations = Vec::new();

        for file in rs_files {
            let file_name = file.file_name().unwrap().to_string_lossy();
            if file_name == "theme.rs" {
                continue;
            }

            let content = fs::read_to_string(&file).expect("Failed to read file");
            for (line_idx, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }

                if line.contains("Color32::from_rgb")
                    || line.contains("Color32::from_rgba")
                    || line.contains("Color32::WHITE")
                    || line.contains("Color32::BLACK")
                    || line.contains("Color32::GRAY")
                {
                    violations.push(format!("{}:{}: {}", file.display(), line_idx + 1, trimmed));
                }
            }
        }

        assert!(
            violations.is_empty(),
            "Found hardcoded colors outside theme.rs:\n{}",
            violations.join("\n")
        );
    }
}

//! IPC-7351B Mathematical Footprint Generator and Reference Calculations.
//!
//! Provides closed-form calculation of SMD pad dimensions, center-to-center spacing,
//! and courtyard boundaries according to IPC-7351B standards across Density Levels A, B, and C.

use crate::footprint::{PadShape, PadType, PcbFootprint, PcbPad};
use crate::layer::PcbLayer;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DensityLevel {
    /// Level A: Most Land Protrusion (high reliability / wave soldering)
    Most,
    /// Level B: Nominal Land Protrusion (standard reflow soldering)
    Nominal,
    /// Level C: Least Land Protrusion (ultra-high density)
    Least,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChipDimensions {
    pub body_length_nom: f64,
    pub body_length_tol: f64,
    pub body_width_nom: f64,
    pub body_width_tol: f64,
    pub body_height_nom: f64,
    pub body_height_tol: f64,
    pub terminal_length_nom: f64,
    pub terminal_length_tol: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcGoals {
    pub toe_goal: f64,
    pub heel_goal: f64,
    pub side_goal: f64,
    pub courtyard_excess: f64,
}

impl DensityLevel {
    pub fn goals_for_chip(&self) -> IpcGoals {
        match self {
            Self::Most => IpcGoals {
                toe_goal: 0.55,
                heel_goal: 0.05,
                side_goal: 0.10,
                courtyard_excess: 0.50,
            },
            Self::Nominal => IpcGoals {
                toe_goal: 0.35,
                heel_goal: 0.00,
                side_goal: 0.05,
                courtyard_excess: 0.25,
            },
            Self::Least => IpcGoals {
                toe_goal: 0.15,
                heel_goal: -0.05,
                side_goal: 0.00,
                courtyard_excess: 0.12,
            },
        }
    }
}

/// Calculated IPC-7351 pad geometry parameters
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IpcCalculatedPad {
    pub package_name: String,
    pub pad_width_x: f64,        // Pad width X in mm
    pub pad_length_y: f64,       // Pad length Y in mm
    pub pad_center_spacing: f64, // Center-to-center distance C in mm
    pub pad_gap: f64,            // Edge-to-edge gap G in mm
    pub overall_span_z: f64,     // Outer-to-outer span Z in mm
    pub courtyard_width: f64,    // Courtyard total width in mm
    pub courtyard_height: f64,   // Courtyard total height in mm
    pub density: DensityLevel,
}

/// Computes IPC-7351B pad geometry using the standard statistical tolerance RSS formula
pub fn calculate_two_terminal_smd(
    package_name: &str,
    dims: &ChipDimensions,
    density: DensityLevel,
    fab_tol: f64,       // F (default 0.05 mm)
    placement_tol: f64, // P (default 0.075 mm)
) -> IpcCalculatedPad {
    let goals = density.goals_for_chip();

    let w_min = dims.body_width_nom - dims.body_width_tol;
    let w_max = dims.body_width_nom + dims.body_width_tol;

    // Tolerance RSS per IPC-7351 standard: sqrt(tol^2 + F^2 + P^2)
    let s_tol_w = (dims.body_width_tol * dims.body_width_tol
        + fab_tol * fab_tol
        + placement_tol * placement_tol)
        .sqrt();
    let s_tol_t = (dims.terminal_length_tol * dims.terminal_length_tol
        + fab_tol * fab_tol
        + placement_tol * placement_tol)
        .sqrt();

    // Pad center-to-center spacing C = L_nom - T_nom + J_t - J_h
    let c = round_005(
        dims.body_length_nom - dims.terminal_length_nom + goals.toe_goal - goals.heel_goal,
    );
    // Pad width X_max = W_min + 2 * J_s + s_tol_w
    let x_max = round_005(w_min + 2.0 * goals.side_goal + s_tol_w);
    // Pad length Y = T_nom + J_t + J_h + s_tol_t
    let y = round_005(dims.terminal_length_nom + goals.toe_goal + goals.heel_goal + s_tol_t);

    let z_max = round_005(c + y);
    let g_min = round_005(c - y);

    let cy_w = round_005(z_max + 2.0 * goals.courtyard_excess);
    let cy_h = round_005(x_max.max(w_max) + 2.0 * goals.courtyard_excess);

    IpcCalculatedPad {
        package_name: package_name.to_string(),
        pad_width_x: x_max,
        pad_length_y: y,
        pad_center_spacing: c,
        pad_gap: g_min,
        overall_span_z: z_max,
        courtyard_width: cy_w,
        courtyard_height: cy_h,
        density,
    }
}

fn round_005(val: f64) -> f64 {
    (val * 20.0).round() / 20.0
}

/// Standard chip dimensions for common SMD passive sizes per IPC-7351B
pub fn standard_resistor_0603_dims() -> ChipDimensions {
    // 0603 Metric (1608): 1.6mm x 0.8mm x 0.45mm, terminal 0.35mm
    ChipDimensions {
        body_length_nom: 1.60,
        body_length_tol: 0.15,
        body_width_nom: 0.80,
        body_width_tol: 0.15,
        body_height_nom: 0.45,
        body_height_tol: 0.10,
        terminal_length_nom: 0.35,
        terminal_length_tol: 0.15,
    }
}

pub fn standard_resistor_0805_dims() -> ChipDimensions {
    ChipDimensions {
        body_length_nom: 2.00,
        body_length_tol: 0.20,
        body_width_nom: 1.25,
        body_width_tol: 0.20,
        body_height_nom: 0.60,
        body_height_tol: 0.15,
        terminal_length_nom: 0.40,
        terminal_length_tol: 0.20,
    }
}

pub fn standard_resistor_0402_dims() -> ChipDimensions {
    ChipDimensions {
        body_length_nom: 1.00,
        body_length_tol: 0.10,
        body_width_nom: 0.50,
        body_width_tol: 0.10,
        body_height_nom: 0.35,
        body_height_tol: 0.05,
        terminal_length_nom: 0.25,
        terminal_length_tol: 0.10,
    }
}

pub fn standard_resistor_1206_dims() -> ChipDimensions {
    ChipDimensions {
        body_length_nom: 3.20,
        body_length_tol: 0.20,
        body_width_nom: 1.60,
        body_width_tol: 0.20,
        body_height_nom: 0.60,
        body_height_tol: 0.15,
        terminal_length_nom: 0.50,
        terminal_length_tol: 0.25,
    }
}

/// Generates a complete `PcbFootprint` from IPC-7351 calculation for a 2-terminal SMD chip
pub fn generate_ipc_two_terminal_footprint(
    id: usize,
    ref_des: &str,
    value: &str,
    package_name: &str,
    pos_x: f64,
    pos_y: f64,
    calc: &IpcCalculatedPad,
) -> PcbFootprint {
    let mut fp = PcbFootprint::new(id, ref_des, value, package_name, pos_x, pos_y);

    let half_spacing = calc.pad_center_spacing / 2.0;

    // Pad 1 at (-C/2, 0)
    let pad1 = PcbPad {
        number: "1".into(),
        name: "1".into(),
        offset_x: -half_spacing,
        offset_y: 0.0,
        shape: PadShape::Rect {
            width: calc.pad_length_y, // along X
            height: calc.pad_width_x, // along Y
        },
        pad_type: PadType::Smd,
        layer: PcbLayer::TopCopper,
        net: None,
        pin_role: None,
    };

    // Pad 2 at (+C/2, 0)
    let pad2 = PcbPad {
        number: "2".into(),
        name: "2".into(),
        offset_x: half_spacing,
        offset_y: 0.0,
        shape: PadShape::Rect {
            width: calc.pad_length_y,
            height: calc.pad_width_x,
        },
        pad_type: PadType::Smd,
        layer: PcbLayer::TopCopper,
        net: None,
        pin_role: None,
    };

    fp.pads = vec![pad1, pad2];

    // Courtyard rectangle
    let half_cy_w = calc.courtyard_width / 2.0;
    let half_cy_h = calc.courtyard_height / 2.0;
    fp.courtyard = vec![
        (-half_cy_w, -half_cy_h),
        (half_cy_w, -half_cy_h),
        (half_cy_w, half_cy_h),
        (-half_cy_w, half_cy_h),
    ];

    // Silkscreen outline (avoiding pads)
    let half_span_x = calc.overall_span_z / 2.0;
    let half_span_y = calc.pad_width_x / 2.0 + 0.15;
    fp.silkscreen_lines = vec![
        ((-half_span_x, -half_span_y), (half_span_x, -half_span_y)),
        ((-half_span_x, half_span_y), (half_span_x, half_span_y)),
    ];

    fp
}

/// Generates standard 0603 resistor footprint (RESC1608X55)
pub fn generate_resistor_0603(
    id: usize,
    ref_des: &str,
    value: &str,
    pos_x: f64,
    pos_y: f64,
) -> PcbFootprint {
    let dims = standard_resistor_0603_dims();
    let calc = calculate_two_terminal_smd("RESC1608X55", &dims, DensityLevel::Nominal, 0.05, 0.075);
    generate_ipc_two_terminal_footprint(id, ref_des, value, "RESC1608X55", pos_x, pos_y, &calc)
}

/// Generates standard 0603 capacitor footprint (CAPC1608X55)
pub fn generate_capacitor_0603(
    id: usize,
    ref_des: &str,
    value: &str,
    pos_x: f64,
    pos_y: f64,
) -> PcbFootprint {
    let dims = standard_resistor_0603_dims();
    let calc = calculate_two_terminal_smd("CAPC1608X55", &dims, DensityLevel::Nominal, 0.05, 0.075);
    generate_ipc_two_terminal_footprint(id, ref_des, value, "CAPC1608X55", pos_x, pos_y, &calc)
}

/// Generates SOIC-8 footprint
pub fn generate_soic8(
    id: usize,
    ref_des: &str,
    value: &str,
    pos_x: f64,
    pos_y: f64,
) -> PcbFootprint {
    let mut fp = PcbFootprint::new(id, ref_des, value, "SOIC127P600X175-8N", pos_x, pos_y);
    let pitch = 1.27;
    let pad_w = 1.55;
    let pad_h = 0.60;
    let center_x = 2.70; // Pads at +/- 2.70 mm

    // Left side pins 1..4 (top to bottom)
    for i in 0..4 {
        let pin_num = (i + 1).to_string();
        let y = (i as f64 - 1.5) * pitch;
        fp.pads.push(PcbPad::new_smd_rect(
            pin_num,
            -center_x,
            y,
            pad_w,
            pad_h,
            PcbLayer::TopCopper,
        ));
    }

    // Right side pins 5..8 (bottom to top)
    for i in 0..4 {
        let pin_num = (8 - i).to_string();
        let y = (i as f64 - 1.5) * pitch;
        fp.pads.push(PcbPad::new_smd_rect(
            pin_num,
            center_x,
            y,
            pad_w,
            pad_h,
            PcbLayer::TopCopper,
        ));
    }

    // Courtyard
    fp.courtyard = vec![(-3.8, -2.8), (3.8, -2.8), (3.8, 2.8), (-3.8, 2.8)];

    // Silkscreen
    fp.silkscreen_lines = vec![
        ((-2.0, -2.5), (2.0, -2.5)),
        ((-2.0, 2.5), (2.0, 2.5)),
        ((-2.0, -2.5), (-2.0, -2.0)), // Pin 1 indicator notch
    ];

    fp
}

/// Generates a 3-pin SOT-23 footprint (0.95 mm pitch) for small regulators and MOSFETs.
///
/// The schematic model for `VoltageRegulator`/`Mosfet` exposes three logical pins; using a
/// 2-pad 0603 fallback silently dropped the third net. SOT-23 keeps all three pads present.
pub fn generate_sot23(
    id: usize,
    ref_des: &str,
    value: &str,
    pos_x: f64,
    pos_y: f64,
) -> PcbFootprint {
    let mut fp = PcbFootprint::new(id, ref_des, value, "SOT95P280X145-3N", pos_x, pos_y);

    // Pads 1 and 2 on the left edge, pad 3 centred on the right edge.
    fp.pads.push(PcbPad::new_smd_rect(
        "1",
        -1.10,
        -0.95,
        1.00,
        0.60,
        PcbLayer::TopCopper,
    ));
    fp.pads.push(PcbPad::new_smd_rect(
        "2",
        -1.10,
        0.95,
        1.00,
        0.60,
        PcbLayer::TopCopper,
    ));
    fp.pads.push(PcbPad::new_smd_rect(
        "3",
        1.10,
        0.0,
        1.00,
        0.60,
        PcbLayer::TopCopper,
    ));

    fp.courtyard = vec![(-1.85, -1.55), (1.85, -1.55), (1.85, 1.55), (-1.85, 1.55)];
    // Keep silkscreen 0.10 mm clear of every pad edge so KiCad does not flag
    // silk_over_copper.
    fp.silkscreen_lines = vec![
        ((-0.50, -1.10), (0.50, -1.10)),
        ((-0.50, 1.10), (0.50, 1.10)),
        ((-0.50, -1.10), (-0.50, 1.10)),
    ];

    fp
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    pub fn test_ipc7351_resistor_0603_pad_geometry_matches_reference() {
        let dims = standard_resistor_0603_dims();
        let calc =
            calculate_two_terminal_smd("RESC1608X55", &dims, DensityLevel::Nominal, 0.05, 0.075);

        // IPC-7351B nominal reference values for 0603 (1608 Metric):
        // Pad Width X: ~0.80 - 0.95 mm (0.90 mm nominal)
        // Pad Length Y: ~0.80 - 0.95 mm (0.90 mm nominal)
        // Pad Center Spacing C: ~1.60 mm
        // Overall Span Z: ~2.40 - 2.60 mm
        assert!(
            (calc.pad_width_x - 0.90).abs() <= 0.10,
            "Calculated pad width {:.2} mm should match reference 0.90 mm within 0.10 mm",
            calc.pad_width_x
        );
        assert!(
            (calc.pad_length_y - 0.90).abs() <= 0.10,
            "Calculated pad length {:.2} mm should match reference 0.90 mm within 0.10 mm",
            calc.pad_length_y
        );
        assert!(
            (calc.pad_center_spacing - 1.60).abs() <= 0.10,
            "Calculated pad center spacing {:.2} mm should match reference 1.60 mm within 0.10 mm",
            calc.pad_center_spacing
        );
        assert!(
            (calc.overall_span_z - 2.50).abs() <= 0.15,
            "Calculated span Z {:.2} mm should match reference 2.50 mm within 0.15 mm",
            calc.overall_span_z
        );

        let fp = generate_resistor_0603(1, "R1", "10k", 50.0, 50.0);
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[0].number, "1");
        assert_eq!(fp.pads[1].number, "2");
        assert!((fp.pads[0].offset_x + 0.80).abs() <= 0.10);
        assert!((fp.pads[1].offset_x - 0.80).abs() <= 0.10);
    }
}

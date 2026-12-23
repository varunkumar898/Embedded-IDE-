//! Footprint and pad definitions for PCB design.

use crate::geometry::{Point2D, Rect2D};
use crate::layer::PcbLayer;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PadShape {
    Rect { width: f64, height: f64 },
    Circle { diameter: f64 },
    Oval { width: f64, height: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PadType {
    Smd,
    ThroughHole { drill_diameter: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbPad {
    pub number: String,
    pub name: String,
    pub offset_x: f64, // mm relative to footprint origin
    pub offset_y: f64, // mm relative to footprint origin
    pub shape: PadShape,
    pub pad_type: PadType,
    pub layer: PcbLayer,
    pub net: Option<String>,
    pub pin_role: Option<String>, // e.g., "USART1_TX", "SPI1_SCK", "GND"
}

impl PcbPad {
    pub fn new_smd_rect(
        number: impl Into<String>,
        offset_x: f64,
        offset_y: f64,
        width: f64,
        height: f64,
        layer: PcbLayer,
    ) -> Self {
        let num_str = number.into();
        Self {
            name: num_str.clone(),
            number: num_str,
            offset_x,
            offset_y,
            shape: PadShape::Rect { width, height },
            pad_type: PadType::Smd,
            layer,
            net: None,
            pin_role: None,
        }
    }

    pub fn new_th_circle(
        number: impl Into<String>,
        offset_x: f64,
        offset_y: f64,
        diameter: f64,
        drill_diameter: f64,
    ) -> Self {
        let num_str = number.into();
        Self {
            name: num_str.clone(),
            number: num_str,
            offset_x,
            offset_y,
            shape: PadShape::Circle { diameter },
            pad_type: PadType::ThroughHole { drill_diameter },
            layer: PcbLayer::TopCopper,
            net: None,
            pin_role: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PcbFootprint {
    pub id: usize,
    pub ref_des: String,
    pub value: String,
    pub package_name: String,
    pub pos_x: f64,        // Board X coordinate in mm
    pub pos_y: f64,        // Board Y coordinate in mm
    pub rotation_deg: f64, // Clockwise rotation in degrees
    #[serde(default)]
    pub is_bottom: bool, // True when flipped to B.Cu (KiCad F.Cu <-> B.Cu)
    pub pads: Vec<PcbPad>,
    pub courtyard: Vec<(f64, f64)>, // Polygon offsets relative to footprint center
    pub silkscreen_lines: Vec<((f64, f64), (f64, f64))>, // Line offsets relative to center
}

impl PcbFootprint {
    pub fn new(
        id: usize,
        ref_des: impl Into<String>,
        value: impl Into<String>,
        package_name: impl Into<String>,
        pos_x: f64,
        pos_y: f64,
    ) -> Self {
        Self {
            id,
            ref_des: ref_des.into(),
            value: value.into(),
            package_name: package_name.into(),
            pos_x,
            pos_y,
            rotation_deg: 0.0,
            is_bottom: false,
            pads: Vec::new(),
            courtyard: Vec::new(),
            silkscreen_lines: Vec::new(),
        }
    }

    /// Compute absolute board position of a pad after footprint placement and rotation
    pub fn pad_absolute_position(&self, pad: &PcbPad) -> Point2D {
        let center = Point2D::new(self.pos_x, self.pos_y);
        let unrotated = Point2D::new(self.pos_x + pad.offset_x, self.pos_y + pad.offset_y);
        unrotated.rotate_around_kicad(center, self.rotation_deg)
    }

    /// Find pad by number
    pub fn find_pad(&self, number: &str) -> Option<&PcbPad> {
        self.pads.iter().find(|p| p.number == number)
    }

    pub fn find_pad_mut(&mut self, number: &str) -> Option<&mut PcbPad> {
        self.pads.iter_mut().find(|p| p.number == number)
    }

    /// Rotate footprint by 90 degrees clockwise
    pub fn rotate_90(&mut self) {
        self.rotation_deg = (self.rotation_deg + 90.0) % 360.0;
    }

    /// Flip footprint between Top (F.Cu) and Bottom (B.Cu) board sides, matching KiCad's `FOOTPRINT::Flip`.
    /// Mirrors local X coordinates and flips SMD pad layers (F.Cu <-> B.Cu) so physical pinout remains valid.
    pub fn flip_board_side(&mut self) {
        self.is_bottom = !self.is_bottom;
        for pad in &mut self.pads {
            pad.offset_x = -pad.offset_x;
            if matches!(pad.pad_type, PadType::Smd) {
                pad.layer = pad.layer.flip_side();
            }
        }
        for (cx, _) in &mut self.courtyard {
            *cx = -*cx;
        }
        for ((x1, _), (x2, _)) in &mut self.silkscreen_lines {
            *x1 = -*x1;
            *x2 = -*x2;
        }
    }

    /// Calculate bounding box enclosing all pads and courtyard
    pub fn bounding_box(&self) -> Rect2D {
        if self.pads.is_empty() && self.courtyard.is_empty() {
            return Rect2D::from_center_size(Point2D::new(self.pos_x, self.pos_y), 2.0, 2.0);
        }
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for p in &self.pads {
            let pos = self.pad_absolute_position(p);
            let (w, h) = match p.shape {
                PadShape::Rect { width, height } | PadShape::Oval { width, height } => {
                    (width, height)
                }
                PadShape::Circle { diameter } => (diameter, diameter),
            };
            min_x = min_x.min(pos.x - w / 2.0);
            max_x = max_x.max(pos.x + w / 2.0);
            min_y = min_y.min(pos.y - h / 2.0);
            max_y = max_y.max(pos.y + h / 2.0);
        }

        for &(cx, cy) in &self.courtyard {
            let abs_x = self.pos_x + cx;
            let abs_y = self.pos_y + cy;
            min_x = min_x.min(abs_x);
            max_x = max_x.max(abs_x);
            min_y = min_y.min(abs_y);
            max_y = max_y.max(abs_y);
        }

        Rect2D::new(min_x, min_y, max_x, max_y)
    }
}

#[cfg(test)]
mod rotation_tests {
    use super::*;

    fn probe(rotation_deg: f64) -> PcbFootprint {
        let mut fp = PcbFootprint::new(1, "J5", "AUDIT", "AUDIT_PAD", 20.0, 10.0);
        fp.rotation_deg = rotation_deg;
        fp.pads.push(PcbPad::new_smd_rect(
            "1",
            4.0,
            0.0,
            2.0,
            2.0,
            PcbLayer::TopCopper,
        ));
        fp
    }

    /// Step 0 known answer: real KiCad Gerber flashed J5 pad 1 at `X20 Y-6`
    /// (Gerber Y-up), i.e. board (20, 6) for footprint (20,10) rot 90 with local
    /// offset (4,0). The app previously produced (20,14).
    #[test]
    fn test_pad_rotation_matches_kicad_gerber_known_answer() {
        let fp90 = probe(90.0);
        let p90 = fp90.pad_absolute_position(&fp90.pads[0]);
        assert!((p90.x - 20.0).abs() < 1e-9, "x={}", p90.x);
        assert!((p90.y - 6.0).abs() < 1e-9, "y={}", p90.y);

        // 270 is the opposite quadrant: local +X maps to +Y in board space.
        let fp270 = probe(270.0);
        let p270 = fp270.pad_absolute_position(&fp270.pads[0]);
        assert!((p270.x - 20.0).abs() < 1e-9, "x={}", p270.x);
        assert!((p270.y - 14.0).abs() < 1e-9, "y={}", p270.y);

        // A non-orthogonal angle catches a sign error that 0/180 would hide.
        let fp45 = probe(45.0);
        let p45 = fp45.pad_absolute_position(&fp45.pads[0]);
        let d = 4.0 * std::f64::consts::FRAC_1_SQRT_2;
        assert!((p45.x - (20.0 + d)).abs() < 1e-9, "x={}", p45.x);
        assert!((p45.y - (10.0 - d)).abs() < 1e-9, "y={}", p45.y);
    }

    /// The generic geometry primitive must stay standard math; the KiCad
    /// conversion is applied explicitly by `rotate_around_kicad`.
    #[test]
    fn test_rotate_around_stays_standard_math() {
        let p = Point2D::new(1.0, 0.0).rotate_around(Point2D::ZERO, std::f64::consts::FRAC_PI_2);
        assert!(p.x.abs() < 1e-9, "x={}", p.x);
        assert!((p.y - 1.0).abs() < 1e-9, "y={}", p.y);
    }
}

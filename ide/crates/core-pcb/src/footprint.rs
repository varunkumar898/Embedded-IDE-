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
            pads: Vec::new(),
            courtyard: Vec::new(),
            silkscreen_lines: Vec::new(),
        }
    }

    /// Compute absolute board position of a pad after footprint placement and rotation
    pub fn pad_absolute_position(&self, pad: &PcbPad) -> Point2D {
        let center = Point2D::new(self.pos_x, self.pos_y);
        let unrotated = Point2D::new(self.pos_x + pad.offset_x, self.pos_y + pad.offset_y);
        let rad = self.rotation_deg.to_radians();
        unrotated.rotate_around(center, rad)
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

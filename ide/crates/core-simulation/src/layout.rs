//! Layout and label collision resolution engine for schematic components.
//!
//! Provides deterministic collision detection and placement for component labels,
//! pin labels, and status annotations to guarantee zero pairwise overlaps.

/// 2D Axis-Aligned Bounding Box
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoundingBox {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl BoundingBox {
    pub fn new(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    pub fn from_center_size(center_x: f32, center_y: f32, width: f32, height: f32) -> Self {
        let hw = width * 0.5;
        let hh = height * 0.5;
        Self {
            min_x: center_x - hw,
            min_y: center_y - hh,
            max_x: center_x + hw,
            max_y: center_y + hh,
        }
    }

    pub fn from_left_center(left_x: f32, center_y: f32, width: f32, height: f32) -> Self {
        let hh = height * 0.5;
        Self {
            min_x: left_x,
            min_y: center_y - hh,
            max_x: left_x + width,
            max_y: center_y + hh,
        }
    }

    pub fn from_right_center(right_x: f32, center_y: f32, width: f32, height: f32) -> Self {
        let hh = height * 0.5;
        Self {
            min_x: right_x - width,
            min_y: center_y - hh,
            max_x: right_x,
            max_y: center_y + hh,
        }
    }

    pub fn width(&self) -> f32 {
        (self.max_x - self.min_x).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.max_y - self.min_y).max(0.0)
    }

    /// Check if this bounding box intersects another with an optional padding margin
    pub fn intersects(&self, other: &BoundingBox, margin: f32) -> bool {
        !(self.max_x + margin <= other.min_x - margin
            || self.min_x - margin >= other.max_x + margin
            || self.max_y + margin <= other.min_y - margin
            || self.min_y - margin >= other.max_y + margin)
    }

    /// Check if this bounding box contains a point
    pub fn contains_point(&self, x: f32, y: f32) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
}

/// A placed text label with bounding box
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedLabel {
    pub id: String,
    pub text: String,
    pub font_size: f32,
    pub pos_x: f32,
    pub pos_y: f32,
    pub align: LabelAlignment,
    pub bounds: BoundingBox,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelAlignment {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

/// Layout specification for a microcontroller symbol
#[derive(Debug, Clone, PartialEq)]
pub struct McuSymbolLayout {
    pub symbol_width: f32,
    pub symbol_height: f32,
    pub center_labels: Vec<PlacedLabel>,
    pub pin_layouts: Vec<PinLabelLayout>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PinLabelLayout {
    pub pin_id: usize,
    pub pin_name: String,
    pub pin_x: f32,
    pub pin_y: f32,
    pub label: PlacedLabel,
}

/// Estimate text dimensions based on character count and font size
pub fn estimate_text_size(text: &str, font_size: f32) -> (f32, f32) {
    let char_w = font_size * 0.58;
    let width = (text.len() as f32 * char_w).max(8.0);
    let height = font_size * 1.25;
    (width, height)
}

/// Collision prevention layout engine
pub struct SymbolLayoutEngine;

impl SymbolLayoutEngine {
    /// Compute dynamic, collision-free layout for an MCU symbol.
    ///
    /// The layout dynamically sizes the MCU body based on pin count, pin label lengths,
    /// and central annotations, ensuring that pin labels on left and right never collide
    /// with central annotations or each other.
    pub fn layout_mcu(
        part_number: &str,
        sysclk_mhz: f64,
        status_line: &str,
        left_pins: &[(usize, &str)],
        right_pins: &[(usize, &str)],
    ) -> McuSymbolLayout {
        // Calculate max pin label width on left and right
        let mut max_left_w: f32 = 0.0;
        for &(_, name) in left_pins {
            let (w, _) = estimate_text_size(name, 9.0);
            if w > max_left_w {
                max_left_w = w;
            }
        }

        let mut max_right_w: f32 = 0.0;
        for &(_, name) in right_pins {
            let (w, _) = estimate_text_size(name, 9.0);
            if w > max_right_w {
                max_right_w = w;
            }
        }

        // Center labels text sizes
        let (center_title_w, center_title_h) = estimate_text_size(part_number, 11.5);
        let clock_str = format!("SYSCLK: {:.0} MHz ⚙", sysclk_mhz);
        let (clock_w, clock_h) = estimate_text_size(&clock_str, 9.5);
        let (status_w, status_h) = estimate_text_size(status_line, 8.5);

        let max_center_w = center_title_w.max(clock_w).max(status_w);

        // Required symbol width to prevent collisions:
        // Left Pin Label (offset 8 + max_left_w) + Safe Gap (24) + Center Width + Safe Gap (24) + Right Pin Label (max_right_w + offset 8)
        let min_required_w = (max_left_w + 12.0) + (max_right_w + 12.0) + max_center_w + 50.0;
        let symbol_width = min_required_w.max(220.0);

        // Required symbol height:
        let max_pins_per_side = left_pins.len().max(right_pins.len()).max(4);
        let pin_spacing = 26.0_f32;
        let pins_height = (max_pins_per_side as f32) * pin_spacing;
        let center_content_h = center_title_h + clock_h + status_h + 36.0;
        let symbol_height = pins_height.max(center_content_h).max(140.0);

        // Position central labels vertically with non-overlapping spacing
        let cy_title = -20.0;
        let cy_clock = 4.0;
        let cy_status = 26.0;

        let title_bounds =
            BoundingBox::from_center_size(0.0, cy_title, center_title_w + 6.0, center_title_h);
        let clock_bounds =
            BoundingBox::from_center_size(0.0, cy_clock, clock_w + 8.0, clock_h + 4.0);
        let status_bounds = BoundingBox::from_center_size(0.0, cy_status, status_w + 4.0, status_h);

        let center_labels = vec![
            PlacedLabel {
                id: "part_number".into(),
                text: part_number.into(),
                font_size: 11.5,
                pos_x: 0.0,
                pos_y: cy_title,
                align: LabelAlignment::Center,
                bounds: title_bounds,
            },
            PlacedLabel {
                id: "clock".into(),
                text: clock_str,
                font_size: 9.5,
                pos_x: 0.0,
                pos_y: cy_clock,
                align: LabelAlignment::Center,
                bounds: clock_bounds,
            },
            PlacedLabel {
                id: "status".into(),
                text: status_line.into(),
                font_size: 8.5,
                pos_x: 0.0,
                pos_y: cy_status,
                align: LabelAlignment::Center,
                bounds: status_bounds,
            },
        ];

        // Position pins and pin labels
        let mut pin_layouts = Vec::new();
        let half_w = symbol_width * 0.5;

        // Left pins
        let num_left = left_pins.len();
        let left_start_y = -((num_left as f32 - 1.0) * pin_spacing) * 0.5;
        for (i, &(pin_id, name)) in left_pins.iter().enumerate() {
            let py = left_start_y + (i as f32 * pin_spacing);
            let px = -half_w;
            let (pw, ph) = estimate_text_size(name, 8.5);
            let label_x = px + 10.0;
            let label_bounds = BoundingBox::from_left_center(label_x, py, pw, ph);

            pin_layouts.push(PinLabelLayout {
                pin_id,
                pin_name: name.into(),
                pin_x: px,
                pin_y: py,
                label: PlacedLabel {
                    id: format!("pin_{}", pin_id),
                    text: name.into(),
                    font_size: 8.5,
                    pos_x: label_x,
                    pos_y: py,
                    align: LabelAlignment::Left,
                    bounds: label_bounds,
                },
            });
        }

        // Right pins
        let num_right = right_pins.len();
        let right_start_y = -((num_right as f32 - 1.0) * pin_spacing) * 0.5;
        for (i, &(pin_id, name)) in right_pins.iter().enumerate() {
            let py = right_start_y + (i as f32 * pin_spacing);
            let px = half_w;
            let (pw, ph) = estimate_text_size(name, 8.5);
            let label_x = px - 10.0;
            let label_bounds = BoundingBox::from_right_center(label_x, py, pw, ph);

            pin_layouts.push(PinLabelLayout {
                pin_id,
                pin_name: name.into(),
                pin_x: px,
                pin_y: py,
                label: PlacedLabel {
                    id: format!("pin_{}", pin_id),
                    text: name.into(),
                    font_size: 8.5,
                    pos_x: label_x,
                    pos_y: py,
                    align: LabelAlignment::Right,
                    bounds: label_bounds,
                },
            });
        }

        McuSymbolLayout {
            symbol_width,
            symbol_height,
            center_labels,
            pin_layouts,
        }
    }

    /// Check for any pairwise overlap among all placed labels in the symbol layout.
    /// Returns a list of colliding pairs (if any).
    pub fn find_all_pairwise_overlaps(
        layout: &McuSymbolLayout,
        margin: f32,
    ) -> Vec<(String, String)> {
        let mut all_labels = Vec::new();
        for l in &layout.center_labels {
            all_labels.push(l);
        }
        for p in &layout.pin_layouts {
            all_labels.push(&p.label);
        }

        let mut collisions = Vec::new();
        for i in 0..all_labels.len() {
            for j in (i + 1)..all_labels.len() {
                if all_labels[i]
                    .bounds
                    .intersects(&all_labels[j].bounds, margin)
                {
                    collisions.push((all_labels[i].id.clone(), all_labels[j].id.clone()));
                }
            }
        }
        collisions
    }

    /// Resolve layout for passive components (Resistor, Capacitor, Inductor, etc.)
    pub fn layout_passive_labels(
        ref_des: &str,
        value_str: &str,
        rotation_deg: i32,
        comp_half_size: (f32, f32),
    ) -> (PlacedLabel, PlacedLabel) {
        let (rw, rh) = estimate_text_size(ref_des, 11.0);
        let (vw, vh) = estimate_text_size(value_str, 10.5);

        let (rx, ry, vx, vy) = match rotation_deg % 360 {
            90 | 270 => {
                // Rotated vertically: place RefDes to the left, Value to the right
                let offset_x = (comp_half_size.0 + 8.0).max(18.0);
                (-offset_x - rw * 0.5, 0.0, offset_x + vw * 0.5, 0.0)
            }
            _ => {
                // Horizontal: RefDes above, Value below
                let offset_y = (comp_half_size.1 + 8.0).max(18.0);
                (0.0, -offset_y - rh * 0.5, 0.0, offset_y + vh * 0.5)
            }
        };

        let ref_bounds = BoundingBox::from_center_size(rx, ry, rw, rh);
        let val_bounds = BoundingBox::from_center_size(vx, vy, vw, vh);

        (
            PlacedLabel {
                id: "ref_des".into(),
                text: ref_des.into(),
                font_size: 11.0,
                pos_x: rx,
                pos_y: ry,
                align: LabelAlignment::Center,
                bounds: ref_bounds,
            },
            PlacedLabel {
                id: "value".into(),
                text: value_str.into(),
                font_size: 10.5,
                pos_x: vx,
                pos_y: vy,
                align: LabelAlignment::Center,
                bounds: val_bounds,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcu_symbol_layout_zero_pairwise_overlap() {
        let left_pins = vec![
            (0, "VDD"),
            (1, "NRST"),
            (2, "PA2/USART2_TX"),
            (3, "PA3/USART2_RX"),
        ];
        let right_pins = vec![
            (4, "GND"),
            (5, "PA5/TIM2_CH1"),
            (6, "PA6/SPI1_MISO"),
            (7, "PA7/SPI1_MOSI"),
        ];

        let layout = SymbolLayoutEngine::layout_mcu(
            "STM32F401RE",
            84.0,
            "Protocol Output Active",
            &left_pins,
            &right_pins,
        );

        let collisions = SymbolLayoutEngine::find_all_pairwise_overlaps(&layout, 2.0);
        assert!(
            collisions.is_empty(),
            "Expected 0 pairwise overlaps in MCU layout, found {:?}. Symbol width: {}, height: {}",
            collisions,
            layout.symbol_width,
            layout.symbol_height
        );
        assert!(
            layout.symbol_width >= 220.0,
            "Symbol width should be >= 220, got {}",
            layout.symbol_width
        );
    }

    #[test]
    fn test_mcu_symbol_layout_scales_with_long_labels() {
        let left_pins = vec![
            (0, "VDD_3V3_MAIN"),
            (1, "NRST_SYSTEM_RESET"),
            (2, "PA2/USART2_TX_DEBUG_SERIAL"),
            (3, "PA3/USART2_RX_DEBUG_SERIAL"),
        ];
        let right_pins = vec![
            (4, "GND_ANALOG_CLEAN"),
            (5, "PA5/TIM2_CH1_PWM_MOTOR"),
            (6, "PA6/SPI1_MISO_FLASH_MEMORY"),
            (7, "PA7/SPI1_MOSI_FLASH_MEMORY"),
        ];

        let layout = SymbolLayoutEngine::layout_mcu(
            "STM32F401RE_EXTENDED",
            128.0,
            "High-Speed Overclocked Active",
            &left_pins,
            &right_pins,
        );

        let collisions = SymbolLayoutEngine::find_all_pairwise_overlaps(&layout, 1.0);
        assert!(
            collisions.is_empty(),
            "Expected 0 pairwise overlaps with long labels, found {:?}",
            collisions
        );
        // Symbol width must expand to accommodate long pin labels
        assert!(
            layout.symbol_width > 260.0,
            "Symbol width must dynamically expand, got {}",
            layout.symbol_width
        );
    }

    #[test]
    fn test_passive_labels_no_overlap() {
        let (ref_l, val_l) =
            SymbolLayoutEngine::layout_passive_labels("R1", "4.7k", 0, (15.0, 10.0));
        assert!(
            !ref_l.bounds.intersects(&val_l.bounds, 2.0),
            "Horizontal resistor labels should not overlap"
        );

        let (ref_l90, val_l90) =
            SymbolLayoutEngine::layout_passive_labels("R1", "4.7k", 90, (10.0, 15.0));
        assert!(
            !ref_l90.bounds.intersects(&val_l90.bounds, 2.0),
            "Vertical resistor labels should not overlap"
        );
    }
}

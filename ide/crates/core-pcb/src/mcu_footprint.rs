//! Microcontroller Footprint Generator.
//!
//! Directly reuses the `core-device-db` registry (`ChipFamilyRegistry`, `PinDescriptor`)
//! and simulation module's `McuConfig` to synthesize exact footprint land patterns
//! with physical pad positions, pin 1 orientation, and real hardware alternate function role labels.

use crate::footprint::{PadShape, PadType, PcbFootprint, PcbPad};
use crate::layer::PcbLayer;
use core_device_db::family::ChipFamilyRegistry;
use core_simulation::components::McuConfig;
use std::collections::HashMap;

/// Generates an accurate footprint for an MCU by querying the device database registry
pub fn generate_mcu_footprint(
    id: usize,
    ref_des: &str,
    part_number: &str,
    pos_x: f64,
    pos_y: f64,
    mcu_config: Option<&McuConfig>,
) -> PcbFootprint {
    let part_upper = part_number.to_uppercase();
    if part_upper.contains("ESP32") {
        generate_esp32_qfn48(id, ref_des, part_number, pos_x, pos_y, mcu_config)
    } else {
        // Default STM32F4 / STM32F0 / STM32F1 LQFP64
        generate_lqfp64(id, ref_des, part_number, pos_x, pos_y, mcu_config)
    }
}

/// Generates an LQFP-64 (10x10 mm body, 12x12 mm lead span, 0.5 mm pitch, 64 pins)
/// matching STMicroelectronics JEDEC MS-026 BCD standard.
pub fn generate_lqfp64(
    id: usize,
    ref_des: &str,
    part_number: &str,
    pos_x: f64,
    pos_y: f64,
    mcu_config: Option<&McuConfig>,
) -> PcbFootprint {
    let mut fp = PcbFootprint::new(
        id,
        ref_des,
        part_number,
        "QFP50P1200X1200X160-64N (LQFP64)",
        pos_x,
        pos_y,
    );

    let registry = ChipFamilyRegistry::new();
    let family = registry.find_family_for_part(part_number);
    let pin_descriptors = family.map(|f| f.pins(part_number)).unwrap_or_default();

    // Map package_position -> PinDescriptor
    let desc_by_pos: HashMap<u32, &core_device_db::PinDescriptor> = pin_descriptors
        .iter()
        .map(|p| (p.package_position, p))
        .collect();

    let pitch = 0.50; // mm
    let pad_w_along_lead = 1.20; // mm
    let pad_w_across_lead = 0.30; // mm
    let center_dist = 5.70; // mm from center to pad center

    // Side 1: Bottom edge (Pins 1..16, moving left to right)
    for i in 0..16 {
        let pin_num = i + 1;
        let x = (i as f64 - 7.5) * pitch;
        let y = center_dist;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_across_lead,
            pad_w_along_lead,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 2: Right edge (Pins 17..32, moving bottom to top)
    for i in 0..16 {
        let pin_num = 17 + i;
        let x = center_dist;
        let y = (7.5 - i as f64) * pitch;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_along_lead,
            pad_w_across_lead,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 3: Top edge (Pins 33..48, moving right to left)
    for i in 0..16 {
        let pin_num = 33 + i;
        let x = (7.5 - i as f64) * pitch;
        let y = -center_dist;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_across_lead,
            pad_w_along_lead,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 4: Left edge (Pins 49..64, moving top to bottom)
    for i in 0..16 {
        let pin_num = 49 + i;
        let x = -center_dist;
        let y = (i as f64 - 7.5) * pitch;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_along_lead,
            pad_w_across_lead,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Courtyard (13.5 x 13.5 mm boundary)
    fp.courtyard = vec![(-6.75, -6.75), (6.75, -6.75), (6.75, 6.75), (-6.75, 6.75)];

    // Silkscreen outline (5.0 x 5.0 mm plastic body outline with pin-1 notch at bottom-left)
    fp.silkscreen_lines = vec![
        ((-4.5, 4.8), (4.8, 4.8)),
        ((4.8, 4.8), (4.8, -4.8)),
        ((4.8, -4.8), (-4.8, -4.8)),
        ((-4.8, -4.8), (-4.8, 4.5)),
        ((-4.8, 4.5), (-4.5, 4.8)), // Pin 1 chamfer
        ((-5.4, 4.0), (-5.4, 4.0)), // Pin 1 dot
    ];

    fp
}

/// Generates a QFN-48 (7x7 mm body, 0.5 mm pitch, 48 pins + center thermal pad) for ESP32
pub fn generate_esp32_qfn48(
    id: usize,
    ref_des: &str,
    part_number: &str,
    pos_x: f64,
    pos_y: f64,
    mcu_config: Option<&McuConfig>,
) -> PcbFootprint {
    let mut fp = PcbFootprint::new(
        id,
        ref_des,
        part_number,
        "QFN50P700X700X90-49N (QFN48-EP)",
        pos_x,
        pos_y,
    );

    let registry = ChipFamilyRegistry::new();
    let family = registry.find_family_for_part(part_number);
    let pin_descriptors = family.map(|f| f.pins(part_number)).unwrap_or_default();

    let desc_by_pos: HashMap<u32, &core_device_db::PinDescriptor> = pin_descriptors
        .iter()
        .map(|p| (p.package_position, p))
        .collect();

    let pitch = 0.50;
    let pad_w_along = 0.80;
    let pad_w_across = 0.25;
    let center_dist = 3.40;

    // 12 pins per side = 48 pins total
    // Side 1: Bottom edge (Pins 1..12)
    for i in 0..12 {
        let pin_num = i + 1;
        let x = (i as f64 - 5.5) * pitch;
        let y = center_dist;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_across,
            pad_w_along,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 2: Right edge (Pins 13..24)
    for i in 0..12 {
        let pin_num = 13 + i;
        let x = center_dist;
        let y = (5.5 - i as f64) * pitch;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_along,
            pad_w_across,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 3: Top edge (Pins 25..36)
    for i in 0..12 {
        let pin_num = 25 + i;
        let x = (5.5 - i as f64) * pitch;
        let y = -center_dist;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_across,
            pad_w_along,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Side 4: Left edge (Pins 37..48)
    for i in 0..12 {
        let pin_num = 37 + i;
        let x = -center_dist;
        let y = (i as f64 - 5.5) * pitch;
        let (name, role) = resolve_pin_meta(pin_num as u32, &desc_by_pos, mcu_config);
        let mut pad = PcbPad::new_smd_rect(
            pin_num.to_string(),
            x,
            y,
            pad_w_along,
            pad_w_across,
            PcbLayer::TopCopper,
        );
        pad.name = name;
        pad.pin_role = role;
        fp.pads.push(pad);
    }

    // Center Thermal Pad (EP)
    let ep_pad = PcbPad {
        number: "49".into(),
        name: "EP / GND".into(),
        offset_x: 0.0,
        offset_y: 0.0,
        shape: PadShape::Rect {
            width: 4.5,
            height: 4.5,
        },
        pad_type: PadType::Smd,
        layer: PcbLayer::TopCopper,
        net: Some("0".into()),
        pin_role: Some("GND".into()),
    };
    fp.pads.push(ep_pad);

    // Courtyard
    fp.courtyard = vec![(-4.2, -4.2), (4.2, -4.2), (4.2, 4.2), (-4.2, 4.2)];

    // Silkscreen
    fp.silkscreen_lines = vec![
        ((-3.2, 3.5), (3.5, 3.5)),
        ((3.5, 3.5), (3.5, -3.5)),
        ((3.5, -3.5), (-3.5, -3.5)),
        ((-3.5, -3.5), (-3.5, 3.2)),
        ((-3.5, 3.2), (-3.2, 3.5)),
    ];

    fp
}

fn resolve_pin_meta(
    pos: u32,
    desc_by_pos: &HashMap<u32, &core_device_db::PinDescriptor>,
    mcu_config: Option<&McuConfig>,
) -> (String, Option<String>) {
    if let Some(desc) = desc_by_pos.get(&pos) {
        let pin_name = desc.pin_name.clone();

        // Check if McuConfig has an explicit assignment for this pin
        let role = if let Some(cfg) = mcu_config {
            if let Some(assigned) = cfg.pin_assignments.get(&pin_name) {
                Some(assigned.clone())
            } else if !desc.alternate_functions.is_empty() {
                Some(desc.alternate_functions[0].function_name.clone())
            } else {
                Some(desc.default_function.clone())
            }
        } else if !desc.alternate_functions.is_empty() {
            Some(desc.alternate_functions[0].function_name.clone())
        } else {
            Some(desc.default_function.clone())
        };

        (pin_name, role)
    } else {
        (format!("Pin_{}", pos), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_mcu_footprint_generation_from_registry_labels() {
        let mut cfg = McuConfig {
            part_number: "STM32F401RE".into(),
            ..Default::default()
        };
        cfg.pin_assignments.insert("PA9".into(), "USART1_TX".into());
        cfg.pin_assignments
            .insert("PA10".into(), "USART1_RX".into());

        let fp = generate_mcu_footprint(1, "U1", "STM32F401RE", 50.0, 50.0, Some(&cfg));

        assert_eq!(fp.pads.len(), 64);
        assert_eq!(fp.package_name, "QFP50P1200X1200X160-64N (LQFP64)");

        // Pin 42 is PA9 (USART1_TX) on STM32F401 LQFP64
        let pad42 = fp.find_pad("42").expect("Pad 42 should exist");
        assert_eq!(pad42.name, "PA9");
        assert_eq!(pad42.pin_role, Some("USART1_TX".into()));

        // Pin 43 is PA10 (USART1_RX)
        let pad43 = fp.find_pad("43").expect("Pad 43 should exist");
        assert_eq!(pad43.name, "PA10");
        assert_eq!(pad43.pin_role, Some("USART1_RX".into()));

        // Pin 1 is VBAT
        let pad1 = fp.find_pad("1").expect("Pad 1 should exist");
        assert_eq!(pad1.name, "VBAT");
    }

    #[test]
    pub fn test_stm32f030r8_mcu_footprint_generation() {
        let fp = generate_mcu_footprint(1, "U1", "STM32F030R8", 50.0, 50.0, None);
        assert_eq!(fp.pads.len(), 64);
        let pad16 = fp.find_pad("16").expect("Pad 16 should exist");
        assert_eq!(pad16.name, "PA2");
    }

    #[test]
    pub fn test_esp32_qfn48_footprint_generation() {
        let fp = generate_mcu_footprint(1, "U1", "ESP32", 50.0, 50.0, None);
        // 48 pads + 1 thermal pad = 49 pads
        assert_eq!(fp.pads.len(), 49);
        assert_eq!(fp.pads.last().unwrap().number, "49");
    }
}

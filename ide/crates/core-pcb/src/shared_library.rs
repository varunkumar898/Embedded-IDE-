//! Unified Component and Footprint Library.
//!
//! Provides a single shared component catalog for both **Simulation Mode**
//! and **PCB Design Mode**, properly distinguishing:
//! 1. **KiCad Symbols** (CC-BY-SA 4.0)
//! 2. **KiCad Footprints** (CC-BY-SA 4.0)
//! 3. **Curated Parts** (Manufacturer sourcing, verified dimensions & datasheets)
//!
//! Licensed under Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0).

use crate::curated_library::{CuratedComponent, CuratedLibrary};
use crate::footprint::PcbFootprint;
use crate::kicad_parser::parse_kicad_mod;
use crate::kicad_sym_parser::{parse_kicad_sym, KiCadSymbol};
use serde::{Deserialize, Serialize};

/// Provenance and licensing origin of a component or footprint
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibrarySource {
    /// Official KiCad Schematic Symbol (CC-BY-SA 4.0)
    KiCadSymbol,
    /// Official KiCad PCB Footprint (CC-BY-SA 4.0)
    KiCadFootprint,
    /// Verified Manufacturer Sourced Component (IPC-7351 / Sourcing DB)
    CuratedPart,
}

impl LibrarySource {
    pub fn badge_text(&self) -> &'static str {
        match self {
            Self::KiCadSymbol | Self::KiCadFootprint => "CC-BY-SA 4.0",
            Self::CuratedPart => "Verified Part",
        }
    }

    pub fn attribution_text(&self) -> &'static str {
        match self {
            Self::KiCadSymbol | Self::KiCadFootprint => {
                "KiCad EDA Library Team & Contributors (CC-BY-SA 4.0)"
            }
            Self::CuratedPart => "Embedded Studio Curated Component Database",
        }
    }
}

/// Unified entry in the shared library browser
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedLibraryItem {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub source: LibrarySource,
    pub symbol: Option<KiCadSymbol>,
    pub footprint_name: String,
    pub footprint: Option<PcbFootprint>,
    pub curated: Option<CuratedComponent>,
}

/// The unified shared library catalog
pub struct SharedLibrary;

impl SharedLibrary {
    /// Return all official built-in KiCad footprints (CC-BY-SA 4.0)
    pub fn kicad_footprints() -> Vec<PcbFootprint> {
        let raw_mods = [
            (
                "R_0603_1608Metric",
                include_str!("../../../../resources/kicad-library/footprints/Resistor_SMD.pretty/R_0603_1608Metric.kicad_mod"),
            ),
            (
                "R_0805_2012Metric",
                include_str!("../../../../resources/kicad-library/footprints/Resistor_SMD.pretty/R_0805_2012Metric.kicad_mod"),
            ),
            (
                "C_0603_1608Metric",
                include_str!("../../../../resources/kicad-library/footprints/Capacitor_SMD.pretty/C_0603_1608Metric.kicad_mod"),
            ),
            (
                "SOIC-8_3.9x4.9mm_P1.27mm",
                include_str!("../../../../resources/kicad-library/footprints/Package_SO.pretty/SOIC-8_3.9x4.9mm_P1.27mm.kicad_mod"),
            ),
            (
                "LQFP-64_10x10mm_P0.5mm",
                include_str!("../../../../resources/kicad-library/footprints/Package_QFP.pretty/LQFP-64_10x10mm_P0.5mm.kicad_mod"),
            ),
            (
                "QFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
                include_str!("../../../../resources/kicad-library/footprints/Package_DFN_QFN.pretty/QFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm.kicad_mod"),
            ),
        ];

        let mut footprints = Vec::new();
        for (_, content) in raw_mods {
            if let Ok(fp) = parse_kicad_mod(content) {
                footprints.push(fp);
            }
        }
        footprints
    }

    /// Return official KiCad schematic symbols (CC-BY-SA 4.0) parsed from real `.kicad_sym` files
    pub fn kicad_symbols() -> Vec<KiCadSymbol> {
        static CACHE: std::sync::OnceLock<Vec<KiCadSymbol>> = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| {
                let candidate_dirs = [
                    std::path::PathBuf::from("resources/kicad-library/symbols"),
                    std::path::PathBuf::from("../../resources/kicad-library/symbols"),
                    std::path::PathBuf::from("../../../resources/kicad-library/symbols"),
                    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../../resources/kicad-library/symbols"),
                ];

                let mut parsed_all = Vec::new();
                if let Some(sym_dir) = candidate_dirs.iter().find(|d| d.is_dir()) {
                    let target_libs = [
                        ("Device", "Device.kicad_sym", &["R", "C", "L", "D", "LED"][..]),
                        (
                            "Amplifier_Operational",
                            "Amplifier_Operational.kicad_sym",
                            &["LM358", "LM324", "TL072"][..],
                        ),
                        (
                            "Regulator_Linear",
                            "Regulator_Linear.kicad_sym",
                            &["AMS1117-3.3", "LM7805_TO220"][..],
                        ),
                        (
                            "MCU_ST_STM32F4",
                            "MCU_ST_STM32F4.kicad_sym",
                            &["STM32F401RETx", "STM32F411CEUx"][..],
                        ),
                        (
                            "RF_Module",
                            "RF_Module.kicad_sym",
                            &["ESP32-WROOM-32"][..],
                        ),
                    ];

                    for (lib_name, file_name, preferred_names) in target_libs {
                        let path = sym_dir.join(file_name);
                        if let Ok(content) = std::fs::read_to_string(&path) {
                            if let Ok(syms) = parse_kicad_sym(&content) {
                                for mut sym in syms {
                                    if preferred_names.contains(&sym.name.as_str()) {
                                        let bare = sym.name.clone();
                                        sym.name = format!("{}:{}", lib_name, bare);
                                        if sym.default_footprint.is_empty() {
                                            sym.default_footprint = match sym.name.as_str() {
                                                "Device:R" => {
                                                    "Resistor_SMD:R_0603_1608Metric".into()
                                                }
                                                "Device:C" => {
                                                    "Capacitor_SMD:C_0603_1608Metric".into()
                                                }
                                                "Device:D" => "Diode_SMD:D_SOD-123".into(),
                                                "Device:L" => "Inductor_SMD:L_1210_3225Metric".into(),
                                                "Device:LED" => "LED_SMD:LED_0603_1608Metric".into(),
                                                "Amplifier_Operational:LM358"
                                                | "Amplifier_Operational:TL072" => {
                                                    "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm".into()
                                                }
                                                "Amplifier_Operational:LM324" => {
                                                    "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm".into()
                                                }
                                                _ => sym.default_footprint,
                                            };
                                        }
                                        parsed_all.push(sym);
                                    }
                                }
                            }
                        }
                    }
                }

                if !parsed_all.is_empty() {
                    return parsed_all;
                }

                // Minimal fallback only if external library directory is unavailable
                let sym_lib_content = r#"(kicad_symbol_lib
  (version 20231120)
  (generator "kicad_symbol_editor")
  (symbol "Device:R"
    (pin_numbers hide)
    (pin_names (offset 0))
    (in_bom yes)
    (on_board yes)
    (property "Reference" "R" (at 2.032 0 90) (effects (font (size 1.27 1.27))))
    (property "Value" "R" (at 0 0 90) (effects (font (size 1.27 1.27))))
    (property "Footprint" "Resistor_SMD:R_0603_1608Metric" (at -1.778 0 90) (effects (font (size 1.27 1.27)) hide))
    (property "Datasheet" "~" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (property "Description" "Resistor (KiCad Official)" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (symbol "Device:R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27)
        (name "~" (effects (font (size 1.27 1.27))))
        (number "1" (effects (font (size 1.27 1.27))))
      )
      (pin passive line (at 0 -3.81 90) (length 1.27)
        (name "~" (effects (font (size 1.27 1.27))))
        (number "2" (effects (font (size 1.27 1.27))))
      )
    )
  )
)"#;
                parse_kicad_sym(sym_lib_content).unwrap_or_default()
            })
            .clone()
    }

    /// Return all curated components (Verified manufacturer parts)
    pub fn curated_components() -> Vec<CuratedComponent> {
        CuratedLibrary::all_components()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_shared_library_kicad_footprints_loaded() {
        let fps = SharedLibrary::kicad_footprints();
        assert_eq!(fps.len(), 6, "Must load 6 official KiCad footprints");

        let r0603 = fps.iter().find(|f| f.package_name == "R_0603_1608Metric");
        assert!(r0603.is_some(), "Must include R_0603_1608Metric");
        let r0603 = r0603.unwrap();
        assert_eq!(r0603.pads.len(), 2);
        assert!((r0603.pads[0].offset_x - (-0.825)).abs() < 1e-4);

        let soic8 = fps
            .iter()
            .find(|f| f.package_name == "SOIC-8_3.9x4.9mm_P1.27mm");
        assert!(soic8.is_some(), "Must include SOIC-8 footprint");
        assert_eq!(soic8.unwrap().pads.len(), 8);

        let lqfp64 = fps
            .iter()
            .find(|f| f.package_name == "LQFP-64_10x10mm_P0.5mm");
        assert!(lqfp64.is_some(), "Must include LQFP-64 footprint");
        assert_eq!(lqfp64.unwrap().pads.len(), 64);
    }

    #[test]
    pub fn test_shared_library_kicad_symbols_loaded() {
        let syms = SharedLibrary::kicad_symbols();
        assert!(!syms.is_empty());
        let r_sym = syms.iter().find(|s| s.name == "Device:R").unwrap();
        assert_eq!(r_sym.reference_prefix, "R");
        assert_eq!(r_sym.default_footprint, "Resistor_SMD:R_0603_1608Metric");
        assert_eq!(r_sym.pins.len(), 2);
    }

    #[test]
    pub fn test_shared_library_parses_real_kicad_symbol_files() {
        // The minimal fallback embeds only Device:R. Presence of the MCU and LED
        // symbols therefore proves the real CC-BY-SA 4.0 `.kicad_sym` files under
        // resources/kicad-library/symbols/ were parsed, not the fallback.
        let syms = SharedLibrary::kicad_symbols();

        let led = syms
            .iter()
            .find(|s| s.name == "Device:LED")
            .expect("Device:LED must come from the real Device.kicad_sym library");
        assert_eq!(
            led.pins.len(),
            2,
            "LED symbol must expose anode/cathode pins"
        );

        let mcu = syms
            .iter()
            .find(|s| s.name == "MCU_ST_STM32F4:STM32F401RETx")
            .expect("STM32F401RETx must come from the real MCU_ST_STM32F4.kicad_sym library");
        assert!(
            mcu.pins.len() >= 64,
            "STM32F401RETx must expose at least 64 package pins, got {}",
            mcu.pins.len()
        );
    }
}

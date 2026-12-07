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

/// Metadata index entry for a KiCad `.kicad_mod` footprint file
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KiCadFootprintEntry {
    pub lib_name: String,
    pub fp_name: String,
    pub full_name: String,
    pub path: std::path::PathBuf,
}

#[derive(Serialize, Deserialize)]
struct CompressedKiCadCache {
    symbols: Vec<KiCadSymbol>,
    footprint_index: Vec<KiCadFootprintEntry>,
}

fn kicad_cache_path() -> std::path::PathBuf {
    std::env::temp_dir().join("embedded_ide_kicad_lib_v2.json.gz")
}

fn find_kicad_subdir(sub: &str) -> Option<std::path::PathBuf> {
    let mut candidates = vec![
        std::path::PathBuf::from(format!("resources/kicad-library/{}", sub)),
        std::path::PathBuf::from(format!("../../resources/kicad-library/{}", sub)),
        std::path::PathBuf::from(format!("../../../resources/kicad-library/{}", sub)),
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../../resources/kicad-library/{}", sub)),
    ];
    if let Ok(env_dir) = std::env::var(if sub == "symbols" {
        "KICAD_SYMBOL_DIR"
    } else {
        "KICAD_FOOTPRINT_DIR"
    }) {
        candidates.push(std::path::PathBuf::from(env_dir));
    }
    for ver in ["10.0", "9.0", "8.0", "7.0"] {
        candidates.push(std::path::PathBuf::from(format!(
            "C:\\Program Files\\KiCad\\{}\\share\\kicad\\{}",
            ver, sub
        )));
    }
    candidates.into_iter().find(|d| d.is_dir())
}

fn load_or_build_kicad_cache() -> &'static CompressedKiCadCache {
    static CACHE: std::sync::OnceLock<CompressedKiCadCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        // 1. Try reading gzip-compressed catalog cache first (sub-100ms startup)
        let cache_candidates = [
            std::path::PathBuf::from("resources/kicad-library/kicad_catalog.json.gz"),
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../resources/kicad-library/kicad_catalog.json.gz"),
            kicad_cache_path(),
        ];
        for path in cache_candidates {
            if let Ok(file) = std::fs::File::open(&path) {
                let decoder = flate2::read::GzDecoder::new(std::io::BufReader::new(file));
                if let Ok(parsed) = serde_json::from_reader::<_, CompressedKiCadCache>(decoder) {
                    if !parsed.symbols.is_empty() && !parsed.footprint_index.is_empty() {
                        return parsed;
                    }
                }
            }
        }

        // 2. Scan all `.kicad_sym` libraries
        let mut symbols = Vec::new();
        if let Some(sym_dir) = find_kicad_subdir("symbols") {
            if let Ok(entries) = std::fs::read_dir(&sym_dir) {
                let mut sym_files: Vec<_> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("kicad_sym"))
                    .collect();
                sym_files.sort();
                for path in sym_files {
                    let lib_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("KiCad")
                        .to_string();
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if let Ok(syms) = parse_kicad_sym(&content) {
                            for mut sym in syms {
                                let bare = sym.name.clone();
                                if !bare.contains(':') {
                                    sym.name = format!("{}:{}", lib_name, bare);
                                }
                                if sym.default_footprint.trim().is_empty() {
                                    sym.default_footprint = match sym.name.as_str() {
                                        "Device:R" => "Resistor_SMD:R_0603_1608Metric".into(),
                                        "Device:C" => "Capacitor_SMD:C_0603_1608Metric".into(),
                                        "Device:D" => "Diode_SMD:D_SOD-123".into(),
                                        "Device:L" => "Inductor_SMD:L_1210_3225Metric".into(),
                                        "Device:LED" => "LED_SMD:LED_0603_1608Metric".into(),
                                        _ => match sym.reference_prefix.as_str() {
                                            "R" => "Resistor_SMD:R_0603_1608Metric".into(),
                                            "C" => "Capacitor_SMD:C_0603_1608Metric".into(),
                                            "L" => "Inductor_SMD:L_1210_3225Metric".into(),
                                            "D" => "Diode_SMD:D_SOD-123".into(),
                                            _ => match sym.pins.len() {
                                                0..=8 => "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm".into(),
                                                9..=16 => "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm".into(),
                                                17..=48 => "Package_DFN_QFN:QFN-48-1EP_7x7mm_P0.5mm_EP5.15x5.15mm".into(),
                                                _ => "Package_QFP:LQFP-64_10x10mm_P0.5mm".into(),
                                            },
                                        },
                                    };
                                }
                                symbols.push(sym);
                            }
                        }
                    }
                }
            }
        }

        if symbols.is_empty() {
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
            symbols = parse_kicad_sym(sym_lib_content).unwrap_or_default();
        }

        // 3. Scan all `.pretty/*.kicad_mod` footprint libraries
        let mut footprint_index = Vec::new();
        if let Some(fp_dir) = find_kicad_subdir("footprints") {
            if let Ok(lib_entries) = std::fs::read_dir(&fp_dir) {
                let mut pretty_dirs: Vec<_> = lib_entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("pretty"))
                    .collect();
                pretty_dirs.sort();
                for dir in pretty_dirs {
                    let lib_name = dir
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("KiCad")
                        .to_string();
                    if let Ok(mod_entries) = std::fs::read_dir(&dir) {
                        for mod_entry in mod_entries.flatten() {
                            let mod_path = mod_entry.path();
                            if mod_path.extension().and_then(|e| e.to_str()) == Some("kicad_mod") {
                                if let Some(fp_name) = mod_path.file_stem().and_then(|s| s.to_str()) {
                                    footprint_index.push(KiCadFootprintEntry {
                                        lib_name: lib_name.clone(),
                                        fp_name: fp_name.to_string(),
                                        full_name: format!("{}:{}", lib_name, fp_name),
                                        path: mod_path,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        let built = CompressedKiCadCache {
            symbols,
            footprint_index,
        };

        // Write gzip-compressed cache for fast future launches
        if let Ok(file) = std::fs::File::create(kicad_cache_path()) {
            let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
            let _ = serde_json::to_writer(encoder, &built);
        }

        built
    })
}

/// The unified shared library catalog
pub struct SharedLibrary;

impl SharedLibrary {
    /// Return all indexed KiCad `.pretty` footprint entries (CC-BY-SA 4.0)
    pub fn kicad_footprint_index() -> &'static [KiCadFootprintEntry] {
        &load_or_build_kicad_cache().footprint_index
    }

    /// Load and parse a specific KiCad footprint on demand by `Lib:Name` or `Name`
    pub fn load_kicad_footprint(name: &str) -> Option<PcbFootprint> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let short = trimmed.split(':').next_back().unwrap_or(trimmed);
        if let Some(entry) = Self::kicad_footprint_index().iter().find(|e| {
            e.full_name.eq_ignore_ascii_case(trimmed) || e.fp_name.eq_ignore_ascii_case(short)
        }) {
            if let Ok(content) = std::fs::read_to_string(&entry.path) {
                if let Ok(fp) = parse_kicad_mod(&content) {
                    if !fp.pads.is_empty() {
                        return Some(fp);
                    }
                }
            }
        }
        Self::kicad_footprints().into_iter().find(|fp| {
            fp.package_name.eq_ignore_ascii_case(short)
                || fp.package_name.eq_ignore_ascii_case(trimmed)
        })
    }

    /// Return built-in KiCad footprints (CC-BY-SA 4.0)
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

    /// Return official KiCad schematic symbols (CC-BY-SA 4.0) parsed from `.kicad_sym` files (gzip-cached)
    pub fn kicad_symbols() -> Vec<KiCadSymbol> {
        load_or_build_kicad_cache().symbols.clone()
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

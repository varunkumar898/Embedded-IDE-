//! Unified Component Model merging Schematic Symbol, PCB Footprint, SPICE model,
//! and real-world manufacturer metadata into a single selectable entity.

use crate::curated_library::{ComponentCategory, CuratedLibrary};
use crate::footprint::{PcbFootprint, PcbPad};
use crate::ipc7351::{generate_capacitor_0603, generate_resistor_0603, generate_soic8};
use crate::layer::PcbLayer;
use crate::mcu_footprint::generate_mcu_footprint;
use crate::shared_library::SharedLibrary;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComponentSource {
    CuratedLibrary,
    KiCadCcBySa,
    McuRegistry,
    UserLocal,
}

impl ComponentSource {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::CuratedLibrary => "Curated Real-World Parts",
            Self::KiCadCcBySa => "KiCad Symbols [CC-BY-SA 4.0]",
            Self::McuRegistry => "MCU Registry",
            Self::UserLocal => "Custom",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnifiedComponent {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub ref_prefix: String,
    pub default_value: String,
    pub default_footprint: String,
    pub package: String,
    pub package_height_mm: f64,
    pub manufacturer: String,
    pub mpn: String,
    pub datasheet_url: String,
    pub pin_count: usize,
    pub sim_kind_tag: String,
    pub spice_model: Option<String>,
    pub source: ComponentSource,
}

pub struct UnifiedComponentCatalog;

impl UnifiedComponentCatalog {
    /// Builds the unified component catalog from existing backend data:
    /// 1. Curated real-world parts library (`CuratedLibrary::all_components`)
    /// 2. Standard Simulation SPICE primitives (Voltage Source, Ground, Current Probe, Zener, Schottky, LEDs, BJT, MOSFET, DC Motor)
    /// 3. Shared KiCad CC-BY-SA symbols/footprints when present
    pub fn build() -> Vec<UnifiedComponent> {
        let mut items = Vec::new();

        // 0. Generic Schematic Symbols first (no pre-assigned footprint or fixed value — assign later)
        let generic_symbols: [(
            &str,
            &str,
            &str,
            &str,
            &str,
            &str,
            usize,
            &str,
            Option<&str>,
        ); 9] = [
            (
                "GEN_R",
                "R",
                "Generic Resistor (assign R1/R2, value e.g. 10k/100k & footprint later)",
                "R",
                "R",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "GEN_C",
                "C",
                "Generic Capacitor (Non-Polarized; assign value & footprint later)",
                "C",
                "C",
                "",
                2,
                "Capacitor",
                None,
            ),
            (
                "GEN_L",
                "L",
                "Generic Inductor / Choke (assign value & footprint later)",
                "L",
                "L",
                "",
                2,
                "Inductor",
                None,
            ),
            (
                "GEN_SW",
                "SW",
                "Generic Push / Toggle Switch (assign footprint later)",
                "SW",
                "SW",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "GEN_D",
                "D",
                "Generic Diode (assign model & footprint later)",
                "D",
                "D",
                "",
                2,
                "Diode",
                Some("D1N4148"),
            ),
            (
                "GEN_LED",
                "LED",
                "Generic Light Emitting Diode (assign footprint later)",
                "D",
                "LED",
                "",
                2,
                "Diode",
                Some("LED_GREEN"),
            ),
            (
                "GEN_NPN",
                "Q_NPN",
                "Generic NPN Bipolar Transistor (assign footprint later)",
                "Q",
                "Q",
                "",
                3,
                "NpnBjt",
                Some("Q2N2222"),
            ),
            (
                "GEN_NMOS",
                "Q_MOSFET",
                "Generic N-Channel MOSFET (assign footprint later)",
                "Q",
                "Q",
                "",
                3,
                "NMosfet",
                Some("NMOS_DEFAULT"),
            ),
            (
                "GEN_OPAMP",
                "U_OPAMP",
                "Generic Operational Amplifier (assign footprint later)",
                "U",
                "U",
                "",
                3,
                "OpAmp",
                None,
            ),
        ];
        for (id, name, desc, prefix, val, fp, pins, tag, spice) in generic_symbols {
            items.push(UnifiedComponent {
                id: id.into(),
                name: name.into(),
                description: desc.into(),
                category: "Generic Symbols".into(),
                ref_prefix: prefix.into(),
                default_value: val.into(),
                default_footprint: fp.into(),
                package: "Generic".into(),
                package_height_mm: 0.8,
                manufacturer: "Generic".into(),
                mpn: name.into(),
                datasheet_url: String::new(),
                pin_count: pins,
                sim_kind_tag: tag.into(),
                spice_model: spice.map(|s| s.into()),
                source: ComponentSource::KiCadCcBySa,
            });
        }

        for c in CuratedLibrary::all_components() {
            let (ref_prefix, default_value, sim_kind_tag, pin_count, spice_model) = match c.category
            {
                ComponentCategory::Resistor => {
                    let val = if c.mpn.contains("10KL") {
                        "10k"
                    } else if c.mpn.contains("4K7") {
                        "4.7k"
                    } else {
                        "1k"
                    };
                    ("R", val, "Resistor", 2, None)
                }
                ComponentCategory::Capacitor => ("C", "100n", "Capacitor", 2, None),
                ComponentCategory::Diode => {
                    let mod_name = if c.mpn.contains("4007") {
                        "D1N4007"
                    } else {
                        "D1N4148"
                    };
                    ("D", mod_name, "Diode", 2, Some(mod_name.into()))
                }
                ComponentCategory::Led => ("D", "LED_GREEN", "Diode", 2, Some("LED_GREEN".into())),
                ComponentCategory::OpAmp => ("U", "LM358", "OpAmp", 3, None),
                ComponentCategory::VoltageRegulator => {
                    ("U", "AMS1117-3.3", "VoltageRegulator", 3, None)
                }
                ComponentCategory::Microcontroller => {
                    let pins = if c.package.contains("64") {
                        64
                    } else if c.package.contains("48") {
                        48
                    } else {
                        64
                    };
                    ("U", c.mpn.as_str(), "Microcontroller", pins, None)
                }
                ComponentCategory::Connector => ("J", "Conn_01x04", "Resistor", 4, None),
            };

            items.push(UnifiedComponent {
                id: c.mpn.clone(),
                name: c.mpn.clone(),
                description: c.description,
                category: c.category.display_name().to_string(),
                ref_prefix: ref_prefix.to_string(),
                default_value: default_value.to_string(),
                default_footprint: c.footprint_name,
                package: c.package,
                package_height_mm: c.component_height_mm,
                manufacturer: c.manufacturer,
                mpn: c.mpn,
                datasheet_url: c.datasheet_url,
                pin_count,
                sim_kind_tag: sim_kind_tag.to_string(),
                spice_model,
                source: ComponentSource::CuratedLibrary,
            });
        }

        // Additional SPICE / Simulation primitives with linked footprints
        let extras = [
            (
                "DZ5V1",
                "Zener Diode 5.1V (1N4733A)",
                "Diodes & Rectifiers",
                "D",
                "DZ5V1",
                "DO-41_P10.16mm",
                "DO-41",
                2.6,
                "ON Semiconductor",
                "https://www.onsemi.com/pdf/datasheet/1n4733a-d.pdf",
                2,
                "Diode",
                Some("DZ5V1"),
            ),
            (
                "D1N5819",
                "Schottky Diode 40V 1A (1N5819)",
                "Diodes & Rectifiers",
                "D",
                "D1N5819",
                "DO-41_P10.16mm",
                "DO-41",
                2.6,
                "Vishay",
                "https://www.vishay.com/docs/88525/1n5817.pdf",
                2,
                "Diode",
                Some("D1N5819"),
            ),
            (
                "LED_RED",
                "LED Red 625nm (Vf ~1.85V)",
                "Optoelectronics / LEDs",
                "D",
                "LED_RED",
                "LED_0603_1608Metric",
                "0603",
                0.8,
                "Lite-On",
                "",
                2,
                "Diode",
                Some("LED_RED"),
            ),
            (
                "LED_BLUE",
                "LED Blue 470nm (Vf ~3.10V)",
                "Optoelectronics / LEDs",
                "D",
                "LED_BLUE",
                "LED_0603_1608Metric",
                "0603",
                0.8,
                "Lite-On",
                "",
                2,
                "Diode",
                Some("LED_BLUE"),
            ),
            (
                "LED_WHITE",
                "LED White (Vf ~3.20V)",
                "Optoelectronics / LEDs",
                "D",
                "LED_WHITE",
                "LED_0603_1608Metric",
                "0603",
                0.8,
                "Lite-On",
                "",
                2,
                "Diode",
                Some("LED_WHITE"),
            ),
            (
                "LED_IR",
                "LED Infrared 940nm (Vf ~1.30V)",
                "Optoelectronics / LEDs",
                "D",
                "LED_IR",
                "LED_0603_1608Metric",
                "0603",
                0.8,
                "Vishay",
                "",
                2,
                "Diode",
                Some("LED_IR"),
            ),
            (
                "L_10u",
                "Inductor 10uH SMD",
                "Inductors",
                "L",
                "10u",
                "IND_1210_3225Metric",
                "1210",
                1.8,
                "Murata",
                "",
                2,
                "Inductor",
                None,
            ),
            (
                "V_SRC",
                "DC / AC Voltage Source",
                "Sources",
                "V",
                "5V",
                "TerminalBlock_2P",
                "THT-2P",
                8.5,
                "Generic",
                "",
                2,
                "VoltageSource",
                None,
            ),
            (
                "GND_0",
                "Ground Reference (0V)",
                "Power Symbols",
                "GND",
                "0",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
            (
                "IP_AMP",
                "Current Probe (0V Ammeter)",
                "Probes",
                "IP",
                "IP1",
                "Virtual_Probe",
                "Virtual",
                0.0,
                "Generic",
                "",
                2,
                "CurrentProbe",
                None,
            ),
            (
                "Q2N2222",
                "NPN Transistor 2N2222A",
                "Transistors",
                "Q",
                "Q2N2222",
                "SOT-23",
                "SOT-23",
                1.1,
                "ON Semiconductor",
                "",
                3,
                "Bjt",
                None,
            ),
            (
                "NMOS_1",
                "N-Channel Power MOSFET",
                "Transistors",
                "M",
                "NMOS",
                "SOT-23",
                "SOT-23",
                1.1,
                "Infineon",
                "",
                3,
                "Mosfet",
                None,
            ),
            (
                "R_POT",
                "Potentiometer (3-Pin Variable Resistor)",
                "Resistors",
                "RV",
                "10k",
                "Potentiometer_Bourns_3296W",
                "3296W",
                10.0,
                "Bourns",
                "",
                3,
                "Resistor",
                None,
            ),
            (
                "R_VARISTOR",
                "Varistor / MOV Surge Suppressor",
                "Resistors",
                "RV",
                "14V",
                "R_0805_2012Metric",
                "0805",
                1.0,
                "Littelfuse",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "R_THERM_NTC",
                "NTC Thermistor 10k (Temperature Sensor)",
                "Resistors",
                "TH",
                "10k",
                "R_0603_1608Metric",
                "0603",
                0.8,
                "Murata",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "R_PHOTO",
                "Photoresistor / LDR",
                "Resistors",
                "R",
                "LDR",
                "R_Axial_DIN0207_P10.16mm",
                "THT-Axial",
                2.5,
                "Generic",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "R_SHUNT",
                "Current Sense Shunt Resistor 0.1R 1W",
                "Resistors",
                "R",
                "0.1R",
                "R_1206_3216Metric",
                "1206",
                0.7,
                "Vishay",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "C_NP",
                "Non-Polarized Ceramic Capacitor (0402/0603/0805)",
                "Capacitors",
                "C",
                "100n",
                "C_0603_1608Metric",
                "0603",
                0.8,
                "Murata",
                "",
                2,
                "Capacitor",
                None,
            ),
            (
                "C_POL",
                "Polarized Electrolytic / Tantalum Capacitor",
                "Capacitors",
                "C",
                "10u",
                "CP_Radial_D5.0mm_P2.00mm",
                "Radial-5mm",
                11.0,
                "Nichicon",
                "",
                2,
                "Capacitor",
                None,
            ),
            (
                "C_VAR",
                "Variable / Trimmer Capacitor",
                "Capacitors",
                "C",
                "22p",
                "C_0805_2012Metric",
                "0805",
                1.2,
                "Murata",
                "",
                2,
                "Capacitor",
                None,
            ),
            (
                "PWR_3V3",
                "Power Rail Symbol (+3.3V)",
                "Power Symbols",
                "PWR",
                "+3.3V",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
            (
                "PWR_5V",
                "Power Rail Symbol (+5V)",
                "Power Symbols",
                "PWR",
                "+5V",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
            (
                "PWR_12V",
                "Power Rail Symbol (+12V)",
                "Power Symbols",
                "PWR",
                "+12V",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
            (
                "GND_AGND",
                "Analog Ground Reference (AGND)",
                "Power Symbols",
                "AGND",
                "AGND",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
            (
                "GND_DGND",
                "Digital Ground Reference (DGND)",
                "Power Symbols",
                "DGND",
                "DGND",
                "TestPoint_Pad",
                "Virtual",
                0.0,
                "Generic",
                "",
                1,
                "Ground",
                None,
            ),
        ];

        for (id, desc, cat, pref, val, fp, pkg, h, mfg, ds, pins, kind, sp) in extras {
            items.push(UnifiedComponent {
                id: id.into(),
                name: id.into(),
                description: desc.into(),
                category: cat.into(),
                ref_prefix: pref.into(),
                default_value: val.into(),
                default_footprint: fp.into(),
                package: pkg.into(),
                package_height_mm: h,
                manufacturer: mfg.into(),
                mpn: id.into(),
                datasheet_url: ds.into(),
                pin_count: pins,
                sim_kind_tag: kind.into(),
                spice_model: sp.map(String::from),
                source: ComponentSource::CuratedLibrary,
            });
        }

        // 3. Shared KiCad CC-BY-SA 4.0 symbols
        for sym in SharedLibrary::kicad_symbols() {
            let sim_kind_tag = match sym.reference_prefix.as_str() {
                "R" => "Resistor",
                "C" => "Capacitor",
                "L" => "Inductor",
                "D" => "Diode",
                "U" if sym.name.contains("LM358")
                    || sym.name.contains("LM324")
                    || sym.name.contains("TL072") =>
                {
                    "OpAmp"
                }
                "U" if sym.name.contains("1117") || sym.name.contains("7805") => "VoltageRegulator",
                _ => "Microcontroller",
            };
            let pkg_height = CuratedLibrary::lookup_height_mm(&sym.default_footprint);
            items.push(UnifiedComponent {
                id: format!("kicad:{}", sym.name),
                name: sym.name.clone(),
                description: sym.description.clone(),
                category: "KiCad CC-BY-SA Library".to_string(),
                ref_prefix: sym.reference_prefix.clone(),
                default_value: sym
                    .name
                    .split(':')
                    .next_back()
                    .unwrap_or(&sym.name)
                    .to_string(),
                default_footprint: sym.default_footprint.clone(),
                package: sym.default_footprint.clone(),
                package_height_mm: pkg_height,
                manufacturer: "KiCad EDA Library Team".to_string(),
                mpn: sym.name.clone(),
                datasheet_url: String::new(),
                pin_count: sym.pins.len().max(2),
                sim_kind_tag: sim_kind_tag.to_string(),
                spice_model: None,
                source: ComponentSource::KiCadCcBySa,
            });
        }

        // 4. External / Custom component plugins saved in plugins/components/*.json
        items.extend(Self::load_custom_plugins_from_dir(Path::new(
            "plugins/components",
        )));

        items
    }

    /// Loads user-created or imported custom component JSON plugins from `dir`.
    pub fn load_custom_plugins_from_dir(dir: &Path) -> Vec<UnifiedComponent> {
        #[derive(Deserialize)]
        struct PluginPinRaw {
            #[allow(dead_code)]
            name: String,
        }
        #[derive(Deserialize)]
        struct CustomPluginRaw {
            id: String,
            name: String,
            category: String,
            ref_prefix: String,
            #[serde(default)]
            pins: Vec<PluginPinRaw>,
            #[serde(default)]
            spice_model: String,
            #[serde(default)]
            default_footprint: Option<String>,
        }

        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            paths.sort();
            for p in paths {
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(data) = std::fs::read_to_string(&p) {
                        if let Ok(raw) = serde_json::from_str::<CustomPluginRaw>(&data) {
                            let pin_count = raw.pins.len().max(2);
                            let fp = raw.default_footprint.unwrap_or_else(|| {
                                if pin_count <= 2 {
                                    "R_0603_1608Metric".to_string()
                                } else {
                                    format!("SOIC-{}_3.9x4.9mm_P1.27mm", pin_count.max(8))
                                }
                            });
                            out.push(UnifiedComponent {
                                id: format!("custom:{}", raw.id),
                                name: raw.name.clone(),
                                description: format!("Custom component ({} pins)", pin_count),
                                category: raw.category,
                                ref_prefix: if raw.ref_prefix.is_empty() {
                                    "X".to_string()
                                } else {
                                    raw.ref_prefix
                                },
                                default_value: raw.name,
                                default_footprint: fp.clone(),
                                package: fp.clone(),
                                package_height_mm: CuratedLibrary::lookup_height_mm(&fp),
                                manufacturer: "User / External".to_string(),
                                mpn: raw.id.clone(),
                                datasheet_url: String::new(),
                                pin_count,
                                sim_kind_tag: format!("Custom:{}", raw.id),
                                spice_model: if raw.spice_model.trim().is_empty() {
                                    None
                                } else {
                                    Some(raw.spice_model)
                                },
                                source: ComponentSource::UserLocal,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Instantiates a physical `PcbFootprint` with real pads for any `UnifiedComponent`.
    pub fn instantiate_footprint(
        uc: &UnifiedComponent,
        id: usize,
        ref_des: &str,
        x: f64,
        y: f64,
    ) -> PcbFootprint {
        let fp_lower = uc.default_footprint.to_lowercase();
        if fp_lower.contains("r_0603") || uc.ref_prefix == "R" && uc.pin_count <= 2 {
            generate_resistor_0603(id, ref_des, &uc.default_value, x, y)
        } else if fp_lower.contains("c_0603") || uc.ref_prefix == "C" && uc.pin_count <= 2 {
            generate_capacitor_0603(id, ref_des, &uc.default_value, x, y)
        } else if fp_lower.contains("soic-8") || uc.pin_count == 8 {
            generate_soic8(id, ref_des, &uc.default_value, x, y)
        } else if fp_lower.contains("lqfp") || uc.pin_count >= 24 {
            generate_mcu_footprint(id, ref_des, &uc.default_value, x, y, None)
        } else {
            let mut fp =
                PcbFootprint::new(id, ref_des, &uc.default_value, &uc.default_footprint, x, y);
            let n = uc.pin_count.max(2);
            let half = n.div_ceil(2);
            let pitch = 1.27;
            let row_x = 2.6;
            for idx in 0..n {
                let (side_x, row_idx) = if idx < half {
                    (-row_x, idx)
                } else {
                    (row_x, n - 1 - idx)
                };
                let py = (row_idx as f64 - (half as f64 - 1.0) / 2.0) * pitch;
                fp.pads.push(PcbPad::new_smd_rect(
                    format!("{}", idx + 1),
                    side_x,
                    py,
                    1.4,
                    0.65,
                    PcbLayer::TopCopper,
                ));
            }
            let body_h = (half as f64 * pitch + 0.8).max(2.5);
            fp.silkscreen_lines = vec![
                ((-1.6, -body_h / 2.0), (1.6, -body_h / 2.0)),
                ((1.6, -body_h / 2.0), (1.6, body_h / 2.0)),
                ((1.6, body_h / 2.0), (-1.6, body_h / 2.0)),
                ((-1.6, body_h / 2.0), (-1.6, -body_h / 2.0)),
            ];
            fp
        }
    }
}

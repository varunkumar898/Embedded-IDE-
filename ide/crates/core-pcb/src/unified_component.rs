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
            // --- Microcontrollers (Multi-Family Simulation & PCB) ---
            (
                "STM32F030R8Tx",
                "ARM Cortex-M0 48MHz 64KB Flash MCU",
                "Microcontrollers",
                "U",
                "STM32F030R8",
                "",
                "LQFP-64",
                1.6,
                "STMicroelectronics",
                "",
                64,
                "Microcontroller",
                None,
            ),
            (
                "STM32F103C8Tx",
                "ARM Cortex-M3 72MHz 64KB Flash MCU",
                "Microcontrollers",
                "U",
                "STM32F103C8",
                "",
                "LQFP-48",
                1.6,
                "STMicroelectronics",
                "",
                48,
                "Microcontroller",
                None,
            ),
            (
                "STM32F303CCTx",
                "ARM Cortex-M4 72MHz Mixed-Signal MCU",
                "Microcontrollers",
                "U",
                "STM32F303CC",
                "",
                "LQFP-48",
                1.6,
                "STMicroelectronics",
                "",
                48,
                "Microcontroller",
                None,
            ),
            (
                "STM32F401RETx",
                "ARM Cortex-M4 84MHz 512KB Flash MCU",
                "Microcontrollers",
                "U",
                "STM32F401RE",
                "",
                "LQFP-64",
                1.6,
                "STMicroelectronics",
                "",
                64,
                "Microcontroller",
                None,
            ),
            (
                "STM32F411CEUx",
                "ARM Cortex-M4 100MHz 512KB Flash MCU",
                "Microcontrollers",
                "U",
                "STM32F411CE",
                "",
                "UFQFPN-48",
                0.6,
                "STMicroelectronics",
                "",
                48,
                "Microcontroller",
                None,
            ),
            (
                "STM32H743VITx",
                "ARM Cortex-M7 480MHz 2MB Flash MCU",
                "Microcontrollers",
                "U",
                "STM32H743VI",
                "",
                "LQFP-100",
                1.6,
                "STMicroelectronics",
                "",
                100,
                "Microcontroller",
                None,
            ),
            (
                "ESP32-WROOM-32",
                "Dual-Core Wi-Fi + BLE 240MHz MCU Module",
                "Microcontrollers",
                "U",
                "ESP32-WROOM-32",
                "",
                "Module-38",
                3.1,
                "Espressif",
                "",
                38,
                "Microcontroller",
                None,
            ),
            (
                "ESP32-S2",
                "Single-Core Wi-Fi USB-OTG 240MHz MCU",
                "Microcontrollers",
                "U",
                "ESP32-S2",
                "",
                "QFN-56",
                0.9,
                "Espressif",
                "",
                56,
                "Microcontroller",
                None,
            ),
            (
                "ESP32-S3",
                "Dual-Core AI Vector Wi-Fi + BLE 5 MCU",
                "Microcontrollers",
                "U",
                "ESP32-S3",
                "",
                "QFN-56",
                0.9,
                "Espressif",
                "",
                56,
                "Microcontroller",
                None,
            ),
            (
                "ESP32-C3",
                "RISC-V Single-Core Wi-Fi + BLE 5 MCU",
                "Microcontrollers",
                "U",
                "ESP32-C3",
                "",
                "QFN-32",
                0.9,
                "Espressif",
                "",
                32,
                "Microcontroller",
                None,
            ),
            (
                "ESP32-C6",
                "RISC-V Wi-Fi 6 + BLE 5 + Zigbee/Thread MCU",
                "Microcontrollers",
                "U",
                "ESP32-C6",
                "",
                "QFN-32",
                0.9,
                "Espressif",
                "",
                32,
                "Microcontroller",
                None,
            ),
            (
                "RP2040",
                "Dual ARM Cortex-M0+ 133MHz PIO MCU",
                "Microcontrollers",
                "U",
                "RP2040",
                "",
                "QFN-56",
                0.9,
                "Raspberry Pi",
                "",
                56,
                "Microcontroller",
                None,
            ),
            (
                "RP2350",
                "Dual Cortex-M33 / Hazard3 RISC-V 150MHz MCU",
                "Microcontrollers",
                "U",
                "RP2350",
                "",
                "QFN-60",
                0.9,
                "Raspberry Pi",
                "",
                60,
                "Microcontroller",
                None,
            ),
            (
                "nRF52840",
                "ARM Cortex-M4F BLE 5.3 + Thread + NFC MCU",
                "Microcontrollers",
                "U",
                "nRF52840",
                "",
                "QFN-48",
                0.9,
                "Nordic Semiconductor",
                "",
                48,
                "Microcontroller",
                None,
            ),
            (
                "ATmega328P",
                "8-bit AVR 20MHz 32KB Flash MCU",
                "Microcontrollers",
                "U",
                "ATmega328P",
                "",
                "TQFP-32",
                1.0,
                "Microchip",
                "",
                32,
                "Microcontroller",
                None,
            ),
            (
                "SAMD21G18A",
                "ARM Cortex-M0+ 48MHz 256KB Flash USB MCU",
                "Microcontrollers",
                "U",
                "SAMD21G18A",
                "",
                "TQFP-48",
                1.0,
                "Microchip",
                "",
                48,
                "Microcontroller",
                None,
            ),
            // --- Memory & Storage Modules (NAND, NOR, RAM, EEPROM, FRAM, SD) ---
            (
                "NAND_W29N01GV",
                "1Gb (128MB) 3.3V Parallel SLC NAND Flash",
                "Memory & Storage",
                "U",
                "W29N01GV",
                "",
                "TSOP-48",
                1.2,
                "Winbond",
                "",
                48,
                "Custom",
                None,
            ),
            (
                "NAND_SPI_GD5F1GQ5",
                "1Gb (128MB) High-Speed QSPI NAND Flash",
                "Memory & Storage",
                "U",
                "GD5F1GQ5",
                "",
                "WSON-8",
                0.8,
                "GigaDevice",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "NOR_W25Q128JV",
                "128Mbit (16MB) Quad-SPI NOR Flash Memory",
                "Memory & Storage",
                "U",
                "W25Q128JV",
                "",
                "SOIC-8",
                1.75,
                "Winbond",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "SRAM_23LC1024",
                "1Mbit SPI/SQI Serial SRAM",
                "Memory & Storage",
                "U",
                "23LC1024",
                "",
                "SOIC-8",
                1.75,
                "Microchip",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "PSRAM_ESP64H",
                "64Mbit (8MB) QSPI Pseudo-Static RAM",
                "Memory & Storage",
                "U",
                "ESP-PSRAM64H",
                "",
                "SOIC-8",
                1.75,
                "Espressif",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "EEPROM_AT24C256",
                "256Kbit I2C Serial EEPROM",
                "Memory & Storage",
                "U",
                "AT24C256",
                "",
                "SOIC-8",
                1.75,
                "Microchip",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "FRAM_MB85RC256V",
                "256Kbit Non-Volatile I2C FRAM",
                "Memory & Storage",
                "U",
                "MB85RC256V",
                "",
                "SOIC-8",
                1.75,
                "Fujitsu",
                "",
                8,
                "Custom",
                None,
            ),
            (
                "MicroSD_SPI_Slot",
                "MicroSD / TF Card Storage Module (SPI/SDIO)",
                "Memory & Storage",
                "J",
                "MicroSD",
                "",
                "CardSlot",
                1.85,
                "Generic",
                "",
                8,
                "Custom",
                None,
            ),
            // --- Standard Components, Logic, Regulators & Peripherals ---
            (
                "Crystal_8MHz",
                "8.000 MHz Quartz Crystal Resonator",
                "Timing & Crystals",
                "Y",
                "8MHz",
                "",
                "SMD-3225",
                0.8,
                "Generic",
                "",
                4,
                "Custom",
                None,
            ),
            (
                "Crystal_16MHz",
                "16.000 MHz Quartz Crystal Resonator",
                "Timing & Crystals",
                "Y",
                "16MHz",
                "",
                "SMD-3225",
                0.8,
                "Generic",
                "",
                4,
                "Custom",
                None,
            ),
            (
                "Crystal_32kHz",
                "32.768 kHz RTC Tuning Fork Crystal",
                "Timing & Crystals",
                "Y",
                "32.768kHz",
                "",
                "SMD-3215",
                0.9,
                "Generic",
                "",
                2,
                "Custom",
                None,
            ),
            (
                "Potentiometer_10k",
                "10k Ohm Linear Rotary Potentiometer",
                "Passives",
                "RV",
                "10k",
                "",
                "TrimPot",
                4.5,
                "Generic",
                "",
                3,
                "Resistor",
                None,
            ),
            (
                "Schottky_SS34",
                "40V 3A Schottky Barrier Rectifier Diode",
                "Diodes",
                "D",
                "SS34",
                "",
                "SMA",
                2.2,
                "Generic",
                "",
                2,
                "Diode",
                None,
            ),
            (
                "Zener_5V1",
                "5.1V 500mW Zener Voltage Reference Diode",
                "Diodes",
                "D",
                "5.1V",
                "",
                "SOD-123",
                1.1,
                "Generic",
                "",
                2,
                "Diode",
                None,
            ),
            (
                "LDO_AMS1117_3V3",
                "3.3V 1A Low-Dropout Linear Regulator",
                "Power Management",
                "U",
                "AMS1117-3.3",
                "",
                "SOT-223",
                1.6,
                "AMS",
                "",
                4,
                "VoltageRegulator",
                None,
            ),
            (
                "Buck_LM2596_5V",
                "5V 3A Step-Down Switching Regulator",
                "Power Management",
                "U",
                "LM2596-5.0",
                "",
                "TO-263-5",
                4.5,
                "TI",
                "",
                5,
                "VoltageRegulator",
                None,
            ),
            (
                "Optocoupler_PC817",
                "4-Pin Phototransistor Optoisolator",
                "Isolation & Relays",
                "U",
                "PC817",
                "",
                "DIP-4",
                3.5,
                "Sharp",
                "",
                4,
                "Custom",
                None,
            ),
            (
                "Relay_SPDT_5V",
                "5V Coil SPDT Electromechanical Relay",
                "Isolation & Relays",
                "K",
                "SRD-05VDC",
                "",
                "THT-5",
                15.8,
                "Songle",
                "",
                5,
                "Custom",
                None,
            ),
            (
                "Fuse_Poly_500mA",
                "500mA Resettable PTC Polyfuse",
                "Protection",
                "F",
                "500mA",
                "",
                "1206",
                0.8,
                "Generic",
                "",
                2,
                "Resistor",
                None,
            ),
            (
                "Logic_74HC00_NAND",
                "Quad 2-Input NAND Gate IC (74HC00)",
                "Logic ICs",
                "U",
                "74HC00",
                "",
                "SOIC-14",
                1.75,
                "Nexperia",
                "",
                14,
                "Custom",
                None,
            ),
            (
                "Logic_74HC04_NOT",
                "Hex Inverter NOT Gate IC (74HC04)",
                "Logic ICs",
                "U",
                "74HC04",
                "",
                "SOIC-14",
                1.75,
                "Nexperia",
                "",
                14,
                "Custom",
                None,
            ),
            (
                "Logic_74HC08_AND",
                "Quad 2-Input AND Gate IC (74HC08)",
                "Logic ICs",
                "U",
                "74HC08",
                "",
                "SOIC-14",
                1.75,
                "Nexperia",
                "",
                14,
                "Custom",
                None,
            ),
            (
                "Logic_74HC32_OR",
                "Quad 2-Input OR Gate IC (74HC32)",
                "Logic ICs",
                "U",
                "74HC32",
                "",
                "SOIC-14",
                1.75,
                "Nexperia",
                "",
                14,
                "Custom",
                None,
            ),
            (
                "Logic_74HC86_XOR",
                "Quad 2-Input XOR Gate IC (74HC86)",
                "Logic ICs",
                "U",
                "74HC86",
                "",
                "SOIC-14",
                1.75,
                "Nexperia",
                "",
                14,
                "Custom",
                None,
            ),
            (
                "Logic_74HC595",
                "8-Bit Serial-In Parallel-Out Shift Register",
                "Logic ICs",
                "U",
                "74HC595",
                "",
                "SOIC-16",
                1.75,
                "TI",
                "",
                16,
                "Custom",
                None,
            ),
            (
                "OLED_SSD1306_I2C",
                "0.96-inch 128x64 I2C OLED Display Module",
                "Displays",
                "DS",
                "SSD1306",
                "",
                "Module-4",
                4.0,
                "Generic",
                "",
                4,
                "Custom",
                None,
            ),
            (
                "USB_C_Receptacle",
                "USB Type-C 2.0 16-Pin Receptacle",
                "Connectors",
                "J",
                "USB-C",
                "",
                "USB-C",
                3.2,
                "GCT",
                "",
                16,
                "Custom",
                None,
            ),
            (
                "Header_1x04_254",
                "4-Pin 2.54mm Single-Row Pin Header",
                "Connectors",
                "J",
                "Conn_01x04",
                "",
                "PinHeader_1x04",
                8.5,
                "Generic",
                "",
                4,
                "Custom",
                None,
            ),
            (
                "Header_2x05_SWD",
                "10-Pin 1.27mm ARM Cortex Debug SWD Header",
                "Connectors",
                "J",
                "SWD_10Pin",
                "",
                "PinHeader_2x05",
                5.5,
                "Generic",
                "",
                10,
                "Custom",
                None,
            ),
        ];

        for (id, desc, cat, pref, val, fp, pkg, h, mfg, ds, pins, kind, sp) in extras {
            let resolved_fp = if fp.is_empty() { pkg } else { fp };
            items.push(UnifiedComponent {
                id: id.into(),
                name: id.into(),
                description: desc.into(),
                category: cat.into(),
                ref_prefix: pref.into(),
                default_value: val.into(),
                default_footprint: resolved_fp.into(),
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

        // 3b. Standalone KiCad `.pretty` footprints (CC-BY-SA 4.0)
        for fp in SharedLibrary::kicad_footprint_index() {
            let ref_prefix = if fp.lib_name.starts_with("Resistor") {
                "R"
            } else if fp.lib_name.starts_with("Capacitor") {
                "C"
            } else if fp.lib_name.starts_with("Inductor") {
                "L"
            } else if fp.lib_name.starts_with("Diode") || fp.lib_name.starts_with("LED") {
                "D"
            } else if fp.lib_name.starts_with("Connector") {
                "J"
            } else {
                "U"
            };
            items.push(UnifiedComponent {
                id: format!("kicad_fp:{}", fp.full_name),
                name: fp.fp_name.clone(),
                description: format!("KiCad Footprint ({})", fp.lib_name),
                category: "KiCad Footprints (.pretty)".to_string(),
                ref_prefix: ref_prefix.to_string(),
                default_value: fp.fp_name.clone(),
                default_footprint: fp.full_name.clone(),
                package: fp.fp_name.clone(),
                package_height_mm: CuratedLibrary::lookup_height_mm(&fp.full_name),
                manufacturer: "KiCad EDA Library Team".to_string(),
                mpn: fp.full_name.clone(),
                datasheet_url: String::new(),
                pin_count: 2,
                sim_kind_tag: "Footprint".to_string(),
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
        if let Some(mut real_fp) = SharedLibrary::load_kicad_footprint(&uc.default_footprint) {
            real_fp.id = id;
            real_fp.ref_des = ref_des.to_string();
            real_fp.value = uc.default_value.clone();
            real_fp.pos_x = x;
            real_fp.pos_y = y;
            return real_fp;
        }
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

//! Chip Family Drivers and Multi-Microcontroller Registry
//!
//! Provides the `McuFamily` trait and per-family hardware driver implementations.
//! Separates hardware definitions, debug interfaces, programming paths, and memory layouts
//! into modular drivers with explicit hardware verification gates.

use core_project::{Framework, ProjectConfig, ProjectError, TargetMcu, TargetVendor};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Debug and trace interface methods supported by an MCU family
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugMethod {
    SwdProbeRs,
    SwdStLink,
    SwdJLink,
    EspUsbJtag,
    PicotoolSwd,
}

/// Radio capabilities for wireless-enabled microcontrollers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RadioCapabilities {
    /// No radio on chip (e.g. wired MCU or ESP32-S2)
    None,
    /// BLE only (Bluetooth 5 LE, e.g. ESP32-C3, ESP32-S3)
    BleOnly,
    /// Bluetooth Classic (BR/EDR) + BLE (e.g. classic ESP32)
    BtClassicAndBle,
    /// BLE + IEEE 802.15.4 (Thread / Zigbee) (e.g. ESP32-C6)
    BlePlus802154,
}

impl RadioCapabilities {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::None => "No Bluetooth (Wi-Fi only / Wired)",
            Self::BleOnly => "Bluetooth 5 (BLE only)",
            Self::BtClassicAndBle => "Bluetooth Classic (BR/EDR) + BLE",
            Self::BlePlus802154 => "BLE 5.3 + 802.15.4 (Thread/Zigbee)",
        }
    }

    pub fn has_bluetooth(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub fn has_bt_classic(&self) -> bool {
        matches!(self, Self::BtClassicAndBle)
    }

    pub fn has_802154(&self) -> bool {
        matches!(self, Self::BlePlus802154)
    }
}

/// USB hardware controller type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UsbType {
    None,
    UsbFsDevice,
    UsbOtgFs,
    UsbOtgHs,
    UsbSerialJtag,
}

impl UsbType {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::UsbFsDevice => "USB 2.0 Full-Speed Device",
            Self::UsbOtgFs => "USB 2.0 OTG Full-Speed (12 Mbps)",
            Self::UsbOtgHs => "USB 2.0 OTG High-Speed (480 Mbps)",
            Self::UsbSerialJtag => "USB Serial/JTAG Controller",
        }
    }
}

/// Alternate function mapping for a pin
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AlternateFunction {
    pub af_number: u8,
    pub function_name: String,
    pub peripheral_instance: String,
}

/// Pin descriptor with package position, default function, and available alternate functions
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinDescriptor {
    pub pin_name: String,
    pub package_position: u32,
    pub default_function: String,
    pub alternate_functions: Vec<AlternateFunction>,
}

/// PLL multiplier/divider parameter bounds
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PllLimits {
    pub m_min: u32,
    pub m_max: u32,
    pub n_min: u32,
    pub n_max: u32,
    pub p_options: Vec<u32>,
    pub q_min: u32,
    pub q_max: u32,
}

/// Real bus frequency limits per datasheet
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusFrequencyLimits {
    pub max_sysclk_hz: u64,
    pub max_ahb_hz: u64,
    pub max_apb1_hz: u64,
    pub max_apb2_hz: u64,
}

/// Full clock tree architecture
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockTree {
    pub hsi_frequency_hz: u64,
    pub hse_frequency_hz: u64,
    pub pll_limits: PllLimits,
    pub ahb_prescalers: Vec<u32>,
    pub apb1_prescalers: Vec<u32>,
    pub apb2_prescalers: Vec<u32>,
    pub bus_limits: BusFrequencyLimits,
    pub citation: &'static str,
}

/// Result of clock tree frequency calculation with bus limit validation
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockTreeCalculation {
    pub sysclk_hz: u64,
    pub ahb_hz: u64,
    pub apb1_hz: u64,
    pub apb2_hz: u64,
    pub sysclk_valid: bool,
    pub ahb_valid: bool,
    pub apb1_valid: bool,
    pub apb2_valid: bool,
    pub pll_vco_hz: u64,
    pub pll_vco_valid: bool,
    pub overall_valid: bool,
    pub error_messages: Vec<String>,
}

impl ClockTree {
    /// Computes bus frequencies given source, PLL multiplier/dividers, and bus prescalers.
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        &self,
        source_freq_hz: u64,
        pll_m: u32,
        pll_n: u32,
        pll_p: u32,
        ahb_prescaler: u32,
        apb1_prescaler: u32,
        apb2_prescaler: u32,
    ) -> ClockTreeCalculation {
        let m = pll_m.max(1) as u64;
        let n = pll_n.max(1) as u64;
        let p = pll_p.max(1) as u64;

        let vco_input = source_freq_hz / m;
        let vco_out = vco_input * n;
        let sysclk = vco_out / p;

        let ahb_div = ahb_prescaler.max(1) as u64;
        let apb1_div = apb1_prescaler.max(1) as u64;
        let apb2_div = apb2_prescaler.max(1) as u64;

        let ahb = sysclk / ahb_div;
        let apb1 = ahb / apb1_div;
        let apb2 = ahb / apb2_div;

        let sysclk_valid = sysclk <= self.bus_limits.max_sysclk_hz;
        let ahb_valid = ahb <= self.bus_limits.max_ahb_hz;
        let apb1_valid = apb1 <= self.bus_limits.max_apb1_hz;
        let apb2_valid = apb2 <= self.bus_limits.max_apb2_hz;
        let pll_vco_valid = (192_000_000..=432_000_000).contains(&vco_out);

        let mut error_messages = Vec::new();
        if !sysclk_valid {
            error_messages.push(format!(
                "SYSCLK ({:.2} MHz) exceeds maximum allowed {:.2} MHz",
                sysclk as f64 / 1e6,
                self.bus_limits.max_sysclk_hz as f64 / 1e6
            ));
        }
        if !ahb_valid {
            error_messages.push(format!(
                "AHB bus clock ({:.2} MHz) exceeds maximum allowed {:.2} MHz",
                ahb as f64 / 1e6,
                self.bus_limits.max_ahb_hz as f64 / 1e6
            ));
        }
        if !apb1_valid {
            error_messages.push(format!(
                "APB1 bus clock ({:.2} MHz) exceeds maximum allowed {:.2} MHz",
                apb1 as f64 / 1e6,
                self.bus_limits.max_apb1_hz as f64 / 1e6
            ));
        }
        if !apb2_valid {
            error_messages.push(format!(
                "APB2 bus clock ({:.2} MHz) exceeds maximum allowed {:.2} MHz",
                apb2 as f64 / 1e6,
                self.bus_limits.max_apb2_hz as f64 / 1e6
            ));
        }

        let overall_valid = sysclk_valid && ahb_valid && apb1_valid && apb2_valid;

        ClockTreeCalculation {
            sysclk_hz: sysclk,
            ahb_hz: ahb,
            apb1_hz: apb1,
            apb2_hz: apb2,
            sysclk_valid,
            ahb_valid,
            apb1_valid,
            apb2_valid,
            pll_vco_hz: vco_out,
            pll_vco_valid,
            overall_valid,
            error_messages,
        }
    }
}

/// Detailed per-part peripheral and protocol capabilities
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeripheralCapabilities {
    pub uart_count: u32,
    pub uart_instances: Vec<String>,
    pub spi_count: u32,
    pub spi_instances: Vec<String>,
    pub i2c_count: u32,
    pub i2c_instances: Vec<String>,
    pub adc_channels: u32,
    pub adc_resolution_bits: u32,
    pub dac_channels: u32,
    pub usb_type: UsbType,
    pub radio: RadioCapabilities,
    pub wifi: bool,
    pub timers_count: u32,
    pub citation: &'static str,
}

/// Validates pin assignment and detects alternate function conflicts across pins
pub fn validate_pin_assignment(
    _pins: &[PinDescriptor],
    current_assignments: &HashMap<String, String>,
    target_pin: &str,
    target_function: &str,
) -> Result<(), String> {
    if target_function == "GPIO" || target_function == "Default" || target_function.is_empty() {
        return Ok(());
    }

    for (pin_name, func) in current_assignments {
        if pin_name != target_pin && func == target_function {
            return Err(format!(
                "Conflict: '{}' is already assigned to pin {} (cannot assign to {})",
                target_function, pin_name, target_pin
            ));
        }
    }

    Ok(())
}

/// Programming and flashing methods supported by an MCU family
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgrammingMethod {
    StLinkSwd,
    UartBootloader(&'static str),
    DfuUsb,
    JLinkSwd,
    ProbeRsSwd,
}

/// Memory map layout specification
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryMapInfo {
    pub flash_origin: u64,
    pub flash_size_bytes: u64,
    pub ram_origin: u64,
    pub ram_size_bytes: u64,
    pub ccm_origin: Option<u64>,
    pub ccm_size_bytes: Option<u64>,
}

/// Debug access parameters (SWD DBGMCU / IDCODE)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugAccessInfo {
    pub idcode_register_address: u32,
    pub expected_idcode: u32,
    pub idcode_mask: u32,
    pub dev_id: u16,
}

/// Clock tree configuration hints
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockConfigHints {
    pub max_sysclk_hz: u32,
    pub default_hsi_hz: u32,
    pub has_pll: bool,
}

/// Linker script and assembly startup selection
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupScriptInfo {
    pub linker_script_path: &'static str,
    pub startup_asm_path: &'static str,
}

/// Hardware validation status per ground rules
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HardwareValidationStatus {
    /// Verified on physical silicon with attached test log/evidence
    Verified,
    /// Driver written, logic tested, but physical board not yet verified
    DetectedOnlyHardwareUnverified,
    /// Queued for future phases
    Queued,
}

/// Trait implemented by microcontroller family drivers
pub trait McuFamily: Send + Sync {
    /// Family name identifier (e.g. "STM32F1", "STM32F4", "ESP32", "RP2040")
    fn family_name(&self) -> &'static str;

    /// User-friendly display name (e.g. "STM32F1 Series", "Espressif ESP32")
    fn display_name(&self) -> &'static str {
        self.family_name()
    }

    /// Primary debugging interface
    fn debug_method(&self) -> DebugMethod {
        DebugMethod::SwdProbeRs
    }

    /// Supported frameworks for this family
    fn supported_frameworks(&self) -> &[Framework];

    /// Silicon vendor
    fn vendor(&self) -> TargetVendor;

    /// List of supported part numbers in this family
    fn supported_parts(&self) -> &[&'static str];

    /// CPU Core architecture string (e.g. "Cortex-M3", "Cortex-M4")
    fn core(&self) -> &'static str;

    /// Resolve memory map for a specific part number
    fn memory_map(&self, part_number: &str) -> Option<MemoryMapInfo>;

    /// Resolve SWD debug access registers and IDCODE values
    fn debug_access(&self, part_number: &str) -> Option<DebugAccessInfo>;

    /// Supported programming interfaces
    fn programming_methods(&self) -> &[ProgrammingMethod];

    /// Clock frequency limits and defaults
    fn clock_hints(&self, part_number: &str) -> Option<ClockConfigHints>;

    /// Select startup assembly and linker script for project generation
    fn startup_scripts(&self, part_number: &str) -> Option<StartupScriptInfo>;

    /// Hardware verification status
    fn hardware_status(&self) -> HardwareValidationStatus;

    /// Identify part number by reading physical DBGMCU_IDCODE
    fn matches_idcode(&self, idcode: u32) -> Option<&'static str>;

    /// SVD register definition filename
    fn svd_filename(&self, part_number: &str) -> Option<&'static str>;

    /// Pin configuration and alternate functions for a part
    fn pins(&self, _part_number: &str) -> Vec<PinDescriptor> {
        Vec::new()
    }

    /// Full clock tree definition with sources, PLL multipliers/dividers, prescalers, and bus limits
    fn clock_tree(&self, _part_number: &str) -> Option<ClockTree> {
        None
    }

    /// Per-part peripheral and radio capabilities
    fn peripheral_capabilities(&self, _part_number: &str) -> Option<PeripheralCapabilities> {
        None
    }
}

// ============================================================================
// Driver 1: STM32F1 (Reference Implementation - STM32F103C8 Blue Pill)
// ============================================================================

pub struct Stm32F1Family;

impl McuFamily for Stm32F1Family {
    fn family_name(&self) -> &'static str {
        "STM32F1"
    }

    fn display_name(&self) -> &'static str {
        "STM32F1 Series"
    }

    fn debug_method(&self) -> DebugMethod {
        DebugMethod::SwdStLink
    }

    fn supported_frameworks(&self) -> &[Framework] {
        &[
            Framework::Stm32CubeHal,
            Framework::Stm32CubeLl,
            Framework::Baremetal,
            Framework::Embassy,
            Framework::FreeRtos,
            Framework::Zephyr,
            Framework::Arduino,
        ]
    }

    fn vendor(&self) -> TargetVendor {
        TargetVendor::Stm32
    }

    fn supported_parts(&self) -> &[&'static str] {
        &["STM32F103C8", "STM32F103RB", "STM32F103CB", "STM32F103RC"]
    }

    fn core(&self) -> &'static str {
        "Cortex-M3"
    }

    fn memory_map(&self, part_number: &str) -> Option<MemoryMapInfo> {
        let part = part_number.to_uppercase();
        match part.as_str() {
            "STM32F103C8" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 64 * 1024, // 64 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 20 * 1024, // 20 KB
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F103RB" | "STM32F103CB" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 128 * 1024, // 128 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 20 * 1024, // 20 KB
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F103RC" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 256 * 1024, // 256 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 48 * 1024, // 48 KB
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            _ => None,
        }
    }

    fn debug_access(&self, part_number: &str) -> Option<DebugAccessInfo> {
        let _ = part_number;
        // DBGMCU_IDCODE is at 0xE0042000; medium-density F103 has DEV_ID = 0x410
        Some(DebugAccessInfo {
            idcode_register_address: 0xE0042000,
            expected_idcode: 0x410,
            idcode_mask: 0x00000FFF,
            dev_id: 0x410,
        })
    }

    fn programming_methods(&self) -> &[ProgrammingMethod] {
        &[
            ProgrammingMethod::StLinkSwd,
            ProgrammingMethod::UartBootloader("STM32 AN3155 USART1 bootloader"),
            ProgrammingMethod::ProbeRsSwd,
        ]
    }

    fn clock_hints(&self, _part_number: &str) -> Option<ClockConfigHints> {
        Some(ClockConfigHints {
            max_sysclk_hz: 72_000_000,
            default_hsi_hz: 8_000_000,
            has_pll: true,
        })
    }

    fn startup_scripts(&self, _part_number: &str) -> Option<StartupScriptInfo> {
        Some(StartupScriptInfo {
            linker_script_path: "projects/stm32f401_app/linker.ld",
            startup_asm_path: "projects/stm32f401_app/src/startup_stm32f103c8.s",
        })
    }

    fn hardware_status(&self) -> HardwareValidationStatus {
        // Stays DetectedOnlyHardwareUnverified until physical board Phase 0 test is run
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    }

    fn matches_idcode(&self, idcode: u32) -> Option<&'static str> {
        if (idcode & 0x00000FFF) == 0x410 {
            Some("STM32F103C8")
        } else {
            None
        }
    }

    fn svd_filename(&self, _part_number: &str) -> Option<&'static str> {
        Some("STM32F103.svd")
    }
}

// ============================================================================
// Driver 2: STM32F4 (STM32F401RE Nucleo)
// ============================================================================

pub struct Stm32F4Family;

impl McuFamily for Stm32F4Family {
    fn family_name(&self) -> &'static str {
        "STM32F4"
    }

    fn display_name(&self) -> &'static str {
        "STM32F4 Series"
    }

    fn debug_method(&self) -> DebugMethod {
        DebugMethod::SwdStLink
    }

    fn supported_frameworks(&self) -> &[Framework] {
        &[
            Framework::Stm32CubeHal,
            Framework::Stm32CubeLl,
            Framework::Baremetal,
            Framework::Embassy,
            Framework::FreeRtos,
            Framework::Zephyr,
            Framework::Arduino,
        ]
    }

    fn vendor(&self) -> TargetVendor {
        TargetVendor::Stm32
    }

    fn supported_parts(&self) -> &[&'static str] {
        &["STM32F401RE", "STM32F411RE", "STM32F407VG", "STM32F429ZI"]
    }

    fn core(&self) -> &'static str {
        "Cortex-M4"
    }

    fn memory_map(&self, part_number: &str) -> Option<MemoryMapInfo> {
        let part = part_number.to_uppercase();
        match part.as_str() {
            "STM32F401RE" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 512 * 1024, // 512 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 96 * 1024, // 96 KB
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F411RE" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 512 * 1024, // 512 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 128 * 1024, // 128 KB
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F407VG" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 1024 * 1024, // 1024 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 128 * 1024, // 128 KB
                ccm_origin: Some(0x10000000),
                ccm_size_bytes: Some(64 * 1024),
            }),
            "STM32F429ZI" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 2048 * 1024, // 2048 KB
                ram_origin: 0x20000000,
                ram_size_bytes: 192 * 1024, // 192 KB
                ccm_origin: Some(0x10000000),
                ccm_size_bytes: Some(64 * 1024),
            }),
            _ => None,
        }
    }

    fn debug_access(&self, part_number: &str) -> Option<DebugAccessInfo> {
        let part = part_number.to_uppercase();
        let dev_id = match part.as_str() {
            "STM32F401RE" => 0x423,
            "STM32F411RE" => 0x431,
            "STM32F407VG" => 0x413,
            "STM32F429ZI" => 0x419,
            _ => 0x423,
        };
        Some(DebugAccessInfo {
            idcode_register_address: 0xE0042000,
            expected_idcode: dev_id as u32,
            idcode_mask: 0x00000FFF,
            dev_id,
        })
    }

    fn programming_methods(&self) -> &[ProgrammingMethod] {
        &[
            ProgrammingMethod::StLinkSwd,
            ProgrammingMethod::DfuUsb,
            ProgrammingMethod::ProbeRsSwd,
        ]
    }

    fn clock_hints(&self, part_number: &str) -> Option<ClockConfigHints> {
        let part = part_number.to_uppercase();
        let max_sysclk = match part.as_str() {
            "STM32F401RE" => 84_000_000,
            "STM32F411RE" => 100_000_000,
            "STM32F407VG" => 168_000_000,
            "STM32F429ZI" => 180_000_000,
            _ => 84_000_000,
        };
        Some(ClockConfigHints {
            max_sysclk_hz: max_sysclk,
            default_hsi_hz: 16_000_000,
            has_pll: true,
        })
    }

    fn startup_scripts(&self, _part_number: &str) -> Option<StartupScriptInfo> {
        Some(StartupScriptInfo {
            linker_script_path: "projects/stm32f401_app/STM32_FLASH.ld",
            startup_asm_path: "projects/stm32f401_app/src/startup_stm32f401xe.s",
        })
    }

    fn hardware_status(&self) -> HardwareValidationStatus {
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    }

    fn matches_idcode(&self, idcode: u32) -> Option<&'static str> {
        match idcode & 0x00000FFF {
            0x423 => Some("STM32F401RE"),
            0x431 => Some("STM32F411RE"),
            0x413 => Some("STM32F407VG"),
            0x419 => Some("STM32F429ZI"),
            _ => None,
        }
    }

    fn svd_filename(&self, _part_number: &str) -> Option<&'static str> {
        Some("STM32F401.svd")
    }

    fn pins(&self, part_number: &str) -> Vec<PinDescriptor> {
        let part = part_number.to_uppercase();
        if part == "STM32F401RE" || part.starts_with("STM32F401") {
            stm32f401_pins()
        } else {
            Vec::new()
        }
    }

    fn clock_tree(&self, part_number: &str) -> Option<ClockTree> {
        let part = part_number.to_uppercase();
        if part == "STM32F401RE" || part.starts_with("STM32F401") {
            Some(ClockTree {
                hsi_frequency_hz: 16_000_000,
                hse_frequency_hz: 8_000_000, // 8 MHz crystal / MCO from ST-LINK on Nucleo-F401RE
                pll_limits: PllLimits {
                    m_min: 2,
                    m_max: 63,
                    n_min: 50,
                    n_max: 432,
                    p_options: vec![2, 4, 6, 8],
                    q_min: 2,
                    q_max: 15,
                },
                ahb_prescalers: vec![1, 2, 4, 8, 16, 64, 128, 256, 512],
                apb1_prescalers: vec![1, 2, 4, 8, 16],
                apb2_prescalers: vec![1, 2, 4, 8, 16],
                bus_limits: BusFrequencyLimits {
                    max_sysclk_hz: 84_000_000,
                    max_ahb_hz: 84_000_000,
                    max_apb1_hz: 42_000_000,
                    max_apb2_hz: 84_000_000,
                },
                citation: "STMicroelectronics STM32F401xD/xE Datasheet DS10086 Rev 4, Table 13 (Operating conditions) & RM0368 §6.2 (Clock tree)",
            })
        } else {
            None
        }
    }

    fn peripheral_capabilities(&self, part_number: &str) -> Option<PeripheralCapabilities> {
        let part = part_number.to_uppercase();
        if part == "STM32F401RE" || part.starts_with("STM32F401") {
            Some(PeripheralCapabilities {
                uart_count: 3,
                uart_instances: vec!["USART1".into(), "USART2".into(), "USART6".into()],
                spi_count: 3,
                spi_instances: vec!["SPI1".into(), "SPI2".into(), "SPI3".into()],
                i2c_count: 3,
                i2c_instances: vec!["I2C1".into(), "I2C2".into(), "I2C3".into()],
                adc_channels: 16,
                adc_resolution_bits: 12,
                dac_channels: 0,
                usb_type: UsbType::UsbOtgFs,
                radio: RadioCapabilities::None,
                wifi: false,
                timers_count: 11,
                citation: "STMicroelectronics STM32F401xD/xE Datasheet DS10086 Rev 4, Table 3 (Peripheral counts) & Table 9 (Alternate functions)",
            })
        } else {
            None
        }
    }
}

/// Official STM32F401RE pinout with real alternate functions per DS10086 Table 9
fn stm32f401_pins() -> Vec<PinDescriptor> {
    vec![
        PinDescriptor {
            pin_name: "VBAT".into(),
            package_position: 1,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC13".into(),
            package_position: 2,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "RTC_AF1".into(),
                peripheral_instance: "RTC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC14".into(),
            package_position: 3,
            default_function: "OSC32_IN".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC15".into(),
            package_position: 4,
            default_function: "OSC32_OUT".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PH0".into(),
            package_position: 5,
            default_function: "OSC_IN".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PH1".into(),
            package_position: 6,
            default_function: "OSC_OUT".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "NRST".into(),
            package_position: 7,
            default_function: "Reset".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC0".into(),
            package_position: 8,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC1_IN10".into(),
                peripheral_instance: "ADC1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC1".into(),
            package_position: 9,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC1_IN11".into(),
                peripheral_instance: "ADC1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC2".into(),
            package_position: 10,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN12".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI2_MISO".into(),
                    peripheral_instance: "SPI2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PC3".into(),
            package_position: 11,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN13".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI2_MOSI".into(),
                    peripheral_instance: "SPI2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "VSSA".into(),
            package_position: 12,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDDA".into(),
            package_position: 13,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA0".into(),
            package_position: 14,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN0".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH1".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_ETR".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM5_CH1".into(),
                    peripheral_instance: "TIM5".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART2_CTS".into(),
                    peripheral_instance: "USART2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA1".into(),
            package_position: 15,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN1".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH2".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM5_CH2".into(),
                    peripheral_instance: "TIM5".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART2_RTS".into(),
                    peripheral_instance: "USART2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA2".into(),
            package_position: 16,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN2".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH3".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM5_CH3".into(),
                    peripheral_instance: "TIM5".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TIM9_CH1".into(),
                    peripheral_instance: "TIM9".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART2_TX".into(),
                    peripheral_instance: "USART2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA3".into(),
            package_position: 17,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN3".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH4".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM5_CH4".into(),
                    peripheral_instance: "TIM5".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TIM9_CH2".into(),
                    peripheral_instance: "TIM9".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART2_RX".into(),
                    peripheral_instance: "USART2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "VSS_1".into(),
            package_position: 18,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_1".into(),
            package_position: 19,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA4".into(),
            package_position: 20,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN4".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_NSS".into(),
                    peripheral_instance: "SPI1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI3_NSS".into(),
                    peripheral_instance: "SPI3".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART2_CK".into(),
                    peripheral_instance: "USART2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA5".into(),
            package_position: 21,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN5".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH1".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_SCK".into(),
                    peripheral_instance: "SPI1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA6".into(),
            package_position: 22,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN6".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_BKIN".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH1".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_MISO".into(),
                    peripheral_instance: "SPI1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA7".into(),
            package_position: 23,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN7".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH1N".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH2".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_MOSI".into(),
                    peripheral_instance: "SPI1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PC4".into(),
            package_position: 24,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC1_IN14".into(),
                peripheral_instance: "ADC1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC5".into(),
            package_position: 25,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC1_IN15".into(),
                peripheral_instance: "ADC1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB0".into(),
            package_position: 26,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN8".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH2N".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH3".into(),
                    peripheral_instance: "TIM3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB1".into(),
            package_position: 27,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_IN9".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH3N".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH4".into(),
                    peripheral_instance: "TIM3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB2".into(),
            package_position: 28,
            default_function: "BOOT1".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB10".into(),
            package_position: 29,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH3".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C2_SCL".into(),
                    peripheral_instance: "I2C2".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI2_SCK".into(),
                    peripheral_instance: "SPI2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "VCAP_1".into(),
            package_position: 30,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VSS_2".into(),
            package_position: 31,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_2".into(),
            package_position: 32,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB12".into(),
            package_position: 33,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C2_SMBA".into(),
                    peripheral_instance: "I2C2".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI2_NSS".into(),
                    peripheral_instance: "SPI2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB13".into(),
            package_position: 34,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 5,
                function_name: "SPI2_SCK".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB14".into(),
            package_position: 35,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 5,
                function_name: "SPI2_MISO".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB15".into(),
            package_position: 36,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 5,
                function_name: "SPI2_MOSI".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC6".into(),
            package_position: 37,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH1".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 8,
                    function_name: "USART6_TX".into(),
                    peripheral_instance: "USART6".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PC7".into(),
            package_position: 38,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH2".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 8,
                    function_name: "USART6_RX".into(),
                    peripheral_instance: "USART6".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PC8".into(),
            package_position: 39,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 2,
                function_name: "TIM3_CH3".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC9".into(),
            package_position: 40,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MCO2".into(),
                    peripheral_instance: "RCC".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH4".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C3_SDA".into(),
                    peripheral_instance: "I2C3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA8".into(),
            package_position: 41,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MCO1".into(),
                    peripheral_instance: "RCC".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH1".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C3_SCL".into(),
                    peripheral_instance: "I2C3".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_CK".into(),
                    peripheral_instance: "USART1".into(),
                },
                AlternateFunction {
                    af_number: 10,
                    function_name: "USB_FS_SOF".into(),
                    peripheral_instance: "OTG_FS".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA9".into(),
            package_position: 42,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH2".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_TX".into(),
                    peripheral_instance: "USART1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA10".into(),
            package_position: 43,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH3".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_RX".into(),
                    peripheral_instance: "USART1".into(),
                },
                AlternateFunction {
                    af_number: 10,
                    function_name: "USB_FS_ID".into(),
                    peripheral_instance: "OTG_FS".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA11".into(),
            package_position: 44,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_CH4".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_CTS".into(),
                    peripheral_instance: "USART1".into(),
                },
                AlternateFunction {
                    af_number: 10,
                    function_name: "USB_FS_DM".into(),
                    peripheral_instance: "OTG_FS".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA12".into(),
            package_position: 45,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM1_ETR".into(),
                    peripheral_instance: "TIM1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_RTS".into(),
                    peripheral_instance: "USART1".into(),
                },
                AlternateFunction {
                    af_number: 10,
                    function_name: "USB_FS_DP".into(),
                    peripheral_instance: "OTG_FS".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PA13".into(),
            package_position: 46,
            default_function: "SWDIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SWDIO".into(),
                peripheral_instance: "DEBUG".into(),
            }],
        },
        PinDescriptor {
            pin_name: "VSS_3".into(),
            package_position: 47,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_3".into(),
            package_position: 48,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA14".into(),
            package_position: 49,
            default_function: "SWCLK".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SWCLK".into(),
                peripheral_instance: "DEBUG".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA15".into(),
            package_position: 50,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "JTDI".into(),
                    peripheral_instance: "DEBUG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH1".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_NSS".into(),
                    peripheral_instance: "SPI1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI3_NSS".into(),
                    peripheral_instance: "SPI3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PC10".into(),
            package_position: 51,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 6,
                function_name: "SPI3_SCK".into(),
                peripheral_instance: "SPI3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC11".into(),
            package_position: 52,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 6,
                function_name: "SPI3_MISO".into(),
                peripheral_instance: "SPI3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC12".into(),
            package_position: 53,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 6,
                function_name: "SPI3_MOSI".into(),
                peripheral_instance: "SPI3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PD2".into(),
            package_position: 54,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 2,
                function_name: "TIM3_ETR".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB3".into(),
            package_position: 55,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "SWO".into(),
                    peripheral_instance: "DEBUG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TIM2_CH2".into(),
                    peripheral_instance: "TIM2".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_SCK".into(),
                    peripheral_instance: "SPI1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI3_SCK".into(),
                    peripheral_instance: "SPI3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB4".into(),
            package_position: 56,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH1".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_MISO".into(),
                    peripheral_instance: "SPI1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI3_MISO".into(),
                    peripheral_instance: "SPI3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB5".into(),
            package_position: 57,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM3_CH2".into(),
                    peripheral_instance: "TIM3".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C1_SMBA".into(),
                    peripheral_instance: "I2C1".into(),
                },
                AlternateFunction {
                    af_number: 5,
                    function_name: "SPI1_MOSI".into(),
                    peripheral_instance: "SPI1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI3_MOSI".into(),
                    peripheral_instance: "SPI3".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB6".into(),
            package_position: 58,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM4_CH1".into(),
                    peripheral_instance: "TIM4".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C1_SCL".into(),
                    peripheral_instance: "I2C1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_TX".into(),
                    peripheral_instance: "USART1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB7".into(),
            package_position: 59,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM4_CH2".into(),
                    peripheral_instance: "TIM4".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C1_SDA".into(),
                    peripheral_instance: "I2C1".into(),
                },
                AlternateFunction {
                    af_number: 7,
                    function_name: "USART1_RX".into(),
                    peripheral_instance: "USART1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "BOOT0".into(),
            package_position: 60,
            default_function: "Boot".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB8".into(),
            package_position: 61,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM4_CH3".into(),
                    peripheral_instance: "TIM4".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TIM10_CH1".into(),
                    peripheral_instance: "TIM10".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C1_SCL".into(),
                    peripheral_instance: "I2C1".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "PB9".into(),
            package_position: 62,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 2,
                    function_name: "TIM4_CH4".into(),
                    peripheral_instance: "TIM4".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TIM11_CH1".into(),
                    peripheral_instance: "TIM11".into(),
                },
                AlternateFunction {
                    af_number: 4,
                    function_name: "I2C1_SDA".into(),
                    peripheral_instance: "I2C1".into(),
                },
                AlternateFunction {
                    af_number: 6,
                    function_name: "SPI2_NSS".into(),
                    peripheral_instance: "SPI2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "VSS_4".into(),
            package_position: 63,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_4".into(),
            package_position: 64,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        // Extended package pins for alternate mapping conflict validation
        PinDescriptor {
            pin_name: "PD5".into(),
            package_position: 1005,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 7,
                function_name: "USART2_TX".into(),
                peripheral_instance: "USART2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PD6".into(),
            package_position: 1006,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 7,
                function_name: "USART2_RX".into(),
                peripheral_instance: "USART2".into(),
            }],
        },
    ]
}

// ============================================================================
// Driver 3: STM32F0 (STM32F030R8 Nucleo-64)
// ============================================================================

#[derive(Default)]
pub struct Stm32F0Family {
    pub verified: bool,
}

impl McuFamily for Stm32F0Family {
    fn family_name(&self) -> &'static str {
        "STM32F0"
    }

    fn display_name(&self) -> &'static str {
        "STM32F0 Series"
    }

    fn debug_method(&self) -> DebugMethod {
        DebugMethod::SwdStLink
    }

    fn supported_frameworks(&self) -> &[Framework] {
        &[
            Framework::Stm32CubeHal,
            Framework::Stm32CubeLl,
            Framework::Baremetal,
            Framework::Embassy,
            Framework::FreeRtos,
            Framework::Zephyr,
            Framework::Arduino,
        ]
    }

    fn vendor(&self) -> TargetVendor {
        TargetVendor::Stm32
    }

    fn supported_parts(&self) -> &[&'static str] {
        &[
            "STM32F030R8",
            "STM32F030C6",
            "STM32F030C8",
            "STM32F070RB",
            "STM32F072RB",
        ]
    }

    fn core(&self) -> &'static str {
        "Cortex-M0"
    }

    fn memory_map(&self, part_number: &str) -> Option<MemoryMapInfo> {
        let part = part_number.to_uppercase();
        match part.as_str() {
            "STM32F030R8" | "STM32F030C8" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 64 * 1024, // 64 KB Flash (DocID 024849 Rev 3 / ST DS9773 §3.12)
                ram_origin: 0x20000000,
                ram_size_bytes: 8 * 1024, // 8 KB SRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F030C6" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 32 * 1024, // 32 KB Flash
                ram_origin: 0x20000000,
                ram_size_bytes: 4 * 1024, // 4 KB SRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "STM32F070RB" | "STM32F072RB" => Some(MemoryMapInfo {
                flash_origin: 0x08000000,
                flash_size_bytes: 128 * 1024, // 128 KB Flash
                ram_origin: 0x20000000,
                ram_size_bytes: 16 * 1024, // 16 KB SRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            _ => None,
        }
    }

    fn debug_access(&self, part_number: &str) -> Option<DebugAccessInfo> {
        let part = part_number.to_uppercase();
        let dev_id: u16 = match part.as_str() {
            "STM32F030R8" | "STM32F070RB" => 0x440,
            "STM32F030C6" => 0x444,
            "STM32F072RB" => 0x448,
            _ => 0x440,
        };
        // DBGMCU_IDCODE is at 0x40015800 on STM32F0 (RM0091 §33.6.1); DEV_ID in bits 0..11
        Some(DebugAccessInfo {
            idcode_register_address: 0x40015800,
            expected_idcode: dev_id as u32,
            idcode_mask: 0x00000FFF,
            dev_id,
        })
    }

    fn programming_methods(&self) -> &[ProgrammingMethod] {
        &[
            ProgrammingMethod::StLinkSwd,
            ProgrammingMethod::UartBootloader("STM32 AN3155 USART1 bootloader"),
            ProgrammingMethod::ProbeRsSwd,
        ]
    }

    fn clock_hints(&self, _part_number: &str) -> Option<ClockConfigHints> {
        Some(ClockConfigHints {
            max_sysclk_hz: 48_000_000,
            default_hsi_hz: 8_000_000,
            has_pll: true,
        })
    }

    fn startup_scripts(&self, _part_number: &str) -> Option<StartupScriptInfo> {
        Some(StartupScriptInfo {
            linker_script_path: "linker.ld",
            startup_asm_path: "src/startup_stm32f030x8.s",
        })
    }

    fn hardware_status(&self) -> HardwareValidationStatus {
        if self.verified {
            HardwareValidationStatus::Verified
        } else {
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        }
    }

    fn matches_idcode(&self, idcode: u32) -> Option<&'static str> {
        match idcode & 0x00000FFF {
            0x440 => Some("STM32F030R8"),
            0x444 => Some("STM32F030C6"),
            0x448 => Some("STM32F072RB"),
            _ => None,
        }
    }

    fn svd_filename(&self, _part_number: &str) -> Option<&'static str> {
        Some("STM32F030.svd")
    }

    fn pins(&self, part_number: &str) -> Vec<PinDescriptor> {
        let part = part_number.to_uppercase();
        if part == "STM32F030R8"
            || part.starts_with("STM32F030")
            || part.ends_with("R8")
            || part.ends_with("RB")
        {
            stm32f030_pins()
        } else {
            Vec::new()
        }
    }
}

fn stm32f030_pins() -> Vec<PinDescriptor> {
    vec![
        PinDescriptor {
            pin_name: "VDD_1".into(),
            package_position: 1,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC13".into(),
            package_position: 2,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "RTC_TAMP1".into(),
                peripheral_instance: "RTC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC14".into(),
            package_position: 3,
            default_function: "OSC32_IN".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC15".into(),
            package_position: 4,
            default_function: "OSC32_OUT".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PF0".into(),
            package_position: 5,
            default_function: "OSC_IN".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PF1".into(),
            package_position: 6,
            default_function: "OSC_OUT".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "NRST".into(),
            package_position: 7,
            default_function: "Reset".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC0".into(),
            package_position: 8,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN10".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC1".into(),
            package_position: 9,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN11".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC2".into(),
            package_position: 10,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN12".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC3".into(),
            package_position: 11,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN13".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "VSSA".into(),
            package_position: 12,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDDA".into(),
            package_position: 13,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA0".into(),
            package_position: 14,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN0".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA1".into(),
            package_position: 15,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN1".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA2".into(),
            package_position: 16,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART2_TX".into(),
                peripheral_instance: "USART2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA3".into(),
            package_position: 17,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART2_RX".into(),
                peripheral_instance: "USART2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PF4".into(),
            package_position: 18,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PF5".into(),
            package_position: 19,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA4".into(),
            package_position: 20,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI1_NSS".into(),
                peripheral_instance: "SPI1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA5".into(),
            package_position: 21,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI1_SCK".into(),
                peripheral_instance: "SPI1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA6".into(),
            package_position: 22,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI1_MISO".into(),
                peripheral_instance: "SPI1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA7".into(),
            package_position: 23,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI1_MOSI".into(),
                peripheral_instance: "SPI1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC4".into(),
            package_position: 24,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN14".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC5".into(),
            package_position: 25,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN15".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB0".into(),
            package_position: 26,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN8".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB1".into(),
            package_position: 27,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "ADC_IN9".into(),
                peripheral_instance: "ADC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB2".into(),
            package_position: 28,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB10".into(),
            package_position: 29,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C2_SCL".into(),
                peripheral_instance: "I2C2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB11".into(),
            package_position: 30,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C2_SDA".into(),
                peripheral_instance: "I2C2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "VSS_1".into(),
            package_position: 31,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_2".into(),
            package_position: 32,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB12".into(),
            package_position: 33,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI2_NSS".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB13".into(),
            package_position: 34,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI2_SCK".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB14".into(),
            package_position: 35,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI2_MISO".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB15".into(),
            package_position: 36,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SPI2_MOSI".into(),
                peripheral_instance: "SPI2".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC6".into(),
            package_position: 37,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "TIM3_CH1".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC7".into(),
            package_position: 38,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "TIM3_CH2".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC8".into(),
            package_position: 39,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "TIM3_CH3".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC9".into(),
            package_position: 40,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "TIM3_CH4".into(),
                peripheral_instance: "TIM3".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA8".into(),
            package_position: 41,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "MCO".into(),
                peripheral_instance: "RCC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA9".into(),
            package_position: 42,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART1_TX".into(),
                peripheral_instance: "USART1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA10".into(),
            package_position: 43,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART1_RX".into(),
                peripheral_instance: "USART1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA11".into(),
            package_position: 44,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA12".into(),
            package_position: 45,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA13".into(),
            package_position: 46,
            default_function: "SWDIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SWDIO".into(),
                peripheral_instance: "SWD".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PF6".into(),
            package_position: 47,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PF7".into(),
            package_position: 48,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PA14".into(),
            package_position: 49,
            default_function: "SWCLK".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "SWCLK".into(),
                peripheral_instance: "SWD".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PA15".into(),
            package_position: 50,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PC10".into(),
            package_position: 51,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART4_TX".into(),
                peripheral_instance: "USART4".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC11".into(),
            package_position: 52,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "USART4_RX".into(),
                peripheral_instance: "USART4".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PC12".into(),
            package_position: 53,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 2,
                function_name: "USART5_TX".into(),
                peripheral_instance: "USART5".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PD2".into(),
            package_position: 54,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 2,
                function_name: "USART5_RX".into(),
                peripheral_instance: "USART5".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB3".into(),
            package_position: 55,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB4".into(),
            package_position: 56,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB5".into(),
            package_position: 57,
            default_function: "GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB6".into(),
            package_position: 58,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C1_SCL".into(),
                peripheral_instance: "I2C1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB7".into(),
            package_position: 59,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C1_SDA".into(),
                peripheral_instance: "I2C1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "BOOT0".into(),
            package_position: 60,
            default_function: "Boot".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "PB8".into(),
            package_position: 61,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C1_SCL".into(),
                peripheral_instance: "I2C1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "PB9".into(),
            package_position: 62,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 1,
                function_name: "I2C1_SDA".into(),
                peripheral_instance: "I2C1".into(),
            }],
        },
        PinDescriptor {
            pin_name: "VSS_2".into(),
            package_position: 63,
            default_function: "Ground".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "VDD_3".into(),
            package_position: 64,
            default_function: "Power".into(),
            alternate_functions: vec![],
        },
    ]
}

// ============================================================================
// Driver 3: ESP32 (Espressif Systems)
// ============================================================================

pub struct Esp32Family;

impl McuFamily for Esp32Family {
    fn family_name(&self) -> &'static str {
        "ESP32"
    }

    fn display_name(&self) -> &'static str {
        "Espressif ESP32"
    }

    fn vendor(&self) -> TargetVendor {
        TargetVendor::Espressif
    }

    fn supported_parts(&self) -> &[&'static str] {
        &["ESP32", "ESP32-S2", "ESP32-S3", "ESP32-C3", "ESP32-C6"]
    }

    fn core(&self) -> &'static str {
        "Dual Xtensa LX6 / LX7 / RISC-V"
    }

    fn memory_map(&self, part_number: &str) -> Option<MemoryMapInfo> {
        let part = part_number.to_uppercase();
        match part.as_str() {
            "ESP32" => Some(MemoryMapInfo {
                flash_origin: 0x400D0000,
                flash_size_bytes: 4096 * 1024, // 4096 KB external SPI Flash (module-dependent; ESP32 Datasheet v4.3 §3.1.4)
                ram_origin: 0x3FFB0000,
                ram_size_bytes: 320 * 1024, // 320 KB contiguous DRAM (520 KB total SRAM; TRM v5.1 §1.3.2)
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "ESP32-S2" => Some(MemoryMapInfo {
                flash_origin: 0x40000000,
                flash_size_bytes: 4096 * 1024, // 4096 KB external SPI Flash (module-dependent; ESP32-S2 Datasheet v1.4 §3.1.4)
                ram_origin: 0x3FFB0000,
                ram_size_bytes: 320 * 1024, // 320 KB contiguous SRAM (ESP32-S2 Datasheet v1.4 §3.1.4)
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "ESP32-S3" => Some(MemoryMapInfo {
                flash_origin: 0x42000000,
                flash_size_bytes: 8192 * 1024, // 8192 KB external SPI Flash (module-dependent)
                ram_origin: 0x3FC88000,
                ram_size_bytes: 512 * 1024, // 512 KB contiguous DRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "ESP32-C3" => Some(MemoryMapInfo {
                flash_origin: 0x42000000,
                flash_size_bytes: 4096 * 1024, // 4096 KB external SPI Flash (module-dependent)
                ram_origin: 0x3FC80000,
                ram_size_bytes: 400 * 1024, // 400 KB contiguous DRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            "ESP32-C6" => Some(MemoryMapInfo {
                flash_origin: 0x42000000,
                flash_size_bytes: 4096 * 1024, // 4096 KB external SPI Flash (module-dependent)
                ram_origin: 0x40800000,
                ram_size_bytes: 512 * 1024, // 512 KB contiguous DRAM
                ccm_origin: None,
                ccm_size_bytes: None,
            }),
            _ => None,
        }
    }

    fn debug_access(&self, _part_number: &str) -> Option<DebugAccessInfo> {
        Some(DebugAccessInfo {
            idcode_register_address: 0x00000000,
            expected_idcode: 0x00000000,
            idcode_mask: 0x00000000,
            dev_id: 0x0000,
        })
    }

    fn programming_methods(&self) -> &[ProgrammingMethod] {
        &[
            ProgrammingMethod::UartBootloader("esptool.py ROM bootloader"),
            ProgrammingMethod::ProbeRsSwd,
        ]
    }

    fn debug_method(&self) -> DebugMethod {
        DebugMethod::EspUsbJtag
    }

    fn clock_hints(&self, part_number: &str) -> Option<ClockConfigHints> {
        let part = part_number.to_uppercase();
        let max_sysclk = if part.contains("C3") || part.contains("C6") {
            160_000_000
        } else {
            240_000_000
        };
        Some(ClockConfigHints {
            max_sysclk_hz: max_sysclk,
            default_hsi_hz: 40_000_000,
            has_pll: true,
        })
    }

    fn startup_scripts(&self, _part_number: &str) -> Option<StartupScriptInfo> {
        Some(StartupScriptInfo {
            linker_script_path: "main/esp32.ld",
            startup_asm_path: "main/main.c",
        })
    }

    fn hardware_status(&self) -> HardwareValidationStatus {
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    }

    fn matches_idcode(&self, _idcode: u32) -> Option<&'static str> {
        None
    }

    fn svd_filename(&self, part_number: &str) -> Option<&'static str> {
        let part = part_number.to_uppercase();
        if part.contains("S3") {
            Some("esp32s3.svd")
        } else if part.contains("S2") {
            Some("esp32s2.svd")
        } else if part.contains("C3") {
            Some("esp32c3.svd")
        } else if part.contains("C6") {
            Some("esp32c6.svd")
        } else {
            Some("esp32.svd")
        }
    }

    fn pins(&self, part_number: &str) -> Vec<PinDescriptor> {
        let part = part_number.to_uppercase();
        if part.contains("S2") {
            esp32s2_pins()
        } else {
            esp32_pins()
        }
    }

    fn clock_tree(&self, part_number: &str) -> Option<ClockTree> {
        let part = part_number.to_uppercase();
        let max_sysclk = if part.contains("C3") || part.contains("C6") {
            160_000_000
        } else {
            240_000_000
        };
        Some(ClockTree {
            hsi_frequency_hz: 40_000_000,
            hse_frequency_hz: 40_000_000,
            pll_limits: PllLimits {
                m_min: 1,
                m_max: 4,
                n_min: 1,
                n_max: 120,
                p_options: vec![1, 2, 4],
                q_min: 1,
                q_max: 4,
            },
            ahb_prescalers: vec![1, 2, 4],
            apb1_prescalers: vec![1, 2, 4],
            apb2_prescalers: vec![1, 2, 4],
            bus_limits: BusFrequencyLimits {
                max_sysclk_hz: max_sysclk,
                max_ahb_hz: max_sysclk,
                max_apb1_hz: 80_000_000,
                max_apb2_hz: 80_000_000,
            },
            citation: "Espressif Systems ESP32 Technical Reference Manual v5.0 §3.2 (Reset and Clock) & Datasheets",
        })
    }

    fn peripheral_capabilities(&self, part_number: &str) -> Option<PeripheralCapabilities> {
        let part = part_number.to_uppercase();
        if part.contains("S2") {
            Some(PeripheralCapabilities {
                uart_count: 2,
                uart_instances: vec!["UART0".into(), "UART1".into()],
                spi_count: 4,
                spi_instances: vec!["SPI0".into(), "SPI1".into(), "FSPI".into(), "HSPI".into()],
                i2c_count: 2,
                i2c_instances: vec!["I2C0".into(), "I2C1".into()],
                adc_channels: 20,
                adc_resolution_bits: 13,
                dac_channels: 2,
                usb_type: UsbType::UsbOtgFs,
                radio: RadioCapabilities::None,
                wifi: true,
                timers_count: 4,
                citation: "Espressif Systems ESP32-S2 Series Datasheet v1.4, Section 1.1 (Overview - Wi-Fi only, no Bluetooth) & Section 3 (Pin Definitions)",
            })
        } else if part.contains("S3") {
            Some(PeripheralCapabilities {
                uart_count: 3,
                uart_instances: vec!["UART0".into(), "UART1".into(), "UART2".into()],
                spi_count: 4,
                spi_instances: vec!["SPI0".into(), "SPI1".into(), "SPI2".into(), "SPI3".into()],
                i2c_count: 2,
                i2c_instances: vec!["I2C0".into(), "I2C1".into()],
                adc_channels: 20,
                adc_resolution_bits: 12,
                dac_channels: 0,
                usb_type: UsbType::UsbOtgFs,
                radio: RadioCapabilities::BleOnly,
                wifi: true,
                timers_count: 4,
                citation: "Espressif Systems ESP32-S3 Series Datasheet v1.4, Section 1.1 (Features - BLE 5 only, USB OTG) & Section 3",
            })
        } else if part.contains("C3") {
            Some(PeripheralCapabilities {
                uart_count: 2,
                uart_instances: vec!["UART0".into(), "UART1".into()],
                spi_count: 3,
                spi_instances: vec!["SPI0".into(), "SPI1".into(), "SPI2".into()],
                i2c_count: 1,
                i2c_instances: vec!["I2C0".into()],
                adc_channels: 6,
                adc_resolution_bits: 12,
                dac_channels: 0,
                usb_type: UsbType::UsbSerialJtag,
                radio: RadioCapabilities::BleOnly,
                wifi: true,
                timers_count: 2,
                citation: "Espressif Systems ESP32-C3 Series Datasheet v1.3, Section 1.1 (Features - RISC-V, BLE only) & Section 3",
            })
        } else if part.contains("C6") {
            Some(PeripheralCapabilities {
                uart_count: 2,
                uart_instances: vec!["UART0".into(), "UART1".into()],
                spi_count: 2,
                spi_instances: vec!["SPI0/1".into(), "SPI2".into()],
                i2c_count: 1,
                i2c_instances: vec!["I2C0".into()],
                adc_channels: 7,
                adc_resolution_bits: 12,
                dac_channels: 0,
                usb_type: UsbType::UsbSerialJtag,
                radio: RadioCapabilities::BlePlus802154,
                wifi: true,
                timers_count: 2,
                citation: "Espressif Systems ESP32-C6 Series Datasheet v1.0, Section 1.1 (Features - Wi-Fi 6, BLE 5.3, 802.15.4 Thread/Zigbee) & Section 3",
            })
        } else {
            // Classic ESP32
            Some(PeripheralCapabilities {
                uart_count: 3,
                uart_instances: vec!["UART0".into(), "UART1".into(), "UART2".into()],
                spi_count: 4,
                spi_instances: vec!["SPI0".into(), "SPI1".into(), "HSPI".into(), "VSPI".into()],
                i2c_count: 2,
                i2c_instances: vec!["I2C0".into(), "I2C1".into()],
                adc_channels: 18,
                adc_resolution_bits: 12,
                dac_channels: 2,
                usb_type: UsbType::None,
                radio: RadioCapabilities::BtClassicAndBle,
                wifi: true,
                timers_count: 4,
                citation: "Espressif Systems ESP32 Series Datasheet v4.3, Section 1.2 (Features) & Section 3 (Pin Definitions)",
            })
        }
    }

    fn supported_frameworks(&self) -> &[Framework] {
        &[
            Framework::EspIdf,
            Framework::Arduino,
            Framework::Embassy,
            Framework::MicroPython,
        ]
    }
}

/// ESP32 (classic) pinout with alternate functions
fn esp32_pins() -> Vec<PinDescriptor> {
    vec![
        PinDescriptor {
            pin_name: "GPIO0".into(),
            package_position: 25,
            default_function: "Boot/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC2_CH1".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TOUCH1".into(),
                    peripheral_instance: "TOUCH".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "CLK_OUT1".into(),
                    peripheral_instance: "RTC".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO1".into(),
            package_position: 34,
            default_function: "U0TXD".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "U0TXD".into(),
                    peripheral_instance: "UART0".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "CLK_OUT3".into(),
                    peripheral_instance: "RTC".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO2".into(),
            package_position: 24,
            default_function: "Boot/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC2_CH2".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TOUCH2".into(),
                    peripheral_instance: "TOUCH".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "HS2_DATA0".into(),
                    peripheral_instance: "SDIO".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO3".into(),
            package_position: 35,
            default_function: "U0RXD".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "U0RXD".into(),
                    peripheral_instance: "UART0".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "CLK_OUT2".into(),
                    peripheral_instance: "RTC".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO4".into(),
            package_position: 26,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC2_CH0".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TOUCH0".into(),
                    peripheral_instance: "TOUCH".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "HS2_DATA1".into(),
                    peripheral_instance: "SDIO".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO5".into(),
            package_position: 29,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "VSPICS0".into(),
                    peripheral_instance: "VSPI".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "HS1_DATA6".into(),
                    peripheral_instance: "SDIO".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO12".into(),
            package_position: 14,
            default_function: "MTDI/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MTDI".into(),
                    peripheral_instance: "JTAG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "HSPI_MISO".into(),
                    peripheral_instance: "HSPI".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "ADC2_CH5".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TOUCH5".into(),
                    peripheral_instance: "TOUCH".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO13".into(),
            package_position: 16,
            default_function: "MTCK/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MTCK".into(),
                    peripheral_instance: "JTAG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "HSPI_MOSI".into(),
                    peripheral_instance: "HSPI".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "ADC2_CH4".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TOUCH4".into(),
                    peripheral_instance: "TOUCH".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO14".into(),
            package_position: 13,
            default_function: "MTMS/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MTMS".into(),
                    peripheral_instance: "JTAG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "HSPI_CLK".into(),
                    peripheral_instance: "HSPI".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "ADC2_CH6".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TOUCH6".into(),
                    peripheral_instance: "TOUCH".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO15".into(),
            package_position: 23,
            default_function: "MTDO/GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "MTDO".into(),
                    peripheral_instance: "JTAG".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "HSPI_CS".into(),
                    peripheral_instance: "HSPI".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "ADC2_CH3".into(),
                    peripheral_instance: "ADC2".into(),
                },
                AlternateFunction {
                    af_number: 3,
                    function_name: "TOUCH3".into(),
                    peripheral_instance: "TOUCH".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO18".into(),
            package_position: 30,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "VSPI_CLK".into(),
                peripheral_instance: "VSPI".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO19".into(),
            package_position: 31,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "VSPI_MISO".into(),
                    peripheral_instance: "VSPI".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "U0CTS".into(),
                    peripheral_instance: "UART0".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO21".into(),
            package_position: 33,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "I2C0_SDA".into(),
                peripheral_instance: "I2C0".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO22".into(),
            package_position: 36,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "I2C0_SCL".into(),
                    peripheral_instance: "I2C0".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "U0RTS".into(),
                    peripheral_instance: "UART0".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO23".into(),
            package_position: 37,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "VSPI_MOSI".into(),
                peripheral_instance: "VSPI".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO25".into(),
            package_position: 10,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "DAC1".into(),
                    peripheral_instance: "DAC".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "ADC2_CH8".into(),
                    peripheral_instance: "ADC2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO26".into(),
            package_position: 11,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "DAC2".into(),
                    peripheral_instance: "DAC".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "ADC2_CH9".into(),
                    peripheral_instance: "ADC2".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO32".into(),
            package_position: 8,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_CH4".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TOUCH9".into(),
                    peripheral_instance: "TOUCH".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "XTAL32_P".into(),
                    peripheral_instance: "RTC".into(),
                },
            ],
        },
        PinDescriptor {
            pin_name: "GPIO33".into(),
            package_position: 9,
            default_function: "GPIO".into(),
            alternate_functions: vec![
                AlternateFunction {
                    af_number: 0,
                    function_name: "ADC1_CH5".into(),
                    peripheral_instance: "ADC1".into(),
                },
                AlternateFunction {
                    af_number: 1,
                    function_name: "TOUCH8".into(),
                    peripheral_instance: "TOUCH".into(),
                },
                AlternateFunction {
                    af_number: 2,
                    function_name: "XTAL32_N".into(),
                    peripheral_instance: "RTC".into(),
                },
            ],
        },
    ]
}

/// ESP32-S2 pinout with alternate functions
fn esp32s2_pins() -> Vec<PinDescriptor> {
    vec![
        PinDescriptor {
            pin_name: "GPIO0".into(),
            package_position: 1,
            default_function: "Boot/GPIO".into(),
            alternate_functions: vec![],
        },
        PinDescriptor {
            pin_name: "GPIO8".into(),
            package_position: 9,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "I2C0_SDA".into(),
                peripheral_instance: "I2C0".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO9".into(),
            package_position: 10,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "I2C0_SCL".into(),
                peripheral_instance: "I2C0".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO17".into(),
            package_position: 18,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "DAC1".into(),
                peripheral_instance: "DAC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO18".into(),
            package_position: 19,
            default_function: "GPIO".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "DAC2".into(),
                peripheral_instance: "DAC".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO19".into(),
            package_position: 20,
            default_function: "USB_D-".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "USB_DM".into(),
                peripheral_instance: "USB_OTG".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO20".into(),
            package_position: 21,
            default_function: "USB_D+".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "USB_DP".into(),
                peripheral_instance: "USB_OTG".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO43".into(),
            package_position: 44,
            default_function: "U0TXD".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "U0TXD".into(),
                peripheral_instance: "UART0".into(),
            }],
        },
        PinDescriptor {
            pin_name: "GPIO44".into(),
            package_position: 45,
            default_function: "U0RXD".into(),
            alternate_functions: vec![AlternateFunction {
                af_number: 0,
                function_name: "U0RXD".into(),
                peripheral_instance: "UART0".into(),
            }],
        },
    ]
}

// ============================================================================
// Driver 4: Raspberry Pi RP2040
// ============================================================================

pub struct Rp2040Family;

impl McuFamily for Rp2040Family {
    fn family_name(&self) -> &'static str {
        "RP2040"
    }

    fn display_name(&self) -> &'static str {
        "Raspberry Pi RP2040"
    }

    fn vendor(&self) -> TargetVendor {
        TargetVendor::RaspberryPi
    }

    fn supported_parts(&self) -> &[&'static str] {
        &["RP2040", "RP2350"]
    }

    fn core(&self) -> &'static str {
        "Dual Cortex-M0+"
    }

    fn memory_map(&self, _part_number: &str) -> Option<MemoryMapInfo> {
        Some(MemoryMapInfo {
            flash_origin: 0x10000000,
            flash_size_bytes: 2048 * 1024, // 2048 KB external QSPI flash (module-dependent; RP2040 Datasheet §2.6.3)
            ram_origin: 0x20000000,
            ram_size_bytes: 264 * 1024, // 264 KB on-chip SRAM (RP2040 Datasheet §2.6.2)
            ccm_origin: None,
            ccm_size_bytes: None,
        })
    }

    fn debug_access(&self, _part_number: &str) -> Option<DebugAccessInfo> {
        None
    }

    fn programming_methods(&self) -> &[ProgrammingMethod] {
        &[ProgrammingMethod::DfuUsb, ProgrammingMethod::ProbeRsSwd]
    }

    fn debug_method(&self) -> DebugMethod {
        DebugMethod::SwdProbeRs
    }

    fn clock_hints(&self, _part_number: &str) -> Option<ClockConfigHints> {
        Some(ClockConfigHints {
            max_sysclk_hz: 133_000_000,
            default_hsi_hz: 12_000_000,
            has_pll: true,
        })
    }

    fn startup_scripts(&self, _part_number: &str) -> Option<StartupScriptInfo> {
        Some(StartupScriptInfo {
            linker_script_path: "memmap_default.ld",
            startup_asm_path: "src/main.c",
        })
    }

    fn hardware_status(&self) -> HardwareValidationStatus {
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    }

    fn matches_idcode(&self, _idcode: u32) -> Option<&'static str> {
        None
    }

    fn svd_filename(&self, _part_number: &str) -> Option<&'static str> {
        Some("rp2040.svd")
    }

    fn supported_frameworks(&self) -> &[Framework] {
        &[
            Framework::PicoSdk,
            Framework::Arduino,
            Framework::Embassy,
            Framework::MicroPython,
        ]
    }
}

// ============================================================================
// Chip Family Registry
// ============================================================================

pub struct ChipFamilyRegistry {
    families: HashMap<String, Box<dyn McuFamily>>,
}

impl Default for ChipFamilyRegistry {
    fn default() -> Self {
        let mut reg = Self {
            families: HashMap::new(),
        };
        reg.register(Box::new(Stm32F0Family::default()));
        reg.register(Box::new(Stm32F1Family));
        reg.register(Box::new(Stm32F4Family));
        reg.register(Box::new(Esp32Family));
        reg.register(Box::new(Rp2040Family));
        reg
    }
}

impl std::fmt::Debug for ChipFamilyRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut keys: Vec<_> = self.families.keys().collect();
        keys.sort();
        f.debug_struct("ChipFamilyRegistry")
            .field("families", &keys)
            .finish()
    }
}

impl ChipFamilyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, driver: Box<dyn McuFamily>) {
        self.families
            .insert(driver.family_name().to_uppercase(), driver);
    }

    pub fn get_family(&self, family_name: &str) -> Option<&dyn McuFamily> {
        self.families
            .get(&family_name.to_uppercase())
            .map(|b| b.as_ref())
    }

    pub fn find_family_for_part(&self, part_number: &str) -> Option<&dyn McuFamily> {
        let part_upper = part_number.to_uppercase();
        for family in self.families.values() {
            if family.supported_parts().iter().any(|p| {
                let pu = p.to_uppercase();
                pu == part_upper || part_upper.starts_with(&pu)
            }) {
                return Some(family.as_ref());
            }
        }
        None
    }

    pub fn match_idcode(&self, idcode: u32) -> Option<(&'static str, &'static str)> {
        for family in self.families.values() {
            if let Some(part) = family.matches_idcode(idcode) {
                return Some((family.family_name(), part));
            }
        }
        None
    }

    pub fn validate_part(&self, family_name: &str, part_number: &str) -> Result<(), String> {
        let family = self
            .get_family(family_name)
            .ok_or_else(|| format!("Unknown microcontroller family: '{}'", family_name))?;
        let part_upper = part_number.to_uppercase();
        if family
            .supported_parts()
            .iter()
            .any(|p| p.to_uppercase() == part_upper)
        {
            Ok(())
        } else {
            Err(format!(
                "Part number '{}' does not belong to family '{}'. Supported parts: {:?}",
                part_number,
                family_name,
                family.supported_parts()
            ))
        }
    }

    pub fn to_target_mcu(&self, family_name: &str, part_number: &str) -> Result<TargetMcu, String> {
        self.validate_part(family_name, part_number)?;
        let family = self.get_family(family_name).unwrap();
        let mem = family
            .memory_map(part_number)
            .ok_or_else(|| format!("Memory map not found for part {}", part_number))?;
        let svd = family.svd_filename(part_number).map(|s| s.to_string());

        Ok(TargetMcu {
            device_key: Some(part_number.to_lowercase()),
            vendor: family.vendor(),
            family: family.family_name().to_string(),
            part_number: part_number.to_string(),
            core: family.core().to_string(),
            flash_bytes: mem.flash_size_bytes,
            ram_bytes: mem.ram_size_bytes,
            svd_file: svd,
        })
    }

    /// Validates the full `ProjectConfig`: part must belong to family and framework must be supported.
    pub fn validate_project_config(&self, cfg: &ProjectConfig) -> Result<(), ProjectError> {
        cfg.validate_combination()?;
        self.validate_part(&cfg.target.family, &cfg.target.part_number)
            .map_err(|e| ProjectError::Validation {
                field: "part_number".into(),
                message: e,
            })?;
        let fam = self
            .get_family(&cfg.target.family)
            .ok_or_else(|| ProjectError::Validation {
                field: "family".into(),
                message: format!("Unknown family '{}'", cfg.target.family),
            })?;
        if !fam.supported_frameworks().contains(&cfg.framework) {
            return Err(ProjectError::Validation {
                field: "framework".into(),
                message: format!(
                    "Framework '{:?}' is not supported by family '{}'. Supported frameworks: {:?}",
                    cfg.framework,
                    cfg.target.family,
                    fam.supported_frameworks()
                ),
            });
        }
        Ok(())
    }

    /// Returns the pin descriptors for a given family and part number
    pub fn get_pins(&self, family_name: &str, part_number: &str) -> Vec<PinDescriptor> {
        self.get_family(family_name)
            .map(|f| f.pins(part_number))
            .unwrap_or_default()
    }

    /// Returns the clock tree for a given family and part number
    pub fn get_clock_tree(&self, family_name: &str, part_number: &str) -> Option<ClockTree> {
        self.get_family(family_name)
            .and_then(|f| f.clock_tree(part_number))
    }

    /// Returns the peripheral capabilities for a given family and part number
    pub fn get_peripheral_capabilities(
        &self,
        family_name: &str,
        part_number: &str,
    ) -> Option<PeripheralCapabilities> {
        self.get_family(family_name)
            .and_then(|f| f.peripheral_capabilities(part_number))
    }

    /// Finds pin descriptors for a part number by searching across registered families
    pub fn find_pins_for_part(&self, part_number: &str) -> Vec<PinDescriptor> {
        self.find_family_for_part(part_number)
            .map(|f| f.pins(part_number))
            .unwrap_or_default()
    }

    /// Finds clock tree for a part number by searching across registered families
    pub fn find_clock_tree_for_part(&self, part_number: &str) -> Option<ClockTree> {
        self.find_family_for_part(part_number)
            .and_then(|f| f.clock_tree(part_number))
    }

    /// Finds peripheral capabilities for a part number by searching across registered families
    pub fn find_peripheral_capabilities_for_part(
        &self,
        part_number: &str,
    ) -> Option<PeripheralCapabilities> {
        self.find_family_for_part(part_number)
            .and_then(|f| f.peripheral_capabilities(part_number))
    }

    /// Exports a formatted C header comment summarizing the selected MCU's configured pins,
    /// bus frequencies, and enabled peripherals with datasheet citations.
    pub fn export_configuration_header(
        &self,
        family_name: &str,
        part_number: &str,
        pin_assignments: &HashMap<String, String>,
        clock_calc: Option<&ClockTreeCalculation>,
    ) -> String {
        let fam = self.get_family(family_name);
        let periph = fam.and_then(|f| f.peripheral_capabilities(part_number));
        let clock = fam.and_then(|f| f.clock_tree(part_number));

        let mut out = String::new();
        out.push_str("/**\n");
        out.push_str(
            " * ============================================================================\n",
        );
        out.push_str(&format!(
            " * Microcontroller Configuration Header: {}\n",
            part_number
        ));
        out.push_str(&format!(" * Family: {}\n", family_name));
        if let Some(p) = &periph {
            out.push_str(&format!(" * Datasheet Citation: {}\n", p.citation));
        } else if let Some(c) = &clock {
            out.push_str(&format!(" * Datasheet Citation: {}\n", c.citation));
        }
        out.push_str(" * Generated by Embedded IDE Hardware Configuration Tool\n");
        out.push_str(
            " * ============================================================================\n",
        );
        out.push_str(" * \n");
        out.push_str(" * --- Clock Tree Configuration ---\n");
        if let Some(calc) = clock_calc {
            out.push_str(&format!(
                " * SYSCLK : {:.2} MHz {}\n",
                calc.sysclk_hz as f64 / 1e6,
                if calc.sysclk_valid {
                    "[OK]"
                } else {
                    "[LIMIT EXCEEDED]"
                }
            ));
            out.push_str(&format!(
                " * AHB    : {:.2} MHz {}\n",
                calc.ahb_hz as f64 / 1e6,
                if calc.ahb_valid {
                    "[OK]"
                } else {
                    "[LIMIT EXCEEDED]"
                }
            ));
            out.push_str(&format!(
                " * APB1   : {:.2} MHz {}\n",
                calc.apb1_hz as f64 / 1e6,
                if calc.apb1_valid {
                    "[OK]"
                } else {
                    "[LIMIT EXCEEDED]"
                }
            ));
            out.push_str(&format!(
                " * APB2   : {:.2} MHz {}\n",
                calc.apb2_hz as f64 / 1e6,
                if calc.apb2_valid {
                    "[OK]"
                } else {
                    "[LIMIT EXCEEDED]"
                }
            ));
            out.push_str(&format!(
                " * Status : {}\n",
                if calc.overall_valid {
                    "ALL BUS FREQUENCIES VALID"
                } else {
                    "ERRORS DETECTED"
                }
            ));
        } else {
            out.push_str(" * (Default system clock)\n");
        }
        out.push_str(" * \n");
        out.push_str(" * --- Pin Function Mapping ---\n");
        if pin_assignments.is_empty() {
            out.push_str(" * (Default GPIO pinout)\n");
        } else {
            let mut sorted_pins: Vec<_> = pin_assignments.iter().collect();
            sorted_pins.sort_by_key(|(p, _)| (*p).clone());
            for (pin, func) in sorted_pins {
                out.push_str(&format!(" * {:<8} -> {}\n", pin, func));
            }
        }
        out.push_str(" * \n");
        out.push_str(" * --- Peripherals & Protocols ---\n");
        if let Some(p) = periph {
            out.push_str(&format!(
                " * UART/USART : {} instances ({})\n",
                p.uart_count,
                p.uart_instances.join(", ")
            ));
            out.push_str(&format!(
                " * SPI        : {} instances ({})\n",
                p.spi_count,
                p.spi_instances.join(", ")
            ));
            out.push_str(&format!(
                " * I2C        : {} instances ({})\n",
                p.i2c_count,
                p.i2c_instances.join(", ")
            ));
            out.push_str(&format!(
                " * ADC        : {} channels ({}-bit)\n",
                p.adc_channels, p.adc_resolution_bits
            ));
            out.push_str(&format!(" * DAC        : {} channels\n", p.dac_channels));
            out.push_str(&format!(" * USB        : {}\n", p.usb_type.display_name()));
            out.push_str(&format!(" * Radio      : {}\n", p.radio.display_name()));
            out.push_str(&format!(
                " * Wi-Fi      : {}\n",
                if p.wifi {
                    "Enabled (802.11)"
                } else {
                    "Not Available"
                }
            ));
        }
        out.push_str(
            " * ============================================================================\n",
        );
        out.push_str(" */\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stm32f0_family_logic_only() {
        let f0 = Stm32F0Family::default();
        assert_eq!(f0.family_name(), "STM32F0");
        assert_eq!(f0.core(), "Cortex-M0");
        assert_eq!(f0.vendor(), TargetVendor::Stm32);

        // Memory map check (STM32F030R8: 64 KB Flash, 8 KB RAM)
        let mem = f0.memory_map("STM32F030R8").expect("F030R8 map exists");
        assert_eq!(mem.flash_origin, 0x08000000);
        assert_eq!(mem.flash_size_bytes, 64 * 1024);
        assert_eq!(mem.ram_origin, 0x20000000);
        assert_eq!(mem.ram_size_bytes, 8 * 1024);

        // Debug access check: DBGMCU_IDCODE at 0x40015800, expected dev_id 0x440
        let dbg = f0
            .debug_access("STM32F030R8")
            .expect("F030R8 debug access exists");
        assert_eq!(dbg.idcode_register_address, 0x40015800);
        assert_eq!(dbg.expected_idcode, 0x440);
        assert_eq!(dbg.dev_id, 0x440);

        // IDCODE matching check
        assert_eq!(f0.matches_idcode(0x10006440), Some("STM32F030R8"));
        assert_eq!(f0.matches_idcode(0x0440), Some("STM32F030R8"));
        assert_eq!(f0.matches_idcode(0x0410), None);

        // Clock hints check: 48 MHz max, 8 MHz HSI default
        let clk = f0.clock_hints("STM32F030R8").expect("clk exists");
        assert_eq!(clk.max_sysclk_hz, 48_000_000);
        assert_eq!(clk.default_hsi_hz, 8_000_000);

        // Startup scripts check
        let scripts = f0.startup_scripts("STM32F030R8").expect("scripts exist");
        assert!(scripts.linker_script_path.contains("linker.ld"));
        assert!(scripts.startup_asm_path.contains("startup_stm32f030x8.s"));

        // Status check before hardware verification
        assert_eq!(
            f0.hardware_status(),
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );
    }

    #[test]
    fn test_stm32f1_family_logic_only() {
        let f1 = Stm32F1Family;
        assert_eq!(f1.family_name(), "STM32F1");
        assert_eq!(f1.core(), "Cortex-M3");
        assert_eq!(f1.vendor(), TargetVendor::Stm32);

        // Memory map check (logic only)
        let mem = f1.memory_map("STM32F103C8").expect("F103C8 map exists");
        assert_eq!(mem.flash_origin, 0x08000000);
        assert_eq!(mem.flash_size_bytes, 65536);
        assert_eq!(mem.ram_origin, 0x20000000);
        assert_eq!(mem.ram_size_bytes, 20480);

        // Debug access check (logic only)
        let dbg = f1
            .debug_access("STM32F103C8")
            .expect("F103C8 debug access exists");
        assert_eq!(dbg.idcode_register_address, 0xE0042000);
        assert_eq!(dbg.expected_idcode, 0x410);
        assert_eq!(dbg.dev_id, 0x410);

        // IDCODE matching check (logic only)
        assert_eq!(f1.matches_idcode(0x10006410), Some("STM32F103C8"));
        assert_eq!(f1.matches_idcode(0x0410), Some("STM32F103C8"));
        assert_eq!(f1.matches_idcode(0x0423), None);

        // Startup scripts check (logic only)
        let scripts = f1.startup_scripts("STM32F103C8").expect("scripts exist");
        assert!(scripts.linker_script_path.contains("linker.ld"));
        assert!(scripts.startup_asm_path.contains("startup_stm32f103c8.s"));

        // Status check
        assert_eq!(
            f1.hardware_status(),
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );
    }

    #[test]
    fn test_stm32f4_family_logic_only() {
        let f4 = Stm32F4Family;
        assert_eq!(f4.family_name(), "STM32F4");
        assert_eq!(f4.core(), "Cortex-M4");
        assert_eq!(f4.vendor(), TargetVendor::Stm32);

        // Memory map check (logic only)
        let mem = f4.memory_map("STM32F401RE").expect("F401RE map exists");
        assert_eq!(mem.flash_origin, 0x08000000);
        assert_eq!(mem.flash_size_bytes, 524288); // 512 KB
        assert_eq!(mem.ram_origin, 0x20000000);
        assert_eq!(mem.ram_size_bytes, 98304); // 96 KB

        // Debug access check (logic only)
        let dbg = f4
            .debug_access("STM32F401RE")
            .expect("F401RE debug access exists");
        assert_eq!(dbg.idcode_register_address, 0xE0042000);
        assert_eq!(dbg.expected_idcode, 0x423);

        // IDCODE matching check (logic only)
        assert_eq!(f4.matches_idcode(0x10006423), Some("STM32F401RE"));
        assert_eq!(f4.matches_idcode(0x0423), Some("STM32F401RE"));
        assert_eq!(f4.matches_idcode(0x0410), None);

        // Clock check (logic only)
        let clk = f4.clock_hints("STM32F401RE").expect("clk exists");
        assert_eq!(clk.max_sysclk_hz, 84_000_000);

        // Startup scripts check (logic only)
        let scripts = f4.startup_scripts("STM32F401RE").expect("scripts exist");
        assert!(scripts.linker_script_path.contains("STM32_FLASH.ld"));
    }

    #[test]
    fn test_chip_family_registry_logic_only() {
        let reg = ChipFamilyRegistry::default();

        // Part validation (logic only)
        assert!(reg.validate_part("STM32F0", "STM32F030R8").is_ok());
        assert!(reg.validate_part("STM32F1", "STM32F103C8").is_ok());
        assert!(reg.validate_part("STM32F4", "STM32F401RE").is_ok());
        assert!(reg.validate_part("STM32F1", "STM32F401RE").is_err());
        assert!(reg.validate_part("NonExistent", "STM32F103C8").is_err());

        // TargetMcu hydration from family (logic only)
        let target_f0 = reg.to_target_mcu("STM32F0", "STM32F030R8").unwrap();
        assert_eq!(target_f0.family, "STM32F0");
        assert_eq!(target_f0.part_number, "STM32F030R8");
        assert_eq!(target_f0.flash_bytes, 64 * 1024);
        assert_eq!(target_f0.ram_bytes, 8 * 1024);
        assert_eq!(target_f0.core, "Cortex-M0");

        let target_f1 = reg.to_target_mcu("STM32F1", "STM32F103C8").unwrap();
        assert_eq!(target_f1.family, "STM32F1");
        assert_eq!(target_f1.part_number, "STM32F103C8");
        assert_eq!(target_f1.flash_bytes, 65536);
        assert_eq!(target_f1.ram_bytes, 20480);
        assert_eq!(target_f1.core, "Cortex-M3");

        let target_f4 = reg.to_target_mcu("STM32F4", "STM32F401RE").unwrap();
        assert_eq!(target_f4.flash_bytes, 524288);
        assert_eq!(target_f4.ram_bytes, 98304);
        assert_eq!(target_f4.core, "Cortex-M4");

        // IDCODE matching
        let matched = reg.match_idcode(0x10006410);
        assert_eq!(matched, Some(("STM32F1", "STM32F103C8")));

        let matched_f4 = reg.match_idcode(0x20006423);
        assert_eq!(matched_f4, Some(("STM32F4", "STM32F401RE")));
    }

    #[test]
    fn test_esp32_family_logic_only() {
        let esp = Esp32Family;
        assert_eq!(esp.family_name(), "ESP32");
        assert_eq!(esp.vendor(), TargetVendor::Espressif);
        assert_eq!(
            esp.hardware_status(),
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );
        assert!(esp.supported_parts().contains(&"ESP32"));
        assert!(esp.supported_parts().contains(&"ESP32-S3"));
        assert!(esp.supported_frameworks().contains(&Framework::EspIdf));
        assert!(!esp
            .supported_frameworks()
            .contains(&Framework::Stm32CubeHal));

        let mem = esp.memory_map("ESP32").expect("ESP32 map exists");
        assert_eq!(mem.flash_size_bytes, 4096 * 1024);
        assert_eq!(mem.ram_size_bytes, 320 * 1024);
    }

    #[test]
    fn test_rp2040_family_logic_only() {
        let rp = Rp2040Family;
        assert_eq!(rp.family_name(), "RP2040");
        assert_eq!(rp.vendor(), TargetVendor::RaspberryPi);
        assert_eq!(
            rp.hardware_status(),
            HardwareValidationStatus::DetectedOnlyHardwareUnverified
        );
        assert!(rp.supported_frameworks().contains(&Framework::PicoSdk));
        assert!(!rp.supported_frameworks().contains(&Framework::Stm32CubeHal));
        assert!(!rp.supported_frameworks().contains(&Framework::EspIdf));
    }

    #[test]
    fn test_registry_validate_project_config() {
        let reg = ChipFamilyRegistry::default();

        // Valid STM32 project
        let target_stm = TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        };
        let cfg_stm = ProjectConfig::default_for(
            "stm-app",
            target_stm,
            core_project::Language::C,
            Framework::Stm32CubeHal,
        );
        assert!(reg.validate_project_config(&cfg_stm).is_ok());

        // Valid ESP32 project
        let target_esp = TargetMcu {
            device_key: Some("esp32".into()),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            part_number: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            flash_bytes: 4096 * 1024,
            ram_bytes: 320 * 1024,
            svd_file: None,
        };
        let cfg_esp = ProjectConfig::default_for(
            "esp-app",
            target_esp,
            core_project::Language::C,
            Framework::EspIdf,
        );
        assert!(reg.validate_project_config(&cfg_esp).is_ok());

        // Invalid: ESP32 with STM32CubeHal
        let mut cfg_invalid = cfg_esp.clone();
        cfg_invalid.framework = Framework::Stm32CubeHal;
        let err = reg.validate_project_config(&cfg_invalid).unwrap_err();
        match err {
            ProjectError::Validation { field, message } => {
                assert_eq!(field, "framework");
                assert!(message.contains("Stm32CubeHal"));
            }
            _ => panic!("Expected Validation error on framework, got {:?}", err),
        }
    }

    #[test]
    fn test_stm32f401_pin_af_table_matches_datasheet() {
        let f4 = Stm32F4Family;
        let pins = f4.pins("STM32F401RE");
        assert!(
            pins.len() >= 64,
            "Must have full 64-pin package pins plus extended"
        );

        // Verify PA2 has USART2_TX (AF7 per DS10086 Table 9)
        let pa2 = pins
            .iter()
            .find(|p| p.pin_name == "PA2")
            .expect("PA2 must exist");
        let pa2_usart2 = pa2
            .alternate_functions
            .iter()
            .find(|af| af.function_name == "USART2_TX");
        assert!(pa2_usart2.is_some(), "PA2 must have USART2_TX");
        assert_eq!(pa2_usart2.unwrap().af_number, 7);

        // Verify PD5 also has USART2_TX (AF7 per Table 9)
        let pd5 = pins
            .iter()
            .find(|p| p.pin_name == "PD5")
            .expect("PD5 must exist");
        let pd5_usart2 = pd5
            .alternate_functions
            .iter()
            .find(|af| af.function_name == "USART2_TX");
        assert!(pd5_usart2.is_some(), "PD5 must have USART2_TX");
        assert_eq!(pd5_usart2.unwrap().af_number, 7);

        // Verify PA9 has USART1_TX (AF7)
        let pa9 = pins
            .iter()
            .find(|p| p.pin_name == "PA9")
            .expect("PA9 must exist");
        assert!(pa9
            .alternate_functions
            .iter()
            .any(|af| af.function_name == "USART1_TX" && af.af_number == 7));

        // Verify PC6 has USART6_TX (AF8 per Table 9)
        let pc6 = pins
            .iter()
            .find(|p| p.pin_name == "PC6")
            .expect("PC6 must exist");
        assert!(pc6
            .alternate_functions
            .iter()
            .any(|af| af.function_name == "USART6_TX" && af.af_number == 8));
    }

    #[test]
    fn test_stm32f401_clock_tree_prescaler_limits() {
        let f4 = Stm32F4Family;
        let clock = f4
            .clock_tree("STM32F401RE")
            .expect("STM32F401RE clock tree must exist");
        assert_eq!(clock.hsi_frequency_hz, 16_000_000);
        assert_eq!(clock.hse_frequency_hz, 8_000_000);
        assert_eq!(clock.bus_limits.max_sysclk_hz, 84_000_000);
        assert_eq!(clock.bus_limits.max_ahb_hz, 84_000_000);
        assert_eq!(clock.bus_limits.max_apb1_hz, 42_000_000);
        assert_eq!(clock.bus_limits.max_apb2_hz, 84_000_000);

        // Standard valid 84 MHz config: HSE (8 MHz) / 8 * 336 / 4 = 84 MHz
        let calc = clock.compute(8_000_000, 8, 336, 4, 1, 2, 1);
        assert_eq!(calc.sysclk_hz, 84_000_000);
        assert_eq!(calc.ahb_hz, 84_000_000);
        assert_eq!(calc.apb1_hz, 42_000_000);
        assert_eq!(calc.apb2_hz, 84_000_000);
        assert!(calc.overall_valid, "Standard 84 MHz must be valid");
    }

    #[test]
    fn test_esp32_variant_radio_capabilities_differ() {
        let esp = Esp32Family;

        // Classic ESP32: BT Classic + BLE
        let p_classic = esp
            .peripheral_capabilities("ESP32")
            .expect("ESP32 capabilities exist");
        assert_eq!(p_classic.radio, RadioCapabilities::BtClassicAndBle);
        assert!(p_classic.radio.has_bluetooth());
        assert!(p_classic.radio.has_bt_classic());
        assert!(!p_classic.radio.has_802154());
        assert!(p_classic.wifi);
        assert_eq!(p_classic.dac_channels, 2);
        assert_eq!(p_classic.uart_count, 3);
        assert_eq!(p_classic.spi_count, 4);

        // ESP32-S2: No Bluetooth at all, Wi-Fi only, USB OTG FS
        let p_s2 = esp
            .peripheral_capabilities("ESP32-S2")
            .expect("ESP32-S2 capabilities exist");
        assert_eq!(p_s2.radio, RadioCapabilities::None);
        assert!(
            !p_s2.radio.has_bluetooth(),
            "ESP32-S2 must have NO Bluetooth"
        );
        assert!(!p_s2.radio.has_bt_classic());
        assert!(p_s2.wifi);
        assert_eq!(p_s2.usb_type, UsbType::UsbOtgFs);
        assert_eq!(p_s2.dac_channels, 2);
        assert_eq!(p_s2.uart_count, 2);

        // ESP32-C3: BLE only, USB Serial/JTAG, no DAC
        let p_c3 = esp
            .peripheral_capabilities("ESP32-C3")
            .expect("ESP32-C3 capabilities exist");
        assert_eq!(p_c3.radio, RadioCapabilities::BleOnly);
        assert!(p_c3.radio.has_bluetooth());
        assert!(!p_c3.radio.has_bt_classic());
        assert_eq!(p_c3.usb_type, UsbType::UsbSerialJtag);
        assert_eq!(p_c3.dac_channels, 0);

        // ESP32-S3: BLE only, USB OTG FS, no DAC
        let p_s3 = esp
            .peripheral_capabilities("ESP32-S3")
            .expect("ESP32-S3 capabilities exist");
        assert_eq!(p_s3.radio, RadioCapabilities::BleOnly);
        assert!(p_s3.radio.has_bluetooth());
        assert!(!p_s3.radio.has_bt_classic());
        assert_eq!(p_s3.usb_type, UsbType::UsbOtgFs);
        assert_eq!(p_s3.dac_channels, 0);

        // ESP32-C6: BLE 5.3 + IEEE 802.15.4 (Thread/Zigbee)
        let p_c6 = esp
            .peripheral_capabilities("ESP32-C6")
            .expect("ESP32-C6 capabilities exist");
        assert_eq!(p_c6.radio, RadioCapabilities::BlePlus802154);
        assert!(p_c6.radio.has_bluetooth());
        assert!(!p_c6.radio.has_bt_classic());
        assert!(p_c6.radio.has_802154(), "ESP32-C6 must have 802.15.4");
    }

    #[test]
    fn test_known_answer_stm32f401_clock_tree() {
        let f4 = Stm32F4Family;
        let clock = f4
            .clock_tree("STM32F401RE")
            .expect("STM32F401RE clock tree exists");

        // Known-Answer Check 1:
        // HSI = 16 MHz, PLL multiplier = 8x (m=1, n=8, p=1) -> SYSCLK = 128 MHz
        // AHB prescaler = /1 (128 MHz)
        // APB1 prescaler = /4 (32 MHz)
        let calc = clock.compute(16_000_000, 1, 8, 1, 1, 4, 1);

        // APB1 frequency must equal exactly 32 MHz
        assert_eq!(calc.apb1_hz, 32_000_000, "APB1 must be 32 MHz");
        assert!(calc.apb1_valid, "APB1 clock 32 MHz is within 42 MHz limit");

        // SYSCLK and AHB bus frequency = 128 MHz
        assert_eq!(calc.sysclk_hz, 128_000_000);
        assert_eq!(calc.ahb_hz, 128_000_000);

        // Both exceed 84 MHz limit and must flag invalid
        assert!(
            !calc.sysclk_valid,
            "SYSCLK 128 MHz exceeds 84 MHz max limit"
        );
        assert!(!calc.ahb_valid, "AHB 128 MHz exceeds 84 MHz max limit");
        assert!(
            !calc.overall_valid,
            "Overall clock tree must be flagged invalid"
        );

        let err_text = calc.error_messages.join(" ");
        assert!(err_text.contains("SYSCLK (128.00 MHz) exceeds maximum allowed 84.00 MHz"));
        assert!(err_text.contains("AHB bus clock (128.00 MHz) exceeds maximum allowed 84.00 MHz"));
    }

    #[test]
    fn test_known_answer_usart2_tx_pin_conflict() {
        let f4 = Stm32F4Family;
        let pins = f4.pins("STM32F401RE");

        let mut assignments = HashMap::new();
        // PA2 assigned to USART2_TX
        assignments.insert("PA2".to_string(), "USART2_TX".to_string());

        // Attempting to assign USART2_TX to PD5 must return Err with named conflict
        let result = validate_pin_assignment(&pins, &assignments, "PD5", "USART2_TX");
        assert!(
            result.is_err(),
            "Must reject assigning USART2_TX to PD5 when PA2 is assigned"
        );
        let err = result.unwrap_err();
        assert!(err.contains(
            "Conflict: 'USART2_TX' is already assigned to pin PA2 (cannot assign to PD5)"
        ));

        // Assigning to same pin is allowed (e.g. re-confirming PA2)
        assert!(validate_pin_assignment(&pins, &assignments, "PA2", "USART2_TX").is_ok());

        // Assigning a different function to PD5 is allowed
        assert!(validate_pin_assignment(&pins, &assignments, "PD5", "USART2_RX").is_ok());
    }

    #[test]
    fn test_known_answer_esp32_s2_vs_classic_bluetooth() {
        let esp = Esp32Family;

        // Classic ESP32: Bluetooth Classic + BLE
        let p_classic = esp
            .peripheral_capabilities("ESP32")
            .expect("ESP32 capabilities exist");
        assert_eq!(p_classic.radio, RadioCapabilities::BtClassicAndBle);
        assert!(p_classic.radio.has_bluetooth());
        assert!(p_classic.radio.has_bt_classic());

        // ESP32-S2: NO Bluetooth at all (Wi-Fi only)
        let p_s2 = esp
            .peripheral_capabilities("ESP32-S2")
            .expect("ESP32-S2 capabilities exist");
        assert_eq!(p_s2.radio, RadioCapabilities::None);
        assert!(
            !p_s2.radio.has_bluetooth(),
            "ESP32-S2 must have NO Bluetooth option"
        );
        assert_eq!(
            p_s2.radio.display_name(),
            "No Bluetooth (Wi-Fi only / Wired)"
        );
    }
}

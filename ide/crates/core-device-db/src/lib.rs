//! `core-device-db`: Embedded MCU database containing chip definitions, memory maps, and probe configurations.

pub mod cmsis_pack;
pub mod cubemx_import;
pub mod family;
pub mod index;

pub use family::{
    validate_pin_assignment, AlternateFunction, BusFrequencyLimits, ChipFamilyRegistry,
    ClockConfigHints, ClockTree, ClockTreeCalculation, DebugAccessInfo, Esp32Family,
    HardwareValidationStatus, McuFamily, MemoryMapInfo, PeripheralCapabilities, PinDescriptor,
    PllLimits, ProgrammingMethod, RadioCapabilities, StartupScriptInfo, Stm32F0Family,
    Stm32F1Family, Stm32F4Family, UsbType,
};

use core_project::{TargetMcu, TargetVendor};
use index::{DeviceFilter, DeviceIndex, DeviceSortOrder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DeviceDbError {
    #[error("Device not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryRegion {
    pub name: String,
    pub start: u64,
    pub length: u64,
    pub is_ram: bool,
    pub is_flash: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceDefinition {
    pub part_number: String,
    pub vendor: TargetVendor,
    pub family: String,
    pub core: String,
    pub memory_regions: Vec<MemoryRegion>,
    pub svd_name: Option<String>,
    pub default_clock_hz: u32,
    pub default_probe_backend: String,
}

impl DeviceDefinition {
    pub fn to_target_mcu(&self) -> TargetMcu {
        let flash_bytes = self
            .memory_regions
            .iter()
            .filter(|r| r.is_flash)
            .map(|r| r.length)
            .sum();
        let ram_bytes = self
            .memory_regions
            .iter()
            .filter(|r| r.is_ram)
            .map(|r| r.length)
            .sum();

        TargetMcu {
            device_key: Some(self.part_number.to_lowercase()),
            vendor: self.vendor,
            family: self.family.clone(),
            part_number: self.part_number.clone(),
            core: self.core.clone(),
            flash_bytes,
            ram_bytes,
            svd_file: self.svd_name.clone(),
        }
    }
}

pub struct DeviceDatabase {
    devices: HashMap<String, DeviceDefinition>,
    index: DeviceIndex,
}

impl Default for DeviceDatabase {
    fn default() -> Self {
        let mut db = Self {
            devices: HashMap::new(),
            index: DeviceIndex::new(),
        };
        db.populate_builtin_devices();
        db.index.rebuild_index(db.devices.values());
        db
    }
}

impl DeviceDatabase {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn devices_map(&self) -> &HashMap<String, DeviceDefinition> {
        &self.devices
    }

    pub fn get(&self, part_number: &str) -> Result<&DeviceDefinition, DeviceDbError> {
        let key = part_number.to_uppercase();
        self.devices
            .get(&key)
            .ok_or_else(|| DeviceDbError::NotFound(part_number.to_string()))
    }

    pub fn list(&self) -> Vec<&DeviceDefinition> {
        let mut list: Vec<&DeviceDefinition> = self.devices.values().collect();
        list.sort_by(|a, b| a.part_number.cmp(&b.part_number));
        list
    }

    pub fn list_by_vendor(&self, vendor: TargetVendor) -> Vec<&DeviceDefinition> {
        self.list()
            .into_iter()
            .filter(|d| d.vendor == vendor)
            .collect()
    }

    pub fn query(&self, filter: &DeviceFilter, sort: DeviceSortOrder) -> Vec<&DeviceDefinition> {
        self.index.filter(&self.devices, filter, sort)
    }

    pub fn add(&mut self, dev: DeviceDefinition) {
        let key = dev.part_number.to_uppercase();
        self.index.index_device(&dev);
        self.devices.insert(key, dev);
    }

    pub fn import_cmsis_pack(&mut self, pdsc_xml: &str) -> usize {
        let parsed = cmsis_pack::CmsisPackParser::parse_pdsc(pdsc_xml);
        let count = parsed.len();
        for dev in parsed {
            self.add(dev.to_device_definition());
        }
        count
    }

    fn populate_builtin_devices(&mut self) {
        // =========================================================================
        // 1. STMicroelectronics (STM32 - 1st Class Citizen)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "STM32F401RE".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 96 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F401.svd".into()),
            default_clock_hz: 84_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F411RE".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 128 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F411.svd".into()),
            default_clock_hz: 100_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F103C8".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F1".into(),
            core: "Cortex-M3".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 64 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 20 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F103.svd".into()),
            default_clock_hz: 72_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F103RB".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F1".into(),
            core: "Cortex-M3".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 128 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 20 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F103.svd".into()),
            default_clock_hz: 72_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F030R8".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F0".into(),
            core: "Cortex-M0".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 64 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 8 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F030.svd".into()),
            default_clock_hz: 48_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F303RE".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F3".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 64 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "CCRAM".into(),
                    start: 0x10000000,
                    length: 16 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F303.svd".into()),
            default_clock_hz: 72_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F407VG".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 128 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "CCMRAM".into(),
                    start: 0x10000000,
                    length: 64 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F407.svd".into()),
            default_clock_hz: 168_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F429ZI".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 192 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "CCMRAM".into(),
                    start: 0x10000000,
                    length: 64 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F429.svd".into()),
            default_clock_hz: 180_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32F767ZI".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32F7".into(),
            core: "Cortex-M7".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32F767.svd".into()),
            default_clock_hz: 216_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32G071RB".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32G0".into(),
            core: "Cortex-M0+".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 128 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 36 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32G071.svd".into()),
            default_clock_hz: 64_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32G474RE".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32G4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 128 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32G474.svd".into()),
            default_clock_hz: 170_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32H743ZI".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32H7".into(),
            core: "Cortex-M7".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "AXI_SRAM".into(),
                    start: 0x24000000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "SRAM1_2".into(),
                    start: 0x30000000,
                    length: 288 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32H743.svd".into()),
            default_clock_hz: 480_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32L476RG".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32L4".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM1".into(),
                    start: 0x20000000,
                    length: 96 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "SRAM2".into(),
                    start: 0x10000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32L476.svd".into()),
            default_clock_hz: 80_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32U575ZI".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32U5".into(),
            core: "Cortex-M33".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 786 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32U575.svd".into()),
            default_clock_hz: 160_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "STM32WB55RG".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32WB".into(),
            core: "Cortex-M4 + Cortex-M0+".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 256 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("STM32WB55.svd".into()),
            default_clock_hz: 64_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 2. NXP (i.MX RT, LPC, MCX)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "MIMXRT1062".into(),
            vendor: TargetVendor::Nxp,
            family: "i.MX RT1060".into(),
            core: "Cortex-M7".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLEXSPI_FLASH".into(),
                    start: 0x60000000,
                    length: 8192 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "OCRAM".into(),
                    start: 0x20200000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "DTCM".into(),
                    start: 0x20000000,
                    length: 128 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MIMXRT1062.svd".into()),
            default_clock_hz: 600_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "MIMXRT1170".into(),
            vendor: TargetVendor::Nxp,
            family: "i.MX RT1170".into(),
            core: "Cortex-M7 + Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLEXSPI_FLASH".into(),
                    start: 0x30000000,
                    length: 16384 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "OCRAM".into(),
                    start: 0x20200000,
                    length: 1024 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MIMXRT1176_cm7.svd".into()),
            default_clock_hz: 1_000_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "LPC1768".into(),
            vendor: TargetVendor::Nxp,
            family: "LPC1700".into(),
            core: "Cortex-M3".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x10000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("LPC1768.svd".into()),
            default_clock_hz: 100_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "LPC55S69".into(),
            vendor: TargetVendor::Nxp,
            family: "LPC5500".into(),
            core: "Dual Cortex-M33".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 640 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 320 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("LPC55S69_cm33_core0.svd".into()),
            default_clock_hz: 150_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "MCXN947".into(),
            vendor: TargetVendor::Nxp,
            family: "MCX N".into(),
            core: "Dual Cortex-M33".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MCXN947_cm33_core0.svd".into()),
            default_clock_hz: 150_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "MCXA153".into(),
            vendor: TargetVendor::Nxp,
            family: "MCX A".into(),
            core: "Cortex-M33".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 128 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MCXA153.svd".into()),
            default_clock_hz: 96_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 3. Espressif (ESP32 Family)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "ESP32".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "SPI_FLASH".into(),
                    start: 0x400D0000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "DRAM".into(),
                    start: 0x3FFB0000,
                    length: 320 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("esp32.svd".into()),
            default_clock_hz: 240_000_000,
            default_probe_backend: "espflash".into(),
        });

        self.add(DeviceDefinition {
            part_number: "ESP32-S3".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32-S".into(),
            core: "Dual Xtensa LX7".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "SPI_FLASH".into(),
                    start: 0x42000000,
                    length: 8192 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "DRAM".into(),
                    start: 0x3FC88000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("esp32s3.svd".into()),
            default_clock_hz: 240_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "ESP32-C3".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32-C".into(),
            core: "RISC-V RV32IMC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "SPI_FLASH".into(),
                    start: 0x42000000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "DRAM".into(),
                    start: 0x3FC80000,
                    length: 400 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("esp32c3.svd".into()),
            default_clock_hz: 160_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "ESP32-C6".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32-C".into(),
            core: "RISC-V RV32IMAC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "SPI_FLASH".into(),
                    start: 0x42000000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "DRAM".into(),
                    start: 0x40800000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("esp32c6.svd".into()),
            default_clock_hz: 160_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 4. Raspberry Pi (RP2040 & RP2350)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "RP2040".into(),
            vendor: TargetVendor::RaspberryPi,
            family: "RP2000".into(),
            core: "Dual Cortex-M0+".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "QSPI_FLASH".into(),
                    start: 0x10000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 264 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("rp2040.svd".into()),
            default_clock_hz: 133_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "RP2350".into(),
            vendor: TargetVendor::RaspberryPi,
            family: "RP2300".into(),
            core: "Dual Cortex-M33 / Hazard3 RISC-V".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "QSPI_FLASH".into(),
                    start: 0x10000000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 520 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("rp2350.svd".into()),
            default_clock_hz: 150_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 5. Nordic Semiconductor (nRF52 / nRF53)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "NRF52840".into(),
            vendor: TargetVendor::Nordic,
            family: "nRF52".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 256 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("nrf52840.svd".into()),
            default_clock_hz: 64_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "NRF52832".into(),
            vendor: TargetVendor::Nordic,
            family: "nRF52".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 512 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 64 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("nrf52832.svd".into()),
            default_clock_hz: 64_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "NRF5340".into(),
            vendor: TargetVendor::Nordic,
            family: "nRF53".into(),
            core: "Dual Cortex-M33".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("nrf5340_application.svd".into()),
            default_clock_hz: 128_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 6. Microchip / Atmel (SAM)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "ATSAMD21G18A".into(),
            vendor: TargetVendor::Microchip,
            family: "SAM D21".into(),
            core: "Cortex-M0+".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 256 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("ATSAMD21G18A.svd".into()),
            default_clock_hz: 48_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "ATSAME54P20A".into(),
            vendor: TargetVendor::Microchip,
            family: "SAM E54".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 256 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("ATSAME54P20A.svd".into()),
            default_clock_hz: 120_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 7. Texas Instruments (MSP / Tiva)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "MSP432P401R".into(),
            vendor: TargetVendor::TexasInstruments,
            family: "MSP432".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 256 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 64 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MSP432P401R.svd".into()),
            default_clock_hz: 48_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "TM4C123GH6PM".into(),
            vendor: TargetVendor::TexasInstruments,
            family: "Tiva C".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 256 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("TM4C123GH6PM.svd".into()),
            default_clock_hz: 80_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 8. Renesas (RA Family - Arduino Uno R4)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "R7FA4M1AB".into(),
            vendor: TargetVendor::Renesas,
            family: "RA4M1".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 256 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("R7FA4M1AB.svd".into()),
            default_clock_hz: 48_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 9. GigaDevice (ARM & RISC-V)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "GD32F103C8".into(),
            vendor: TargetVendor::GigaDevice,
            family: "GD32F1".into(),
            core: "Cortex-M3".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 64 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 20 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("GD32F103.svd".into()),
            default_clock_hz: 108_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "GD32VF103CB".into(),
            vendor: TargetVendor::GigaDevice,
            family: "GD32VF".into(),
            core: "Bumblebee RISC-V RV32IMAC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 128 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 32 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("GD32VF103.svd".into()),
            default_clock_hz: 108_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 10. WCH (Low-cost RISC-V)
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "CH32V003F4P6".into(),
            vendor: TargetVendor::Wch,
            family: "CH32V003".into(),
            core: "QingKe RISC-V RV32EC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 16 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 2 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("CH32V003.svd".into()),
            default_clock_hz: 48_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "CH32V203C8T6".into(),
            vendor: TargetVendor::Wch,
            family: "CH32V203".into(),
            core: "QingKe RISC-V RV32IMAC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x08000000,
                    length: 64 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 20 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("CH32V203.svd".into()),
            default_clock_hz: 144_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // =========================================================================
        // 11. Silicon Labs & Infineon
        // =========================================================================
        self.add(DeviceDefinition {
            part_number: "EFM32GG11B".into(),
            vendor: TargetVendor::SiliconLabs,
            family: "Giant Gecko S1".into(),
            core: "Cortex-M4".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x00000000,
                    length: 2048 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 512 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("EFM32GG11B.svd".into()),
            default_clock_hz: 72_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        self.add(DeviceDefinition {
            part_number: "XMC4500".into(),
            vendor: TargetVendor::Infineon,
            family: "XMC4000".into(),
            core: "Cortex-M4F".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x0C000000,
                    length: 1024 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
                    start: 0x20000000,
                    length: 160 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("XMC4500.svd".into()),
            default_clock_hz: 120_000_000,
            default_probe_backend: "probe-rs".into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_device_db_lookup() {
        let db = DeviceDatabase::new();
        let stm = db.get("STM32F401RE").expect("find STM32F401RE");
        assert_eq!(stm.vendor, TargetVendor::Stm32);
        assert_eq!(stm.core, "Cortex-M4");

        let stm_bluepill = db.get("STM32F103C8").expect("find STM32F103C8");
        assert_eq!(stm_bluepill.family, "STM32F1");
        assert_eq!(stm_bluepill.core, "Cortex-M3");

        let nxp_rt = db.get("MIMXRT1062").expect("find MIMXRT1062");
        assert_eq!(nxp_rt.vendor, TargetVendor::Nxp);
        assert_eq!(nxp_rt.core, "Cortex-M7");

        let esp = db.get("ESP32-C3").expect("find ESP32-C3");
        assert_eq!(esp.vendor, TargetVendor::Espressif);
        assert_eq!(esp.core, "RISC-V RV32IMC");

        let renesas = db.get("R7FA4M1AB").expect("find Arduino Uno R4 MCU");
        assert_eq!(renesas.vendor, TargetVendor::Renesas);

        let ch32 = db.get("CH32V003F4P6").expect("find WCH CH32V003");
        assert_eq!(ch32.vendor, TargetVendor::Wch);
    }

    #[test]
    fn test_device_query_instant() {
        let db = DeviceDatabase::new();
        let filter = DeviceFilter {
            vendor: Some(TargetVendor::Stm32),
            ..Default::default()
        };
        let start = std::time::Instant::now();
        let res = db.query(&filter, DeviceSortOrder::ReferenceAsc);
        let elapsed = start.elapsed();

        assert!(!res.is_empty());
        // Verify latency < 50ms requirement
        assert!(elapsed.as_millis() < 50);
    }
}

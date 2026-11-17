//! `core-device-db`: Embedded MCU database containing chip definitions, memory maps, and probe configurations.

use core_project::{TargetMcu, TargetVendor};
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
}

impl Default for DeviceDatabase {
    fn default() -> Self {
        let mut db = Self {
            devices: HashMap::new(),
        };
        db.populate_builtin_devices();
        db
    }
}

impl DeviceDatabase {
    pub fn new() -> Self {
        Self::default()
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

    fn add(&mut self, dev: DeviceDefinition) {
        self.devices.insert(dev.part_number.to_uppercase(), dev);
    }

    fn populate_builtin_devices(&mut self) {
        // --- STM32 (First-class Family Support) ---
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
            part_number: "STM32G431KB".into(),
            vendor: TargetVendor::Stm32,
            family: "STM32G4".into(),
            core: "Cortex-M4".into(),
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
            svd_name: Some("STM32G431.svd".into()),
            default_clock_hz: 170_000_000,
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

        // --- NXP (i.MX RT & LPC first, then MCX per user request) ---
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
                    length: 256 * 1024,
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
            core: "Dual Core: Cortex-M7 (1GHz) + Cortex-M4 (400MHz)".into(),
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
                    start: 0x20240000,
                    length: 2048 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("MIMXRT1170.svd".into()),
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
                    length: 64 * 1024,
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
            core: "Cortex-M33".into(),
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
            svd_name: Some("LPC55S69.svd".into()),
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
            svd_name: Some("MCXN947.svd".into()),
            default_clock_hz: 150_000_000,
            default_probe_backend: "probe-rs".into(),
        });

        // --- Espressif ---
        self.add(DeviceDefinition {
            part_number: "ESP32".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x400D0000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "IRAM".into(),
                    start: 0x40080000,
                    length: 128 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
                MemoryRegion {
                    name: "DRAM".into(),
                    start: 0x3FFAE000,
                    length: 320 * 1024,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: Some("esp32.svd".into()),
            default_clock_hz: 240_000_000,
            default_probe_backend: "openocd".into(),
        });

        self.add(DeviceDefinition {
            part_number: "ESP32-S3".into(),
            vendor: TargetVendor::Espressif,
            family: "ESP32-S3".into(),
            core: "Dual Xtensa LX7 (SIMD Vector)".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x42000000,
                    length: 8192 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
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
            family: "ESP32-C3".into(),
            core: "RISC-V RV32IMC".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: 0x42000000,
                    length: 4096 * 1024,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "SRAM".into(),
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

        // --- Raspberry Pi ---
        self.add(DeviceDefinition {
            part_number: "RP2040".into(),
            vendor: TargetVendor::RaspberryPi,
            family: "RP2000".into(),
            core: "Dual Cortex-M0+".into(),
            memory_regions: vec![
                MemoryRegion {
                    name: "XIP_FLASH".into(),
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

        // --- Nordic ---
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

        let nxp_lpc = db.get("LPC55S69").expect("find LPC55S69");
        assert_eq!(nxp_lpc.vendor, TargetVendor::Nxp);

        let esp = db.get("ESP32-C3").expect("find ESP32-C3");
        assert_eq!(esp.vendor, TargetVendor::Espressif);
        assert_eq!(esp.core, "RISC-V RV32IMC");
    }

    #[test]
    fn test_device_target_mcu_conversion() {
        let db = DeviceDatabase::new();
        let dev = db.get("STM32F401RE").unwrap();
        let target = dev.to_target_mcu();
        assert_eq!(target.flash_bytes, 512 * 1024);
        assert_eq!(target.ram_bytes, 96 * 1024);
    }
}

use crate::{DeviceDefinition, MemoryRegion};
use core_project::TargetVendor;
use regex::Regex;

#[derive(Debug, Clone)]
pub struct CmsisPackDevice {
    pub part_number: String,
    pub vendor_name: String,
    pub family_name: String,
    pub core: String,
    pub default_clock_hz: u32,
    pub svd_path: Option<String>,
    pub flash_start: u64,
    pub flash_size: u64,
    pub ram_start: u64,
    pub ram_size: u64,
}

impl CmsisPackDevice {
    pub fn to_device_definition(&self) -> DeviceDefinition {
        let vendor = if self.vendor_name.contains("ST") {
            TargetVendor::Stm32
        } else if self.vendor_name.contains("NXP") {
            TargetVendor::Nxp
        } else if self.vendor_name.contains("Nordic") {
            TargetVendor::Nordic
        } else if self.vendor_name.contains("Espressif") {
            TargetVendor::Espressif
        } else if self.vendor_name.contains("Raspberry") {
            TargetVendor::RaspberryPi
        } else {
            TargetVendor::Generic
        };

        DeviceDefinition {
            part_number: self.part_number.clone(),
            vendor,
            family: self.family_name.clone(),
            core: self.core.clone(),
            memory_regions: vec![
                MemoryRegion {
                    name: "FLASH".into(),
                    start: self.flash_start,
                    length: self.flash_size,
                    is_ram: false,
                    is_flash: true,
                },
                MemoryRegion {
                    name: "RAM".into(),
                    start: self.ram_start,
                    length: self.ram_size,
                    is_ram: true,
                    is_flash: false,
                },
            ],
            svd_name: self.svd_path.clone(),
            default_clock_hz: self.default_clock_hz,
            default_probe_backend: "probe-rs".into(),
        }
    }
}

pub struct CmsisPackParser;

impl CmsisPackParser {
    /// Parses CMSIS-Pack XML (.pdsc) content
    pub fn parse_pdsc(pdsc_xml: &str) -> Vec<CmsisPackDevice> {
        let mut devices = Vec::new();

        let vendor_re = Regex::new(r#"<vendor>([^<]+)</vendor>"#).unwrap();
        let vendor_name = vendor_re
            .captures(pdsc_xml)
            .map(|c| c[1].trim().to_string())
            .unwrap_or_else(|| "Generic".into());

        let family_re = Regex::new(r#"<family\s+Dfamily="([^"]+)""#).unwrap();
        let family_name = family_re
            .captures(pdsc_xml)
            .map(|c| c[1].trim().to_string())
            .unwrap_or_else(|| "ARM Cortex".into());

        let core_re = Regex::new(r#"<processor\s+[^>]*Dcore="([^"]+)""#).unwrap();
        let core_name = core_re
            .captures(pdsc_xml)
            .map(|c| c[1].trim().to_string())
            .unwrap_or_else(|| "Cortex-M4".into());

        let clock_re = Regex::new(r#"<processor\s+[^>]*Dclock="([^"]+)""#).unwrap();
        let default_clock = clock_re
            .captures(pdsc_xml)
            .and_then(|c| c[1].parse::<u32>().ok())
            .unwrap_or(84_000_000);

        let device_re = Regex::new(r#"<device\s+Dname="([^"]+)">([\s\S]*?)</device>"#).unwrap();
        let mem_re = Regex::new(
            r#"<memory\s+[^>]*id="([^"]+)"\s+start="(0x[0-9a-fA-F]+)"\s+size="(0x[0-9a-fA-F]+)""#,
        )
        .unwrap();

        for cap in device_re.captures_iter(pdsc_xml) {
            let part_name = cap[1].to_string();
            let body = &cap[2];

            let mut flash_start = 0x08000000;
            let mut flash_size = 512 * 1024;
            let mut ram_start = 0x20000000;
            let mut ram_size = 128 * 1024;

            for mcap in mem_re.captures_iter(body) {
                let id = &mcap[1];
                let start = u64::from_str_radix(&mcap[2][2..], 16).unwrap_or(0);
                let size = u64::from_str_radix(&mcap[3][2..], 16).unwrap_or(0);

                if id.to_lowercase().contains("rom") || id.to_lowercase().contains("flash") {
                    flash_start = start;
                    flash_size = size;
                } else if id.to_lowercase().contains("ram") {
                    ram_start = start;
                    ram_size = size;
                }
            }

            devices.push(CmsisPackDevice {
                part_number: part_name.clone(),
                vendor_name: vendor_name.clone(),
                family_name: family_name.clone(),
                core: core_name.clone(),
                default_clock_hz: default_clock,
                svd_path: Some(format!("{}.svd", part_name)),
                flash_start,
                flash_size,
                ram_start,
                ram_size,
            });
        }

        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pdsc_sample() {
        let sample_pdsc = r#"<?xml version="1.0" encoding="utf-8"?>
<package schemaVersion="1.7.7" xmlns:xs="http://www.w3.org/2001/XMLSchema-instance">
  <vendor>STMicroelectronics</vendor>
  <name>STM32F4xx_DFP</name>
  <description>Device Family Pack for STMicroelectronics STM32F4 Series</description>
  <devices>
    <family Dfamily="STM32F4 Series" Dvendor="STMicroelectronics:13">
      <processor Dcore="Cortex-M4" Dfpu="SP_FPU" Dmpu="MPU" Dclock="168000000"/>
      <device Dname="STM32F407VGTx">
        <memory id="IRAM1" start="0x20000000" size="0x00020000" default="1"/>
        <memory id="IROM1" start="0x08000000" size="0x00100000" default="1"/>
      </device>
      <device Dname="STM32F401RETx">
        <memory id="IRAM1" start="0x20000000" size="0x00018000" default="1"/>
        <memory id="IROM1" start="0x08000000" size="0x00080000" default="1"/>
      </device>
    </family>
  </devices>
</package>"#;

        let devices = CmsisPackParser::parse_pdsc(sample_pdsc);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].part_number, "STM32F407VGTx");
        assert_eq!(devices[0].flash_size, 0x00100000); // 1MB
        assert_eq!(devices[1].part_number, "STM32F401RETx");
        assert_eq!(devices[1].flash_size, 0x00080000); // 512KB

        let def = devices[1].to_device_definition();
        assert_eq!(def.vendor, TargetVendor::Stm32);
        assert_eq!(def.core, "Cortex-M4");
    }
}

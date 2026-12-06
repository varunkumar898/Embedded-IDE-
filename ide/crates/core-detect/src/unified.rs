//! Unified physical device detection ("Connect to any microcontroller").
//!
//! Reuses the existing low-level enumeration in `core-transport` (`core-winusb` + `probe-rs` Lister)
//! and `core-serial::bridge` (CH340, CP210x, FTDI, ST-LINK VCP, native USB-CDC) and merges them
//! into a single `UnifiedDetectedDevice` list cross-referenced against `ChipFamilyRegistry`.

use core_device_db::family::ChipFamilyRegistry;
use core_serial::bridge::{
    scan_serial_bridge_devices, DriverInstallerInfo, UsbSerialChipFamily, VcpDeviceStatus,
    VID_ESPRESSIF, VID_RPI, VID_STM,
};
use core_transport::{DeviceDiscovery, ProbeDescriptor, ProbeType};
use serde::{Deserialize, Serialize};

/// A concrete communication path offered by a physically detected device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommunicationPath {
    /// Hardware SWD/JTAG debug via `DebugTransport` (native ST-LINK, probe-rs, or OpenOCD).
    SwdJtagDebug {
        probe: ProbeDescriptor,
        transport_hint: String,
    },
    /// Serial ROM / system bootloader flashing (STM32 AN3155, ESP ROM SLIP, etc.).
    UartBootloaderFlash {
        port_name: String,
        protocol_hint: String,
    },
    /// Runtime UART / USB-CDC serial console & telemetry monitor.
    SerialMonitor {
        port_name: String,
        default_baud: u32,
    },
    /// Drag-and-drop mass-storage programming (e.g., Nucleo `NOD_*` / UF2 drive).
    MassStorageFlash {
        drive_path: String,
        board_label: String,
    },
}

impl CommunicationPath {
    pub fn short_label(&self) -> String {
        match self {
            Self::SwdJtagDebug { transport_hint, .. } => format!("Debug ({})", transport_hint),
            Self::UartBootloaderFlash {
                port_name,
                protocol_hint,
            } => format!("UART Flash ({} • {})", port_name, protocol_hint),
            Self::SerialMonitor { port_name, .. } => format!("Serial ({})", port_name),
            Self::MassStorageFlash { board_label, .. } => format!("MSD Flash ({})", board_label),
        }
    }
}

/// Unified physical device record combining probe, serial bridge, MSD drive, and MCU inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedDetectedDevice {
    pub id: String,
    pub display_name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub serial_number: Option<String>,
    pub com_port: Option<String>,
    pub bridge_family: Option<UsbSerialChipFamily>,
    pub probe: Option<ProbeDescriptor>,
    pub driver_missing: Option<DriverInstallerInfo>,
    pub inferred_family: Option<String>,
    pub inferred_chip: Option<String>,
    pub inference_reason: String,
    pub available_paths: Vec<CommunicationPath>,
}

pub struct UnifiedDetector;

impl UnifiedDetector {
    /// Scans all connected probes (`core-winusb` + `probe-rs`), USB-serial bridges (`core-serial`),
    /// and Nucleo mass-storage drives, merging composite hardware into one `UnifiedDetectedDevice` list.
    pub fn scan(registry: &ChipFamilyRegistry) -> Vec<UnifiedDetectedDevice> {
        let probes = DeviceDiscovery::scan_probes();
        let bridges = scan_serial_bridge_devices();
        let msd_drives = DeviceDiscovery::scan_mass_storage_drives();
        Self::merge_discovered(probes, bridges, msd_drives, registry)
    }

    /// Pure merge & inference logic (also exercised directly in unit tests).
    pub fn merge_discovered(
        probes: Vec<ProbeDescriptor>,
        bridges: Vec<VcpDeviceStatus>,
        msd_drives: Vec<String>,
        registry: &ChipFamilyRegistry,
    ) -> Vec<UnifiedDetectedDevice> {
        let mut results: Vec<UnifiedDetectedDevice> = Vec::new();
        let mut used_bridge_indices = vec![false; bridges.len()];
        let mut used_msd_indices = vec![false; msd_drives.len()];

        // 1. Start with hardware debug probes (ST-LINK, J-Link, CMSIS-DAP, ESP USB-JTAG, Picoprobe)
        for probe in probes {
            let is_stlink_probe =
                matches!(probe.probe_type, ProbeType::StLinkV2 | ProbeType::StLinkV3);

            // Match composite VCP port (e.g. ST-LINK V2-1/V3 Virtual COM Port or matching VID/serial)
            let mut matched_port: Option<String> = None;
            let mut matched_vid_pid: Option<(u16, u16)> = None;
            let mut matched_bridge_fam: Option<UsbSerialChipFamily> = None;

            for (idx, br) in bridges.iter().enumerate() {
                if used_bridge_indices[idx] {
                    continue;
                }
                if let VcpDeviceStatus::Bound {
                    port_name,
                    vid,
                    pid,
                    chip_family,
                    description,
                    ..
                } = br
                {
                    let same_stlink = is_stlink_probe
                        && (*chip_family == UsbSerialChipFamily::Stm32Cdc
                            || *vid == Some(VID_STM)
                            || description.to_ascii_uppercase().contains("ST-LINK")
                            || description.to_ascii_uppercase().contains("STLINK"));
                    let same_esp_jtag = matches!(probe.probe_type, ProbeType::EspUsbJtag)
                        && *vid == Some(VID_ESPRESSIF);
                    if same_stlink || same_esp_jtag {
                        used_bridge_indices[idx] = true;
                        matched_port = Some(port_name.clone());
                        if let (Some(v), Some(p)) = (*vid, *pid) {
                            matched_vid_pid = Some((v, p));
                        }
                        matched_bridge_fam = Some(*chip_family);
                        break;
                    }
                }
            }

            // Match Nucleo mass-storage drive if ST-LINK
            let mut matched_drive: Option<String> = None;
            if is_stlink_probe {
                if let Some((idx, drv)) = msd_drives
                    .iter()
                    .enumerate()
                    .find(|(i, _)| !used_msd_indices[*i])
                {
                    used_msd_indices[idx] = true;
                    matched_drive = Some(drv.clone());
                }
            }

            let (inferred_family, inferred_chip, inference_reason) =
                Self::infer_from_probe_and_drive(&probe, matched_drive.as_deref(), registry);

            let mut paths = Vec::new();
            let transport_hint = match probe.probe_type {
                ProbeType::StLinkV2 | ProbeType::StLinkV3 => {
                    if probe.requires_driver_fix {
                        "SWD (WinUSB driver needed)".into()
                    } else {
                        "ST-LINK / probe-rs SWD".into()
                    }
                }
                ProbeType::EspUsbJtag => "ESP USB-JTAG".into(),
                _ => "probe-rs SWD/JTAG".into(),
            };
            paths.push(CommunicationPath::SwdJtagDebug {
                probe: probe.clone(),
                transport_hint,
            });
            if let Some(ref port) = matched_port {
                let protocol_hint = if is_stlink_probe {
                    "AN3155"
                } else if matches!(probe.probe_type, ProbeType::EspUsbJtag) {
                    "ESP ROM SLIP"
                } else {
                    "UART Bootloader"
                };
                paths.push(CommunicationPath::UartBootloaderFlash {
                    port_name: port.clone(),
                    protocol_hint: protocol_hint.into(),
                });
                paths.push(CommunicationPath::SerialMonitor {
                    port_name: port.clone(),
                    default_baud: 115200,
                });
            }
            if let Some(ref drv) = matched_drive {
                paths.push(CommunicationPath::MassStorageFlash {
                    drive_path: drv.clone(),
                    board_label: drv.clone(),
                });
            }

            let display_name = if let Some(ref port) = matched_port {
                format!("{} [{}]", probe.description, port)
            } else {
                probe.description.clone()
            };

            results.push(UnifiedDetectedDevice {
                id: probe
                    .serial_number
                    .clone()
                    .unwrap_or_else(|| probe.identifier.clone()),
                display_name,
                vid: matched_vid_pid.map(|(v, _)| v),
                pid: matched_vid_pid.map(|(_, p)| p),
                serial_number: probe.serial_number.clone(),
                com_port: matched_port,
                bridge_family: matched_bridge_fam,
                probe: Some(probe),
                driver_missing: None,
                inferred_family,
                inferred_chip,
                inference_reason,
                available_paths: paths,
            });
        }

        // 2. Remaining standalone USB-serial / native USB-CDC devices (CH340, CP210x, FTDI, ESP32-S3/C3, Pico)
        for (idx, br) in bridges.into_iter().enumerate() {
            if used_bridge_indices[idx] {
                continue;
            }
            match br {
                VcpDeviceStatus::Bound {
                    port_name,
                    hardware_id: _,
                    vid,
                    pid,
                    chip_family,
                    description,
                } => {
                    let (inferred_family, inferred_chip, inference_reason) =
                        Self::infer_from_serial(vid, pid, chip_family, &description, registry);
                    let mut paths = Vec::new();
                    let uart_hint = match inferred_family.as_deref() {
                        Some("ESP32") => "ESP ROM SLIP",
                        Some(f) if f.starts_with("STM32") => "AN3155",
                        _ => "UART / Bootloader",
                    };
                    paths.push(CommunicationPath::UartBootloaderFlash {
                        port_name: port_name.clone(),
                        protocol_hint: uart_hint.into(),
                    });
                    paths.push(CommunicationPath::SerialMonitor {
                        port_name: port_name.clone(),
                        default_baud: 115200,
                    });
                    results.push(UnifiedDetectedDevice {
                        id: port_name.clone(),
                        display_name: format!("{} [{}]", description, port_name),
                        vid,
                        pid,
                        serial_number: None,
                        com_port: Some(port_name),
                        bridge_family: Some(chip_family),
                        probe: None,
                        driver_missing: None,
                        inferred_family,
                        inferred_chip,
                        inference_reason,
                        available_paths: paths,
                    });
                }
                VcpDeviceStatus::DriverMissing {
                    hardware_id,
                    vid,
                    pid,
                    chip_family,
                    installer,
                } => {
                    let (inferred_family, inferred_chip, inference_reason) =
                        Self::infer_from_serial(
                            Some(vid),
                            Some(pid),
                            chip_family,
                            &hardware_id,
                            registry,
                        );
                    results.push(UnifiedDetectedDevice {
                        id: hardware_id.clone(),
                        display_name: format!("{} (Driver Missing)", chip_family.display_name()),
                        vid: Some(vid),
                        pid: Some(pid),
                        serial_number: None,
                        com_port: None,
                        bridge_family: Some(chip_family),
                        probe: None,
                        driver_missing: Some(installer),
                        inferred_family,
                        inferred_chip,
                        inference_reason,
                        available_paths: Vec::new(),
                    });
                }
            }
        }

        results
    }

    fn infer_from_probe_and_drive(
        probe: &ProbeDescriptor,
        drive: Option<&str>,
        registry: &ChipFamilyRegistry,
    ) -> (Option<String>, Option<String>, String) {
        if let Some(drv) = drive {
            let up = drv.to_ascii_uppercase();
            if up.contains("F030R8") && registry.get_family("STM32F0").is_some() {
                return (
                    Some("STM32F0".into()),
                    Some("STM32F030R8".into()),
                    format!("Nucleo MSD drive ({})", drv),
                );
            }
            if up.contains("F401RE") && registry.get_family("STM32").is_some() {
                return (
                    Some("STM32".into()),
                    Some("STM32F401RE".into()),
                    format!("Nucleo MSD drive ({})", drv),
                );
            }
        }
        match probe.probe_type {
            ProbeType::StLinkV2 | ProbeType::StLinkV3 => {
                let fam = registry
                    .get_family("STM32")
                    .map(|f| f.family_name().to_string());
                (
                    fam,
                    None,
                    "ST-LINK probe (read DBGMCU IDCODE on attach)".into(),
                )
            }
            ProbeType::EspUsbJtag => {
                let fam = registry
                    .get_family("ESP32")
                    .map(|f| f.family_name().to_string());
                (
                    fam,
                    Some("ESP32-S3".into()),
                    "Espressif USB-JTAG interface".into(),
                )
            }
            ProbeType::CmsisDapV1 | ProbeType::CmsisDapV2 | ProbeType::JLink => (
                None,
                None,
                "Generic SWD/JTAG probe (probe-rs auto-detects target)".into(),
            ),
            _ => (None, None, "USB probe detected".into()),
        }
    }

    fn infer_from_serial(
        vid: Option<u16>,
        pid: Option<u16>,
        chip_family: UsbSerialChipFamily,
        desc: &str,
        registry: &ChipFamilyRegistry,
    ) -> (Option<String>, Option<String>, String) {
        if vid == Some(VID_ESPRESSIF) {
            let fam = registry
                .get_family("ESP32")
                .map(|f| f.family_name().to_string());
            let chip = match pid {
                Some(0x1001) => Some("ESP32-S3 / C3".into()),
                Some(0x0002) => Some("ESP32-S2".into()),
                _ => None,
            };
            return (fam, chip, "Espressif native USB VID 0x303A".into());
        }
        if vid == Some(VID_RPI) {
            let fam = registry
                .get_family("RP2040")
                .map(|f| f.family_name().to_string());
            return (
                fam,
                Some("RP2040".into()),
                "Raspberry Pi USB VID 0x2E8A".into(),
            );
        }
        if vid == Some(VID_STM) || chip_family == UsbSerialChipFamily::Stm32Cdc {
            let fam = registry
                .get_family("STM32")
                .map(|f| f.family_name().to_string());
            return (fam, None, "STMicroelectronics USB VID 0x0483".into());
        }
        let up = desc.to_ascii_uppercase();
        if up.contains("CP210") || up.contains("CH340") {
            return (
                None,
                None,
                format!(
                    "{} (select target MCU in project)",
                    chip_family.display_name()
                ),
            );
        }
        (None, None, "USB-to-UART bridge".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unified_merges_nucleo_stlink_vcp_and_drive() {
        let reg = ChipFamilyRegistry::default();
        let probes = vec![ProbeDescriptor {
            probe_type: ProbeType::StLinkV2,
            identifier: "stlink-1".into(),
            serial_number: Some("066DFF55".into()),
            description: "ST-LINK/V2-1 [WinUSB]".into(),
            requires_driver_fix: false,
        }];
        let bridges = vec![VcpDeviceStatus::Bound {
            port_name: "COM3".into(),
            hardware_id: "USB\\VID_0483&PID_374B".into(),
            vid: Some(0x0483),
            pid: Some(0x374B),
            chip_family: UsbSerialChipFamily::Stm32Cdc,
            description: "STMicroelectronics STLink Virtual COM Port".into(),
        }];
        let drives = vec!["D:\\NOD_F030R8".into()];

        let list = UnifiedDetector::merge_discovered(probes, bridges, drives, &reg);
        assert_eq!(list.len(), 1);
        let dev = &list[0];
        assert_eq!(dev.com_port.as_deref(), Some("COM3"));
        assert_eq!(dev.inferred_family.as_deref(), Some("STM32F0"));
        assert_eq!(dev.inferred_chip.as_deref(), Some("STM32F030R8"));
        assert_eq!(dev.available_paths.len(), 4);
    }

    #[test]
    fn test_unified_detects_esp32_native_usb_cdc() {
        let reg = ChipFamilyRegistry::default();
        let bridges = vec![VcpDeviceStatus::Bound {
            port_name: "COM7".into(),
            hardware_id: "USB\\VID_303A&PID_1001".into(),
            vid: Some(0x303A),
            pid: Some(0x1001),
            chip_family: UsbSerialChipFamily::GenericCdc,
            description: "USB JTAG/serial debug unit".into(),
        }];

        let list = UnifiedDetector::merge_discovered(vec![], bridges, vec![], &reg);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].inferred_family.as_deref(), Some("ESP32"));
        assert_eq!(list[0].available_paths.len(), 2);
    }
}

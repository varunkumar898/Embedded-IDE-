use crate::{ProbeDescriptor, ProbeType, SerialPortDescriptor};
use serde::{Deserialize, Serialize};
#[cfg(target_os = "windows")]
use std::path::Path;

pub const STLINK_VID: u16 = 0x0483;
pub const STLINK_PID_V2: u16 = 0x3748;
pub const STLINK_PID_V2_1: u16 = 0x374B; // Nucleo Onboard
pub const STLINK_PID_V3E: u16 = 0x374E; // Nucleo-144 Onboard
pub const STLINK_PID_V3: u16 = 0x374F;
pub const STLINK_PID_V3_NO_MSD: u16 = 0x3752;
pub const STLINK_PID_V3_BRIDGE: u16 = 0x3753;

pub fn is_stlink(vid: u16, pid: u16) -> bool {
    vid == STLINK_VID
        && matches!(
            pid,
            STLINK_PID_V2
                | STLINK_PID_V2_1
                | STLINK_PID_V3E
                | STLINK_PID_V3
                | STLINK_PID_V3_NO_MSD
                | STLINK_PID_V3_BRIDGE
        )
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NucleoDeviceDescriptor {
    pub probe: ProbeDescriptor,
    pub vcp_port: Option<String>,
    pub mass_storage_drive: Option<String>,
    pub is_detached: bool,
}

pub struct DeviceDiscovery;

impl DeviceDiscovery {
    /// Discovers connected USB debug probes with full ST-LINK PID coverage
    pub fn scan_probes() -> Vec<ProbeDescriptor> {
        let mut probes: Vec<ProbeDescriptor> = Vec::new();

        #[cfg(target_os = "windows")]
        {
            if let Ok(winusb_devs) = core_winusb::enumerate_stlink_devices() {
                for dev in winusb_devs {
                    let probe_type = match dev.model {
                        core_winusb::StLinkModel::V2 | core_winusb::StLinkModel::V2_1 => {
                            ProbeType::StLinkV2
                        }
                        _ => ProbeType::StLinkV3,
                    };
                    let status_badge = dev.model.verification_status();
                    let driver_badge = if dev.is_winusb_bound {
                        "WinUSB"
                    } else {
                        "Driver Needed"
                    };
                    probes.push(ProbeDescriptor {
                        probe_type,
                        identifier: dev.device_path.clone(),
                        serial_number: dev.serial_number,
                        description: format!(
                            "{} [{} - {}]",
                            dev.model.display_name(),
                            status_badge,
                            driver_badge
                        ),
                        requires_driver_fix: !dev.is_winusb_bound,
                    });
                }
            }
        }

        // probe-rs sees probes the WinUSB-only ST-LINK scan cannot: J-Link,
        // CMSIS-DAP/DAPLink, FTDI, Black Magic, WCH-Link, ...
        for info in probe_rs::probe::list::Lister::new().list_all() {
            let duplicate = info.serial_number.as_ref().is_some_and(|serial| {
                probes.iter().any(|p| {
                    p.serial_number
                        .as_deref()
                        .is_some_and(|existing| existing.eq_ignore_ascii_case(serial))
                })
            });
            if duplicate {
                continue;
            }

            let name = info.identifier.to_ascii_lowercase();
            let probe_type = if name.contains("st-link") || name.contains("stlink") {
                ProbeType::StLinkV3
            } else if name.contains("j-link") || name.contains("jlink") {
                ProbeType::JLink
            } else if name.contains("cmsis") || name.contains("dap") {
                ProbeType::CmsisDapV1
            } else if name.contains("ftdi") {
                ProbeType::Ftdi
            } else if name.contains("esp") {
                ProbeType::EspUsbJtag
            } else {
                ProbeType::UsbSerial
            };

            let serial = info.serial_number.clone();
            let identifier = serial
                .clone()
                .unwrap_or_else(|| format!("{:04x}:{:04x}", info.vendor_id, info.product_id));
            probes.push(ProbeDescriptor {
                probe_type,
                identifier,
                serial_number: serial,
                description: format!(
                    "{} [{:04X}:{:04X}]",
                    info.identifier, info.vendor_id, info.product_id
                ),
                requires_driver_fix: false,
            });
        }

        probes
    }

    /// Discovers complete Nucleo composite devices (SWD Probe + CDC VCP + Mass Storage Drive)
    pub fn scan_nucleo_devices() -> Vec<NucleoDeviceDescriptor> {
        let probes = Self::scan_probes();
        let ports = Self::scan_serial_ports();
        let msd_drives = Self::scan_mass_storage_drives();

        let mut nucleo_devices = Vec::new();

        for probe in probes {
            if matches!(probe.probe_type, ProbeType::StLinkV2 | ProbeType::StLinkV3) {
                // Associate with matching VCP COM port
                let vcp = ports
                    .iter()
                    .find(|p| {
                        if let (Some(vid), Some(pid)) = (p.usb_vid, p.usb_pid) {
                            is_stlink(vid, pid)
                        } else {
                            p.port_name.contains("COM")
                                || p.product.as_deref().unwrap_or("").contains("ST-LINK")
                        }
                    })
                    .map(|p| p.port_name.clone());

                // Associate with mass storage drive
                let msd = msd_drives.first().cloned();

                nucleo_devices.push(NucleoDeviceDescriptor {
                    probe,
                    vcp_port: vcp,
                    mass_storage_drive: msd,
                    is_detached: false,
                });
            }
        }

        nucleo_devices
    }

    /// Detects USB mass-storage volumes used for Nucleo drag-and-drop programming (e.g. "NODE_F401RE")
    pub fn scan_mass_storage_drives() -> Vec<String> {
        #[allow(unused_mut)]
        let mut drives = Vec::new();

        #[cfg(target_os = "windows")]
        {
            // Scan drives A..Z for Nucleo volume labels
            for letter in b'D'..=b'Z' {
                let drive_str = format!("{}:\\", letter as char);
                let path = Path::new(&drive_str);
                if path.exists() {
                    // Check if it's a Nucleo MSD drive (contains DETAILS.TXT or MBED.HTM)
                    if path.join("DETAILS.TXT").exists() || path.join("MBED.HTM").exists() {
                        drives.push(drive_str);
                    }
                }
            }
        }

        drives
    }

    /// Discovers active OS serial ports (SetupAPI + Registry on Windows, serialport on Linux/macOS)
    pub fn scan_serial_ports() -> Vec<SerialPortDescriptor> {
        let mut ports = Vec::new();

        #[cfg(target_os = "windows")]
        {
            let coms = core_winusb::enumerate_com_ports();
            for c in coms {
                let disp = c.display_string();
                ports.push(SerialPortDescriptor {
                    port_name: c.port_name,
                    hardware_id: c.hardware_id,
                    usb_vid: c.vid,
                    usb_pid: c.pid,
                    manufacturer: None,
                    product: Some(disp),
                });
            }
        }

        #[cfg(not(target_os = "windows"))]
        {
            if let Ok(found) = serialport::available_ports() {
                for p in found {
                    let (usb_vid, usb_pid, manufacturer, product, hardware_id) = match p.port_type {
                        serialport::SerialPortType::UsbPort(info) => (
                            Some(info.vid),
                            Some(info.pid),
                            info.manufacturer,
                            info.product,
                            format!("USB\\VID_{:04X}&PID_{:04X}", info.vid, info.pid),
                        ),
                        serialport::SerialPortType::PciPort => (
                            None,
                            None,
                            None,
                            Some("PCI Serial Port".into()),
                            "PCI".into(),
                        ),
                        serialport::SerialPortType::BluetoothPort => (
                            None,
                            None,
                            None,
                            Some("Bluetooth Serial".into()),
                            "BT".into(),
                        ),
                        serialport::SerialPortType::Unknown => {
                            (None, None, None, None, String::new())
                        }
                    };
                    ports.push(SerialPortDescriptor {
                        port_name: p.port_name,
                        hardware_id,
                        usb_vid,
                        usb_pid,
                        manufacturer,
                        product,
                    });
                }
            }
        }

        ports
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_com_port_display_formatting() {
        let p = SerialPortDescriptor {
            port_name: "COM5".into(),
            hardware_id: r"USB\VID_1A86&PID_7523\REV_0264".into(),
            usb_vid: Some(0x1A86),
            usb_pid: Some(0x7523),
            manufacturer: None,
            product: Some("USB-SERIAL CH340 (COM5)".into()),
        };
        assert_eq!(
            p.display_label(),
            "COM5 - USB-SERIAL CH340 (VID 1A86, PID 7523)"
        );

        let p_stlink = SerialPortDescriptor {
            port_name: "COM3".into(),
            hardware_id: r"USB\VID_0483&PID_374B\066EFF53".into(),
            usb_vid: Some(0x0483),
            usb_pid: Some(0x374B),
            manufacturer: None,
            product: Some("ST-LINK Virtual COM Port (COM3)".into()),
        };
        assert_eq!(
            p_stlink.display_label(),
            "COM3 - ST-LINK Virtual COM Port (VID 0483, PID 374B)"
        );
    }

    #[test]
    fn test_live_scan_serial_ports() {
        let ports = DeviceDiscovery::scan_serial_ports();
        println!("LIVE_SERIAL_PORTS_COUNT: {}", ports.len());
        for p in ports {
            println!("PORT: {} => label={}", p.port_name, p.display_label());
        }
    }

    #[test]
    fn test_stlink_pid_validation() {
        assert!(is_stlink(0x0483, 0x3748)); // V2
        assert!(is_stlink(0x0483, 0x374B)); // V2-1 Nucleo
        assert!(is_stlink(0x0483, 0x374E)); // V3E
        assert!(is_stlink(0x0483, 0x374F)); // V3
        assert!(is_stlink(0x0483, 0x3752)); // V3
        assert!(is_stlink(0x0483, 0x3753)); // V3
        assert!(!is_stlink(0x0483, 0x1234));
    }

    #[test]
    fn test_scan_nucleo_composite_devices() {
        // Discovered devices must match ST-LINK VID
        let nucleo = DeviceDiscovery::scan_nucleo_devices();
        for dev in &nucleo {
            assert!(
                dev.probe
                    .identifier
                    .to_ascii_uppercase()
                    .contains("VID_0483")
                    || matches!(
                        dev.probe.probe_type,
                        ProbeType::StLinkV2 | ProbeType::StLinkV3
                    )
            );
        }
    }
}

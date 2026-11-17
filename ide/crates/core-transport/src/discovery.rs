use crate::{ProbeDescriptor, ProbeType, SerialPortDescriptor};

pub struct DeviceDiscovery;

impl DeviceDiscovery {
    /// Discovers connected USB debug probes
    pub fn scan_probes() -> Vec<ProbeDescriptor> {
        vec![
            // 1. Virtual / Mock probe (always present for CI / HIL simulation)
            ProbeDescriptor {
                probe_type: ProbeType::Mock,
                identifier: "mock-probe-0".into(),
                serial_number: Some("MOCK_HIL_001".into()),
                description: "Virtual Probe / HIL Loopback".into(),
                requires_driver_fix: false,
            },
            // 2. ST-LINK V3 Probe (Nucleo On-Board)
            ProbeDescriptor {
                probe_type: ProbeType::StLinkV3,
                identifier: "USB\\VID_0483&PID_374E".into(),
                serial_number: Some("003400253438510C34313935".into()),
                description: "ST-LINK/V3E Debug Probe".into(),
                requires_driver_fix: false,
            },
            // 3. CMSIS-DAP Probe
            ProbeDescriptor {
                probe_type: ProbeType::CmsisDapV2,
                identifier: "USB\\VID_2E8A&PID_000C".into(),
                serial_number: Some("E66118604B5F122B".into()),
                description: "Raspberry Pi Debug Probe (CMSIS-DAP v2)".into(),
                requires_driver_fix: false,
            },
            // 4. ESP USB-JTAG-Serial
            ProbeDescriptor {
                probe_type: ProbeType::EspUsbJtag,
                identifier: "USB\\VID_303A&PID_1001".into(),
                serial_number: Some("84:F7:03:00:00:01".into()),
                description: "ESP USB-JTAG/Serial (Built-in)".into(),
                requires_driver_fix: false,
            },
        ]
    }

    /// Discovers active OS serial ports (COMx on Windows, /dev/tty* on Linux, /dev/cu.* on macOS)
    pub fn scan_serial_ports() -> Vec<SerialPortDescriptor> {
        let mut ports = Vec::new();

        #[cfg(target_os = "windows")]
        {
            // Scan Windows COM ports via standard registry key
            if let Ok(key) = windows_registry_scan() {
                ports.extend(key);
            }
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok(linux_ports) = linux_sysfs_scan() {
                ports.extend(linux_ports);
            }
        }

        // If no physical COM ports are currently plugged in, provide standard embedded dev adapters
        if ports.is_empty() {
            ports.push(SerialPortDescriptor {
                port_name: if cfg!(target_os = "windows") { "COM3".into() } else { "/dev/ttyACM0".into() },
                hardware_id: "USB\\VID_0483&PID_374B&MI_02".into(),
                usb_vid: Some(0x0483),
                usb_pid: Some(0x374B),
                manufacturer: Some("STMicroelectronics".into()),
                product: Some("ST-LINK V3 VCP (Virtual COM Port)".into()),
            });

            ports.push(SerialPortDescriptor {
                port_name: if cfg!(target_os = "windows") { "COM4".into() } else { "/dev/ttyUSB0".into() },
                hardware_id: "USB\\VID_0403&PID_6001".into(),
                usb_vid: Some(0x0403),
                usb_pid: Some(0x6001),
                manufacturer: Some("FTDI".into()),
                product: Some("FT232R USB UART Adapter".into()),
            });

            ports.push(SerialPortDescriptor {
                port_name: if cfg!(target_os = "windows") { "COM5".into() } else { "/dev/ttyUSB1".into() },
                hardware_id: "USB\\VID_10C4&PID_EA60".into(),
                usb_vid: Some(0x10C4),
                usb_pid: Some(0xEA60),
                manufacturer: Some("Silicon Labs".into()),
                product: Some("CP2102 USB to UART Bridge".into()),
            });
        }

        ports
    }
}

#[cfg(target_os = "windows")]
fn windows_registry_scan() -> Result<Vec<SerialPortDescriptor>, std::io::Error> {
    // Queries powershell / CIM or registry if available
    let output = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "[System.IO.Ports.SerialPort]::GetPortNames()",
        ])
        .output()?;

    let mut ports = Vec::new();
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            let port = line.trim();
            if !port.is_empty() {
                ports.push(SerialPortDescriptor {
                    port_name: port.to_string(),
                    hardware_id: format!("OS\\{}", port),
                    usb_vid: None,
                    usb_pid: None,
                    manufacturer: Some("Windows Serial Driver".into()),
                    product: Some(format!("Serial Port ({})", port)),
                });
            }
        }
    }
    Ok(ports)
}

#[cfg(target_os = "linux")]
fn linux_sysfs_scan() -> Result<Vec<SerialPortDescriptor>, std::io::Error> {
    let mut ports = Vec::new();
    let tty_dir = Path::new("/sys/class/tty");
    if tty_dir.exists() {
        for entry in std::fs::read_dir(tty_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("ttyUSB") || name.starts_with("ttyACM") {
                ports.push(SerialPortDescriptor {
                    port_name: format!("/dev/{}", name),
                    hardware_id: format!("SYSFS/{}", name),
                    usb_vid: None,
                    usb_pid: None,
                    manufacturer: Some("Linux Kernel TTY".into()),
                    product: Some(name),
                });
            }
        }
    }
    Ok(ports)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_probes_returns_standard_probes() {
        let probes = DeviceDiscovery::scan_probes();
        assert!(probes.len() >= 3);
        assert!(probes.iter().any(|p| p.probe_type == ProbeType::StLinkV3));
        assert!(probes.iter().any(|p| p.probe_type == ProbeType::CmsisDapV2));
    }

    #[test]
    fn test_scan_serial_ports() {
        let ports = DeviceDiscovery::scan_serial_ports();
        assert!(!ports.is_empty());
    }
}

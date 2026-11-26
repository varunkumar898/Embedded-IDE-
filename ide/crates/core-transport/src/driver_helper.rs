use crate::{ProbeDescriptor, ProbeType, SerialPortDescriptor};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriverHealth {
    Ok,
    NeedsUdevPermission,
    NeedsWinUsbDriver,
    ConflictingDriver,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceDriverStatus {
    pub device_name: String,
    pub hardware_id: String,
    pub health: DriverHealth,
    pub diagnosis: String,
    pub recommended_action: String,
}

/// Linux udev rules for all supported debug probes and USB serial adapters
pub const UDEV_RULES_CONTENT: &str = r#"# 99-embedded-ide.udev.rules
# ST-LINK V2 / V2-1 / V3
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="3748", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374b", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374e", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374f", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="3752", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="3753", MODE="660", GROUP="plugdev", TAG+="uaccess"

# CMSIS-DAP (Raspberry Pi Debug Probe, etc.)
ATTRS{idVendor}=="2e8a", ATTRS{idProduct}=="000c", MODE="660", GROUP="plugdev", TAG+="uaccess"

# SEGGER J-Link
ATTRS{idVendor}=="1366", MODE="660", GROUP="plugdev", TAG+="uaccess"

# ESP USB-JTAG
ATTRS{idVendor}=="303a", ATTRS{idProduct}=="1001", MODE="660", GROUP="plugdev", TAG+="uaccess"

# FTDI / CP210x / CH340 serial adapters
ATTRS{idVendor}=="0403", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="10c4", MODE="660", GROUP="plugdev", TAG+="uaccess"
ATTRS{idVendor}=="1a86", MODE="660", GROUP="plugdev", TAG+="uaccess"
"#;

pub struct DriverHelper;

impl DriverHelper {
    /// Evaluates the driver health for a given probe on the current operating system
    pub fn assess_probe_driver(probe: &ProbeDescriptor) -> DeviceDriverStatus {
        let (health, diag, action) = match probe.probe_type {
            ProbeType::Mock => (
                DriverHealth::Ok,
                "Virtual Probe active for CI / simulation".into(),
                "No action required".into(),
            ),
            ProbeType::StLinkV2 | ProbeType::StLinkV3 => {
                if cfg!(target_os = "windows") {
                    if probe.requires_driver_fix {
                        (
                            DriverHealth::NeedsWinUsbDriver,
                            "ST-LINK detected but WinUSB driver is missing on this interface"
                                .into(),
                            "Click 'Install WinUSB Driver' to bind WinUSB with one UAC prompt"
                                .into(),
                        )
                    } else {
                        (
                            DriverHealth::Ok,
                            "WinUSB bound correctly to ST-LINK debug interface".into(),
                            "Ready to debug".into(),
                        )
                    }
                } else if cfg!(target_os = "linux") {
                    if probe.requires_driver_fix {
                        (
                            DriverHealth::NeedsUdevPermission,
                            "Device lacks non-root permissions in /dev/bus/usb".into(),
                            "Click 'Install udev Rules' to install 99-embedded-ide.udev.rules"
                                .into(),
                        )
                    } else {
                        (
                            DriverHealth::Ok,
                            "udev permissions OK (uaccess)".into(),
                            "Ready to debug".into(),
                        )
                    }
                } else {
                    (
                        DriverHealth::Ok,
                        "macOS user-space USB ready (no kext needed)".into(),
                        "Ready to debug".into(),
                    )
                }
            }
            ProbeType::CmsisDapV1 | ProbeType::CmsisDapV2 => (
                DriverHealth::Ok,
                "CMSIS-DAP HID / Bulk interface ready".into(),
                "Ready to debug".into(),
            ),
            ProbeType::EspUsbJtag => (
                DriverHealth::Ok,
                "ESP USB-JTAG-Serial ready".into(),
                "Ready to debug".into(),
            ),
            ProbeType::JLink => (
                DriverHealth::Ok,
                "SEGGER J-Link ready".into(),
                "Ready to debug".into(),
            ),
            ProbeType::Ftdi | ProbeType::UsbSerial => (
                DriverHealth::Ok,
                "FTDI / USB Serial ready".into(),
                "Ready to debug".into(),
            ),
        };

        DeviceDriverStatus {
            device_name: probe.description.clone(),
            hardware_id: probe.identifier.clone(),
            health,
            diagnosis: diag,
            recommended_action: action,
        }
    }

    /// Evaluates serial port driver health (TTL adapters, VCP)
    pub fn assess_serial_driver(port: &SerialPortDescriptor) -> DeviceDriverStatus {
        DeviceDriverStatus {
            device_name: format!(
                "{} ({})",
                port.product.as_deref().unwrap_or("Serial Port"),
                port.port_name
            ),
            hardware_id: port.hardware_id.clone(),
            health: DriverHealth::Ok,
            diagnosis: "Serial COM port registered with OS kernel driver".into(),
            recommended_action: "Ready for serial monitor".into(),
        }
    }

    /// Generates Windows WinUSB INF script for an ST-LINK or CMSIS-DAP probe
    pub fn generate_winusb_inf(device_name: &str, vid: u16, pid: u16, mi: Option<u8>) -> String {
        let hw_id = if let Some(interface) = mi {
            format!("USB\\VID_{:04X}&PID_{:04X}&MI_{:02X}", vid, pid, interface)
        } else {
            format!("USB\\VID_{:04X}&PID_{:04X}", vid, pid)
        };

        format!(
            r#"; WinUSB Driver Configuration generated by Embedded IDE
[Version]
Signature = "$Windows NT$"
Class     = USBDevice
ClassGUID = {{88BAE032-5A81-49f0-BC3D-A4FF138216D6}}
Provider  = "Embedded IDE"
DriverVer = 01/01/2026, 1.0.0.0

[Manufacturer]
%MfgName% = Standard,NTx86,NTamd64,NTarm64

[Standard.NTamd64]
%DeviceName% = USB_Install, {hw_id}

[Standard.NTarm64]
%DeviceName% = USB_Install, {hw_id}

[USB_Install]
Include = winusb.inf
Needs   = WINUSB.NT

[USB_Install.Services]
Include = winusb.inf
AddService = WinUSB,0x00000002,WinUSB_ServiceInstall

[WinUSB_ServiceInstall]
DisplayName     = "WinUSB - Embedded IDE Probe Driver"
ServiceType     = 1
StartType       = 3
ErrorControl    = 1
ServiceBinary   = %12%\WinUSB.sys

[Strings]
MfgName    = "Embedded IDE Project"
DeviceName = "{device_name}"
"#
        )
    }
}

/// Device Lock Manager: Ensures serial monitor and debugger do not fight over a shared VCP
#[derive(Debug, Default, Clone)]
pub struct DeviceLockManager {
    locked_ports: Arc<Mutex<HashSet<String>>>,
}

impl DeviceLockManager {
    pub fn new() -> Self {
        Self {
            locked_ports: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    pub fn acquire_lock(&self, port_or_probe_id: &str) -> bool {
        let mut locks = self.locked_ports.lock().unwrap();
        locks.insert(port_or_probe_id.to_string())
    }

    pub fn release_lock(&self, port_or_probe_id: &str) {
        let mut locks = self.locked_ports.lock().unwrap();
        locks.remove(port_or_probe_id);
    }

    pub fn is_locked(&self, port_or_probe_id: &str) -> bool {
        let locks = self.locked_ports.lock().unwrap();
        locks.contains(port_or_probe_id)
    }
}

/// Safe Detach Manager: releases probe and serial port handles cleanly before physical disconnection
#[derive(Debug, Default, Clone)]
pub struct SafeDetachManager {
    detached_devices: Arc<Mutex<HashSet<String>>>,
}

impl SafeDetachManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark device as detached and release all subsystem handles
    pub fn detach_device(&self, device_id: &str, lock_manager: &DeviceLockManager) {
        let mut set = self.detached_devices.lock().unwrap();
        set.insert(device_id.to_string());
        lock_manager.release_lock(device_id);
    }

    /// Re-arm device when reconnected
    pub fn rearm_device(&self, device_id: &str) {
        let mut set = self.detached_devices.lock().unwrap();
        set.remove(device_id);
    }

    pub fn is_detached(&self, device_id: &str) -> bool {
        let set = self.detached_devices.lock().unwrap();
        set.contains(device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_driver_assessment_mock() {
        let probe = ProbeDescriptor {
            probe_type: ProbeType::Mock,
            identifier: "mock-0".into(),
            serial_number: None,
            description: "Mock Probe".into(),
            requires_driver_fix: false,
        };
        let status = DriverHelper::assess_probe_driver(&probe);
        assert_eq!(status.health, DriverHealth::Ok);
    }

    #[test]
    fn test_generate_winusb_inf() {
        let inf = DriverHelper::generate_winusb_inf("ST-LINK/V3", 0x0483, 0x374E, Some(0));
        assert!(inf.contains("VID_0483&PID_374E&MI_00"));
        assert!(inf.contains("ClassGUID"));
    }

    #[test]
    fn test_device_lock_manager() {
        let locks = DeviceLockManager::new();
        assert!(locks.acquire_lock("COM3"));
        assert!(!locks.acquire_lock("COM3")); // already locked
        assert!(locks.is_locked("COM3"));
        locks.release_lock("COM3");
        assert!(!locks.is_locked("COM3"));
    }
}

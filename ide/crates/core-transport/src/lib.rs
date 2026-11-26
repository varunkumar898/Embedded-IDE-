//! `core-transport`: USB enumeration, serial port discovery, driver helpers, and hot-plug tracking.

pub mod discovery;
pub mod driver_helper;
pub mod hotplug;
pub mod session_log;

pub use discovery::{is_stlink, DeviceDiscovery, NucleoDeviceDescriptor};
pub use driver_helper::{
    DeviceDriverStatus, DeviceLockManager, DriverHealth, DriverHelper, SafeDetachManager,
    UDEV_RULES_CONTENT,
};
pub use hotplug::{HotPlugEvent, HotPlugTracker};
pub use session_log::{get_active_log_file, init_session_logger, log_hardware_event};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("Device not found: {0}")]
    DeviceNotFound(String),
    #[error("I/O error: {0}")]
    Io(String),
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    #[error("Device port {0} is currently locked by another subsystem")]
    PortLocked(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDeviceDescriptor {
    pub vid: u16,
    pub pid: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial_number: Option<String>,
    pub bus_number: u8,
    pub address: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialPortDescriptor {
    pub port_name: String,
    pub hardware_id: String,
    pub usb_vid: Option<u16>,
    pub usb_pid: Option<u16>,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
}

impl SerialPortDescriptor {
    pub fn display_label(&self) -> String {
        if let Some(ref prod) = self.product {
            // If product already contains the full string formatted with "COMx - ...", return it
            if prod.starts_with(&format!("{} - ", self.port_name)) {
                return prod.clone();
            }
            let base_name = {
                let trimmed = prod.trim();
                if let Some(pos) = trimmed.rfind(" (COM") {
                    trimmed[..pos].trim()
                } else {
                    trimmed
                }
            };
            match (self.usb_vid, self.usb_pid) {
                (Some(v), Some(p)) => format!(
                    "{} - {} (VID {:04X}, PID {:04X})",
                    self.port_name, base_name, v, p
                ),
                _ => format!("{} - {}", self.port_name, base_name),
            }
        } else {
            match (self.usb_vid, self.usb_pid) {
                (Some(v), Some(p)) => format!(
                    "{} - Serial Device (VID {:04X}, PID {:04X})",
                    self.port_name, v, p
                ),
                _ => format!("{} - Serial Device", self.port_name),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeType {
    StLinkV2,
    StLinkV3,
    CmsisDapV1,
    CmsisDapV2,
    JLink,
    EspUsbJtag,
    UsbSerial,
    Ftdi,
    Mock,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProbeDescriptor {
    pub probe_type: ProbeType,
    pub identifier: String,
    pub serial_number: Option<String>,
    pub description: String,
    pub requires_driver_fix: bool,
}

pub struct TransportManager;

impl TransportManager {
    pub fn scan_probes() -> Vec<ProbeDescriptor> {
        DeviceDiscovery::scan_probes()
    }

    pub fn scan_serial_ports() -> Vec<SerialPortDescriptor> {
        DeviceDiscovery::scan_serial_ports()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transport_manager_facade() {
        let probes = TransportManager::scan_probes();
        let ports = TransportManager::scan_serial_ports();
        // Returns clean vector (empty when no physical device plugged in, or populated when connected)
        let _ = (probes.len(), ports.len());
    }
}

use serde::{Deserialize, Serialize};

pub mod unified;
pub use unified::{CommunicationPath, UnifiedDetectedDevice, UnifiedDetector};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProbeKind {
    StLinkV2,
    StLinkV2_1,
    StLinkV3,
    CmsisDapV1,
    CmsisDapV2,
    JLink,
    EspUsbJtag,
    EspProg,
    BlackMagicProbe,
    RaspberryPiPicoprobe,
    UartBridge(UartBridgeKind),
    DfuBootloader,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UartBridgeKind {
    Cp210x,
    Ch340,
    Ch341,
    FtdiFt232,
    Pl2303,
    CdcAcm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedDevice {
    pub id: String,
    pub vid: u16,
    pub pid: u16,
    pub serial_number: Option<String>,
    pub product_string: Option<String>,
    pub manufacturer: Option<String>,
    pub probe_kind: ProbeKind,
    pub identified_mcu: Option<String>,
    pub identified_board: Option<String>,
    pub flash_size_kb: Option<u32>,
    pub core_idcode: Option<u32>,
    pub serial_port: Option<String>,
    pub driver_status: DriverStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriverStatus {
    Ok,
    NeedsWinUsb,
    NeedsPermission,
    ConflictingDriver(String),
}

pub struct BoardDetector;

impl BoardDetector {
    /// Classifies a device by USB VID/PID descriptors
    pub fn classify_usb_device(vid: u16, pid: u16, product: Option<&str>) -> ProbeKind {
        match (vid, pid) {
            // ST-LINK probes
            (0x0483, 0x3748) => ProbeKind::StLinkV2,
            (0x0483, 0x374B) => ProbeKind::StLinkV2_1,
            (0x0483, 0x374E) | (0x0483, 0x374F) | (0x0483, 0x3752) | (0x0483, 0x3753) => {
                ProbeKind::StLinkV3
            }
            (0x0483, 0xDF11) => ProbeKind::DfuBootloader,

            // Espressif USB-JTAG & Bridges
            (0x303A, 0x1001) => ProbeKind::EspUsbJtag,
            (0x303A, 0x1002) => ProbeKind::EspUsbJtag,

            // Raspberry Pi Pico / Debug Probe
            (0x2E8A, 0x0004) => ProbeKind::RaspberryPiPicoprobe,
            (0x2E8A, 0x000C) => ProbeKind::CmsisDapV2,

            // SEGGER J-Link
            (0x1366, _) => ProbeKind::JLink,

            // Standard UART bridges
            (0x10C4, 0xEA60) => ProbeKind::UartBridge(UartBridgeKind::Cp210x),
            (0x1A86, 0x7523) | (0x1A86, 0x5523) => ProbeKind::UartBridge(UartBridgeKind::Ch340),
            (0x0403, 0x6001) | (0x0403, 0x6010) | (0x0403, 0x6014) => {
                ProbeKind::UartBridge(UartBridgeKind::FtdiFt232)
            }
            (0x067B, 0x2303) => ProbeKind::UartBridge(UartBridgeKind::Pl2303),

            // Check product name heuristics
            _ => {
                if let Some(p) = product {
                    let p_lower = p.to_lowercase();
                    if p_lower.contains("cmsis-dap") || p_lower.contains("daplink") {
                        ProbeKind::CmsisDapV2
                    } else if p_lower.contains("st-link") {
                        ProbeKind::StLinkV2_1
                    } else if p_lower.contains("black magic") {
                        ProbeKind::BlackMagicProbe
                    } else {
                        ProbeKind::Unknown
                    }
                } else {
                    ProbeKind::Unknown
                }
            }
        }
    }

    /// Match STM32 DBGMCU IDCODE to exact chip family
    pub fn match_stm32_idcode(idcode: u32) -> Option<(&'static str, &'static str)> {
        let dev_id = idcode & 0x0FFF;
        match dev_id {
            0x410 => Some(("STM32F103 Medium-density", "STM32F103C8")),
            0x414 => Some(("STM32F103 High-density", "STM32F103RC")),
            0x412 => Some(("STM32F103 Low-density", "STM32F103T6")),
            0x420 => Some(("STM32F100 Value line", "STM32F100RB")),
            0x413 => Some(("STM32F405/407/415/417", "STM32F407VG")),
            0x419 => Some(("STM32F427/437/429/439", "STM32F429ZI")),
            0x423 => Some(("STM32F401xB/C", "STM32F401RB")),
            0x433 => Some(("STM32F401xD/E", "STM32F401RE")),
            0x458 => Some(("STM32F410", "STM32F410RB")),
            0x431 => Some(("STM32F411", "STM32F411CE")),
            0x421 => Some(("STM32F446", "STM32F446RE")),
            0x451 => Some(("STM32F76xxx/77xxx", "STM32F767ZI")),
            0x450 => Some(("STM32H743/753", "STM32H743ZI")),
            0x470 => Some(("STM32G47x/48x", "STM32G474RE")),
            0x460 => Some(("STM32G07x/08x", "STM32G071RB")),
            // STM32F0 family (Cortex-M0)
            0x440 => Some(("STM32F030x8 / STM32F070x", "STM32F030R8")),
            0x444 => Some(("STM32F030x4/6 / STM32F070x6", "STM32F030C6")),
            0x445 => Some(("STM32F042x4/6", "STM32F042C6")),
            0x448 => Some(("STM32F072x8/xB", "STM32F072RB")),
            // STM32F3 family
            0x422 => Some(("STM32F302xB/C", "STM32F302CB")),
            0x432 => Some(("STM32F373xC", "STM32F373CC")),
            0x438 => Some(("STM32F303x6/8 / STM32F328", "STM32F303C8")),
            0x446 => Some(("STM32F303xD/E / STM32F398xE", "STM32F303RE")),
            // STM32L4 family
            0x415 => Some(("STM32L476/486", "STM32L476RG")),
            _ => None,
        }
    }

    /// Discover actually connected hardware probes via OS driver enumeration
    pub fn detect_connected_hardware() -> Vec<DetectedDevice> {
        #[allow(unused_mut)]
        let mut devices = Vec::new();

        #[cfg(target_os = "windows")]
        {
            if let Ok(stlinks) = core_winusb::enumerate_stlink_devices() {
                for dev in stlinks {
                    let probe_kind = Self::classify_usb_device(dev.vendor_id, dev.product_id, None);
                    let driver_status = if dev.is_winusb_bound {
                        DriverStatus::Ok
                    } else {
                        DriverStatus::NeedsWinUsb
                    };

                    devices.push(DetectedDevice {
                        id: format!("stlink-{:04x}-{:04x}", dev.vendor_id, dev.product_id),
                        vid: dev.vendor_id,
                        pid: dev.product_id,
                        serial_number: dev.serial_number,
                        product_string: Some(dev.model.display_name().to_string()),
                        manufacturer: Some("STMicroelectronics".into()),
                        probe_kind,
                        identified_mcu: None,
                        identified_board: None,
                        flash_size_kb: None,
                        core_idcode: None,
                        serial_port: None,
                        driver_status,
                    });
                }
            }
        }

        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_stlink() {
        assert_eq!(
            BoardDetector::classify_usb_device(0x0483, 0x3748, None),
            ProbeKind::StLinkV2
        );
        assert_eq!(
            BoardDetector::classify_usb_device(0x0483, 0x374B, None),
            ProbeKind::StLinkV2_1
        );
        assert_eq!(
            BoardDetector::classify_usb_device(0x0483, 0x374E, None),
            ProbeKind::StLinkV3
        );
    }

    #[test]
    fn test_classify_uart_bridges() {
        assert_eq!(
            BoardDetector::classify_usb_device(0x10C4, 0xEA60, None),
            ProbeKind::UartBridge(UartBridgeKind::Cp210x)
        );
        assert_eq!(
            BoardDetector::classify_usb_device(0x1A86, 0x7523, None),
            ProbeKind::UartBridge(UartBridgeKind::Ch340)
        );
    }

    #[test]
    fn test_match_stm32_idcode() {
        let res = BoardDetector::match_stm32_idcode(0x10006433);
        assert!(res.is_some());
        let (family, part) = res.unwrap();
        assert_eq!(part, "STM32F401RE");
        assert!(family.contains("STM32F401"));

        let f103 = BoardDetector::match_stm32_idcode(0x20000410);
        assert_eq!(f103.unwrap().1, "STM32F103C8");
    }
}

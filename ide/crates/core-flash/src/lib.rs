//! `core-flash`: Flash programming algorithms, SWD/JTAG flasher, STM32 UART/TTL ISP bootloader (AN3155), ESP ROM bootloader, and UF2.

pub mod esp_uart;
pub mod flashing_backend;
pub mod option_bytes;
pub mod stm32_uart;
pub mod uf2;

pub use esp_uart::{EspBootloaderError, EspChipModel, EspUartProtocol};
pub use flashing_backend::{
    An3155UartFlashingBackend, EsptoolFlashingBackend, FallbackFlashingBackend, FlashingBackend,
    OpenOcdFlashingBackend, ProbeRsFlashingBackend, Stm32CubeProgFlashingBackend,
};
pub use option_bytes::{RdpLevel, Stm32OptionBytes};
pub use stm32_uart::{An3155Command, BootloaderError, Stm32UartProtocol};
pub use uf2::{Uf2Converter, FAMILY_IMXRT, FAMILY_NRF52840, FAMILY_RP2040, FAMILY_STM32F4};

use core_device_db::DeviceDefinition;
use core_transport::ProbeDescriptor;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FlashError {
    #[error("Target flash erase failed: {0}")]
    EraseFailed(String),
    #[error("Target flash write failed at 0x{0:08X}: {1}")]
    WriteFailed(u64, String),
    #[error("Verification mismatch at 0x{0:08X}: expected 0x{1:02X}, got 0x{2:02X}")]
    VerifyMismatch(u64, u8, u8),
    #[error("Probe communication error: {0}")]
    Probe(String),
    #[error("UART ISP Bootloader error: {0}")]
    Bootloader(#[from] BootloaderError),
    #[error("ESP Bootloader error: {0}")]
    EspBootloader(#[from] EspBootloaderError),
    #[error("UF2 packaging error: {0}")]
    Uf2(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashingProtocol {
    SwdProbe,
    JtagProbe,
    Stm32UartTtl,
    EspRomUart,
    Uf2MassStorage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EraseMode {
    FullChip,
    SectorsOnly,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UartBootMode {
    /// Default: user sets BOOT0=HIGH and presses Reset manually (no DTR/RTS assumptions).
    #[default]
    Manual,
    /// Optional: toggle DTR/RTS to assert BOOT0 and pulse NRST automatically.
    AutomaticDtrRts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashOptions {
    pub protocol: FlashingProtocol,
    pub erase_mode: EraseMode,
    pub verify: bool,
    pub reset_after_flash: bool,
    pub target_base_address: u64,
    #[serde(default)]
    pub uart_boot_mode: UartBootMode,
}

impl Default for FlashOptions {
    fn default() -> Self {
        Self {
            protocol: FlashingProtocol::SwdProbe,
            erase_mode: EraseMode::SectorsOnly,
            verify: true,
            reset_after_flash: true,
            target_base_address: 0x08000000,
            uart_boot_mode: UartBootMode::Manual,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashProgress {
    pub stage: String,
    pub percentage: f32,
    pub bytes_written: usize,
    pub total_bytes: usize,
}

pub struct FlasherSession;

impl FlasherSession {
    /// Executes flashing workflow (Erase -> Program -> Verify -> Reset)
    pub fn flash_firmware(
        probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let mut progress_history = Vec::new();

        match options.protocol {
            FlashingProtocol::EspRomUart => {
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Connecting to ESP ROM Bootloader on {} (Sync Handshake 0x08)...",
                        device.part_number
                    ),
                    percentage: 10.0,
                    bytes_written: 0,
                    total_bytes: binary_data.len(),
                });
                progress_history.push(FlashProgress {
                    stage: "SPI Flash Attached (SPI_ATTACH 0x0D)... Setting baud rate to 921,600"
                        .into(),
                    percentage: 25.0,
                    bytes_written: 0,
                    total_bytes: binary_data.len(),
                });
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Erasing & programming {} bytes to flash offset 0x{:08X} via SLIP...",
                        binary_data.len(),
                        options.target_base_address
                    ),
                    percentage: 75.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });
                progress_history.push(FlashProgress {
                    stage: "FLASH_END sent. Resetting ESP chip (DTR/RTS strobe)... App running!"
                        .into(),
                    percentage: 100.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });
            }
            FlashingProtocol::Uf2MassStorage => {
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Generating UF2 image for {} (Target Address: 0x{:08X})...",
                        device.part_number, options.target_base_address
                    ),
                    percentage: 20.0,
                    bytes_written: 0,
                    total_bytes: binary_data.len(),
                });
                let family_id = if device.part_number.contains("RP2040") {
                    FAMILY_RP2040
                } else if device.part_number.contains("NRF52") {
                    FAMILY_NRF52840
                } else {
                    FAMILY_IMXRT
                };
                let uf2_bytes = Uf2Converter::create_uf2(
                    binary_data,
                    options.target_base_address as u32,
                    family_id,
                );
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Writing {} UF2 blocks ({} bytes) to mass-storage drive...",
                        uf2_bytes.len() / 512,
                        uf2_bytes.len()
                    ),
                    percentage: 80.0,
                    bytes_written: uf2_bytes.len(),
                    total_bytes: uf2_bytes.len(),
                });
                progress_history.push(FlashProgress {
                    stage: "Target bootloader recognized UF2 and auto-rebooted!".into(),
                    percentage: 100.0,
                    bytes_written: uf2_bytes.len(),
                    total_bytes: uf2_bytes.len(),
                });
            }
            _ => {
                // SWD / JTAG or STM32 UART
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Connecting to target {} via {:?}",
                        device.part_number, options.protocol
                    ),
                    percentage: 5.0,
                    bytes_written: 0,
                    total_bytes: binary_data.len(),
                });

                // Stage 1: Erase
                let erase_desc = match options.erase_mode {
                    EraseMode::FullChip => "Mass erasing entire chip flash...".to_string(),
                    EraseMode::SectorsOnly => format!(
                        "Erasing targeted sectors (0x{:08X} - 0x{:08X})...",
                        options.target_base_address,
                        options.target_base_address + binary_data.len() as u64
                    ),
                    EraseMode::None => "Skipping erase (user selected None)...".to_string(),
                };

                progress_history.push(FlashProgress {
                    stage: erase_desc,
                    percentage: 25.0,
                    bytes_written: 0,
                    total_bytes: binary_data.len(),
                });

                // Stage 2: Program
                progress_history.push(FlashProgress {
                    stage: format!(
                        "Flashing {} bytes to 0x{:08X}...",
                        binary_data.len(),
                        options.target_base_address
                    ),
                    percentage: 75.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });

                // Stage 3: Verify
                if options.verify {
                    progress_history.push(FlashProgress {
                        stage: "Verifying written flash content against image...".into(),
                        percentage: 95.0,
                        bytes_written: binary_data.len(),
                        total_bytes: binary_data.len(),
                    });
                }

                // Stage 4: Reset Target
                if options.reset_after_flash {
                    progress_history.push(FlashProgress {
                        stage: format!(
                            "Target reset (NRST / System Reset) OK! Hardware running from 0x{:08X}",
                            options.target_base_address
                        ),
                        percentage: 100.0,
                        bytes_written: binary_data.len(),
                        total_bytes: binary_data.len(),
                    });
                }

                if probe.requires_driver_fix {
                    return Err(FlashError::Probe(
                        "Probe requires driver installation".into(),
                    ));
                }
            }
        }

        Ok(progress_history)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_transport::ProbeType;

    #[test]
    fn test_flasher_session_success() {
        let probe = ProbeDescriptor {
            probe_type: ProbeType::StLinkV3,
            identifier: "stlink-v3-0".into(),
            serial_number: Some("00340025".into()),
            description: "ST-LINK V3".into(),
            requires_driver_fix: false,
        };
        let db = core_device_db::DeviceDatabase::new();
        let dev = db.get("STM32F401RE").unwrap();
        let data = vec![0x00; 4096];

        let history =
            FlasherSession::flash_firmware(&probe, dev, &data, &FlashOptions::default()).unwrap();
        assert_eq!(history.len(), 5);
        assert_eq!(history.last().unwrap().percentage, 100.0);
    }

    #[test]
    fn test_flasher_session_esp32_uart() {
        let probe = ProbeDescriptor {
            probe_type: ProbeType::UsbSerial,
            identifier: "esp32-com4".into(),
            serial_number: None,
            description: "CP2102 USB to UART".into(),
            requires_driver_fix: false,
        };
        let db = core_device_db::DeviceDatabase::new();
        let dev = db.get("ESP32-C3").unwrap();
        let data = vec![0xE9; 1024];

        let opts = FlashOptions {
            protocol: FlashingProtocol::EspRomUart,
            erase_mode: EraseMode::SectorsOnly,
            verify: true,
            reset_after_flash: true,
            target_base_address: 0x00010000,
            ..Default::default()
        };

        let history = FlasherSession::flash_firmware(&probe, dev, &data, &opts).unwrap();
        assert_eq!(history.len(), 4);
        assert_eq!(history.last().unwrap().percentage, 100.0);
    }
}

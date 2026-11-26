//! ESP ROM Bootloader protocol encoder/decoder (espflash compatible).
//! Implements SLIP framing, Sync handshake, Flash Begin/Data/End, and chip identification.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const SLIP_END: u8 = 0xC0;
pub const SLIP_ESC: u8 = 0xDB;
pub const SLIP_ESC_END: u8 = 0xDC;
pub const SLIP_ESC_ESC: u8 = 0xDD;

pub const ESP_CMD_FLASH_BEGIN: u8 = 0x02;
pub const ESP_CMD_FLASH_DATA: u8 = 0x03;
pub const ESP_CMD_FLASH_END: u8 = 0x04;
pub const ESP_CMD_MEM_BEGIN: u8 = 0x05;
pub const ESP_CMD_MEM_END: u8 = 0x06;
pub const ESP_CMD_MEM_DATA: u8 = 0x07;
pub const ESP_CMD_SYNC: u8 = 0x08;
pub const ESP_CMD_READ_REG: u8 = 0x0A;
pub const ESP_CMD_SPI_ATTACH: u8 = 0x0D;
pub const ESP_CMD_CHANGE_BAUDRATE: u8 = 0x24;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum EspBootloaderError {
    #[error("SLIP packet framing error: missing delimiter")]
    MissingDelimiter,
    #[error("Invalid SLIP escape sequence: 0x{0:02X}")]
    InvalidEscape(u8),
    #[error("ESP bootloader returned error code: 0x{0:02X}")]
    BootloaderStatus(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EspChipModel {
    Esp32,
    Esp32S2,
    Esp32S3,
    Esp32C3,
    Esp32C6,
    Unknown,
}

impl EspChipModel {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Esp32 => "ESP32 (Dual Xtensa LX6)",
            Self::Esp32S2 => "ESP32-S2 (Single Xtensa LX7)",
            Self::Esp32S3 => "ESP32-S3 (Dual Xtensa LX7 Vector)",
            Self::Esp32C3 => "ESP32-C3 (Single RISC-V RV32IMC)",
            Self::Esp32C6 => "ESP32-C6 (RISC-V with WiFi 6 / Thread)",
            Self::Unknown => "Unknown Espressif Target",
        }
    }
}

pub struct EspUartProtocol;

impl EspUartProtocol {
    /// Encodes a raw payload using SLIP (Serial Line Internet Protocol)
    pub fn encode_slip(payload: &[u8]) -> Vec<u8> {
        let mut encoded = Vec::with_capacity(payload.len() + 8);
        encoded.push(SLIP_END);

        for &b in payload {
            match b {
                SLIP_END => {
                    encoded.push(SLIP_ESC);
                    encoded.push(SLIP_ESC_END);
                }
                SLIP_ESC => {
                    encoded.push(SLIP_ESC);
                    encoded.push(SLIP_ESC_ESC);
                }
                _ => encoded.push(b),
            }
        }

        encoded.push(SLIP_END);
        encoded
    }

    /// Decodes a SLIP-framed packet, removing escaping
    pub fn decode_slip(frame: &[u8]) -> Result<Vec<u8>, EspBootloaderError> {
        if frame.len() < 2 || frame[0] != SLIP_END || frame[frame.len() - 1] != SLIP_END {
            return Err(EspBootloaderError::MissingDelimiter);
        }

        let inner = &frame[1..frame.len() - 1];
        let mut decoded = Vec::with_capacity(inner.len());
        let mut i = 0;

        while i < inner.len() {
            if inner[i] == SLIP_ESC {
                if i + 1 >= inner.len() {
                    return Err(EspBootloaderError::InvalidEscape(0));
                }
                match inner[i + 1] {
                    SLIP_ESC_END => decoded.push(SLIP_END),
                    SLIP_ESC_ESC => decoded.push(SLIP_ESC),
                    other => return Err(EspBootloaderError::InvalidEscape(other)),
                }
                i += 2;
            } else {
                decoded.push(inner[i]);
                i += 1;
            }
        }

        Ok(decoded)
    }

    /// Builds the standard 36-byte ESP SYNC handshake command packet (SLIP-framed)
    pub fn build_sync_packet() -> Vec<u8> {
        let mut raw = Vec::new();
        // Command header: Direction(0x00), Opcode(0x08), Length(0x24 = 36), Checksum(0x00000000)
        raw.push(0x00); // Direction (to chip)
        raw.push(ESP_CMD_SYNC); // Opcode SYNC
        raw.extend_from_slice(&36u16.to_le_bytes()); // Size 36
        raw.extend_from_slice(&0u32.to_le_bytes()); // Checksum

        // Body: 0x07 0x07 0x12 0x20 followed by 32 bytes of 0x55
        raw.extend_from_slice(&[0x07, 0x07, 0x12, 0x20]);
        raw.extend(std::iter::repeat_n(0x55, 32));

        Self::encode_slip(&raw)
    }

    /// Builds a FLASH_BEGIN command packet
    pub fn build_flash_begin(
        total_erase_size: u32,
        num_blocks: u32,
        block_size: u32,
        offset: u32,
    ) -> Vec<u8> {
        let mut raw = Vec::new();
        raw.push(0x00);
        raw.push(ESP_CMD_FLASH_BEGIN);
        raw.extend_from_slice(&16u16.to_le_bytes()); // 16 bytes parameters
        raw.extend_from_slice(&0u32.to_le_bytes()); // Checksum 0

        raw.extend_from_slice(&total_erase_size.to_le_bytes());
        raw.extend_from_slice(&num_blocks.to_le_bytes());
        raw.extend_from_slice(&block_size.to_le_bytes());
        raw.extend_from_slice(&offset.to_le_bytes());

        Self::encode_slip(&raw)
    }

    /// Builds a FLASH_DATA packet containing chunk of binary data
    pub fn build_flash_data(sequence_num: u32, data_chunk: &[u8]) -> Vec<u8> {
        let mut raw = Vec::new();
        let payload_len = 16 + data_chunk.len() as u16;

        raw.push(0x00);
        raw.push(ESP_CMD_FLASH_DATA);
        raw.extend_from_slice(&payload_len.to_le_bytes());

        // Compute XOR checksum of data
        let mut checksum = 0xEFu8;
        for &b in data_chunk {
            checksum ^= b;
        }
        raw.extend_from_slice(&(checksum as u32).to_le_bytes());

        // Header args
        raw.extend_from_slice(&(data_chunk.len() as u32).to_le_bytes());
        raw.extend_from_slice(&sequence_num.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());

        // Data payload
        raw.extend_from_slice(data_chunk);

        Self::encode_slip(&raw)
    }

    /// Builds a FLASH_END packet
    pub fn build_flash_end(reboot_to_app: bool) -> Vec<u8> {
        let mut raw = Vec::new();
        raw.push(0x00);
        raw.push(ESP_CMD_FLASH_END);
        raw.extend_from_slice(&4u16.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());

        let reboot_flag: u32 = if reboot_to_app { 1 } else { 0 };
        raw.extend_from_slice(&reboot_flag.to_le_bytes());

        Self::encode_slip(&raw)
    }

    /// Identifies ESP chip model from chip register / magic value
    pub fn identify_chip_magic(magic: u32) -> EspChipModel {
        match magic {
            0x00F01D83 => EspChipModel::Esp32,
            0x000007C6 => EspChipModel::Esp32S2,
            0x00000009 => EspChipModel::Esp32S3,
            0x692D5300 | 0x00000005 => EspChipModel::Esp32C3,
            0x0000000D => EspChipModel::Esp32C6,
            _ => EspChipModel::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slip_encode_decode_roundtrip() {
        let raw = [0x01, 0xC0, 0x02, 0xDB, 0x03];
        let encoded = EspUartProtocol::encode_slip(&raw);
        assert_eq!(encoded[0], SLIP_END);
        assert_eq!(encoded[encoded.len() - 1], SLIP_END);

        let decoded = EspUartProtocol::decode_slip(&encoded).unwrap();
        assert_eq!(decoded, raw);
    }

    #[test]
    fn test_sync_packet_generation() {
        let pkt = EspUartProtocol::build_sync_packet();
        assert_eq!(pkt[0], SLIP_END);
        let inner = EspUartProtocol::decode_slip(&pkt).unwrap();
        assert_eq!(inner[1], ESP_CMD_SYNC);
        assert_eq!(inner.len(), 8 + 36);
    }

    #[test]
    fn test_identify_esp32_variants() {
        assert_eq!(
            EspUartProtocol::identify_chip_magic(0x00F01D83),
            EspChipModel::Esp32
        );
        assert_eq!(
            EspUartProtocol::identify_chip_magic(0x00000009),
            EspChipModel::Esp32S3
        );
        assert_eq!(
            EspUartProtocol::identify_chip_magic(0x00000005),
            EspChipModel::Esp32C3
        );
    }
}

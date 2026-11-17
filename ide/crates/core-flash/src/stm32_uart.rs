use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BootloaderError {
    #[error("Target did not acknowledge sync byte (0x7F): got 0x{0:02X}")]
    SyncFailed(u8),
    #[error("Command 0x{0:02X} rejected with NACK (0x1F)")]
    Nack(u8),
    #[error("Checksum error during packet transfer")]
    Checksum,
    #[error("Target memory write error at 0x{0:08X}")]
    WriteError(u32),
    #[error("Timeout waiting for bootloader response")]
    Timeout,
    #[error("I/O error: {0}")]
    Io(String),
}

/// Constants for STM32 System Memory Bootloader (AN3155 specification)
pub const STM32_SYNC_BYTE: u8 = 0x7F;
pub const STM32_ACK_BYTE: u8 = 0x79;
pub const STM32_NACK_BYTE: u8 = 0x1F;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum An3155Command {
    Get = 0x00,
    GetVersion = 0x01,
    GetId = 0x02,
    ReadMemory = 0x11,
    Go = 0x21,
    WriteMemory = 0x31,
    Erase = 0x43,
    ExtendedErase = 0x44,
    WriteProtect = 0x63,
    WriteUnprotect = 0x73,
    ReadoutProtect = 0x82,
    ReadoutUnprotect = 0x92,
}

impl An3155Command {
    /// Generates command byte and its bitwise complement for verification
    pub fn to_packet(self) -> [u8; 2] {
        let cmd = self as u8;
        [cmd, cmd ^ 0xFF]
    }
}

pub struct Stm32UartProtocol;

impl Stm32UartProtocol {
    /// Encodes a 32-bit target flash memory address with its XOR checksum byte
    pub fn encode_address(address: u32) -> [u8; 5] {
        let b0 = ((address >> 24) & 0xFF) as u8;
        let b1 = ((address >> 16) & 0xFF) as u8;
        let b2 = ((address >> 8) & 0xFF) as u8;
        let b3 = (address & 0xFF) as u8;
        let checksum = b0 ^ b1 ^ b2 ^ b3;
        [b0, b1, b2, b3, checksum]
    }

    /// Prepares a data chunk packet (maximum 256 bytes per AN3155 block)
    pub fn encode_write_packet(data: &[u8]) -> Result<Vec<u8>, BootloaderError> {
        if data.is_empty() || data.len() > 256 {
            return Err(BootloaderError::Checksum);
        }

        let n = (data.len() - 1) as u8; // N bytes - 1 as defined by protocol
        let mut packet = Vec::with_capacity(data.len() + 2);
        packet.push(n);

        let mut checksum = n;
        for &b in data {
            packet.push(b);
            checksum ^= b;
        }
        packet.push(checksum);

        Ok(packet)
    }

    /// Identifies common STM32 Chip PID returned by the `GetId` (0x02) command
    pub fn chip_pid_to_name(pid: u16) -> &'static str {
        match pid {
            0x0410 => "STM32F103 Medium-Density (Blue Pill)",
            0x0414 => "STM32F103 High-Density",
            0x0413 => "STM32F405 / STM32F407",
            0x0419 => "STM32F427 / STM32F429 / STM32F439",
            0x0423 => "STM32F401xB/C",
            0x0433 => "STM32F401xD/E",
            0x0431 => "STM32F411",
            0x0450 => "STM32H742 / STM32H743 / STM32H753",
            0x0468 => "STM32G431 / STM32G441",
            0x0435 => "STM32L475 / STM32L476 / STM32L486",
            _ => "STM32 Family (Unknown PID)",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_an3155_command_packet() {
        let pkt = An3155Command::GetId.to_packet();
        assert_eq!(pkt[0], 0x02);
        assert_eq!(pkt[1], 0xFD); // 0x02 ^ 0xFF = 0xFD
    }

    #[test]
    fn test_encode_address_checksum() {
        let addr = 0x08000000u32;
        let pkt = Stm32UartProtocol::encode_address(addr);
        assert_eq!(pkt[0], 0x08);
        assert_eq!(pkt[1], 0x00);
        assert_eq!(pkt[2], 0x00);
        assert_eq!(pkt[3], 0x00);
        assert_eq!(pkt[4], 0x08 ^ 0x00 ^ 0x00 ^ 0x00);
    }

    #[test]
    fn test_encode_write_packet() {
        let data = [0xAA, 0xBB, 0xCC, 0xDD];
        let pkt = Stm32UartProtocol::encode_write_packet(&data).unwrap();
        assert_eq!(pkt[0], 3); // 4 bytes - 1 = 3
        assert_eq!(pkt[1..5], data);
        let expected_checksum = 3 ^ 0xAA ^ 0xBB ^ 0xCC ^ 0xDD;
        assert_eq!(pkt[5], expected_checksum);
    }

    #[test]
    fn test_chip_pid_identification() {
        assert_eq!(Stm32UartProtocol::chip_pid_to_name(0x0433), "STM32F401xD/E");
        assert_eq!(Stm32UartProtocol::chip_pid_to_name(0x0410), "STM32F103 Medium-Density (Blue Pill)");
    }
}

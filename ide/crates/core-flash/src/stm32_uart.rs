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
    pub fn to_packet(self) -> [u8; 2] {
        let cmd = self as u8;
        [cmd, cmd ^ 0xFF]
    }
}

/// Serial stream trait for AN3155 communication
pub trait SerialStream: Send + Sync {
    fn write_bytes(&mut self, data: &[u8]) -> Result<(), BootloaderError>;
    fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), BootloaderError>;
    fn set_dtr_rts(&mut self, dtr: bool, rts: bool) -> Result<(), BootloaderError>;
}

impl SerialStream for core_serial::Win32SerialPort {
    fn write_bytes(&mut self, data: &[u8]) -> Result<(), BootloaderError> {
        self.write(data)
            .map_err(|e| BootloaderError::Io(e.to_string()))?;
        Ok(())
    }

    fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), BootloaderError> {
        let mut total_read = 0;
        let mut retries = 50;
        while total_read < buffer.len() && retries > 0 {
            match self.read(&mut buffer[total_read..]) {
                Ok(n) if n > 0 => total_read += n,
                _ => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    retries -= 1;
                }
            }
        }
        if total_read == buffer.len() {
            Ok(())
        } else {
            Err(BootloaderError::Timeout)
        }
    }

    fn set_dtr_rts(&mut self, dtr: bool, rts: bool) -> Result<(), BootloaderError> {
        self.set_dtr(dtr)
            .map_err(|e| BootloaderError::Io(e.to_string()))?;
        self.set_rts(rts)
            .map_err(|e| BootloaderError::Io(e.to_string()))?;
        Ok(())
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

        let n = (data.len() - 1) as u8;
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

/// AN3155 STM32 Serial Bootloader Engine
pub struct An3155Bootloader<S: SerialStream> {
    pub stream: S,
}

impl<S: SerialStream> An3155Bootloader<S> {
    pub fn new(stream: S) -> Self {
        Self { stream }
    }

    pub fn stream_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Hardware BOOT0/NRST sequence to enter bootloader
    pub fn enter_bootloader_hardware(&mut self) -> Result<(), BootloaderError> {
        // Assert BOOT0 (DTR true), assert reset (RTS false)
        self.stream.set_dtr_rts(true, false)?;
        std::thread::sleep(std::time::Duration::from_millis(100));
        // Deassert reset (RTS true), maintain BOOT0 (DTR true)
        self.stream.set_dtr_rts(true, true)?;
        std::thread::sleep(std::time::Duration::from_millis(50));
        Ok(())
    }

    fn check_ack(&mut self, cmd_name: u8) -> Result<(), BootloaderError> {
        let mut byte = [0u8; 1];
        self.stream.read_exact(&mut byte)?;
        if byte[0] == STM32_ACK_BYTE {
            Ok(())
        } else if byte[0] == STM32_NACK_BYTE {
            Err(BootloaderError::Nack(cmd_name))
        } else {
            Err(BootloaderError::SyncFailed(byte[0]))
        }
    }

    /// Autobaud synchronization: sends 0x7F and waits for 0x79 (ACK)
    pub fn sync(&mut self) -> Result<(), BootloaderError> {
        self.stream.write_bytes(&[STM32_SYNC_BYTE])?;
        self.check_ack(STM32_SYNC_BYTE)
    }

    /// GET command: queries bootloader version and supported commands
    pub fn get_commands(&mut self) -> Result<(u8, Vec<u8>), BootloaderError> {
        self.stream.write_bytes(&An3155Command::Get.to_packet())?;
        self.check_ack(An3155Command::Get as u8)?;

        let mut header = [0u8; 2];
        self.stream.read_exact(&mut header)?;
        let n = header[0];
        let version = header[1];

        let mut commands = vec![0u8; n as usize];
        self.stream.read_exact(&mut commands)?;
        self.check_ack(An3155Command::Get as u8)?;

        Ok((version, commands))
    }

    /// GET ID command: reads target chip Product ID (PID)
    pub fn get_chip_id(&mut self) -> Result<u16, BootloaderError> {
        self.stream.write_bytes(&An3155Command::GetId.to_packet())?;
        self.check_ack(An3155Command::GetId as u8)?;

        let mut len_buf = [0u8; 1];
        self.stream.read_exact(&mut len_buf)?;
        let count = (len_buf[0] as usize) + 1;

        let mut pid_bytes = vec![0u8; count];
        self.stream.read_exact(&mut pid_bytes)?;
        self.check_ack(An3155Command::GetId as u8)?;

        if pid_bytes.len() >= 2 {
            let pid = ((pid_bytes[0] as u16) << 8) | (pid_bytes[1] as u16);
            Ok(pid)
        } else {
            Err(BootloaderError::Checksum)
        }
    }

    /// READ MEMORY command: reads 1..=256 bytes from target flash address.
    ///
    /// A 256-byte read needs `N = 255`, so the length is a `u16` on the host
    /// side even though the wire field is a single byte.
    pub fn read_memory(&mut self, address: u32, length: u16) -> Result<Vec<u8>, BootloaderError> {
        if length == 0 || length > 256 {
            return Err(BootloaderError::Checksum);
        }

        self.stream
            .write_bytes(&An3155Command::ReadMemory.to_packet())?;
        self.check_ack(An3155Command::ReadMemory as u8)?;

        let addr_pkt = Stm32UartProtocol::encode_address(address);
        self.stream.write_bytes(&addr_pkt)?;
        self.check_ack(An3155Command::ReadMemory as u8)?;

        let n = (length - 1) as u8;
        self.stream.write_bytes(&[n, n ^ 0xFF])?;
        self.check_ack(An3155Command::ReadMemory as u8)?;

        let mut data = vec![0u8; length as usize];
        self.stream.read_exact(&mut data)?;
        Ok(data)
    }

    /// EXTENDED ERASE command: erases target flash (Global Mass Erase)
    pub fn extended_erase_all(&mut self) -> Result<(), BootloaderError> {
        self.stream
            .write_bytes(&An3155Command::ExtendedErase.to_packet())?;
        self.check_ack(An3155Command::ExtendedErase as u8)?;

        // Special code for global mass erase: 0xFFFF with checksum 0x00
        self.stream.write_bytes(&[0xFF, 0xFF, 0x00])?;
        self.check_ack(An3155Command::ExtendedErase as u8)
    }

    /// ERASE command (0x43): standard global mass erase.
    ///
    /// Bootloaders that do not advertise Extended Erase (0x44) in their GET
    /// reply — notably the STM32F1 system bootloader — use this command
    /// instead. `0xFF` selects a global mass erase.
    pub fn erase_all_standard(&mut self) -> Result<(), BootloaderError> {
        self.stream.write_bytes(&An3155Command::Erase.to_packet())?;
        self.check_ack(An3155Command::Erase as u8)?;

        self.stream.write_bytes(&[0xFF, 0x00])?;
        self.check_ack(An3155Command::Erase as u8)
    }

    /// WRITE MEMORY command: writes up to 256 bytes to target flash address
    pub fn write_memory_chunk(
        &mut self,
        address: u32,
        chunk: &[u8],
    ) -> Result<(), BootloaderError> {
        if chunk.is_empty() {
            return Err(BootloaderError::Checksum);
        }

        // AN3155 requires both the write address and the payload length to be
        // 4-byte aligned. Pad the trailing chunk with 0xFF, the erased-flash
        // value, so the last partial word is written correctly.
        if address & 0x3 != 0 {
            return Err(BootloaderError::WriteError(address));
        }
        let aligned_len = (chunk.len() + 3) & !3;
        if aligned_len > 256 {
            return Err(BootloaderError::Checksum);
        }
        let mut padded = Vec::with_capacity(aligned_len);
        padded.extend_from_slice(chunk);
        padded.resize(aligned_len, 0xFF);

        self.stream
            .write_bytes(&An3155Command::WriteMemory.to_packet())?;
        self.check_ack(An3155Command::WriteMemory as u8)?;

        let addr_pkt = Stm32UartProtocol::encode_address(address);
        self.stream.write_bytes(&addr_pkt)?;
        self.check_ack(An3155Command::WriteMemory as u8)?;

        let data_pkt = Stm32UartProtocol::encode_write_packet(&padded)?;
        self.stream.write_bytes(&data_pkt)?;
        self.check_ack(An3155Command::WriteMemory as u8)
    }

    /// GO command: jumps to application entry address
    pub fn go(&mut self, address: u32) -> Result<(), BootloaderError> {
        self.stream.write_bytes(&An3155Command::Go.to_packet())?;
        self.check_ack(An3155Command::Go as u8)?;

        let addr_pkt = Stm32UartProtocol::encode_address(address);
        self.stream.write_bytes(&addr_pkt)?;
        self.check_ack(An3155Command::Go as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Mock serial stream strictly for unit tests with recorded byte streams
    pub struct MockSerialStream {
        pub written: Vec<u8>,
        pub read_queue: VecDeque<u8>,
        pub dtr: bool,
        pub rts: bool,
    }

    impl MockSerialStream {
        pub fn new() -> Self {
            Self {
                written: Vec::new(),
                read_queue: VecDeque::new(),
                dtr: false,
                rts: false,
            }
        }

        pub fn queue_input(&mut self, bytes: &[u8]) {
            for &b in bytes {
                self.read_queue.push_back(b);
            }
        }
    }

    impl Default for MockSerialStream {
        fn default() -> Self {
            Self::new()
        }
    }

    impl SerialStream for MockSerialStream {
        fn write_bytes(&mut self, data: &[u8]) -> Result<(), BootloaderError> {
            self.written.extend_from_slice(data);
            Ok(())
        }

        fn read_exact(&mut self, buffer: &mut [u8]) -> Result<(), BootloaderError> {
            if self.read_queue.len() < buffer.len() {
                return Err(BootloaderError::Timeout);
            }
            for b in buffer.iter_mut() {
                *b = self.read_queue.pop_front().unwrap();
            }
            Ok(())
        }

        fn set_dtr_rts(&mut self, dtr: bool, rts: bool) -> Result<(), BootloaderError> {
            self.dtr = dtr;
            self.rts = rts;
            Ok(())
        }
    }

    #[test]
    fn test_an3155_command_packet() {
        let pkt = An3155Command::GetId.to_packet();
        assert_eq!(pkt[0], 0x02);
        assert_eq!(pkt[1], 0xFD);
    }

    #[test]
    fn test_encode_address_checksum() {
        let addr = 0x08000000u32;
        let pkt = Stm32UartProtocol::encode_address(addr);
        assert_eq!(pkt[0], 0x08);
        assert_eq!(pkt[1], 0x00);
        assert_eq!(pkt[2], 0x00);
        assert_eq!(pkt[3], 0x00);
        assert_eq!(pkt[4], 0x08);
    }

    #[test]
    fn test_encode_write_packet() {
        let data = [0xAA, 0xBB, 0xCC, 0xDD];
        let pkt = Stm32UartProtocol::encode_write_packet(&data).unwrap();
        assert_eq!(pkt[0], 3);
        assert_eq!(pkt[1..5], data);
        let expected_checksum = 3 ^ 0xAA ^ 0xBB ^ 0xCC ^ 0xDD;
        assert_eq!(pkt[5], expected_checksum);
    }

    #[test]
    fn test_chip_pid_identification() {
        assert_eq!(Stm32UartProtocol::chip_pid_to_name(0x0433), "STM32F401xD/E");
        assert_eq!(
            Stm32UartProtocol::chip_pid_to_name(0x0410),
            "STM32F103 Medium-Density (Blue Pill)"
        );
    }

    #[test]
    fn test_bootloader_sync_and_get_id() {
        let mut mock = MockSerialStream::new();
        // Response to 0x7F sync: ACK (0x79)
        mock.queue_input(&[0x79]);
        // Response to GetId (0x02, 0xFD):
        // 1. ACK (0x79)
        // 2. Count N-1: 1 (2 bytes total)
        // 3. PID: [0x04, 0x33] (STM32F401)
        // 4. ACK (0x79)
        mock.queue_input(&[0x79, 0x01, 0x04, 0x33, 0x79]);

        let mut bl = An3155Bootloader::new(mock);
        bl.sync().expect("sync should succeed");
        let pid = bl.get_chip_id().expect("get_chip_id should succeed");

        assert_eq!(pid, 0x0433);
        assert_eq!(Stm32UartProtocol::chip_pid_to_name(pid), "STM32F401xD/E");

        // Verify sent bytes: sync 0x7F followed by command [0x02, 0xFD]
        assert_eq!(bl.stream.written[0], 0x7F);
        assert_eq!(bl.stream.written[1], 0x02);
        assert_eq!(bl.stream.written[2], 0xFD);
    }

    #[test]
    fn test_bootloader_read_and_write_memory() {
        let mut mock = MockSerialStream::new();
        // Responses for ReadMemory at 0x08000000 (4 bytes):
        // 1. ACK for command
        // 2. ACK for address
        // 3. ACK for length
        // 4. 4 bytes data: [0x00, 0x10, 0x00, 0x20]
        mock.queue_input(&[0x79, 0x79, 0x79, 0x00, 0x10, 0x00, 0x20]);

        // Responses for WriteMemory:
        // 1. ACK for command
        // 2. ACK for address
        // 3. ACK for data packet
        mock.queue_input(&[0x79, 0x79, 0x79]);

        let mut bl = An3155Bootloader::new(mock);
        let data = bl.read_memory(0x08000000, 4).expect("read memory");
        assert_eq!(data, vec![0x00, 0x10, 0x00, 0x20]);

        bl.write_memory_chunk(0x08000000, &[0xDE, 0xAD, 0xBE, 0xEF])
            .expect("write memory");
    }

    #[test]
    fn test_get_commands_parses_n_plus_one_payload() {
        let mut mock = MockSerialStream::new();
        // ACK, then N=3, version=0x22, three command bytes, final ACK.
        mock.queue_input(&[0x79, 0x03, 0x22, 0x00, 0x01, 0x02, 0x79]);

        let mut bl = An3155Bootloader::new(mock);
        let (version, commands) = bl.get_commands().expect("GET should succeed");

        assert_eq!(version, 0x22);
        assert_eq!(commands, vec![0x00, 0x01, 0x02]);
        assert_eq!(bl.stream.written, vec![0x00, 0xFF]);
    }

    #[test]
    fn test_write_memory_pads_to_four_bytes() {
        let mut mock = MockSerialStream::new();
        // ACK for command, ACK for address, ACK for data.
        mock.queue_input(&[0x79, 0x79, 0x79]);

        let mut bl = An3155Bootloader::new(mock);
        bl.write_memory_chunk(0x08000000, &[0xAA, 0xBB, 0xCC, 0xDD, 0xEE])
            .expect("write memory");

        // Written bytes: [0x31,0xCE] + 5-byte address + [N, 8 data bytes, checksum].
        let written = &bl.stream.written;
        let data_pkt = &written[7..];
        assert_eq!(data_pkt[0], 7, "N must be aligned_len - 1 for 8 bytes");
        assert_eq!(
            &data_pkt[1..9],
            &[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF, 0xFF, 0xFF]
        );
        let expected_checksum = 7u8 ^ 0xAA ^ 0xBB ^ 0xCC ^ 0xDD ^ 0xEE ^ 0xFF ^ 0xFF ^ 0xFF;
        assert_eq!(data_pkt[9], expected_checksum);
    }

    #[test]
    fn test_write_memory_rejects_unaligned_address() {
        let mock = MockSerialStream::new();
        let mut bl = An3155Bootloader::new(mock);
        assert!(bl
            .write_memory_chunk(0x08000001, &[0xAA, 0xBB, 0xCC, 0xDD])
            .is_err());
        assert!(bl.stream.written.is_empty());
    }

    #[test]
    fn test_standard_mass_erase_packet() {
        let mut mock = MockSerialStream::new();
        mock.queue_input(&[0x79, 0x79]);

        let mut bl = An3155Bootloader::new(mock);
        bl.erase_all_standard().expect("standard erase");

        assert_eq!(bl.stream.written, vec![0x43, 0xBC, 0xFF, 0x00]);
    }
}

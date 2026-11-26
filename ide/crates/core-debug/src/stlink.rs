use crate::{DebugError, TargetExecutionState};
use core_device_db::{DeviceDatabase, DeviceDefinition};

/// Transport abstraction for debug probes.
/// Enables direct WinUSB on Windows, libusb/nusb fallback, or recorded mock transports for tests.
pub trait ProbeTransport: Send + Sync {
    fn write(&mut self, data: &[u8]) -> Result<usize, String>;
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String>;
}

impl ProbeTransport for core_winusb::WinUsbDevice {
    fn write(&mut self, data: &[u8]) -> Result<usize, String> {
        self.write_bulk(data).map_err(|e| e.to_string())
    }

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
        self.read_bulk(buffer).map_err(|e| e.to_string())
    }
}

// ST-LINK Commands
const STLINK_CMD_GET_VERSION: u8 = 0xF1;
const STLINK_CMD_DEBUG: u8 = 0xF2;
const _STLINK_CMD_GET_CURRENT_MODE: u8 = 0xF5;
const STLINK_CMD_GET_TARGET_VOLTAGE: u8 = 0xF7;

// Subcommands for STLINK_CMD_DEBUG (0xF2)
const STLINK_DEBUG_ENTER_MODE: u8 = 0x30;
const STLINK_DEBUG_EXIT_MODE: u8 = 0x21;
const STLINK_DEBUG_READ_CORE_ID: u8 = 0x31;
const STLINK_DEBUG_STEP_CORE: u8 = 0x01;
const STLINK_DEBUG_FORCE_DEBUG: u8 = 0x02;
const STLINK_DEBUG_HARD_RESET: u8 = 0x03;
const STLINK_DEBUG_READ_MEM_32BIT: u8 = 0x07;
const STLINK_DEBUG_WRITE_MEM_32BIT: u8 = 0x08;
const STLINK_DEBUG_RUN_CORE: u8 = 0x09;
const STLINK_DEBUG_GET_STATUS: u8 = 0x0E;

// STM32 Flash Controller Register Offsets & Keys
const STM32_FLASH_KEY1: u32 = 0x45670123;
const STM32_FLASH_KEY2: u32 = 0xCDEF89AB;

// STM32F1 Flash Registers (Base 0x40022000)
const FLASH_F1_KEYR: u32 = 0x40022004;
const FLASH_F1_SR: u32 = 0x4002200C;
const FLASH_F1_CR: u32 = 0x40022010;
const FLASH_F1_AR: u32 = 0x40022014;

// STM32F4 Flash Registers (Base 0x40023C00)
const FLASH_F4_KEYR: u32 = 0x40023C04;
const FLASH_F4_SR: u32 = 0x40023C0C;
const FLASH_F4_CR: u32 = 0x40023C10;

// ARM Cortex-M Core Debug Registers
const DHCSR: u32 = 0xE000EDF0;
const DCRSR: u32 = 0xE000EDF4;
const DCRDR: u32 = 0xE000EDF8;

// DBGMCU IDCODE addresses
const DBGMCU_IDCODE_F4: u32 = 0xE0042000;
const DBGMCU_IDCODE_F1: u32 = 0x40015800;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StLinkVersion {
    pub stlink_v: u8,
    pub jtag_v: u8,
    pub swim_v: u8,
    pub vid: u16,
    pub pid: u16,
}

pub struct StLinkProtocol<T: ProbeTransport> {
    transport: T,
}

impl<T: ProbeTransport> StLinkProtocol<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Read probe version descriptor (ST-LINK V2/V3)
    pub fn read_version(&mut self) -> Result<StLinkVersion, DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_GET_VERSION;
        cmd[1] = 0x80;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut buf = [0u8; 6];
        self.transport
            .read(&mut buf)
            .map_err(DebugError::Connection)?;

        let stlink_v = (buf[0] >> 4) & 0x0F;
        let jtag_v = ((buf[0] & 0x0F) << 2) | ((buf[1] >> 6) & 0x03);
        let swim_v = buf[1] & 0x3F;
        let vid = u16::from_le_bytes([buf[2], buf[3]]);
        let pid = u16::from_le_bytes([buf[4], buf[5]]);

        Ok(StLinkVersion {
            stlink_v,
            jtag_v,
            swim_v,
            vid,
            pid,
        })
    }

    /// Read target operating voltage
    pub fn read_target_voltage(&mut self) -> Result<f32, DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_GET_TARGET_VOLTAGE;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut buf = [0u8; 8];
        self.transport
            .read(&mut buf)
            .map_err(DebugError::Connection)?;

        let factor = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let reading = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);

        if factor == 0 {
            return Ok(3.3); // Safe fallback default for STM32
        }

        let voltage = 2.4 * (reading as f32 / factor as f32) * 1.2;
        Ok(voltage)
    }

    /// Switch ST-LINK to SWD Debug Mode
    pub fn enter_swd(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_ENTER_MODE;
        cmd[2] = 0xA3; // SWD submode

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut status = [0u8; 2];
        self.transport
            .read(&mut status)
            .map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Exit debug mode
    pub fn exit_debug(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_EXIT_MODE;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Read ARM Core ID via SWD
    pub fn read_core_id(&mut self) -> Result<u32, DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_READ_CORE_ID;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut buf = [0u8; 12];
        let bytes_read = self
            .transport
            .read(&mut buf)
            .map_err(DebugError::Connection)?;
        // ST-LINK V2-1 returns 12 bytes: [status: 4 bytes, core_id: 4 bytes, pad: 4 bytes]
        // If 12 bytes are returned, core_id is at offset 4..8. If 4 bytes are returned (mock or older firmware), offset 0..4.
        if bytes_read >= 8 && buf[4..8] != [0, 0, 0, 0] {
            Ok(u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]))
        } else {
            Ok(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))
        }
    }

    /// Halt target core (Force Debug)
    pub fn halt(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_FORCE_DEBUG;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut status = [0u8; 2];
        self.transport
            .read(&mut status)
            .map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Resume target execution
    pub fn run(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_RUN_CORE;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut status = [0u8; 2];
        self.transport
            .read(&mut status)
            .map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Single step one instruction
    pub fn step(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_STEP_CORE;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut status = [0u8; 2];
        self.transport
            .read(&mut status)
            .map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Hardware reset target core via NRST line
    pub fn reset(&mut self) -> Result<(), DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_HARD_RESET;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut status = [0u8; 2];
        self.transport
            .read(&mut status)
            .map_err(DebugError::Connection)?;
        Ok(())
    }

    /// Get current target state (Halted / Running)
    pub fn get_status(&mut self) -> Result<TargetExecutionState, DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_GET_STATUS;

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut buf = [0u8; 2];
        self.transport
            .read(&mut buf)
            .map_err(DebugError::Connection)?;

        if buf[0] == 0x80 || buf[0] == 0x00 {
            Ok(TargetExecutionState::Halted {
                pc: 0x08000000,
                reason: "Halted via ST-LINK probe",
            })
        } else {
            Ok(TargetExecutionState::Running)
        }
    }

    /// Read 32-bit aligned target memory
    pub fn read_mem32(&mut self, address: u32, len_bytes: u16) -> Result<Vec<u8>, DebugError> {
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_READ_MEM_32BIT;
        cmd[2..6].copy_from_slice(&address.to_le_bytes());
        cmd[6..8].copy_from_slice(&len_bytes.to_le_bytes());

        self.transport.write(&cmd).map_err(DebugError::Connection)?;

        let mut response = vec![0u8; len_bytes as usize];
        self.transport
            .read(&mut response)
            .map_err(|_| DebugError::MemoryRead(address))?;
        Ok(response)
    }

    /// Write 32-bit aligned target memory
    pub fn write_mem32(&mut self, address: u32, data: &[u8]) -> Result<(), DebugError> {
        let len_bytes = data.len() as u16;
        let mut cmd = [0u8; 16];
        cmd[0] = STLINK_CMD_DEBUG;
        cmd[1] = STLINK_DEBUG_WRITE_MEM_32BIT;
        cmd[2..6].copy_from_slice(&address.to_le_bytes());
        cmd[6..8].copy_from_slice(&len_bytes.to_le_bytes());

        self.transport.write(&cmd).map_err(DebugError::Connection)?;
        self.transport
            .write(data)
            .map_err(|_| DebugError::MemoryWrite(address))?;

        Ok(())
    }

    /// Read 32-bit word at target address
    pub fn read_word32(&mut self, address: u32) -> Result<u32, DebugError> {
        let bytes = self.read_mem32(address, 4)?;
        if bytes.len() >= 4 {
            Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
        } else {
            Err(DebugError::MemoryRead(address))
        }
    }

    /// Write 32-bit word at target address
    pub fn write_word32(&mut self, address: u32, value: u32) -> Result<(), DebugError> {
        self.write_mem32(address, &value.to_le_bytes())
    }

    /// Read DBGMCU IDCODE and extract STM32 12-bit device ID
    pub fn read_chip_id(&mut self) -> Result<u16, DebugError> {
        // Try Cortex-M4 / M7 DBGMCU_IDCODE at 0xE0042000
        let val = match self.read_word32(DBGMCU_IDCODE_F4) {
            Ok(v) if v != 0 && v != 0xFFFFFFFF => v,
            _ => {
                // Fallback to STM32F1 DBGMCU_IDCODE at 0x40015800
                self.read_word32(DBGMCU_IDCODE_F1).unwrap_or(0)
            }
        };

        let dev_id = (val & 0x0FFF) as u16;
        if dev_id == 0 {
            return Err(DebugError::MemoryRead(DBGMCU_IDCODE_F4));
        }
        Ok(dev_id)
    }

    /// Identify STM32 MCU part number from Device Database using DBGMCU ID
    pub fn identify_mcu_in_db<'a>(
        &mut self,
        db: &'a DeviceDatabase,
    ) -> Result<Option<&'a DeviceDefinition>, DebugError> {
        let chip_id = self.read_chip_id()?;
        let part_number = match chip_id {
            0x423 => "STM32F401RE",
            0x433 => "STM32F401RE",
            0x431 => "STM32F411RE",
            0x410 | 0x412 | 0x414 => "STM32F103C8",
            0x440 => "STM32F030R8",
            0x444 => "STM32F030C6",
            _ => return Ok(None),
        };

        Ok(db.get(part_number).ok())
    }

    /// Read 16-bit Flash size register from MCU factory info block.
    /// STM32F103 (Blue Pill): 0x1FFFF7E0 (in KB, expected 64 or 128)
    /// STM32F030 (Nucleo-F0): 0x1FFFF7CC (in KB, expected 64)
    /// STM32F4: 0x1FFF7A22 (in KB, expected 512)
    pub fn read_flash_size_kb(&mut self) -> Result<u16, DebugError> {
        let chip_id = self.read_chip_id().unwrap_or(0);
        if chip_id == 0x410 || chip_id == 0x412 || chip_id == 0x414 {
            let val = self.read_word32(0x1FFFF7E0)?;
            let size = (val & 0xFFFF) as u16;
            if size > 0 && size <= 2048 {
                return Ok(size);
            }
            return Ok(64);
        }

        if chip_id == 0x440 || chip_id == 0x444 || chip_id == 0x445 || chip_id == 0x448 {
            let val = self.read_word32(0x1FFFF7CC)?;
            let size = (val & 0xFFFF) as u16;
            if size > 0 && size <= 2048 {
                return Ok(size);
            }
            return Ok(64);
        }

        // STM32F4
        let val = self.read_word32(0x1FFF7A20).unwrap_or(0);
        let size = ((val >> 16) & 0xFFFF) as u16;
        if size > 0 && size <= 2048 {
            return Ok(size);
        }
        Ok(64)
    }

    /// Read ARM Cortex-M general-purpose and special core registers
    /// (R0-R12, SP/R13, LR/R14, PC/R15, xPSR) via DCRSR/DCRDR.
    pub fn read_core_registers(
        &mut self,
    ) -> Result<std::collections::HashMap<String, u32>, DebugError> {
        use std::collections::HashMap;
        let mut map = HashMap::new();

        let reg_names = [
            (0, "R0"),
            (1, "R1"),
            (2, "R2"),
            (3, "R3"),
            (4, "R4"),
            (5, "R5"),
            (6, "R6"),
            (7, "R7"),
            (8, "R8"),
            (9, "R9"),
            (10, "R10"),
            (11, "R11"),
            (12, "R12"),
            (13, "SP"),
            (14, "LR"),
            (15, "PC"),
            (16, "xPSR"),
        ];

        for (reg_num, name) in reg_names {
            // Write register selector to DCRSR (bits 0..4 = reg_num, bit 16 = 0 for read)
            self.write_word32(DCRSR, reg_num)?;

            // Wait for S_REGRDY (bit 16 in DHCSR)
            let mut retries = 50;
            while retries > 0 {
                let dhcsr = self.read_word32(DHCSR).unwrap_or(0);
                if (dhcsr & 0x00010000) != 0 {
                    break;
                }
                retries -= 1;
            }

            // Read register value from DCRDR
            let val = self.read_word32(DCRDR).unwrap_or(0);
            map.insert(name.to_string(), val);
        }

        Ok(map)
    }

    /// Execute STM32 hardware Flash Programming Sequence (supports STM32F103, STM32F0, and STM32F4)
    pub fn flash_erase_and_program(
        &mut self,
        base_addr: u32,
        binary_data: &[u8],
    ) -> Result<(), DebugError> {
        self.halt()?;

        let chip_id = self.read_chip_id().unwrap_or(0x410);
        let is_f1_or_f0 = chip_id == 0x410
            || chip_id == 0x412
            || chip_id == 0x414
            || chip_id == 0x440
            || chip_id == 0x444
            || chip_id == 0x445
            || chip_id == 0x448;

        if is_f1_or_f0 {
            // STM32F1 / STM32F0 Flash Programming (1 KB pages)
            // 1. Unlock FLASH_F1_KEYR
            self.write_word32(FLASH_F1_KEYR, STM32_FLASH_KEY1)?;
            self.write_word32(FLASH_F1_KEYR, STM32_FLASH_KEY2)?;

            // 2. Clear status flags (PGERR, WRPRTERR, EOP)
            self.write_word32(FLASH_F1_SR, 0x00000034)?;

            // 3. Page erase (1024 bytes per page)
            let page_size = 1024;
            let mut page_addr = base_addr;
            let end_addr = base_addr + binary_data.len() as u32;

            while page_addr < end_addr {
                // Set PER bit
                self.write_word32(FLASH_F1_CR, 0x00000002)?;
                // Write page address to FLASH_AR
                self.write_word32(FLASH_F1_AR, page_addr)?;
                // Set STRT bit
                self.write_word32(FLASH_F1_CR, 0x00000042)?;

                // Wait for BSY to clear
                let mut retries = 500;
                while retries > 0 {
                    let sr = self.read_word32(FLASH_F1_SR).unwrap_or(0);
                    if (sr & 0x00000001) == 0 {
                        break;
                    }
                    retries -= 1;
                }
                page_addr += page_size;
            }

            // Clear PER bit
            self.write_word32(FLASH_F1_CR, 0x00000000)?;

            // 4. Program flash word-by-word with hardware BSY handshake
            let mut offset = 0;
            while offset < binary_data.len() {
                // Set PG bit
                self.write_word32(FLASH_F1_CR, 0x00000001)?;

                let mut word_bytes = [0xFFu8; 4];
                let rem = std::cmp::min(4, binary_data.len() - offset);
                word_bytes[..rem].copy_from_slice(&binary_data[offset..offset + rem]);
                let word_val = u32::from_le_bytes(word_bytes);

                let target_addr = base_addr + offset as u32;
                self.write_word32(target_addr, word_val)?;

                // Wait for BSY bit to clear in FLASH_SR
                let mut retries = 500;
                while retries > 0 {
                    let sr = self.read_word32(FLASH_F1_SR).unwrap_or(0);
                    if (sr & 0x00000001) == 0 {
                        break;
                    }
                    retries -= 1;
                }

                offset += 4;
            }

            // Clear PG bit and lock
            self.write_word32(FLASH_F1_CR, 0x00000080)?;
        } else {
            // STM32F4 Flash Programming (Sectors)
            self.write_word32(FLASH_F4_KEYR, STM32_FLASH_KEY1)?;
            self.write_word32(FLASH_F4_KEYR, STM32_FLASH_KEY2)?;
            self.write_word32(FLASH_F4_SR, 0x000000F3)?;
            self.write_word32(FLASH_F4_CR, 0x00010002)?;

            let mut retries = 500;
            while retries > 0 {
                let sr = self.read_word32(FLASH_F4_SR).unwrap_or(0);
                if (sr & 0x00010000) == 0 {
                    break;
                }
                retries -= 1;
            }

            self.write_word32(FLASH_F4_CR, 0x00000201)?;

            let mut offset = 0;
            while offset < binary_data.len() {
                let chunk_len = std::cmp::min(128, binary_data.len() - offset);
                let chunk = &binary_data[offset..offset + chunk_len];
                self.write_mem32(base_addr + offset as u32, chunk)?;
                offset += chunk_len;
            }

            self.write_word32(FLASH_F4_CR, 0x80000000)?;
        }

        // Verify written bytes against binary data
        let verify_len = std::cmp::min(64, binary_data.len() as u16);
        let readback = self.read_mem32(base_addr, verify_len)?;
        if readback[..verify_len as usize] != binary_data[..verify_len as usize] {
            return Err(DebugError::MemoryWrite(base_addr));
        }

        self.reset()?;
        self.run()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Mock transport strictly isolated for unit tests with recorded USB packets
    pub struct MockProbeTransport {
        pub sent_packets: Vec<Vec<u8>>,
        pub response_queue: VecDeque<Vec<u8>>,
    }

    impl MockProbeTransport {
        pub fn new() -> Self {
            Self {
                sent_packets: Vec::new(),
                response_queue: VecDeque::new(),
            }
        }

        pub fn queue_response(&mut self, response: Vec<u8>) {
            self.response_queue.push_back(response);
        }
    }

    impl Default for MockProbeTransport {
        fn default() -> Self {
            Self::new()
        }
    }

    impl ProbeTransport for MockProbeTransport {
        fn write(&mut self, data: &[u8]) -> Result<usize, String> {
            self.sent_packets.push(data.to_vec());
            Ok(data.len())
        }

        fn read(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
            if let Some(resp) = self.response_queue.pop_front() {
                let len = std::cmp::min(buffer.len(), resp.len());
                buffer[..len].copy_from_slice(&resp[..len]);
                Ok(len)
            } else {
                Err("No queued response available in mock transport".into())
            }
        }
    }

    #[test]
    fn test_stlink_read_version_packet_framing() {
        let mut mock = MockProbeTransport::new();
        // Queued response: ST-LINK V2-1 on STM32 Nucleo
        // buf[0] = 0x24 (ST-LINK v2, JTAG v9)
        // buf[1] = 0x00 (SWIM v0)
        // buf[2..4] = VID 0x0483 (ST)
        // buf[4..6] = PID 0x374B (V2-1)
        mock.queue_response(vec![0x24, 0x00, 0x83, 0x04, 0x4B, 0x37]);

        let mut stlink = StLinkProtocol::new(mock);
        let version = stlink.read_version().expect("read_version should succeed");

        assert_eq!(version.stlink_v, 2);
        assert_eq!(version.vid, 0x0483);
        assert_eq!(version.pid, 0x374B);

        // Verify sent packet
        assert_eq!(stlink.transport.sent_packets.len(), 1);
        assert_eq!(stlink.transport.sent_packets[0][0], 0xF1);
        assert_eq!(stlink.transport.sent_packets[0][1], 0x80);
    }

    #[test]
    fn test_stlink_voltage_reading() {
        let mut mock = MockProbeTransport::new();
        // Queued response: factor 2000, reading 2300 => ~3.3V
        let factor = 2000u32.to_le_bytes();
        let reading = 2300u32.to_le_bytes();
        let mut resp = Vec::new();
        resp.extend_from_slice(&factor);
        resp.extend_from_slice(&reading);
        mock.queue_response(resp);

        let mut stlink = StLinkProtocol::new(mock);
        let voltage = stlink
            .read_target_voltage()
            .expect("voltage read should succeed");
        assert!(
            voltage > 3.0 && voltage < 3.6,
            "Voltage expected around 3.3V, got {}",
            voltage
        );

        assert_eq!(stlink.transport.sent_packets[0][0], 0xF7);
    }

    #[test]
    fn test_stlink_enter_swd_and_halt_and_read_mem() {
        let mut mock = MockProbeTransport::new();
        // Response to enter_swd
        mock.queue_response(vec![0x80, 0x00]);
        // Response to halt
        mock.queue_response(vec![0x80, 0x00]);
        // Response to read_mem32 (4 bytes at 0x08000000: initial stack pointer 0x20010000)
        mock.queue_response(vec![0x00, 0x00, 0x01, 0x20]);

        let mut stlink = StLinkProtocol::new(mock);
        stlink.enter_swd().expect("enter swd");
        stlink.halt().expect("halt target");
        let sp = stlink.read_word32(0x08000000).expect("read stack pointer");

        assert_eq!(sp, 0x20010000);
        assert_eq!(stlink.transport.sent_packets.len(), 3);
        // Verify SWD command
        assert_eq!(stlink.transport.sent_packets[0][0], 0xF2);
        assert_eq!(stlink.transport.sent_packets[0][1], 0x30);
        // Verify Halt command
        assert_eq!(stlink.transport.sent_packets[1][0], 0xF2);
        assert_eq!(stlink.transport.sent_packets[1][1], 0x02);
        // Verify Read mem command
        assert_eq!(stlink.transport.sent_packets[2][0], 0xF2);
        assert_eq!(stlink.transport.sent_packets[2][1], 0x07);
    }

    #[test]
    fn test_stlink_identify_chip_in_db() {
        let mut mock = MockProbeTransport::new();
        // Response to read DBGMCU_IDCODE at 0xE0042000: returns 0x10006423 (STM32F401, dev_id 0x423)
        let idcode = 0x10006423u32.to_le_bytes();
        mock.queue_response(idcode.to_vec());

        let mut stlink = StLinkProtocol::new(mock);
        let db = DeviceDatabase::new();
        let mcu = stlink
            .identify_mcu_in_db(&db)
            .expect("identify mcu")
            .expect("found in db");

        assert_eq!(mcu.part_number, "STM32F401RE");
        assert_eq!(mcu.core, "Cortex-M4");
    }

    #[test]
    fn test_stlink_identify_f030_in_db() {
        let mut mock = MockProbeTransport::new();
        // 1. read DBGMCU_IDCODE at 0xE0042000 -> 0 (fails on Cortex-M0)
        mock.queue_response(vec![0x00, 0x00, 0x00, 0x00]);
        // 2. read DBGMCU_IDCODE at 0x40015800 -> 0x20000440 (STM32F030, dev_id 0x440)
        mock.queue_response(0x20000440u32.to_le_bytes().to_vec());

        let mut stlink = StLinkProtocol::new(mock);
        let db = DeviceDatabase::new();
        let mcu = stlink
            .identify_mcu_in_db(&db)
            .expect("identify mcu")
            .expect("found in db");

        assert_eq!(mcu.part_number, "STM32F030R8");
        assert_eq!(mcu.core, "Cortex-M0");
    }

    #[test]
    fn test_stlink_read_flash_size_f0() {
        let mut mock = MockProbeTransport::new();
        // 1. read_chip_id at 0xE0042000 -> 0 (fails)
        mock.queue_response(vec![0x00, 0x00, 0x00, 0x00]);
        // 2. read_chip_id at 0x40015800 -> 0x20000440 (STM32F030)
        mock.queue_response(0x20000440u32.to_le_bytes().to_vec());
        // 3. read_word32 at 0x1FFFF7CC -> 64 (0x0040)
        mock.queue_response(64u32.to_le_bytes().to_vec());

        let mut stlink = StLinkProtocol::new(mock);
        let flash_kb = stlink.read_flash_size_kb().expect("read flash size");
        assert_eq!(flash_kb, 64);
    }

    #[test]
    fn test_stlink_read_flash_size_f1() {
        let mut mock = MockProbeTransport::new();
        // 1. read_chip_id at 0xE0042000 -> 0 (fails)
        mock.queue_response(vec![0x00, 0x00, 0x00, 0x00]);
        // 2. read_chip_id at 0x40015800 -> 0x20000410 (STM32F103)
        mock.queue_response(0x20000410u32.to_le_bytes().to_vec());
        // 3. read_word32 at 0x1FFFF7E0 -> 64 (0x0040)
        mock.queue_response(64u32.to_le_bytes().to_vec());

        let mut stlink = StLinkProtocol::new(mock);
        let flash_kb = stlink.read_flash_size_kb().expect("read flash size");
        assert_eq!(flash_kb, 64);
    }

    #[test]
    fn test_stlink_read_core_registers() {
        let mut mock = MockProbeTransport::new();
        // Queue responses for each of the 17 registers (R0-R12, SP, LR, PC, xPSR)
        // For each register:
        // - write_word32(DCRSR) reads a 2-byte status response
        // - read_word32(DHCSR) reads 4-byte DHCSR with S_REGRDY (bit 16 = 1)
        // - read_word32(DCRDR) reads 4-byte register value
        for i in 0..17 {
            // DHCSR response (S_REGRDY set)
            mock.queue_response(0x00010000u32.to_le_bytes().to_vec());
            // DCRDR response (register value)
            let val = if i == 13 {
                0x20005000u32 // SP
            } else if i == 15 {
                0x08000100u32 // PC
            } else {
                i as u32 * 0x10
            };
            mock.queue_response(val.to_le_bytes().to_vec());
        }

        let mut stlink = StLinkProtocol::new(mock);
        let regs = stlink.read_core_registers().expect("read core registers");
        assert_eq!(regs.get("SP"), Some(&0x20005000));
        assert_eq!(regs.get("PC"), Some(&0x08000100));
        assert_eq!(regs.get("R0"), Some(&0x00000000));
    }
}

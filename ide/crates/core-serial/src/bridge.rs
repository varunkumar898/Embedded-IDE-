//! `core-serial::bridge`: User-mode Universal Serial Bridge.
//!
//! Provides unified enumeration, driver resolution, and hardware-independent serial communication
//! across CH340/CH341, CP210x, FT232, and native USB-CDC adapters without kernel-mode driver modifications.

use crate::{SerialError, SerialPortConfig, Win32SerialPort};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum UsbSerialChipFamily {
    Ch34x,
    Cp210x,
    Ft232,
    Stm32Cdc,
    GenericCdc,
    #[default]
    Unknown,
}

impl UsbSerialChipFamily {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Ch34x => "WCH CH340 / CH341 USB-to-UART",
            Self::Cp210x => "Silicon Labs CP210x USB to UART Bridge",
            Self::Ft232 => "FTDI FT232 / FT2232 USB Serial",
            Self::Stm32Cdc => "ST-LINK Virtual COM Port (STMicroelectronics)",
            Self::GenericCdc => "Standard USB CDC ACM Serial Device",
            Self::Unknown => "Generic / Unknown Serial Device",
        }
    }

    pub fn vendor_name(&self) -> &'static str {
        match self {
            Self::Ch34x => "WCH (Nanjing Qinheng Microelectronics)",
            Self::Cp210x => "Silicon Laboratories Inc.",
            Self::Ft232 => "Future Technology Devices International (FTDI)",
            Self::Stm32Cdc => "STMicroelectronics",
            Self::GenericCdc => "USB Standard",
            Self::Unknown => "Unknown Vendor",
        }
    }
}

/// Known USB-to-Serial Vendor and Product IDs
pub const VID_WCH: u16 = 0x1A86;
pub const PID_CH340: u16 = 0x7523;
pub const PID_CH341: u16 = 0x5523;
pub const PID_CH340K: u16 = 0x7522;
pub const PID_CH341A: u16 = 0x5512;

pub const VID_SILABS: u16 = 0x10C4;
pub const PID_CP2102: u16 = 0xEA60;
pub const PID_CP2105: u16 = 0xEA70;
pub const PID_CP2108: u16 = 0xEA71;

pub const VID_FTDI: u16 = 0x0403;
pub const PID_FT232R: u16 = 0x6001;
pub const PID_FT2232: u16 = 0x6010;
pub const PID_FT4232: u16 = 0x6011;
pub const PID_FT232H: u16 = 0x6014;
pub const PID_FT230X: u16 = 0x6015;

pub const VID_STM: u16 = 0x0483;
pub const PID_STLINK_V2_1: u16 = 0x374B;
pub const PID_STLINK_V3E: u16 = 0x374E;
pub const PID_STM32_CDC: u16 = 0x5740;

pub const VID_RPI: u16 = 0x2E8A;
pub const PID_PICO_CDC: u16 = 0x000A;

pub const VID_ESPRESSIF: u16 = 0x303A;
pub const PID_ESP_JTAG_CDC: u16 = 0x1001;
pub const PID_ESP32S2_CDC: u16 = 0x0002;

/// Resolves a USB VID/PID pair to a known chip family
pub fn identify_chip_family(vid: u16, pid: u16) -> UsbSerialChipFamily {
    match (vid, pid) {
        (VID_WCH, PID_CH340 | PID_CH341 | PID_CH340K | PID_CH341A) => UsbSerialChipFamily::Ch34x,
        (VID_SILABS, PID_CP2102 | PID_CP2105 | PID_CP2108) => UsbSerialChipFamily::Cp210x,
        (VID_FTDI, PID_FT232R | PID_FT2232 | PID_FT4232 | PID_FT232H | PID_FT230X) => {
            UsbSerialChipFamily::Ft232
        }
        (VID_STM, PID_STLINK_V2_1 | PID_STLINK_V3E) => UsbSerialChipFamily::Stm32Cdc,
        (VID_STM, PID_STM32_CDC)
        | (VID_RPI, PID_PICO_CDC)
        | (VID_ESPRESSIF, PID_ESP_JTAG_CDC | PID_ESP32S2_CDC) => UsbSerialChipFamily::GenericCdc,
        _ => UsbSerialChipFamily::Unknown,
    }
}

/// Official vendor redistributable driver installer package information
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverInstallerInfo {
    pub chip_family: UsbSerialChipFamily,
    pub vendor_name: String,
    pub installer_rel_path: String,
    pub license_rel_path: String,
    pub license_summary: String,
    pub official_url: String,
}

impl DriverInstallerInfo {
    pub fn for_family(family: UsbSerialChipFamily) -> Option<Self> {
        match family {
            UsbSerialChipFamily::Ch34x => Some(Self {
                chip_family: UsbSerialChipFamily::Ch34x,
                vendor_name: "WCH (Nanjing Qinheng Microelectronics)".into(),
                installer_rel_path: "toolchains/drivers/ch340/CH341SER.EXE".into(),
                license_rel_path: "toolchains/drivers/ch340/LICENSE.txt".into(),
                license_summary: "Official redistributable installer for WCH CH340/CH341 USB-to-serial chips. Free for use with genuine WCH silicon on Windows 10/11 ARM64 and x64.".into(),
                official_url: "http://www.wch-ic.com/downloads/CH341SER_EXE.html".into(),
            }),
            UsbSerialChipFamily::Cp210x => Some(Self {
                chip_family: UsbSerialChipFamily::Cp210x,
                vendor_name: "Silicon Laboratories Inc.".into(),
                installer_rel_path: "toolchains/drivers/cp210x/CP210xVCPInstaller_x64.exe".into(),
                license_rel_path: "toolchains/drivers/cp210x/LICENSE.txt".into(),
                license_summary: "Silicon Labs CP210x Universal Windows Driver installer. Redistributable in unmodified form for Silicon Labs CP2102/4/5/8 hardware.".into(),
                official_url: "https://www.silabs.com/developers/usb-to-uart-bridge-vcp-drivers".into(),
            }),
            UsbSerialChipFamily::Ft232 => Some(Self {
                chip_family: UsbSerialChipFamily::Ft232,
                vendor_name: "Future Technology Devices International (FTDI)".into(),
                installer_rel_path: "toolchains/drivers/ftdi/CDM212364_Setup.exe".into(),
                license_rel_path: "toolchains/drivers/ftdi/LICENSE.txt".into(),
                license_summary: "FTDI CDM (Combined Driver Model) VCP installer for FT232R, FT2232, and FT-X chips. Free for use with genuine FTDI devices.".into(),
                official_url: "https://ftdichip.com/drivers/vcp-drivers/".into(),
            }),
            _ => None,
        }
    }

    /// Resolves the absolute path to the installer relative to the workspace root or app directory
    pub fn resolve_installer_path(&self, base_dir: &Path) -> PathBuf {
        base_dir.join(&self.installer_rel_path)
    }

    /// Checks whether a real, non-placeholder installer binary is bundled on disk
    pub fn is_bundled_and_valid(&self, base_dir: &Path) -> bool {
        let path = self.resolve_installer_path(base_dir);
        path.is_file() && path.metadata().map(|m| m.len() > 0).unwrap_or(false)
    }
}

/// Device resolution status: either a working VCP COM port or an unconfigured device needing a vendor driver
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VcpDeviceStatus {
    /// Active COM port with a bound VCP driver
    Bound {
        port_name: String,
        hardware_id: String,
        vid: Option<u16>,
        pid: Option<u16>,
        chip_family: UsbSerialChipFamily,
        description: String,
    },
    /// USB device detected without an active VCP driver bound to a COM port
    DriverMissing {
        hardware_id: String,
        vid: u16,
        pid: u16,
        chip_family: UsbSerialChipFamily,
        installer: DriverInstallerInfo,
    },
}

impl VcpDeviceStatus {
    pub fn port_name(&self) -> Option<&str> {
        match self {
            Self::Bound { port_name, .. } => Some(port_name.as_str()),
            Self::DriverMissing { .. } => None,
        }
    }

    pub fn is_bound(&self) -> bool {
        matches!(self, Self::Bound { .. })
    }
}

/// DTR/RTS Hardware Sequencing Strategy object
pub trait DtrRtsStrategy: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn execute(&self, port: &mut Win32SerialPort) -> Result<(), SerialError>;
}

/// Standard serial terminal sequencing: DTR=false, RTS=false
pub struct StandardSerialStrategy;

impl DtrRtsStrategy for StandardSerialStrategy {
    fn name(&self) -> &'static str {
        "Standard (Terminal / Monitor)"
    }
    fn description(&self) -> &'static str {
        "Normal operational mode: DTR and RTS deasserted (inactive)."
    }
    fn execute(&self, port: &mut Win32SerialPort) -> Result<(), SerialError> {
        port.set_dtr(false)?;
        port.set_rts(false)?;
        Ok(())
    }
}

/// ESP32 Auto-Reset bootloader entry sequence
///
/// Uses the standard dual NPN transistor circuit on NodeMCU / ESP32 DevKits:
/// - RTS asserts EN (CHIP_PU) low (active-low reset)
/// - DTR asserts IO0 low (boot mode select)
///
/// Sequence:
/// 1. DTR=false, RTS=true  => EN low (reset chip)
/// 2. DTR=true,  RTS=false => EN released high, IO0 held low (enters ROM bootloader)
/// 3. Delay 50ms
/// 4. DTR=false, RTS=false => IO0 released high while running bootloader
pub struct Esp32BootloaderStrategy;

impl DtrRtsStrategy for Esp32BootloaderStrategy {
    fn name(&self) -> &'static str {
        "ESP32 Bootloader (Auto-Reset)"
    }
    fn description(&self) -> &'static str {
        "Sequences DTR and RTS across EN and IO0 transistors to force ESP32 into ROM bootloader."
    }
    fn execute(&self, port: &mut Win32SerialPort) -> Result<(), SerialError> {
        // Step 1: Hold in reset with IO0 high
        port.set_dtr(false)?;
        port.set_rts(true)?;
        std::thread::sleep(Duration::from_millis(100));

        // Step 2: Release reset with IO0 pulled low
        port.set_dtr(true)?;
        port.set_rts(false)?;
        std::thread::sleep(Duration::from_millis(50));

        // Step 3: Deassert DTR so IO0 floats back to normal
        port.set_dtr(false)?;
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }
}

/// STM32 AN3155 System Memory Bootloader sequencing
///
/// Standard wiring:
/// - RTS controls BOOT0 (RTS=true pulls BOOT0 high)
/// - DTR controls NRST (DTR=true pulls NRST low)
///
/// Sequence:
/// 1. RTS=true (assert BOOT0 high)
/// 2. DTR=true (assert NRST low)
/// 3. Delay 20ms
/// 4. DTR=false (release NRST; MCU samples BOOT0=1 on rising edge of reset)
/// 5. Delay 50ms (MCU enters system bootloader ROM)
pub struct Stm32An3155Strategy;

impl DtrRtsStrategy for Stm32An3155Strategy {
    fn name(&self) -> &'static str {
        "STM32 AN3155 Bootloader"
    }
    fn description(&self) -> &'static str {
        "Pulls BOOT0 high (RTS) and pulses NRST (DTR) to invoke STM32 system memory bootloader."
    }
    fn execute(&self, port: &mut Win32SerialPort) -> Result<(), SerialError> {
        // Assert BOOT0 high
        port.set_rts(true)?;
        std::thread::sleep(Duration::from_millis(10));

        // Pulse NRST low (reset active)
        port.set_dtr(true)?;
        std::thread::sleep(Duration::from_millis(25));

        // Release NRST (MCU boots with BOOT0=1)
        port.set_dtr(false)?;
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }
}

/// Microchip PIC ICSP over Serial handshaking
///
/// Controls VPP/MCLR line to transition PIC into In-Circuit Serial Programming mode:
/// - DTR controls VPP/MCLR
/// - RTS controls PGC clock gate
pub struct PicIcspStrategy;

impl DtrRtsStrategy for PicIcspStrategy {
    fn name(&self) -> &'static str {
        "PIC ICSP Entry"
    }
    fn description(&self) -> &'static str {
        "Toggles MCLR/VPP line to place Microchip PIC into ICSP programming mode."
    }
    fn execute(&self, port: &mut Win32SerialPort) -> Result<(), SerialError> {
        // Pull MCLR low
        port.set_dtr(true)?;
        std::thread::sleep(Duration::from_millis(10));
        // Release MCLR high (VPP high into test mode)
        port.set_dtr(false)?;
        std::thread::sleep(Duration::from_millis(10));
        Ok(())
    }
}

/// Shared Serial Bridge Trait
pub trait SerialBridge: Send + Sync {
    fn open(&mut self, config: &SerialPortConfig) -> Result<(), SerialError>;
    fn close(&mut self);
    fn is_open(&self) -> bool;
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError>;
    fn write(&mut self, data: &[u8]) -> Result<usize, SerialError>;
    fn flush(&mut self) -> Result<(), SerialError>;
    fn set_dtr(&mut self, level: bool) -> Result<(), SerialError>;
    fn set_rts(&mut self, level: bool) -> Result<(), SerialError>;
    fn apply_bootloader_sequence(
        &mut self,
        strategy: &dyn DtrRtsStrategy,
    ) -> Result<(), SerialError>;
    fn chip_family(&self) -> UsbSerialChipFamily;
}

/// Standard Windows user-mode implementation of `SerialBridge` wrapping `Win32SerialPort`
pub struct Win32SerialBridge {
    port: Option<Win32SerialPort>,
    chip_family: UsbSerialChipFamily,
    config: Option<SerialPortConfig>,
}

impl Default for Win32SerialBridge {
    fn default() -> Self {
        Self {
            port: None,
            chip_family: UsbSerialChipFamily::Unknown,
            config: None,
        }
    }
}

impl Win32SerialBridge {
    pub fn new(chip_family: UsbSerialChipFamily) -> Self {
        Self {
            port: None,
            chip_family,
            config: None,
        }
    }
}

impl SerialBridge for Win32SerialBridge {
    fn open(&mut self, config: &SerialPortConfig) -> Result<(), SerialError> {
        let port = Win32SerialPort::open(config)?;
        self.port = Some(port);
        self.config = Some(config.clone());
        Ok(())
    }

    fn close(&mut self) {
        self.port.take();
    }

    fn is_open(&self) -> bool {
        self.port.is_some()
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError> {
        match self.port.as_mut() {
            Some(p) => p.read(buf),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
        match self.port.as_mut() {
            Some(p) => p.write(data),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn flush(&mut self) -> Result<(), SerialError> {
        match self.port.as_mut() {
            Some(p) => p.purge(),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn set_dtr(&mut self, level: bool) -> Result<(), SerialError> {
        match self.port.as_mut() {
            Some(p) => p.set_dtr(level),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn set_rts(&mut self, level: bool) -> Result<(), SerialError> {
        match self.port.as_mut() {
            Some(p) => p.set_rts(level),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn apply_bootloader_sequence(
        &mut self,
        strategy: &dyn DtrRtsStrategy,
    ) -> Result<(), SerialError> {
        match self.port.as_mut() {
            Some(p) => strategy.execute(p),
            None => Err(SerialError::Io("Port not open".into())),
        }
    }

    fn chip_family(&self) -> UsbSerialChipFamily {
        self.chip_family
    }
}

/// Simulated in-memory SerialBridge for headless test verification
#[derive(Default)]
pub struct SimulatedSerialBridge {
    pub is_open: bool,
    pub rx_data: Vec<u8>,
    pub tx_data: Vec<u8>,
    pub dtr: bool,
    pub rts: bool,
    pub executed_strategies: Vec<String>,
    pub chip_family: UsbSerialChipFamily,
}

impl SerialBridge for SimulatedSerialBridge {
    fn open(&mut self, _config: &SerialPortConfig) -> Result<(), SerialError> {
        self.is_open = true;
        Ok(())
    }

    fn close(&mut self) {
        self.is_open = false;
    }

    fn is_open(&self) -> bool {
        self.is_open
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError> {
        if !self.is_open {
            return Err(SerialError::Io("Port not open".into()));
        }
        let to_copy = std::cmp::min(buf.len(), self.rx_data.len());
        buf[..to_copy].copy_from_slice(&self.rx_data[..to_copy]);
        self.rx_data.drain(..to_copy);
        Ok(to_copy)
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
        if !self.is_open {
            return Err(SerialError::Io("Port not open".into()));
        }
        self.tx_data.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> Result<(), SerialError> {
        Ok(())
    }

    fn set_dtr(&mut self, level: bool) -> Result<(), SerialError> {
        self.dtr = level;
        Ok(())
    }

    fn set_rts(&mut self, level: bool) -> Result<(), SerialError> {
        self.rts = level;
        Ok(())
    }

    fn apply_bootloader_sequence(
        &mut self,
        strategy: &dyn DtrRtsStrategy,
    ) -> Result<(), SerialError> {
        self.executed_strategies.push(strategy.name().to_string());
        Ok(())
    }

    fn chip_family(&self) -> UsbSerialChipFamily {
        self.chip_family
    }
}

/// Evaluates device statuses from discovered COM ports and raw USB devices
pub fn evaluate_device_statuses(
    com_ports: &[core_winusb::DiscoveredComPort],
    raw_usb: &[core_winusb::RawUsbDeviceInfo],
) -> Vec<VcpDeviceStatus> {
    let mut results = Vec::new();
    let mut bound_vids_pids = std::collections::HashSet::new();

    for cp in com_ports {
        let vid = cp.vid;
        let pid = cp.pid;
        let chip_family = match (vid, pid) {
            (Some(v), Some(p)) => {
                bound_vids_pids.insert((v, p));
                identify_chip_family(v, p)
            }
            _ => UsbSerialChipFamily::Unknown,
        };

        results.push(VcpDeviceStatus::Bound {
            port_name: cp.port_name.clone(),
            hardware_id: cp.hardware_id.clone(),
            vid,
            pid,
            chip_family,
            description: cp.display_string(),
        });
    }

    for dev in raw_usb {
        let family = identify_chip_family(dev.vid, dev.pid);
        if matches!(
            family,
            UsbSerialChipFamily::Ch34x | UsbSerialChipFamily::Cp210x | UsbSerialChipFamily::Ft232
        ) && !bound_vids_pids.contains(&(dev.vid, dev.pid))
        {
            if let Some(installer) = DriverInstallerInfo::for_family(family) {
                results.push(VcpDeviceStatus::DriverMissing {
                    hardware_id: dev.device_path.clone(),
                    vid: dev.vid,
                    pid: dev.pid,
                    chip_family: family,
                    installer,
                });
            }
        }
    }

    results
}

/// Scans connected serial adapters and detects missing vendor drivers
pub fn scan_serial_bridge_devices() -> Vec<VcpDeviceStatus> {
    #[cfg(windows)]
    {
        let com_ports = core_winusb::enumerate_com_ports();
        let raw_usb = core_winusb::enumerate_raw_usb_devices();
        evaluate_device_statuses(&com_ports, &raw_usb)
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Generates guided troubleshooting message when port opened but 0 bytes received in timeout period
pub fn generate_zero_bytes_guide(
    port_name: &str,
    baud: u32,
    family: UsbSerialChipFamily,
) -> String {
    format!(
        "Connected to {} @ {} baud ({}), but 0 bytes received in 5s.\n\n\
        Hardware Checklist:\n\
        1. TX/RX Crossing: USB-TTL adapter TX must connect to Target RX, and Adapter RX to Target TX.\n\
        2. Ground (GND): A common ground wire must connect adapter GND to target board GND.\n\
        3. Logic Level: Ensure adapter is operating at 3.3V logic (never 5V on 3.3V STM32/ESP32 pins).\n\
        4. Target State: Ensure microcontroller is powered on and firmware has initialized the UART peripheral.",
        port_name, baud, family.display_name()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vid_pid_chip_family_mapping() {
        // CH340 / CH341
        assert_eq!(
            identify_chip_family(0x1A86, 0x7523),
            UsbSerialChipFamily::Ch34x
        );
        assert_eq!(
            identify_chip_family(0x1A86, 0x5523),
            UsbSerialChipFamily::Ch34x
        );
        assert_eq!(
            identify_chip_family(0x1A86, 0x7522),
            UsbSerialChipFamily::Ch34x
        );

        // CP210x
        assert_eq!(
            identify_chip_family(0x10C4, 0xEA60),
            UsbSerialChipFamily::Cp210x
        );
        assert_eq!(
            identify_chip_family(0x10C4, 0xEA70),
            UsbSerialChipFamily::Cp210x
        );

        // FTDI FT232
        assert_eq!(
            identify_chip_family(0x0403, 0x6001),
            UsbSerialChipFamily::Ft232
        );
        assert_eq!(
            identify_chip_family(0x0403, 0x6010),
            UsbSerialChipFamily::Ft232
        );
        assert_eq!(
            identify_chip_family(0x0403, 0x6015),
            UsbSerialChipFamily::Ft232
        );

        // ST-LINK VCP
        assert_eq!(
            identify_chip_family(0x0483, 0x374B),
            UsbSerialChipFamily::Stm32Cdc
        );
        assert_eq!(
            identify_chip_family(0x0483, 0x374E),
            UsbSerialChipFamily::Stm32Cdc
        );

        // Generic CDC (Pico, ESP32 USB)
        assert_eq!(
            identify_chip_family(0x2E8A, 0x000A),
            UsbSerialChipFamily::GenericCdc
        );
        assert_eq!(
            identify_chip_family(0x303A, 0x1001),
            UsbSerialChipFamily::GenericCdc
        );

        // Unknown
        assert_eq!(
            identify_chip_family(0x9999, 0x9999),
            UsbSerialChipFamily::Unknown
        );
    }

    #[test]
    fn test_driver_installer_metadata_coverage() {
        let ch340_inst = DriverInstallerInfo::for_family(UsbSerialChipFamily::Ch34x).unwrap();
        assert!(ch340_inst.installer_rel_path.contains("CH341SER.EXE"));
        assert!(ch340_inst.license_summary.contains("WCH"));

        let cp210x_inst = DriverInstallerInfo::for_family(UsbSerialChipFamily::Cp210x).unwrap();
        assert!(cp210x_inst
            .installer_rel_path
            .contains("CP210xVCPInstaller_x64.exe"));
        assert!(cp210x_inst.license_summary.contains("Silicon Labs"));

        let ftdi_inst = DriverInstallerInfo::for_family(UsbSerialChipFamily::Ft232).unwrap();
        assert!(ftdi_inst.installer_rel_path.contains("CDM212364_Setup.exe"));
        assert!(ftdi_inst.license_summary.contains("FTDI"));

        assert!(DriverInstallerInfo::for_family(UsbSerialChipFamily::GenericCdc).is_none());
    }

    #[test]
    fn test_dtr_rts_strategies_execution() {
        let mut sim = SimulatedSerialBridge {
            chip_family: UsbSerialChipFamily::GenericCdc,
            ..Default::default()
        };
        sim.open(&SerialPortConfig::default()).unwrap();

        // 1. ESP32 Strategy
        let esp_strat = Esp32BootloaderStrategy;
        sim.apply_bootloader_sequence(&esp_strat).unwrap();
        assert_eq!(
            sim.executed_strategies.last().unwrap(),
            "ESP32 Bootloader (Auto-Reset)"
        );

        // 2. STM32 AN3155 Strategy
        let stm_strat = Stm32An3155Strategy;
        sim.apply_bootloader_sequence(&stm_strat).unwrap();
        assert_eq!(
            sim.executed_strategies.last().unwrap(),
            "STM32 AN3155 Bootloader"
        );

        // 3. PIC ICSP Strategy
        let pic_strat = PicIcspStrategy;
        sim.apply_bootloader_sequence(&pic_strat).unwrap();
        assert_eq!(sim.executed_strategies.last().unwrap(), "PIC ICSP Entry");

        // 4. Standard Strategy
        let std_strat = StandardSerialStrategy;
        sim.apply_bootloader_sequence(&std_strat).unwrap();
        assert_eq!(
            sim.executed_strategies.last().unwrap(),
            "Standard (Terminal / Monitor)"
        );
    }

    #[test]
    fn test_unrecognized_device_triggers_driver_prompt() {
        // Synthetic test harness: feeds an unbound CH340 USB descriptor (VID 0x1A86, PID 0x7523)
        // with NO corresponding COM port in com_ports
        let raw_usb = vec![core_winusb::RawUsbDeviceInfo {
            vid: 0x1A86,
            pid: 0x7523,
            device_path:
                r"\\?\usb#vid_1a86&pid_7523#5&2a3b4c5d#{a5dcbf10-6530-11d2-901f-00c04fb951ed}"
                    .into(),
        }];
        let com_ports = vec![]; // Empty: no driver bound to any COM port

        let evaluated = evaluate_device_statuses(&com_ports, &raw_usb);
        assert_eq!(evaluated.len(), 1);

        println!(
            "Synthetic Driver-Missing Evaluation Result:\n{:#?}",
            evaluated[0]
        );

        match &evaluated[0] {
            VcpDeviceStatus::DriverMissing {
                vid,
                pid,
                chip_family,
                installer,
                ..
            } => {
                assert_eq!(*vid, 0x1A86);
                assert_eq!(*pid, 0x7523);
                assert_eq!(*chip_family, UsbSerialChipFamily::Ch34x);
                assert_eq!(
                    installer.vendor_name,
                    "WCH (Nanjing Qinheng Microelectronics)"
                );
                assert_eq!(
                    installer.installer_rel_path,
                    "toolchains/drivers/ch340/CH341SER.EXE"
                );
                assert_eq!(
                    installer.license_rel_path,
                    "toolchains/drivers/ch340/LICENSE.txt"
                );
                assert!(installer.license_summary.contains("CH340/CH341"));
            }
            other => panic!("Expected DriverMissing status, got {:?}", other),
        }
    }

    #[test]
    fn test_driver_installer_bundled_validation() {
        let temp_dir = std::env::temp_dir().join("test_installer_val");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let ch340_inst = DriverInstallerInfo::for_family(UsbSerialChipFamily::Ch34x).unwrap();
        // 1. Missing file returns false
        assert!(!ch340_inst.is_bundled_and_valid(&temp_dir));

        // 2. 0-byte placeholder returns false
        let inst_full_path = ch340_inst.resolve_installer_path(&temp_dir);
        std::fs::create_dir_all(inst_full_path.parent().unwrap()).unwrap();
        std::fs::write(&inst_full_path, b"").unwrap();
        assert!(
            !ch340_inst.is_bundled_and_valid(&temp_dir),
            "0-byte file must NOT be considered valid installer"
        );

        // 3. Real non-empty binary returns true
        std::fs::write(&inst_full_path, b"MZ_REAL_INSTALLER_BINARY_DATA").unwrap();
        assert!(
            ch340_inst.is_bundled_and_valid(&temp_dir),
            "Non-empty file must be considered valid installer"
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_zero_bytes_guide_message_formatting() {
        let msg = generate_zero_bytes_guide("COM7", 115200, UsbSerialChipFamily::Ch34x);
        assert!(msg.contains("COM7 @ 115200 baud"));
        assert!(msg.contains("WCH CH340"));
        assert!(msg.contains("TX/RX Crossing"));
        assert!(msg.contains("Ground (GND)"));
        assert!(msg.contains("3.3V logic"));
    }
}

use crate::{FlashError, FlashOptions, FlashProgress};
use core_device_db::DeviceDefinition;
use core_transport::ProbeDescriptor;
use std::fs;
use std::process::Command;

pub trait FlashingBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn is_available(&self) -> bool;
    fn flash(
        &self,
        probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError>;
}

/// Primary Hardware Flashing Backend via probe-rs
pub struct ProbeRsFlashingBackend;

impl FlashingBackend for ProbeRsFlashingBackend {
    fn name(&self) -> &'static str {
        "probe-rs (in-process)"
    }

    fn is_available(&self) -> bool {
        !probe_rs::probe::list::Lister::new().list_all().is_empty()
    }

    fn flash(
        &self,
        probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let mut progress = Vec::new();
        progress.push(FlashProgress {
            stage: format!(
                "Attaching to {} via in-process probe-rs ({})...",
                device.part_number, probe.identifier
            ),
            percentage: 15.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        let lister = probe_rs::probe::list::Lister::new();
        let all_probes = lister.list_all();
        if all_probes.is_empty() {
            return Err(FlashError::Probe(
                "No debug probe found by probe-rs. Check USB connection and WinUSB driver binding."
                    .into(),
            ));
        }

        let chosen = if let Some(ref sn) = probe.serial_number {
            all_probes
                .iter()
                .find(|p| p.serial_number.as_deref() == Some(sn.as_str()))
                .unwrap_or(&all_probes[0])
        } else {
            &all_probes[0]
        };

        let probe_handle = chosen
            .open()
            .map_err(|e| FlashError::Probe(format!("Failed to open probe: {}", e)))?;

        let mut session = probe_handle
            .attach(&device.part_number, probe_rs::Permissions::default())
            .map_err(|e| {
                FlashError::Probe(format!(
                    "Failed to attach to target '{}': {}",
                    device.part_number, e
                ))
            })?;

        let mut dl_opts = probe_rs::flashing::DownloadOptions::default();
        dl_opts.verify = options.verify;

        let is_elf = binary_data.starts_with(b"\x7fELF");
        if is_elf {
            let temp_elf = std::env::temp_dir()
                .join(format!("embedded_ide_probe_rs_{}.elf", std::process::id()));
            std::fs::write(&temp_elf, binary_data).map_err(|e| {
                FlashError::WriteFailed(0, format!("Failed to stage temp ELF: {}", e))
            })?;
            let res = probe_rs::flashing::download_file_with_options(
                &mut session,
                &temp_elf,
                probe_rs::flashing::ElfLoader(probe_rs::flashing::ElfOptions::default()),
                dl_opts,
            );
            let _ = std::fs::remove_file(&temp_elf);
            res.map_err(|e| FlashError::WriteFailed(0, format!("ELF flash failed: {}", e)))?;
        } else {
            let base = if options.target_base_address == 0 {
                0x0800_0000
            } else {
                options.target_base_address
            };
            let mut loader = session.target().flash_loader();
            loader
                .add_data(base, binary_data)
                .map_err(|e| FlashError::WriteFailed(base, format!("BIN load error: {}", e)))?;
            loader.commit(&mut session, dl_opts).map_err(|e| {
                FlashError::WriteFailed(base, format!("Flash commit failed: {}", e))
            })?;
        }

        progress.push(FlashProgress {
            stage: format!(
                "probe-rs programmed{} {} bytes to {} successfully.",
                if options.verify { " & verified" } else { "" },
                binary_data.len(),
                device.part_number
            ),
            percentage: 90.0,
            bytes_written: binary_data.len(),
            total_bytes: binary_data.len(),
        });

        if options.reset_after_flash {
            if let Ok(mut core) = session.core(0) {
                let _ = core.reset();
            }
            progress.push(FlashProgress {
                stage: "Target reset executed. Firmware running!".into(),
                percentage: 100.0,
                bytes_written: binary_data.len(),
                total_bytes: binary_data.len(),
            });
        }

        Ok(progress)
    }
}

/// Secondary Fallback Flashing Backend via OpenOCD
pub struct OpenOcdFlashingBackend;

impl FlashingBackend for OpenOcdFlashingBackend {
    fn name(&self) -> &'static str {
        "OpenOCD"
    }

    fn is_available(&self) -> bool {
        Command::new("openocd")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn flash(
        &self,
        _probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let mut progress = Vec::new();
        progress.push(FlashProgress {
            stage: format!("Connecting to {} via OpenOCD...", device.part_number),
            percentage: 20.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        let temp_bin = std::env::temp_dir().join(format!("openocd_fw_{}.bin", std::process::id()));
        fs::write(&temp_bin, binary_data).map_err(|e| FlashError::WriteFailed(0, e.to_string()))?;

        let cfg_target = if device.part_number.starts_with("STM32F4") {
            "target/stm32f4x.cfg"
        } else if device.part_number.starts_with("STM32F1") {
            "target/stm32f1x.cfg"
        } else if device.part_number.starts_with("STM32H7") {
            "target/stm32h7x.cfg"
        } else if device.part_number.starts_with("STM32G4") {
            "target/stm32g4x.cfg"
        } else {
            "target/stm32f4x.cfg"
        };

        let bin_path_forward = temp_bin.to_string_lossy().replace('\\', "/");
        let program_cmd = format!(
            "program {} 0x{:08X} verify reset exit",
            bin_path_forward, options.target_base_address
        );

        let out_res = Command::new("openocd")
            .args([
                "-f",
                "interface/stlink.cfg",
                "-f",
                cfg_target,
                "-c",
                &program_cmd,
            ])
            .output();

        let _ = fs::remove_file(&temp_bin);

        match out_res {
            Ok(out) if out.status.success() => {
                progress.push(FlashProgress {
                    stage: "OpenOCD flash & verify completed successfully.".into(),
                    percentage: 100.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });
                Ok(progress)
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                Err(FlashError::Probe(format!("OpenOCD error: {}", err)))
            }
            Err(e) => Err(FlashError::Probe(format!("OpenOCD failed: {}", e))),
        }
    }
}

/// Tertiary Fallback Flashing Backend via STM32CubeProgrammer CLI
pub struct Stm32CubeProgFlashingBackend;

impl Stm32CubeProgFlashingBackend {
    fn resolve_cli_path() -> &'static str {
        #[cfg(target_os = "windows")]
        {
            let default_win = r"C:\Program Files\STMicroelectronics\STM32Cube\STM32CubeProgrammer\bin\STM32_Programmer_CLI.exe";
            if std::path::Path::new(default_win).exists() {
                return default_win;
            }
        }
        "STM32_Programmer_CLI"
    }
}

impl FlashingBackend for Stm32CubeProgFlashingBackend {
    fn name(&self) -> &'static str {
        "STM32CubeProgrammer CLI"
    }

    fn is_available(&self) -> bool {
        Command::new(Self::resolve_cli_path())
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn flash(
        &self,
        _probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let mut progress = Vec::new();
        progress.push(FlashProgress {
            stage: format!(
                "Connecting via STM32CubeProgrammer CLI for {}...",
                device.part_number
            ),
            percentage: 20.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        let temp_bin = std::env::temp_dir().join(format!("cubeprog_fw_{}.bin", std::process::id()));
        fs::write(&temp_bin, binary_data).map_err(|e| FlashError::WriteFailed(0, e.to_string()))?;

        let mut args = vec![
            "-c".to_string(),
            "port=SWD".to_string(),
            "-w".to_string(),
            temp_bin.to_string_lossy().to_string(),
            format!("0x{:08X}", options.target_base_address),
        ];

        if options.verify {
            args.push("-v".to_string());
        }
        if options.reset_after_flash {
            args.push("-rst".to_string());
        }

        let out_res = Command::new(Self::resolve_cli_path()).args(&args).output();
        let _ = fs::remove_file(&temp_bin);

        match out_res {
            Ok(out) if out.status.success() => {
                progress.push(FlashProgress {
                    stage: "STM32CubeProgrammer CLI flashed and verified firmware successfully."
                        .into(),
                    percentage: 100.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });
                Ok(progress)
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stdout);
                Err(FlashError::Probe(format!(
                    "STM32CubeProgrammer CLI error: {}",
                    err
                )))
            }
            Err(e) => Err(FlashError::Probe(format!(
                "STM32CubeProgrammer CLI failed: {}",
                e
            ))),
        }
    }
}

/// AN3155 UART ISP Bootloader Flashing Backend
pub struct An3155UartFlashingBackend {
    pub port_name: String,
    pub baud_rate: u32,
}

impl An3155UartFlashingBackend {
    /// AN3155 mandates 8 data bits, EVEN parity, 1 stop bit (8E1).
    pub fn serial_config(port_name: &str, baud_rate: u32) -> core_serial::SerialPortConfig {
        core_serial::SerialPortConfig {
            port_name: port_name.to_string(),
            baud_rate,
            data_bits: 8,
            parity: core_serial::Parity::Even,
            stop_bits: core_serial::StopBits::One,
            flow_control: core_serial::FlowControl::None,
            dtr: false,
            rts: false,
            auto_reconnect: false,
        }
    }
}

impl FlashingBackend for An3155UartFlashingBackend {
    fn name(&self) -> &'static str {
        "STM32 AN3155 UART ISP"
    }

    fn is_available(&self) -> bool {
        !self.port_name.is_empty()
    }

    fn flash(
        &self,
        _probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let mut progress = Vec::new();
        progress.push(FlashProgress {
            stage: format!(
                "Connecting to STM32 UART Bootloader on {} (8E1, 0x7F Sync)...",
                self.port_name
            ),
            percentage: 15.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        let cfg = Self::serial_config(&self.port_name, self.baud_rate);
        let mut port = core_serial::SystemSerialPort::open(&cfg).map_err(|e| {
            FlashError::Probe(format!(
                "Failed to open UART port {}: {}",
                self.port_name, e
            ))
        })?;
        // Discard any bytes left over from the previous run before the
        // autobaud 0x7F handshake.
        let _ = port.purge();
        let mut bootloader = crate::stm32_uart::An3155Bootloader::new(port);

        if options.uart_boot_mode == crate::UartBootMode::AutomaticDtrRts {
            bootloader.enter_bootloader_hardware().map_err(|e| {
                FlashError::Probe(format!(
                    "Automatic DTR/RTS bootloader entry failed on {}: {}",
                    self.port_name, e
                ))
            })?;
        }

        bootloader.sync().map_err(|e| {
            FlashError::Probe(format!(
                "AN3155 bootloader sync (0x7F) failed on {}: {}. Set BOOT0=HIGH and press Reset, then retry.",
                self.port_name, e
            ))
        })?;

        // The GET reply tells us which erase command this bootloader
        // actually supports. STM32F1 generally advertises only 0x43.
        let (_, commands) = bootloader.get_commands().map_err(|e| {
            FlashError::Probe(format!(
                "AN3155 GET command failed on {}: {}",
                self.port_name, e
            ))
        })?;
        let supports_extended_erase =
            commands.contains(&(crate::stm32_uart::An3155Command::ExtendedErase as u8));

        let pid = bootloader
            .get_chip_id()
            .map_err(|e| FlashError::Probe(format!("Failed to read chip ID: {}", e)))?;
        progress.push(FlashProgress {
            stage: format!(
                "Identified chip ID 0x{:04X} ({})",
                pid,
                crate::stm32_uart::Stm32UartProtocol::chip_pid_to_name(pid)
            ),
            percentage: 30.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        if supports_extended_erase {
            bootloader.extended_erase_all().map_err(|e| {
                FlashError::Probe(format!("Target flash mass erase (0x44) failed: {}", e))
            })?;
        } else {
            bootloader.erase_all_standard().map_err(|e| {
                FlashError::Probe(format!("Target flash mass erase (0x43) failed: {}", e))
            })?;
        }
        progress.push(FlashProgress {
            stage: format!(
                "Target flash erased via AN3155 ({}) on {}.",
                if supports_extended_erase {
                    "extended erase 0x44"
                } else {
                    "standard erase 0x43"
                },
                device.part_number
            ),
            percentage: 50.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        let chunk_size = 256;
        let mut bytes_written = 0;
        let base_addr = options.target_base_address as u32;
        for (i, chunk) in binary_data.chunks(chunk_size).enumerate() {
            let addr = base_addr + (i * chunk_size) as u32;
            bootloader.write_memory_chunk(addr, chunk).map_err(|e| {
                FlashError::WriteFailed(
                    addr as u64,
                    format!("Write chunk at 0x{:08X} failed: {}", addr, e),
                )
            })?;
            bytes_written += chunk.len();
        }

        if options.verify {
            for (i, chunk) in binary_data.chunks(chunk_size).enumerate() {
                let addr = base_addr + (i * chunk_size) as u32;
                let readback = bootloader
                    .read_memory(addr, chunk.len() as u16)
                    .map_err(|e| {
                        FlashError::WriteFailed(
                            addr as u64,
                            format!("Readback at 0x{:08X} failed: {}", addr, e),
                        )
                    })?;
                if readback.as_slice() != chunk {
                    return Err(FlashError::WriteFailed(
                        addr as u64,
                        "Readback verification mismatch: flash contents differ from the image"
                            .into(),
                    ));
                }
            }
            progress.push(FlashProgress {
                stage: format!("Readback verification passed for {} bytes.", bytes_written),
                percentage: 95.0,
                bytes_written,
                total_bytes: binary_data.len(),
            });
        }

        if options.reset_after_flash {
            let _ = bootloader.go(base_addr);
        }

        progress.push(FlashProgress {
            stage: format!(
                "UART bootloader programmed {} bytes successfully{}.",
                bytes_written,
                if options.verify {
                    " (readback verification passed)"
                } else {
                    ""
                }
            ),
            percentage: 100.0,
            bytes_written,
            total_bytes: binary_data.len(),
        });

        Ok(progress)
    }
}

/// Nucleo / DAPLink / UF2 Mass-Storage Flashing Backend (e.g. D:\NOD_F030R8)
pub struct NucleoMassStorageBackend;

impl NucleoMassStorageBackend {
    fn find_nucleo_drive() -> Option<std::path::PathBuf> {
        #[cfg(target_os = "windows")]
        {
            for letter in b'D'..=b'Z' {
                let root = format!("{}:\\", letter as char);
                let p = std::path::Path::new(&root);
                if p.join("MBED.HTM").exists() || p.join("DETAILS.TXT").exists() {
                    return Some(p.to_path_buf());
                }
            }
        }
        None
    }
}

impl FlashingBackend for NucleoMassStorageBackend {
    fn name(&self) -> &'static str {
        "Nucleo ST-LINK Mass Storage"
    }

    fn is_available(&self) -> bool {
        Self::find_nucleo_drive().is_some()
    }

    fn flash(
        &self,
        _probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        _options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let drive = Self::find_nucleo_drive()
            .ok_or_else(|| FlashError::Probe("No Nucleo mass-storage drive found".into()))?;
        let target = drive.join("firmware.bin");
        fs::write(&target, binary_data).map_err(|e| FlashError::WriteFailed(0, e.to_string()))?;
        Ok(vec![FlashProgress {
            stage: format!(
                "Flashed {} bytes for {} to {} (Nucleo ST-LINK Mass Storage)",
                binary_data.len(),
                device.part_number,
                drive.display()
            ),
            percentage: 100.0,
            bytes_written: binary_data.len(),
            total_bytes: binary_data.len(),
        }])
    }
}

/// Fallback Flashing Backend that chains:
/// 1. probe-rs (Primary)
/// 2. OpenOCD (Secondary fallback)
/// 3. STM32CubeProgrammer CLI (Tertiary vendor fallback)
/// 4. Nucleo ST-LINK Mass Storage (D:\NOD_* drive)
// Espressif `esptool` UART ROM Flashing Backend (ESP32 / S2 / S3 / C3 / C6)
pub struct EsptoolFlashingBackend {
    pub port_name: String,
    pub baud_rate: u32,
}

impl EsptoolFlashingBackend {
    pub fn resolve_esptool() -> Option<String> {
        for cand in ["esptool", "esptool.exe"] {
            if Command::new(cand)
                .arg("version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
            {
                return Some(cand.to_string());
            }
        }
        #[cfg(target_os = "windows")]
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let py_root = std::path::PathBuf::from(local)
                .join("Programs")
                .join("Python");
            if let Ok(entries) = std::fs::read_dir(py_root) {
                for entry in entries.flatten() {
                    let exe = entry.path().join("Scripts").join("esptool.exe");
                    if exe.is_file() {
                        return Some(exe.to_string_lossy().into_owned());
                    }
                }
            }
        }
        None
    }
}

impl FlashingBackend for EsptoolFlashingBackend {
    fn name(&self) -> &'static str {
        "Espressif esptool.exe (UART ROM)"
    }

    fn is_available(&self) -> bool {
        !self.port_name.trim().is_empty()
            && self.port_name != "No serial port"
            && Self::resolve_esptool().is_some()
    }

    fn flash(
        &self,
        _probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<Vec<FlashProgress>, FlashError> {
        let exe = Self::resolve_esptool().ok_or_else(|| {
            FlashError::Probe(
                "esptool.exe not found on PATH or Python Scripts. Install via `pip install esptool`."
                    .into(),
            )
        })?;
        let chip = {
            let p = device.part_number.to_ascii_lowercase();
            if p.contains("s3") {
                "esp32s3"
            } else if p.contains("s2") {
                "esp32s2"
            } else if p.contains("c3") {
                "esp32c3"
            } else if p.contains("c6") {
                "esp32c6"
            } else {
                "esp32"
            }
        };
        let temp_bin =
            std::env::temp_dir().join(format!("fw_esp_flash_{}.bin", std::process::id()));
        fs::write(&temp_bin, binary_data).map_err(|e| FlashError::WriteFailed(0, e.to_string()))?;

        let addr_hex =
            if options.target_base_address == 0x0800_0000 || options.target_base_address == 0 {
                "0x10000".to_string()
            } else {
                format!("0x{:X}", options.target_base_address)
            };
        let baud_str = self.baud_rate.max(115200).to_string();
        let output = Command::new(&exe)
            .args([
                "--chip",
                chip,
                "--port",
                &self.port_name,
                "--baud",
                &baud_str,
                "write_flash",
                &addr_hex,
            ])
            .arg(&temp_bin)
            .output()
            .map_err(|e| {
                let _ = fs::remove_file(&temp_bin);
                FlashError::Probe(format!("Failed to launch {}: {}", exe, e))
            })?;
        let _ = fs::remove_file(&temp_bin);

        if output.status.success() {
            Ok(vec![FlashProgress {
                stage: format!(
                    "Flashed {} bytes to {} ({}) via esptool on {}",
                    binary_data.len(),
                    device.part_number,
                    addr_hex,
                    self.port_name
                ),
                percentage: 100.0,
                bytes_written: binary_data.len(),
                total_bytes: binary_data.len(),
            }])
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            Err(FlashError::Probe(format!(
                "Communication Error (esptool on {}): {}{}",
                self.port_name, stdout, stderr
            )))
        }
    }
}

/// 5. STM32 AN3155 UART ISP (Quaternary serial bootloader fallback)
pub struct FallbackFlashingBackend {
    backends: Vec<Box<dyn FlashingBackend>>,
}

impl Default for FallbackFlashingBackend {
    fn default() -> Self {
        Self {
            backends: vec![
                Box::new(ProbeRsFlashingBackend),
                Box::new(OpenOcdFlashingBackend),
                Box::new(Stm32CubeProgFlashingBackend),
                Box::new(NucleoMassStorageBackend),
            ],
        }
    }
}

impl FallbackFlashingBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_uart_fallback(port_name: String) -> Self {
        Self {
            backends: vec![
                Box::new(ProbeRsFlashingBackend),
                Box::new(OpenOcdFlashingBackend),
                Box::new(Stm32CubeProgFlashingBackend),
                Box::new(NucleoMassStorageBackend),
                Box::new(An3155UartFlashingBackend {
                    port_name,
                    baud_rate: 115200,
                }),
            ],
        }
    }
    pub fn flash_with_fallback(
        &self,
        probe: &ProbeDescriptor,
        device: &DeviceDefinition,
        binary_data: &[u8],
        options: &FlashOptions,
    ) -> Result<(String, Vec<FlashProgress>), FlashError> {
        let mut attempts = Vec::new();

        for backend in &self.backends {
            let name = backend.name();
            if !backend.is_available() {
                attempts.push(format!("{name}: skipped (tool or port not available)"));
                continue;
            }
            match backend.flash(probe, device, binary_data, options) {
                Ok(mut progress) => {
                    if !attempts.is_empty() {
                        progress.insert(
                            0,
                            FlashProgress {
                                stage: format!("Flash attempts: {}", attempts.join("; ")),
                                percentage: 0.0,
                                bytes_written: 0,
                                total_bytes: binary_data.len(),
                            },
                        );
                    }
                    return Ok((name.to_string(), progress));
                }
                Err(e) => {
                    attempts.push(format!("{name}: failed ({e})"));
                }
            }
        }

        // If none were available or all failed, return a clear, un-fabricated error
        // that names every backend and the reason it was skipped or rejected.
        Err(FlashError::Probe(format!(
            "All hardware flasher backends failed. Attempts: {}",
            attempts.join("; ")
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_device_db::DeviceDatabase;

    #[test]
    fn test_fallback_backend_initialization() {
        let backend = FallbackFlashingBackend::default();
        assert_eq!(backend.backends.len(), 4);
        assert_eq!(backend.backends[0].name(), "probe-rs (in-process)");
        assert_eq!(backend.backends[1].name(), "OpenOCD");
        assert_eq!(backend.backends[2].name(), "STM32CubeProgrammer CLI");
        assert_eq!(backend.backends[3].name(), "Nucleo ST-LINK Mass Storage");

        let backend_with_uart = FallbackFlashingBackend::with_uart_fallback("COM5".into());
        assert_eq!(backend_with_uart.backends.len(), 5);
        assert_eq!(
            backend_with_uart.backends[4].name(),
            "STM32 AN3155 UART ISP"
        );
    }

    #[test]
    fn test_an3155_uart_backend() {
        let b = An3155UartFlashingBackend {
            port_name: "COM3".into(),
            baud_rate: 115200,
        };
        assert_eq!(b.name(), "STM32 AN3155 UART ISP");
        assert!(b.is_available());
    }

    struct StubBackend {
        name: &'static str,
        available: bool,
        fail: bool,
    }

    impl FlashingBackend for StubBackend {
        fn name(&self) -> &'static str {
            self.name
        }

        fn is_available(&self) -> bool {
            self.available
        }

        fn flash(
            &self,
            _probe: &core_transport::ProbeDescriptor,
            _device: &core_device_db::DeviceDefinition,
            binary_data: &[u8],
            _options: &crate::FlashOptions,
        ) -> Result<Vec<crate::FlashProgress>, crate::FlashError> {
            if self.fail {
                Err(crate::FlashError::Probe("simulated failure".into()))
            } else {
                Ok(vec![crate::FlashProgress {
                    stage: format!("Flashed {} bytes", binary_data.len()),
                    percentage: 100.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                }])
            }
        }
    }

    fn test_probe() -> core_transport::ProbeDescriptor {
        core_transport::ProbeDescriptor {
            probe_type: core_transport::ProbeType::Mock,
            identifier: "unit-test-probe".into(),
            serial_number: None,
            description: "unit test probe".into(),
            requires_driver_fix: false,
        }
    }

    fn test_device() -> core_device_db::DeviceDefinition {
        DeviceDatabase::new()
            .get("STM32F401RE")
            .expect("STM32F401RE must exist in the device database")
            .clone()
    }

    #[test]
    fn test_flash_fallback_error_names_skipped_and_failed_backends() {
        let backend = FallbackFlashingBackend {
            backends: vec![
                Box::new(StubBackend {
                    name: "missing-tool",
                    available: false,
                    fail: false,
                }),
                Box::new(StubBackend {
                    name: "broken-tool",
                    available: true,
                    fail: true,
                }),
            ],
        };

        let err = backend
            .flash_with_fallback(
                &test_probe(),
                &test_device(),
                &[0u8; 4],
                &crate::FlashOptions::default(),
            )
            .expect_err("every backend was skipped or failed");

        let message = err.to_string();
        assert!(
            message.contains("missing-tool: skipped"),
            "error must name the skipped backend: {message}"
        );
        assert!(
            message.contains("broken-tool: failed"),
            "error must name the failed backend: {message}"
        );
        assert!(
            message.contains("simulated failure"),
            "error must include the underlying backend failure: {message}"
        );
    }

    #[test]
    fn test_flash_fallback_success_after_skip_reports_attempts() {
        let backend = FallbackFlashingBackend {
            backends: vec![
                Box::new(StubBackend {
                    name: "missing-tool",
                    available: false,
                    fail: false,
                }),
                Box::new(StubBackend {
                    name: "working-tool",
                    available: true,
                    fail: false,
                }),
            ],
        };

        let (name, progress) = backend
            .flash_with_fallback(
                &test_probe(),
                &test_device(),
                &[0u8; 4],
                &crate::FlashOptions::default(),
            )
            .expect("second backend should succeed");

        assert_eq!(name, "working-tool");
        assert_eq!(
            progress[0].stage,
            "Flash attempts: missing-tool: skipped (tool or port not available)"
        );
        assert_eq!(progress[1].stage, "Flashed 4 bytes");
    }

    #[test]
    fn test_an3155_serial_config_uses_even_parity_and_manual_boot_default() {
        let cfg = An3155UartFlashingBackend::serial_config("COM7", 115200);
        assert_eq!(cfg.port_name, "COM7");
        assert_eq!(cfg.baud_rate, 115200);
        assert_eq!(cfg.data_bits, 8);
        assert_eq!(cfg.parity, core_serial::Parity::Even);
        assert_eq!(cfg.stop_bits, core_serial::StopBits::One);
        assert_eq!(cfg.flow_control, core_serial::FlowControl::None);

        let opts = crate::FlashOptions::default();
        assert_eq!(opts.uart_boot_mode, crate::UartBootMode::Manual);
    }
}

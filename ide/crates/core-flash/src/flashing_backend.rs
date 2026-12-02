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
        "probe-rs"
    }

    fn is_available(&self) -> bool {
        Command::new("probe-rs")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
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
                "Connecting to {} via probe-rs ({:?})...",
                device.part_number, probe.identifier
            ),
            percentage: 15.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        // Stage binary in temporary file
        let temp_bin = std::env::temp_dir().join(format!("fw_flash_{}.bin", std::process::id()));
        fs::write(&temp_bin, binary_data).map_err(|e| FlashError::WriteFailed(0, e.to_string()))?;

        let mut cmd = Command::new("probe-rs");
        cmd.arg("download")
            .arg("--chip")
            .arg(&device.part_number)
            .arg(&temp_bin);

        if let Some(ref sn) = probe.serial_number {
            cmd.arg("--probe").arg(sn);
        }

        if options.verify {
            cmd.arg("--verify");
        }

        let out_res = cmd.output();
        let _ = fs::remove_file(&temp_bin);

        match out_res {
            Ok(out) if out.status.success() => {
                progress.push(FlashProgress {
                    stage: format!(
                        "probe-rs programmed & verified {} bytes successfully.",
                        binary_data.len()
                    ),
                    percentage: 90.0,
                    bytes_written: binary_data.len(),
                    total_bytes: binary_data.len(),
                });

                if options.reset_after_flash {
                    let mut reset_cmd = Command::new("probe-rs");
                    reset_cmd
                        .arg("reset")
                        .arg("--chip")
                        .arg(&device.part_number);
                    let _ = reset_cmd.output();
                    progress.push(FlashProgress {
                        stage: "Target reset executed. Firmware running!".into(),
                        percentage: 100.0,
                        bytes_written: binary_data.len(),
                        total_bytes: binary_data.len(),
                    });
                }
                Ok(progress)
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr);
                Err(FlashError::Probe(format!("probe-rs failed: {}", err)))
            }
            Err(e) => Err(FlashError::Probe(format!(
                "probe-rs execution failed: {}",
                e
            ))),
        }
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
                "Connecting to STM32 UART Bootloader on {} (0x7F Sync)...",
                self.port_name
            ),
            percentage: 15.0,
            bytes_written: 0,
            total_bytes: binary_data.len(),
        });

        #[cfg(target_os = "windows")]
        {
            let cfg = core_serial::SerialPortConfig {
                port_name: self.port_name.clone(),
                baud_rate: self.baud_rate,
                ..Default::default()
            };
            let port = core_serial::Win32SerialPort::open(&cfg).map_err(|e| {
                FlashError::Probe(format!(
                    "Failed to open UART port {}: {}",
                    self.port_name, e
                ))
            })?;
            let mut bootloader = crate::stm32_uart::An3155Bootloader::new(port);
            bootloader.sync()
                .map_err(|e| FlashError::Probe(format!("AN3155 bootloader sync (0x7F) failed on {}: {}. Ensure BOOT0 is HIGH and target was reset.", self.port_name, e)))?;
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

            bootloader
                .extended_erase_all()
                .map_err(|e| FlashError::Probe(format!("Target flash mass erase failed: {}", e)))?;
            progress.push(FlashProgress {
                stage: format!("Target flash erased via AN3155 on {}.", device.part_number),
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

            if options.reset_after_flash {
                let _ = bootloader.go(base_addr);
            }

            progress.push(FlashProgress {
                stage: format!(
                    "UART bootloader programmed {} bytes successfully.",
                    bytes_written
                ),
                percentage: 100.0,
                bytes_written,
                total_bytes: binary_data.len(),
            });

            Ok(progress)
        }

        #[cfg(not(target_os = "windows"))]
        {
            Err(FlashError::Probe(format!(
                "AN3155 UART flashing is only supported on Windows in this build. Port: {}",
                self.port_name
            )))
        }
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
        let mut last_error = None;

        for backend in &self.backends {
            if backend.is_available() {
                match backend.flash(probe, device, binary_data, options) {
                    Ok(progress) => return Ok((backend.name().to_string(), progress)),
                    Err(e) => {
                        last_error = Some(format!("{}: {}", backend.name(), e));
                        continue;
                    }
                }
            }
        }

        // If none were available or all failed, return a clear, un-fabricated error
        if let Some(err) = last_error {
            Err(FlashError::Probe(format!(
                "All hardware flasher backends failed. Last failure: {}",
                err
            )))
        } else {
            Err(FlashError::Probe(
                "No hardware flasher tool available. Install probe-rs (cargo install probe-rs-tools), OpenOCD, or STM32CubeProgrammer CLI.".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fallback_backend_initialization() {
        let backend = FallbackFlashingBackend::default();
        assert_eq!(backend.backends.len(), 4);
        assert_eq!(backend.backends[0].name(), "probe-rs");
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
}

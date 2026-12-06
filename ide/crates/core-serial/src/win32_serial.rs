use crate::{Parity, SerialError, SerialPortConfig, StopBits};

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use windows::core::PCWSTR;
    use windows::Win32::Devices::Communication::{
        EscapeCommFunction, GetCommState, PurgeComm, SetCommState, SetCommTimeouts, CLRDTR, CLRRTS,
        COMMTIMEOUTS, DCB, EVENPARITY, NOPARITY, ODDPARITY, ONESTOPBIT, PURGE_RXABORT,
        PURGE_RXCLEAR, PURGE_TXABORT, PURGE_TXCLEAR, SETDTR, SETRTS, TWOSTOPBITS,
    };
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_GENERIC_READ,
        FILE_GENERIC_WRITE, FILE_SHARE_NONE, OPEN_EXISTING,
    };

    pub struct Win32SerialPort {
        handle: HANDLE,
        pub port_name: String,
        pub baud_rate: u32,
    }

    unsafe impl Send for Win32SerialPort {}
    unsafe impl Sync for Win32SerialPort {}

    impl Win32SerialPort {
        pub fn open(config: &SerialPortConfig) -> Result<Self, SerialError> {
            let port_str = if config.port_name.starts_with(r"\\.\") {
                config.port_name.clone()
            } else {
                format!(r"\\.\{}", config.port_name)
            };

            let wide_port: Vec<u16> = port_str.encode_utf16().chain(std::iter::once(0)).collect();

            let handle = unsafe {
                CreateFileW(
                    PCWSTR(wide_port.as_ptr()),
                    FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    HANDLE::default(),
                )
            };

            let handle = match handle {
                Ok(h) if h != INVALID_HANDLE_VALUE => h,
                Err(e) => {
                    let win_code = (e.code().0 as u32) & 0xFFFF;
                    let msg = if win_code == 5 {
                        "Port is in use by another program (error 5). Close PuTTY, Arduino IDE, or any other serial tool, then click Connect.".to_string()
                    } else if win_code == 2 {
                        "Port disappeared (error 2). Replug the adapter, then click Refresh."
                            .to_string()
                    } else {
                        format!("CreateFileW failed (error {}): {}", win_code, e)
                    };
                    return Err(SerialError::OpenFailed(config.port_name.clone(), msg));
                }
                _ => {
                    return Err(SerialError::OpenFailed(
                        config.port_name.clone(),
                        "Invalid handle returned".into(),
                    ));
                }
            };

            // Configure DCB parameters
            let mut dcb = DCB {
                DCBlength: std::mem::size_of::<DCB>() as u32,
                ..Default::default()
            };

            if unsafe { GetCommState(handle, &mut dcb) }.is_err() {
                unsafe {
                    let _ = CloseHandle(handle);
                };
                return Err(SerialError::OpenFailed(
                    config.port_name.clone(),
                    "GetCommState failed".into(),
                ));
            }

            dcb.BaudRate = config.baud_rate;
            dcb.ByteSize = config.data_bits;

            dcb.Parity = match config.parity {
                Parity::None => NOPARITY,
                Parity::Even => EVENPARITY,
                Parity::Odd => ODDPARITY,
            };

            dcb.StopBits = match config.stop_bits {
                StopBits::One => ONESTOPBIT,
                StopBits::Two => TWOSTOPBITS,
            };

            // Enable binary transfer (bit 0) and parity checking (bit 1) when
            // a parity mode is selected. AN3155 needs EVEN parity on the wire.
            dcb._bitfield |= 1;
            if config.parity != Parity::None {
                dcb._bitfield |= 1 << 1;
            }

            if unsafe { SetCommState(handle, &dcb) }.is_err() {
                unsafe {
                    let _ = CloseHandle(handle);
                };
                return Err(SerialError::OpenFailed(
                    config.port_name.clone(),
                    "SetCommState failed".into(),
                ));
            }

            // Configure read/write timeouts (100ms total timeout for responsive streaming)
            let timeouts = COMMTIMEOUTS {
                ReadIntervalTimeout: 50,
                ReadTotalTimeoutMultiplier: 1,
                ReadTotalTimeoutConstant: 100,
                WriteTotalTimeoutMultiplier: 1,
                WriteTotalTimeoutConstant: 1000,
            };

            if unsafe { SetCommTimeouts(handle, &timeouts) }.is_err() {
                unsafe {
                    let _ = CloseHandle(handle);
                };
                return Err(SerialError::OpenFailed(
                    config.port_name.clone(),
                    "SetCommTimeouts failed".into(),
                ));
            }

            let port = Self {
                handle,
                port_name: config.port_name.clone(),
                baud_rate: config.baud_rate,
            };

            // Set initial DTR / RTS lines
            let _ = port.set_dtr(config.dtr);
            let _ = port.set_rts(config.rts);

            Ok(port)
        }

        pub fn set_dtr(&self, high: bool) -> Result<(), SerialError> {
            let func = if high { SETDTR } else { CLRDTR };
            unsafe {
                EscapeCommFunction(self.handle, func)
                    .map_err(|e| SerialError::Io(format!("set_dtr failed: {}", e)))
            }
        }

        pub fn set_rts(&self, high: bool) -> Result<(), SerialError> {
            let func = if high { SETRTS } else { CLRRTS };
            unsafe {
                EscapeCommFunction(self.handle, func)
                    .map_err(|e| SerialError::Io(format!("set_rts failed: {}", e)))
            }
        }

        /// Automated hardware BOOT0 / NRST pin sequencing for STM32 bootloader entry
        pub fn trigger_stm32_bootloader_sequence(&self) -> Result<(), SerialError> {
            // Sequence for USB-TTL adapters (e.g. CP2102, FT232, CH340):
            // 1. Assert BOOT0 high (DTR high)
            // 2. Assert NRST low / active reset (RTS low)
            // 3. Wait 100ms
            // 4. Deassert NRST high (RTS high) to let MCU boot into System Memory
            // 5. Wait 50ms for bootloader clock sync
            self.set_dtr(true)?;
            self.set_rts(false)?;
            std::thread::sleep(std::time::Duration::from_millis(100));
            self.set_rts(true)?;
            std::thread::sleep(std::time::Duration::from_millis(50));
            Ok(())
        }

        pub fn purge(&self) -> Result<(), SerialError> {
            unsafe {
                PurgeComm(
                    self.handle,
                    PURGE_RXABORT | PURGE_RXCLEAR | PURGE_TXABORT | PURGE_TXCLEAR,
                )
                .map_err(|e| SerialError::Io(format!("PurgeComm failed: {}", e)))
            }
        }

        pub fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
            let mut bytes_written = 0u32;
            let res = unsafe { WriteFile(self.handle, Some(data), Some(&mut bytes_written), None) };
            match res {
                Ok(_) => Ok(bytes_written as usize),
                Err(e) => Err(SerialError::Io(format!("WriteFile failed: {}", e))),
            }
        }

        pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, SerialError> {
            let mut bytes_read = 0u32;
            let res = unsafe { ReadFile(self.handle, Some(buffer), Some(&mut bytes_read), None) };
            match res {
                Ok(_) => Ok(bytes_read as usize),
                Err(e) => Err(SerialError::Io(format!("ReadFile failed: {}", e))),
            }
        }

        /// Enumerate connected serial/COM ports from Windows Registry (HARDWARE\DEVICEMAP\SERIALCOMM)
        pub fn enumerate_ports() -> Vec<String> {
            use windows::core::w;
            use windows::Win32::System::Registry::{
                RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY_LOCAL_MACHINE, KEY_READ,
            };

            let mut ports = Vec::new();
            let mut hkey = windows::Win32::System::Registry::HKEY::default();

            let status = unsafe {
                RegOpenKeyExW(
                    HKEY_LOCAL_MACHINE,
                    w!("HARDWARE\\DEVICEMAP\\SERIALCOMM"),
                    0,
                    KEY_READ,
                    &mut hkey,
                )
            };

            if status.is_err() {
                return ports;
            }

            let mut index = 0u32;
            let mut value_name = [0u16; 256];
            let mut data = [0u8; 512];

            loop {
                let mut value_len = value_name.len() as u32;
                let mut data_len = data.len() as u32;
                let mut value_type = 0u32;

                let res = unsafe {
                    RegEnumValueW(
                        hkey,
                        index,
                        windows::core::PWSTR(value_name.as_mut_ptr()),
                        &mut value_len,
                        None,
                        Some(&mut value_type),
                        Some(data.as_mut_ptr()),
                        Some(&mut data_len),
                    )
                };

                if res.is_err() {
                    break;
                }

                index += 1;

                // Value is REG_SZ (UTF-16 null-terminated)
                let slice = unsafe {
                    std::slice::from_raw_parts(data.as_ptr() as *const u16, (data_len as usize) / 2)
                };
                let port_name = String::from_utf16_lossy(slice)
                    .trim_matches('\0')
                    .to_string();
                if port_name.starts_with("COM") {
                    ports.push(port_name);
                }
            }

            unsafe {
                let _ = RegCloseKey(hkey);
            }

            ports.sort();
            ports
        }
    }

    impl Drop for Win32SerialPort {
        fn drop(&mut self) {
            if self.handle != INVALID_HANDLE_VALUE {
                unsafe {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod non_windows_impl {
    use super::*;

    pub struct Win32SerialPort {
        pub port_name: String,
        pub baud_rate: u32,
    }

    impl Win32SerialPort {
        pub fn open(config: &SerialPortConfig) -> Result<Self, SerialError> {
            Ok(Self {
                port_name: config.port_name.clone(),
                baud_rate: config.baud_rate,
            })
        }

        pub fn set_dtr(&self, _high: bool) -> Result<(), SerialError> {
            Ok(())
        }

        pub fn set_rts(&self, _high: bool) -> Result<(), SerialError> {
            Ok(())
        }

        pub fn trigger_stm32_bootloader_sequence(&self) -> Result<(), SerialError> {
            Ok(())
        }

        pub fn purge(&self) -> Result<(), SerialError> {
            Ok(())
        }

        pub fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
            Ok(data.len())
        }

        pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, SerialError> {
            Ok(buffer.len())
        }

        pub fn enumerate_ports() -> Vec<String> {
            Vec::new()
        }
    }
}

#[cfg(not(windows))]
pub use non_windows_impl::Win32SerialPort;
#[cfg(windows)]
pub use windows_impl::Win32SerialPort;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_serial_config_formatting() {
        let config = SerialPortConfig {
            port_name: "COM4".into(),
            baud_rate: 115200,
            data_bits: 8,
            parity: Parity::Even,
            stop_bits: StopBits::One,
            ..Default::default()
        };

        assert_eq!(config.port_name, "COM4");
        assert_eq!(config.baud_rate, 115200);
        assert_eq!(config.parity, Parity::Even);
    }
}

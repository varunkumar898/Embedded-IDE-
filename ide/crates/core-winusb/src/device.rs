use crate::error::WinUsbError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StLinkModel {
    V2,
    V2_1,
    V3,
    V3E,
    Unknown(u16),
}

impl StLinkModel {
    pub fn from_pid(pid: u16) -> Self {
        match pid {
            0x3748 => StLinkModel::V2,
            0x374B => StLinkModel::V2_1,
            0x374E => StLinkModel::V3E,
            0x374F | 0x3752 | 0x3753 => StLinkModel::V3,
            other => StLinkModel::Unknown(other),
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            StLinkModel::V2 => "ST-LINK/V2",
            StLinkModel::V2_1 => "ST-LINK/V2-1 (Nucleo)",
            StLinkModel::V3 => "ST-LINK/V3",
            StLinkModel::V3E => "ST-LINK/V3E",
            StLinkModel::Unknown(_) => "ST-LINK Compatible",
        }
    }

    pub fn is_supported(&self) -> bool {
        matches!(self, StLinkModel::V2 | StLinkModel::V2_1)
    }

    pub fn verification_status(&self) -> &'static str {
        match self {
            StLinkModel::V2 | StLinkModel::V2_1 => "Supported",
            StLinkModel::V3 | StLinkModel::V3E => "Detected (not yet verified)",
            StLinkModel::Unknown(_) => "Detected (not yet verified)",
        }
    }

    /// Default bulk endpoint addresses for ST-LINK models
    pub fn default_endpoints(&self) -> (u8, u8) {
        // (EP_OUT, EP_IN)
        match self {
            StLinkModel::V2 => (0x02, 0x81),
            StLinkModel::V2_1 => (0x01, 0x81),
            StLinkModel::V3 | StLinkModel::V3E => (0x01, 0x81),
            StLinkModel::Unknown(_) => (0x01, 0x81),
        }
    }
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Devices::Usb::{
        WinUsb_Free, WinUsb_Initialize, WinUsb_ReadPipe, WinUsb_SetPipePolicy, WinUsb_WritePipe,
        PIPE_TRANSFER_TIMEOUT, WINUSB_INTERFACE_HANDLE,
    };
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ,
        FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    pub struct WinUsbDevice {
        file_handle: HANDLE,
        winusb_handle: WINUSB_INTERFACE_HANDLE,
        pub path: String,
        pub model: StLinkModel,
        pub ep_out: u8,
        pub ep_in: u8,
    }

    // Windows handles can be safely sent across threads if properly synchronized
    unsafe impl Send for WinUsbDevice {}
    unsafe impl Sync for WinUsbDevice {}

    impl WinUsbDevice {
        pub fn open(device_path: &str, model: StLinkModel) -> Result<Self, WinUsbError> {
            let wide_path: Vec<u16> = device_path
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();

            let file_handle = unsafe {
                CreateFileW(
                    PCWSTR(wide_path.as_ptr()),
                    FILE_GENERIC_READ.0 | FILE_GENERIC_WRITE.0,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    None,
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED,
                    HANDLE::default(),
                )
            };

            let file_handle = match file_handle {
                Ok(h) if h != INVALID_HANDLE_VALUE => h,
                Err(e) => {
                    return Err(WinUsbError::DeviceOpenFailed {
                        path: device_path.to_string(),
                        os_error: format!("Error opening device file: {}", e),
                    });
                }
                _ => {
                    return Err(WinUsbError::DeviceOpenFailed {
                        path: device_path.to_string(),
                        os_error: "Invalid handle returned by CreateFileW".into(),
                    });
                }
            };

            let mut winusb_handle = WINUSB_INTERFACE_HANDLE::default();
            let init_result = unsafe { WinUsb_Initialize(file_handle, &mut winusb_handle) };

            if let Err(e) = init_result {
                unsafe {
                    let _ = CloseHandle(file_handle);
                };
                return Err(WinUsbError::DriverNotBound {
                    path: device_path.to_string(),
                    help_message: format!(
                        "WinUsb_Initialize failed: {}. The device is likely not bound to WinUSB.sys. \
                        Run Zadig to replace the driver with WinUSB or use 'pnputil.exe /add-driver stlink_winusb.inf /install'.",
                        e
                    ),
                });
            }

            let (ep_out, ep_in) = model.default_endpoints();
            let mut device = Self {
                file_handle,
                winusb_handle,
                path: device_path.to_string(),
                model,
                ep_out,
                ep_in,
            };

            // Set default 2000ms timeouts on endpoints
            let _ = device.set_timeout(ep_out, 2000);
            let _ = device.set_timeout(ep_in, 2000);

            Ok(device)
        }

        pub fn set_timeout(&mut self, pipe_id: u8, timeout_ms: u32) -> Result<(), WinUsbError> {
            let timeout_bytes = timeout_ms.to_le_bytes();
            let res = unsafe {
                WinUsb_SetPipePolicy(
                    self.winusb_handle,
                    pipe_id,
                    PIPE_TRANSFER_TIMEOUT,
                    4,
                    timeout_bytes.as_ptr() as *const c_void,
                )
            };
            match res {
                Ok(_) => Ok(()),
                Err(e) => Err(WinUsbError::QueryInterfaceFailed(format!(
                    "Set pipe timeout failed: {}",
                    e
                ))),
            }
        }

        pub fn write_bulk(&mut self, data: &[u8]) -> Result<usize, WinUsbError> {
            let mut written = 0u32;
            let res = unsafe {
                WinUsb_WritePipe(
                    self.winusb_handle,
                    self.ep_out,
                    data,
                    Some(&mut written),
                    None,
                )
            };
            match res {
                Ok(_) => Ok(written as usize),
                Err(e) => Err(WinUsbError::WriteFailed {
                    pipe_id: self.ep_out,
                    os_error: format!("{}", e),
                }),
            }
        }

        pub fn read_bulk(&mut self, buffer: &mut [u8]) -> Result<usize, WinUsbError> {
            let mut read_bytes = 0u32;
            let res = unsafe {
                WinUsb_ReadPipe(
                    self.winusb_handle,
                    self.ep_in,
                    Some(buffer),
                    Some(&mut read_bytes),
                    None,
                )
            };
            match res {
                Ok(_) => Ok(read_bytes as usize),
                Err(e) => Err(WinUsbError::ReadFailed {
                    pipe_id: self.ep_in,
                    os_error: format!("{}", e),
                }),
            }
        }
    }

    impl Drop for WinUsbDevice {
        fn drop(&mut self) {
            unsafe {
                if !self.winusb_handle.is_invalid() {
                    let _ = WinUsb_Free(self.winusb_handle);
                }
                if self.file_handle != INVALID_HANDLE_VALUE {
                    let _ = CloseHandle(self.file_handle);
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod non_windows_impl {
    use super::*;

    pub struct WinUsbDevice {
        pub path: String,
        pub model: StLinkModel,
        pub ep_out: u8,
        pub ep_in: u8,
    }

    impl WinUsbDevice {
        pub fn open(device_path: &str, model: StLinkModel) -> Result<Self, WinUsbError> {
            let (ep_out, ep_in) = model.default_endpoints();
            Ok(Self {
                path: device_path.to_string(),
                model,
                ep_out,
                ep_in,
            })
        }

        pub fn set_timeout(&mut self, _pipe_id: u8, _timeout_ms: u32) -> Result<(), WinUsbError> {
            Ok(())
        }

        pub fn write_bulk(&mut self, data: &[u8]) -> Result<usize, WinUsbError> {
            Ok(data.len())
        }

        pub fn read_bulk(&mut self, buffer: &mut [u8]) -> Result<usize, WinUsbError> {
            Ok(buffer.len())
        }
    }
}

#[cfg(not(windows))]
pub use non_windows_impl::WinUsbDevice;
#[cfg(windows)]
pub use windows_impl::WinUsbDevice;

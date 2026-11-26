use crate::device::StLinkModel;
use crate::error::WinUsbError;
use serde::{Deserialize, Serialize};

pub const ST_VENDOR_ID: u16 = 0x0483;
pub const STLINK_PIDS: &[u16] = &[
    0x3748, // ST-LINK/V2
    0x374B, // ST-LINK/V2-1
    0x374E, // ST-LINK/V3E
    0x374F, // ST-LINK/V3
    0x3752, // ST-LINK/V3
    0x3753, // ST-LINK/V3
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DiscoveredComPort {
    pub port_name: String,
    pub friendly_name: String,
    pub hardware_id: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub problem_code: Option<u32>,
}

impl DiscoveredComPort {
    pub fn display_string(&self) -> String {
        let base_name = {
            let trimmed = self.friendly_name.trim();
            if let Some(pos) = trimmed.rfind(" (COM") {
                trimmed[..pos].trim()
            } else {
                trimmed
            }
        };

        match (self.vid, self.pid) {
            (Some(v), Some(p)) => format!(
                "{} - {} (VID {:04X}, PID {:04X})",
                self.port_name, base_name, v, p
            ),
            _ => format!("{} - {}", self.port_name, base_name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawUsbDeviceInfo {
    pub vid: u16,
    pub pid: u16,
    pub device_path: String,
}

pub fn parse_vid_pid_from_str(s: &str) -> Option<(u16, u16)> {
    let upper = s.to_ascii_uppercase();
    let vid_pos = upper.find("VID_")?;
    let pid_pos = upper.find("PID_")?;

    let vid_str = &upper[vid_pos + 4..vid_pos + 8];
    let pid_str = &upper[pid_pos + 4..pid_pos + 8];

    let vid = u16::from_str_radix(vid_str, 16).ok()?;
    let pid = u16::from_str_radix(pid_str, 16).ok()?;
    Some((vid, pid))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StLinkDeviceInfo {
    pub vendor_id: u16,
    pub product_id: u16,
    pub model: StLinkModel,
    pub device_path: String,
    pub interface_guid: Option<String>,
    pub serial_number: Option<String>,
    pub is_winusb_bound: bool,
    pub diagnostic_status: String,
}

impl StLinkDeviceInfo {
    pub fn is_stlink(vid: u16, pid: u16) -> bool {
        vid == ST_VENDOR_ID && STLINK_PIDS.contains(&pid)
    }

    pub fn parse_vid_pid_from_path(path: &str) -> Option<(u16, u16)> {
        let upper = path.to_ascii_uppercase();
        let vid_pos = upper.find("VID_")?;
        let pid_pos = upper.find("PID_")?;

        let vid_str = &upper[vid_pos + 4..vid_pos + 8];
        let pid_str = &upper[pid_pos + 4..pid_pos + 8];

        let vid = u16::from_str_radix(vid_str, 16).ok()?;
        let pid = u16::from_str_radix(pid_str, 16).ok()?;
        Some((vid, pid))
    }
}

#[cfg(windows)]
mod windows_enum {
    use super::*;
    use windows::core::{w, GUID, PCWSTR};
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW,
        SetupDiGetDeviceInterfaceDetailW, SetupDiGetDeviceRegistryPropertyW, SetupDiOpenDevRegKey,
        DICS_FLAG_GLOBAL, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, DIREG_DEV, HDEVINFO,
        SETUP_DI_REGISTRY_PROPERTY, SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    };
    use windows::Win32::Devices::Usb::{WinUsb_Free, WinUsb_Initialize, WINUSB_INTERFACE_HANDLE};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ,
        FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE,
        KEY_READ,
    };

    pub fn enumerate_stlink_devices() -> Result<Vec<StLinkDeviceInfo>, WinUsbError> {
        let mut devices = Vec::new();
        let mut seen_paths = std::collections::HashSet::new();

        // Query all recognized interface GUIDs for ST-LINK / WinUSB
        let interface_guids = [
            GUID::from_u128(0x38F55FD8_3E1F_420F_B6DA_992673904B8F), // ST-LINK official WinUSB GUID
            GUID::from_u128(0xA5DCBF10_6530_11D2_901F_00C04FB951ED), // Standard USB Device Interface GUID
            GUID::from_u128(0xDEE82443_4555_40E8_8B9A_41F237F37478), // Microsoft generic WinUSB GUID
        ];

        for guid in &interface_guids {
            let dev_info = unsafe {
                SetupDiGetClassDevsW(
                    Some(guid),
                    PCWSTR::null(),
                    None,
                    DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
                )
            };

            let dev_info = match dev_info {
                Ok(handle) if !handle.is_invalid() => handle,
                _ => continue,
            };

            let mut member_index = 0u32;
            loop {
                let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                    cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                    ..Default::default()
                };

                let enum_ok = unsafe {
                    SetupDiEnumDeviceInterfaces(dev_info, None, guid, member_index, &mut iface_data)
                };

                if enum_ok.is_err() {
                    break;
                }

                member_index += 1;

                let mut required_size = 0u32;
                let _ = unsafe {
                    SetupDiGetDeviceInterfaceDetailW(
                        dev_info,
                        &iface_data,
                        None,
                        0,
                        Some(&mut required_size),
                        None,
                    )
                };

                if required_size == 0 {
                    continue;
                }

                let mut detail_buffer = vec![0u8; required_size as usize];
                let detail_data =
                    detail_buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                unsafe {
                    (*detail_data).cbSize =
                        std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                }

                let detail_ok = unsafe {
                    SetupDiGetDeviceInterfaceDetailW(
                        dev_info,
                        &iface_data,
                        Some(detail_data),
                        required_size,
                        None,
                        None,
                    )
                };

                if detail_ok.is_ok() {
                    let path_slice = unsafe {
                        let path_ptr = (*detail_data).DevicePath.as_ptr();
                        let mut len = 0;
                        while *path_ptr.add(len) != 0 {
                            len += 1;
                        }
                        std::slice::from_raw_parts(path_ptr, len)
                    };

                    let path_str = String::from_utf16_lossy(path_slice);

                    if seen_paths.contains(&path_str) {
                        continue;
                    }

                    if let Some((vid, pid)) = StLinkDeviceInfo::parse_vid_pid_from_path(&path_str) {
                        if StLinkDeviceInfo::is_stlink(vid, pid) {
                            seen_paths.insert(path_str.clone());
                            let model = StLinkModel::from_pid(pid);
                            let (is_bound, status) = check_winusb_binding(&path_str);

                            devices.push(StLinkDeviceInfo {
                                vendor_id: vid,
                                product_id: pid,
                                model,
                                device_path: path_str,
                                interface_guid: Some(format!("{:?}", guid)),
                                serial_number: None,
                                is_winusb_bound: is_bound,
                                diagnostic_status: status,
                            });
                        }
                    }
                }
            }

            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(dev_info);
            }
        }

        Ok(devices)
    }

    fn check_winusb_binding(device_path: &str) -> (bool, String) {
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

        match file_handle {
            Ok(h) if h != INVALID_HANDLE_VALUE => {
                let mut winusb_handle = WINUSB_INTERFACE_HANDLE::default();
                let init_res = unsafe { WinUsb_Initialize(h, &mut winusb_handle) };
                if init_res.is_ok() {
                    unsafe {
                        let _ = WinUsb_Free(winusb_handle);
                        let _ = CloseHandle(h);
                    }
                    (
                        true,
                        "WinUSB bound and verified ready for direct USB bulk transfer".into(),
                    )
                } else {
                    unsafe {
                        let _ = CloseHandle(h);
                    }
                    (
                        false,
                        "Device opened but WinUSB is not bound. Run Zadig or install WinUSB INF to use this probe.".into()
                    )
                }
            }
            Err(e) => (
                false,
                format!(
                    "Cannot open device handle ({}). WinUSB driver likely missing.",
                    e
                ),
            ),
            _ => (
                false,
                "Device handle invalid. Check permissions or driver binding.".into(),
            ),
        }
    }

    pub fn enumerate_com_ports() -> Vec<DiscoveredComPort> {
        let mut ports = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // GUID_DEVINTERFACE_COMPORT: {86E0D1E0-8089-11D0-9CE4-08003E301F73}
        let comport_guid = GUID::from_u128(0x86E0D1E0_8089_11D0_9CE4_08003E301F73);

        let dev_info = unsafe {
            SetupDiGetClassDevsW(
                Some(&comport_guid),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };

        if let Ok(dev_info) = dev_info {
            if !dev_info.is_invalid() {
                let mut member_index = 0u32;
                loop {
                    let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                        cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                        ..Default::default()
                    };

                    let enum_ok = unsafe {
                        SetupDiEnumDeviceInterfaces(
                            dev_info,
                            None,
                            &comport_guid,
                            member_index,
                            &mut iface_data,
                        )
                    };

                    if enum_ok.is_err() {
                        break;
                    }
                    member_index += 1;

                    let mut devinfo_data = SP_DEVINFO_DATA {
                        cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
                        ..Default::default()
                    };

                    let mut required_size = 0u32;
                    let _ = unsafe {
                        SetupDiGetDeviceInterfaceDetailW(
                            dev_info,
                            &iface_data,
                            None,
                            0,
                            Some(&mut required_size),
                            Some(&mut devinfo_data),
                        )
                    };

                    if required_size == 0 {
                        continue;
                    }

                    let mut detail_buffer = vec![0u8; required_size as usize];
                    let detail_data =
                        detail_buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                    unsafe {
                        (*detail_data).cbSize =
                            std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
                    }

                    let detail_ok = unsafe {
                        SetupDiGetDeviceInterfaceDetailW(
                            dev_info,
                            &iface_data,
                            Some(detail_data),
                            required_size,
                            None,
                            Some(&mut devinfo_data),
                        )
                    };

                    if detail_ok.is_ok() {
                        let friendly_name = get_device_property_string(
                            dev_info,
                            &mut devinfo_data,
                            SPDRP_FRIENDLYNAME,
                        )
                        .unwrap_or_else(|| "USB Serial Device".into());

                        let hardware_id = get_device_property_string(
                            dev_info,
                            &mut devinfo_data,
                            SPDRP_HARDWAREID,
                        )
                        .unwrap_or_default();

                        let (vid, pid) = parse_vid_pid_from_str(&hardware_id)
                            .or_else(|| parse_vid_pid_from_str(&friendly_name))
                            .unzip();

                        let port_name = get_device_port_name(dev_info, &mut devinfo_data)
                            .or_else(|| extract_com_from_string(&friendly_name))
                            .unwrap_or_default();

                        if !port_name.is_empty() && !seen.contains(&port_name) {
                            seen.insert(port_name.clone());
                            ports.push(DiscoveredComPort {
                                port_name,
                                friendly_name,
                                hardware_id,
                                vid,
                                pid,
                                problem_code: None,
                            });
                        }
                    }
                }

                unsafe {
                    let _ = SetupDiDestroyDeviceInfoList(dev_info);
                }
            }
        }

        // Fallback: HARDWARE\DEVICEMAP\SERIALCOMM
        let registry_ports = read_serialcomm_registry();
        for port in registry_ports {
            if !seen.contains(&port) {
                seen.insert(port.clone());
                ports.push(DiscoveredComPort {
                    port_name: port.clone(),
                    friendly_name: format!("Serial Port ({})", port),
                    hardware_id: format!("REGISTRY\\{}", port),
                    vid: None,
                    pid: None,
                    problem_code: None,
                });
            }
        }

        ports.sort_by(|a, b| a.port_name.cmp(&b.port_name));
        ports
    }

    fn get_device_property_string(
        dev_info: HDEVINFO,
        devinfo_data: &mut SP_DEVINFO_DATA,
        prop: SETUP_DI_REGISTRY_PROPERTY,
    ) -> Option<String> {
        let mut reg_data_type = 0u32;
        let mut buffer = [0u8; 512];
        let mut required_size = 0u32;

        let ok = unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                dev_info,
                devinfo_data,
                prop,
                Some(&mut reg_data_type),
                Some(&mut buffer),
                Some(&mut required_size),
            )
        };

        if ok.is_ok() && required_size > 0 {
            let u16_slice = unsafe {
                std::slice::from_raw_parts(
                    buffer.as_ptr() as *const u16,
                    (required_size as usize) / 2,
                )
            };
            let s = String::from_utf16_lossy(u16_slice)
                .trim_matches('\0')
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }

    fn get_device_port_name(
        dev_info: HDEVINFO,
        devinfo_data: &mut SP_DEVINFO_DATA,
    ) -> Option<String> {
        let hkey = unsafe {
            SetupDiOpenDevRegKey(
                dev_info,
                devinfo_data,
                DICS_FLAG_GLOBAL.0,
                0,
                DIREG_DEV,
                KEY_READ.0,
            )
        };

        if let Ok(key) = hkey {
            if !key.is_invalid() {
                let mut data = [0u8; 256];
                let mut data_len = data.len() as u32;
                let res = unsafe {
                    RegQueryValueExW(
                        key,
                        w!("PortName"),
                        None,
                        None,
                        Some(data.as_mut_ptr()),
                        Some(&mut data_len),
                    )
                };
                unsafe {
                    let _ = RegCloseKey(key);
                }
                if res.is_ok() && data_len > 0 {
                    let u16_slice = unsafe {
                        std::slice::from_raw_parts(
                            data.as_ptr() as *const u16,
                            (data_len as usize) / 2,
                        )
                    };
                    let port = String::from_utf16_lossy(u16_slice)
                        .trim_matches('\0')
                        .to_string();
                    if port.starts_with("COM") {
                        return Some(port);
                    }
                }
            }
        }
        None
    }

    fn extract_com_from_string(s: &str) -> Option<String> {
        let open_paren = s.rfind("(COM")?;
        let close_paren = s[open_paren..].find(')')?;
        Some(s[open_paren + 1..open_paren + close_paren].to_string())
    }

    fn read_serialcomm_registry() -> Vec<String> {
        let mut ports = Vec::new();
        let mut hkey = HKEY::default();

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
        let mut val_name = [0u16; 256];
        let mut data = [0u8; 256];

        loop {
            let mut val_len = val_name.len() as u32;
            let mut data_len = data.len() as u32;
            let mut val_type = 0u32;

            let res = unsafe {
                RegEnumValueW(
                    hkey,
                    index,
                    windows::core::PWSTR(val_name.as_mut_ptr()),
                    &mut val_len,
                    None,
                    Some(&mut val_type),
                    Some(data.as_mut_ptr()),
                    Some(&mut data_len),
                )
            };

            if res.is_err() {
                break;
            }
            index += 1;

            let u16_slice = unsafe {
                std::slice::from_raw_parts(data.as_ptr() as *const u16, (data_len as usize) / 2)
            };
            let port_str = String::from_utf16_lossy(u16_slice)
                .trim_matches('\0')
                .to_string();
            if port_str.starts_with("COM") {
                ports.push(port_str);
            }
        }

        unsafe {
            let _ = RegCloseKey(hkey);
        }
        ports
    }

    pub fn enumerate_raw_usb_devices() -> Vec<RawUsbDeviceInfo> {
        let mut devices = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // Standard USB Device Interface GUID: {A5DCBF10-6530-11D2-901F-00C04FB951ED}
        let usb_guid = GUID::from_u128(0xA5DCBF10_6530_11D2_901F_00C04FB951ED);
        let dev_info = unsafe {
            SetupDiGetClassDevsW(
                Some(&usb_guid),
                PCWSTR::null(),
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };

        let dev_info = match dev_info {
            Ok(handle) if !handle.is_invalid() => handle,
            _ => return devices,
        };

        let mut member_index = 0u32;
        loop {
            let mut iface_data = SP_DEVICE_INTERFACE_DATA {
                cbSize: std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
                ..Default::default()
            };

            let enum_ok = unsafe {
                SetupDiEnumDeviceInterfaces(
                    dev_info,
                    None,
                    &usb_guid,
                    member_index,
                    &mut iface_data,
                )
            };

            if enum_ok.is_err() {
                break;
            }
            member_index += 1;

            let mut required_size = 0u32;
            let _ = unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &iface_data,
                    None,
                    0,
                    Some(&mut required_size),
                    None,
                )
            };

            if required_size == 0 {
                continue;
            }

            let mut detail_buffer = vec![0u8; required_size as usize];
            let detail_data = detail_buffer.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            unsafe {
                (*detail_data).cbSize =
                    std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            }

            let detail_ok = unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    dev_info,
                    &iface_data,
                    Some(detail_data),
                    required_size,
                    None,
                    None,
                )
            };

            if detail_ok.is_ok() {
                let path_slice = unsafe {
                    let path_ptr = (*detail_data).DevicePath.as_ptr();
                    let mut len = 0;
                    while *path_ptr.add(len) != 0 {
                        len += 1;
                    }
                    std::slice::from_raw_parts(path_ptr, len)
                };

                let path_str = String::from_utf16_lossy(path_slice);
                if seen.insert(path_str.clone()) {
                    if let Some((vid, pid)) = parse_vid_pid_from_str(&path_str) {
                        devices.push(RawUsbDeviceInfo {
                            vid,
                            pid,
                            device_path: path_str,
                        });
                    }
                }
            }
        }

        unsafe {
            let _ = SetupDiDestroyDeviceInfoList(dev_info);
        }

        devices
    }
}

#[cfg(not(windows))]
mod non_windows_enum {
    use super::*;

    pub fn enumerate_stlink_devices() -> Result<Vec<StLinkDeviceInfo>, WinUsbError> {
        Ok(Vec::new())
    }

    pub fn enumerate_com_ports() -> Vec<DiscoveredComPort> {
        Vec::new()
    }

    pub fn enumerate_raw_usb_devices() -> Vec<RawUsbDeviceInfo> {
        Vec::new()
    }
}

#[cfg(not(windows))]
pub use non_windows_enum::{
    enumerate_com_ports, enumerate_raw_usb_devices, enumerate_stlink_devices,
};
#[cfg(windows)]
pub use windows_enum::{enumerate_com_ports, enumerate_raw_usb_devices, enumerate_stlink_devices};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stlink_pid_parsing() {
        let path1 = r"\\?\usb#vid_0483&pid_374b#066eff535052717267123456#{a5dcbf10-6530-11d2-901f-00c04fb951ed}";
        let (vid, pid) = StLinkDeviceInfo::parse_vid_pid_from_path(path1).unwrap();
        assert_eq!(vid, 0x0483);
        assert_eq!(pid, 0x374B);
        assert!(StLinkDeviceInfo::is_stlink(vid, pid));

        let model = StLinkModel::from_pid(pid);
        assert_eq!(model, StLinkModel::V2_1);
        assert_eq!(model.default_endpoints(), (0x01, 0x81));
    }

    #[test]
    fn test_non_stlink_ignored() {
        let path = r"\\?\usb#vid_1234&pid_5678#serial#{a5dcbf10-6530-11d2-901f-00c04fb951ed}";
        let (vid, pid) = StLinkDeviceInfo::parse_vid_pid_from_path(path).unwrap();
        assert_eq!(vid, 0x1234);
        assert_eq!(pid, 0x5678);
        assert!(!StLinkDeviceInfo::is_stlink(vid, pid));
    }

    #[test]
    fn test_live_devices() {
        if let Ok(devs) = enumerate_stlink_devices() {
            println!("LIVE_DEVICES_COUNT: {}", devs.len());
            for d in devs {
                println!(
                    "LIVE_DEVICE: vid={:04x} pid={:04x} model={:?} bound={} diag={}",
                    d.vendor_id, d.product_id, d.model, d.is_winusb_bound, d.diagnostic_status
                );
            }
        }
    }
}

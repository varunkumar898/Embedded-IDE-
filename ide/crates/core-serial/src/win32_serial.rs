use crate::{FlowControl, Parity, SerialError, SerialPortConfig, StopBits};
use std::io::{Read, Write};
use std::time::Duration;

/// Object-safe serial port interface implemented by real OS ports and mock test ports.
pub trait SerialPortHandle: Send {
    fn port_name(&self) -> &str;
    fn baud_rate(&self) -> u32;
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError>;
    fn write(&mut self, data: &[u8]) -> Result<usize, SerialError>;
    fn flush(&mut self) -> Result<(), SerialError>;
    fn set_dtr(&mut self, level: bool) -> Result<(), SerialError>;
    fn set_rts(&mut self, level: bool) -> Result<(), SerialError>;
    fn clear_buffers(&mut self) -> Result<(), SerialError>;
}

/// Cross-platform serial port backed by `serialport` on Windows, Linux, and macOS.
pub struct SystemSerialPort {
    inner: std::sync::Mutex<Box<dyn serialport::SerialPort>>,
    pub port_name: String,
    pub baud_rate: u32,
}

/// Backwards-compatible alias for `SystemSerialPort`.
pub type Win32SerialPort = SystemSerialPort;

fn map_data_bits(bits: u8) -> Result<serialport::DataBits, SerialError> {
    match bits {
        5 => Ok(serialport::DataBits::Five),
        6 => Ok(serialport::DataBits::Six),
        7 => Ok(serialport::DataBits::Seven),
        8 => Ok(serialport::DataBits::Eight),
        other => Err(SerialError::InvalidConfig(format!(
            "Unsupported data bits: {} (expected 5..=8)",
            other
        ))),
    }
}

fn map_parity(parity: Parity) -> serialport::Parity {
    match parity {
        Parity::None => serialport::Parity::None,
        Parity::Even => serialport::Parity::Even,
        Parity::Odd => serialport::Parity::Odd,
    }
}

fn map_stop_bits(stop_bits: StopBits) -> serialport::StopBits {
    match stop_bits {
        StopBits::One => serialport::StopBits::One,
        StopBits::Two => serialport::StopBits::Two,
    }
}

fn map_flow_control(flow: FlowControl) -> serialport::FlowControl {
    match flow {
        FlowControl::None => serialport::FlowControl::None,
        FlowControl::Software => serialport::FlowControl::Software,
        FlowControl::Hardware => serialport::FlowControl::Hardware,
    }
}

fn classify_open_error(port_name: &str, err: serialport::Error) -> SerialError {
    let desc = err.description.clone();
    let lower = desc.to_ascii_lowercase();
    match err.kind() {
        serialport::ErrorKind::NoDevice => SerialError::PortNotFound(port_name.to_string()),
        serialport::ErrorKind::InvalidInput => SerialError::InvalidConfig(desc),
        serialport::ErrorKind::Io(io_kind) => match io_kind {
            std::io::ErrorKind::NotFound => SerialError::PortNotFound(port_name.to_string()),
            std::io::ErrorKind::PermissionDenied => {
                if lower.contains("busy") || lower.contains("in use") || lower.contains("sharing") {
                    SerialError::PortBusy(port_name.to_string())
                } else {
                    #[cfg(windows)]
                    {
                        // Windows returns ERROR_ACCESS_DENIED (5) when another app holds the COM port.
                        SerialError::PortBusy(port_name.to_string())
                    }
                    #[cfg(not(windows))]
                    {
                        SerialError::PermissionDenied(port_name.to_string())
                    }
                }
            }
            std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::WouldBlock => {
                SerialError::PortBusy(port_name.to_string())
            }
            _ => SerialError::OpenFailed(port_name.to_string(), desc),
        },
        serialport::ErrorKind::Unknown => {
            if lower.contains("busy") || lower.contains("in use") {
                SerialError::PortBusy(port_name.to_string())
            } else if lower.contains("permission") || lower.contains("access is denied") {
                SerialError::PermissionDenied(port_name.to_string())
            } else if lower.contains("not found") || lower.contains("no such") {
                SerialError::PortNotFound(port_name.to_string())
            } else {
                SerialError::OpenFailed(port_name.to_string(), desc)
            }
        }
    }
}

fn classify_io_error(port_name: &str, err: &std::io::Error) -> SerialError {
    if let Some(code) = err.raw_os_error() {
        // Windows: 1167 (ERROR_DEVICE_NOT_CONNECTED), 31 (ERROR_GEN_FAILURE), 22 (ERROR_BAD_COMMAND),
        // 995 (ERROR_OPERATION_ABORTED), 2 (ERROR_FILE_NOT_FOUND)
        // Unix: 6 (ENXIO), 19 (ENODEV), 5 (EIO)
        #[cfg(windows)]
        if matches!(code, 2 | 22 | 31 | 995 | 1167) {
            return SerialError::Unplugged(port_name.to_string());
        }
        #[cfg(not(windows))]
        if matches!(code, 5 | 6 | 19) {
            return SerialError::Unplugged(port_name.to_string());
        }
    }
    match err.kind() {
        std::io::ErrorKind::NotFound
        | std::io::ErrorKind::BrokenPipe
        | std::io::ErrorKind::ConnectionAborted
        | std::io::ErrorKind::ConnectionReset
        | std::io::ErrorKind::UnexpectedEof => SerialError::Unplugged(port_name.to_string()),
        std::io::ErrorKind::PermissionDenied => {
            SerialError::PermissionDenied(port_name.to_string())
        }
        _ => SerialError::Io(err.to_string()),
    }
}

impl SystemSerialPort {
    pub fn open(config: &SerialPortConfig) -> Result<Self, SerialError> {
        if config.port_name.trim().is_empty() || config.port_name == "No serial port" {
            return Err(SerialError::PortNotFound(config.port_name.clone()));
        }
        if config.baud_rate == 0 {
            return Err(SerialError::InvalidBaud(config.baud_rate));
        }

        let data_bits = map_data_bits(config.data_bits)?;
        let parity = map_parity(config.parity);
        let stop_bits = map_stop_bits(config.stop_bits);
        let flow_control = map_flow_control(config.flow_control);

        let mut port = serialport::new(&config.port_name, config.baud_rate)
            .data_bits(data_bits)
            .parity(parity)
            .stop_bits(stop_bits)
            .flow_control(flow_control)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| classify_open_error(&config.port_name, e))?;

        let _ = port.write_data_terminal_ready(config.dtr);
        let _ = port.write_request_to_send(config.rts);

        Ok(Self {
            inner: std::sync::Mutex::new(port),
            port_name: config.port_name.clone(),
            baud_rate: config.baud_rate,
        })
    }

    pub fn set_dtr(&mut self, high: bool) -> Result<(), SerialError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        guard
            .write_data_terminal_ready(high)
            .map_err(|e| SerialError::Io(format!("set_dtr failed: {}", e.description)))
    }

    pub fn set_rts(&mut self, high: bool) -> Result<(), SerialError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        guard
            .write_request_to_send(high)
            .map_err(|e| SerialError::Io(format!("set_rts failed: {}", e.description)))
    }

    /// Automated hardware BOOT0 / NRST pin sequencing for STM32 bootloader entry.
    pub fn trigger_stm32_bootloader_sequence(&mut self) -> Result<(), SerialError> {
        self.set_dtr(true)?;
        self.set_rts(false)?;
        std::thread::sleep(Duration::from_millis(100));
        self.set_rts(true)?;
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    pub fn purge(&mut self) -> Result<(), SerialError> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        guard
            .clear(serialport::ClearBuffer::All)
            .map_err(|e| SerialError::Io(format!("clear buffers failed: {}", e.description)))
    }

    pub fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        match guard.write(data) {
            Ok(n) => Ok(n),
            Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => {
                Err(SerialError::Io("Serial write timed out".to_string()))
            }
            Err(ref e) => Err(classify_io_error(&self.port_name, e)),
        }
    }

    pub fn flush(&mut self) -> Result<(), SerialError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        guard
            .flush()
            .map_err(|e| classify_io_error(&self.port_name, &e))
    }

    pub fn read(&mut self, buffer: &mut [u8]) -> Result<usize, SerialError> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| SerialError::Io("Serial port mutex poisoned".into()))?;
        match guard.read(buffer) {
            Ok(n) => Ok(n),
            Err(ref e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(0),
            Err(ref e) => Err(classify_io_error(&self.port_name, e)),
        }
    }

    /// Enumerate available OS serial ports across Windows, Linux, and macOS.
    pub fn enumerate_ports() -> Vec<String> {
        let mut ports: Vec<String> = serialport::available_ports()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.port_name)
            .collect();
        ports.sort();
        ports.dedup();
        ports
    }
}

impl SerialPortHandle for SystemSerialPort {
    fn port_name(&self) -> &str {
        &self.port_name
    }

    fn baud_rate(&self) -> u32 {
        self.baud_rate
    }

    fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError> {
        SystemSerialPort::read(self, buf)
    }

    fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
        SystemSerialPort::write(self, data)
    }

    fn flush(&mut self) -> Result<(), SerialError> {
        SystemSerialPort::flush(self)
    }

    fn set_dtr(&mut self, level: bool) -> Result<(), SerialError> {
        SystemSerialPort::set_dtr(self, level)
    }

    fn set_rts(&mut self, level: bool) -> Result<(), SerialError> {
        SystemSerialPort::set_rts(self, level)
    }

    fn clear_buffers(&mut self) -> Result<(), SerialError> {
        SystemSerialPort::purge(self)
    }
}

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

    #[test]
    fn test_invalid_config_rejected() {
        let config = SerialPortConfig {
            port_name: "COM4".into(),
            baud_rate: 115200,
            data_bits: 9,
            ..Default::default()
        };
        let err = SystemSerialPort::open(&config).err().unwrap();
        assert!(matches!(err, SerialError::InvalidConfig(_)));
    }
}

//! `core-serial`: Multi-channel serial monitor, RTT, SWO/ITM decoder, real-time waveform plotter, and hex inspector.

pub mod bridge;
pub mod win32_serial;
pub use bridge::{
    generate_zero_bytes_guide, identify_chip_family, scan_serial_bridge_devices,
    DriverInstallerInfo, DtrRtsStrategy, Esp32BootloaderStrategy, PicIcspStrategy, SerialBridge,
    SimulatedSerialBridge, StandardSerialStrategy, Stm32An3155Strategy, UsbSerialChipFamily,
    VcpDeviceStatus, Win32SerialBridge,
};
pub use win32_serial::{SerialPortHandle, SystemSerialPort, Win32SerialPort};

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SerialError {
    #[error("Port {0} is busy or in use by another program")]
    PortBusy(String),
    #[error("Port {0} not found")]
    PortNotFound(String),
    #[error("Device on {0} was unplugged or disconnected")]
    Unplugged(String),
    #[error("Permission denied opening {0}")]
    PermissionDenied(String),
    #[error("Invalid serial configuration: {0}")]
    InvalidConfig(String),
    #[error("Failed to open port {0}: {1}")]
    OpenFailed(String, String),
    #[error("I/O error on port: {0}")]
    Io(String),
    #[error("Invalid baud rate: {0}")]
    InvalidBaud(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChannelKind {
    UartVcp,
    Rtt(u32),
    SwoItm(u8),
    Defmt,
    EspLog,
}

impl ChannelKind {
    pub fn display_name(&self) -> String {
        match self {
            Self::UartVcp => "UART / VCP".into(),
            Self::Rtt(ch) => format!("SEGGER RTT (Ch {})", ch),
            Self::SwoItm(port) => format!("SWO / ITM (Port {})", port),
            Self::Defmt => "Rust defmt Decoder".into(),
            Self::EspLog => "ESP-IDF Log Decoder".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SerialDisplayMode {
    Text,
    Hex,
    Plotter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineEnding {
    None,
    Lf,
    Cr,
    CrLf,
}

impl LineEnding {
    pub fn as_bytes(&self) -> &'static [u8] {
        match self {
            Self::None => b"",
            Self::Lf => b"\n",
            Self::Cr => b"\r",
            Self::CrLf => b"\r\n",
        }
    }

    pub fn display_label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Lf => "LF (\\n)",
            Self::Cr => "CR (\\r)",
            Self::CrLf => "CRLF (\\r\\n)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Parity {
    None,
    Even,
    Odd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopBits {
    One,
    Two,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowControl {
    None,
    Software,
    Hardware,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialPortConfig {
    pub port_name: String,
    pub baud_rate: u32,
    pub data_bits: u8,
    pub parity: Parity,
    pub stop_bits: StopBits,
    pub flow_control: FlowControl,
    pub dtr: bool,
    pub rts: bool,
    pub auto_reconnect: bool,
}

impl Default for SerialPortConfig {
    fn default() -> Self {
        Self {
            port_name: "COM3".into(),
            baud_rate: 115200,
            data_bits: 8,
            parity: Parity::None,
            stop_bits: StopBits::One,
            flow_control: FlowControl::None,
            dtr: false,
            rts: false,
            auto_reconnect: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SerialPortState {
    NoPorts,
    DriverProblem { port: String, code: u32 },
    InUse { port: String },
    Disappeared { port: String },
    PermissionDenied { port: String },
    Error { port: String, detail: String },
    Opened { port: String, baud: u32 },
    Closed,
}

impl SerialPortState {
    pub fn message(&self) -> String {
        match self {
            Self::NoPorts => "No serial port found. Plug in the USB-TTL adapter. If it is plugged in, check Device Manager -> Ports for a yellow warning.".into(),
            Self::DriverProblem { port, code } => format!("{} has a driver problem (code {}: driver not installed). Install the adapter's Windows ARM64 driver, then click Refresh.", port, code),
            Self::InUse { port } => format!("{} is in use by another program. Close PuTTY, Arduino IDE, or any other serial tool, then click Connect.", port),
            Self::Disappeared { port } => format!("{} disappeared. Replug the adapter, then click Refresh.", port),
            Self::PermissionDenied { port } => format!("Permission denied opening {}. Check device permissions (e.g. dialout/uucp group on Linux or close conflicting tools).", port),
            Self::Error { port, detail } => format!("Serial error on {}: {}", port, detail),
            Self::Opened { port, baud } => format!("Connected to {} at {} 8N1.", port, baud),
            Self::Closed => "Disconnected.".into(),
        }
    }

    pub fn from_error(port: &str, err: &SerialError) -> Self {
        match err {
            SerialError::PortBusy(p) => Self::InUse { port: p.clone() },
            SerialError::PortNotFound(p) | SerialError::Unplugged(p) => {
                Self::Disappeared { port: p.clone() }
            }
            SerialError::PermissionDenied(p) => Self::PermissionDenied { port: p.clone() },
            SerialError::InvalidConfig(detail)
            | SerialError::OpenFailed(_, detail)
            | SerialError::Io(detail) => Self::Error {
                port: port.to_string(),
                detail: detail.clone(),
            },
            SerialError::InvalidBaud(b) => Self::Error {
                port: port.to_string(),
                detail: format!("Invalid baud rate: {}", b),
            },
        }
    }
}

pub fn format_wiring_check_banner(port: &str) -> String {
    format!("No data from {}. Check: adapter TX -> PA10 (MCU RX), adapter RX -> PA9 (MCU TX), GND to GND, and firmware is running. The TX and RX wires cross over.", port)
}

/// Helper replicating firmware fixed-point float formatting (value * 100 with round-half-away-from-zero)
pub fn format_c_fixed_point_2dp(val: f64) -> String {
    let val_x100 = if val >= 0.0 {
        (val * 100.0 + 0.5) as i64
    } else {
        (val * 100.0 - 0.5) as i64
    };

    let sign = if val_x100 < 0 { "-" } else { "" };
    let abs_val = val_x100.abs();
    let int_part = abs_val / 100;
    let frac_part = abs_val % 100;
    format!("{}{}.{:02}", sign, int_part, frac_part)
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlotPoint {
    pub series: String,
    pub timestamp_ms: u64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerialMacro {
    pub label: String,
    pub command: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerialDirection {
    Tx,
    Rx,
}

impl SerialDirection {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
        }
    }
}

pub struct TelemetryRingBuffer {
    capacity: usize,
    buffer: VecDeque<String>,
    raw_bytes: VecDeque<u8>,
    directional_packets: VecDeque<(SerialDirection, Vec<u8>)>,
}

impl TelemetryRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            buffer: VecDeque::with_capacity(capacity),
            raw_bytes: VecDeque::with_capacity(capacity * 64),
            directional_packets: VecDeque::with_capacity(capacity),
        }
    }

    pub fn push_line(&mut self, line: String) {
        if self.buffer.len() >= self.capacity {
            self.buffer.pop_front();
        }
        self.buffer.push_back(line);
    }

    pub fn push_raw(&mut self, data: &[u8]) {
        for &b in data {
            if self.raw_bytes.len() >= self.capacity * 64 {
                self.raw_bytes.pop_front();
            }
            self.raw_bytes.push_back(b);
        }
    }

    pub fn push_directional_raw(&mut self, dir: SerialDirection, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.push_raw(data);
        if let Some((last_dir, last_bytes)) = self.directional_packets.back_mut() {
            if *last_dir == dir && last_bytes.len() < 16 {
                let take = (16 - last_bytes.len()).min(data.len());
                last_bytes.extend_from_slice(&data[..take]);
                if take < data.len() {
                    self.push_directional_raw_chunks(dir, &data[take..]);
                }
                return;
            }
        }
        self.push_directional_raw_chunks(dir, data);
    }

    fn push_directional_raw_chunks(&mut self, dir: SerialDirection, data: &[u8]) {
        for chunk in data.chunks(16) {
            if self.directional_packets.len() >= self.capacity {
                self.directional_packets.pop_front();
            }
            self.directional_packets.push_back((dir, chunk.to_vec()));
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.buffer.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.raw_bytes.clear();
        self.directional_packets.clear();
    }

    /// Generates directional Hex dump view with clear `[TX]` / `[RX]` markers (16 bytes per line).
    pub fn generate_directional_hex_dump(&self, max_lines: usize) -> Vec<String> {
        let start = self.directional_packets.len().saturating_sub(max_lines);
        let mut lines = Vec::new();
        let mut tx_offset = 0usize;
        let mut rx_offset = 0usize;

        for (idx, (dir, chunk)) in self.directional_packets.iter().enumerate() {
            let off = match dir {
                SerialDirection::Tx => {
                    let o = tx_offset;
                    tx_offset += chunk.len();
                    o
                }
                SerialDirection::Rx => {
                    let o = rx_offset;
                    rx_offset += chunk.len();
                    o
                }
            };
            if idx < start {
                continue;
            }
            lines.push(format_hex_line(Some(*dir), off, chunk));
        }

        lines
    }

    /// Generates canonical Hex dump view (16 bytes per line with ASCII column)
    pub fn generate_hex_dump(&self, max_bytes: usize) -> Vec<String> {
        let bytes: Vec<u8> = self
            .raw_bytes
            .iter()
            .copied()
            .rev()
            .take(max_bytes)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let mut lines = Vec::new();

        for (chunk_idx, chunk) in bytes.chunks(16).enumerate() {
            let offset = chunk_idx * 16;
            let mut hex_part = String::new();
            let mut ascii_part = String::new();

            for (i, &b) in chunk.iter().enumerate() {
                hex_part.push_str(&format!("{:02X} ", b));
                if i == 7 {
                    hex_part.push(' ');
                }
                if (0x20..=0x7E).contains(&b) {
                    ascii_part.push(b as char);
                } else {
                    ascii_part.push('.');
                }
            }

            // Pad remaining hex if chunk < 16
            while hex_part.len() < 50 {
                hex_part.push(' ');
            }

            lines.push(format_hex_line(None, offset, chunk));
        }

        lines
    }
}

fn format_hex_line(dir: Option<SerialDirection>, offset: usize, chunk: &[u8]) -> String {
    let mut hex_part = String::new();
    let mut ascii_part = String::new();

    for (i, &b) in chunk.iter().enumerate() {
        hex_part.push_str(&format!("{:02X} ", b));
        if i == 7 {
            hex_part.push(' ');
        }
        if (0x20..=0x7E).contains(&b) {
            ascii_part.push(b as char);
        } else {
            ascii_part.push('.');
        }
    }

    while hex_part.len() < 50 {
        hex_part.push(' ');
    }

    match dir {
        Some(d) => format!(
            "[{}] {:06X}:  {} |{}|",
            d.tag(),
            offset,
            hex_part,
            ascii_part
        ),
        None => format!("{:06X}:  {} |{}|", offset, hex_part, ascii_part),
    }
}

/// Joins partial serial reads into complete lines.
///
/// Handles `\r`, `\n`, `\r\n` (including `\r\n` split across reads),
/// binary/non-UTF-8 bytes, and caps very long lines.
pub struct LineAssembler {
    buf: Vec<u8>,
    pending_cr: bool,
    max_line_len: usize,
}

impl Default for LineAssembler {
    fn default() -> Self {
        Self::new(4096)
    }
}

impl LineAssembler {
    pub fn new(max_line_len: usize) -> Self {
        Self {
            buf: Vec::new(),
            pending_cr: false,
            max_line_len: max_line_len.max(64),
        }
    }

    /// Push newly received bytes and return any completed lines.
    pub fn push(&mut self, data: &[u8]) -> Vec<String> {
        let mut out = Vec::new();
        for &b in data {
            if self.pending_cr {
                self.pending_cr = false;
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\r' => {
                    out.push(self.take_line());
                    self.pending_cr = true;
                }
                b'\n' => {
                    out.push(self.take_line());
                }
                _ => {
                    self.buf.push(b);
                    if self.buf.len() >= self.max_line_len {
                        out.push(self.take_line());
                    }
                }
            }
        }
        out
    }

    /// Flush any incomplete trailing bytes (e.g. on disconnect).
    pub fn flush_remaining(&mut self) -> Option<String> {
        self.pending_cr = false;
        if self.buf.is_empty() {
            None
        } else {
            Some(self.take_line())
        }
    }

    fn take_line(&mut self) -> String {
        let bytes = std::mem::take(&mut self.buf);
        sanitize_serial_bytes(&bytes)
    }
}

/// Convert raw bytes to a safe display string, escaping non-printable control/binary bytes.
pub fn sanitize_serial_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s)
            if s.bytes()
                .all(|b| b == b'\t' || (0x20..0x7F).contains(&b) || b >= 0x80) =>
        {
            s.to_string()
        }
        _ => {
            let mut out = String::with_capacity(bytes.len());
            for &b in bytes {
                if b == b'\t' || (0x20..=0x7E).contains(&b) {
                    out.push(b as char);
                } else {
                    out.push_str(&format!("\\x{:02X}", b));
                }
            }
            out
        }
    }
}

#[derive(Debug)]
enum WorkerCommand {
    Write(Vec<u8>),
    SetDtr(bool),
    SetRts(bool),
    Disconnect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SerialEvent {
    RxBytes(Vec<u8>),
    Disconnected(Option<SerialError>),
}

/// Active background serial connection communicating with the UI via channels.
pub struct SerialSession {
    port_name: String,
    baud_rate: u32,
    cmd_tx: mpsc::Sender<WorkerCommand>,
    event_rx: mpsc::Receiver<SerialEvent>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SerialSession {
    pub fn connect(config: &SerialPortConfig) -> Result<Self, SerialError> {
        let port = SystemSerialPort::open(config)?;
        Ok(Self::from_port(Box::new(port)))
    }

    pub fn from_port(mut port: Box<dyn SerialPortHandle>) -> Self {
        let port_name = port.port_name().to_string();
        let baud_rate = port.baud_rate();
        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCommand>();
        let (event_tx, event_rx) = mpsc::channel::<SerialEvent>();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop_flag);

        let worker = std::thread::Builder::new()
            .name(format!("serial-worker-{}", port_name))
            .spawn(move || {
                let mut read_buf = [0u8; 4096];
                let mut disconnect_reason: Option<SerialError> = None;

                while !worker_stop.load(Ordering::Relaxed) {
                    // Drain pending commands first so TX, DTR, RTS, and Disconnect are immediate.
                    let mut should_exit = false;
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            WorkerCommand::Write(bytes) => {
                                if let Err(e) = port.write(&bytes).and_then(|_| port.flush()) {
                                    disconnect_reason = Some(e);
                                    should_exit = true;
                                    break;
                                }
                            }
                            WorkerCommand::SetDtr(level) => {
                                if let Err(e) = port.set_dtr(level) {
                                    disconnect_reason = Some(e);
                                    should_exit = true;
                                    break;
                                }
                            }
                            WorkerCommand::SetRts(level) => {
                                if let Err(e) = port.set_rts(level) {
                                    disconnect_reason = Some(e);
                                    should_exit = true;
                                    break;
                                }
                            }
                            WorkerCommand::Disconnect => {
                                should_exit = true;
                                break;
                            }
                        }
                    }

                    if should_exit || worker_stop.load(Ordering::Relaxed) {
                        break;
                    }

                    match port.read(&mut read_buf) {
                        Ok(0) => {}
                        Ok(n) => {
                            if event_tx
                                .send(SerialEvent::RxBytes(read_buf[..n].to_vec()))
                                .is_err()
                            {
                                break;
                            }
                        }
                        Err(e) => {
                            disconnect_reason = Some(e);
                            break;
                        }
                    }
                }

                drop(port);
                let _ = event_tx.send(SerialEvent::Disconnected(disconnect_reason));
            })
            .expect("failed to spawn serial worker thread");

        Self {
            port_name,
            baud_rate,
            cmd_tx,
            event_rx,
            stop_flag,
            worker: Some(worker),
        }
    }

    pub fn port_name(&self) -> &str {
        &self.port_name
    }

    pub fn baud_rate(&self) -> u32 {
        self.baud_rate
    }

    pub fn send(&self, data: &[u8]) -> Result<(), SerialError> {
        self.cmd_tx
            .send(WorkerCommand::Write(data.to_vec()))
            .map_err(|_| SerialError::Io("Serial worker is not running".into()))
    }

    pub fn set_dtr(&self, level: bool) -> Result<(), SerialError> {
        self.cmd_tx
            .send(WorkerCommand::SetDtr(level))
            .map_err(|_| SerialError::Io("Serial worker is not running".into()))
    }

    pub fn set_rts(&self, level: bool) -> Result<(), SerialError> {
        self.cmd_tx
            .send(WorkerCommand::SetRts(level))
            .map_err(|_| SerialError::Io("Serial worker is not running".into()))
    }

    pub fn try_recv(&self) -> Option<SerialEvent> {
        self.event_rx.try_recv().ok()
    }

    pub fn disconnect(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(WorkerCommand::Disconnect);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SerialSession {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

pub struct PlotStreamParser;

impl PlotStreamParser {
    /// Parses key=value or CSV numeric lines:
    /// Examples: "temp:24.5,humid:60", "temp=24.5 humid=60", "24.5,60"
    pub fn parse_line(line: &str, timestamp_ms: u64) -> Vec<PlotPoint> {
        let mut points = Vec::new();

        let kv_re = Regex::new(r"([a-zA-Z0-9_]+)[:=]([-+]?[0-9]*\.?[0-9]+)").unwrap();
        let mut matched_kv = false;

        for cap in kv_re.captures_iter(line) {
            matched_kv = true;
            if let (Some(k), Some(v)) = (cap.get(1), cap.get(2)) {
                if let Ok(val) = v.as_str().parse::<f64>() {
                    points.push(PlotPoint {
                        series: k.as_str().to_string(),
                        timestamp_ms,
                        value: val,
                    });
                }
            }
        }

        if !matched_kv {
            let parts: Vec<&str> = line.split([',', ' ', '\t']).collect();
            let mut idx = 1;
            for part in parts {
                let trimmed = part.trim();
                if let Ok(val) = trimmed.parse::<f64>() {
                    points.push(PlotPoint {
                        series: format!("ch{}", idx),
                        timestamp_ms,
                        value: val,
                    });
                    idx += 1;
                }
            }
        }

        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_telemetry_ring_buffer_hex() {
        let mut buf = TelemetryRingBuffer::new(10);
        buf.push_raw(b"Hello STM32!");
        let hex = buf.generate_hex_dump(64);
        assert!(!hex.is_empty());
        assert!(hex[0].contains("48 65 6C 6C 6F"));
        assert!(hex[0].contains("Hello STM32!"));
    }

    #[test]
    fn test_plot_stream_parser() {
        let pts = PlotStreamParser::parse_line("temp=25.4, pressure=1013.2", 100);
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0].series, "temp");
        assert_eq!(pts[0].value, 25.4);
    }

    #[test]
    fn test_plot_stream_parser_negative_floats() {
        // Must parse T=-3.50 as negative 3.50 and not positive 3.50
        let pts = PlotStreamParser::parse_line("T=-3.50", 200);
        assert_eq!(pts.len(), 1);
        assert_eq!(pts[0].series, "T");
        assert_eq!(pts[0].value, -3.50);

        // Multiple values with signs
        let pts2 = PlotStreamParser::parse_line("T=-3.50, RH=+45.2, P=-0.01", 300);
        assert_eq!(pts2.len(), 3);
        assert_eq!(pts2[0].value, -3.50);
        assert_eq!(pts2[1].value, 45.2);
        assert_eq!(pts2[2].value, -0.01);
    }

    #[test]
    fn test_c_fixed_point_round_trip() {
        assert_eq!(format_c_fixed_point_2dp(0.00), "0.00");
        assert_eq!(format_c_fixed_point_2dp(-0.01), "-0.01");
        assert_eq!(format_c_fixed_point_2dp(23.456), "23.46");
        assert_eq!(format_c_fixed_point_2dp(1013.25), "1013.25");
        assert_eq!(format_c_fixed_point_2dp(-3.50), "-3.50");
    }

    #[test]
    fn test_serial_port_config_dtr_rts_default_off() {
        let cfg = SerialPortConfig::default();
        assert!(!cfg.dtr, "DTR must be false by default on port open");
        assert!(!cfg.rts, "RTS must be false by default on port open");
    }

    #[test]
    fn test_serial_port_state_messages() {
        let s_no_ports = SerialPortState::NoPorts;
        assert_eq!(
            s_no_ports.message(),
            "No serial port found. Plug in the USB-TTL adapter. If it is plugged in, check Device Manager -> Ports for a yellow warning."
        );

        let s_driver = SerialPortState::DriverProblem {
            port: "COM5".into(),
            code: 28,
        };
        assert_eq!(
            s_driver.message(),
            "COM5 has a driver problem (code 28: driver not installed). Install the adapter's Windows ARM64 driver, then click Refresh."
        );

        let s_busy = SerialPortState::InUse {
            port: "COM5".into(),
        };
        assert_eq!(
            s_busy.message(),
            "COM5 is in use by another program. Close PuTTY, Arduino IDE, or any other serial tool, then click Connect."
        );

        let s_disappeared = SerialPortState::Disappeared {
            port: "COM5".into(),
        };
        assert_eq!(
            s_disappeared.message(),
            "COM5 disappeared. Replug the adapter, then click Refresh."
        );

        let s_opened = SerialPortState::Opened {
            port: "COM5".into(),
            baud: 115200,
        };
        assert_eq!(s_opened.message(), "Connected to COM5 at 115200 8N1.");
    }

    #[test]
    fn test_wiring_check_banner_formatting() {
        let banner = format_wiring_check_banner("COM5");
        assert_eq!(
            banner,
            "No data from COM5. Check: adapter TX -> PA10 (MCU RX), adapter RX -> PA9 (MCU TX), GND to GND, and firmware is running. The TX and RX wires cross over."
        );
    }

    struct MockPortState {
        rx_chunks: VecDeque<Result<Vec<u8>, SerialError>>,
        tx_log: Vec<u8>,
        dtr: bool,
        rts: bool,
        dropped: bool,
    }

    struct MockSerialPort {
        name: String,
        baud: u32,
        shared: std::sync::Arc<std::sync::Mutex<MockPortState>>,
    }

    impl SerialPortHandle for MockSerialPort {
        fn port_name(&self) -> &str {
            &self.name
        }

        fn baud_rate(&self) -> u32 {
            self.baud
        }

        fn read(&mut self, buf: &mut [u8]) -> Result<usize, SerialError> {
            let mut guard = self.shared.lock().unwrap();
            match guard.rx_chunks.pop_front() {
                Some(Ok(chunk)) => {
                    let n = chunk.len().min(buf.len());
                    buf[..n].copy_from_slice(&chunk[..n]);
                    if n < chunk.len() {
                        guard.rx_chunks.push_front(Ok(chunk[n..].to_vec()));
                    }
                    Ok(n)
                }
                Some(Err(e)) => Err(e),
                None => {
                    drop(guard);
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    Ok(0)
                }
            }
        }

        fn write(&mut self, data: &[u8]) -> Result<usize, SerialError> {
            let mut guard = self.shared.lock().unwrap();
            guard.tx_log.extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> Result<(), SerialError> {
            Ok(())
        }

        fn set_dtr(&mut self, level: bool) -> Result<(), SerialError> {
            self.shared.lock().unwrap().dtr = level;
            Ok(())
        }

        fn set_rts(&mut self, level: bool) -> Result<(), SerialError> {
            self.shared.lock().unwrap().rts = level;
            Ok(())
        }

        fn clear_buffers(&mut self) -> Result<(), SerialError> {
            self.shared.lock().unwrap().rx_chunks.clear();
            Ok(())
        }
    }

    impl Drop for MockSerialPort {
        fn drop(&mut self) {
            self.shared.lock().unwrap().dropped = true;
        }
    }

    fn make_mock_port(
        chunks: Vec<Result<Vec<u8>, SerialError>>,
    ) -> (
        Box<dyn SerialPortHandle>,
        std::sync::Arc<std::sync::Mutex<MockPortState>>,
    ) {
        let shared = std::sync::Arc::new(std::sync::Mutex::new(MockPortState {
            rx_chunks: VecDeque::from(chunks),
            tx_log: Vec::new(),
            dtr: false,
            rts: false,
            dropped: false,
        }));
        let port = MockSerialPort {
            name: "MOCK0".into(),
            baud: 115200,
            shared: std::sync::Arc::clone(&shared),
        };
        (Box::new(port), shared)
    }

    #[test]
    fn test_mock_session_send_receive_and_dtr_rts() {
        let (port, shared) = make_mock_port(vec![Ok(b"PONG\r\n".to_vec())]);
        let session = SerialSession::from_port(port);

        session.send(b"PING\r\n").unwrap();
        session.set_dtr(true).unwrap();
        session.set_rts(true).unwrap();

        let mut received = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Some(SerialEvent::RxBytes(bytes)) = session.try_recv() {
                received.extend_from_slice(&bytes);
                if received == b"PONG\r\n" {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }

        assert_eq!(received, b"PONG\r\n");
        session.disconnect();

        let st = shared.lock().unwrap();
        assert_eq!(st.tx_log, b"PING\r\n");
        assert!(st.dtr);
        assert!(st.rts);
        assert!(st.dropped);
    }

    #[test]
    fn test_mock_session_line_split_across_reads_and_edge_cases() {
        let (port, _) = make_mock_port(vec![
            Ok(b"PO".to_vec()),
            Ok(b"NG\r".to_vec()),
            Ok(b"\nCR_ONLY\rLF_ONLY\n".to_vec()),
            Ok(vec![0x00, 0xFF, b'A', b'\n']),
        ]);
        let session = SerialSession::from_port(port);

        let mut asm = LineAssembler::new(16);
        let mut lines = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline && lines.len() < 4 {
            if let Some(SerialEvent::RxBytes(bytes)) = session.try_recv() {
                lines.extend(asm.push(&bytes));
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        session.disconnect();

        assert_eq!(lines[0], "PONG");
        assert_eq!(lines[1], "CR_ONLY");
        assert_eq!(lines[2], "LF_ONLY");
        assert_eq!(lines[3], "\\x00\\xFFA");

        // Verify very long line capping
        let mut long_asm = LineAssembler::new(64);
        let capped = long_asm.push(&vec![b'X'; 70]);
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0].len(), 64);
    }

    #[test]
    fn test_mock_session_disconnect_when_silent_releases_port() {
        let (port, shared) = make_mock_port(vec![]);
        let session = SerialSession::from_port(port);
        let start = std::time::Instant::now();
        session.disconnect();
        assert!(start.elapsed() < std::time::Duration::from_secs(1));
        assert!(shared.lock().unwrap().dropped);
    }

    #[test]
    fn test_mock_session_unplug_reports_error() {
        let (port, _) = make_mock_port(vec![Err(SerialError::Unplugged("MOCK0".into()))]);
        let session = SerialSession::from_port(port);

        let mut got_unplug = false;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            if let Some(SerialEvent::Disconnected(Some(SerialError::Unplugged(p)))) =
                session.try_recv()
            {
                assert_eq!(p, "MOCK0");
                got_unplug = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(got_unplug);
    }

    #[test]
    fn test_directional_hex_dump_marks_tx_and_rx() {
        let mut buf = TelemetryRingBuffer::new(16);
        buf.push_directional_raw(SerialDirection::Tx, b"PING\r\n");
        buf.push_directional_raw(SerialDirection::Rx, b"PONG\r\n");
        let hex = buf.generate_directional_hex_dump(16);
        assert_eq!(hex.len(), 2);
        assert!(hex[0].starts_with("[TX] "));
        assert!(hex[0].contains("50 49 4E 47 0D 0A"));
        assert!(hex[1].starts_with("[RX] "));
        assert!(hex[1].contains("50 4F 4E 47 0D 0A"));
    }
}

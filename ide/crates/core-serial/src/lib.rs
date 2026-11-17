//! `core-serial`: Multi-channel serial monitor, RTT, SWO/ITM decoder, real-time waveform plotter, and hex inspector.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SerialError {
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
            dtr: true,
            rts: true,
            auto_reconnect: true,
        }
    }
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

pub struct TelemetryRingBuffer {
    capacity: usize,
    buffer: VecDeque<String>,
    raw_bytes: VecDeque<u8>,
}

impl TelemetryRingBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            buffer: VecDeque::with_capacity(capacity),
            raw_bytes: VecDeque::with_capacity(capacity * 64),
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

    pub fn lines(&self) -> Vec<String> {
        self.buffer.iter().cloned().collect()
    }

    pub fn clear(&mut self) {
        self.buffer.clear();
        self.raw_bytes.clear();
    }

    /// Generates canonical Hex dump view (16 bytes per line with ASCII column)
    pub fn generate_hex_dump(&self, max_bytes: usize) -> Vec<String> {
        let bytes: Vec<u8> = self.raw_bytes.iter().copied().rev().take(max_bytes).collect::<Vec<_>>().into_iter().rev().collect();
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

            lines.push(format!("{:06X}:  {} |{}|", offset, hex_part, ascii_part));
        }

        lines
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
}

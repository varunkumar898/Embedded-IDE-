//! `core-protocol`: Protocol decoders, electrical/timing checks, PWL stimulus generation,
//! and CSV/VCD waveform import for UART, I2C, and SPI.

pub mod i2c;
pub mod import_export;
pub mod spi;
pub mod uart;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogicLevel {
    Low,
    High,
    Indeterminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LogicSample {
    pub time_s: f64,
    pub level: LogicLevel,
}

/// Convert analog samples to logic levels using Schmitt-trigger hysteresis (`VIL` / `VIH`).
/// Samples strictly between `vil` and `vih` preserve previous state or are marked `Indeterminate`
/// when starting inside the transition band.
pub fn digitize_with_hysteresis(
    time_s: &[f64],
    volts: &[f64],
    vil: f64,
    vih: f64,
) -> Vec<LogicSample> {
    let n = time_s.len().min(volts.len());
    let mut out = Vec::with_capacity(n);
    let mut state = LogicLevel::Indeterminate;
    for i in 0..n {
        let v = volts[i];
        if v >= vih {
            state = LogicLevel::High;
        } else if v <= vil {
            state = LogicLevel::Low;
        } else if state == LogicLevel::Indeterminate {
            // Stay indeterminate until crossing a valid threshold
        }
        out.push(LogicSample {
            time_s: time_s[i],
            level: state,
        });
    }
    out
}

/// Sample logic level at a given timestamp using zero-order hold.
pub(crate) fn level_at(samples: &[LogicSample], t: f64) -> LogicLevel {
    if samples.is_empty() {
        return LogicLevel::Indeterminate;
    }
    let idx = samples.partition_point(|s| s.time_s <= t);
    if idx == 0 {
        samples[0].level
    } else {
        samples[idx - 1].level
    }
}

//! CSV/VCD waveform import and PWL stimulus generation for UART, I2C, and SPI.

use crate::{digitize_with_hysteresis, LogicLevel, LogicSample};
use std::collections::HashMap;

/// Parse a CSV waveform file (`time,ch1,ch2,...`) into per-channel logic samples.
pub fn import_csv_logic(
    csv_text: &str,
    vil: f64,
    vih: f64,
) -> Result<HashMap<String, Vec<LogicSample>>, String> {
    let mut lines = csv_text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    let header_line = lines.next().ok_or("Empty CSV")?;
    let headers: Vec<&str> = header_line.split(',').map(|s| s.trim()).collect();
    if headers.len() < 2 {
        return Err("CSV must have at least time and one signal column".into());
    }

    let mut times = Vec::new();
    let mut cols: Vec<Vec<f64>> = vec![Vec::new(); headers.len() - 1];
    for line in lines {
        let parts: Vec<&str> = line.split(',').map(|s| s.trim()).collect();
        if parts.len() != headers.len() {
            continue;
        }
        if let Ok(t) = parts[0].parse::<f64>() {
            times.push(t);
            for (c_idx, col) in cols.iter_mut().enumerate() {
                col.push(parts[c_idx + 1].parse::<f64>().unwrap_or(0.0));
            }
        }
    }

    let mut out = HashMap::new();
    for (name, vals) in headers[1..].iter().zip(cols) {
        out.insert(
            (*name).to_string(),
            digitize_with_hysteresis(&times, &vals, vil, vih),
        );
    }
    Ok(out)
}

/// Parse an IEEE-1364 VCD file into per-signal `Vec<LogicSample>`.
pub fn import_vcd_logic(vcd_text: &str) -> HashMap<String, Vec<LogicSample>> {
    let mut id_to_name: HashMap<String, String> = HashMap::new();
    let mut out: HashMap<String, Vec<LogicSample>> = HashMap::new();
    let mut timescale_s = 1e-9;
    let mut curr_t = 0.0;

    for raw in vcd_text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("$timescale") {
            if line.contains("us") {
                timescale_s = 1e-6;
            } else if line.contains("ms") {
                timescale_s = 1e-3;
            } else if line.contains("ns") {
                timescale_s = 1e-9;
            }
        } else if line.starts_with("$var") {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 {
                let sym = parts[3].to_string();
                let name = parts[4].to_string();
                out.entry(name.clone()).or_default();
                id_to_name.insert(sym, name);
            }
        } else if let Some(rest) = line.strip_prefix('#') {
            if let Ok(ticks) = rest.parse::<f64>() {
                curr_t = ticks * timescale_s;
            }
        } else if let Some(first) = line.chars().next() {
            if matches!(first, '0' | '1' | 'x' | 'z') {
                let sym = &line[1..];
                if let Some(name) = id_to_name.get(sym) {
                    let level = match first {
                        '0' => LogicLevel::Low,
                        '1' => LogicLevel::High,
                        _ => LogicLevel::Indeterminate,
                    };
                    out.entry(name.clone()).or_default().push(LogicSample {
                        time_s: curr_t,
                        level,
                    });
                }
            }
        }
    }
    out
}

/// Generate a SPICE `PWL(...)` voltage source string from logic samples.
pub fn to_spice_pwl(samples: &[LogicSample], v_low: f64, v_high: f64) -> String {
    let mut pts = Vec::with_capacity(samples.len());
    for s in samples {
        let v = match s.level {
            LogicLevel::High => v_high,
            LogicLevel::Low | LogicLevel::Indeterminate => v_low,
        };
        pts.push(format!("{:.9e} {:.4}", s.time_s, v));
    }
    format!("PWL({})", pts.join(" "))
}

/// Synthesize UART 8N1 logic samples for golden-vector testing & PWL stimulus.
pub fn uart_pwl_samples(bytes: &[u8], baud: u32) -> Vec<LogicSample> {
    let dt = 1.0 / (baud as f64);
    let mut out = vec![
        LogicSample {
            time_s: 0.0,
            level: LogicLevel::High,
        },
        LogicSample {
            time_s: dt,
            level: LogicLevel::High,
        },
    ];
    let mut t = 2.0 * dt;
    for &b in bytes {
        // Start bit
        out.push(LogicSample {
            time_s: t,
            level: LogicLevel::Low,
        });
        t += dt;
        for bit in 0..8 {
            let lv = if (b >> bit) & 1 == 1 {
                LogicLevel::High
            } else {
                LogicLevel::Low
            };
            out.push(LogicSample {
                time_s: t,
                level: lv,
            });
            t += dt;
        }
        // Stop bit
        out.push(LogicSample {
            time_s: t,
            level: LogicLevel::High,
        });
        t += dt;
    }
    out
}

/// Synthesize I2C SCL/SDA samples for golden-vector testing & PWL stimulus.
pub fn i2c_pwl_samples(
    addr7: u8,
    is_read: bool,
    data: &[u8],
    nack_last: bool,
) -> (Vec<LogicSample>, Vec<LogicSample>) {
    let mut scl = Vec::new();
    let mut sda = Vec::new();
    let mut t = 0.0;
    let dt = 1e-6;
    let mut push = |c: LogicLevel, d: LogicLevel, dur: f64| {
        scl.push(LogicSample {
            time_s: t,
            level: c,
        });
        sda.push(LogicSample {
            time_s: t,
            level: d,
        });
        t += dur;
    };
    push(LogicLevel::High, LogicLevel::High, dt);
    // START
    push(LogicLevel::High, LogicLevel::Low, dt);
    push(LogicLevel::Low, LogicLevel::Low, dt);

    let addr_byte = (addr7 << 1) | u8::from(is_read);
    let mut bytes = vec![addr_byte];
    bytes.extend_from_slice(data);
    for (idx, &byte) in bytes.iter().enumerate() {
        for bit in (0..8).rev() {
            let d = if (byte >> bit) & 1 == 1 {
                LogicLevel::High
            } else {
                LogicLevel::Low
            };
            push(LogicLevel::Low, d, dt);
            push(LogicLevel::High, d, dt);
        }
        let ack_lv = if nack_last && idx + 1 == bytes.len() {
            LogicLevel::High
        } else {
            LogicLevel::Low
        };
        push(LogicLevel::Low, ack_lv, dt);
        push(LogicLevel::High, ack_lv, dt);
    }
    // STOP
    push(LogicLevel::Low, LogicLevel::Low, dt);
    push(LogicLevel::High, LogicLevel::Low, dt);
    push(LogicLevel::High, LogicLevel::High, dt);
    (scl, sda)
}

/// Synthesize SPI Mode-0 SCK/MOSI/MISO/CS samples.
pub fn spi_pwl_samples(
    mosi_bytes: &[u8],
    miso_bytes: &[u8],
) -> (
    Vec<LogicSample>,
    Vec<LogicSample>,
    Vec<LogicSample>,
    Vec<LogicSample>,
) {
    let mut sck = Vec::new();
    let mut mosi = Vec::new();
    let mut miso = Vec::new();
    let mut cs = Vec::new();
    let mut t = 0.0;
    let dt = 1e-6;
    let mut push = |c: LogicLevel, mo: LogicLevel, mi: LogicLevel, s: LogicLevel| {
        sck.push(LogicSample {
            time_s: t,
            level: c,
        });
        mosi.push(LogicSample {
            time_s: t,
            level: mo,
        });
        miso.push(LogicSample {
            time_s: t,
            level: mi,
        });
        cs.push(LogicSample {
            time_s: t,
            level: s,
        });
        t += dt;
    };
    push(
        LogicLevel::Low,
        LogicLevel::Low,
        LogicLevel::Low,
        LogicLevel::High,
    );
    for (&mo_b, &mi_b) in mosi_bytes.iter().zip(miso_bytes.iter()) {
        for bit in (0..8).rev() {
            let mo = if (mo_b >> bit) & 1 == 1 {
                LogicLevel::High
            } else {
                LogicLevel::Low
            };
            let mi = if (mi_b >> bit) & 1 == 1 {
                LogicLevel::High
            } else {
                LogicLevel::Low
            };
            push(LogicLevel::Low, mo, mi, LogicLevel::Low);
            push(LogicLevel::High, mo, mi, LogicLevel::Low);
        }
    }
    push(
        LogicLevel::Low,
        LogicLevel::Low,
        LogicLevel::Low,
        LogicLevel::High,
    );
    (sck, mosi, miso, cs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_csv_and_vcd_import_roundtrip() {
        let csv = "time,tx\n0.0,3.3\n1e-6,0.0\n2e-6,3.3\n";
        let map = import_csv_logic(csv, 0.8, 2.0).unwrap();
        assert_eq!(map["tx"][1].level, LogicLevel::Low);

        let vcd = "$timescale 1ns $end\n$var wire 1 ! tx $end\n#0\n1!\n#100\n0!\n";
        let vmap = import_vcd_logic(vcd);
        assert_eq!(vmap["tx"].len(), 2);
        assert_eq!(vmap["tx"][1].level, LogicLevel::Low);
    }
}

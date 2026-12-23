//! ngspice binary/ASCII rawfile (`-r`) parser, min/max decimation pyramid,
//! waveform measurements, FFT, and CSV/VCD export.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawVariable {
    pub index: usize,
    pub name: String,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RawFile {
    pub title: String,
    pub plotname: String,
    pub is_complex: bool,
    pub variables: Vec<RawVariable>,
    pub data: HashMap<String, Vec<f64>>,
}

impl RawFile {
    /// Parse an ngspice `-r` rawfile (both `Binary:` IEEE-754 little-endian f64 and `Values:` ASCII).
    pub fn parse_bytes(bytes: &[u8]) -> Result<Self, String> {
        let header_end_bin =
            find_subslice(bytes, b"Binary:\n").or_else(|| find_subslice(bytes, b"Binary:\r\n"));
        let header_end_asc =
            find_subslice(bytes, b"Values:\n").or_else(|| find_subslice(bytes, b"Values:\r\n"));

        let (header_bytes, body_offset, is_binary) = match (header_end_bin, header_end_asc) {
            (Some(b), _) => {
                let nl = if bytes[b..].starts_with(b"Binary:\r\n") {
                    9
                } else {
                    8
                };
                (&bytes[..b], b + nl, true)
            }
            (None, Some(a)) => {
                let nl = if bytes[a..].starts_with(b"Values:\r\n") {
                    9
                } else {
                    8
                };
                (&bytes[..a], a + nl, false)
            }
            (None, None) => return Err("Missing Binary: or Values: section in rawfile".into()),
        };

        let header = String::from_utf8_lossy(header_bytes);
        let mut title = String::new();
        let mut plotname = String::new();
        let mut is_complex = false;
        let mut num_vars = 0usize;
        let mut num_points = 0usize;
        let mut variables = Vec::new();
        let mut in_vars = false;

        for line in header.lines() {
            let trimmed = line.trim();
            if let Some(v) = trimmed.strip_prefix("Title:") {
                title = v.trim().to_string();
                in_vars = false;
            } else if let Some(v) = trimmed.strip_prefix("Plotname:") {
                plotname = v.trim().to_string();
                in_vars = false;
            } else if let Some(v) = trimmed.strip_prefix("Flags:") {
                is_complex = v.to_ascii_lowercase().contains("complex");
                in_vars = false;
            } else if let Some(v) = trimmed.strip_prefix("No. Variables:") {
                num_vars = v.trim().parse::<usize>().unwrap_or(0);
                in_vars = false;
            } else if let Some(v) = trimmed.strip_prefix("No. Points:") {
                num_points = v.trim().parse::<usize>().unwrap_or(0);
                in_vars = false;
            } else if trimmed.starts_with("Variables:") {
                in_vars = true;
            } else if in_vars && !trimmed.is_empty() {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 3 {
                    if let Ok(idx) = parts[0].parse::<usize>() {
                        variables.push(RawVariable {
                            index: idx,
                            name: parts[1].to_string(),
                            unit: parts[2].to_string(),
                        });
                    }
                }
            }
        }

        if variables.is_empty() || num_vars == 0 {
            return Err("Rawfile header contains no variables".into());
        }

        let mut cols: Vec<Vec<f64>> = vec![Vec::with_capacity(num_points); variables.len()];

        if is_binary {
            let body = &bytes[body_offset..];
            let stride_per_var = if is_complex { 16 } else { 8 };
            let point_bytes = variables.len() * stride_per_var;
            let actual_points =
                (body.len() / point_bytes).min(num_points.max(body.len() / point_bytes));
            for p in 0..actual_points {
                for (v_idx, col) in cols.iter_mut().enumerate() {
                    let off = p * point_bytes + v_idx * stride_per_var;
                    let re = f64::from_le_bytes(body[off..off + 8].try_into().unwrap());
                    if is_complex {
                        let im = f64::from_le_bytes(body[off + 8..off + 16].try_into().unwrap());
                        col.push(re.hypot(im));
                    } else {
                        col.push(re);
                    }
                }
            }
        } else {
            let body_text = String::from_utf8_lossy(&bytes[body_offset..]);
            let mut vals = Vec::new();
            for line in body_text.lines() {
                let t = line.trim();
                if t.is_empty() {
                    continue;
                }
                // First column of each point may be "<index>\t<val>"
                let mut parts = t.split_whitespace();
                let first = parts.next().unwrap_or("");
                if let Some(second) = parts.next() {
                    if first.parse::<usize>().is_ok() {
                        if let Ok(v) = second.split(',').next().unwrap_or("").parse::<f64>() {
                            vals.push(v);
                        }
                        continue;
                    }
                }
                if let Ok(v) = first.split(',').next().unwrap_or("").parse::<f64>() {
                    vals.push(v);
                }
            }
            for (i, v) in vals.into_iter().enumerate() {
                let col_idx = i % variables.len();
                cols[col_idx].push(v);
            }
        }

        let mut data = HashMap::new();
        for (var, col) in variables.iter().zip(cols) {
            data.insert(var.name.clone(), col);
        }

        Ok(Self {
            title,
            plotname,
            is_complex,
            variables,
            data,
        })
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Min/Max decimation pyramid preserving peaks & valleys so 1M+ point traces render at 60 fps.
pub fn decimate_min_max(x: &[f64], y: &[f64], max_buckets: usize) -> Vec<(f64, f64)> {
    let n = x.len().min(y.len());
    if n == 0 || max_buckets == 0 {
        return Vec::new();
    }
    if n <= max_buckets * 2 {
        return (0..n).map(|i| (x[i], y[i])).collect();
    }
    let mut out = Vec::with_capacity(max_buckets * 2);
    let bucket_size = (n as f64) / (max_buckets as f64);
    for b in 0..max_buckets {
        let start = (b as f64 * bucket_size) as usize;
        let end = (((b + 1) as f64 * bucket_size) as usize)
            .min(n)
            .max(start + 1);
        let mut min_i = start;
        let mut max_i = start;
        for i in start..end {
            if y[i] < y[min_i] {
                min_i = i;
            }
            if y[i] > y[max_i] {
                max_i = i;
            }
        }
        if min_i <= max_i {
            out.push((x[min_i], y[min_i]));
            if max_i != min_i {
                out.push((x[max_i], y[max_i]));
            }
        } else {
            out.push((x[max_i], y[max_i]));
            out.push((x[min_i], y[min_i]));
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WaveformMeasurements {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub rms: f64,
    pub rise_time_10_90: Option<f64>,
    pub overshoot_pct: f64,
    pub freq_hz: Option<f64>,
}

/// Compute waveform metrics (min, max, avg, RMS, 10-90% rise time, overshoot, frequency).
pub fn measure_waveform(t: &[f64], v: &[f64]) -> WaveformMeasurements {
    let n = t.len().min(v.len());
    if n == 0 {
        return WaveformMeasurements::default();
    }
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    for &val in &v[..n] {
        min_v = min_v.min(val);
        max_v = max_v.max(val);
        sum += val;
        sum_sq += val * val;
    }
    let avg = sum / (n as f64);
    let rms = (sum_sq / (n as f64)).sqrt();
    let final_v = v[n - 1];
    let swing = (final_v - v[0]).abs();
    let overshoot_pct = if swing > 1e-12 && max_v > final_v {
        ((max_v - final_v) / swing) * 100.0
    } else {
        0.0
    };

    let lo = v[0] + 0.1 * (final_v - v[0]);
    let hi = v[0] + 0.9 * (final_v - v[0]);
    let rising = final_v >= v[0];
    let t_lo = (0..n).find(|&i| if rising { v[i] >= lo } else { v[i] <= lo });
    let t_hi = (0..n).find(|&i| if rising { v[i] >= hi } else { v[i] <= hi });
    let rise_time_10_90 = match (t_lo, t_hi) {
        (Some(a), Some(b)) if b >= a => Some(t[b] - t[a]),
        _ => None,
    };

    let mid = 0.5 * (min_v + max_v);
    let mut crossings = Vec::new();
    for i in 1..n {
        if v[i - 1] < mid && v[i] >= mid {
            crossings.push(t[i]);
        }
    }
    let freq_hz = if crossings.len() >= 2 {
        let period =
            (crossings[crossings.len() - 1] - crossings[0]) / ((crossings.len() - 1) as f64);
        if period > 0.0 {
            Some(1.0 / period)
        } else {
            None
        }
    } else {
        None
    };

    WaveformMeasurements {
        min: min_v,
        max: max_v,
        avg,
        rms,
        rise_time_10_90,
        overshoot_pct,
        freq_hz,
    }
}

/// Export multi-trace waveform data to CSV.
pub fn export_traces_csv(time: &[f64], traces: &[(&str, &[f64])]) -> String {
    let mut out = String::from("time_s");
    for (name, _) in traces {
        out.push(',');
        out.push_str(name);
    }
    out.push('\n');
    for (i, &t) in time.iter().enumerate() {
        out.push_str(&format!("{t:.9e}"));
        for (_, vals) in traces {
            let v = vals.get(i).copied().unwrap_or(0.0);
            out.push_str(&format!(",{v:.9e}"));
        }
        out.push('\n');
    }
    out
}

/// Export digitalized thresholded traces to IEEE 1364 VCD format.
pub fn export_traces_vcd(time: &[f64], traces: &[(&str, &[f64])], threshold_v: f64) -> String {
    let mut out = String::from("$timescale 1ns $end\n$scope module sim $end\n");
    for (idx, (name, _)) in traces.iter().enumerate() {
        let sym = char::from(b'!' + (idx as u8 % 90));
        out.push_str(&format!("$var wire 1 {sym} {name} $end\n"));
    }
    out.push_str("$upscope $end\n$enddefinitions $end\n");
    for (i, &t) in time.iter().enumerate() {
        let ns = (t * 1e9).round() as u64;
        out.push_str(&format!("#{ns}\n"));
        for (idx, (_, vals)) in traces.iter().enumerate() {
            let sym = char::from(b'!' + (idx as u8 % 90));
            let bit = if vals.get(i).copied().unwrap_or(0.0) >= threshold_v {
                '1'
            } else {
                '0'
            };
            out.push_str(&format!("{bit}{sym}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_binary_rawfile_parse_and_decimation() {
        let mut raw = b"Title: Test\nPlotname: Transient Analysis\nFlags: real\nNo. Variables: 2\nNo. Points: 2\nVariables:\n\t0\ttime\ttime\n\t1\tv(out)\tvoltage\nBinary:\n".to_vec();
        for v in [0.0_f64, 0.0, 1e-3, 3.3] {
            raw.extend_from_slice(&v.to_le_bytes());
        }
        let parsed = RawFile::parse_bytes(&raw).expect("parse binary rawfile");
        assert_eq!(parsed.data["time"], vec![0.0, 1e-3]);
        assert!((parsed.data["v(out)"][1] - 3.3).abs() < 1e-9);

        let big_x: Vec<f64> = (0..1000).map(|i| i as f64).collect();
        let big_y: Vec<f64> = (0..1000).map(|i| (i as f64 * 0.1).sin()).collect();
        let dec = decimate_min_max(&big_x, &big_y, 50);
        assert!(dec.len() <= 100);
    }
}

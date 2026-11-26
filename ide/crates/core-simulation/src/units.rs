//! SPICE unit and engineering notation parser.
//!
//! Handles standard SPICE unit suffixes:
//! - T / Tera  -> 1e12
//! - G / Giga  -> 1e9
//! - MEG / Meg -> 1e6
//! - K / Kilo  -> 1e3
//! - M / Milli -> 1e-3
//! - U / Micro -> 1e-6
//! - N / Nano  -> 1e-9
//! - P / Pico  -> 1e-12
//! - F / Femto -> 1e-15

use std::str::FromStr;

/// Parse a string containing an engineering notation value (e.g. "4.7k", "100n", "10uF", "1.5Meg")
/// into a standard f64.
pub fn parse_spice_unit(input: &str) -> Result<f64, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Empty input".to_string());
    }

    // Strip trailing physical unit symbols (e.g., 'V', 'A', 'F', 'H', 'Hz', 'Ohm', 'Ω')
    let s_clean = s
        .trim_end_matches(|c: char| {
            c == 'V'
                || c == 'v'
                || c == 'A'
                || c == 'a'
                || c == 'F'
                || c == 'f'
                || c == 'H'
                || c == 'h'
                || c == 'z'
                || c == 'Z'
                || c == 'Ω'
                || c == 's'
                || c == 'S'
                || c == 'w'
                || c == 'W'
        })
        .trim();

    if s_clean.is_empty() {
        return Err(format!("Invalid numeric value: '{input}'"));
    }

    let lower = s_clean.to_lowercase();

    // Check multi-character prefixes first
    if lower.ends_with("meg") {
        let num_part = &s_clean[..s_clean.len() - 3].trim();
        return parse_base(num_part).map(|v| v * 1e6);
    }
    if lower.ends_with("mil") {
        let num_part = &s_clean[..s_clean.len() - 3].trim();
        return parse_base(num_part).map(|v| v * 25.4e-6);
    }

    // Check single-character suffix
    let last_char = lower.chars().last().unwrap();
    let (multiplier, len_to_strip) = match last_char {
        't' => (1e12, 1),
        'g' => (1e9, 1),
        'k' => (1e3, 1),
        'm' => (1e-3, 1), // In SPICE single 'm' is milli; 'meg' is mega
        'u' | 'µ' => (1e-6, 1),
        'n' => (1e-9, 1),
        'p' => (1e-12, 1),
        'f' => (1e-15, 1),
        _ => (1.0, 0),
    };

    if len_to_strip > 0 {
        let num_part = s_clean[..s_clean.len() - len_to_strip].trim();
        parse_base(num_part).map(|v| v * multiplier)
    } else {
        parse_base(s_clean)
    }
}

fn parse_base(s: &str) -> Result<f64, String> {
    f64::from_str(s).map_err(|e| format!("Failed to parse float '{s}': {e}"))
}

/// Format an f64 into engineering notation with unit symbol
pub fn format_spice_unit(val: f64, unit_symbol: &str) -> String {
    if val == 0.0 {
        return format!("0 {unit_symbol}");
    }
    let abs_val = val.abs();
    let (scaled, prefix) = if abs_val >= 1e12 {
        (val / 1e12, "T")
    } else if abs_val >= 1e9 {
        (val / 1e9, "G")
    } else if abs_val >= 1e6 {
        (val / 1e6, "Meg")
    } else if abs_val >= 1e3 {
        (val / 1e3, "k")
    } else if abs_val >= 1.0 {
        (val, "")
    } else if abs_val >= 1e-3 {
        (val * 1e3, "m")
    } else if abs_val >= 1e-6 {
        (val * 1e6, "u")
    } else if abs_val >= 1e-9 {
        (val * 1e9, "n")
    } else if abs_val >= 1e-12 {
        (val * 1e12, "p")
    } else {
        (val * 1e15, "f")
    };

    if prefix.is_empty() {
        format!("{:.3} {}", scaled, unit_symbol).trim().to_string()
    } else {
        format!("{:.3} {}{}", scaled, prefix, unit_symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unit_parsing() {
        assert!((parse_spice_unit("10k").unwrap() - 10000.0).abs() < 1e-9);
        assert!((parse_spice_unit("4.7k").unwrap() - 4700.0).abs() < 1e-9);
        assert!((parse_spice_unit("100n").unwrap() - 1e-7).abs() < 1e-15);
        assert!((parse_spice_unit("10uF").unwrap() - 1e-5).abs() < 1e-15);
        assert!((parse_spice_unit("2.2Meg").unwrap() - 2.2e6).abs() < 1e-6);
        assert!((parse_spice_unit("15m").unwrap() - 0.015).abs() < 1e-9);
        assert!((parse_spice_unit("50pF").unwrap() - 50e-12).abs() < 1e-18);
        assert!((parse_spice_unit("12V").unwrap() - 12.0).abs() < 1e-9);
        assert!((parse_spice_unit("5.0").unwrap() - 5.0).abs() < 1e-9);
    }
}

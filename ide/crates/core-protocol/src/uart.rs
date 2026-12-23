//! UART protocol decoder, framing/parity checks, auto-baud, and STM32 BRR baud-error calculator.

use crate::{level_at, LogicLevel, LogicSample};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UartParity {
    #[default]
    None,
    Even,
    Odd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UartConfig {
    pub baud_rate: u32,
    pub data_bits: u8,
    pub parity: UartParity,
    pub stop_bits: u8,
    pub inverted: bool,
}

impl Default for UartConfig {
    fn default() -> Self {
        Self {
            baud_rate: 115_200,
            data_bits: 8,
            parity: UartParity::None,
            stop_bits: 1,
            inverted: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UartFrame {
    pub start_time_s: f64,
    pub end_time_s: f64,
    pub byte: u16,
    pub framing_error: bool,
    pub parity_error: bool,
}

/// Decode UART frames from logic samples.
pub fn decode_uart(samples: &[LogicSample], cfg: &UartConfig) -> Vec<UartFrame> {
    let mut frames = Vec::new();
    if samples.len() < 2 || cfg.baud_rate == 0 {
        return frames;
    }

    let bit_period = 1.0 / (cfg.baud_rate as f64);
    let idle_level = if cfg.inverted {
        LogicLevel::Low
    } else {
        LogicLevel::High
    };
    let active_level = if cfg.inverted {
        LogicLevel::High
    } else {
        LogicLevel::Low
    };

    let mut i = 1;
    while i < samples.len() {
        let prev = samples[i - 1].level;
        let curr = samples[i].level;
        if prev == idle_level && curr == active_level {
            let t_start = samples[i].time_s;
            // Verify start bit at center
            let start_mid = level_at(samples, t_start + 0.5 * bit_period);
            if start_mid == active_level {
                let mut value: u16 = 0;
                let mut ones = 0u32;
                for b in 0..cfg.data_bits {
                    let t_bit = t_start + (1.5 + b as f64) * bit_period;
                    let lv = level_at(samples, t_bit);
                    let bit_is_one = if cfg.inverted {
                        lv == LogicLevel::Low
                    } else {
                        lv == LogicLevel::High
                    };
                    if bit_is_one {
                        value |= 1 << b;
                        ones += 1;
                    }
                }
                let mut next_bit_idx = 1.5 + cfg.data_bits as f64;
                let mut parity_error = false;
                if cfg.parity != UartParity::None {
                    let lv = level_at(samples, t_start + next_bit_idx * bit_period);
                    let p_one = if cfg.inverted {
                        lv == LogicLevel::Low
                    } else {
                        lv == LogicLevel::High
                    };
                    let total_ones = ones + u32::from(p_one);
                    parity_error = match cfg.parity {
                        UartParity::Even => !total_ones.is_multiple_of(2),
                        UartParity::Odd => total_ones.is_multiple_of(2),
                        UartParity::None => false,
                    };
                    next_bit_idx += 1.0;
                }
                let stop_lv = level_at(samples, t_start + next_bit_idx * bit_period);
                let framing_error = stop_lv != idle_level;
                let end_time_s = t_start + (next_bit_idx + 0.5) * bit_period;

                frames.push(UartFrame {
                    start_time_s: t_start,
                    end_time_s,
                    byte: value,
                    framing_error,
                    parity_error,
                });

                // Advance past frame end
                while i < samples.len() && samples[i].time_s < end_time_s {
                    i += 1;
                }
                continue;
            }
        }
        i += 1;
    }

    frames
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stm32UartBaudCheck {
    pub usartdiv: f64,
    pub mantissa: u16,
    pub fraction: u8,
    pub actual_baud: f64,
    pub error_pct: f64,
    pub exceeds_threshold: bool,
}

/// Compute STM32F1 USART_BRR (`OVER8 = 0`, RM0008 §27.3.4) baud rate and percentage error.
pub fn stm32f1_uart_baud_check(
    pclk_hz: f64,
    target_baud: f64,
    max_error_pct: f64,
) -> Stm32UartBaudCheck {
    let usartdiv = pclk_hz / (16.0 * target_baud);
    let mantissa = usartdiv.floor() as u16;
    let fraction = ((usartdiv - mantissa as f64) * 16.0).round() as u8;
    let (mantissa, fraction) = if fraction >= 16 {
        (mantissa + 1, 0)
    } else {
        (mantissa, fraction)
    };
    let programmed_div = mantissa as f64 + (fraction as f64) / 16.0;
    let actual_baud = pclk_hz / (16.0 * programmed_div);
    let error_pct = ((actual_baud - target_baud) / target_baud) * 100.0;
    Stm32UartBaudCheck {
        usartdiv,
        mantissa,
        fraction,
        actual_baud,
        error_pct,
        exceeds_threshold: error_pct.abs() > max_error_pct,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_export::uart_pwl_samples;

    #[test]
    fn test_stm32f1_uart_baud_known_answer() {
        // RM0008 §27.3.4: fPCLK = 8 MHz, 115200, OVER8 = 0 -> USARTDIV = 4.3403, mantissa=4, fraction=5
        let res = stm32f1_uart_baud_check(8_000_000.0, 115_200.0, 2.0);
        assert!((res.usartdiv - 4.3403).abs() < 1e-3);
        assert_eq!(res.mantissa, 4);
        assert_eq!(res.fraction, 5);
        assert!((res.actual_baud - 115_942.0).abs() < 2.0);
        assert!((res.error_pct - 0.644).abs() < 0.01);
        assert!(!res.exceeds_threshold);
    }

    #[test]
    fn test_uart_golden_vector_and_framing_error() {
        let mut samples = uart_pwl_samples(&[0x55, 0xA3], 115_200);
        let cfg = UartConfig::default();
        let frames = decode_uart(&samples, &cfg);
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].byte, 0x55);
        assert_eq!(frames[1].byte, 0xA3);
        assert!(!frames[0].framing_error);

        // Inject framing error on stop bit of first frame
        let bit_period = 1.0 / 115_200.0;
        let stop_t = frames[0].start_time_s + 9.0 * bit_period;
        if let Some(s) = samples
            .iter_mut()
            .find(|s| (s.time_s - stop_t).abs() < 0.3 * bit_period)
        {
            s.level = LogicLevel::Low;
        }
        let err_frames = decode_uart(&samples, &cfg);
        assert!(err_frames[0].framing_error);
    }
}

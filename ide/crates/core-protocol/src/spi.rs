//! SPI protocol decoder (modes 0–3, CS polarity, word size, MSB/LSB first).

use crate::{LogicLevel, LogicSample};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SpiConfig {
    pub cpol: bool,
    pub cpha: bool,
    pub word_bits: u8,
    pub lsb_first: bool,
    pub cs_active_low: bool,
}

impl SpiConfig {
    pub fn mode0() -> Self {
        Self {
            cpol: false,
            cpha: false,
            word_bits: 8,
            lsb_first: false,
            cs_active_low: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpiWord {
    pub start_time_s: f64,
    pub end_time_s: f64,
    pub mosi: u16,
    pub miso: u16,
}

/// Decode SPI words from synchronized SCK, MOSI, MISO, and CS logic samples.
pub fn decode_spi(
    sck: &[LogicSample],
    mosi: &[LogicSample],
    miso: &[LogicSample],
    cs: &[LogicSample],
    cfg: &SpiConfig,
) -> Vec<SpiWord> {
    let mut words = Vec::new();
    let n = sck.len().min(mosi.len()).min(miso.len()).min(cs.len());
    if n < 2 || cfg.word_bits == 0 {
        return words;
    }

    let sample_on_rising = cfg.cpol == cfg.cpha;
    let mut bit_idx = 0u8;
    let mut mosi_acc = 0u16;
    let mut miso_acc = 0u16;
    let mut word_start = 0.0;

    for i in 1..n {
        let cs_active = if cfg.cs_active_low {
            cs[i].level == LogicLevel::Low
        } else {
            cs[i].level == LogicLevel::High
        };
        if !cs_active {
            bit_idx = 0;
            mosi_acc = 0;
            miso_acc = 0;
            continue;
        }

        let rising = sck[i - 1].level == LogicLevel::Low && sck[i].level == LogicLevel::High;
        let falling = sck[i - 1].level == LogicLevel::High && sck[i].level == LogicLevel::Low;
        let sample_edge = if sample_on_rising { rising } else { falling };

        if sample_edge {
            if bit_idx == 0 {
                word_start = sck[i].time_s;
            }
            let b_mosi = u16::from(mosi[i].level == LogicLevel::High);
            let b_miso = u16::from(miso[i].level == LogicLevel::High);
            if cfg.lsb_first {
                mosi_acc |= b_mosi << bit_idx;
                miso_acc |= b_miso << bit_idx;
            } else {
                mosi_acc = (mosi_acc << 1) | b_mosi;
                miso_acc = (miso_acc << 1) | b_miso;
            }
            bit_idx += 1;
            if bit_idx == cfg.word_bits {
                words.push(SpiWord {
                    start_time_s: word_start,
                    end_time_s: sck[i].time_s,
                    mosi: mosi_acc,
                    miso: miso_acc,
                });
                bit_idx = 0;
                mosi_acc = 0;
                miso_acc = 0;
            }
        }
    }

    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_export::spi_pwl_samples;

    #[test]
    fn test_spi_mode0_golden_vector() {
        let (sck, mosi, miso, cs) = spi_pwl_samples(&[0x9F, 0x01], &[0xEF, 0x40]);
        let decoded = decode_spi(&sck, &mosi, &miso, &cs, &SpiConfig::mode0());
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].mosi, 0x9F);
        assert_eq!(decoded[0].miso, 0xEF);
        assert_eq!(decoded[1].mosi, 0x01);
        assert_eq!(decoded[1].miso, 0x40);
    }
}

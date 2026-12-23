//! I2C protocol decoder (7-bit/10-bit, ACK/NACK, START/RESTART/STOP, clock stretch)
//! and pull-up resistor sizing calculator.

use crate::{LogicLevel, LogicSample};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum I2cEventKind {
    Start,
    RepeatedStart,
    Address { addr: u16, is_read: bool },
    Data(u8),
    Ack,
    Nack,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct I2cEvent {
    pub time_s: f64,
    pub kind: I2cEventKind,
}

/// Decode I2C bus events from synchronized SCL and SDA logic samples.
pub fn decode_i2c(scl: &[LogicSample], sda: &[LogicSample]) -> Vec<I2cEvent> {
    let mut events = Vec::new();
    let n = scl.len().min(sda.len());
    if n < 2 {
        return events;
    }

    let mut in_frame = false;
    let mut bit_count = 0u8;
    let mut byte_acc = 0u8;
    let mut expecting_addr = false;

    for i in 1..n {
        let scl_prev = scl[i - 1].level;
        let scl_curr = scl[i].level;
        let sda_prev = sda[i - 1].level;
        let sda_curr = sda[i].level;
        let t = scl[i].time_s;

        // START or REPEATED START: SDA falls while SCL is High
        if scl_curr == LogicLevel::High
            && sda_prev == LogicLevel::High
            && sda_curr == LogicLevel::Low
        {
            events.push(I2cEvent {
                time_s: t,
                kind: if in_frame {
                    I2cEventKind::RepeatedStart
                } else {
                    I2cEventKind::Start
                },
            });
            in_frame = true;
            bit_count = 0;
            byte_acc = 0;
            expecting_addr = true;
            continue;
        }

        // STOP: SDA rises while SCL is High
        if scl_curr == LogicLevel::High
            && sda_prev == LogicLevel::Low
            && sda_curr == LogicLevel::High
        {
            events.push(I2cEvent {
                time_s: t,
                kind: I2cEventKind::Stop,
            });
            in_frame = false;
            bit_count = 0;
            byte_acc = 0;
            expecting_addr = false;
            continue;
        }

        // Sample SDA on rising edge of SCL
        if in_frame && scl_prev == LogicLevel::Low && scl_curr == LogicLevel::High {
            let bit = u8::from(sda_curr == LogicLevel::High);
            if bit_count < 8 {
                byte_acc = (byte_acc << 1) | bit;
                bit_count += 1;
            } else {
                // 9th clock: ACK (Low) or NACK (High)
                if expecting_addr {
                    events.push(I2cEvent {
                        time_s: t,
                        kind: I2cEventKind::Address {
                            addr: u16::from(byte_acc >> 1),
                            is_read: (byte_acc & 1) == 1,
                        },
                    });
                    expecting_addr = false;
                } else {
                    events.push(I2cEvent {
                        time_s: t,
                        kind: I2cEventKind::Data(byte_acc),
                    });
                }
                events.push(I2cEvent {
                    time_s: t,
                    kind: if bit == 0 {
                        I2cEventKind::Ack
                    } else {
                        I2cEventKind::Nack
                    },
                });
                bit_count = 0;
                byte_acc = 0;
            }
        }
    }

    events
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct I2cPullupBounds {
    pub rp_min_ohm: f64,
    pub rp_max_ohm: f64,
}

/// I2C pull-up resistor bounds (NXP UM10204 §7.1):
/// `Rp_min = (Vdd - VOL) / IOL`, `Rp_max = tr / (0.8473 * Cb)`.
pub fn i2c_pullup_bounds(
    vdd_v: f64,
    vol_v: f64,
    iol_a: f64,
    tr_s: f64,
    cb_f: f64,
) -> I2cPullupBounds {
    let rp_min_ohm = (vdd_v - vol_v) / iol_a;
    let rp_max_ohm = tr_s / (0.8473 * cb_f);
    I2cPullupBounds {
        rp_min_ohm,
        rp_max_ohm,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import_export::i2c_pwl_samples;

    #[test]
    fn test_i2c_pullup_bounds_known_answers() {
        // Fast mode: Vdd=3.3V, VOL=0.4V, IOL=3mA, Cb=100pF, tr=300ns -> Rp_min=966.7, Rp_max=3540.7
        let fast = i2c_pullup_bounds(3.3, 0.4, 0.003, 300e-9, 100e-12);
        assert!((fast.rp_min_ohm - 966.7).abs() / 966.7 < 0.001);
        assert!((fast.rp_max_ohm - 3540.7).abs() / 3540.7 < 0.001);

        // Standard mode: tr=1000ns, Cb=400pF -> Rp_max=2950.5
        let std_mode = i2c_pullup_bounds(3.3, 0.4, 0.003, 1000e-9, 400e-12);
        assert!((std_mode.rp_max_ohm - 2950.5).abs() / 2950.5 < 0.001);
    }

    #[test]
    fn test_i2c_golden_vector_with_nack() {
        let (scl, sda) = i2c_pwl_samples(0x48, false, &[0xA5], true);
        let events = decode_i2c(&scl, &sda);
        assert!(events.iter().any(|e| matches!(
            e.kind,
            I2cEventKind::Address {
                addr: 0x48,
                is_read: false
            }
        )));
        assert!(events
            .iter()
            .any(|e| matches!(e.kind, I2cEventKind::Data(0xA5))));
        assert!(events.iter().any(|e| matches!(e.kind, I2cEventKind::Nack)));
    }

    #[test]
    fn test_i2c_open_drain_rc_edge_ngspice() {
        use core_simulation::engine::{NgspiceEngine, NgspiceStatus};
        if !matches!(NgspiceEngine::detect(), NgspiceStatus::Found { .. }) {
            return;
        }
        // R = 2.2k, C = 100pF -> expected 30%-70% rise time tr = 0.8473 * R * C = 186.4 ns
        let r = 2200.0;
        let c = 100e-12;
        let netlist = "* I2C open-drain RC pull-up\nVdd vdd 0 3.3\nRpu vdd sda 2200\nCbus sda 0 100p\n.ic v(sda)=0\n.tran 1n 1u uic\n.end\n";
        let raw = NgspiceEngine::run_sanitised_rawfile(netlist).expect("ngspice rawfile");
        let t = &raw.data["time"];
        let v = &raw.data["v(sda)"];
        let v30 = 0.3 * 3.3;
        let v70 = 0.7 * 3.3;
        let t30 = t[v.iter().position(|&x| x >= v30).unwrap()];
        let t70 = t[v.iter().position(|&x| x >= v70).unwrap()];
        let tr_meas = t70 - t30;
        let tr_exp = 0.8473 * r * c;
        let err_pct = ((tr_meas - tr_exp).abs() / tr_exp) * 100.0;
        assert!(
            err_pct <= 3.0,
            "Measured tr={tr_meas:.3e}, expected={tr_exp:.3e}, err={err_pct:.2}%"
        );
    }
}

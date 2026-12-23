//! `core-signal`: Transmission-line impedance (IPC-2141 / Hammerstad-Jensen),
//! delay, via parasitics, crosstalk, and Signal Journey reflection analysis.

use serde::{Deserialize, Serialize};

pub const SPEED_OF_LIGHT_M_S: f64 = 2.99792458e8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccuracyBadge {
    DatasheetGrade,
    VendorModel,
    Macromodel,
    Behavioral,
    Approximation,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransmissionLineResult {
    pub z0_ohm: f64,
    pub eps_eff: f64,
    pub delay_ps_per_mm: f64,
    pub eps_r_assumed: bool,
    pub validity_warning: Option<String>,
    pub accuracy: AccuracyBadge,
}

/// Hammerstad-Jensen / IPC-2141 closed-form microstrip impedance (`w_mm`, `h_mm`, `t_mm`, `eps_r`).
pub fn microstrip_impedance(
    w_mm: f64,
    h_mm: f64,
    t_mm: f64,
    eps_r: f64,
    eps_r_assumed: bool,
) -> TransmissionLineResult {
    let u = w_mm / h_mm.max(1e-6);
    let mut warning = None;
    if !(0.1..=20.0).contains(&u) || !(1.0..=16.0).contains(&eps_r) {
        warning = Some(format!(
            "W/H ({u:.2}) or εr ({eps_r:.2}) outside Hammerstad-Jensen valid range (0.1<=W/H<=20, 1<=εr<=16)"
        ));
    }

    // Effective width correction for copper thickness t
    let w_eff = if t_mm > 0.0 && u > 1e-4 {
        w_mm + (t_mm / std::f64::consts::PI) * (1.0 + (2.0 * h_mm / t_mm).ln())
    } else {
        w_mm
    };
    let u_eff = w_eff / h_mm.max(1e-6);

    let a = 1.0
        + (1.0 / 49.0) * ((u_eff.powi(4) + (u_eff / 52.0).powi(2)) / (u_eff.powi(4) + 0.432)).ln()
        + (1.0 / 18.7) * (1.0 + (u_eff / 18.1).powi(3)).ln();
    let b = 0.564 * ((eps_r - 0.9) / (eps_r + 3.0)).powf(0.053);
    let eps_eff = 0.5 * (eps_r + 1.0) + 0.5 * (eps_r - 1.0) * (1.0 + 10.0 / u_eff).powf(-a * b);

    let f_u = 6.0 + (2.0 * std::f64::consts::PI - 6.0) * (-((30.666 / u_eff).powf(0.7528))).exp();
    let z0_air = (60.0) * (f_u / u_eff + (1.0 + (2.0 / u_eff).powi(2)).sqrt()).ln();
    let z0_ohm = z0_air / eps_eff.sqrt();

    let delay_ps_per_mm = (eps_eff.sqrt() / SPEED_OF_LIGHT_M_S) * 1e9; // 1e12 ps/s * 1e-3 m/mm

    TransmissionLineResult {
        z0_ohm,
        eps_eff,
        delay_ps_per_mm,
        eps_r_assumed,
        validity_warning: warning,
        accuracy: AccuracyBadge::Approximation,
    }
}

/// IPC-2141 symmetric stripline impedance (`w_mm`, `b_mm` plane-to-plane spacing, `t_mm`, `eps_r`).
pub fn stripline_impedance(
    w_mm: f64,
    b_mm: f64,
    t_mm: f64,
    eps_r: f64,
    eps_r_assumed: bool,
) -> TransmissionLineResult {
    let w_eff =
        w_mm + (t_mm / std::f64::consts::PI) * (1.0 - (t_mm / (b_mm - t_mm).max(1e-6)).max(0.0));
    let z0_ohm =
        (60.0 / eps_r.sqrt()) * ((4.0 * b_mm) / (std::f64::consts::PI * w_eff.max(1e-6))).ln();
    let delay_ps_per_mm = (eps_r.sqrt() / SPEED_OF_LIGHT_M_S) * 1e9;
    let warning = if w_mm / b_mm.max(1e-6) > 0.35 {
        Some("Stripline W/B > 0.35: narrow-strip approximation accuracy degrades".into())
    } else {
        None
    };

    TransmissionLineResult {
        z0_ohm,
        eps_eff: eps_r,
        delay_ps_per_mm,
        eps_r_assumed,
        validity_warning: warning,
        accuracy: AccuracyBadge::Approximation,
    }
}

/// Decide whether a net requires distributed transmission-line modeling (`td > tr / 6`).
pub fn requires_distributed_model(one_way_delay_ps: f64, rise_time_ps: f64) -> bool {
    one_way_delay_ps > (rise_time_ps / 6.0)
}

/// Via lumped inductance (nH) and capacitance (pF), Johnson & Graham (High-Speed Digital Design).
/// `L_nh ≈ 5.08 * h_in * (ln(4 * h_in / d_in) + 1)`, `C_pf ≈ 1.41 * eps_r * t_in * d1_in / (d2_in - d1_in)`.
pub fn via_lumped_lc(
    board_thickness_mm: f64,
    drill_mm: f64,
    pad_mm: f64,
    antipad_mm: f64,
    eps_r: f64,
) -> (f64, f64) {
    let h_in = board_thickness_mm / 25.4;
    let d_in = (drill_mm / 25.4).max(1e-4);
    let d1_in = pad_mm / 25.4;
    let d2_in = (antipad_mm / 25.4).max(d1_in + 0.002);
    let l_nh = 5.08 * h_in * ((4.0 * h_in / d_in).ln() + 1.0).max(0.1);
    let c_pf = 1.41 * eps_r * h_in * d1_in / (d2_in - d1_in);
    (l_nh, c_pf)
}

/// Suggest series source termination `Rs = max(0, Z0 - Rdriver)`.
pub fn suggest_series_termination_ohm(z0_ohm: f64, r_driver_ohm: f64) -> f64 {
    (z0_ohm - r_driver_ohm).max(0.0)
}

/// Reflection coefficient `Γ = (Z_L - Z_0) / (Z_L + Z_0)`.
pub fn reflection_coefficient(z_load_ohm: f64, z0_ohm: f64) -> f64 {
    if z_load_ohm.is_infinite() {
        1.0
    } else {
        (z_load_ohm - z0_ohm) / (z_load_ohm + z0_ohm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_simulation::engine::{NgspiceEngine, NgspiceStatus};

    #[test]
    fn test_fr4_microstrip_delay_sanity_band() {
        // Standard 50-ohm FR-4 microstrip: w=0.25mm, h=0.14mm, t=0.035mm, eps_r=4.4
        let res = microstrip_impedance(0.25, 0.14, 0.035, 4.4, true);
        assert!(res.eps_r_assumed);
        // Delay sanity band: 5.5 - 7.0 ps/mm (expected ~6.06 ps/mm)
        assert!(
            (5.5..=7.0).contains(&res.delay_ps_per_mm),
            "delay={:.2} ps/mm",
            res.delay_ps_per_mm
        );
    }

    #[test]
    fn test_series_rlc_ringing_ngspice_known_answer() {
        if !matches!(NgspiceEngine::detect(), NgspiceStatus::Found { .. }) {
            return;
        }
        // R=2 ohm, L=10 uH, C=1 uF, 1 V step -> zeta=0.3162, overshoot=35.09%, ring=47.75 kHz
        let netlist = "* Series RLC Ringing\nVin in 0 PULSE(0 1 0 1n 1n 1m 2m)\nR1 in n1 2\nL1 n1 out 10u\nC1 out 0 1u\n.tran 100n 100u\n.end\n";
        let raw = NgspiceEngine::run_sanitised_rawfile(netlist).expect("ngspice rlc");
        let t = &raw.data["time"];
        let v = &raw.data["v(out)"];
        let v_peak = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let peak_idx = v.iter().position(|&x| (x - v_peak).abs() < 1e-12).unwrap();
        let overshoot_pct = (v_peak - 1.0) * 100.0;
        assert!(
            (overshoot_pct - 35.09).abs() / 35.09 < 0.02,
            "overshoot={overshoot_pct:.2}%"
        );
        // Peak time = pi / omega_d = 1 / (2 * f_ring) -> f_ring = 1 / (2 * t_peak)
        let f_ring_hz = 1.0 / (2.0 * t[peak_idx]);
        assert!(
            (f_ring_hz - 47_750.0).abs() / 47_750.0 < 0.02,
            "f_ring={f_ring_hz:.1} Hz"
        );
    }

    #[test]
    fn test_transmission_line_reflections_ngspice_known_answer() {
        if !matches!(NgspiceEngine::detect(), NgspiceStatus::Found { .. }) {
            return;
        }
        // Z0=50 ohm, Rs=25 ohm, open end, TD=10ns, 1 V step:
        // Far end at 1.5*TD -> 1.3333, 3.5*TD -> 0.8889, 5.5*TD -> 1.0370, 7.5*TD -> 0.9877
        let netlist = "* Lossless T-Line Bounce\nVin in 0 PULSE(0 1 0 100p 100p 200n 400n)\nRs in near 25\nT1 near 0 far 0 Z0=50 TD=10n\nRopen far 0 1G\n.tran 100p 85n\n.end\n";
        let raw = NgspiceEngine::run_sanitised_rawfile(netlist).expect("ngspice tline");
        let t = &raw.data["time"];
        let v = &raw.data["v(far)"];
        let sample_at = |target_t: f64| -> f64 {
            let idx = t.iter().position(|&x| x >= target_t).unwrap();
            v[idx]
        };
        let checks = [
            (15e-9, 1.3333),
            (35e-9, 0.8889),
            (55e-9, 1.0370),
            (75e-9, 0.9877),
        ];
        for (ts, exp) in checks {
            let meas = sample_at(ts);
            assert!(
                (meas - exp).abs() / exp < 0.01,
                "t={ts:.1e}: meas={meas:.4} exp={exp:.4}"
            );
        }
    }
}

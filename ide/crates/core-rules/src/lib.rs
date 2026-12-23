//! `core-rules`: Data-driven TOML rule engine, thermal/crystal/stress calculations,
//! compliance checklist, and real-vs-simulated RMSE correlation.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleDefinition {
    pub id: String,
    pub severity: RuleSeverity,
    pub rationale: String,
    pub fix_hint: String,
    pub citation: String,
    pub accuracy_badge: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSet {
    pub rules: Vec<RuleDefinition>,
}

impl RuleSet {
    pub fn from_toml(toml_str: &str) -> Result<Self, String> {
        toml::from_str(toml_str).map_err(|e| format!("Invalid rule TOML: {e}"))
    }
}

/// Crystal load capacitors: `C1 = C2 = 2 * (CL - Cstray)` (in pF).
pub fn crystal_load_capacitors_pf(cl_pf: f64, c_stray_pf: f64) -> f64 {
    2.0 * (cl_pf - c_stray_pf)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LdoThermalResult {
    pub power_w: f64,
    pub junction_temp_c: f64,
}

/// Linear regulator dissipation `P = (Vin - Vout) * I` and `Tj = Ta + P * theta_ja`.
pub fn ldo_dissipation_and_temp(
    vin_v: f64,
    vout_v: f64,
    load_current_a: f64,
    theta_ja_c_per_w: f64,
    ta_c: f64,
) -> LdoThermalResult {
    let power_w = (vin_v - vout_v).max(0.0) * load_current_a.max(0.0);
    let junction_temp_c = ta_c + power_w * theta_ja_c_per_w;
    LdoThermalResult {
        power_w,
        junction_temp_c,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StressCheckResult {
    pub ref_des: String,
    pub parameter: String,
    pub measured: f64,
    pub rated_max: f64,
    pub derated_limit: f64,
    pub passed: bool,
}

/// Check simulated peak stress against rated maximum * derating factor (e.g. 0.80).
pub fn check_component_stress(
    ref_des: &str,
    parameter: &str,
    measured: f64,
    rated_max: f64,
    derating_factor: f64,
) -> StressCheckResult {
    let derated_limit = rated_max * derating_factor;
    StressCheckResult {
        ref_des: ref_des.to_string(),
        parameter: parameter.to_string(),
        measured,
        rated_max,
        derated_limit,
        passed: measured <= derated_limit,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CorrelationMetrics {
    pub mean_offset: f64,
    pub rmse: f64,
    pub amplitude_ratio: f64,
}

/// Correlate measured hardware samples against simulated trace samples (F12).
pub fn correlate_measured_vs_simulated(measured: &[f64], simulated: &[f64]) -> CorrelationMetrics {
    let n = measured.len().min(simulated.len());
    if n == 0 {
        return CorrelationMetrics {
            mean_offset: 0.0,
            rmse: 0.0,
            amplitude_ratio: 1.0,
        };
    }
    let mut sum_diff = 0.0;
    let mut sum_sq = 0.0;
    let mut max_m = f64::NEG_INFINITY;
    let mut min_m = f64::INFINITY;
    let mut max_s = f64::NEG_INFINITY;
    let mut min_s = f64::INFINITY;

    for i in 0..n {
        let d = measured[i] - simulated[i];
        sum_diff += d;
        sum_sq += d * d;
        max_m = max_m.max(measured[i]);
        min_m = min_m.min(measured[i]);
        max_s = max_s.max(simulated[i]);
        min_s = min_s.min(simulated[i]);
    }
    let span_s = (max_s - min_s).abs();
    let span_m = (max_m - min_m).abs();
    CorrelationMetrics {
        mean_offset: sum_diff / (n as f64),
        rmse: (sum_sq / (n as f64)).sqrt(),
        amplitude_ratio: if span_s > 1e-12 { span_m / span_s } else { 1.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crystal_load_caps_and_ldo_thermal_known_answers() {
        // CL=12pF, Cstray=3pF -> C1=C2=18pF exact
        assert!((crystal_load_capacitors_pf(12.0, 3.0) - 18.0).abs() < 1e-9);

        // 5V -> 3.3V, 0.3A, thetaJA=100 C/W, Ta=25 C -> P=0.51W, Tj=76 C (+/- 0.5 C)
        let ldo = ldo_dissipation_and_temp(5.0, 3.3, 0.3, 100.0, 25.0);
        assert!((ldo.power_w - 0.51).abs() < 1e-6);
        assert!((ldo.junction_temp_c - 76.0).abs() <= 0.5);
    }

    #[test]
    fn test_stress_derating_and_correlation_metrics() {
        let s = check_component_stress("R1", "Power_W", 0.22, 0.25, 0.80);
        assert!(!s.passed); // 0.22 W exceeds 0.20 W derated limit

        let corr = correlate_measured_vs_simulated(&[1.1, 2.1, 3.1], &[1.0, 2.0, 3.0]);
        assert!((corr.mean_offset - 0.1).abs() < 1e-9);
        assert!((corr.rmse - 0.1).abs() < 1e-9);
    }
}

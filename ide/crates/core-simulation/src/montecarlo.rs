//! Monte Carlo tolerance analysis, deterministic seeded RNG, and Tellegen power-balance self-check.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonteCarloConfig {
    pub runs: usize,
    pub seed: u64,
    pub default_tolerance_pct: f64,
}

impl Default for MonteCarloConfig {
    fn default() -> Self {
        Self {
            runs: 25,
            seed: 42,
            default_tolerance_pct: 5.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MonteCarloSummary {
    pub runs: usize,
    pub seed: u64,
    pub mean: f64,
    pub sigma: f64,
    pub min: f64,
    pub max: f64,
    pub yield_pct: f64,
}

/// Deterministic xorshift64* PRNG for reproducible Monte Carlo tolerance sampling.
pub fn sample_uniform_tolerance(seed: &mut u64, nominal: f64, tolerance_pct: f64) -> f64 {
    let mut x = if *seed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        *seed
    };
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *seed = x;
    let u = ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 11) as f64 / ((1u64 << 53) as f64);
    let frac = (u * 2.0 - 1.0) * (tolerance_pct / 100.0);
    nominal * (1.0 + frac)
}

pub fn summarize_samples(
    samples: &[f64],
    seed: u64,
    spec_min: Option<f64>,
    spec_max: Option<f64>,
) -> MonteCarloSummary {
    if samples.is_empty() {
        return MonteCarloSummary {
            runs: 0,
            seed,
            mean: 0.0,
            sigma: 0.0,
            min: 0.0,
            max: 0.0,
            yield_pct: 0.0,
        };
    }
    let n = samples.len() as f64;
    let mean = samples.iter().sum::<f64>() / n;
    let var = samples.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / n;
    let sigma = var.sqrt();
    let min = samples.iter().copied().fold(f64::INFINITY, f64::min);
    let max = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let passed = samples
        .iter()
        .filter(|&&x| spec_min.is_none_or(|lo| x >= lo) && spec_max.is_none_or(|hi| x <= hi))
        .count();
    MonteCarloSummary {
        runs: samples.len(),
        seed,
        mean,
        sigma,
        min,
        max,
        yield_pct: (passed as f64 / n) * 100.0,
    }
}

/// Per-element signed power (`V * I`, passive sign convention: >0 absorbed, <0 delivered).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementPower {
    pub ref_des: String,
    pub voltage_v: f64,
    pub current_a: f64,
    pub power_w: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TellegenCheckResult {
    pub source_power_w: f64,
    pub load_power_w: f64,
    pub relative_error_pct: f64,
    pub passed: bool,
}

/// Built-in Tellegen power conservation self-check: `Σ P(sources) == Σ P(loads)` within 0.1%.
pub fn check_tellegen_power_balance(elements: &[ElementPower]) -> TellegenCheckResult {
    let mut source_power_w = 0.0;
    let mut load_power_w = 0.0;
    for el in elements {
        if el.power_w < 0.0 {
            source_power_w += -el.power_w;
        } else {
            load_power_w += el.power_w;
        }
    }
    let denom = source_power_w.max(load_power_w).max(1e-12);
    let relative_error_pct = ((source_power_w - load_power_w).abs() / denom) * 100.0;
    TellegenCheckResult {
        source_power_w,
        load_power_w,
        relative_error_pct,
        passed: relative_error_pct <= 0.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_monte_carlo_reproducible_and_tellegen_check() {
        let mut s1 = 12345u64;
        let mut s2 = 12345u64;
        assert_eq!(
            sample_uniform_tolerance(&mut s1, 1000.0, 5.0),
            sample_uniform_tolerance(&mut s2, 1000.0, 5.0)
        );

        let chk = check_tellegen_power_balance(&[
            ElementPower {
                ref_des: "V1".into(),
                voltage_v: 5.0,
                current_a: 0.005,
                power_w: -0.025,
            },
            ElementPower {
                ref_des: "R1".into(),
                voltage_v: 5.0,
                current_a: 0.005,
                power_w: 0.025,
            },
        ]);
        assert!(chk.passed);
        assert!(chk.relative_error_pct < 0.01);
    }
}

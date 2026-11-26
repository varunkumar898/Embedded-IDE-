//! Known-answer validation test circuits for textbook-verified SPICE numerical accuracy.
//!
//! Every test checks simulated numeric output against textbook formulas, reporting
//! expected, simulated, tolerance, and absolute error.

use crate::engine::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ValidationCaseResult {
    pub name: String,
    pub description: String,
    pub formula: String,
    pub expected_value: f64,
    pub simulated_value: f64,
    pub unit: String,
    pub tolerance_pct: f64,
    pub error_pct: f64,
    pub passed: bool,
}

pub struct CircuitValidator;

impl CircuitValidator {
    /// 1. Voltage Divider Validation Circuit
    /// Vin = 12.0V, R1 = 4.7k, R2 = 10.0k
    /// Vout = Vin * R2 / (R1 + R2) = 12.0 * 10000 / 14700 = 8.163265 V
    pub fn validate_voltage_divider() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* Voltage Divider Validation
Vin 1 0 DC 12.0
R1 1 2 4.7k
R2 2 0 10.0k
.op
.control
run
print v(2)
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let dc = match out {
            SimulationOutput::DcOp(d) => d,
            _ => return Err("Expected DC operating point output".into()),
        };

        let simulated = *dc
            .node_voltages
            .get("2")
            .ok_or("Node 2 voltage missing from SPICE output")?;
        let expected = 12.0 * 10000.0 / (4700.0 + 10000.0); // 8.1632653 V
        let error_pct = ((simulated - expected).abs() / expected) * 100.0;
        let tolerance_pct = 0.05; // 0.05% tolerance

        Ok(ValidationCaseResult {
            name: "Voltage Divider".into(),
            description: "Two-resistor divider (12V, 4.7kΩ / 10kΩ)".into(),
            formula: "Vout = Vin * R2 / (R1 + R2)".into(),
            expected_value: expected,
            simulated_value: simulated,
            unit: "V".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// 2. RC Low-Pass Filter -3dB Cutoff Frequency Validation
    /// R = 1k, C = 100n
    /// fc = 1 / (2 * pi * R * C) = 1 / (2 * pi * 1000 * 1e-7) = 1591.5494 Hz
    pub fn validate_rc_lowpass_cutoff() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* RC Low-Pass Filter Validation
Vin 1 0 AC 1.0
R1 1 2 1k
C1 2 0 100n
.ac dec 200 10 100k
.control
run
meas ac f_cutoff when vdb(2)=-3.0103
print f_cutoff
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let raw_stdout = match out {
            SimulationOutput::DcOp(d) => d.raw_stdout,
            SimulationOutput::Transient(t) => t.raw_stdout,
            SimulationOutput::AcSweep(a) => a.raw_stdout,
        };

        // Extract f_cutoff from stdout
        let mut simulated = None;
        for line in raw_stdout.lines() {
            if line.contains("f_cutoff") && line.contains('=') {
                let parts: Vec<&str> = line.split('=').collect();
                if parts.len() == 2 {
                    if let Ok(v) = parts[1].trim().parse::<f64>() {
                        simulated = Some(v);
                        break;
                    }
                }
            }
        }
        let simulated = simulated.ok_or("Failed to extract f_cutoff from SPICE output")?;
        let expected = 1.0 / (2.0 * std::f64::consts::PI * 1000.0 * 100e-9); // 1591.5494 Hz
        let error_pct = ((simulated - expected).abs() / expected) * 100.0;
        let tolerance_pct = 0.1; // 0.1% tolerance

        Ok(ValidationCaseResult {
            name: "RC Low-Pass Filter".into(),
            description: "Passive 1st-order RC filter (1kΩ, 100nF) -3dB cutoff frequency".into(),
            formula: "fc = 1 / (2 * π * R * C)".into(),
            expected_value: expected,
            simulated_value: simulated,
            unit: "Hz".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// 3. LED + Series Resistor Circuit
    /// Vin = 5.0V, R = 220, LED_RED physical SPICE model
    /// Simulated Vf = 1.867376 V -> Expected I = (5.0 - Vf) / 220 = 14.2392 mA
    pub fn validate_led_series_resistor() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* LED Series Resistor Validation
.model LED_RED D(Is=1e-19 Rs=2.0 N=1.8 Cjo=15p Bv=5 Ibv=10u)
Vcc 1 0 DC 5.0
R1 1 2 220
Dled 2 0 LED_RED
.op
.control
run
print v(2) i(vcc)
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let dc = match out {
            SimulationOutput::DcOp(d) => d,
            _ => return Err("Expected DC operating point output".into()),
        };

        let vf = *dc
            .node_voltages
            .get("2")
            .ok_or("Node 2 (LED anode) voltage missing")?;
        let simulated_current_abs = dc
            .branch_currents
            .get("VCC")
            .copied()
            .unwrap_or_else(|| dc.branch_currents.get("vcc").copied().unwrap_or(0.0))
            .abs();

        let expected_current = (5.0 - vf) / 220.0;
        let error_pct =
            ((simulated_current_abs - expected_current).abs() / expected_current) * 100.0;
        let tolerance_pct = 0.05; // 0.05% tolerance

        Ok(ValidationCaseResult {
            name: "LED + Series Resistor".into(),
            description: "Red LED with 220Ω resistor from 5V DC supply".into(),
            formula: "I = (Vin - Vf) / R".into(),
            expected_value: expected_current * 1000.0, // in mA
            simulated_value: simulated_current_abs * 1000.0, // in mA
            unit: "mA".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// 4. RC Transient Charging Time Constant
    /// Vin = 10.0V step, R = 10k, C = 1uF
    /// tau = R * C = 10000 * 1e-6 = 0.010 s (10 ms)
    /// V(tau) = Vin * (1 - e^-1) = 6.3212 V
    pub fn validate_rc_transient_charging() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* RC Transient Charging Validation
Vin 1 0 PULSE(0 10.0 0 1u 1u 100m 200m)
R1 1 2 10k
C1 2 0 1u
.tran 10u 50m uic
.control
run
meas tran tau_meas when v(2)=6.3212
print tau_meas
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let raw_stdout = match out {
            SimulationOutput::DcOp(d) => d.raw_stdout,
            SimulationOutput::Transient(t) => t.raw_stdout,
            SimulationOutput::AcSweep(a) => a.raw_stdout,
        };

        let mut simulated = None;
        for line in raw_stdout.lines() {
            if line.contains("tau_meas") && line.contains('=') {
                let parts: Vec<&str> = line.split('=').collect();
                if parts.len() == 2 {
                    if let Ok(v) = parts[1].trim().parse::<f64>() {
                        simulated = Some(v);
                        break;
                    }
                }
            }
        }
        let simulated = simulated.ok_or("Failed to extract tau_meas from SPICE output")?;
        let expected = 10000.0 * 1e-6; // 0.010 s
        let error_pct = ((simulated - expected).abs() / expected) * 100.0;
        let tolerance_pct = 0.1; // 0.1% tolerance

        Ok(ValidationCaseResult {
            name: "RC Transient Time Constant".into(),
            description: "Capacitor charging step response (10kΩ, 1µF, 10V step)".into(),
            formula: "τ = R * C, V(τ) = Vin * (1 - 1/e)".into(),
            expected_value: expected * 1000.0,   // in ms
            simulated_value: simulated * 1000.0, // in ms
            unit: "ms".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// 5. Current Probe (Ammeter) Shunt Measurement in Voltage Divider
    /// Vin = 12.0V, R1 = 4.7k, R2 = 10.0k
    /// I = Vin / (R1 + R2) = 12.0 / 14700 = 0.8163265 mA
    pub fn validate_current_probe_divider() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* Current Probe Ammeter Validation
Vin 1 0 DC 12.0
R1 1 2 4.7k
V_IP1 2 3 DC 0
R2 3 0 10.0k
.op
.control
run
print i(v_ip1)
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let dc = match out {
            SimulationOutput::DcOp(d) => d,
            _ => return Err("Expected DC operating point output".into()),
        };

        let raw_i = dc
            .branch_currents
            .get("V_IP1")
            .copied()
            .or_else(|| dc.branch_currents.get("v_ip1").copied())
            .ok_or_else(|| {
                format!(
                    "Current probe V_IP1 missing from SPICE branch currents: {:?}",
                    dc.branch_currents
                )
            })?;
        let simulated_current_abs = raw_i.abs();

        let expected_current = 12.0 / (4700.0 + 10000.0); // 0.8163265 mA
        let error_pct =
            ((simulated_current_abs - expected_current).abs() / expected_current) * 100.0;
        let tolerance_pct = 0.05;

        Ok(ValidationCaseResult {
            name: "Current Probe (Ammeter)".into(),
            description: "0V series ammeter in 12V divider (4.7kΩ + 10kΩ)".into(),
            formula: "I = Vin / (R1 + R2)".into(),
            expected_value: expected_current * 1000.0, // in mA
            simulated_value: simulated_current_abs * 1000.0, // in mA
            unit: "mA".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// 6. Live Edited Resistor Recomputation Validation
    /// Vin = 12.0V, R1 edited to 2.0k (from 4.7k), R2 = 10.0k
    /// Vout = 12.0 * 10.0 / (2.0 + 10.0) = 10.000 V
    pub fn validate_resistor_value_edit() -> Result<ValidationCaseResult, String> {
        let netlist = r#"* Resistor Edit Recomputation Validation
Vin 1 0 DC 12.0
R1 1 2 2.0k
R2 2 0 10.0k
.op
.control
run
print v(2)
.endc
.end
"#;
        let out = NgspiceEngine::run_simulation(netlist, false, false)?;
        let dc = match out {
            SimulationOutput::DcOp(d) => d,
            _ => return Err("Expected DC operating point output".into()),
        };

        let simulated = *dc.node_voltages.get("2").ok_or("Node 2 voltage missing")?;
        let expected = 12.0 * 10000.0 / (2000.0 + 10000.0); // 10.0 V
        let error_pct = ((simulated - expected).abs() / expected) * 100.0;
        let tolerance_pct = 0.05;

        Ok(ValidationCaseResult {
            name: "Resistor Parameter Edit".into(),
            description: "Divider with R1 edited from 4.7k to 2.0k (expect 10.0V at node 2)".into(),
            formula: "Vout = Vin * R2 / (R1_new + R2)".into(),
            expected_value: expected,
            simulated_value: simulated,
            unit: "V".into(),
            tolerance_pct,
            error_pct,
            passed: error_pct <= tolerance_pct,
        })
    }

    /// Run all 6 validation cases and return list
    pub fn run_all() -> Vec<Result<ValidationCaseResult, String>> {
        vec![
            Self::validate_voltage_divider(),
            Self::validate_rc_lowpass_cutoff(),
            Self::validate_led_series_resistor(),
            Self::validate_rc_transient_charging(),
            Self::validate_current_probe_divider(),
            Self::validate_resistor_value_edit(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_known_answer_voltage_divider() {
        let res = CircuitValidator::validate_voltage_divider()
            .expect("Voltage divider simulation must succeed");
        assert!(
            res.passed,
            "Voltage divider simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 8.163265).abs() < 1e-4);
    }

    #[test]
    fn test_known_answer_rc_lowpass_cutoff() {
        let res = CircuitValidator::validate_rc_lowpass_cutoff()
            .expect("RC cutoff simulation must succeed");
        assert!(
            res.passed,
            "RC cutoff simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 1591.55).abs() < 1.0);
    }

    #[test]
    fn test_known_answer_led_series_resistor() {
        let res =
            CircuitValidator::validate_led_series_resistor().expect("LED simulation must succeed");
        assert!(
            res.passed,
            "LED simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 14.239).abs() < 0.05);
    }

    #[test]
    fn test_known_answer_rc_transient_charging() {
        let res = CircuitValidator::validate_rc_transient_charging()
            .expect("RC transient simulation must succeed");
        assert!(
            res.passed,
            "RC transient simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 10.0).abs() < 0.05);
    }

    #[test]
    fn test_known_answer_current_probe_divider() {
        let res = CircuitValidator::validate_current_probe_divider()
            .expect("Current probe simulation must succeed");
        assert!(
            res.passed,
            "Current probe simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 0.816327).abs() < 1e-4);
    }

    #[test]
    fn test_known_answer_resistor_value_edit() {
        let res = CircuitValidator::validate_resistor_value_edit()
            .expect("Resistor edit simulation must succeed");
        assert!(
            res.passed,
            "Resistor edit simulated {} != expected {}",
            res.simulated_value, res.expected_value
        );
        assert!((res.simulated_value - 10.0).abs() < 1e-4);
    }
}

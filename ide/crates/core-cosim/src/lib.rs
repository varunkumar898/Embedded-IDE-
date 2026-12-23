//! `core-cosim`: Generalized Renode firmware–circuit quantum lockstep co-simulation,
//! capability matrix, virtual peripherals, and fault-injection diagnostics.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_QUANTUM_US: u64 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupportLevel {
    Supported,
    Partial,
    No,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McuCapabilityRow {
    pub mcu: String,
    pub renode_platform: Option<String>,
    pub cpu: SupportLevel,
    pub gpio: SupportLevel,
    pub uart: SupportLevel,
    pub i2c: SupportLevel,
    pub spi: SupportLevel,
    pub adc: SupportLevel,
    pub timers_pwm: SupportLevel,
    pub gdb_port: u16,
}

/// Build capability matrix for supported targets from known Renode `.repl` platforms.
pub fn default_capability_matrix() -> Vec<McuCapabilityRow> {
    vec![
        McuCapabilityRow {
            mcu: "STM32F103C8".into(),
            renode_platform: Some("platforms/cpus/stm32f103.repl".into()),
            cpu: SupportLevel::Supported,
            gpio: SupportLevel::Supported,
            uart: SupportLevel::Supported,
            i2c: SupportLevel::Partial,
            spi: SupportLevel::Partial,
            adc: SupportLevel::Partial,
            timers_pwm: SupportLevel::Partial,
            gdb_port: 3333,
        },
        McuCapabilityRow {
            mcu: "STM32F401RE".into(),
            renode_platform: Some("platforms/cpus/stm32f4.repl".into()),
            cpu: SupportLevel::Supported,
            gpio: SupportLevel::Supported,
            uart: SupportLevel::Supported,
            i2c: SupportLevel::Supported,
            spi: SupportLevel::Supported,
            adc: SupportLevel::Partial,
            timers_pwm: SupportLevel::Supported,
            gdb_port: 3333,
        },
        McuCapabilityRow {
            mcu: "ESP32".into(),
            renode_platform: None,
            cpu: SupportLevel::No,
            gpio: SupportLevel::No,
            uart: SupportLevel::No,
            i2c: SupportLevel::No,
            spi: SupportLevel::No,
            adc: SupportLevel::No,
            timers_pwm: SupportLevel::No,
            gdb_port: 0,
        },
    ]
}

/// Generate a Renode `.resc` script from capability matrix + firmware ELF path (no hardcoded STM32F401).
pub fn generate_renode_script(cap: &McuCapabilityRow, elf_path: &str) -> Result<String, String> {
    let repl = cap.renode_platform.as_deref().ok_or_else(|| {
        format!(
            "MCU '{}' has no verified Renode platform; falling back to behavioral mode",
            cap.mcu
        )
    })?;
    Ok(format!(
        "mach create \"{mcu}\"\nmachine LoadPlatformDescription @{repl}\nsysbus LoadELF @{elf_path}\nmachine StartGdbServer {gdb}\n",
        mcu = cap.mcu,
        gdb = cap.gdb_port,
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InjectedFault {
    MissingPullup,
    FloatingInput,
    WrongBaud,
    LevelMismatch3v3Vs5v,
    BrownOutRamp,
    ReversedSupply,
    ShortToGround,
    NoisySupply,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultDiagnosis {
    pub fault: InjectedFault,
    pub symptom: String,
    pub root_cause: String,
    pub rule_id: String,
}

/// Map an injected fault + observed bus/rail state to a diagnostic explanation and rule ID.
pub fn diagnose_fault(fault: InjectedFault) -> FaultDiagnosis {
    match fault {
        InjectedFault::MissingPullup => FaultDiagnosis {
            fault,
            symptom: "SDA/SCL stays near 0 V and never rises above VIL".into(),
            root_cause: "Open-drain I2C line lacks a pull-up resistor to VDD".into(),
            rule_id: "ERC-I2C-PULLUP".into(),
        },
        InjectedFault::FloatingInput => FaultDiagnosis {
            fault,
            symptom: "Input pin oscillates or sits in indeterminate band (VIL..VIH)".into(),
            root_cause: "High-impedance CMOS input left unconnected without pull-up/down".into(),
            rule_id: "ERC-003".into(),
        },
        InjectedFault::WrongBaud => FaultDiagnosis {
            fault,
            symptom: "UART decoder reports framing errors and garbled bytes".into(),
            root_cause: "Transmitter baud rate error exceeds receiver tolerance (>2%)".into(),
            rule_id: "PROTO-UART-BAUD".into(),
        },
        InjectedFault::LevelMismatch3v3Vs5v => FaultDiagnosis {
            fault,
            symptom: "5 V driver forward-biases 3.3 V MCU ESD clamp diode above VDD + 0.3 V".into(),
            root_cause: "Non-5V-tolerant pin driven above absolute maximum rating".into(),
            rule_id: "DEV-ABSMAX-IO".into(),
        },
        InjectedFault::BrownOutRamp => FaultDiagnosis {
            fault,
            symptom: "MCU resets mid-execution as VDD dips below BOR threshold".into(),
            root_cause: "Slow or drooping supply ramp triggers brown-out reset".into(),
            rule_id: "PWR-BOR-MARGIN".into(),
        },
        InjectedFault::ReversedSupply => FaultDiagnosis {
            fault,
            symptom: "Massive reverse current through protection/substrate diodes".into(),
            root_cause: "Supply polarity inverted without reverse-polarity protection".into(),
            rule_id: "PWR-REV-POLARITY".into(),
        },
        InjectedFault::ShortToGround => FaultDiagnosis {
            fault,
            symptom: "Rail collapses to ~0 V with over-current saturation".into(),
            root_cause: "Low-impedance fault from supply rail to GND".into(),
            rule_id: "PWR-SHORT-GND".into(),
        },
        InjectedFault::NoisySupply => FaultDiagnosis {
            fault,
            symptom: "ADC readings scatter and PLL/clock jitter increases".into(),
            root_cause: "Supply ripple exceeds regulator/decoupling rejection budget".into(),
            rule_id: "PWR-RIPPLE".into(),
        },
    }
}

/// Virtual peripheral device attached to MCU pins in lockstep co-simulation.
pub trait VirtualDevice: Send {
    fn name(&self) -> &str;
    fn step(&mut self, time_s: f64, pin_inputs: &BTreeMap<String, f64>) -> BTreeMap<String, f64>;
}

/// Virtual LED + series resistor load.
pub struct VirtualLed {
    pub name: String,
    pub pin: String,
    pub vf_v: f64,
    pub series_ohm: f64,
    pub current_a: f64,
    pub is_lit: bool,
}

impl VirtualDevice for VirtualLed {
    fn name(&self) -> &str {
        &self.name
    }

    fn step(&mut self, _time_s: f64, pin_inputs: &BTreeMap<String, f64>) -> BTreeMap<String, f64> {
        let v = pin_inputs.get(&self.pin).copied().unwrap_or(0.0);
        self.current_a = if v > self.vf_v {
            (v - self.vf_v) / self.series_ohm.max(1.0)
        } else {
            0.0
        };
        self.is_lit = self.current_a >= 0.001;
        BTreeMap::new()
    }
}

/// Quantum lockstep coordinator state tracking shared virtual time & sync error bound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockstepState {
    pub quantum_us: u64,
    pub virtual_time_us: u64,
    pub sync_error_bound_us: u64,
    pub accuracy_note: String,
}

impl Default for LockstepState {
    fn default() -> Self {
        Self {
            quantum_us: DEFAULT_QUANTUM_US,
            virtual_time_us: 0,
            sync_error_bound_us: DEFAULT_QUANTUM_US,
            accuracy_note: "Approximation: analog feedback faster than quantum Δt is not captured"
                .into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_renode_script_from_capability_matrix_and_fault_diagnosis() {
        let matrix = default_capability_matrix();
        let f103 = matrix.iter().find(|r| r.mcu == "STM32F103C8").unwrap();
        let script = generate_renode_script(f103, "build/blink.elf").unwrap();
        assert!(script.contains("stm32f103.repl"));
        assert!(script.contains("StartGdbServer 3333"));

        let esp = matrix.iter().find(|r| r.mcu == "ESP32").unwrap();
        assert!(generate_renode_script(esp, "build/app.elf").is_err());

        let diag = diagnose_fault(InjectedFault::MissingPullup);
        assert_eq!(diag.rule_id, "ERC-I2C-PULLUP");
    }

    #[test]
    fn test_virtual_led_step() {
        let mut led = VirtualLed {
            name: "LD2".into(),
            pin: "PA5".into(),
            vf_v: 2.0,
            series_ohm: 330.0,
            current_a: 0.0,
            is_lit: false,
        };
        let mut inputs = BTreeMap::new();
        inputs.insert("PA5".into(), 3.3);
        led.step(50e-6, &inputs);
        assert!(led.is_lit);
        assert!((led.current_a - 0.003939).abs() < 1e-4);
    }
}

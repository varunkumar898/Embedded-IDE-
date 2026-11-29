//! Professional-grade SPICE component models and library definitions.
//!
//! Exposes physical SPICE parameters with engineering unit parsing, real semiconductor
//! models, and subcircuit macromodels.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ComponentKind {
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    VoltageSource,
    CurrentSource,
    CurrentProbe,
    OpAmp,
    VoltageRegulator,
    Bjt,
    Mosfet,
    DcMotor,
    Ground,
    Microcontroller,
    Custom(String),
}

impl ComponentKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Resistor => "Resistor",
            Self::Capacitor => "Capacitor",
            Self::Inductor => "Inductor",
            Self::Diode => "Diode / LED",
            Self::VoltageSource => "Voltage Source",
            Self::CurrentSource => "Current Source",
            Self::CurrentProbe => "Current Probe (Ammeter)",
            Self::OpAmp => "Operational Amplifier (LM358/TL072)",
            Self::VoltageRegulator => "Voltage Regulator (LM7805)",
            Self::Bjt => "Bipolar Junction Transistor (BJT)",
            Self::Mosfet => "MOSFET Transistor",
            Self::DcMotor => "DC Motor (RLC + Back-EMF)",
            Self::Ground => "Ground (0V Reference)",
            Self::Microcontroller => "Microcontroller (MCU)",
            Self::Custom(_) => "Custom Plugin Component",
        }
    }

    pub fn prefix(&self) -> &'static str {
        match self {
            Self::Resistor => "R",
            Self::Capacitor => "C",
            Self::Inductor => "L",
            Self::Diode => "D",
            Self::VoltageSource => "V",
            Self::CurrentSource => "I",
            Self::CurrentProbe => "IP",
            Self::OpAmp => "X_U",
            Self::VoltageRegulator => "X_REG",
            Self::Bjt => "Q",
            Self::Mosfet => "M",
            Self::DcMotor => "X_MOT",
            Self::Ground => "GND",
            Self::Microcontroller => "U",
            Self::Custom(_) => "X",
        }
    }

    /// Returns whether this component is a simplified lumped approximation
    /// versus a datasheet-grade SPICE device model.
    pub fn is_approximation(&self) -> bool {
        matches!(self, Self::DcMotor)
    }

    pub fn accuracy_note(&self) -> &'static str {
        match self {
            Self::CurrentProbe => "Ideal 0V shunt ammeter: reads real ngspice branch current with zero circuit burden.",
            Self::DcMotor => "Simplified approximation: 2nd-order electrical-mechanical equivalent circuit (Ra, La, Ke, J, B). Not cycle-accurate or commutator-sparking modeled.",
            Self::VoltageRegulator => "Macromodel: 5.0V output reference with 2.0V dropout and 1.5A current limit characteristics.",
            Self::OpAmp => "Datasheet macromodel: Differential input impedance, open-loop gain (100k), 1MHz GBW pole, and rail clamping.",
            Self::Diode => "Physical SPICE diode model with saturation current (Is), emission coefficient (N), and ohmic resistance (Rs).",
            Self::Bjt => "Gummel-Poon BJT SPICE model with forward beta (Bf) and junction capacitances.",
            Self::Mosfet => "Level-3 Shichman-Hodges MOSFET model with threshold voltage (Vto) and transconductance (Kp).",
            Self::Microcontroller => "Physical MCU configuration driven by hardware device database (pins, alternate functions, clock tree, peripherals). Protocol signal generation uses standard square-wave clock/packet macromodels (logical-level approximation).",
            _ => "Datasheet-grade lumped SPICE model.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiodeModel {
    Switching1N4148,
    Rectifier1N4007,
    Zener5V1,
    Schottky1N5819,
    LedRed,
    LedGreen,
    LedBlue,
    LedWhite,
    LedIr,
}

impl DiodeModel {
    pub fn all() -> &'static [Self] {
        &[
            Self::Switching1N4148,
            Self::Rectifier1N4007,
            Self::Zener5V1,
            Self::Schottky1N5819,
            Self::LedRed,
            Self::LedGreen,
            Self::LedBlue,
            Self::LedWhite,
            Self::LedIr,
        ]
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Switching1N4148 => "Signal Diode (1N4148)",
            Self::Rectifier1N4007 => "Rectifier Diode (1N4007)",
            Self::Zener5V1 => "Zener Diode 5.1V (1N4733A)",
            Self::Schottky1N5819 => "Schottky Diode (1N5819)",
            Self::LedRed => "LED Red (1.85V)",
            Self::LedGreen => "LED Green (2.10V)",
            Self::LedBlue => "LED Blue (3.10V)",
            Self::LedWhite => "LED White (3.20V)",
            Self::LedIr => "LED Infrared (1.30V)",
        }
    }

    pub fn model_name(&self) -> &'static str {
        match self {
            Self::Switching1N4148 => "D1N4148",
            Self::Rectifier1N4007 => "D1N4007",
            Self::Zener5V1 => "DZ5V1",
            Self::Schottky1N5819 => "D1N5819",
            Self::LedRed => "LED_RED",
            Self::LedGreen => "LED_GREEN",
            Self::LedBlue => "LED_BLUE",
            Self::LedWhite => "LED_WHITE",
            Self::LedIr => "LED_IR",
        }
    }

    pub fn spice_definition(&self) -> &'static str {
        match self {
            Self::Switching1N4148 => {
                ".model D1N4148 D(Is=2.52n Rs=0.568 N=1.752 Cjo=4p M=0.4 tt=20n Bv=100 Ibv=100u)"
            }
            Self::Rectifier1N4007 => {
                ".model D1N4007 D(Is=7.027n Rs=0.0341 N=1.8 Cjo=10p M=0.333 Bv=1000 Ibv=5u)"
            }
            Self::Zener5V1 => ".model DZ5V1 D(Is=1.5n Rs=0.5 N=1.5 Cjo=20p Bv=5.1 Ibv=5m)",
            Self::Schottky1N5819 => {
                ".model D1N5819 D(Is=3.0u Rs=0.05 N=1.05 Cjo=110p Bv=40 Ibv=1m)"
            }
            Self::LedRed => ".model LED_RED D(Is=1e-19 Rs=2.0 N=1.8 Cjo=15p Bv=5 Ibv=10u)",
            Self::LedGreen => ".model LED_GREEN D(Is=1e-20 Rs=2.5 N=1.9 Cjo=15p Bv=5 Ibv=10u)",
            Self::LedBlue => ".model LED_BLUE D(Is=1e-22 Rs=3.0 N=2.0 Cjo=15p Bv=5 Ibv=10u)",
            Self::LedWhite => ".model LED_WHITE D(Is=1e-23 Rs=3.2 N=2.1 Cjo=15p Bv=5 Ibv=10u)",
            Self::LedIr => ".model LED_IR D(Is=1e-13 Rs=1.5 N=1.5 Cjo=20p Bv=5 Ibv=10u)",
        }
    }

    pub fn typical_forward_voltage(&self) -> f64 {
        match self {
            Self::Switching1N4148 => 0.65,
            Self::Rectifier1N4007 => 0.70,
            Self::Zener5V1 => 0.72,
            Self::Schottky1N5819 => 0.32,
            Self::LedRed => 1.85,
            Self::LedGreen => 2.10,
            Self::LedBlue => 3.10,
            Self::LedWhite => 3.20,
            Self::LedIr => 1.30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BjtPolarity {
    Npn2N2222,
    Pnp2N3906,
}

impl BjtPolarity {
    pub fn model_name(&self) -> &'static str {
        match self {
            Self::Npn2N2222 => "Q2N2222",
            Self::Pnp2N3906 => "Q2N3906",
        }
    }

    pub fn spice_definition(&self) -> &'static str {
        match self {
            Self::Npn2N2222 => ".model Q2N2222 NPN(Is=14.34f Xti=3 Eg=1.11 Vaf=74.03 Bf=255.9 Ne=1.307 Ise=14.34f Ikf=.2847 Xtb=1.5 Br=6.092 Nc=2 Isc=0 Ikr=0 Rc=1 Cjc=7.306p Mjc=.3416 Vjc=.75 Fc=.5 Cje=22.01p Mje=.377 Vje=.75 Tr=46.91n Tf=411.1p Itf=.6 Vtf=1.7 Xtf=3 Rb=10)",
            Self::Pnp2N3906 => ".model Q2N3906 PNP(Is=1.41f Xti=3 Eg=1.11 Vaf=18.7 Bf=180.7 Ne=1.5 Ise=0 Ikf=80m Xtb=1.5 Br=4.977 Nc=2 Isc=0 Ikr=0 Rc=2.5 Cjc=4.5p Mjc=.3 Vjc=.75 Fc=.5 Cje=10p Mje=.35 Vje=.75 Tr=50n Tf=500p Rb=20)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VoltageSourceWaveform {
    Dc {
        voltage: String,
    },
    Ac {
        amplitude: String,
        frequency: String,
        phase: String,
    },
    Pulse {
        v_initial: String,
        v_pulsed: String,
        delay: String,
        rise_time: String,
        fall_time: String,
        pulse_width: String,
        period: String,
    },
    Sine {
        offset: String,
        amplitude: String,
        frequency: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum McuPinRole {
    Gpio,
    UsartTx,
    UsartRx,
    SpiSck,
    SpiMosi,
    SpiMiso,
    I2cScl,
    I2cSda,
    PwmOut,
    AdcIn,
}

impl McuPinRole {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Gpio => "GPIO (Standard I/O)",
            Self::UsartTx => "USART_TX (Serial Transmit)",
            Self::UsartRx => "USART_RX (Serial Receive)",
            Self::SpiSck => "SPI_SCK (Clock)",
            Self::SpiMosi => "SPI_MOSI (Master Out)",
            Self::SpiMiso => "SPI_MISO (Master In)",
            Self::I2cScl => "I2C_SCL (Clock)",
            Self::I2cSda => "I2C_SDA (Data)",
            Self::PwmOut => "PWM_Out (Timer Output)",
            Self::AdcIn => "ADC_In (Analog Channel)",
        }
    }

    pub fn short_name(&self) -> &'static str {
        match self {
            Self::Gpio => "GPIO",
            Self::UsartTx => "TX",
            Self::UsartRx => "RX",
            Self::SpiSck => "SCK",
            Self::SpiMosi => "MOSI",
            Self::SpiMiso => "MISO",
            Self::I2cScl => "SCL",
            Self::I2cSda => "SDA",
            Self::PwmOut => "PWM",
            Self::AdcIn => "ADC",
        }
    }

    pub fn is_protocol_signal(&self) -> bool {
        matches!(
            self,
            Self::UsartTx | Self::SpiSck | Self::SpiMosi | Self::I2cScl | Self::PwmOut
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentProps {
    pub value_str: String,
    pub secondary_param: Option<String>,
    pub diode_model: Option<DiodeModel>,
    pub bjt_model: Option<BjtPolarity>,
    pub source_waveform: Option<VoltageSourceWaveform>,
    pub esr_str: Option<String>,
    pub r_series_str: Option<String>,
    pub motor_params: Option<MotorParams>,
    pub mcu_config: Option<McuConfig>,
    pub current_probe_readout: Option<f64>,
    #[serde(default)]
    pub footprint_name: Option<String>,
    #[serde(default)]
    pub unified_id: Option<String>,
}

impl Default for ComponentProps {
    fn default() -> Self {
        Self {
            value_str: "1k".into(),
            secondary_param: None,
            diode_model: None,
            bjt_model: None,
            source_waveform: None,
            esr_str: None,
            r_series_str: None,
            motor_params: None,
            mcu_config: None,
            current_probe_readout: None,
            footprint_name: None,
            unified_id: None,
        }
    }
}

impl ComponentProps {
    pub fn default_for(kind: &ComponentKind) -> Self {
        match kind {
            ComponentKind::Resistor => Self {
                value_str: "10k".into(),
                ..Default::default()
            },
            ComponentKind::Capacitor => Self {
                value_str: "100n".into(),
                esr_str: Some("0.05".into()),
                ..Default::default()
            },
            ComponentKind::Inductor => Self {
                value_str: "10m".into(),
                r_series_str: Some("0.1".into()),
                ..Default::default()
            },
            ComponentKind::Diode => Self {
                value_str: "1N4148".into(),
                diode_model: Some(DiodeModel::Switching1N4148),
                ..Default::default()
            },
            ComponentKind::VoltageSource => Self {
                value_str: "5V".into(),
                source_waveform: Some(VoltageSourceWaveform::Dc {
                    voltage: "5.0".into(),
                }),
                ..Default::default()
            },
            ComponentKind::CurrentSource => Self {
                value_str: "10mA".into(),
                ..Default::default()
            },
            ComponentKind::CurrentProbe => Self {
                value_str: "IP1".into(),
                current_probe_readout: Some(0.0),
                ..Default::default()
            },
            ComponentKind::OpAmp => Self {
                value_str: "LM358".into(),
                ..Default::default()
            },
            ComponentKind::VoltageRegulator => Self {
                value_str: "LM7805".into(),
                ..Default::default()
            },
            ComponentKind::Bjt => Self {
                value_str: "2N2222".into(),
                bjt_model: Some(BjtPolarity::Npn2N2222),
                ..Default::default()
            },
            ComponentKind::Mosfet => Self {
                value_str: "2N7000".into(),
                ..Default::default()
            },
            ComponentKind::DcMotor => Self {
                value_str: "DCMOTOR".into(),
                motor_params: Some(MotorParams::default()),
                ..Default::default()
            },
            ComponentKind::Ground => Self {
                value_str: "0".into(),
                ..Default::default()
            },
            ComponentKind::Microcontroller => Self {
                value_str: "STM32F401RE".into(),
                mcu_config: Some(McuConfig::default()),
                ..Default::default()
            },
            ComponentKind::Custom(id) => Self {
                value_str: id.clone(),
                ..Default::default()
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum McuConfigTab {
    Pins,
    Clock,
    Peripherals,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McuConfig {
    pub family_name: String,
    pub part_number: String,
    pub pin_assignments: std::collections::HashMap<String, String>,
    pub pin_roles: std::collections::HashMap<usize, McuPinRole>,
    pub clock_source_is_hse: bool,
    pub pll_m: u32,
    pub pll_n: u32,
    pub pll_p: u32,
    pub ahb_prescaler: u32,
    pub apb1_prescaler: u32,
    pub apb2_prescaler: u32,
    pub usart_baud: u32,
    pub spi_freq_hz: u32,
    pub i2c_freq_hz: u32,
    pub pwm_freq_hz: u32,
    pub pwm_duty_pct: f32,
    pub active_tab: McuConfigTab,
    pub conflict_message: Option<String>,
}

impl Default for McuConfig {
    fn default() -> Self {
        let mut pin_roles = std::collections::HashMap::new();
        // Default default assignments: PA2 -> USART_TX, PA3 -> USART_RX, PA5 -> SPI_SCK, PA7 -> SPI_MOSI
        pin_roles.insert(2, McuPinRole::UsartTx);
        pin_roles.insert(3, McuPinRole::UsartRx);
        pin_roles.insert(5, McuPinRole::SpiSck);
        pin_roles.insert(7, McuPinRole::SpiMosi);

        Self {
            family_name: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            pin_assignments: std::collections::HashMap::new(),
            pin_roles,
            clock_source_is_hse: false, // Default HSI (16 MHz)
            pll_m: 16,
            pll_n: 336,
            pll_p: 4, // (16 MHz / 16) * 336 / 4 = 84 MHz
            ahb_prescaler: 1,
            apb1_prescaler: 2, // 84 / 2 = 42 MHz
            apb2_prescaler: 1, // 84 / 1 = 84 MHz
            usart_baud: 115_200,
            spi_freq_hz: 1_000_000,
            i2c_freq_hz: 100_000,
            pwm_freq_hz: 1_000,
            pwm_duty_pct: 50.0,
            active_tab: McuConfigTab::Pins,
            conflict_message: None,
        }
    }
}

impl McuConfig {
    pub fn sysclk_mhz(&self) -> f64 {
        let base_mhz = if self.clock_source_is_hse { 8.0 } else { 16.0 };
        if self.pll_m == 0 || self.pll_p == 0 {
            return base_mhz;
        }
        (base_mhz / self.pll_m as f64) * self.pll_n as f64 / self.pll_p as f64
    }

    pub fn hclk_mhz(&self) -> f64 {
        self.sysclk_mhz() / self.ahb_prescaler.max(1) as f64
    }

    pub fn pclk1_mhz(&self) -> f64 {
        self.hclk_mhz() / self.apb1_prescaler.max(1) as f64
    }

    pub fn pclk2_mhz(&self) -> f64 {
        self.hclk_mhz() / self.apb2_prescaler.max(1) as f64
    }
}

/// Extra motor parameters
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotorParams {
    pub r_armature: String,
    pub l_armature: String,
    pub k_emf: String,
    pub inertia: String,
    pub damping: String,
}

impl Default for MotorParams {
    fn default() -> Self {
        Self {
            r_armature: "2.5".into(),
            l_armature: "1.2m".into(),
            k_emf: "0.05".into(),
            inertia: "1e-5".into(),
            damping: "1e-4".into(),
        }
    }
}

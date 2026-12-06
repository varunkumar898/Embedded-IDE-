use crate::transport::DebugTransportPreference;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugInterface {
    Swd,
    Jtag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResetType {
    Software,
    HardwareNrst,
    CoreOnly,
    VectReset,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebugConfiguration {
    pub config_name: String,
    pub target_chip: String,
    pub probe_identifier: String,
    pub interface: DebugInterface,
    pub speed_khz: u32,
    pub reset_type: ResetType,
    pub connect_under_reset: bool,
    pub run_to_main: bool,
    pub enable_semihosting: bool,
    pub enable_rtt: bool,
    pub swo_clock_hz: u32,
    /// Which transport to use. `Auto` keeps STM32 on native ST-LINK and uses
    /// probe-rs for every chip it has a real target for.
    #[serde(default)]
    pub transport: DebugTransportPreference,
}

impl Default for DebugConfiguration {
    fn default() -> Self {
        Self {
            config_name: "Default Debug".into(),
            target_chip: "STM32F401RE".into(),
            probe_identifier: String::new(),
            interface: DebugInterface::Swd,
            speed_khz: 4000,
            reset_type: ResetType::Software,
            connect_under_reset: false,
            run_to_main: false,
            enable_semihosting: false,
            enable_rtt: true,
            swo_clock_hz: 2000000,
            transport: DebugTransportPreference::Auto,
        }
    }
}

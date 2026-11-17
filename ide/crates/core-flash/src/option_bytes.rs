use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RdpLevel {
    Level0, // Unprotected (Standard development)
    Level1, // Read protection active (Debug halted/disabled)
    Level2, // Permanent Chip Lock (Irreversible hardware fuse blown!)
}

impl RdpLevel {
    pub fn description(&self) -> &'static str {
        match self {
            Self::Level0 => "Level 0: No Protection (Full SWD/JTAG debug and read-back enabled)",
            Self::Level1 => "Level 1: Read Protection Enabled (Flash memory cannot be read by debugger)",
            Self::Level2 => "Level 2: Permanent Hardware Lock (Debug port permanently disabled, JTAG fuses blown)",
        }
    }

    pub fn is_destructive(&self) -> bool {
        matches!(self, Self::Level2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stm32OptionBytes {
    pub rdp_level: RdpLevel,
    pub wdg_sw: bool,       // Software vs Hardware Watchdog
    pub nrst_stop: bool,    // Reset generated upon entering Stop mode
    pub nrst_stdby: bool,   // Reset generated upon entering Standby mode
    pub bfb2: bool,         // Dual-bank boot selection
    pub write_protect_mask: u32,
}

impl Default for Stm32OptionBytes {
    fn default() -> Self {
        Self {
            rdp_level: RdpLevel::Level0,
            wdg_sw: true,
            nrst_stop: false,
            nrst_stdby: false,
            bfb2: false,
            write_protect_mask: 0xFFFFFFFF,
        }
    }
}

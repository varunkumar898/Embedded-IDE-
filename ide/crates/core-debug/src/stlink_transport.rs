//! The existing hand-rolled ST-LINK/SWD path, adapted to [`DebugTransport`].
//!
//! This is the STM32 regression baseline. It reads real registers over SWD but
//! does not implement hardware breakpoints (the protocol struct has no
//! breakpoint commands); the UI reports that honestly and points at probe-rs.

use crate::debug_config::ResetType;
use crate::multicore::CoreDescriptor;
use crate::stlink::StLinkProtocol;
use crate::transport::{DebugAttachRequest, DebugTransport, RegisterSnapshot, TransportKind};
use crate::{CoreRegister, DebugError, TargetExecutionState};
use std::collections::HashMap;
use std::time::Duration;

const REGISTER_ORDER: [&str; 17] = [
    "R0", "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "R10", "R11", "R12", "SP", "LR",
    "PC", "xPSR",
];

pub struct StLinkTransport {
    proto: StLinkProtocol<core_winusb::WinUsbDevice>,
    target_name: String,
    cores: Vec<CoreDescriptor>,
}

impl StLinkTransport {
    pub fn open(req: &DebugAttachRequest) -> Result<Self, DebugError> {
        let devices = core_winusb::enumerate_stlink_devices()
            .map_err(|e| DebugError::Connection(format!("enumerate ST-LINK: {e}")))?;

        let device = match req.probe_selector.as_deref() {
            Some(selector) => devices
                .iter()
                .find(|d| {
                    d.device_path
                        .to_ascii_lowercase()
                        .contains(&selector.to_ascii_lowercase())
                        || d.serial_number
                            .as_deref()
                            .map(|s| s.eq_ignore_ascii_case(selector))
                            .unwrap_or(false)
                })
                .ok_or_else(|| DebugError::NoProbe(format!("no ST-LINK matched '{selector}'")))?,
            None => devices.iter().find(|d| d.is_winusb_bound).ok_or_else(|| {
                DebugError::NoProbe(
                    "no WinUSB-bound ST-LINK found. Bind the probe in Driver Helper, or use \
                         probe-rs."
                        .into(),
                )
            })?,
        };

        if !device.is_winusb_bound {
            return Err(DebugError::NoProbe(format!(
                "ST-LINK at {} is not bound to WinUSB; fix it in Driver Helper",
                device.device_path
            )));
        }

        let winusb = core_winusb::WinUsbDevice::open(&device.device_path, device.model)
            .map_err(|e| DebugError::Connection(format!("open ST-LINK: {e}")))?;
        let mut proto = StLinkProtocol::new(winusb);
        proto
            .enter_swd()
            .map_err(|e| DebugError::Connection(format!("enter SWD: {e}")))?;

        Ok(Self {
            proto,
            target_name: req.chip.clone(),
            cores: vec![CoreDescriptor {
                core_id: 0,
                name: "Core 0".into(),
                architecture: "Cortex-M (SWD)".into(),
                clock_mhz: 0,
                is_primary: true,
            }],
        })
    }

    fn pc(&mut self) -> Result<u32, DebugError> {
        let registers = self
            .proto
            .read_core_registers()
            .map_err(|e| DebugError::Register(format!("read registers: {e}")))?;
        registers
            .get("PC")
            .copied()
            .ok_or_else(|| DebugError::Register("PC missing from ST-LINK register read".into()))
    }
}

impl DebugTransport for StLinkTransport {
    fn kind(&self) -> TransportKind {
        TransportKind::StLinkNative
    }

    fn target_name(&self) -> &str {
        &self.target_name
    }

    fn state(&mut self) -> Result<TargetExecutionState, DebugError> {
        match self
            .proto
            .get_status()
            .map_err(|e| DebugError::Connection(format!("status: {e}")))?
        {
            TargetExecutionState::Halted { .. } => {
                let pc = self.pc()?;
                Ok(TargetExecutionState::Halted {
                    pc,
                    reason: "halted via ST-LINK",
                })
            }
            other => Ok(other),
        }
    }

    fn halt(&mut self) -> Result<(), DebugError> {
        self.proto
            .halt()
            .map_err(|e| DebugError::Target(format!("halt: {e}")))
    }

    fn resume(&mut self) -> Result<(), DebugError> {
        self.proto
            .run()
            .map_err(|e| DebugError::Target(format!("resume: {e}")))
    }

    fn step_instruction(&mut self) -> Result<u32, DebugError> {
        self.proto
            .step()
            .map_err(|e| DebugError::Target(format!("step: {e}")))?;
        self.pc()
    }

    fn reset(&mut self, _reset: ResetType) -> Result<(), DebugError> {
        self.proto
            .reset()
            .map_err(|e| DebugError::Target(format!("reset: {e}")))?;
        std::thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    fn read_registers(&mut self) -> Result<RegisterSnapshot, DebugError> {
        let raw = self
            .proto
            .read_core_registers()
            .map_err(|e| DebugError::Register(format!("read registers: {e}")))?;

        let mut registers = HashMap::new();
        let mut order = Vec::new();
        for name in REGISTER_ORDER {
            if let Some(value) = raw.get(name) {
                order.push(name.to_string());
                registers.insert(
                    name.to_string(),
                    CoreRegister {
                        name: name.to_string(),
                        value: *value,
                        changed: false,
                    },
                );
            }
        }
        let pc = raw.get("PC").copied().unwrap_or(0);

        Ok(RegisterSnapshot {
            registers,
            order,
            pc,
        })
    }

    fn write_register(&mut self, _name: &str, _value: u32) -> Result<(), DebugError> {
        Err(DebugError::Unsupported(
            "register writes on the native ST-LINK transport; use probe-rs".into(),
        ))
    }

    fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, DebugError> {
        let len = u16::try_from(len).map_err(|_| DebugError::MemoryRead(address))?;
        self.proto
            .read_mem32(address, len)
            .map_err(|e| DebugError::Target(format!("read memory: {e}")))
    }

    fn write_memory(&mut self, address: u32, data: &[u8]) -> Result<(), DebugError> {
        self.proto
            .write_mem32(address, data)
            .map_err(|e| DebugError::Target(format!("write memory: {e}")))
    }

    fn set_breakpoint(&mut self, _address: u32) -> Result<u32, DebugError> {
        Err(DebugError::Unsupported(
            "hardware breakpoints on the native ST-LINK transport; select probe-rs".into(),
        ))
    }

    fn clear_breakpoint(&mut self, _id: u32) -> Result<(), DebugError> {
        Err(DebugError::Unsupported(
            "hardware breakpoints on the native ST-LINK transport; select probe-rs".into(),
        ))
    }

    fn list_breakpoints(&mut self) -> Result<Vec<(u32, u32)>, DebugError> {
        Ok(Vec::new())
    }

    fn cores(&self) -> &[CoreDescriptor] {
        &self.cores
    }

    fn select_core(&mut self, core: usize) -> Result<(), DebugError> {
        if core == 0 {
            Ok(())
        } else {
            Err(DebugError::Target("ST-LINK transport has one core".into()))
        }
    }

    fn detach(&mut self) -> Result<(), DebugError> {
        self.proto
            .exit_debug()
            .map_err(|e| DebugError::Connection(format!("exit debug: {e}")))
    }
}

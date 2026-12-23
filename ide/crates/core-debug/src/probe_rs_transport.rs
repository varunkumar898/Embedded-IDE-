//! probe-rs-backed [`DebugTransport`].
//!
//! probe-rs is linked in-process (Apache-2.0 / MIT). This module is the only
//! place that knows about probe-rs types; the Debug view above it is vendor
//! neutral.

use crate::debug_config::ResetType;
use crate::multicore::CoreDescriptor;
use crate::transport::{DebugAttachRequest, DebugTransport, RegisterSnapshot, TransportKind};
use crate::{CoreRegister, DebugError, TargetExecutionState};
use probe_rs::probe::list::Lister;
use probe_rs::probe::WireProtocol;
use probe_rs::{CoreStatus, Permissions, RegisterId, Session};
use std::collections::HashMap;
use std::time::Duration;

const HALT_TIMEOUT: Duration = Duration::from_secs(5);

pub struct ProbeRsTransport {
    session: Session,
    target_name: String,
    cores: Vec<CoreDescriptor>,
    selected_core: usize,
    breakpoints: Vec<(u32, u32)>,
    next_breakpoint_id: u32,
}

impl ProbeRsTransport {
    pub fn open(req: &DebugAttachRequest, target_name: &str) -> Result<Self, DebugError> {
        let lister = Lister::new();
        let probes = lister.list_all();
        if probes.is_empty() {
            return Err(DebugError::NoProbe(
                "probe-rs found no attached debug probes (ST-LINK, J-Link, CMSIS-DAP, FTDI, ...)."
                    .into(),
            ));
        }

        let info = match req.probe_selector.as_deref() {
            Some(selector) => probes
                .iter()
                .find(|p| probe_matches(p, selector))
                .ok_or_else(|| {
                    DebugError::NoProbe(format!(
                        "no probe matched '{selector}'. Visible: {}",
                        probes
                            .iter()
                            .map(|p| p.to_string())
                            .collect::<Vec<_>>()
                            .join("; ")
                    ))
                })?,
            None => &probes[0],
        };

        let mut probe = info
            .open()
            .map_err(|e| DebugError::Connection(format!("probe-rs open failed: {e}")))?;

        probe
            .select_protocol(match req.protocol {
                crate::DebugInterface::Swd => WireProtocol::Swd,
                crate::DebugInterface::Jtag => WireProtocol::Jtag,
            })
            .map_err(|e| DebugError::Protocol(format!("select protocol: {e}")))?;

        if req.speed_khz > 0 {
            probe
                .set_speed(req.speed_khz)
                .map_err(|e| DebugError::Protocol(format!("set speed: {e}")))?;
        }

        let permissions = Permissions::new();
        let session = if req.connect_under_reset {
            probe
                .attach_under_reset(target_name, permissions)
                .map_err(|e| DebugError::Connection(format!("attach under reset: {e}")))?
        } else {
            probe
                .attach(target_name, permissions)
                .map_err(|e| DebugError::Connection(format!("attach: {e}")))?
        };

        let cores: Vec<CoreDescriptor> = session
            .target()
            .cores
            .iter()
            .enumerate()
            .map(|(index, core)| CoreDescriptor {
                core_id: index,
                name: core.name.clone(),
                architecture: format!("{:?}", core.core_type),
                clock_mhz: 0,
                is_primary: index == 0,
            })
            .collect();

        Ok(Self {
            session,
            target_name: target_name.to_string(),
            cores,
            selected_core: 0,
            breakpoints: Vec::new(),
            next_breakpoint_id: 1,
        })
    }

    fn core(&mut self) -> Result<probe_rs::Core<'_>, DebugError> {
        self.session
            .core(self.selected_core)
            .map_err(|e| DebugError::Target(format!("select core: {e}")))
    }
}

impl DebugTransport for ProbeRsTransport {
    fn kind(&self) -> TransportKind {
        TransportKind::ProbeRs {
            target: self.target_name.clone(),
        }
    }

    fn target_name(&self) -> &str {
        &self.target_name
    }

    fn state(&mut self) -> Result<TargetExecutionState, DebugError> {
        let mut core = self.core()?;
        let status = core
            .status()
            .map_err(|e| DebugError::Target(format!("status: {e}")))?;
        match status {
            CoreStatus::Running => Ok(TargetExecutionState::Running),
            CoreStatus::Halted(_) => {
                let pc = read_pc(&mut core)?;
                Ok(TargetExecutionState::Halted {
                    pc,
                    reason: "halted",
                })
            }
            CoreStatus::LockedUp => {
                let pc = read_pc(&mut core).unwrap_or(0);
                Ok(TargetExecutionState::Halted {
                    pc,
                    reason: "core locked up",
                })
            }
            CoreStatus::Sleeping => {
                let pc = read_pc(&mut core).unwrap_or(0);
                Ok(TargetExecutionState::Halted {
                    pc,
                    reason: "core sleeping",
                })
            }
            CoreStatus::Unknown => Ok(TargetExecutionState::Connected),
        }
    }

    fn halt(&mut self) -> Result<(), DebugError> {
        let mut core = self.core()?;
        core.halt(HALT_TIMEOUT)
            .map_err(|e| DebugError::Target(format!("halt: {e}")))?;
        Ok(())
    }

    fn resume(&mut self) -> Result<(), DebugError> {
        let mut core = self.core()?;
        core.run()
            .map_err(|e| DebugError::Target(format!("resume: {e}")))?;
        Ok(())
    }

    fn step_instruction(&mut self) -> Result<u32, DebugError> {
        let mut core = self.core()?;
        let info = core
            .step()
            .map_err(|e| DebugError::Target(format!("step: {e}")))?;
        Ok(info.pc as u32)
    }

    fn reset(&mut self, _reset: ResetType) -> Result<(), DebugError> {
        let mut core = self.core()?;
        core.reset_and_halt(HALT_TIMEOUT)
            .map_err(|e| DebugError::Target(format!("reset: {e}")))?;
        Ok(())
    }

    fn read_registers(&mut self) -> Result<RegisterSnapshot, DebugError> {
        let mut core = self.core()?;
        let descriptors: Vec<(String, RegisterId)> = core
            .registers()
            .core_registers()
            .map(|register| (register.name().to_string(), register.id()))
            .collect();

        let mut registers = HashMap::new();
        let mut order = Vec::new();
        let mut failures = 0usize;

        for (name, id) in descriptors {
            match core.read_core_reg::<u32>(id) {
                Ok(value) => {
                    order.push(name.clone());
                    registers.insert(
                        name.clone(),
                        CoreRegister {
                            name,
                            value,
                            changed: false,
                        },
                    );
                }
                Err(_) => failures += 1,
            }
        }

        if registers.is_empty() {
            return Err(DebugError::Register(format!(
                "all {failures} register reads failed"
            )));
        }

        let pc = read_pc(&mut core)?;
        Ok(RegisterSnapshot {
            registers,
            order,
            pc,
        })
    }

    fn write_register(&mut self, name: &str, value: u32) -> Result<(), DebugError> {
        let mut core = self.core()?;
        let id = core
            .registers()
            .all_registers()
            .find(|register| register.name().eq_ignore_ascii_case(name))
            .map(|register| register.id())
            .ok_or_else(|| DebugError::Register(format!("unknown register '{name}'")))?;
        core.write_core_reg::<u32>(id, value)
            .map_err(|e| DebugError::Register(format!("write {name}: {e}")))
    }

    fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, DebugError> {
        let mut core = self.core()?;
        let mut buffer = vec![0u8; len];
        core.inner_mut()
            .read(address as u64, &mut buffer)
            .map_err(|e| DebugError::Target(format!("read memory at 0x{address:08X}: {e}")))?;
        Ok(buffer)
    }

    fn write_memory(&mut self, address: u32, data: &[u8]) -> Result<(), DebugError> {
        let mut core = self.core()?;
        core.inner_mut()
            .write(address as u64, data)
            .map_err(|e| DebugError::Target(format!("write memory at 0x{address:08X}: {e}")))
    }

    fn set_breakpoint(&mut self, address: u32) -> Result<u32, DebugError> {
        if let Some((id, _)) = self.breakpoints.iter().find(|(_, a)| *a == address) {
            return Ok(*id);
        }
        {
            let mut core = self.core()?;
            core.set_hw_breakpoint(address as u64)
                .map_err(|e| DebugError::Target(format!("set breakpoint 0x{address:08X}: {e}")))?;
        }

        let id = self.next_breakpoint_id;
        self.next_breakpoint_id += 1;
        self.breakpoints.push((id, address));
        Ok(id)
    }

    fn clear_breakpoint(&mut self, id: u32) -> Result<(), DebugError> {
        let Some(address) = self
            .breakpoints
            .iter()
            .find(|(bp_id, _)| *bp_id == id)
            .map(|(_, address)| *address)
        else {
            return Ok(());
        };
        {
            let mut core = self.core()?;
            core.clear_hw_breakpoint(address as u64).map_err(|e| {
                DebugError::Target(format!("clear breakpoint 0x{address:08X}: {e}"))
            })?;
        }
        self.breakpoints.retain(|(bp_id, _)| *bp_id != id);
        Ok(())
    }

    fn list_breakpoints(&mut self) -> Result<Vec<(u32, u32)>, DebugError> {
        Ok(self.breakpoints.clone())
    }

    fn cores(&self) -> &[CoreDescriptor] {
        &self.cores
    }

    fn select_core(&mut self, core: usize) -> Result<(), DebugError> {
        if core >= self.cores.len() {
            return Err(DebugError::Target(format!(
                "core index {core} out of range ({} cores)",
                self.cores.len()
            )));
        }
        self.selected_core = core;
        Ok(())
    }

    fn detach(&mut self) -> Result<(), DebugError> {
        // probe-rs releases the probe when `Session` is dropped. Dropping the
        // owning `DebugSession` is the detach; there is no explicit call.
        Ok(())
    }
}

fn read_pc(core: &mut probe_rs::Core<'_>) -> Result<u32, DebugError> {
    let pc = core
        .registers()
        .pc()
        .ok_or_else(|| DebugError::Register("target has no PC register".into()))?
        .id();
    core.read_core_reg::<u32>(pc)
        .map_err(|e| DebugError::Register(format!("read PC: {e}")))
}

fn probe_matches(info: &probe_rs::probe::DebugProbeInfo, selector: &str) -> bool {
    let selector_lower = selector.to_ascii_lowercase();
    info.identifier
        .to_ascii_lowercase()
        .contains(&selector_lower)
        || info
            .serial_number
            .as_deref()
            .map(|serial| serial.eq_ignore_ascii_case(selector))
            .unwrap_or(false)
        || format!("{:04x}:{:04x}", info.vendor_id, info.product_id) == selector_lower
}

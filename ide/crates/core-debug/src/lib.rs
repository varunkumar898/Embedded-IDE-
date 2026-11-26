//! `core-debug`: Debug session lifecycle, probe backends, breakpoints, Fault Analyzer, SVD peripheral views, multi-core, and RTOS awareness.

pub mod debug_config;
pub mod fault_analyzer;
pub mod multicore;
pub mod rtos;
pub mod stlink;
pub mod svd_view;

pub use debug_config::{DebugConfiguration, DebugInterface, ResetType};
pub use fault_analyzer::{FaultAnalyzer, FaultDiagnosis, StackedFrame};
pub use multicore::{CoreDescriptor, MultiCoreManager};
pub use rtos::{RtosInspector, RtosKind, RtosTask, TaskState};
pub use stlink::{ProbeTransport, StLinkProtocol, StLinkVersion};
pub use svd_view::{LiveExpression, SvdField, SvdPeripheral, SvdRegister, SvdTreeGenerator};

use core_transport::ProbeDescriptor;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DebugError {
    #[error("Probe connection failed: {0}")]
    Connection(String),
    #[error("Target is not halted")]
    NotHalted,
    #[error("Target memory read failed at 0x{0:08X}")]
    MemoryRead(u32),
    #[error("Target memory write failed at 0x{0:08X}")]
    MemoryWrite(u32),
    #[error("Register read error: {0}")]
    Register(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetExecutionState {
    Disconnected,
    Connected,
    Running,
    Halted { pc: u32, reason: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreRegister {
    pub name: String,
    pub value: u32,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breakpoint {
    pub id: u32,
    pub address: u32,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub enabled: bool,
    pub hit_count: u64,
}

pub trait DebugBackend: Send + Sync {
    fn attach(&mut self, probe: &ProbeDescriptor) -> Result<(), DebugError>;
    fn detach(&mut self) -> Result<(), DebugError>;
    fn state(&self) -> TargetExecutionState;
    fn halt(&mut self) -> Result<(), DebugError>;
    fn resume(&mut self) -> Result<(), DebugError>;
    fn step_instruction(&mut self) -> Result<u32, DebugError>;
    fn read_registers(&self) -> Result<HashMap<String, CoreRegister>, DebugError>;
    fn set_breakpoint(&mut self, address: u32) -> Result<u32, DebugError>;
    fn clear_breakpoint(&mut self, id: u32) -> Result<(), DebugError>;
    fn read_memory(&self, address: u32, length: usize) -> Result<Vec<u8>, DebugError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_transport::ProbeType;

    /// Simulated in-memory debug backend strictly for unit tests and CI
    pub struct MockDebugBackend {
        state: TargetExecutionState,
        registers: HashMap<String, CoreRegister>,
        breakpoints: HashMap<u32, Breakpoint>,
        next_bp_id: u32,
        pc: u32,
    }

    impl Default for MockDebugBackend {
        fn default() -> Self {
            let mut registers = HashMap::new();
            let reg_names = [
                "R0", "R1", "R2", "R3", "R4", "R5", "R6", "R7", "R8", "R9", "R10", "R11", "R12",
                "SP", "LR", "PC", "xPSR", "S0", "S1", "FPSCR",
            ];
            for name in reg_names {
                registers.insert(
                    name.to_string(),
                    CoreRegister {
                        name: name.to_string(),
                        value: 0,
                        changed: false,
                    },
                );
            }

            Self {
                state: TargetExecutionState::Disconnected,
                registers,
                breakpoints: HashMap::new(),
                next_bp_id: 1,
                pc: 0x08000100,
            }
        }
    }

    impl DebugBackend for MockDebugBackend {
        fn attach(&mut self, _probe: &ProbeDescriptor) -> Result<(), DebugError> {
            self.state = TargetExecutionState::Halted {
                pc: self.pc,
                reason: "Initial connect halt",
            };
            self.registers.get_mut("PC").unwrap().value = self.pc;
            self.registers.get_mut("SP").unwrap().value = 0x20010000;
            self.registers.get_mut("LR").unwrap().value = 0xFFFFFFFF;
            Ok(())
        }

        fn detach(&mut self) -> Result<(), DebugError> {
            self.state = TargetExecutionState::Disconnected;
            Ok(())
        }

        fn state(&self) -> TargetExecutionState {
            self.state
        }

        fn halt(&mut self) -> Result<(), DebugError> {
            self.state = TargetExecutionState::Halted {
                pc: self.pc,
                reason: "User requested halt",
            };
            Ok(())
        }

        fn resume(&mut self) -> Result<(), DebugError> {
            self.state = TargetExecutionState::Running;
            Ok(())
        }

        fn step_instruction(&mut self) -> Result<u32, DebugError> {
            self.pc = self.pc.wrapping_add(2); // Thumb 16-bit instruction step
            self.registers.get_mut("PC").unwrap().value = self.pc;
            self.registers.get_mut("PC").unwrap().changed = true;
            self.state = TargetExecutionState::Halted {
                pc: self.pc,
                reason: "Single step",
            };
            Ok(self.pc)
        }

        fn read_registers(&self) -> Result<HashMap<String, CoreRegister>, DebugError> {
            Ok(self.registers.clone())
        }

        fn set_breakpoint(&mut self, address: u32) -> Result<u32, DebugError> {
            let id = self.next_bp_id;
            self.next_bp_id += 1;
            self.breakpoints.insert(
                id,
                Breakpoint {
                    id,
                    address,
                    file: None,
                    line: None,
                    enabled: true,
                    hit_count: 0,
                },
            );
            Ok(id)
        }

        fn clear_breakpoint(&mut self, id: u32) -> Result<(), DebugError> {
            self.breakpoints.remove(&id);
            Ok(())
        }

        fn read_memory(&self, _address: u32, length: usize) -> Result<Vec<u8>, DebugError> {
            Ok(vec![0xAA; length])
        }
    }

    #[test]
    fn test_mock_debug_session_lifecycle() {
        let mut backend = MockDebugBackend::default();
        assert_eq!(backend.state(), TargetExecutionState::Disconnected);

        let probe = ProbeDescriptor {
            probe_type: ProbeType::Mock,
            identifier: "mock".into(),
            serial_number: None,
            description: "Mock probe".into(),
            requires_driver_fix: false,
        };

        backend.attach(&probe).expect("attach");
        match backend.state() {
            TargetExecutionState::Halted { pc, .. } => assert_eq!(pc, 0x08000100),
            _ => panic!("Expected halted state"),
        }

        let new_pc = backend.step_instruction().expect("step");
        assert_eq!(new_pc, 0x08000102);

        backend.resume().expect("resume");
        assert_eq!(backend.state(), TargetExecutionState::Running);

        backend.halt().expect("halt");
        match backend.state() {
            TargetExecutionState::Halted { pc, .. } => assert_eq!(pc, 0x08000102),
            _ => panic!("Expected halted state"),
        }
    }
}

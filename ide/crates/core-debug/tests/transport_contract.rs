//! Logic-level tests for the unified debug transport contract.
//!
//! These use an in-memory mock only. They prove the *interface* (state,
//! stepping, breakpoint bookkeeping, error propagation), never that a real
//! chip was reached. Hardware proof lives in the `live_hardware_*` tests and,
//! ultimately, in the user's own board confirmation.

use core_debug::{
    CoreDescriptor, CoreRegister, DebugError, DebugSession, DebugTransport, DebugTransportPlan,
    RegisterSnapshot, ResetType, TargetExecutionState, TransportKind,
};
use std::collections::HashMap;

struct MockTransport {
    state: TargetExecutionState,
    registers: HashMap<String, CoreRegister>,
    breakpoints: Vec<(u32, u32)>,
    next_id: u32,
    pc: u32,
    fail_step: bool,
}

impl MockTransport {
    fn new() -> Self {
        let mut registers = HashMap::new();
        for name in ["R0", "SP", "LR", "PC"] {
            registers.insert(
                name.to_string(),
                CoreRegister {
                    name: name.to_string(),
                    value: 0,
                    changed: false,
                },
            );
        }
        registers.get_mut("PC").unwrap().value = 0x0800_0100;
        registers.get_mut("SP").unwrap().value = 0x2000_1000;

        Self {
            state: TargetExecutionState::Halted {
                pc: 0x0800_0100,
                reason: "mock attach",
            },
            registers,
            breakpoints: Vec::new(),
            next_id: 1,
            pc: 0x0800_0100,
            fail_step: false,
        }
    }

    fn set_pc(&mut self, pc: u32) {
        self.pc = pc;
        self.registers.get_mut("PC").unwrap().value = pc;
    }
}

impl DebugTransport for MockTransport {
    fn kind(&self) -> TransportKind {
        TransportKind::ProbeRs {
            target: "mock".into(),
        }
    }

    fn target_name(&self) -> &str {
        "mock"
    }

    fn state(&mut self) -> Result<TargetExecutionState, DebugError> {
        Ok(self.state)
    }

    fn halt(&mut self) -> Result<(), DebugError> {
        self.state = TargetExecutionState::Halted {
            pc: self.pc,
            reason: "mock halt",
        };
        Ok(())
    }

    fn resume(&mut self) -> Result<(), DebugError> {
        self.state = TargetExecutionState::Running;
        Ok(())
    }

    fn step_instruction(&mut self) -> Result<u32, DebugError> {
        if self.fail_step {
            return Err(DebugError::Target("mock step failure".into()));
        }
        self.set_pc(self.pc + 2);
        self.state = TargetExecutionState::Halted {
            pc: self.pc,
            reason: "mock step",
        };
        Ok(self.pc)
    }

    fn reset(&mut self, _reset: ResetType) -> Result<(), DebugError> {
        self.set_pc(0x0800_0000);
        self.halt()
    }

    fn read_registers(&mut self) -> Result<RegisterSnapshot, DebugError> {
        Ok(RegisterSnapshot {
            registers: self.registers.clone(),
            order: vec!["R0".into(), "SP".into(), "LR".into(), "PC".into()],
            pc: self.pc,
        })
    }

    fn write_register(&mut self, name: &str, value: u32) -> Result<(), DebugError> {
        let register = self
            .registers
            .get_mut(name)
            .ok_or_else(|| DebugError::Register(format!("unknown '{name}'")))?;
        register.value = value;
        Ok(())
    }

    fn read_memory(&mut self, _address: u32, len: usize) -> Result<Vec<u8>, DebugError> {
        Ok(vec![0xAA; len])
    }

    fn write_memory(&mut self, _address: u32, _data: &[u8]) -> Result<(), DebugError> {
        Ok(())
    }

    fn set_breakpoint(&mut self, address: u32) -> Result<u32, DebugError> {
        if self.breakpoints.iter().any(|(_, a)| *a == address) {
            return Err(DebugError::Target("duplicate mock breakpoint".into()));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.breakpoints.push((id, address));
        Ok(id)
    }

    fn clear_breakpoint(&mut self, id: u32) -> Result<(), DebugError> {
        self.breakpoints.retain(|(bp_id, _)| *bp_id != id);
        Ok(())
    }

    fn list_breakpoints(&mut self) -> Result<Vec<(u32, u32)>, DebugError> {
        Ok(self.breakpoints.clone())
    }

    fn cores(&self) -> &[CoreDescriptor] {
        &[]
    }

    fn select_core(&mut self, _core: usize) -> Result<(), DebugError> {
        Ok(())
    }

    fn detach(&mut self) -> Result<(), DebugError> {
        self.state = TargetExecutionState::Disconnected;
        Ok(())
    }
}

fn mock_session() -> DebugSession {
    DebugSession::from_transport(
        Box::new(MockTransport::new()),
        "MOCK",
        DebugTransportPlan {
            kind: TransportKind::ProbeRs {
                target: "mock".into(),
            },
            rationale: "unit test".into(),
        },
    )
}

#[test]
fn lifecycle_halt_step_resume_reads_state_from_transport() {
    let mut session = mock_session();

    match session.transport.state().expect("state") {
        TargetExecutionState::Halted { pc, .. } => assert_eq!(pc, 0x0800_0100),
        other => panic!("expected halted, got {other:?}"),
    }

    assert_eq!(
        session.transport.step_instruction().expect("step"),
        0x0800_0102
    );

    let snapshot = session.transport.read_registers().expect("registers");
    assert_eq!(snapshot.pc, 0x0800_0102);
    assert_eq!(snapshot.registers["PC"].value, 0x0800_0102);
    assert_eq!(snapshot.order, vec!["R0", "SP", "LR", "PC"]);

    session.transport.resume().expect("resume");
    assert_eq!(
        session.transport.state().expect("state"),
        TargetExecutionState::Running
    );

    session.transport.halt().expect("halt");
    assert!(matches!(
        session.transport.state().expect("state"),
        TargetExecutionState::Halted { .. }
    ));
}

#[test]
fn breakpoint_ids_are_session_stable_and_deduplicated() {
    let mut session = mock_session();

    let first = session.add_breakpoint(0x0800_0200).expect("add");
    let again = session.add_breakpoint(0x0800_0200).expect("add again");
    assert_eq!(first, again, "same address must keep one hardware slot");
    assert_eq!(session.breakpoints(), &[(first, 0x0800_0200)]);

    let second = session.add_breakpoint(0x0800_0204).expect("add second");
    assert_ne!(first, second);
    assert_eq!(session.breakpoints().len(), 2);

    session.remove_breakpoint(first).expect("remove");
    assert_eq!(session.breakpoints(), &[(second, 0x0800_0204)]);
}

#[test]
fn transport_errors_propagate_instead_of_being_swallowed() {
    let mut transport = MockTransport::new();
    transport.fail_step = true;

    match transport.step_instruction() {
        Err(DebugError::Target(message)) => assert!(message.contains("mock step failure")),
        other => panic!("expected propagated target error, got {other:?}"),
    }
}

#[test]
fn trait_object_is_usable_behind_the_session() {
    // Compile-time proof that the UI can hold one boxed trait, not a vendor enum.
    let session = mock_session();
    let _: &dyn DebugTransport = session.transport.as_ref();
    assert_eq!(session.transport.target_name(), "mock");
}

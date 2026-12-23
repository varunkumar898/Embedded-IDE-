//! Live hardware proof for the probe-rs transport on the Nucleo-F030R8.
//!
//! This test is intentionally hardware-gated: when no probe is attached (or no
//! firmware is present) it prints a clear skip reason and returns. It never
//! simulates success. Run it with the Nucleo's on-board ST-LINK connected and a
//! built image flashed:
//!
//! ```text
//! cargo test -p core-debug --test live_hardware_probe_rs_stm32f030 -- --nocapture
//! ```

use core_debug::{
    DebugAttachRequest, DebugInterface, DebugSession, DebugTransportPreference, ResetType,
    TargetExecutionState,
};

#[test]
fn live_probe_rs_stm32f030_halt_registers_breakpoints_step() {
    println!("\n=== probe-rs live check: STM32F030R8 (Nucleo-F030R8) ===");

    let request = DebugAttachRequest {
        chip: "STM32F030R8".into(),
        family: "STM32F0".into(),
        probe_selector: None,
        protocol: DebugInterface::Swd,
        speed_khz: 1_000,
        connect_under_reset: false,
        reset_type: ResetType::Software,
        preference: DebugTransportPreference::ProbeRs,
    };

    let mut session = match DebugSession::start(&request) {
        Ok(session) => session,
        Err(e) => {
            println!("[SKIP] No usable probe-rs transport: {e}");
            println!("       Connect the Nucleo-F030R8 on-board ST-LINK to run this check.");
            return;
        }
    };

    println!("[OK] Attached via {}", session.plan.kind.label());
    session.transport.halt().expect("halt");
    assert!(matches!(
        session.transport.state().expect("state"),
        TargetExecutionState::Halted { .. }
    ));

    let registers = session.transport.read_registers().expect("registers");
    let pc = registers.pc;
    let sp = registers.registers.get("SP").map(|r| r.value).unwrap_or(0);
    println!(
        "[OK] PC=0x{pc:08X} SP=0x{sp:08X} ({} registers)",
        registers.order.len()
    );

    if !(0x0800_0000..0x0801_0000).contains(&pc) {
        println!(
            "[SKIP] PC 0x{pc:08X} is outside STM32F030 flash; flash a build before running this check."
        );
        return;
    }

    let breakpoint_pc = pc & !1;
    let id = session
        .transport
        .set_breakpoint(breakpoint_pc)
        .expect("set hardware breakpoint");
    let listed = session
        .transport
        .list_breakpoints()
        .expect("list breakpoints");
    assert!(
        listed.iter().any(|(_, address)| *address == breakpoint_pc),
        "hardware breakpoint 0x{breakpoint_pc:08X} missing from transport list: {listed:?}"
    );
    session
        .transport
        .clear_breakpoint(id)
        .expect("clear hardware breakpoint");
    assert!(
        session
            .transport
            .list_breakpoints()
            .expect("list breakpoints")
            .is_empty(),
        "breakpoint list must be empty after clearing"
    );
    println!("[OK] Hardware breakpoint set/cleared at 0x{breakpoint_pc:08X}");

    let stepped = session.transport.step_instruction().expect("single-step");
    assert_ne!(
        stepped, pc,
        "single-step must advance the PC (was 0x{pc:08X}, now 0x{stepped:08X})"
    );
    println!("[OK] Single-step advanced PC to 0x{stepped:08X}");

    session.transport.resume().expect("resume");
    session.transport.halt().expect("halt after resume");
    assert!(matches!(
        session.transport.state().expect("state"),
        TargetExecutionState::Halted { .. }
    ));
    println!("[OK] Resume + halt verified");

    session.transport.detach().expect("detach");
    println!("=== probe-rs live check passed on real silicon ===\n");
}

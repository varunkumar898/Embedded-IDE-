use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackedFrame {
    pub r0: u32,
    pub r1: u32,
    pub r2: u32,
    pub r3: u32,
    pub r12: u32,
    pub lr: u32,
    pub pc: u32,
    pub xpsr: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaultDiagnosis {
    pub fault_type: String, // "HardFault", "BusFault", "UsageFault", "MemManage"
    pub cause_summary: String,
    pub faulting_instruction_pc: u32,
    pub accessed_fault_address: Option<u32>,
    pub details: Vec<String>,
    pub stacked_frame: Option<StackedFrame>,
}

pub struct FaultAnalyzer;

impl FaultAnalyzer {
    /// Decodes ARM Cortex-M CFSR, HFSR, MMFAR, and BFAR registers
    pub fn decode(
        cfsr: u32,
        hfsr: u32,
        mmfar: u32,
        bfar: u32,
        stacked: Option<StackedFrame>,
    ) -> FaultDiagnosis {
        let mut details = Vec::new();
        let mut fault_type = "HardFault".to_string();
        let mut accessed_address = None;
        let mut main_cause = "Unknown HardFault cause".to_string();

        let mmfsr = (cfsr & 0xFF) as u8;
        let bfsr = ((cfsr >> 8) & 0xFF) as u8;
        let ufsr = ((cfsr >> 16) & 0xFFFF) as u16;

        // 1. MemManage Faults (MMFSR)
        if mmfsr != 0 {
            fault_type = "MemManage Fault (MPU/Memory Violation)".into();
            if mmfsr & (1 << 0) != 0 {
                details.push(
                    "IACCVIOL: Instruction access violation (execute from non-executable memory)"
                        .into(),
                );
            }
            if mmfsr & (1 << 1) != 0 {
                details.push("DACCVIOL: Data access violation".into());
            }
            if mmfsr & (1 << 7) != 0 {
                // MMARVALID
                accessed_address = Some(mmfar);
                details.push(format!(
                    "MMARVALID: Fault occurred on memory access at 0x{:08X}",
                    mmfar
                ));
                if mmfar < 0x1000 {
                    main_cause = "Null Pointer Dereference".into();
                } else {
                    main_cause = format!("Memory access violation at 0x{:08X}", mmfar);
                }
            }
        }

        // 2. BusFaults (BFSR)
        if bfsr != 0 {
            fault_type = "BusFault (Hardware Bus/Peripheral Error)".into();
            if bfsr & (1 << 0) != 0 {
                details.push("IBUSERR: Instruction bus error on fetch".into());
            }
            if bfsr & (1 << 1) != 0 {
                details.push(
                    "PRECISERR: Precise data bus error (exact instruction identified)".into(),
                );
            }
            if bfsr & (1 << 2) != 0 {
                details.push("IMPRECISERR: Imprecise data bus error".into());
            }
            if bfsr & (1 << 7) != 0 {
                // BFARVALID
                accessed_address = Some(bfar);
                details.push(format!(
                    "BFARVALID: Bus error on read/write to address 0x{:08X}",
                    bfar
                ));
                main_cause = format!("Invalid bus access to peripheral/memory at 0x{:08X}", bfar);
            }
        }

        // 3. UsageFaults (UFSR)
        if ufsr != 0 {
            fault_type = "UsageFault (Software Execution Error)".into();
            if ufsr & (1 << 0) != 0 {
                details.push(
                    "UNDEFINSTR: Undefined instruction executed (corrupted opcode or missing FPU)"
                        .into(),
                );
                main_cause = "Undefined instruction opcode executed".into();
            }
            if ufsr & (1 << 1) != 0 {
                details.push("INVSTATE: Invalid execution state (attempt to execute ARM state instead of Thumb)".into());
                main_cause =
                    "Attempt to execute ARM mode instruction on Cortex-M (Thumb only)".into();
            }
            if ufsr & (1 << 9) != 0 {
                details.push("DIVBYZERO: Integer divide by zero executed".into());
                main_cause = "Divide by zero exception".into();
            }
            if ufsr & (1 << 8) != 0 {
                details.push("UNALIGNED: Unaligned memory access error".into());
                main_cause = "Unaligned memory access".into();
            }
        }

        // 4. HardFault Status (HFSR)
        if hfsr & (1 << 30) != 0 {
            details.push(
                "FORCED: Configurable fault escalated to HardFault (handler disabled)".into(),
            );
        }
        if hfsr & (1 << 1) != 0 {
            details.push("VECTTBL: Vector table bus fault during exception entry".into());
            main_cause = "Vector table lookup bus error (bad vector table offset)".into();
        }

        let faulting_pc = stacked.as_ref().map_or(0x08000000, |s| s.pc);

        FaultDiagnosis {
            fault_type,
            cause_summary: main_cause,
            faulting_instruction_pc: faulting_pc,
            accessed_fault_address: accessed_address,
            details,
            stacked_frame: stacked,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_null_pointer_deref() {
        let cfsr = 0x00000082; // DACCVIOL | MMARVALID
        let hfsr = 0x40000000; // FORCED
        let mmfar = 0x00000004; // accessed 0x4
        let bfar = 0;

        let frame = StackedFrame {
            r0: 0,
            r1: 1,
            r2: 2,
            r3: 3,
            r12: 0,
            lr: 0x08000101,
            pc: 0x08000184,
            xpsr: 0x61000000,
        };

        let diag = FaultAnalyzer::decode(cfsr, hfsr, mmfar, bfar, Some(frame));
        assert!(diag.cause_summary.contains("Null Pointer"));
        assert_eq!(diag.faulting_instruction_pc, 0x08000184);
        assert_eq!(diag.accessed_fault_address, Some(0x00000004));
    }
}

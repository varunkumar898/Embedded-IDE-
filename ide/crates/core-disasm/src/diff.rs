use crate::DisassembledInstruction;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffKind {
    Unchanged,
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub debug_inst: Option<DisassembledInstruction>,
    pub release_inst: Option<DisassembledInstruction>,
    pub kind: DiffKind,
    pub explanation: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuildDiffSummary {
    pub debug_total_bytes: usize,
    pub release_total_bytes: usize,
    pub debug_instruction_count: usize,
    pub release_instruction_count: usize,
    pub debug_total_cycles: u32,
    pub release_total_cycles: u32,
    pub size_reduction_percent: f32,
    pub entries: Vec<DiffEntry>,
}

pub struct AsmDiffEngine;

impl AsmDiffEngine {
    /// Generates comparison between Debug (-O0) and Release (-O3) builds for STM32 Blink
    pub fn generate_stm32_blink_diff() -> BuildDiffSummary {
        // Debug (-O0): Stack frame setup, memory reads/writes for loop counter
        let debug_instructions = vec![
            DisassembledInstruction {
                address: 0x08000100,
                bytes: vec![0x80, 0xB5],
                mnemonic: "push".into(),
                operands: "{r7, lr}".into(),
                branch_target: None,
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000102,
                bytes: vec![0x00, 0xAF],
                mnemonic: "add".into(),
                operands: "r7, sp, #0".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000104,
                bytes: vec![0x02, 0xB0],
                mnemonic: "sub".into(),
                operands: "sp, #8".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000106,
                bytes: vec![0x00, 0x23],
                mnemonic: "movs".into(),
                operands: "r3, #0".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000108,
                bytes: vec![0x7B, 0x60],
                mnemonic: "str".into(),
                operands: "r3, [r7, #4] ; spill ticks to stack".into(),
                branch_target: None,
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x0800010A,
                bytes: vec![0x7B, 0x68],
                mnemonic: "ldr".into(),
                operands: "r3, [r7, #4] ; reload ticks from stack".into(),
                branch_target: None,
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x0800010C,
                bytes: vec![0x01, 0x33],
                mnemonic: "adds".into(),
                operands: "r3, #1".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x0800010E,
                bytes: vec![0x7B, 0x60],
                mnemonic: "str".into(),
                operands: "r3, [r7, #4]".into(),
                branch_target: None,
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000110,
                bytes: vec![0x00, 0xBF],
                mnemonic: "nop".into(),
                operands: "".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000112,
                bytes: vec![0xF8, 0xE7],
                mnemonic: "b".into(),
                operands: "0x0800010A ; loop".into(),
                branch_target: Some(0x0800010A),
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
        ];

        // Release (-O3): Register pinned in r0, zero stack usage, loop body collapsed
        let release_instructions = [
            DisassembledInstruction {
                address: 0x08000100,
                bytes: vec![0x00, 0x20],
                mnemonic: "movs".into(),
                operands: "r0, #0".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000102,
                bytes: vec![0x01, 0x30],
                mnemonic: "adds".into(),
                operands: "r0, #1".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000104,
                bytes: vec![0x00, 0xBF],
                mnemonic: "nop".into(),
                operands: "".into(),
                branch_target: None,
                cycle_estimate: Some(1),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
            DisassembledInstruction {
                address: 0x08000106,
                bytes: vec![0xFC, 0xE7],
                mnemonic: "b".into(),
                operands: "0x08000102 ; loop".into(),
                branch_target: Some(0x08000102),
                cycle_estimate: Some(2),
                isa_mode: crate::IsaMode::Thumb,
                symbol_name: Some("main".into()),
            },
        ];

        let debug_bytes: usize = debug_instructions.iter().map(|i| i.bytes.len()).sum();
        let release_bytes: usize = release_instructions.iter().map(|i| i.bytes.len()).sum();

        let debug_cycles: u32 = debug_instructions
            .iter()
            .map(|i| i.cycle_estimate.unwrap_or(1) as u32)
            .sum();
        let release_cycles: u32 = release_instructions
            .iter()
            .map(|i| i.cycle_estimate.unwrap_or(1) as u32)
            .sum();

        let size_reduction = if debug_bytes > 0 {
            ((debug_bytes as f32 - release_bytes as f32) / debug_bytes as f32) * 100.0_f32
        } else {
            0.0_f32
        };

        let entries = vec![
            DiffEntry {
                debug_inst: Some(debug_instructions[0].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Stack frame prologue omitted in -O3 (leaf function optimization)"
                    .into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[1].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Frame pointer r7 setup eliminated".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[2].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Stack allocation sub sp, #8 eliminated".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[3].clone()),
                release_inst: Some(release_instructions[0].clone()),
                kind: DiffKind::Modified,
                explanation: "Variable ticks pinned directly into CPU register r0 instead of r3"
                    .into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[4].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Stack spill str r3, [r7, #4] eliminated".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[5].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Stack reload ldr r3, [r7, #4] eliminated".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[6].clone()),
                release_inst: Some(release_instructions[1].clone()),
                kind: DiffKind::Modified,
                explanation: "In-register addition adds r0, #1".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[7].clone()),
                release_inst: None,
                kind: DiffKind::Removed,
                explanation: "Redundant stack store removed".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[8].clone()),
                release_inst: Some(release_instructions[2].clone()),
                kind: DiffKind::Unchanged,
                explanation: "Inline assembly nop preserved".into(),
            },
            DiffEntry {
                debug_inst: Some(debug_instructions[9].clone()),
                release_inst: Some(release_instructions[3].clone()),
                kind: DiffKind::Modified,
                explanation:
                    "Tight loop branch tightened to 3-instruction body (5 cycles vs 15 cycles)"
                        .into(),
            },
        ];

        BuildDiffSummary {
            debug_total_bytes: debug_bytes,
            release_total_bytes: release_bytes,
            debug_instruction_count: debug_instructions.len(),
            release_instruction_count: release_instructions.len(),
            debug_total_cycles: debug_cycles,
            release_total_cycles: release_cycles,
            size_reduction_percent: size_reduction,
            entries,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asm_diff_summary() {
        let diff = AsmDiffEngine::generate_stm32_blink_diff();
        assert_eq!(diff.debug_instruction_count, 10);
        assert_eq!(diff.release_instruction_count, 4);
        assert!(diff.size_reduction_percent > 50.0);
        assert_eq!(diff.entries.len(), 10);
    }
}

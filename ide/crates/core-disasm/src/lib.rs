//! `core-disasm`: Source-to-assembly mapping, disassembly generation, DWARF line tables, and cycle estimation.

pub mod diff;
pub mod dwarf;
pub mod elf;
pub mod thumb;

pub use diff::{AsmDiffEngine, BuildDiffSummary, DiffEntry, DiffKind};
pub use dwarf::{DwarfFunctionSymbol, DwarfLineEntry, DwarfLineTable};
pub use thumb::ThumbDisassembler;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DisasmError {
    #[error("Disassembly failed at offset 0x{0:08X}: {1}")]
    Decode(u64, String),
    #[error("ELF/DWARF parsing error: {0}")]
    Dwarf(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IsaMode {
    Arm,
    Thumb,
    Thumb2,
    RiscV32,
    Xtensa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DisassemblyMode {
    SideBySide,     // Side-by-side: Source on left, Disassembly on right
    CompilerOutput, // Compiler output (-S / cargo-asm style)
    LinkedElf,      // Disassembly of the linked ELF binary
    Interleaved,    // Mixed interleaved source & assembly lines
    BuildDiff,      // Compare Debug (-O0) vs Release (-O3)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisassembledInstruction {
    pub address: u64,
    pub bytes: Vec<u8>,
    pub mnemonic: String,
    pub operands: String,
    pub branch_target: Option<u64>,
    pub cycle_estimate: Option<u8>,
    pub isa_mode: IsaMode,
    pub symbol_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterleavedLine {
    pub source_line_number: u32,
    pub source_text: String,
    pub instructions: Vec<DisassembledInstruction>,
}

pub struct DisassemblyEngine;

impl DisassemblyEngine {
    /// Disassembles a slice of Thumb machine code bytes into instructions
    pub fn disassemble_thumb_slice(
        code: &[u8],
        base_address: u64,
    ) -> Result<Vec<DisassembledInstruction>, DisasmError> {
        ThumbDisassembler::disassemble(code, base_address, None)
    }

    /// Disassembles with DWARF line and symbol annotations
    pub fn disassemble_with_dwarf(
        code: &[u8],
        base_address: u64,
        dwarf_table: &DwarfLineTable,
    ) -> Result<Vec<DisassembledInstruction>, DisasmError> {
        ThumbDisassembler::disassemble(code, base_address, Some(dwarf_table))
    }

    /// Generates sample linked ELF instructions for STM32 blink
    pub fn generate_sample_stm32_blink() -> (Vec<DisassembledInstruction>, DwarfLineTable) {
        let dwarf = DwarfLineTable::generate_stm32_blink_dwarf();

        // Machine code for STM32 main() and SysTick_Handler()
        let code = [
            // main (0x08000100):
            0x48, 0x05, // ldr r0, [pc, #20] ; 0x40023830 (RCC_AHB1ENR)
            0x01, 0x21, // movs r1, #1
            0x01, 0x60, // str r1, [r0, #0]  ; *RCC_AHB1ENR |= 1
            0x00, 0x22, // movs r2, #0       ; ticks = 0
            0x01, 0x32, // adds r2, #1       ; ticks++
            0x00, 0xBF, // nop               ; __asm__("nop")
            0xFC, 0xE7, // b 0x08000108      ; loop
            0x70, 0x47, // bx lr
            // Literal pool:
            0x30, 0x38, 0x02, 0x40, // 0x40023830
            // SysTick_Handler (0x08000120):
            0x01, 0x20, // movs r0, #1
            0x70, 0x47, // bx lr
        ];

        let instrs =
            ThumbDisassembler::disassemble(&code, 0x08000100, Some(&dwarf)).unwrap_or_default();

        (instrs, dwarf)
    }

    /// Generates compiler ASM format (-S output)
    pub fn generate_compiler_output_text() -> String {
        r#".syntax unified
.cpu cortex-m4
.thumb

.section .text.main,"ax",%progbits
.align 2
.global main
.type main, %function
main:
    @ src/main.c:18: volatile uint32_t *RCC_AHB1ENR = (uint32_t *)0x40023830;
    ldr     r0, .L3
    @ src/main.c:19: *RCC_AHB1ENR |= (1 << 0);
    movs    r1, #1
    str     r1, [r0, #0]
    movs    r2, #0
.L2:
    @ src/main.c:22: ticks++;
    adds    r2, #1
    @ src/main.c:24: __asm__("nop");
    nop
    @ src/main.c:25: while (1)
    b       .L2
.L4:
    .align  2
.L3:
    .word   0x40023830
.size main, .-main

.section .text.SysTick_Handler,"ax",%progbits
.align 2
.global SysTick_Handler
.type SysTick_Handler, %function
SysTick_Handler:
    @ src/main.c:14: ticks++;
    movs    r0, #1
    bx      lr
.size SysTick_Handler, .-SysTick_Handler
"#
        .to_string()
    }

    /// Generates interleaved source code and assembly
    pub fn generate_interleaved_lines(
        source_code: &str,
        instructions: &[DisassembledInstruction],
        dwarf: &DwarfLineTable,
    ) -> Vec<InterleavedLine> {
        let mut result = Vec::new();

        for (idx, line_str) in source_code.lines().enumerate() {
            let line_no = idx as u32 + 1;
            let matching_addrs = dwarf.source_to_addresses("src/main.c", line_no);

            let matching_instrs: Vec<DisassembledInstruction> = instructions
                .iter()
                .filter(|inst| matching_addrs.contains(&inst.address))
                .cloned()
                .collect();

            result.push(InterleavedLine {
                source_line_number: line_no,
                source_text: line_str.to_string(),
                instructions: matching_instrs,
            });
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_sample_stm32_blink() {
        let (instrs, dwarf) = DisassemblyEngine::generate_sample_stm32_blink();
        assert!(!instrs.is_empty());
        assert_eq!(instrs[0].address, 0x08000100);
        assert_eq!(dwarf.functions.len(), 2);
    }

    #[test]
    fn test_interleaved_generation() {
        let (instrs, dwarf) = DisassemblyEngine::generate_sample_stm32_blink();
        let src = "int main(void) {\n    ticks++;\n}";
        let interleaved = DisassemblyEngine::generate_interleaved_lines(src, &instrs, &dwarf);
        assert_eq!(interleaved.len(), 3);
    }
}

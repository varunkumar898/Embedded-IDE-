use crate::dwarf::DwarfLineTable;
use crate::{DisasmError, DisassembledInstruction, IsaMode};

pub struct ThumbDisassembler;

impl ThumbDisassembler {
    /// Decodes a stream of bytes starting at `base_address` into a list of DisassembledInstruction
    pub fn disassemble(
        code: &[u8],
        base_address: u64,
        dwarf_table: Option<&DwarfLineTable>,
    ) -> Result<Vec<DisassembledInstruction>, DisasmError> {
        let mut instructions = Vec::new();
        let mut offset = 0;

        while offset + 1 < code.len() {
            let addr = base_address + offset as u64;
            let hw1 = u16::from_le_bytes([code[offset], code[offset + 1]]);

            // Check if 32-bit Thumb-2 instruction (starts with 0b11101, 0b11110, or 0b11111)
            let is_thumb2 =
                (hw1 & 0xF800) == 0xF000 || (hw1 & 0xF800) == 0xF800 || (hw1 & 0xE800) == 0xE800;

            if is_thumb2 && offset + 3 < code.len() {
                let hw2 = u16::from_le_bytes([code[offset + 2], code[offset + 3]]);
                let (mnemonic, operands, branch_target, cycles) =
                    Self::decode_thumb2(hw1, hw2, addr, dwarf_table);
                let bytes = code[offset..offset + 4].to_vec();

                instructions.push(DisassembledInstruction {
                    address: addr,
                    bytes,
                    mnemonic,
                    operands,
                    branch_target,
                    cycle_estimate: cycles,
                    isa_mode: IsaMode::Thumb2,
                    symbol_name: dwarf_table
                        .and_then(|t| t.find_function(addr))
                        .map(|f| f.name.clone()),
                });

                offset += 4;
            } else {
                // 16-bit Thumb-1 instruction
                let (mnemonic, operands, branch_target, cycles) =
                    Self::decode_thumb1(hw1, addr, dwarf_table);
                let bytes = code[offset..offset + 2].to_vec();

                instructions.push(DisassembledInstruction {
                    address: addr,
                    bytes,
                    mnemonic,
                    operands,
                    branch_target,
                    cycle_estimate: cycles,
                    isa_mode: IsaMode::Thumb,
                    symbol_name: dwarf_table
                        .and_then(|t| t.find_function(addr))
                        .map(|f| f.name.clone()),
                });

                offset += 2;
            }
        }

        Ok(instructions)
    }

    fn decode_thumb1(
        hw: u16,
        current_addr: u64,
        dwarf_table: Option<&DwarfLineTable>,
    ) -> (String, String, Option<u64>, Option<u8>) {
        match hw {
            // NOP (0xBF00)
            0xBF00 => ("nop".to_string(), "".to_string(), None, Some(1)),

            // BX LR (0x4770)
            0x4770 => ("bx".to_string(), "lr".to_string(), None, Some(3)),

            // BX Rm (0x4700..0x4778)
            _ if (hw & 0xFF87) == 0x4700 => {
                let rm = (hw >> 3) & 0x0F;
                ("bx".to_string(), format!("r{}", rm), None, Some(3))
            }

            // PUSH {regs} (0xB400..0xB5FF)
            _ if (hw & 0xFE00) == 0xB400 => {
                let lr = (hw & 0x0100) != 0;
                let reg_mask = hw & 0xFF;
                let desc = Self::format_reg_list(reg_mask, lr, "lr");
                ("push".to_string(), desc, None, Some(2))
            }

            // POP {regs} (0xBC00..0xBDFF)
            _ if (hw & 0xFE00) == 0xBC00 => {
                let pc = (hw & 0x0100) != 0;
                let reg_mask = hw & 0xFF;
                let desc = Self::format_reg_list(reg_mask, pc, "pc");
                ("pop".to_string(), desc, None, Some(2))
            }

            // MOVS Rd, #imm8 (0x2000..0x27FF)
            _ if (hw & 0xF800) == 0x2000 => {
                let rd = (hw >> 8) & 0x07;
                let imm = hw & 0xFF;
                (
                    "movs".to_string(),
                    format!("r{}, #{}", rd, imm),
                    None,
                    Some(1),
                )
            }

            // ADDS Rd, #imm8 (0x3000..0x37FF)
            _ if (hw & 0xF800) == 0x3000 => {
                let rd = (hw >> 8) & 0x07;
                let imm = hw & 0xFF;
                (
                    "adds".to_string(),
                    format!("r{}, #{}", rd, imm),
                    None,
                    Some(1),
                )
            }

            // SUBS Rd, #imm8 (0x3800..0x3FFF)
            _ if (hw & 0xF800) == 0x3800 => {
                let rd = (hw >> 8) & 0x07;
                let imm = hw & 0xFF;
                (
                    "subs".to_string(),
                    format!("r{}, #{}", rd, imm),
                    None,
                    Some(1),
                )
            }

            // CMP Rn, #imm8 (0x2800..0x2FFF)
            _ if (hw & 0xF800) == 0x2800 => {
                let rn = (hw >> 8) & 0x07;
                let imm = hw & 0xFF;
                (
                    "cmp".to_string(),
                    format!("r{}, #{}", rn, imm),
                    None,
                    Some(1),
                )
            }

            // LDR Rd, [PC, #imm8] (0x4800..0x4FFF)
            _ if (hw & 0xF800) == 0x4800 => {
                let rd = (hw >> 8) & 0x07;
                let imm = (hw & 0xFF) * 4;
                let target = (current_addr & !3) + 4 + imm as u64;
                (
                    "ldr".to_string(),
                    format!("r{}, [pc, #{}] ; 0x{:08X}", rd, imm, target),
                    Some(target),
                    Some(2),
                )
            }

            // LDR Rd, [Rn, #imm5] (0x6800..0x6FFF)
            _ if (hw & 0xF800) == 0x6800 => {
                let rd = hw & 0x07;
                let rn = (hw >> 3) & 0x07;
                let imm = ((hw >> 6) & 0x1F) * 4;
                (
                    "ldr".to_string(),
                    format!("r{}, [r{}, #{}]", rd, rn, imm),
                    None,
                    Some(2),
                )
            }

            // STR Rd, [Rn, #imm5] (0x6000..0x67FF)
            _ if (hw & 0xF800) == 0x6000 => {
                let rd = hw & 0x07;
                let rn = (hw >> 3) & 0x07;
                let imm = ((hw >> 6) & 0x1F) * 4;
                (
                    "str".to_string(),
                    format!("r{}, [r{}, #{}]", rd, rn, imm),
                    None,
                    Some(2),
                )
            }

            // B <offset> unconditional (0xE000..0xE7FF)
            _ if (hw & 0xF800) == 0xE000 => {
                let imm11 = hw & 0x07FF;
                // Sign extend 11-bit offset
                let sign_extended = if imm11 & 0x0400 != 0 {
                    (imm11 as i32) | !0x07FF
                } else {
                    imm11 as i32
                };
                let target = (current_addr as i64 + 4 + (sign_extended as i64 * 2)) as u64;
                let target_label = Self::resolve_symbol_label(target, dwarf_table);
                ("b".to_string(), target_label, Some(target), Some(2))
            }

            // B<cond> <offset> (0xD000..0xDFFF except 0xDE/0xDF)
            _ if (hw & 0xF000) == 0xD000 && (hw & 0x0F00) < 0x0E00 => {
                let cond = (hw >> 8) & 0x0F;
                let cond_str = match cond {
                    0 => "eq",
                    1 => "ne",
                    2 => "cs",
                    3 => "cc",
                    4 => "mi",
                    5 => "pl",
                    6 => "vs",
                    7 => "vc",
                    8 => "hi",
                    9 => "ls",
                    10 => "ge",
                    11 => "lt",
                    12 => "gt",
                    13 => "le",
                    _ => "",
                };
                let imm8 = hw & 0xFF;
                let sign_extended = if imm8 & 0x80 != 0 {
                    (imm8 as i32) | !0xFF
                } else {
                    imm8 as i32
                };
                let target = (current_addr as i64 + 4 + (sign_extended as i64 * 2)) as u64;
                let target_label = Self::resolve_symbol_label(target, dwarf_table);
                (
                    format!("b{}", cond_str),
                    target_label,
                    Some(target),
                    Some(2),
                )
            }

            // Fallback raw opcode
            _ => (".short".to_string(), format!("0x{:04X}", hw), None, None),
        }
    }

    fn decode_thumb2(
        hw1: u16,
        hw2: u16,
        current_addr: u64,
        dwarf_table: Option<&DwarfLineTable>,
    ) -> (String, String, Option<u64>, Option<u8>) {
        // BL / BLX (Branch with Link)
        if (hw1 & 0xF800) == 0xF000 && (hw2 & 0xD000) == 0xD000 {
            let s = (hw1 >> 10) & 1;
            let imm10 = hw1 & 0x03FF;
            let j1 = (hw2 >> 13) & 1;
            let j2 = (hw2 >> 11) & 1;
            let imm11 = hw2 & 0x07FF;

            let i1 = !(j1 ^ s) & 1;
            let i2 = !(j2 ^ s) & 1;

            let mut offset_raw: i32 = ((s as i32) << 24)
                | ((i1 as i32) << 23)
                | ((i2 as i32) << 22)
                | ((imm10 as i32) << 12)
                | ((imm11 as i32) << 1);

            // Sign extend 25-bit
            if (offset_raw & (1 << 24)) != 0 {
                offset_raw |= !0x01FFFFFF;
            }

            let target = (current_addr as i64 + 4 + offset_raw as i64) as u64;
            let label = Self::resolve_symbol_label(target, dwarf_table);
            ("bl".to_string(), label, Some(target), Some(4))
        } else {
            // General 32-bit fallback
            (
                ".word".to_string(),
                format!("0x{:04X}{:04X}", hw1, hw2),
                None,
                Some(2),
            )
        }
    }

    fn resolve_symbol_label(addr: u64, dwarf_table: Option<&DwarfLineTable>) -> String {
        if let Some(func) = dwarf_table.and_then(|t| t.find_function(addr)) {
            format!("<{}> (0x{:08X})", func.name, addr)
        } else {
            format!("0x{:08X}", addr)
        }
    }

    fn format_reg_list(mask: u16, special: bool, special_name: &str) -> String {
        let mut list = Vec::new();
        for i in 0..8 {
            if mask & (1 << i) != 0 {
                list.push(format!("r{}", i));
            }
        }
        if special {
            list.push(special_name.to_string());
        }
        format!("{{{}}}", list.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_thumb_disasm_full() {
        let code = [
            0x00, 0xBF, // nop
            0x05, 0x20, // movs r0, #5
            0x01, 0x30, // adds r0, #1
            0x00, 0x28, // cmp r0, #0
            0x70, 0x47, // bx lr
        ];
        let instrs = ThumbDisassembler::disassemble(&code, 0x08000100, None).unwrap();
        assert_eq!(instrs.len(), 5);
        assert_eq!(instrs[0].mnemonic, "nop");
        assert_eq!(instrs[1].mnemonic, "movs");
        assert_eq!(instrs[1].operands, "r0, #5");
        assert_eq!(instrs[2].mnemonic, "adds");
        assert_eq!(instrs[4].mnemonic, "bx");
    }
}

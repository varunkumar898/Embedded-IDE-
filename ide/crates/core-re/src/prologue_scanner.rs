use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredFunction {
    pub name: String,
    pub address: u64,
    pub size_bytes: usize,
    pub prologue_type: String,
    pub has_valid_epilogue: bool,
}

pub struct FunctionPrologueScanner;

impl FunctionPrologueScanner {
    /// Scans a raw binary slice for ARM Cortex-M Thumb function entries
    pub fn scan_thumb_functions(
        bytes: &[u8],
        base_address: u64,
    ) -> Vec<DiscoveredFunction> {
        let mut functions = Vec::new();
        let mut offset = 0;

        while offset + 2 <= bytes.len() {
            let hw = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);

            let mut is_prologue = false;
            let mut prologue_name = "";

            // 1. Thumb-1: push {..., lr} (0xB5xx)
            if (hw & 0xFF00) == 0xB500 {
                is_prologue = true;
                prologue_name = "push {..., lr}";
            }
            // 2. Thumb-2: push.w {..., lr} (0xE92D 0x4xxx)
            else if hw == 0xE92D && offset + 4 <= bytes.len() {
                let hw2 = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]);
                if (hw2 & 0x4000) != 0 {
                    is_prologue = true;
                    prologue_name = "stmdb sp!, {..., lr}";
                }
            }
            // 3. Leaf function: sub sp, #imm (0xB080..0xB0FF)
            else if (hw & 0xFF80) == 0xB080 {
                is_prologue = true;
                prologue_name = "sub sp, #imm";
            }

            if is_prologue {
                let func_addr = base_address + offset as u64;
                let (size, has_epilogue) = Self::find_function_extent(bytes, offset);

                functions.push(DiscoveredFunction {
                    name: format!("sub_{:08X}", func_addr),
                    address: func_addr,
                    size_bytes: size,
                    prologue_type: prologue_name.to_string(),
                    has_valid_epilogue: has_epilogue,
                });

                // Skip ahead past this function (or at least past prologue)
                offset += size.max(4);
                // Align to 2-byte boundary
                if offset % 2 != 0 {
                    offset += 1;
                }
            } else {
                offset += 2;
            }
        }

        functions
    }

    /// Scans forward until reaching a function epilogue (pop {..., pc} or bx lr)
    fn find_function_extent(bytes: &[u8], start_offset: usize) -> (usize, bool) {
        let max_scan = (bytes.len() - start_offset).min(4096);
        let mut off = start_offset;

        while off + 2 <= start_offset + max_scan {
            let hw = u16::from_le_bytes([bytes[off], bytes[off + 1]]);

            // pop {..., pc} (0xBDxx)
            if (hw & 0xFF00) == 0xBD00 {
                return (off + 2 - start_offset, true);
            }
            // bx lr (0x4770)
            if hw == 0x4770 {
                return (off + 2 - start_offset, true);
            }

            off += 2;
        }

        (max_scan, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_thumb_functions() {
        let mut fw = vec![0x00; 128];
        // Function 1 @ 0x10: push {r4, lr}; nop; pop {r4, pc}
        fw[0x10..0x12].copy_from_slice(&[0x10, 0xB5]);
        fw[0x12..0x14].copy_from_slice(&[0x00, 0xBF]);
        fw[0x14..0x16].copy_from_slice(&[0x10, 0xBD]);

        // Function 2 @ 0x30: push {r7, lr}; nop; bx lr
        fw[0x30..0x32].copy_from_slice(&[0x80, 0xB5]);
        fw[0x32..0x34].copy_from_slice(&[0x00, 0xBF]);
        fw[0x34..0x36].copy_from_slice(&[0x70, 0x47]);

        let funcs = FunctionPrologueScanner::scan_thumb_functions(&fw, 0x08000000);
        assert_eq!(funcs.len(), 2);
        assert_eq!(funcs[0].address, 0x08000010);
        assert_eq!(funcs[0].size_bytes, 6);
        assert!(funcs[0].has_valid_epilogue);

        assert_eq!(funcs[1].address, 0x08000030);
        assert_eq!(funcs[1].size_bytes, 6);
        assert!(funcs[1].has_valid_epilogue);
    }
}

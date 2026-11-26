use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DwarfLineEntry {
    pub address: u64,
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub is_stmt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DwarfFunctionSymbol {
    pub name: String,
    pub demangled_name: String,
    pub start_address: u64,
    pub size_bytes: u64,
    pub file: String,
    pub line_start: u32,
    pub line_end: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DwarfLineTable {
    pub line_entries: Vec<DwarfLineEntry>,
    pub functions: Vec<DwarfFunctionSymbol>,
}

impl DwarfLineTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_line(&mut self, address: u64, file: impl Into<String>, line: u32) {
        self.line_entries.push(DwarfLineEntry {
            address,
            file: file.into(),
            line,
            column: 1,
            is_stmt: true,
        });
    }

    pub fn add_function(&mut self, symbol: DwarfFunctionSymbol) {
        self.functions.push(symbol);
    }

    /// Look up source file and line for a given program counter / instruction address
    pub fn address_to_source(&self, address: u64) -> Option<(&str, u32)> {
        // Find greatest address <= target
        self.line_entries
            .iter()
            .filter(|entry| entry.address <= address)
            .max_by_key(|entry| entry.address)
            .map(|entry| (entry.file.as_str(), entry.line))
    }

    /// Look up all instruction addresses originating from a source line
    pub fn source_to_addresses(&self, file: &str, line: u32) -> Vec<u64> {
        self.line_entries
            .iter()
            .filter(|e| e.file == file && e.line == line)
            .map(|e| e.address)
            .collect()
    }

    /// Find containing function for an address
    pub fn find_function(&self, address: u64) -> Option<&DwarfFunctionSymbol> {
        self.functions
            .iter()
            .find(|f| address >= f.start_address && address < (f.start_address + f.size_bytes))
    }

    /// Generates sample DWARF line table for standard STM32 main.c
    pub fn generate_stm32_blink_dwarf() -> Self {
        let mut table = Self::new();

        table.add_function(DwarfFunctionSymbol {
            name: "main".into(),
            demangled_name: "main".into(),
            start_address: 0x08000100,
            size_bytes: 32,
            file: "src/main.c".into(),
            line_start: 17,
            line_end: 27,
        });

        table.add_function(DwarfFunctionSymbol {
            name: "SysTick_Handler".into(),
            demangled_name: "SysTick_Handler".into(),
            start_address: 0x08000120,
            size_bytes: 14,
            file: "src/main.c".into(),
            line_start: 13,
            line_end: 15,
        });

        // Line mappings for main():
        // Line 18: volatile uint32_t *RCC_AHB1ENR = ...
        table.add_line(0x08000100, "src/main.c", 18);
        table.add_line(0x08000102, "src/main.c", 18);
        // Line 19: *RCC_AHB1ENR |= (1 << 0);
        table.add_line(0x08000106, "src/main.c", 19);
        table.add_line(0x0800010A, "src/main.c", 19);
        // Line 22: ticks++;
        table.add_line(0x0800010E, "src/main.c", 22);
        table.add_line(0x08000112, "src/main.c", 22);
        // Line 24: __asm__("nop");
        table.add_line(0x08000116, "src/main.c", 24);
        table.add_line(0x08000118, "src/main.c", 24);
        // Line 25: loop branch
        table.add_line(0x0800011C, "src/main.c", 25);

        // Line mappings for SysTick_Handler():
        table.add_line(0x08000120, "src/main.c", 14);
        table.add_line(0x08000124, "src/main.c", 14);
        table.add_line(0x08000128, "src/main.c", 15);

        table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dwarf_line_mapping_lookup() {
        let table = DwarfLineTable::generate_stm32_blink_dwarf();

        let (file, line) = table.address_to_source(0x08000106).unwrap();
        assert_eq!(file, "src/main.c");
        assert_eq!(line, 19);

        let addrs = table.source_to_addresses("src/main.c", 24);
        assert_eq!(addrs, vec![0x08000116, 0x08000118]);

        let func = table.find_function(0x08000108).unwrap();
        assert_eq!(func.name, "main");
    }
}

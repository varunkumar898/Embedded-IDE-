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

    /// Look up all instruction addresses originating from a source line.
    ///
    /// DWARF normally stores the path that the compiler saw (often an absolute
    /// path), while the editor only knows the tab's file name. Match on the
    /// full path, a path suffix, or the base name so a normal editor gutter
    /// click resolves without the user re-typing build paths.
    pub fn source_to_addresses(&self, file: &str, line: u32) -> Vec<u64> {
        let mut addresses: Vec<u64> = self
            .line_entries
            .iter()
            .filter(|e| e.line == line && file_matches(&e.file, file))
            .map(|e| e.address)
            .collect();
        addresses.sort_unstable();
        addresses.dedup();
        addresses
    }

    /// Lowest real address for a source line, suitable for a hardware breakpoint.
    pub fn first_address_for_source(&self, file: &str, line: u32) -> Option<u64> {
        self.source_to_addresses(file, line).into_iter().next()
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

/// Does a DWARF-stored path refer to the editor's `wanted` file?
///
/// Handles absolute DWARF paths, Windows separators, and case-insensitive
/// file systems, without letting `main.c` match `not_main.c`.
fn file_matches(stored: &str, wanted: &str) -> bool {
    let stored = stored.replace('\\', "/");
    let wanted = wanted.replace('\\', "/");

    if stored.eq_ignore_ascii_case(&wanted) {
        return true;
    }

    let stored_lower = stored.to_ascii_lowercase();
    let wanted_lower = wanted.to_ascii_lowercase();

    if wanted_lower.contains('/') {
        stored_lower.ends_with(&format!("/{wanted_lower}"))
    } else {
        base_name(&stored_lower) == wanted_lower
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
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
        assert_eq!(
            table.source_to_addresses("src\\main.c", 24),
            vec![0x08000116, 0x08000118]
        );
        assert_eq!(
            table.source_to_addresses("main.c", 24),
            vec![0x08000116, 0x08000118]
        );
        assert!(table.source_to_addresses("not_main.c", 24).is_empty());
        assert_eq!(
            table.first_address_for_source("main.c", 24),
            Some(0x08000116)
        );

        let func = table.find_function(0x08000108).unwrap();
        assert_eq!(func.name, "main");
    }
}

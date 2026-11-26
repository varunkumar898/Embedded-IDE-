use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryRegionUsage {
    pub name: String,
    pub origin: u64,
    pub length: u64,
    pub used_bytes: u64,
    pub free_bytes: u64,
    pub percentage: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectContribution {
    pub object_file: String,
    pub flash_bytes: u64,
    pub ram_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolFootprint {
    pub name: String,
    pub address: u64,
    pub size_bytes: u64,
    pub section: String,
    pub object_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct LinkerMapReport {
    pub flash_region: MemoryRegionUsage,
    pub ram_region: MemoryRegionUsage,
    pub object_contributions: Vec<ObjectContribution>,
    pub top_symbols: Vec<SymbolFootprint>,
}

pub struct LinkerMapParser;

impl LinkerMapParser {
    /// Parses GNU ld / GCC linker map files generated via `-Wl,-Map=output.map`
    pub fn parse_gnu_ld(content: &str) -> LinkerMapReport {
        let mut report = LinkerMapReport::default();
        let mut object_map: HashMap<String, (u64, u64)> = HashMap::new(); // (flash, ram)
        let mut symbols = Vec::new();

        // Regex for Memory Configuration:
        // FLASH   0x0000000008000000  0x0000000000080000  xr
        // RAM     0x0000000020000000  0x0000000000018000  xrw
        let mem_re =
            Regex::new(r"^\s*([A-Za-z0-9_]+)\s+0x([0-9a-fA-F]+)\s+0x([0-9a-fA-F]+)\s+([rxw]+)")
                .unwrap();

        // Regex for section allocation line:
        //  .text.main     0x0000000008000180       0x3c src/main.o
        let sec_re =
            Regex::new(r"^\s*(\.[a-zA-Z0-9_\.]+)\s+0x([0-9a-fA-F]+)\s+0x([0-9a-fA-F]+)\s+(.*\.o)$")
                .unwrap();

        // Regex for symbol definition line:
        //                0x0000000008000180                main
        let sym_re = Regex::new(r"^\s+0x([0-9a-fA-F]+)\s+([a-zA-Z0-9_]+)$").unwrap();

        let mut current_sec_name = String::new();
        let mut current_obj_name = None;

        for line in content.lines() {
            // Check Memory Configuration
            if let Some(caps) = mem_re.captures(line) {
                let name = caps.get(1).map_or("", |m| m.as_str());
                let origin =
                    u64::from_str_radix(caps.get(2).map_or("0", |m| m.as_str()), 16).unwrap_or(0);
                let length =
                    u64::from_str_radix(caps.get(3).map_or("0", |m| m.as_str()), 16).unwrap_or(0);

                if name.eq_ignore_ascii_case("FLASH") || name.eq_ignore_ascii_case("ROM") {
                    report.flash_region.name = name.to_string();
                    report.flash_region.origin = origin;
                    report.flash_region.length = length;
                } else if name.eq_ignore_ascii_case("RAM") || name.eq_ignore_ascii_case("SRAM") {
                    report.ram_region.name = name.to_string();
                    report.ram_region.origin = origin;
                    report.ram_region.length = length;
                }
            }

            // Check Section Allocation
            if let Some(caps) = sec_re.captures(line) {
                let sec = caps.get(1).map_or("", |m| m.as_str()).to_string();
                let addr =
                    u64::from_str_radix(caps.get(2).map_or("0", |m| m.as_str()), 16).unwrap_or(0);
                let size =
                    u64::from_str_radix(caps.get(3).map_or("0", |m| m.as_str()), 16).unwrap_or(0);
                let obj = caps.get(4).map_or("", |m| m.as_str()).to_string();

                current_sec_name = sec.clone();
                current_obj_name = Some(obj.clone());

                let is_ram = sec.starts_with(".data") || sec.starts_with(".bss");
                let is_flash = sec.starts_with(".text")
                    || sec.starts_with(".rodata")
                    || sec.starts_with(".isr_vector");

                let entry = object_map.entry(obj.clone()).or_insert((0, 0));
                if is_flash {
                    entry.0 += size;
                    report.flash_region.used_bytes += size;
                }
                if is_ram {
                    entry.1 += size;
                    report.ram_region.used_bytes += size;
                }

                // If section itself looks like a function (e.g. .text.main)
                if let Some(func_name) = sec.strip_prefix(".text.") {
                    symbols.push(SymbolFootprint {
                        name: func_name.to_string(),
                        address: addr,
                        size_bytes: size,
                        section: ".text".into(),
                        object_file: Some(obj),
                    });
                }
            } else if let Some(caps) = sym_re.captures(line) {
                let addr =
                    u64::from_str_radix(caps.get(1).map_or("0", |m| m.as_str()), 16).unwrap_or(0);
                let sym_name = caps.get(2).map_or("", |m| m.as_str()).to_string();

                if !sym_name.starts_with('.') && !sym_name.starts_with('_') {
                    symbols.push(SymbolFootprint {
                        name: sym_name,
                        address: addr,
                        size_bytes: 0, // GNU ld doesn't always put symbol size on definition line
                        section: current_sec_name.clone(),
                        object_file: current_obj_name.clone(),
                    });
                }
            }
        }

        // Calculate percentages
        if report.flash_region.length > 0 {
            report.flash_region.free_bytes = report
                .flash_region
                .length
                .saturating_sub(report.flash_region.used_bytes);
            report.flash_region.percentage =
                (report.flash_region.used_bytes as f32 / report.flash_region.length as f32) * 100.0;
        }

        if report.ram_region.length > 0 {
            report.ram_region.free_bytes = report
                .ram_region
                .length
                .saturating_sub(report.ram_region.used_bytes);
            report.ram_region.percentage =
                (report.ram_region.used_bytes as f32 / report.ram_region.length as f32) * 100.0;
        }

        // Convert object contributions to sorted vector
        let mut contributions: Vec<ObjectContribution> = object_map
            .into_iter()
            .map(|(obj, (flash, ram))| ObjectContribution {
                object_file: obj,
                flash_bytes: flash,
                ram_bytes: ram,
            })
            .collect();
        contributions.sort_by_key(|a| std::cmp::Reverse(a.flash_bytes + a.ram_bytes));
        report.object_contributions = contributions;

        // Sort symbols by size descending
        symbols.sort_by_key(|a| std::cmp::Reverse(a.size_bytes));
        symbols.truncate(30); // Top 30 largest symbols
        report.top_symbols = symbols;

        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gnu_ld_map_sample() {
        let sample = r#"
Memory Configuration

Name             Origin             Length             Attributes
FLASH            0x0000000008000000 0x0000000000080000 xr
RAM              0x0000000020000000 0x0000000000018000 xrw
*default*        0x0000000000000000 0xffffffffffffffff

Linker script and memory map

 .text.Reset_Handler
                0x0000000008000040       0x40 src/startup_stm32f401xe.o
 .text.main     0x0000000008000080       0x64 src/main.o
                0x0000000008000080                main
 .text.SysTick_Handler
                0x00000000080000e4       0x20 src/main.o
 .data.counter  0x0000000020000000       0x04 src/main.o
 .bss.buffer    0x0000000020000004       0x100 src/main.o
"#;

        let report = LinkerMapParser::parse_gnu_ld(sample);
        assert_eq!(report.flash_region.origin, 0x08000000);
        assert_eq!(report.flash_region.length, 512 * 1024);
        assert_eq!(report.ram_region.origin, 0x20000000);
        assert_eq!(report.ram_region.length, 96 * 1024);

        assert!(report.flash_region.used_bytes > 0);
        assert!(report.ram_region.used_bytes > 0);

        let main_sym = report.top_symbols.iter().find(|s| s.name == "main");
        assert!(main_sym.is_some());
        assert_eq!(main_sym.unwrap().size_bytes, 0x64);
    }
}

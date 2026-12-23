//! Real ELF / DWARF parsing.
//!
//! `DwarfLineTable::generate_stm32_blink_dwarf` remains available for
//! UI previews and unit tests, but real debugging must use the firmware ELF
//! that was just linked. This module reads `.debug_line` (and the ELF symbol
//! table) from that artifact so editor breakpoints resolve to real addresses.

use crate::{DisasmError, DwarfFunctionSymbol, DwarfLineTable};
use gimli::{EndianSlice, LittleEndian};
use object::{Object, ObjectSection, ObjectSymbol, SymbolKind};
use std::path::Path;

type ElfReader<'a> = EndianSlice<'a, LittleEndian>;

impl DwarfLineTable {
    /// Parse the DWARF line table and text symbols from a linked ELF file.
    pub fn from_elf_path(path: &Path) -> Result<Self, DisasmError> {
        let bytes = std::fs::read(path)
            .map_err(|e| DisasmError::Dwarf(format!("cannot read {}: {e}", path.display())))?;
        Self::from_elf_bytes(&bytes)
    }

    /// Parse the DWARF line table and text symbols from an in-memory ELF image.
    pub fn from_elf_bytes(bytes: &[u8]) -> Result<Self, DisasmError> {
        let elf = object::File::parse(bytes)
            .map_err(|e| DisasmError::Dwarf(format!("invalid ELF: {e}")))?;

        let dwarf = gimli::Dwarf::load(|id| -> Result<ElfReader<'_>, gimli::Error> {
            let data = elf
                .section_by_name(id.name())
                .and_then(|section| section.data().ok())
                .unwrap_or(&[]);
            Ok(EndianSlice::new(data, LittleEndian))
        })
        .map_err(|e| DisasmError::Dwarf(format!("DWARF section load failed: {e}")))?;

        let mut table = Self::new();
        let mut units = dwarf.units();

        while let Some(header) = units
            .next()
            .map_err(|e| DisasmError::Dwarf(format!("DWARF unit header: {e}")))?
        {
            let unit = dwarf
                .unit(header)
                .map_err(|e| DisasmError::Dwarf(format!("DWARF unit: {e}")))?;

            let Some(program) = unit.line_program.clone() else {
                continue;
            };

            let mut rows = program.rows();
            loop {
                let next = rows
                    .next_row()
                    .map_err(|e| DisasmError::Dwarf(format!("DWARF line row: {e}")))?;
                let Some((header, row)) = next else {
                    break;
                };
                if row.end_sequence() {
                    continue;
                }

                let address = row.address();
                let line = row.line().map(|l| l.get() as u32).unwrap_or(0);
                let column = match row.column() {
                    gimli::ColumnType::Column(c) => c.get() as u32,
                    gimli::ColumnType::LeftEdge => 0,
                };
                let file = resolve_file_path(&dwarf, &unit, header, row);

                table.line_entries.push(crate::DwarfLineEntry {
                    address,
                    file,
                    line,
                    column,
                    is_stmt: row.is_stmt(),
                });
            }
        }

        table.line_entries.sort_by_key(|e| e.address);
        table
            .line_entries
            .dedup_by(|a, b| a.address == b.address && a.file == b.file && a.line == b.line);

        for symbol in elf.symbols() {
            if symbol.kind() != SymbolKind::Text || symbol.size() == 0 {
                continue;
            }
            let Ok(name) = symbol.name() else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            table.functions.push(DwarfFunctionSymbol {
                name: name.to_string(),
                demangled_name: name.to_string(),
                start_address: symbol.address(),
                size_bytes: symbol.size(),
                file: String::new(),
                line_start: 0,
                line_end: 0,
            });
        }
        table.functions.sort_by_key(|f| f.start_address);

        Ok(table)
    }
}

fn resolve_file_path(
    dwarf: &gimli::Dwarf<ElfReader<'_>>,
    unit: &gimli::Unit<ElfReader<'_>>,
    header: &gimli::LineProgramHeader<ElfReader<'_>>,
    row: &gimli::LineRow,
) -> String {
    let Some(file) = row.file(header) else {
        return String::new();
    };

    let Some(mut path) = attribute_string(dwarf, unit, file.path_name()) else {
        return String::new();
    };

    if !is_absolute_path(&path) {
        if let Some(dir) = file
            .directory(header)
            .and_then(|d| attribute_string(dwarf, unit, d))
        {
            if !dir.is_empty() {
                path = join_paths(&dir, &path);
            }
        }
    }

    if !is_absolute_path(&path) {
        if let Some(comp_dir) = unit
            .comp_dir
            .as_ref()
            .map(|d| d.to_string_lossy().into_owned())
        {
            if !comp_dir.is_empty() {
                path = join_paths(&comp_dir, &path);
            }
        }
    }

    path
}

fn attribute_string(
    dwarf: &gimli::Dwarf<ElfReader<'_>>,
    unit: &gimli::Unit<ElfReader<'_>>,
    value: gimli::AttributeValue<ElfReader<'_>>,
) -> Option<String> {
    dwarf
        .attr_string(unit, value)
        .ok()
        .map(|s| s.to_string_lossy().into_owned())
}

fn is_absolute_path(path: &str) -> bool {
    Path::new(path).is_absolute() || path.starts_with('/') || path.starts_with('\\')
}

fn join_paths(dir: &str, file: &str) -> String {
    let dir = dir.trim_end_matches(['/', '\\']);
    format!("{dir}/{file}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_match_accepts_basename_and_windows_paths() {
        let mut table = DwarfLineTable::new();
        table.add_line(0x0800_0100, "C:/work/fw/src/main.c", 42);

        assert_eq!(table.source_to_addresses("main.c", 42), vec![0x0800_0100]);
        assert_eq!(
            table.source_to_addresses("src\\main.c", 42),
            vec![0x0800_0100]
        );
        assert!(table.source_to_addresses("other.c", 42).is_empty());
    }

    /// Parses a real ELF when one is supplied, otherwise skips.
    /// Set `EMBEDDED_STUDIO_TEST_ELF` to a linked firmware image to enable.
    #[test]
    fn parses_real_elf_when_provided() {
        let Ok(path) = std::env::var("EMBEDDED_STUDIO_TEST_ELF") else {
            eprintln!("skip: EMBEDDED_STUDIO_TEST_ELF not set");
            return;
        };
        let table = DwarfLineTable::from_elf_path(Path::new(&path))
            .unwrap_or_else(|e| panic!("failed to parse {path}: {e}"));
        assert!(
            !table.line_entries.is_empty(),
            "ELF {path} contains no line table entries"
        );
    }
}

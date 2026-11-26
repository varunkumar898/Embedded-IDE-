use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchedSymbol {
    pub name: String,
    pub address: u64,
    pub library: String,
    pub confidence: u8, // 0..100%
}

pub struct FlirtSignature {
    pub name: &'static str,
    pub library: &'static str,
    pub pattern: &'static [Option<u8>], // None represents a wildcard byte '?'
}

pub struct FlirtMatcher;

impl FlirtMatcher {
    /// Built-in FLIRT signatures for common embedded libraries
    pub const BUILTIN_SIGNATURES: &'static [FlirtSignature] = &[
        // HardFault Infinite Loop Handler: 0xFE 0xE7 (b .)
        FlirtSignature {
            name: "Default_HardFault_Handler",
            library: "CMSIS / Startup",
            pattern: &[Some(0xFE), Some(0xE7)],
        },
        // ARM Cortex-M fast memset: movs r2, #0; ...
        FlirtSignature {
            name: "memset",
            library: "newlib / libc",
            pattern: &[
                Some(0x00),
                Some(0x28),
                Some(0x08),
                Some(0xD0),
                Some(0x00),
                Some(0x20),
            ],
        },
        // FreeRTOS: vTaskStartScheduler
        FlirtSignature {
            name: "vTaskStartScheduler",
            library: "FreeRTOS Kernel",
            pattern: &[
                Some(0x80),
                Some(0xB5),
                Some(0x00),
                Some(0x20),
                None,
                None,
                Some(0x70),
                Some(0x47),
            ],
        },
        // SystemInit skeleton
        FlirtSignature {
            name: "SystemInit",
            library: "CMSIS Device HAL",
            pattern: &[
                Some(0x48),
                None,
                Some(0x01),
                Some(0x21),
                Some(0x01),
                Some(0x60),
                Some(0x70),
                Some(0x47),
            ],
        },
    ];

    /// Scans a binary for matching function signatures
    pub fn scan(bytes: &[u8], base_address: u64) -> Vec<MatchedSymbol> {
        let mut matches = Vec::new();

        for sig in Self::BUILTIN_SIGNATURES {
            if sig.pattern.is_empty() || bytes.len() < sig.pattern.len() {
                continue;
            }

            for offset in (0..=bytes.len() - sig.pattern.len()).step_by(2) {
                let mut matched = true;
                for (j, expected) in sig.pattern.iter().enumerate() {
                    if let Some(byte) = expected {
                        if bytes[offset + j] != *byte {
                            matched = false;
                            break;
                        }
                    }
                }

                if matched {
                    let addr = base_address + offset as u64;
                    matches.push(MatchedSymbol {
                        name: sig.name.to_string(),
                        address: addr,
                        library: sig.library.to_string(),
                        confidence: 95,
                    });
                }
            }
        }

        matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flirt_match_hardfault() {
        let mut code = vec![0x00; 64];
        code[16] = 0xFE;
        code[17] = 0xE7; // b .

        let matches = FlirtMatcher::scan(&code, 0x08000000);
        assert!(!matches.is_empty());
        assert_eq!(matches[0].name, "Default_HardFault_Handler");
        assert_eq!(matches[0].address, 0x08000010);
    }
}

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackUsageRecord {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub function_name: String,
    pub stack_bytes: u32,
    pub qualifier: String, // "static", "dynamic", "bounded"
}

pub struct StackUsageParser;

impl StackUsageParser {
    /// Parses GCC `-fstack-usage` (.su) lines:
    /// Example: `src/main.c:14:5:main    16    static`
    pub fn parse(content: &str) -> Vec<StackUsageRecord> {
        let mut records = Vec::new();
        let re = Regex::new(r"^(.*?):(\d+):(\d+):([^\s\t]+)\s+(\d+)\s+([a-zA-Z0-9_,]+)$").unwrap();

        for line in content.lines() {
            let trimmed = line.trim();
            if let Some(caps) = re.captures(trimmed) {
                let file = caps.get(1).map_or("", |m| m.as_str()).to_string();
                let line_num: u32 = caps
                    .get(2)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(1);
                let col_num: u32 = caps
                    .get(3)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(1);
                let func = caps.get(4).map_or("", |m| m.as_str()).to_string();
                let bytes: u32 = caps
                    .get(5)
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(0);
                let qual = caps.get(6).map_or("static", |m| m.as_str()).to_string();

                records.push(StackUsageRecord {
                    file,
                    line: line_num,
                    column: col_num,
                    function_name: func,
                    stack_bytes: bytes,
                    qualifier: qual,
                });
            }
        }

        records.sort_by_key(|a| std::cmp::Reverse(a.stack_bytes));
        records
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_su_file() {
        let sample = r#"
src/main.c:18:5:main	32	static
src/main.c:12:6:SysTick_Handler	16	static
src/system_stm32f4xx.c:45:6:SystemInit	8	static
"#;
        let records = StackUsageParser::parse(sample);
        assert_eq!(records.len(), 3);
        assert_eq!(records[0].function_name, "main");
        assert_eq!(records[0].stack_bytes, 32);
        assert_eq!(records[0].qualifier, "static");
    }
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ComplexityRisk {
    Low,      // 1 - 10: Simple, easy to test, low defect risk
    Moderate, // 11 - 20: Moderate complexity, moderate defect risk
    High,     // 21 - 50: High complexity, difficult to verify, refactoring advised
    VeryHigh, // > 50: Untestable, high instability hazard in embedded firmware
}

impl ComplexityRisk {
    pub fn from_score(score: u32) -> Self {
        match score {
            0..=10 => ComplexityRisk::Low,
            11..=20 => ComplexityRisk::Moderate,
            21..=50 => ComplexityRisk::High,
            _ => ComplexityRisk::VeryHigh,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            ComplexityRisk::Low => "Low (Simple)",
            ComplexityRisk::Moderate => "Moderate",
            ComplexityRisk::High => "High Risk",
            ComplexityRisk::VeryHigh => "Very High (Hazard)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionComplexity {
    pub function_name: String,
    pub file: String,
    pub line: u32,
    pub complexity_score: u32,
    pub decision_points: u32,
    pub lines_of_code: u32,
    pub risk: ComplexityRisk,
}

pub struct CyclomaticAnalyzer;

impl CyclomaticAnalyzer {
    /// Analyzes C/C++ source code to calculate cyclomatic complexity for each function.
    /// Uses McCabe's formula: M = Decision Points + 1.
    pub fn analyze_c_source(file: &str, content: &str) -> Vec<FunctionComplexity> {
        Self::analyze_source(file, content, SourceLanguage::C)
    }

    /// Analyzes Rust source code to calculate cyclomatic complexity for each function.
    pub fn analyze_rust_source(file: &str, content: &str) -> Vec<FunctionComplexity> {
        Self::analyze_source(file, content, SourceLanguage::Rust)
    }

    fn analyze_source(file: &str, content: &str, lang: SourceLanguage) -> Vec<FunctionComplexity> {
        let mut results = Vec::new();
        let lines: Vec<&str> = content.lines().collect();

        let mut in_function = false;
        let mut current_func_name = String::new();
        let mut current_func_start_line = 1u32;
        let mut current_decisions = 0u32;
        let mut brace_depth = 0i32;
        let mut func_brace_start = 0i32;

        for (idx, line) in lines.iter().enumerate() {
            let line_num = (idx + 1) as u32;
            let trimmed = line.trim();

            // Skip comment-only lines
            if trimmed.starts_with("//") || trimmed.starts_with("/*") || trimmed.starts_with('*') {
                continue;
            }

            if !in_function {
                if let Some(func_name) = Self::detect_function_start(trimmed, lang) {
                    in_function = true;
                    current_func_name = func_name;
                    current_func_start_line = line_num;
                    current_decisions = 0;
                    func_brace_start = brace_depth;
                }
            }

            // Count braces to track function body scope
            for c in trimmed.chars() {
                if c == '{' {
                    brace_depth += 1;
                } else if c == '}' {
                    brace_depth -= 1;
                }
            }

            if in_function {
                // Count decision points in this line
                current_decisions += Self::count_line_decisions(trimmed, lang);

                // Check if function ended
                if brace_depth <= func_brace_start
                    && (trimmed.contains('}') || trimmed.ends_with(';'))
                    && line_num > current_func_start_line
                {
                    let loc = line_num.saturating_sub(current_func_start_line) + 1;
                    let score = current_decisions + 1;
                    results.push(FunctionComplexity {
                        function_name: current_func_name.clone(),
                        file: file.to_string(),
                        line: current_func_start_line,
                        complexity_score: score,
                        decision_points: current_decisions,
                        lines_of_code: loc,
                        risk: ComplexityRisk::from_score(score),
                    });
                    in_function = false;
                }
            }
        }

        // If function spanned until end of file without final closing
        if in_function && !current_func_name.is_empty() {
            let loc = (lines.len() as u32).saturating_sub(current_func_start_line) + 1;
            let score = current_decisions + 1;
            results.push(FunctionComplexity {
                function_name: current_func_name,
                file: file.to_string(),
                line: current_func_start_line,
                complexity_score: score,
                decision_points: current_decisions,
                lines_of_code: loc,
                risk: ComplexityRisk::from_score(score),
            });
        }

        results.sort_by_key(|f| std::cmp::Reverse(f.complexity_score));
        results
    }

    fn detect_function_start(line: &str, lang: SourceLanguage) -> Option<String> {
        match lang {
            SourceLanguage::C => {
                // Match common C function patterns: `ret_type name(args) {`
                if !line.contains('(') || line.starts_with('#') || line.starts_with("typedef") {
                    return None;
                }
                let before_paren = line.split('(').next()?.trim();
                let tokens: Vec<&str> = before_paren.split_whitespace().collect();
                if tokens.len() >= 2 {
                    let name = tokens.last()?.trim_start_matches('*');
                    if !matches!(name, "if" | "while" | "for" | "switch" | "sizeof")
                        && !name.is_empty()
                    {
                        return Some(name.to_string());
                    }
                }
                None
            }
            SourceLanguage::Rust => {
                // Match `fn name(...)` or `pub fn name(...)`
                if let Some(pos) = line.find("fn ") {
                    let after_fn = &line[pos + 3..].trim_start();
                    let name = after_fn.split(['(', '<']).next()?.trim();
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
                None
            }
        }
    }

    fn count_line_decisions(line: &str, lang: SourceLanguage) -> u32 {
        let mut count = 0;
        let words: Vec<&str> = line.split_whitespace().collect();

        for word in words {
            let clean = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
            match clean {
                "if" | "while" | "for" | "case" => count += 1,
                "catch" if lang == SourceLanguage::C => count += 1,
                "match" if lang == SourceLanguage::Rust => count += 1,
                _ => {}
            }
        }

        // Logical operators contribute branch decisions
        count += line.matches("&&").count() as u32;
        count += line.matches("||").count() as u32;
        if lang == SourceLanguage::C {
            count += line.matches('?').count() as u32;
        }

        count
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourceLanguage {
    C,
    Rust,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_c_cyclomatic_complexity() {
        let code = r#"
void ProcessSensor(int val, bool enable) {
    if (enable && val > 100) {
        for (int i = 0; i < 10; i++) {
            if (val == 42) {
                return;
            }
        }
    } else if (val < 0) {
        val = 0;
    }
}
"#;
        let diags = CyclomaticAnalyzer::analyze_c_source("sensor.c", code);
        assert_eq!(diags.len(), 1);
        let fn_metric = &diags[0];
        assert_eq!(fn_metric.function_name, "ProcessSensor");
        // Decisions: if(enable && val>100) -> 2 (if, &&), for -> 1, if(val==42) -> 1, else if(val<0) -> 1 => total 5
        // Complexity score: 5 + 1 = 6 (Low risk)
        assert_eq!(fn_metric.decision_points, 5);
        assert_eq!(fn_metric.complexity_score, 6);
        assert_eq!(fn_metric.risk, ComplexityRisk::Low);
    }

    #[test]
    fn test_rust_cyclomatic_complexity() {
        let code = r#"
pub fn handle_packet(bytes: &[u8]) -> Result<(), ()> {
    if bytes.is_empty() || bytes.len() > 64 {
        return Err(());
    }
    match bytes[0] {
        0x01 => Ok(()),
        _ => Err(()),
    }
}
"#;
        let diags = CyclomaticAnalyzer::analyze_rust_source("packet.rs", code);
        assert_eq!(diags.len(), 1);
        let fn_metric = &diags[0];
        assert_eq!(fn_metric.function_name, "handle_packet");
        assert!(fn_metric.complexity_score >= 3);
        assert_eq!(fn_metric.risk, ComplexityRisk::Low);
    }
}

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinSignal {
    Reset,
    Power(String),
    Ground,
    GpioInput {
        pull: GpioPull,
    },
    GpioOutput {
        speed: GpioSpeed,
        output_type: GpioOutputType,
    },
    AlternateFunction {
        peripheral: String,
        signal: String,
        af_num: u8,
    },
    Analog {
        peripheral: String,
        channel: u8,
    },
    Unconfigured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpioPull {
    NoPull,
    PullUp,
    PullDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpioSpeed {
    Low,
    Medium,
    High,
    VeryHigh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpioOutputType {
    PushPull,
    OpenDrain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfiguredPin {
    pub pin_number: u32,
    pub pin_name: String,
    pub user_label: Option<String>,
    pub signal: PinSignal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClockTreeConfig {
    pub hse_frequency_hz: u32,
    pub hsi_frequency_hz: u32,
    pub pll_m: u32,
    pub pll_n: u32,
    pub pll_p: u32,
    pub sysclk_hz: u32,
    pub hclk_hz: u32,
    pub pclk1_hz: u32,
    pub pclk2_hz: u32,
}

impl Default for ClockTreeConfig {
    fn default() -> Self {
        Self {
            hse_frequency_hz: 8_000_000,
            hsi_frequency_hz: 16_000_000,
            pll_m: 8,
            pll_n: 336,
            pll_p: 4,
            sysclk_hz: 84_000_000,
            hclk_hz: 84_000_000,
            pclk1_hz: 42_000_000,
            pclk2_hz: 84_000_000,
        }
    }
}

pub struct PinoutManager;

impl PinoutManager {
    /// Preserves user code blocks between /* USER CODE BEGIN */ and /* USER CODE END */
    pub fn merge_generated_code(original: &str, regenerated: &str) -> String {
        let mut user_blocks = std::collections::HashMap::new();

        let mut lines = original.lines().peekable();
        while let Some(line) = lines.next() {
            if let Some(pos) = line.find("/* USER CODE BEGIN") {
                let tag = line[pos..].trim();
                let mut block_content = Vec::new();
                for inner in lines.by_ref() {
                    if inner.contains("/* USER CODE END") {
                        break;
                    }
                    block_content.push(inner);
                }
                user_blocks.insert(tag.to_string(), block_content.join("\n"));
            }
        }

        let mut out = Vec::new();
        let mut regen_lines = regenerated.lines().peekable();
        while let Some(line) = regen_lines.next() {
            out.push(line.to_string());
            if let Some(pos) = line.find("/* USER CODE BEGIN") {
                let tag = line[pos..].trim();
                if let Some(saved) = user_blocks.get(tag) {
                    if !saved.is_empty() {
                        out.push(saved.clone());
                    }
                }
                for inner in regen_lines.by_ref() {
                    if inner.contains("/* USER CODE END") {
                        out.push(inner.to_string());
                        break;
                    }
                }
            }
        }

        out.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_user_code() {
        let orig = r#"void SystemClock_Config(void) {
    /* USER CODE BEGIN 1 */
    int my_custom_var = 42;
    /* USER CODE END 1 */
}"#;

        let regen = r#"void SystemClock_Config(void) {
    /* USER CODE BEGIN 1 */
    /* USER CODE END 1 */
}"#;

        let merged = PinoutManager::merge_generated_code(orig, regen);
        assert!(merged.contains("int my_custom_var = 42;"));
    }
}

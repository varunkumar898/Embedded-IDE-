use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreDescriptor {
    pub core_id: usize,
    pub name: String,
    pub architecture: String,
    pub clock_mhz: u32,
    pub is_primary: bool,
}

pub struct MultiCoreManager;

impl MultiCoreManager {
    /// Returns the CPU cores available for a target microcontroller
    pub fn cores_for_device(chip: &str) -> Vec<CoreDescriptor> {
        let chip_upper = chip.to_uppercase();

        if chip_upper.contains("STM32H7") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Cortex-M7)".into(),
                    architecture: "ARMv7E-M (M7F)".into(),
                    clock_mhz: 480,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "Core 1 (Cortex-M4)".into(),
                    architecture: "ARMv7E-M (M4F)".into(),
                    clock_mhz: 240,
                    is_primary: false,
                },
            ]
        } else if chip_upper.contains("RT1170") || chip_upper.contains("RT1176") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Cortex-M7 @ 1GHz)".into(),
                    architecture: "ARMv7E-M (M7F)".into(),
                    clock_mhz: 1000,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "Core 1 (Cortex-M4 @ 400MHz)".into(),
                    architecture: "ARMv7E-M (M4F)".into(),
                    clock_mhz: 400,
                    is_primary: false,
                },
            ]
        } else if chip_upper.contains("LPC55S69") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Cortex-M33 TrustZone)".into(),
                    architecture: "ARMv8-M Mainline".into(),
                    clock_mhz: 150,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "Core 1 (Cortex-M33)".into(),
                    architecture: "ARMv8-M Mainline".into(),
                    clock_mhz: 150,
                    is_primary: false,
                },
            ]
        } else if chip_upper.contains("MCXN947") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Cortex-M33 Main)".into(),
                    architecture: "ARMv8-M Mainline".into(),
                    clock_mhz: 150,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "Core 1 (Cortex-M33 Coprocessor)".into(),
                    architecture: "ARMv8-M Mainline".into(),
                    clock_mhz: 150,
                    is_primary: false,
                },
            ]
        } else if chip_upper.contains("RP2040") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Cortex-M0+)".into(),
                    architecture: "ARMv6-M".into(),
                    clock_mhz: 133,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "Core 1 (Cortex-M0+)".into(),
                    architecture: "ARMv6-M".into(),
                    clock_mhz: 133,
                    is_primary: false,
                },
            ]
        } else if chip_upper.contains("ESP32") && !chip_upper.contains("ESP32-C3") && !chip_upper.contains("ESP32-C6") {
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "PRO_CPU (Protocol CPU)".into(),
                    architecture: "Xtensa Dual-Core".into(),
                    clock_mhz: 240,
                    is_primary: true,
                },
                CoreDescriptor {
                    core_id: 1,
                    name: "APP_CPU (Application CPU)".into(),
                    architecture: "Xtensa Dual-Core".into(),
                    clock_mhz: 240,
                    is_primary: false,
                },
            ]
        } else {
            // Single-core target (STM32F4, LPC1768, ESP32-C3, etc.)
            vec![
                CoreDescriptor {
                    core_id: 0,
                    name: "Core 0 (Primary CPU)".into(),
                    architecture: "Standard CPU Core".into(),
                    clock_mhz: 84,
                    is_primary: true,
                },
            ]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_multicore_mapping() {
        let h7_cores = MultiCoreManager::cores_for_device("STM32H743ZI");
        assert_eq!(h7_cores.len(), 2);
        assert_eq!(h7_cores[0].clock_mhz, 480);
        assert_eq!(h7_cores[1].clock_mhz, 240);

        let nxp_rt_cores = MultiCoreManager::cores_for_device("MIMXRT1170");
        assert_eq!(nxp_rt_cores.len(), 2);
        assert_eq!(nxp_rt_cores[0].clock_mhz, 1000);

        let rp2040_cores = MultiCoreManager::cores_for_device("RP2040");
        assert_eq!(rp2040_cores.len(), 2);

        let f4_cores = MultiCoreManager::cores_for_device("STM32F401RE");
        assert_eq!(f4_cores.len(), 1);
    }
}

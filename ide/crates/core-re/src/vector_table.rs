use crate::ReError;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VectorEntry {
    pub index: u32,
    pub name: String,
    pub address: u32,
    pub is_exception: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CortexMVectorTable {
    pub initial_sp: u32,
    pub reset_handler: u32,
    pub nmi_handler: u32,
    pub hard_fault_handler: u32,
    pub mem_manage_handler: u32,
    pub bus_fault_handler: u32,
    pub usage_fault_handler: u32,
    pub svcall_handler: u32,
    pub pendsv_handler: u32,
    pub systick_handler: u32,
    pub external_irqs: Vec<VectorEntry>,
    pub detected_base_address: u32,
}

pub struct VectorTableParser;

impl VectorTableParser {
    /// Standard Cortex-M Exception vector names (0..15)
    pub const EXCEPTION_NAMES: [&'static str; 16] = [
        "Initial SP",
        "Reset_Handler",
        "NMI_Handler",
        "HardFault_Handler",
        "MemManage_Handler",
        "BusFault_Handler",
        "UsageFault_Handler",
        "Reserved_7",
        "Reserved_8",
        "Reserved_9",
        "Reserved_10",
        "SVC_Handler",
        "DebugMon_Handler",
        "Reserved_13",
        "PendSV_Handler",
        "SysTick_Handler",
    ];

    /// Parses the vector table from raw binary image bytes
    pub fn parse(bytes: &[u8]) -> Result<CortexMVectorTable, ReError> {
        if bytes.len() < 64 {
            return Err(ReError::VectorTable(
                "Image size smaller than minimum Cortex-M vector table (64 bytes)".into(),
            ));
        }

        let read_u32 = |offset: usize| -> u32 {
            u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };

        let initial_sp = read_u32(0);
        let reset_handler = read_u32(4);

        // Sanity check: Cortex-M Thumb addresses have bit 0 set (odd address)
        if (reset_handler & 1) == 0 && reset_handler != 0 {
            // Some images might be non-Cortex-M or corrupt
        }

        // Detect base load address heuristic from Reset_Handler
        let detected_base = if (0x08000000..0x08200000).contains(&reset_handler) {
            0x08000000 // STM32 internal Flash
        } else if (0x60000000..0x62000000).contains(&reset_handler) {
            0x60000000 // NXP i.MX RT FlexSPI Flash
        } else if (0x10000000..0x10200000).contains(&reset_handler) {
            0x10000000 // RP2040 XIP Flash
        } else if (0x00000000..0x00200000).contains(&reset_handler) {
            0x00000000 // LPC / Nordic Flash at 0x0
        } else {
            reset_handler & 0xFF000000
        };

        // Parse external interrupts (IRQ 0 .. up to available bytes)
        let mut external_irqs = Vec::new();
        let max_irq_offset = bytes.len().min(64 + (64 * 4)); // up to 64 peripheral IRQs
        let mut offset = 64;
        let mut irq_idx = 0;

        let sample_irq_names = [
            "WWDG",
            "PVD",
            "TAMP_STAMP",
            "RTC_WKUP",
            "FLASH",
            "RCC",
            "EXTI0",
            "EXTI1",
            "EXTI2",
            "EXTI3",
            "EXTI4",
            "DMA1_Stream0",
            "DMA1_Stream1",
            "DMA1_Stream2",
            "DMA1_Stream3",
            "DMA1_Stream4",
            "ADC",
            "CAN1_TX",
            "CAN1_RX0",
            "TIM1_BRK",
            "TIM1_UP",
            "TIM2",
            "TIM3",
            "TIM4",
            "I2C1_EV",
            "I2C1_ER",
            "SPI1",
            "USART1",
            "USART2",
            "USART3",
            "EXTI15_10",
            "RTC_Alarm",
            "OTG_FS_WKUP",
        ];

        while offset + 4 <= max_irq_offset {
            let addr = read_u32(offset);
            if addr != 0 {
                let name = if (irq_idx as usize) < sample_irq_names.len() {
                    format!("{}_IRQHandler", sample_irq_names[irq_idx as usize])
                } else {
                    format!("IRQ{}_Handler", irq_idx)
                };

                external_irqs.push(VectorEntry {
                    index: irq_idx,
                    name,
                    address: addr,
                    is_exception: false,
                });
            }
            offset += 4;
            irq_idx += 1;
        }

        Ok(CortexMVectorTable {
            initial_sp,
            reset_handler,
            nmi_handler: read_u32(8),
            hard_fault_handler: read_u32(12),
            mem_manage_handler: read_u32(16),
            bus_fault_handler: read_u32(20),
            usage_fault_handler: read_u32(24),
            svcall_handler: read_u32(28),
            pendsv_handler: read_u32(32),
            systick_handler: read_u32(36),
            external_irqs,
            detected_base_address: detected_base,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_cortex_m_vectors_with_irqs() {
        let mut buf = vec![0u8; 128];
        buf[0..4].copy_from_slice(&0x20020000u32.to_le_bytes()); // SP
        buf[4..8].copy_from_slice(&0x08000101u32.to_le_bytes()); // Reset
        buf[12..16].copy_from_slice(&0x08000155u32.to_le_bytes()); // HardFault
        buf[36..40].copy_from_slice(&0x08000181u32.to_le_bytes()); // SysTick

        // IRQ 6 (EXTI0)
        buf[64 + (6 * 4)..64 + (6 * 4) + 4].copy_from_slice(&0x08000251u32.to_le_bytes());

        let table = VectorTableParser::parse(&buf).unwrap();
        assert_eq!(table.initial_sp, 0x20020000);
        assert_eq!(table.reset_handler, 0x08000101);
        assert_eq!(table.detected_base_address, 0x08000000);
        assert!(!table.external_irqs.is_empty());
        assert_eq!(table.external_irqs[0].name, "EXTI0_IRQHandler");
    }
}

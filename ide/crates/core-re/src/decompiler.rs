use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecompiledFunction {
    pub name: String,
    pub entry_address: u64,
    pub prototype: String,
    pub c_source: String,
    pub xrefs_to: Vec<u64>,
    pub xrefs_from: Vec<u64>,
}

pub struct DecompilerEngine;

impl DecompilerEngine {
    /// Generates sample decompiled C functions for STM32 firmware
    pub fn sample_decompiled_stm32_functions() -> Vec<DecompiledFunction> {
        vec![
            DecompiledFunction {
                name: "main".into(),
                entry_address: 0x08000100,
                prototype: "int main(void)".into(),
                c_source: r#"int main(void)
{
    /* SVD Peripheral Type Applied: RCC_TypeDef at 0x40023800 */
    RCC->AHB1ENR |= 0x1; /* Enable GPIOA clock */

    /* User LED Toggle Loop */
    while (1) {
        ticks++;
        for (int i = 0; i < 500000; i++) {
            __nop();
        }
    }
    return 0;
}"#
                .into(),
                xrefs_to: vec![0x08000004], // Called by Reset_Handler
                xrefs_from: vec![0x40023830, 0x08000120],
            },
            DecompiledFunction {
                name: "SysTick_Handler".into(),
                entry_address: 0x08000120,
                prototype: "void SysTick_Handler(void)".into(),
                c_source: r#"void SysTick_Handler(void)
{
    ticks++;
    return;
}"#
                .into(),
                xrefs_to: vec![0x0800003C],   // Vector table slot 15
                xrefs_from: vec![0x20000004], // ticks global
            },
            DecompiledFunction {
                name: "HardFault_Handler".into(),
                entry_address: 0x08000180,
                prototype: "void HardFault_Handler(void)".into(),
                c_source: r#"void HardFault_Handler(void)
{
    /* Trapped in infinite loop */
    while (1) {
        /* Hang target */
    }
}"#
                .into(),
                xrefs_to: vec![0x0800000C], // Vector table slot 3
                xrefs_from: vec![],
            },
        ]
    }
}

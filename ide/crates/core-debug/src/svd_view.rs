use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SvdField {
    pub name: String,
    pub bit_range: String, // e.g. "[1:0]"
    pub value: u32,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SvdRegister {
    pub name: String,
    pub offset: u32,
    pub address: u32,
    pub value: u32,
    pub fields: Vec<SvdField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SvdPeripheral {
    pub name: String,
    pub base_address: u32,
    pub description: String,
    pub registers: Vec<SvdRegister>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveExpression {
    pub id: u32,
    pub expression: String,
    pub value: String,
    pub type_name: String,
    pub address: Option<u32>,
    pub changed: bool,
}

pub struct SvdTreeGenerator;

impl SvdTreeGenerator {
    /// Generates sample STM32 SVD peripheral registers (GPIOA, RCC, USART1)
    pub fn generate_stm32_sample() -> Vec<SvdPeripheral> {
        vec![
            SvdPeripheral {
                name: "GPIOA".into(),
                base_address: 0x40020000,
                description: "General-Purpose I/O Port A".into(),
                registers: vec![
                    SvdRegister {
                        name: "MODER".into(),
                        offset: 0x00,
                        address: 0x40020000,
                        value: 0x00000400, // Pin 5 is output (0b01)
                        fields: vec![
                            SvdField {
                                name: "MODER5".into(),
                                bit_range: "[11:10]".into(),
                                value: 1,
                                description: "01: General purpose output mode (LED)".into(),
                            },
                            SvdField {
                                name: "MODER0".into(),
                                bit_range: "[1:0]".into(),
                                value: 0,
                                description: "00: Input mode (User Button)".into(),
                            },
                        ],
                    },
                    SvdRegister {
                        name: "ODR".into(),
                        offset: 0x14,
                        address: 0x40020014,
                        value: 0x00000020, // Pin 5 is High (LED ON)
                        fields: vec![
                            SvdField {
                                name: "ODR5".into(),
                                bit_range: "[5]".into(),
                                value: 1,
                                description: "Port output data bit 5: HIGH".into(),
                            },
                        ],
                    },
                ],
            },
            SvdPeripheral {
                name: "RCC".into(),
                base_address: 0x40023800,
                description: "Reset and Clock Control".into(),
                registers: vec![
                    SvdRegister {
                        name: "AHB1ENR".into(),
                        offset: 0x30,
                        address: 0x40023830,
                        value: 0x00000001, // GPIOA clock enabled
                        fields: vec![
                            SvdField {
                                name: "GPIOAEN".into(),
                                bit_range: "[0]".into(),
                                value: 1,
                                description: "1: GPIOA clock enabled".into(),
                            },
                        ],
                    },
                ],
            },
        ]
    }
}

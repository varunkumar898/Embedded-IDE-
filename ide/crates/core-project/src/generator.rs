use crate::config::{Framework, Language, ProjectConfig, ProjectError, TargetMcu, TargetVendor};
use camino::{Utf8Path, Utf8PathBuf};
use std::fs;

#[derive(Debug, Clone)]
pub struct ProjectTemplateOptions {
    pub name: String,
    pub language: Language,
    pub framework: Framework,
    pub target: TargetMcu,
    pub output_dir: Utf8PathBuf,
}

pub fn generate_project_with_linker(
    opts: &ProjectTemplateOptions,
    custom_linker_path: Option<&str>,
) -> Result<ProjectConfig, ProjectError> {
    let config = generate_project(opts)?;
    if let Some(custom_path) = custom_linker_path {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            let content = fs::read_to_string(trimmed)?;
            let ld_file = opts.output_dir.join("linker.ld");
            fs::write(ld_file.as_std_path(), content)?;
        }
    }
    Ok(config)
}

pub fn generate_project(opts: &ProjectTemplateOptions) -> Result<ProjectConfig, ProjectError> {
    let project_dir = &opts.output_dir;
    fs::create_dir_all(project_dir.as_std_path())?;

    let src_dir = project_dir.join("src");
    fs::create_dir_all(src_dir.as_std_path())?;

    let mut config = ProjectConfig::default_for(
        &opts.name,
        opts.target.clone(),
        opts.language,
        opts.framework,
    );
    config.project_dir = Some(project_dir.to_path_buf());

    // Save project configuration: <name>.ide.toml
    let project_file = project_dir.join(format!("{}.ide.toml", opts.name));
    fs::write(project_file.as_std_path(), config.to_toml()?)?;

    match opts.language {
        Language::C | Language::Cpp => {
            generate_c_cpp_skeleton(opts, project_dir, &src_dir)?;
        }
        Language::Rust => {
            generate_rust_skeleton(opts, project_dir, &src_dir)?;
        }
    }

    Ok(config)
}

fn generate_c_cpp_skeleton(
    opts: &ProjectTemplateOptions,
    project_dir: &Utf8Path,
    src_dir: &Utf8Path,
) -> Result<(), ProjectError> {
    let ext = if opts.language == Language::Cpp {
        "cpp"
    } else {
        "c"
    };
    let main_file = src_dir.join(format!("main.{}", ext));

    let is_blue_pill = opts.target.part_number == "STM32F103C8";
    let is_f030 = opts.target.part_number == "STM32F030R8" || opts.target.family == "STM32F0";

    let main_code = if is_f030 {
        r#"/**
 * STM32F030R8 Nucleo-64 User LED Blink
 * Target: ARM Cortex-M0 (thumbv6m-none-eabi)
 * Flash: 64 KB at 0x08000000 | RAM: 8 KB at 0x20000000
 *
 * Hardware connections:
 * - Nucleo User LED (LD2): PA5 (Active HIGH: HIGH = ON, LOW = OFF)
 *
 * Timing constants:
 * - LED_ON_MS  = 5000 (5 seconds ON)
 * - LED_OFF_MS = 2000 (2 seconds OFF)
 */

#include <stdint.h>
#include <stdbool.h>

#define LED_ON_MS   5000
#define LED_OFF_MS  2000

/* STM32F0 RCC & GPIOA Registers */
#define RCC_BASE            0x40021000UL
#define RCC_AHBENR          (*(volatile uint32_t *)(RCC_BASE + 0x14))
#define RCC_AHBENR_IOPAEN   (1UL << 17)

#define GPIOA_BASE          0x48000000UL
#define GPIOA_MODER         (*(volatile uint32_t *)(GPIOA_BASE + 0x00))
#define GPIOA_BSRR          (*(volatile uint32_t *)(GPIOA_BASE + 0x18))

/* Delay function calibrated for 8 MHz default HSI clock */
static void delay_ms(volatile uint32_t ms) {
    while (ms > 0) {
        volatile uint32_t count = 2000;
        while (count > 0) {
            __asm__ volatile ("nop");
            count--;
        }
        ms--;
    }
}

static void init_led(void) {
    /* 1. Enable GPIOA peripheral clock on AHB */
    RCC_AHBENR |= RCC_AHBENR_IOPAEN;

    /* 2. Configure PA5 as general purpose output (MODER5[1:0] = 01b) */
    GPIOA_MODER &= ~(0x3UL << (5 * 2));
    GPIOA_MODER |=  (0x1UL << (5 * 2));
}

static inline void led_on(void) {
    GPIOA_BSRR = (1UL << 5);         /* Bit 5 sets PA5 HIGH (LED ON) */
}

static inline void led_off(void) {
    GPIOA_BSRR = (1UL << (5 + 16));   /* Bit 21 resets PA5 LOW (LED OFF) */
}

int main(void) {
    init_led();

    while (1) {
        led_on();
        delay_ms(LED_ON_MS);

        led_off();
        delay_ms(LED_OFF_MS);
    }
    return 0;
}
"#
        .to_string()
    } else if is_blue_pill {
        r#"/**
 * STM32F103C8 (Blue Pill) Bare-Metal Firmware
 *
 * Target: Cortex-M3 (thumbv7m-none-eabi, no FPU)
 * Flash: 64 KB at 0x08000000 | RAM: 20 KB at 0x20000000
 *
 * Hardware connections:
 * - Onboard LED: PC13 (Active LOW: LOW = ON, HIGH = OFF)
 * - USART1 TX: PA9 (115200 8N1)
 * - USART1 RX: PA10 (115200 8N1)
 *
 * Reference: ST RM0008 Reference Manual
 */

#include <stdint.h>
#include <stdbool.h>

#define RCC_BASE            0x40021000UL
#define RCC_APB2ENR         (*(volatile uint32_t *)(RCC_BASE + 0x18))
#define RCC_APB2ENR_IOPAEN  (1UL << 2)
#define RCC_APB2ENR_IOPCEN  (1UL << 4)
#define RCC_APB2ENR_USART1EN (1UL << 14)

#define GPIOA_BASE          0x40010800UL
#define GPIOA_CRH           (*(volatile uint32_t *)(GPIOA_BASE + 0x04))

#define GPIOC_BASE          0x40011000UL
#define GPIOC_CRH           (*(volatile uint32_t *)(GPIOC_BASE + 0x04))
#define GPIOC_BSRR          (*(volatile uint32_t *)(GPIOC_BASE + 0x10))

#define USART1_BASE         0x40013800UL
#define USART1_SR           (*(volatile uint32_t *)(USART1_BASE + 0x00))
#define USART1_DR           (*(volatile uint32_t *)(USART1_BASE + 0x04))
#define USART1_BRR          (*(volatile uint32_t *)(USART1_BASE + 0x08))
#define USART1_CR1          (*(volatile uint32_t *)(USART1_BASE + 0x0C))

#define USART_SR_TXE        (1UL << 7)
#define USART_SR_RXNE       (1UL << 5)
#define USART_CR1_UE        (1UL << 13)
#define USART_CR1_TE        (1UL << 3)
#define USART_CR1_RE        (1UL << 2)

static void delay_cycles(volatile uint32_t cycles) {
    while (cycles > 0) {
        __asm__ volatile ("nop");
        cycles--;
    }
}

static void usart1_putc(char c) {
    while (!(USART1_SR & USART_SR_TXE)) {}
    USART1_DR = (uint32_t)c;
}

static void usart1_puts(const char *str) {
    while (*str) {
        usart1_putc(*str++);
    }
}

static void init_hardware(void) {
    RCC_APB2ENR |= (RCC_APB2ENR_IOPCEN | RCC_APB2ENR_IOPAEN | RCC_APB2ENR_USART1EN);
    GPIOC_CRH &= ~(0xFUL << 20);
    GPIOC_CRH |=  (0x2UL << 20);
    GPIOC_BSRR = (1UL << 13);

    GPIOA_CRH &= ~((0xFUL << 4) | (0xFUL << 8));
    GPIOA_CRH |=  ((0xBUL << 4) | (0x4UL << 8));

    USART1_BRR = 0x45;
    USART1_CR1 = (USART_CR1_UE | USART_CR1_TE | USART_CR1_RE);
}

int main(void) {
    init_hardware();
    usart1_puts("STM32F103C8 Blue Pill Initialized\r\n");

    while (1) {
        GPIOC_BSRR = (1UL << 29); // LED ON (active low)
        delay_cycles(400000);
        GPIOC_BSRR = (1UL << 13); // LED OFF
        delay_cycles(400000);
        usart1_puts("HELLO\r\n");
    }
    return 0;
}
"#
        .to_string()
    } else {
        match opts.target.vendor {
            TargetVendor::Stm32 => format!(
                r#"/*
 * Embedded IDE Generated Project: {}
 * Target: {} ({})
 */
#include <stdint.h>
#include <stdbool.h>

static volatile uint32_t counter = 0;

void SysTick_Handler(void) {{
    counter++;
}}

int main(void) {{
    /* Setup LED GPIO and clock */
    while (1) {{
        counter++;
        for (volatile int i = 0; i < 100000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
                opts.name, opts.target.part_number, opts.target.core
            ),
            TargetVendor::Nxp => format!(
                r#"/*
 * Embedded IDE Generated Project: {}
 * Target: NXP {} ({})
 */
#include <stdint.h>

int main(void) {{
    volatile uint32_t tick = 0;
    while (1) {{
        tick++;
        for (volatile int i = 0; i < 100000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
                opts.name, opts.target.part_number, opts.target.core
            ),
            TargetVendor::Espressif => format!(
                r#"/*
 * Embedded IDE Generated Project: {}
 * Target: ESP32 ({})
 */
#include <stdio.h>

void app_main(void) {{
    printf("Embedded IDE: ESP32 Boot OK!\n");
    while (1) {{
        /* Loop */
    }}
}}
"#,
                opts.name, opts.target.part_number
            ),
            TargetVendor::RaspberryPi => format!(
                r#"/*
 * Embedded IDE Generated Project: {}
 * Target: Raspberry Pi {} ({})
 */
#include <stdint.h>

int main(void) {{
    /* RP2040 Dual Core M0+ entry */
    volatile uint32_t count = 0;
    while (1) {{
        count++;
        for (volatile int i = 0; i < 50000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
                opts.name, opts.target.part_number, opts.target.core
            ),
            TargetVendor::Nordic => format!(
                r#"/*
 * Embedded IDE Generated Project: {}
 * Target: Nordic {} ({})
 */
#include <stdint.h>

int main(void) {{
    /* nRF52840 System Init */
    volatile uint32_t ticks = 0;
    while (1) {{
        ticks++;
    }}
    return 0;
}}
"#,
                opts.name, opts.target.part_number, opts.target.core
            ),
            _ => format!(
                r#"/* Embedded IDE Project: {} */
#include <stdint.h>

int main(void) {{
    volatile uint32_t loop = 0;
    while (1) {{
        loop++;
    }}
    return 0;
}}
"#,
                opts.name
            ),
        }
    };

    fs::write(main_file.as_std_path(), main_code)?;

    if is_f030 {
        let startup_file = src_dir.join("startup_stm32f030x8.s");
        let startup_code = r#"  .syntax unified
  .cpu cortex-m0
  .fpu softvfp
  .thumb

.global g_pfnVectors
.global Default_Handler
.global Reset_Handler

  .section .text.Reset_Handler
  .weak Reset_Handler
  .type Reset_Handler, %function
Reset_Handler:
  ldr r0, =_estack
  mov sp, r0
  ldr r0, =_sdata
  ldr r1, =_edata
  ldr r2, =_sidata
  movs r3, #0
  b LoopCopyDataInit

CopyDataInit:
  ldr r4, [r2, r3]
  str r4, [r0, r3]
  adds r3, r3, #4

LoopCopyDataInit:
  adds r4, r0, r3
  cmp r4, r1
  bcc CopyDataInit

  ldr r2, =_sbss
  ldr r4, =_ebss
  movs r3, #0
  b LoopFillZerobss

FillZerobss:
  str  r3, [r2]
  adds r2, r2, #4

LoopFillZerobss:
  cmp r2, r4
  bcc FillZerobss

  bl main
  bx lr

  .section .text.Default_Handler,"ax",%progbits
Default_Handler:
Infinite_Loop:
  b Infinite_Loop

  .section .isr_vector,"a",%progbits
  .type g_pfnVectors, %object
g_pfnVectors:
  .word _estack
  .word Reset_Handler
  .word Default_Handler
  .word Default_Handler
  .word 0
  .word 0
  .word 0
  .word 0
  .word 0
  .word 0
  .word 0
  .word Default_Handler
  .word 0
  .word 0
  .word Default_Handler
  .word Default_Handler
  /* STM32F0 External Interrupts */
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
"#;
        fs::write(startup_file.as_std_path(), startup_code)?;

        let ld_file = project_dir.join("linker.ld");
        let ld_code = r#"ENTRY(Reset_Handler)

MEMORY
{
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 64K
    RAM   (xrw) : ORIGIN = 0x20000000, LENGTH = 8K
}

_estack = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
    .isr_vector :
    {
        . = ALIGN(4);
        KEEP(*(.isr_vector))
        . = ALIGN(4);
    } > FLASH

    .text :
    {
        . = ALIGN(4);
        *(.text)
        *(.text*)
        *(.rodata)
        *(.rodata*)
        . = ALIGN(4);
        _etext = .;
    } > FLASH

    _sidata = LOADADDR(.data);

    .data :
    {
        . = ALIGN(4);
        _sdata = .;
        *(.data)
        *(.data*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT> FLASH

    .bss :
    {
        . = ALIGN(4);
        _sbss = .;
        __bss_start__ = _sbss;
        *(.bss)
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        _ebss = .;
        __bss_end__ = _ebss;
    } > RAM
}
"#;
        fs::write(ld_file.as_std_path(), ld_code)?;

        let cmake_file = project_dir.join("CMakeLists.txt");
        let cmake_content = format!(
            r#"cmake_minimum_required(VERSION 3.20)
project({name} LANGUAGES C ASM)

set(CMAKE_C_STANDARD 11)

add_executable({name}
    src/main.c
    src/startup_stm32f030x8.s
)

target_include_directories({name} PRIVATE
    src
)

target_link_options({name} PRIVATE
    -T ${{CMAKE_CURRENT_SOURCE_DIR}}/linker.ld
    -Wl,-Map=${{CMAKE_CURRENT_BINARY_DIR}}/{name}.map
)

add_custom_command(TARGET {name} POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:{name}> ${{CMAKE_CURRENT_BINARY_DIR}}/{name}.bin
    COMMENT "Generating raw binary {name}.bin"
)
"#,
            name = opts.name,
        );
        fs::write(cmake_file.as_std_path(), cmake_content)?;
        return Ok(());
    }

    if is_cortex_m_core(&opts.target.core) {
        write_cortex_m_project(opts, project_dir, src_dir, ext)?;
        return Ok(());
    }

    if is_blue_pill {
        let startup_file = src_dir.join("startup_stm32f103c8.s");
        let startup_code = r#"  .syntax unified
  .cpu cortex-m3
  .fpu softvfp
  .thumb

.global g_pfnVectors
.global Default_Handler
.global Reset_Handler

  .section .text.Reset_Handler
  .weak Reset_Handler
  .type Reset_Handler, %function
Reset_Handler:
  ldr r0, =_estack
  mov sp, r0
  ldr r0, =_sdata
  ldr r1, =_edata
  ldr r2, =_sidata
  movs r3, #0
  b LoopCopyDataInit

CopyDataInit:
  ldr r4, [r2, r3]
  str r4, [r0, r3]
  adds r3, r3, #4

LoopCopyDataInit:
  adds r4, r0, r3
  cmp r4, r1
  bcc CopyDataInit

  ldr r2, =_sbss
  ldr r4, =_ebss
  movs r3, #0
  b LoopFillZerobss

FillZerobss:
  str  r3, [r2]
  adds r2, r2, #4

LoopFillZerobss:
  cmp r2, r4
  bcc FillZerobss

  bl main
  bx lr

  .section .text.Default_Handler,"ax",%progbits
Default_Handler:
Infinite_Loop:
  b Infinite_Loop

  .section .isr_vector,"a",%progbits
  .type g_pfnVectors, %object
g_pfnVectors:
  .word _estack
  .word Reset_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word 0
  .word 0
  .word 0
  .word 0
  .word Default_Handler
  .word Default_Handler
  .word 0
  .word Default_Handler
  .word Default_Handler
"#;
        fs::write(startup_file.as_std_path(), startup_code)?;

        let ld_file = project_dir.join("linker.ld");
        let ld_code = r#"ENTRY(Reset_Handler)

MEMORY
{
    FLASH (rx)  : ORIGIN = 0x08000000, LENGTH = 64K
    RAM   (xrw) : ORIGIN = 0x20000000, LENGTH = 20K
}

_estack = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
    .isr_vector :
    {
        . = ALIGN(4);
        KEEP(*(.isr_vector))
        . = ALIGN(4);
    } > FLASH

    .text :
    {
        . = ALIGN(4);
        *(.text)
        *(.text*)
        *(.rodata)
        *(.rodata*)
        . = ALIGN(4);
        _etext = .;
    } > FLASH

    _sidata = LOADADDR(.data);

    .data :
    {
        . = ALIGN(4);
        _sdata = .;
        *(.data)
        *(.data*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT> FLASH

    .bss :
    {
        . = ALIGN(4);
        _sbss = .;
        __bss_start__ = _sbss;
        *(.bss)
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        _ebss = .;
        __bss_end__ = _ebss;
    } > RAM
}
"#;
        fs::write(ld_file.as_std_path(), ld_code)?;
    }

    // CMakeLists.txt
    let cmake_file = project_dir.join("CMakeLists.txt");
    let cmake_content = format!(
        r#"cmake_minimum_required(VERSION 3.20)
project({name} LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable({name}
    src/main.{ext}
)

target_include_directories({name} PRIVATE
    src
)
"#,
        name = opts.name,
        ext = ext
    );
    fs::write(cmake_file.as_std_path(), cmake_content)?;

    Ok(())
}

fn is_cortex_m_core(core: &str) -> bool {
    core.contains("Cortex-M")
}

fn cortex_m_cpu_directive(core: &str) -> &'static str {
    if core.contains("Cortex-M0+") {
        "cortex-m0plus"
    } else if core.contains("Cortex-M0") {
        "cortex-m0"
    } else if core.contains("Cortex-M23") {
        "cortex-m23"
    } else if core.contains("Cortex-M33") {
        "cortex-m33"
    } else if core.contains("Cortex-M55") {
        "cortex-m55"
    } else if core.contains("Cortex-M3") {
        "cortex-m3"
    } else if core.contains("Cortex-M7") {
        "cortex-m7"
    } else {
        "cortex-m4"
    }
}

fn cortex_m_startup(core: &str) -> String {
    let cpu = cortex_m_cpu_directive(core);
    let mut external_vectors = String::new();
    for _ in 0..96 {
        external_vectors.push_str("  .word Default_Handler\n");
    }
    const TEMPLATE: &str = r#"  .syntax unified
  .cpu __CPU__
  .fpu softvfp
  .thumb

.global g_pfnVectors
.global Default_Handler
.global Reset_Handler

  .section .text.Reset_Handler
  .weak Reset_Handler
  .type Reset_Handler, %function
Reset_Handler:
  ldr r0, =_estack
  mov sp, r0
  ldr r0, =_sdata
  ldr r1, =_edata
  ldr r2, =_sidata
  movs r3, #0
  b LoopCopyDataInit

CopyDataInit:
  ldr r4, [r2, r3]
  str r4, [r0, r3]
  adds r3, r3, #4

LoopCopyDataInit:
  adds r4, r0, r3
  cmp r4, r1
  bcc CopyDataInit

  ldr r2, =_sbss
  ldr r4, =_ebss
  movs r3, #0
  b LoopFillZerobss

FillZerobss:
  str  r3, [r2]
  adds r2, r2, #4

LoopFillZerobss:
  cmp r2, r4
  bcc FillZerobss

  bl main
  bx lr

  .section .text.Default_Handler,"ax",%progbits
Default_Handler:
Infinite_Loop:
  b Infinite_Loop

  .section .isr_vector,"a",%progbits
  .type g_pfnVectors, %object
g_pfnVectors:
  .word _estack
  .word Reset_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word Default_Handler
  .word 0
  .word 0
  .word 0
  .word 0
  .word Default_Handler
  .word Default_Handler
  .word 0
  .word Default_Handler
  .word Default_Handler
__EXTERNAL_VECTORS__
"#;
    TEMPLATE
        .replace("__CPU__", cpu)
        .replace("__EXTERNAL_VECTORS__", &external_vectors)
}

fn cortex_m_linker(target: &TargetMcu) -> String {
    let flash_kb = (target.flash_bytes / 1024).max(1);
    let ram_kb = (target.ram_bytes / 1024).max(1);
    let flash_origin: u64 = match target.vendor {
        TargetVendor::Stm32 | TargetVendor::GigaDevice => 0x0800_0000,
        TargetVendor::Nxp if target.family.contains("i.MX RT") => 0x6000_0000,
        TargetVendor::Infineon => 0x0C00_0000,
        _ => 0x0000_0000,
    };
    const TEMPLATE: &str = r#"/* Auto-generated linker script for a Cortex-M target. */
ENTRY(Reset_Handler)

MEMORY
{
    FLASH (rx)  : ORIGIN = __FLASH_ORIGIN__, LENGTH = __FLASH_KB__K
    RAM   (xrw) : ORIGIN = 0x20000000, LENGTH = __RAM_KB__K
}

_estack = ORIGIN(RAM) + LENGTH(RAM);

SECTIONS
{
    .isr_vector :
    {
        . = ALIGN(4);
        KEEP(*(.isr_vector))
        . = ALIGN(4);
    } > FLASH

    .text :
    {
        . = ALIGN(4);
        *(.text)
        *(.text*)
        *(.rodata)
        *(.rodata*)
        . = ALIGN(4);
        _etext = .;
    } > FLASH

    _sidata = LOADADDR(.data);

    .data :
    {
        . = ALIGN(4);
        _sdata = .;
        *(.data)
        *(.data*)
        . = ALIGN(4);
        _edata = .;
    } > RAM AT> FLASH

    .bss :
    {
        . = ALIGN(4);
        _sbss = .;
        __bss_start__ = _sbss;
        *(.bss)
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        _ebss = .;
        __bss_end__ = _ebss;
    } > RAM
}
"#;
    TEMPLATE
        .replace("__FLASH_ORIGIN__", &format!("{flash_origin:#010X}"))
        .replace("__FLASH_KB__", &flash_kb.to_string())
        .replace("__RAM_KB__", &ram_kb.to_string())
}

fn write_cortex_m_project(
    opts: &ProjectTemplateOptions,
    project_dir: &Utf8Path,
    src_dir: &Utf8Path,
    ext: &str,
) -> Result<(), ProjectError> {
    let startup_file = src_dir.join("startup_cortex_m.s");
    fs::write(
        startup_file.as_std_path(),
        cortex_m_startup(&opts.target.core),
    )?;

    let ld_file = project_dir.join("linker.ld");
    fs::write(ld_file.as_std_path(), cortex_m_linker(&opts.target))?;

    let cmake_file = project_dir.join("CMakeLists.txt");
    let cmake_content = format!(
        r#"cmake_minimum_required(VERSION 3.20)
project({name} LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable({name}
    src/main.{ext}
    src/startup_cortex_m.s
)

target_include_directories({name} PRIVATE
    src
)

target_link_options({name} PRIVATE
    -T ${{CMAKE_CURRENT_SOURCE_DIR}}/linker.ld
    -Wl,-Map=${{CMAKE_CURRENT_BINARY_DIR}}/{name}.map
)

add_custom_command(TARGET {name} POST_BUILD
    COMMAND arm-none-eabi-objcopy -O binary $<TARGET_FILE:{name}> ${{CMAKE_CURRENT_BINARY_DIR}}/{name}.bin
    COMMENT "Generating raw binary {name}.bin"
)
"#,
        name = opts.name,
        ext = ext
    );
    fs::write(cmake_file.as_std_path(), cmake_content)?;

    Ok(())
}

fn generate_rust_skeleton(
    opts: &ProjectTemplateOptions,
    project_dir: &Utf8Path,
    src_dir: &Utf8Path,
) -> Result<(), ProjectError> {
    let main_file = src_dir.join("main.rs");
    let main_code = format!(
        r#"//! Embedded IDE Firmware: {name}
//! Target: {part} ({core})

#![no_std]
#![no_main]

use core::panic::PanicInfo;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {{
    loop {{}}
}}

#[no_mangle]
pub extern "C" fn main() -> ! {{
    let mut counter: u32 = 0;
    loop {{
        counter = counter.wrapping_add(1);
        cortex_m::asm::nop();
    }}
}}
"#,
        name = opts.name,
        part = opts.target.part_number,
        core = opts.target.core
    );
    fs::write(main_file.as_std_path(), main_code)?;

    // Cargo.toml
    let cargo_file = project_dir.join("Cargo.toml");
    let cargo_content = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
cortex-m = "0.7"
cortex-m-rt = "0.7"

[profile.dev]
opt-level = 0
debug = true

[profile.release]
opt-level = "s"
lto = true
"#,
        name = opts.name
    );
    fs::write(cargo_file.as_std_path(), cargo_content)?;

    // memory.x linker map
    let memory_x_file = project_dir.join("memory.x");
    let flash_kb = opts.target.flash_bytes / 1024;
    let ram_kb = opts.target.ram_bytes / 1024;
    let memory_x_content = format!(
        r#"MEMORY
{{
  FLASH : ORIGIN = 0x08000000, LENGTH = {flash_kb}K
  RAM   : ORIGIN = 0x20000000, LENGTH = {ram_kb}K
}}
"#
    );
    fs::write(memory_x_file.as_std_path(), memory_x_content)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_generate_c_project() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-c-proj".into(),
            language: Language::C,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        let cfg = generate_project(&opts).expect("generate project");
        assert_eq!(cfg.name, "test-c-proj");
        assert!(dir.path().join("src/main.c").exists());
        assert!(dir.path().join("CMakeLists.txt").exists());
        assert!(dir.path().join("test-c-proj.ide.toml").exists());

        let startup = std::fs::read_to_string(dir.path().join("src/startup_cortex_m.s")).unwrap();
        assert!(startup.contains(".cpu cortex-m4"));
        assert!(startup.contains("g_pfnVectors"));
        assert!(startup.contains("Reset_Handler"));

        let linker = std::fs::read_to_string(dir.path().join("linker.ld")).unwrap();
        assert!(linker.contains("ORIGIN = 0x08000000"));
        assert!(linker.contains("LENGTH = 512K"));
        assert!(linker.contains("LENGTH = 96K"));

        let cmake = std::fs::read_to_string(dir.path().join("CMakeLists.txt")).unwrap();
        assert!(cmake.contains("src/startup_cortex_m.s"));
        assert!(cmake.contains("linker.ld"));
        assert!(cmake.contains("arm-none-eabi-objcopy"));
    }

    #[test]
    fn test_generate_cortex_m_project_for_non_stm32_vendor() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            device_key: Some("mimxrt1062".into()),
            vendor: TargetVendor::Nxp,
            family: "i.MX RT".into(),
            part_number: "MIMXRT1062".into(),
            core: "Cortex-M7".into(),
            flash_bytes: 8192 * 1024,
            ram_bytes: 1024 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-cortex-m-nxp".into(),
            language: Language::C,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        generate_project(&opts).expect("generate project");
        let startup = std::fs::read_to_string(dir.path().join("src/startup_cortex_m.s")).unwrap();
        assert!(startup.contains(".cpu cortex-m7"));
        let linker = std::fs::read_to_string(dir.path().join("linker.ld")).unwrap();
        assert!(linker.contains("ORIGIN = 0x60000000"));
        assert!(linker.contains("LENGTH = 8192K"));
    }

    #[test]
    fn test_generate_non_cortex_m_project_keeps_simple_cmake() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            device_key: Some("esp32".into()),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            part_number: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            flash_bytes: 4 * 1024 * 1024,
            ram_bytes: 520 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-esp32".into(),
            language: Language::C,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        generate_project(&opts).expect("generate project");
        assert!(!dir.path().join("src/startup_cortex_m.s").exists());
        let cmake = std::fs::read_to_string(dir.path().join("CMakeLists.txt")).unwrap();
        assert!(cmake.contains("src/main.c"));
    }

    #[test]
    fn test_generate_rust_project() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            device_key: Some("mimxrt1062".into()),
            vendor: TargetVendor::Nxp,
            family: "i.MX RT".into(),
            part_number: "MIMXRT1062".into(),
            core: "Cortex-M7".into(),
            flash_bytes: 8192 * 1024,
            ram_bytes: 1024 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-rust-nxp".into(),
            language: Language::Rust,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        let cfg = generate_project(&opts).expect("generate rust project");
        assert_eq!(cfg.name, "test-rust-nxp");
        assert!(dir.path().join("src/main.rs").exists());
        assert!(dir.path().join("Cargo.toml").exists());
        assert!(dir.path().join("memory.x").exists());
    }

    #[test]
    fn test_generate_stm32f030r8_project() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            device_key: Some("stm32f030r8".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F0".into(),
            part_number: "STM32F030R8".into(),
            core: "Cortex-M0".into(),
            flash_bytes: 64 * 1024,
            ram_bytes: 8 * 1024,
            svd_file: Some("STM32F030.svd".into()),
        };

        let opts = ProjectTemplateOptions {
            name: "f030_blink".into(),
            language: Language::C,
            framework: Framework::Stm32CubeHal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        let cfg = generate_project(&opts).expect("generate project");
        assert_eq!(cfg.name, "f030_blink");
        assert!(dir.path().join("src/main.c").exists());
        assert!(dir.path().join("src/startup_stm32f030x8.s").exists());
        assert!(dir.path().join("linker.ld").exists());
        assert!(dir.path().join("CMakeLists.txt").exists());
        assert!(dir.path().join("f030_blink.ide.toml").exists());

        // Verify main.c contains PA5 user LED and LED_ON_MS/LED_OFF_MS constants
        let main_c = std::fs::read_to_string(dir.path().join("src/main.c")).unwrap();
        assert!(main_c.contains("LED_ON_MS   5000"));
        assert!(main_c.contains("LED_OFF_MS  2000"));
        assert!(main_c.contains("PA5"));
        assert!(!main_c.contains("stm32f4"));
        assert!(!main_c.contains("Cortex-M4"));

        // Verify linker script has 64K flash and 8K RAM
        let ld = std::fs::read_to_string(dir.path().join("linker.ld")).unwrap();
        assert!(ld.contains("LENGTH = 64K"));
        assert!(ld.contains("LENGTH = 8K"));

        // Verify startup has cortex-m0
        let startup =
            std::fs::read_to_string(dir.path().join("src/startup_stm32f030x8.s")).unwrap();
        assert!(startup.contains(".cpu cortex-m0"));
    }
}

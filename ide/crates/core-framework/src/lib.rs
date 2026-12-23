use core_project::{Language, TargetVendor};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FrameworkKind {
    BareMetalCmsis,
    Stm32CubeHal,
    Stm32CubeLl,
    Arduino,
    EspIdf,
    Zephyr,
    FreeRtosStandalone,
    PicoSdk,
    McuxpressoSdk,
    RustEmbassy,
    RustRtic,
    RustCortexM,
    MicroPython,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FrameworkCapability {
    pub kind: FrameworkKind,
    pub display_name: &'static str,
    pub supported_families: &'static [&'static str],
    pub build_system: &'static str,
    pub toolchain_requirement: &'static str,
    pub default_entry_file: &'static str,
    pub project_template_dir: &'static str,
    pub flash_method: &'static str,
    pub debug_method: &'static str,
    pub description: &'static str,
}

impl FrameworkCapability {
    pub fn all() -> &'static [FrameworkCapability] {
        &[
            FrameworkCapability {
                kind: FrameworkKind::Stm32CubeHal,
                display_name: "STM32Cube HAL (ST Hardware Abstraction)",
                supported_families: &["STM32F0", "STM32F1", "STM32F2", "STM32F3", "STM32F4", "STM32F7", "STM32H7", "STM32G0", "STM32G4", "STM32L0", "STM32L4", "STM32L5", "STM32U5", "STM32WB", "STM32WL"],
                build_system: "CMake + Ninja",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "Core/Src/main.c",
                project_template_dir: "templates/stm32cube_hal",
                flash_method: "ST-LINK / probe-rs",
                debug_method: "SWD (probe-rs / OpenOCD)",
                description: "Standard STM32Cube HAL initialization, SysTick timebase, and peripheral handles.",
            },
            FrameworkCapability {
                kind: FrameworkKind::Stm32CubeLl,
                display_name: "STM32Cube LL (Low-Layer Drivers)",
                supported_families: &["STM32F0", "STM32F1", "STM32F2", "STM32F3", "STM32F4", "STM32F7", "STM32H7", "STM32G0", "STM32G4", "STM32L0", "STM32L4", "STM32L5", "STM32U5", "STM32WB", "STM32WL"],
                build_system: "CMake + Ninja",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "Core/Src/main.c",
                project_template_dir: "templates/stm32cube_ll",
                flash_method: "ST-LINK / probe-rs",
                debug_method: "SWD (probe-rs / OpenOCD)",
                description: "Ultra-fast, zero-overhead ST Low-Layer drivers with register-level macros.",
            },
            FrameworkCapability {
                kind: FrameworkKind::BareMetalCmsis,
                display_name: "Bare-Metal (CMSIS + Startup + Linker)",
                supported_families: &["STM32F0", "STM32F1", "STM32F2", "STM32F3", "STM32F4", "STM32F7", "STM32H7", "STM32G0", "STM32G4", "STM32L0", "STM32L4", "MIMXRT", "NRF52"],
                build_system: "Makefile / CMake",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "src/main.c",
                project_template_dir: "templates/baremetal_cmsis",
                flash_method: "probe-rs / ST-LINK",
                debug_method: "SWD (probe-rs / GDB)",
                description: "Lightweight CMSIS register access, startup vector table, and clean linker script.",
            },
            FrameworkCapability {
                kind: FrameworkKind::EspIdf,
                display_name: "ESP-IDF (Espressif IoT Development Framework)",
                supported_families: &["ESP32", "ESP32-S", "ESP32-C", "ESP32-H", "ESP32-P"],
                build_system: "idf.py (CMake + Ninja)",
                toolchain_requirement: "xtensa-esp32-elf-gcc / riscv32-esp-elf-gcc",
                default_entry_file: "main/main.c",
                project_template_dir: "templates/esp_idf",
                flash_method: "esptool.py / espflash",
                debug_method: "JTAG (OpenOCD ESP32 / USB-JTAG)",
                description: "Official Espressif IoT Development Framework for Wi-Fi, BLE, and FreeRTOS applications.",
            },
            FrameworkCapability {
                kind: FrameworkKind::PicoSdk,
                display_name: "Raspberry Pi Pico SDK",
                supported_families: &["RP2040", "RP2350"],
                build_system: "CMake + Ninja",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "src/main.c",
                project_template_dir: "templates/pico_sdk",
                flash_method: "picotool / UF2 / probe-rs",
                debug_method: "SWD (Raspberry Pi Debug Probe)",
                description: "Official Raspberry Pi Pico C/C++ SDK with hardware multicore and PIO support.",
            },
            FrameworkCapability {
                kind: FrameworkKind::McuxpressoSdk,
                display_name: "NXP MCUXpresso SDK",
                supported_families: &["MIMXRT", "LPC", "MCX", "KINETIS"],
                build_system: "CMake + Ninja",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "source/main.c",
                project_template_dir: "templates/mcuxpresso",
                flash_method: "MCU-Link / probe-rs",
                debug_method: "SWD (CMSIS-DAP / J-Link)",
                description: "NXP MCUXpresso software development kit with driver peripheral layer.",
            },
            FrameworkCapability {
                kind: FrameworkKind::Arduino,
                display_name: "Arduino Framework (Multi-Platform)",
                supported_families: &["ESP32", "ESP32-S", "ESP32-C", "RP2040", "STM32F1", "STM32F4", "AVR", "SAMD"],
                build_system: "Arduino CLI",
                toolchain_requirement: "arduino-cli",
                default_entry_file: "sketch.ino",
                project_template_dir: "templates/arduino",
                flash_method: "Arduino Bootloader / esptool / picotool",
                debug_method: "Serial / GDB",
                description: "Arduino framework wiring with setup() and loop() entrypoints.",
            },
            FrameworkCapability {
                kind: FrameworkKind::RustEmbassy,
                display_name: "Rust: Embassy (Async Embedded)",
                supported_families: &["STM32F0", "STM32F1", "STM32F4", "STM32H7", "ESP32", "ESP32-C3", "RP2040", "NRF52"],
                build_system: "Cargo",
                toolchain_requirement: "rustup",
                default_entry_file: "src/main.rs",
                project_template_dir: "templates/rust_embassy",
                flash_method: "probe-rs run / espflash",
                debug_method: "probe-rs / defmt RTT",
                description: "Modern async embedded framework for Rust with low memory footprint.",
            },
            FrameworkCapability {
                kind: FrameworkKind::Zephyr,
                display_name: "Zephyr RTOS",
                supported_families: &["STM32F4", "STM32H7", "ESP32", "RP2040", "NRF52840", "MIMXRT"],
                build_system: "west (CMake + Ninja)",
                toolchain_requirement: "zephyr-sdk",
                default_entry_file: "src/main.c",
                project_template_dir: "templates/zephyr",
                flash_method: "west flash / probe-rs",
                debug_method: "west debug / GDB",
                description: "Scalable real-time operating system supporting multiple architectures.",
            },
            FrameworkCapability {
                kind: FrameworkKind::FreeRtosStandalone,
                display_name: "FreeRTOS (Standalone Kernel)",
                supported_families: &["STM32F1", "STM32F4", "STM32H7", "RP2040", "MIMXRT"],
                build_system: "CMake + Ninja",
                toolchain_requirement: "arm-none-eabi-gcc",
                default_entry_file: "src/main.c",
                project_template_dir: "templates/freertos",
                flash_method: "probe-rs / ST-LINK",
                debug_method: "SWD (probe-rs / OpenOCD)",
                description: "Standard FreeRTOS kernel with preemptive multitasking and queue primitives.",
            },
            FrameworkCapability {
                kind: FrameworkKind::MicroPython,
                display_name: "MicroPython / CircuitPython",
                supported_families: &["ESP32", "ESP32-S", "ESP32-C", "RP2040", "STM32F4"],
                build_system: "MicroPython REPL / mpremote",
                toolchain_requirement: "python",
                default_entry_file: "main.py",
                project_template_dir: "templates/micropython",
                flash_method: "esptool / picotool / DFU",
                debug_method: "REPL / UART",
                description: "Lightweight Python 3 runtime optimized for microcontrollers.",
            },
        ]
    }

    pub fn for_family(family_name: &str) -> Vec<FrameworkCapability> {
        let fam_upper = family_name.to_uppercase();
        Self::all()
            .iter()
            .filter(|cap| {
                cap.supported_families.iter().any(|f| {
                    let f_upper = f.to_uppercase();
                    fam_upper == f_upper
                        || fam_upper.starts_with(&f_upper)
                        || f_upper.starts_with(&fam_upper)
                })
            })
            .cloned()
            .collect()
    }

    pub fn get(kind: FrameworkKind) -> Option<&'static FrameworkCapability> {
        Self::all().iter().find(|c| c.kind == kind)
    }

    pub fn get_entry_file(kind: core_project::Framework, _lang: Language) -> &'static str {
        match kind {
            core_project::Framework::EspIdf => "main/main.c",
            core_project::Framework::Stm32CubeHal | core_project::Framework::Stm32CubeLl => {
                "Core/Src/main.c"
            }
            core_project::Framework::Embassy | core_project::Framework::EmbeddedHal => {
                "src/main.rs"
            }
            core_project::Framework::Arduino => "sketch.ino",
            core_project::Framework::MicroPython => "main.py",
            _ => "src/main.c",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StarterExample {
    Blink,
    UartHello,
    EmptyMinimal,
}

impl FrameworkKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::BareMetalCmsis => "Bare-Metal (CMSIS + Startup + Linker)",
            Self::Stm32CubeHal => "STM32Cube HAL (ST Hardware Abstraction)",
            Self::Stm32CubeLl => "STM32Cube LL (Low-Layer Drivers)",
            Self::Arduino => "Arduino Framework (STM32duino / ESP32 / RP2040)",
            Self::EspIdf => "ESP-IDF (Espressif IoT Development Framework)",
            Self::Zephyr => "Zephyr RTOS",
            Self::FreeRtosStandalone => "FreeRTOS (Standalone Kernel)",
            Self::PicoSdk => "Raspberry Pi Pico SDK",
            Self::McuxpressoSdk => "NXP MCUXpresso SDK",
            Self::RustEmbassy => "Rust: Embassy (Async Embedded)",
            Self::RustRtic => "Rust: RTIC (Real-Time Interrupt-driven)",
            Self::RustCortexM => "Rust: cortex-m-rt + HAL Crate",
            Self::MicroPython => "MicroPython / CircuitPython",
        }
    }

    pub fn build_system(&self) -> &'static str {
        match self {
            Self::BareMetalCmsis
            | Self::Stm32CubeHal
            | Self::Stm32CubeLl
            | Self::PicoSdk
            | Self::McuxpressoSdk
            | Self::FreeRtosStandalone => "CMake + Ninja",
            Self::Arduino => "Arduino CLI / CMake",
            Self::EspIdf => "idf.py (CMake + Ninja)",
            Self::Zephyr => "west (CMake + Ninja)",
            Self::RustEmbassy | Self::RustRtic | Self::RustCortexM => "Cargo",
            Self::MicroPython => "REPL / UF2 / Flash Tool",
        }
    }

    pub fn required_toolchain(&self) -> &'static str {
        match self {
            Self::BareMetalCmsis
            | Self::Stm32CubeHal
            | Self::Stm32CubeLl
            | Self::PicoSdk
            | Self::McuxpressoSdk
            | Self::FreeRtosStandalone => "arm-none-eabi-gcc",
            Self::Arduino => "arduino-cli",
            Self::EspIdf => "esp-idf-tools",
            Self::Zephyr => "zephyr-sdk",
            Self::RustEmbassy | Self::RustRtic | Self::RustCortexM => "rustc + cargo",
            Self::MicroPython => "python",
        }
    }

    pub fn language(&self) -> Language {
        match self {
            Self::RustEmbassy | Self::RustRtic | Self::RustCortexM => Language::Rust,
            _ => Language::C,
        }
    }

    pub fn is_compatible_with(&self, vendor: &str, family: &str) -> (bool, Option<&'static str>) {
        let v_lower = vendor.to_lowercase();
        let f_lower = family.to_lowercase();

        match self {
            Self::BareMetalCmsis => (true, None),
            Self::Stm32CubeHal | Self::Stm32CubeLl => {
                if v_lower.contains("st") || f_lower.contains("stm32") {
                    (true, None)
                } else {
                    (false, Some("STM32Cube HAL/LL requires an STM32 MCU"))
                }
            }
            Self::EspIdf => {
                if v_lower.contains("espressif") || f_lower.contains("esp32") {
                    (true, None)
                } else {
                    (false, Some("ESP-IDF requires an Espressif ESP32 target"))
                }
            }
            Self::PicoSdk => {
                if v_lower.contains("raspberry")
                    || f_lower.contains("rp2040")
                    || f_lower.contains("rp2350")
                {
                    (true, None)
                } else {
                    (false, Some("Pico SDK requires Raspberry Pi RP2040/RP2350"))
                }
            }
            Self::McuxpressoSdk => {
                if v_lower.contains("nxp")
                    || f_lower.contains("lpc")
                    || f_lower.contains("mcx")
                    || f_lower.contains("i.mx")
                {
                    (true, None)
                } else {
                    (false, Some("MCUXpresso SDK requires an NXP MCU"))
                }
            }
            Self::Arduino => (true, None),
            Self::Zephyr => (true, None),
            Self::FreeRtosStandalone => (true, None),
            Self::RustEmbassy | Self::RustRtic | Self::RustCortexM => (true, None),
            Self::MicroPython => {
                if f_lower.contains("rp2040")
                    || f_lower.contains("esp32")
                    || f_lower.contains("stm32")
                {
                    (true, None)
                } else {
                    (
                        false,
                        Some("MicroPython firmware available for RP2040, ESP32, STM32"),
                    )
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameworkTemplate {
    pub kind: FrameworkKind,
    pub title: String,
    pub description: String,
    pub default_entry_file: String,
    pub default_entry_content: String,
    pub sample_linker_script: Option<String>,
}

impl FrameworkTemplate {
    pub fn for_kind_and_part(kind: FrameworkKind, part_number: &str) -> Self {
        let part_upper = part_number.to_uppercase();
        let vendor = if part_upper.starts_with("ESP") {
            TargetVendor::Espressif
        } else if part_upper.starts_with("RP") {
            TargetVendor::RaspberryPi
        } else if part_upper.starts_with("MIMX") || part_upper.starts_with("LPC") {
            TargetVendor::Nxp
        } else if part_upper.starts_with("NRF") {
            TargetVendor::Nordic
        } else {
            TargetVendor::Stm32
        };
        let tree = generate_framework_tree(kind, part_number, vendor, StarterExample::Blink);
        let entry_file = tree.entry_file.clone();
        let entry_content = tree
            .files
            .iter()
            .find(|(path, _)| path == &entry_file)
            .map(|(_, content)| content.clone())
            .unwrap_or_else(|| {
                format!("/* Entry for {part_number} */\nint main(void) {{ while(1); }}\n")
            });

        let description = FrameworkCapability::get(kind)
            .map(|c| c.description)
            .unwrap_or("Hardware abstraction runtime template.");

        Self {
            kind,
            title: FrameworkCapability::get(kind)
                .map(|c| c.display_name.to_string())
                .unwrap_or_else(|| format!("{:?}", kind)),
            description: description.to_string(),
            default_entry_file: entry_file,
            default_entry_content: entry_content,
            sample_linker_script: tree.linker_script.clone(),
        }
    }

    pub fn for_kind(kind: FrameworkKind, part_number: &str) -> Self {
        Self::for_kind_and_part(kind, part_number)
    }
}

#[derive(Debug, Clone)]
pub struct GeneratedFileTree {
    pub files: Vec<(String, String)>,
    pub entry_file: String,
    pub linker_script: Option<String>,
    pub build_system: &'static str,
    pub required_toolchain: &'static str,
}

pub fn generate_framework_tree(
    kind: FrameworkKind,
    part_number: &str,
    _vendor: TargetVendor,
    example: StarterExample,
) -> GeneratedFileTree {
    let mut files = Vec::new();
    let entry_file: String;
    let mut linker_script = None;

    match kind {
        FrameworkKind::Stm32CubeHal => {
            entry_file = "Core/Src/main.c".into();
            linker_script = Some("STM32_FLASH.ld".into());

            let main_body = match example {
                StarterExample::Blink => {
                    r#"    volatile uint32_t counter = 0;
    while (1) {
        counter++;
        for (volatile uint32_t i = 0; i < 100000U; ++i) {
            __asm__ volatile ("nop");
        }
    }"#
                }
                StarterExample::UartHello => {
                    r#"    volatile uint32_t tx_tick = 0;
    while (1) {
        tx_tick++;
        for (volatile uint32_t i = 0; i < 200000U; ++i) {
            __asm__ volatile ("nop");
        }
    }"#
                }
                StarterExample::EmptyMinimal => {
                    r#"    while (1) {
    }"#
                }
            };

            files.push((
                entry_file.clone(),
                format!(
                    r#"/* USER CODE BEGIN Header */
/**
  ******************************************************************************
  * @file           : main.c
  * @brief          : Self-contained bare-metal program body for {part_number}
  ******************************************************************************
  */
/* USER CODE END Header */

#include "main.h"

void SystemClock_Config(void);
static void MX_GPIO_Init(void);

int main(void) {{
    SystemClock_Config();
    MX_GPIO_Init();

{main_body}
}}

void SystemClock_Config(void) {{
    /* Default internal oscillator configuration */
}}

static void MX_GPIO_Init(void) {{
    /* Configure target GPIO pins */
}}

void Error_Handler(void) {{
    while (1) {{}}
}}
"#
                ),
            ));

            files.push((
                "Core/Inc/main.h".into(),
                format!(
                    r#"#ifndef __MAIN_H
#define __MAIN_H

#ifdef __cplusplus
extern "C" {{
#endif

#include <stdint.h>

/* Target: {part_number} */
void Error_Handler(void);

#ifdef __cplusplus
}}
#endif

#endif /* __MAIN_H */
"#
                ),
            ));

            files.push((
                "Core/Src/startup_cortex_m.s".into(),
                format!(
                    r#"/* Generic Cortex-M startup for {part_number} */
  .syntax unified
  .thumb

.global g_pfnVectors
.global Reset_Handler

.section .isr_vector,"a",%progbits
g_pfnVectors:
  .word _estack
  .word Reset_Handler
  .word Default_Handler
  .word Default_Handler

.section .text.Reset_Handler
.weak Reset_Handler
.type Reset_Handler, %function
Reset_Handler:
  bl main
LoopForever:
  b LoopForever

.section .text.Default_Handler,"ax",%progbits
Default_Handler:
  b Default_Handler
"#
                ),
            ));

            files.push((
                "CMakeLists.txt".into(),
                format!(
                    r#"cmake_minimum_required(VERSION 3.22)
project({part_number}_app C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable(${{PROJECT_NAME}}
    Core/Src/main.c
    Core/Src/startup_cortex_m.s
)

target_include_directories(${{PROJECT_NAME}} PRIVATE
    Core/Inc
)

target_link_options(${{PROJECT_NAME}} PRIVATE
    -T${{CMAKE_CURRENT_SOURCE_DIR}}/STM32_FLASH.ld
    -Wl,-Map=${{PROJECT_NAME}}.map,--cref
    --specs=nano.specs
)
"#
                ),
            ));

            files.push((
                "STM32_FLASH.ld".into(),
                format!(
                    r#"/* Linker script for {part_number} */
MEMORY
{{
  RAM    (xrw)    : ORIGIN = 0x20000000,   LENGTH = 8K
  FLASH  (rx)     : ORIGIN = 0x08000000,   LENGTH = 64K
}}

_estack = ORIGIN(RAM) + LENGTH(RAM);

ENTRY(Reset_Handler)

SECTIONS
{{
  .text :
  {{
    KEEP(*(.isr_vector))
    *(.text*)
    *(.rodata*)
    _etext = .;
  }} > FLASH

  .data :
  {{
    _sdata = .;
    *(.data*)
    _edata = .;
  }} > RAM AT> FLASH

  .bss :
  {{
    _sbss = .;
    *(.bss*)
    *(COMMON)
    _ebss = .;
  }} > RAM
}}
"#
                ),
            ));
        }

        FrameworkKind::RustEmbassy => {
            entry_file = "src/main.rs".into();
            linker_script = Some("memory.x".into());

            files.push((
                entry_file.clone(),
                format!(
                    r#"//! Embassy async firmware for {part_number}
#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_time::{{Duration, Timer}};
use panic_probe as _;

#[embassy_executor::main]
async fn main(_spawner: Spawner) {{
    let mut counter: u32 = 0;
    loop {{
        counter = counter.wrapping_add(1);
        Timer::after(Duration::from_millis(500)).await;
    }}
}}
"#
                ),
            ));

            files.push((
                "Cargo.toml".into(),
                r#"[package]
name = "embedded-app"
version = "0.1.0"
edition = "2021"

[dependencies]
embassy-executor = { version = "0.6", features = ["arch-cortex-m", "executor-thread"] }
embassy-time = { version = "0.3" }
cortex-m = "0.7"
cortex-m-rt = "0.7"
panic-probe = "0.3"
"#
                .into(),
            ));

            files.push((
                ".cargo/config.toml".into(),
                r#"[target.thumbv7em-none-eabihf]
runner = "probe-rs run --chip STM32F401RETx"

[build]
target = "thumbv7em-none-eabihf"

[target.'cfg(all(target_arch = "arm", target_os = "none"))']
rustflags = [
  "-C", "linker=flip-link",
  "-C", "link-arg=-Tlink.x",
]
"#
                .into(),
            ));

            files.push((
                "memory.x".into(),
                r#"MEMORY
{
  FLASH : ORIGIN = 0x08000000, LENGTH = 512K
  RAM : ORIGIN = 0x20000000, LENGTH = 96K
}
"#
                .into(),
            ));
        }

        FrameworkKind::EspIdf => {
            entry_file = "main/main.c".into();

            files.push((
                entry_file.clone(),
                format!(
                    r#"/* ESP-IDF Application for {part_number} */
#include <stdio.h>
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_log.h"

static const char *TAG = "APP";

void app_main(void) {{
    ESP_LOGI(TAG, "Starting application on {part_number}...");
    while (1) {{
        ESP_LOGI(TAG, "Heartbeat tick");
        vTaskDelay(pdMS_TO_TICKS(1000));
    }}
}}
"#
                ),
            ));

            files.push((
                "CMakeLists.txt".into(),
                "cmake_minimum_required(VERSION 3.16)\ninclude($ENV{IDF_PATH}/tools/cmake/project.cmake)\nproject(esp_app)\n".into(),
            ));

            files.push((
                "main/CMakeLists.txt".into(),
                "idf_component_register(SRCS \"main.c\" INCLUDE_DIRS \".\")\n".into(),
            ));
        }

        FrameworkKind::PicoSdk => {
            entry_file = "src/main.c".into();

            files.push((
                entry_file.clone(),
                format!(
                    r#"/* Raspberry Pi Pico SDK application for {part_number} */
#include <stdio.h>
#include "pico/stdlib.h"

int main() {{
    stdio_init_all();
    const uint LED_PIN = 25;
    gpio_init(LED_PIN);
    gpio_set_dir(LED_PIN, GPIO_OUT);

    while (true) {{
        gpio_put(LED_PIN, 1);
        sleep_ms(500);
        gpio_put(LED_PIN, 0);
        sleep_ms(500);
    }}
}}
"#
                ),
            ));

            files.push((
                "CMakeLists.txt".into(),
                r#"cmake_minimum_required(VERSION 3.13)
include(pico_sdk_import.cmake)
project(pico_app C CXX ASM)
pico_sdk_init()

add_executable(pico_app src/main.c)
target_link_libraries(pico_app pico_stdlib)
pico_add_extra_outputs(pico_app)
"#
                .into(),
            ));
        }

        _ => {
            entry_file = "src/main.c".into();
            linker_script = Some("linker.ld".into());

            files.push((
                entry_file.clone(),
                format!(
                    r#"/* Bare-metal firmware for {part_number} */
#include <stdint.h>

int main(void) {{
    volatile uint32_t count = 0;
    while (1) {{
        count++;
    }}
}}
"#
                ),
            ));

            files.push((
                "CMakeLists.txt".into(),
                format!(
                    r#"cmake_minimum_required(VERSION 3.20)
project({part_number}_app C ASM)

add_executable(${{PROJECT_NAME}} src/main.c)
target_link_options(${{PROJECT_NAME}} PRIVATE -T${{CMAKE_CURRENT_SOURCE_DIR}}/linker.ld)
"#
                ),
            ));

            files.push((
                "linker.ld".into(),
                r#"MEMORY
{
  FLASH (rx) : ORIGIN = 0x08000000, LENGTH = 256K
  RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 64K
}

ENTRY(main)
SECTIONS
{
  .text : { *(.text*) *(.rodata*) } > FLASH
  .data : { *(.data*) } > RAM AT> FLASH
  .bss  : { *(.bss*) } > RAM
}
"#
                .into(),
            ));
        }
    }

    GeneratedFileTree {
        files,
        entry_file,
        linker_script,
        build_system: kind.build_system(),
        required_toolchain: kind.required_toolchain(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_framework_compatibility() {
        let (ok, err) =
            FrameworkKind::Stm32CubeHal.is_compatible_with("STMicroelectronics", "STM32F4");
        assert!(ok);
        assert!(err.is_none());

        let (ok_esp, err_esp) =
            FrameworkKind::EspIdf.is_compatible_with("STMicroelectronics", "STM32F4");
        assert!(!ok_esp);
        assert!(err_esp.is_some());

        let (ok_pico, _) = FrameworkKind::PicoSdk.is_compatible_with("Raspberry Pi", "RP2040");
        assert!(ok_pico);
    }

    #[test]
    fn test_generate_stm32_hal_tree() {
        let tree = generate_framework_tree(
            FrameworkKind::Stm32CubeHal,
            "STM32F401RE",
            TargetVendor::Stm32,
            StarterExample::Blink,
        );
        assert_eq!(tree.entry_file, "Core/Src/main.c");
        assert!(tree.files.iter().any(|(p, _)| p == "CMakeLists.txt"));
        assert!(tree.files.iter().any(|(p, _)| p == "STM32_FLASH.ld"));
        assert!(tree.files.iter().any(|(p, _)| p == "Core/Inc/main.h"));
    }

    #[test]
    fn test_generate_rust_embassy_tree() {
        let tree = generate_framework_tree(
            FrameworkKind::RustEmbassy,
            "STM32F401RE",
            TargetVendor::Stm32,
            StarterExample::Blink,
        );
        assert_eq!(tree.entry_file, "src/main.rs");
        assert!(tree.files.iter().any(|(p, _)| p == "Cargo.toml"));
        assert!(tree.files.iter().any(|(p, _)| p == "memory.x"));
    }

    #[test]
    fn test_framework_filtering_for_esp32_and_stm32() {
        // ESP32 must not return STM32Cube HAL, LL, or CMSIS.
        let esp_fws = FrameworkCapability::for_family("ESP32");
        assert!(!esp_fws
            .iter()
            .any(|f| f.kind == FrameworkKind::Stm32CubeHal));
        assert!(!esp_fws.iter().any(|f| f.kind == FrameworkKind::Stm32CubeLl));
        assert!(!esp_fws
            .iter()
            .any(|f| f.kind == FrameworkKind::BareMetalCmsis));
        assert!(esp_fws.iter().any(|f| f.kind == FrameworkKind::EspIdf));

        // STM32F4 must not return ESP-IDF.
        let stm_fws = FrameworkCapability::for_family("STM32F4");
        assert!(!stm_fws.iter().any(|f| f.kind == FrameworkKind::EspIdf));
        assert!(stm_fws
            .iter()
            .any(|f| f.kind == FrameworkKind::Stm32CubeHal));
        assert!(stm_fws.iter().any(|f| f.kind == FrameworkKind::Stm32CubeLl));
        assert!(stm_fws
            .iter()
            .any(|f| f.kind == FrameworkKind::BareMetalCmsis));

        // RP2040 must not return STM32Cube or ESP-IDF.
        let rp_fws = FrameworkCapability::for_family("RP2040");
        assert!(!rp_fws.iter().any(|f| f.kind == FrameworkKind::Stm32CubeHal));
        assert!(!rp_fws.iter().any(|f| f.kind == FrameworkKind::EspIdf));
        assert!(rp_fws.iter().any(|f| f.kind == FrameworkKind::PicoSdk));
    }
}

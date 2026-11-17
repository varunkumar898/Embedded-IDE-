# Embedded Runtime Frameworks & Template Packs

This document describes all hardware abstraction layers, real-time operating systems, and language runtimes supported by **Embedded IDE** (`core-framework`), their build systems, toolchain requirements, and generated project layouts.

---

## 1. Supported Framework Matrix

| Framework | Target Microcontrollers | Language | Build Orchestration | Toolchain | Generated Entry Point |
|---|---|---|---|---|---|
| **Bare-metal CMSIS** | All ARM Cortex-M, RISC-V | C, C++ | CMake + Ninja | `arm-none-eabi-gcc` / `clang` | `src/main.c` + `linker.ld` |
| **STM32Cube HAL** | STMicroelectronics STM32 | C, C++ | CMake + Ninja | `arm-none-eabi-gcc` | `Core/Src/main.c` + `Core/Inc/main.h` |
| **STM32Cube LL** | STMicroelectronics STM32 | C | CMake + Ninja | `arm-none-eabi-gcc` | `Core/Src/main.c` (Zero-overhead LL macros) |
| **Arduino Framework** | STM32, ESP32, RP2040, Renesas RA4M1 | C++ (Wiring) | Arduino CLI / CMake | Vendor-specific toolchains | `src/sketch.ino` |
| **ESP-IDF** | Espressif ESP32, S2, S3, C3, C6 | C, C++ | `idf.py` (CMake + Ninja) | `xtensa-esp32-elf` / `riscv32-esp-elf` | `main/main.c` + FreeRTOS |
| **Zephyr RTOS** | STM32, NXP, Nordic, ESP32, RP2040 | C | `west` (CMake + Ninja) | `zephyr-sdk` | `src/main.c` + `app.overlay` |
| **FreeRTOS Standalone** | ARM Cortex-M, RISC-V | C, C++ | CMake + Ninja | `arm-none-eabi-gcc` | `src/main.c` + `FreeRTOSConfig.h` |
| **Raspberry Pi Pico SDK**| RP2040, RP2350 | C, C++ | CMake + Ninja | `arm-none-eabi-gcc` | `src/main.c` + `pico_stdlib` |
| **NXP MCUXpresso SDK** | NXP i.MX RT, LPC, MCX | C, C++ | CMake + Ninja | `arm-none-eabi-gcc` | `source/main.c` + `clock_config.c` |
| **Rust: Embassy** | STM32, RP2040, nRF52, ESP32 | Rust (`no_std`) | Cargo | `rustc` (`thumbv7em-none-eabihf`, etc.) | `src/main.rs` (Async executor) |
| **Rust: RTIC** | ARM Cortex-M | Rust (`no_std`) | Cargo | `rustc` | `src/main.rs` (Hard real-time interrupt app) |
| **Rust: cortex-m-rt** | ARM Cortex-M | Rust (`no_std`) | Cargo | `rustc` | `src/main.rs` (Minimal reset handler) |
| **MicroPython** | RP2040, ESP32, STM32 | Python 3 | REPL / UF2 Flasher | Python | `main.py` + `boot.py` |

---

## 2. Template Structure Examples

### 2.1 STM32Cube HAL Project Layout
```
<project_root>/
├── Core/
│   ├── Inc/
│   │   ├── main.h
│   │   └── stm32f4xx_it.h
│   └── Src/
│       ├── main.c
│       ├── stm32f4xx_hal_msp.c
│       ├── stm32f4xx_it.c
│       └── system_stm32f4xx.c
├── Drivers/
│   ├── CMSIS/
│   └── STM32F4xx_HAL_Driver/
├── CMakeLists.txt
├── STM32F401RETx_FLASH.ld
└── <project_name>.ide.toml
```

### 2.2 Rust Embassy Project Layout
```
<project_root>/
├── src/
│   └── main.rs
├── .cargo/
│   └── config.toml
├── Cargo.toml
├── memory.x
└── <project_name>.ide.toml
```

---

## 3. Dynamic Compatibility Rules

The framework selection step (`FirstRunWizard` Step 2) automatically evaluates the selected target and silicon vendor:
- Selecting **STM32F401RE** enables STM32Cube HAL/LL, Bare-metal CMSIS, FreeRTOS, Zephyr, and Rust Embassy/RTIC. It explicitly disables ESP-IDF with the tooltip: *"ESP-IDF requires an Espressif ESP32 target"*.
- Selecting **ESP32-S3** enables ESP-IDF, Arduino (ESP32), FreeRTOS, Zephyr, and MicroPython.
- Selecting **RP2040** enables Pico SDK, Arduino (arduino-pico), Zephyr, FreeRTOS, Rust Embassy, and MicroPython.

# Embedded IDE for Windows on ARM (Cortex-M / STM32)

A cross-platform embedded development environment natively compiled for **Windows on ARM64** (`aarch64-pc-windows-gnullvm`), with in-process WinUSB hardware debugging, remote containerized compilation, and targeted hardware support for the **STM32F103C8 Blue Pill** and **STM32 NUCLEO** series.

---

## 🌟 Key Features

- **Dynamic Board Target Detection**: Reads `DBGMCU_IDCODE` (e.g., `0x410` for STM32F103 Medium-Density) directly over SWD, maps to `core-device-db`, and auto-configures project target, flash bytes, and RAM bytes.
- **Blue Pill Clone Awareness**: Automatically checks the flash size register (`0x1FFFF7E0`) and chip ID. Warns if a clone is detected without disabling the IDE. Unknown chips are cleanly identified and blocked from corrupted flashing.
- **Zero-Toolchain Host Remote Build**: Compiles C and Rust embedded code in a containerized ARM64 Linux container (`linux/arm64`) running under Docker Desktop, returning ELF, BIN, HEX, and map size reports.
- **In-Process ST-LINK Flasher & Debugger**: Native WinUSB implementation with fallback to `probe-rs`, `OpenOCD`, `STM32CubeProgrammer CLI`, and `AN3155 UART ISP`.
- **Hardware Debugger**: Halts the target core, reads live ARM Cortex-M core registers (`R0-R12`, `SP`, `LR`, `PC`, `xPSR`), memory blocks, and single-steps instructions.
- **Real Serial Terminal**: Native Win32 COM port monitoring with timestamped TX/RX hex dumps, line endings (`None`, `LF`, `CR`, `CRLF`), and baud rates up to 115200.
- **Modern Project Explorer**: Full file tree with context menus, inline rename (`F2`), delete with confirmation, and drag-and-drop within the tree and from Windows Explorer.

---

## 🛠 Blue Pill (STM32F103C8) Hardware Reference

| Signal | STM32 Pin | Adapter / Destination | Description |
| :--- | :--- | :--- | :--- |
| **LED** | `PC13` | Onboard LED | Active **LOW** (`0` = ON, `1` = OFF) |
| **SWDIO** | `PA13` | ST-LINK SWDIO | Serial Wire Data Input/Output |
| **SWCLK** | `PA14` | ST-LINK SWCLK | Serial Wire Clock |
| **USART1 TX** | `PA9` | USB-TTL RXD | 115200 Baud, 8N1 |
| **USART1 RX** | `PA10` | USB-TTL TXD | 115200 Baud, 8N1 |
| **GND** | `GND` | ST-LINK & USB-TTL GND | Common ground reference |
| **VCC** | `3.3V` | 3.3V power | **Never** power directly with 5V logic |
| **BOOT0** | `BOOT0` | Jumper to GND | `0` = User Flash, `1` = System Bootloader |

---

## 🚀 Quick Start Guide

### 1. Prerequisites
1. **Docker Desktop on Windows ARM64**: Required for remote builds.
   - If Docker is offline, the IDE displays a guided banner: `"Build server not running. Start Docker Desktop, then click Retry."`
2. **ST-LINK Debug Probe**:
   - Ensure **WinUSB** driver is bound to **Interface 0 only** using Zadig. Never bind to mass-storage or COM interfaces.
3. **USB-TTL Adapter**:
   - CH340, CP2102, or FTDI adapter for USART1 serial monitor.

### 2. Launching the IDE
Run the PowerShell launcher script:
```powershell
.\start-ide.ps1
```
Or start the compiled executable directly:
```powershell
.\target\release\embedded-ide-app.exe
```

### 3. Blue Pill Project Templates
Shipped under `projects/templates/`:
- **Bare-metal C (`stm32f103c8_baremetal`)**: Register-level C firmware citing RM0008 sections, startup assembly (`startup_stm32f103c8.s`), linker script (`linker.ld`, 64 KB Flash, 20 KB RAM), blinking PC13 at 1 Hz, transmitting `"HELLO\r\n"`, and echoing `"PING"` → `"PONG\r\n"`.
- **Rust (`stm32f103c8_rust`)**: `thumbv7m-none-eabi` target with `cortex-m-rt`, `stm32f1xx-hal`, and pinned `Cargo.lock`.

---

## ⌨ Button & Keyboard Shortcut Mapping

| Action | Toolbar Button | Menu Path | Shortcut | Description |
| :--- | :--- | :--- | :--- | :--- |
| **Build** | `🔨 Build` | `Project ▸ Build` | `Ctrl+B` or `F7` | Compiles source files remotely or locally |
| **Run** | `▶ Run` | `Run ▸ Run` | `Ctrl+F5` | Auto-builds, flashes, resets, and opens Monitor |
| **Flash** | `⚡ Flash` | `Run ▸ Flash Target` | `F5` | Writes firmware via probe or UART bootloader |
| **Debug** | `🐞 Debug` | `Run ▸ Start Debugging` | `F11` | Halts core, loads registers, and opens Debug view |
| **Save** | `💾 Save` | `File ▸ Save` | `Ctrl+S` | Saves active editor buffer to disk |
| **New Project** | `✨ New▾` | `File ▸ New Project` | `Ctrl+N` | Opens MCU Project Wizard |
| **Detach** | `⏏ Detach` | `Hardware ▸ Detach` | — | Safely releases USB and COM handles before unplugging |

---

## 🧪 Verification & Acceptance Tests

All 12 crates in the workspace are validated with automated test suites:
```powershell
cargo test --workspace
```
- `core-detect`: Validates `DBGMCU_IDCODE` decoders for F0, F1, F3, F4, L4, and G4.
- `core-build`: Validates target triples (`M3` → `thumbv7m-none-eabi`, `M0` → `thumbv6m-none-eabi`, `M4/M7` → `thumbv7em-none-eabihf`).
- `core-project`: Validates schema v2 auto-migration, relative `project_dir` resolution, and template generation.
- `core-debug`: Validates ST-LINK protocol packet framing, register extraction (`DCRSR`/`DCRDR`), and flash algorithms.
- `core-flash`: Validates multi-tier fallback chains.
- `core-serial`: Validates Windows Registry COM port enumeration and telemetry buffer formatting.

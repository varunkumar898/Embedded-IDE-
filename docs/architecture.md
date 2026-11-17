# Architecture Specification: Embedded IDE

## 1. System Overview

Embedded IDE is a modular, high-performance, cross-platform IDE for embedded firmware development across ARM Cortex-M, RISC-V, and Xtensa microcontrollers. It unifies editing, building, flashing, live hardware debugging, serial telemetry, assembly inspection, and reverse engineering into a single native application.

```mermaid
graph TD
    UI[Desktop App: eframe / egui / egui_dock] --> CoreProject[core-project]
    UI --> CoreBuild[core-build]
    UI --> CoreDebug[core-debug]
    UI --> CoreSerial[core-serial]
    UI --> CoreDisasm[core-disasm]
    UI --> CoreRE[core-re]
    UI --> CoreFlash[core-flash]
    UI --> CoreLSP[core-lsp]

    CoreBuild --> CoreToolchain[core-toolchain]
    CoreBuild --> CoreProject

    CoreDebug --> CoreTransport[core-transport]
    CoreDebug --> CoreDeviceDB[core-device-db]
    CoreFlash --> CoreTransport
    CoreFlash --> CoreDeviceDB
    CoreSerial --> CoreTransport

    CoreDisasm --> CoreProject
    CoreRE --> CoreDeviceDB
    CoreRE --> CoreDisasm
```

---

## 2. Crate Architecture and Roles

| Crate | Responsibilities | Key Dependencies |
|---|---|---|
| `core-project` | Project descriptor (`*.ide.toml`), build configurations, target MCU specifications, HAL & RTOS templates, project file generation and import (CubeMX `.ioc`, PlatformIO, CMake, Cargo). | `serde`, `toml`, `camino`, `thiserror` |
| `core-toolchain` | Toolchain auto-detection, local and remote package management, version pinning, path resolution (`arm-none-eabi-gcc`, `riscv-none-elf-gcc`, `xtensa-esp32-elf-gcc`, LLVM/Clang, Rustup targets, OpenOCD, CMake, Ninja). | `semver`, `sha2`, `which`, `reqwest` |
| `core-build` | Build execution engine, task orchestration (CMake, Ninja, Cargo, ESP-IDF `idf.py`), real-time stdout/stderr capture, regex-based diagnostic parsers for GCC/Clang/Rustc compiler warnings/errors, and build footprint analysis (Flash/RAM section consumption, map file parser). | `tokio`, `regex`, `object`, `gimli` |
| `core-device-db` | MCU database: chip families (STM32, NXP i.MX RT/LPC/MCX, ESP32, Nordic, RP2040), memory maps, SVD peripheral register definitions, flash algorithms, default debug configs. | `serde`, `svd-parser`, `flate2` |
| `core-transport` | Cross-platform hardware transport abstraction: USB discovery and hotplug (`nusb`/`rusb`), OS serial port communication (`serialport`), host driver helpers (WinUSB installation on Windows, udev rule installation on Linux). | `nusb`, `serialport`, `tokio` |
| `core-debug` | Hardware debug engine: session management, probe backends (`probe-rs`, OpenOCD GDB server, external GDB/MI), breakpoints/watchpoints, stepping, registers, memory read/write, peripheral SFR inspection, live expressions, RTOS stack decoders, and fault analysis. | `probe-rs`, `tokio`, `thiserror` |
| `core-serial` | Multi-channel serial telemetry: UART/VCP monitor, RTT (Real-Time Transfer) viewer, SWO/ITM decoder, defmt/ESP backtrace decoders, high-rate ring buffers, regex filter, and real-time numeric stream parsing for plotting. | `tokio`, `regex`, `ringbuf` |
| `core-disasm` | Mixed source-to-assembly viewer: DWARF line mapping via `gimli`, disassembly via `capstone`/`iced-x86`, function CFG, instruction cycle estimates, and instruction-level stepping synchronization. | `gimli`, `object`, `capstone` |
| `core-re` | Reverse engineering workspace: native lightweight firmware inspection (vector table, entropy, strings, function identification) + Ghidra headless bridge (`analyzeHeadless`) for full decompilation and symbol reconstruction. | `capstone`, `object`, `tokio` |
| `core-flash` | Dedicated programmer/flasher: SWD/JTAG programming, STM32 system bootloader (UART/USB DFU via AN3155), ESP ROM bootloader (`espflash`), NXP ISP, RP2040 UF2 mass storage, verify, and option bytes / eFuse viewer. | `probe-rs`, `espflash`, `crc` |
| `core-lsp` | Language Server Protocol (LSP) client lifecycle manager: spawning and communicating with `clangd` (C/C++) and `rust-analyzer` (Rust), converting diagnostics, completions, and hover info. | `lsp-types`, `tokio`, `jsonrpc-core` |
| `app` | Native desktop user interface using `eframe`/`egui`, `egui_dock`, and `egui_plot`. Manages perspectives (*Edit*, *Debug*, *RE*, *Monitor*), themes, keyboard shortcuts, and dispatches commands to background engine actors. | `eframe`, `egui`, `egui_dock`, `egui_plot` |

---

## 3. Concurrency and Communication Model

The application uses an **Actor / Channel architecture** powered by `tokio`:
1. **Engine Core (Asynchronous)**: Runs on a multi-threaded Tokio runtime. Hardware I/O, probe transactions, serial polling, and build executions never block the UI thread.
2. **UI Layer (Immediate Mode)**: Runs on the main OS thread via `eframe` (wgpu / glow).
3. **IPC Bridge**:
   - **UI -> Core**: Request commands via `tokio::sync::mpsc::UnboundedSender<AppCommand>`.
   - **Core -> UI**: Event notifications via lock-free ring buffers and crossbeam / tokio channels (`tokio::sync::mpsc::UnboundedReceiver<AppEvent>`), triggering `ctx.request_repaint()` on new data.

---

## 4. Cross-Platform Strategy

- **Windows**: Primary host. Native Win32 / DX12 / Vulkan / OpenGL via wgpu/glow. Driver Helper assists with WinUSB bindings for debug probes without manual Zadig hunting.
- **Linux (x86_64 & aarch64 / ARM)**: Direct kernel drivers for CDC-ACM and FTDI/CP210x/CH340. Ships `99-embedded-ide.udev.rules` for probe permissions. Runs natively on ARM64 Linux SBCs (e.g. Raspberry Pi 4/5) with zero WebKit overhead.
- **macOS (Apple Silicon & Intel)**: Native Metal / OpenGL backend via wgpu/glow. Standard IOKit / POSIX serial and user-space USB.

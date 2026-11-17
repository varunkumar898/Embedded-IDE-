# Embedded IDE

A high-performance, cross-platform embedded systems IDE written in pure Rust with `eframe` and `egui`.

## Overview

Embedded IDE unites embedded firmware development, on-chip debugging, real-time hardware telemetry, mixed-mode disassembly, and firmware reverse-engineering into a single native binary:

- **Target Coverage**: STM32, NXP (i.MX RT, LPC, MCX), Espressif (ESP32, ESP32-S3, ESP32-C3), Raspberry Pi RP2040, Nordic nRF52840.
- **Pure-Rust GUI**: Instant startup (< 200ms) with zero Electron or Chromium dependencies.
- **On-Chip Debug & Flashing**: ST-LINK, CMSIS-DAP, J-Link, AN3155 STM32 UART ISP bootloader, and ESP ROM bootloader.
- **Disassembly Engine**: DWARF line-table mapping, Cortex-M instruction cycle hints, and `-O0` vs `-O3` build diffing.
- **Hardware Telemetry**: Multi-channel UART/CDC serial monitor, SEGGER RTT, and real-time streaming plotter.
- **Reverse-Engineering Workspace**: Vector table parser, sliding Shannon entropy profiler, function prologue scanner, and Ghidra bridge.

## Workspace Crates

- `core-project`: Target microcontroller configuration, linker script generator, and build presets.
- `core-toolchain`: GCC, Clang, Rustup target scanner and toolchain manager.
- `core-build`: Build execution runner, diagnostics parser, and linker map visualizer.
- `core-device-db`: Microcontroller database (STM32, NXP, ESP32, RP2040, Nordic) with memory boundaries.
- `core-transport`: USB/Serial hotplug detection, WinUSB INF generator, and remote probe bridge.
- `core-debug`: GDB/probe-rs backend, SVD peripheral tree, Live Expressions, Cortex-M Fault Analyzer, and RTOS task sentry.
- `core-serial`: Multi-channel telemetry ring buffer and real-time CSV/key-value data plotter.
- `core-disasm`: Thumb/Thumb-2 instruction decoder, DWARF source mapper, and optimization comparison engine.
- `core-re`: Vector table parser, sliding block entropy calculator, and Ghidra headless bridge.
- `core-flash`: AN3155 bootloader protocol, ESP32 SLIP flash protocol, and UF2 block generator.
- `core-lsp`: Language server protocol client lifecycle manager.
- `app`: Pure-Rust graphical shell.

## Building and Testing

Prerequisites: Rust 1.80+ (stable).

```bash
# Check compilation across all crates
cargo check --workspace

# Run complete test suite
cargo test --workspace

# Run clippy with strict warnings
cargo clippy --workspace -- -D warnings

# Build optimized release binary
cargo build --release -p embedded-ide-app
```

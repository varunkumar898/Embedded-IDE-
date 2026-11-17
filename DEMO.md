# Embedded IDE - End-to-End Verification and Demonstration Script

This document provides a guided walkthrough for verifying all features implemented across Phases 1 through 8.

---

## 1. Quick Verification via Command Line

Run all workspace tests and clippy checks:

```bash
# Verify all crates compile cleanly with zero warnings
cargo clippy --workspace -- -D warnings

# Execute all 51 automated unit and integration tests
cargo test --workspace

# Build the standalone desktop executable
cargo build --release -p embedded-ide-app
```

Launch the interactive application:
```bash
cargo run -p embedded-ide-app
```

---

## 2. Interactive Feature Walkthrough by Perspective

### Phase 1 & 2: Project Management and Build Analyzer
1. Click **"New Project"** in the top navigation bar.
2. In the **New Project Wizard**:
   - Select **Vendor**: `STM32` (or test NXP, Espressif, Raspberry Pi, Nordic).
   - Select **Part Number**: `STM32F401RE`.
   - Select **Language & Framework**: `Rust (Embedded HAL)`.
   - Click **Generate Project** to inspect the generated linker script (`memory.x`), startup file, and `.cargo/config.toml`.
3. Switch to the **Build Analyzer** perspective:
   - Click **Trigger Build** to run the build pipeline.
   - Inspect the **Flash & RAM Gauge**: observe `.text`, `.rodata`, `.data`, and `.bss` allocations.
   - Inspect the **Interactive Memory Map**: view the top largest symbols sorted by footprint size.

### Phase 3: Transports, Serial Monitor, and Driver Helper
1. Switch to the **Serial / Monitor** perspective:
   - View the active telemetry stream from the target.
   - Switch display modes between **Formatted Text** and **Hex Dump + ASCII**.
   - Send commands using the preset macro buttons (`PING`, `AT`, `RESET`).
   - Switch to the **Real-Time Plotter** tab: observe the numerical telemetry curves rendered live.
2. Switch to the **Drivers** perspective:
   - Inspect detected debug probes (ST-LINK/V3, CMSIS-DAP) and virtual COM ports.
   - For probes flagged with driver issues, use the built-in **WinUSB INF Generator** to configure driver associations without external tools.

### Phase 4: Flashing and On-Chip Debugging
1. Switch to the **⚡ Flash** perspective:
   - Choose flashing method: **SWD Probe** or **UART ISP Bootloader (AN3155)**.
   - Select the target binary (`.bin`, `.hex`, `.elf`, or `.uf2`).
   - Test **Option Bytes**: inspect the Readout Protection (RDP) level selector and observe the safety confirmation modal required before setting RDP Level 2.
   - Click **Program Target** and monitor the animated progress bar and sector erase logs.
2. Switch to the **🐞 Debug** perspective:
   - Open **Debug Configuration**: customize GDB / probe-rs backends, reset type, and initial break addresses.
   - Inspect **Core Registers**: live R0-R15, SP, LR, PC, and xPSR values.
   - Inspect **SVD Peripheral Tree**: browse peripheral registers (`GPIOA`, `RCC`, `USART1`) and edit bitfields interactively.
   - Check **Live Expressions**: observe variables (`ticks`, `temp_celsius`) polled dynamically.
   - Inspect the **Fault Analyzer**: view simulated Cortex-M HardFault decoding, showing CFSR, MMFAR, BFAR registers and unrolled stack frames.

### Phase 5: Assembly View and DWARF Mapping
1. Switch to the **⚙ Disassembly** perspective:
   - Select **Side-by-Side Mode**: observe source statements matched with disassembled machine instructions via DWARF line tables.
   - Select **Mixed Interleaved Mode**: view C/Rust statements followed directly by machine instructions.
   - Select **Compiler Output (-S)**: view compiler emitted assembly.
   - Select **Build Diff (-O0 vs -O3)**: review size reductions, estimated cycle savings, and inlining differences between optimization levels.
   - Click on branch target addresses to navigate instructions; click line numbers to toggle instruction-level breakpoints.

### Phase 6: Multi-Core and RTOS Awareness
1. In the **🐞 Debug** perspective:
   - In the **Multi-Core Selector**, switch between Core 0 and Core 1 on dual-core targets (e.g. STM32H7, i.MX RT1170, RP2040, ESP32).
   - In the **RTOS Task Sentry** sub-tab:
     - Review active FreeRTOS and Embassy async executor tasks.
     - Inspect task priorities, states (`RUNNING`, `READY`, `BLOCKED`), and stack high-water marks.
     - Observe the color-coded stack utilization bar with safety overflow threshold alerts.

### Phase 7: Reverse-Engineering Workspace
1. Switch to the **🔍 RE** perspective:
   - **Ghidra Decompiler Tab**: inspect recovered pseudocode with typed hardware register mappings (`RCC->AHB1ENR`) and call cross-references.
   - **Vector Table & Base Tab**: inspect extracted exception vectors, peripheral IRQs, and auto-detected flash base load address.
   - **Discovered Functions Tab**: examine functions identified by the Thumb/Thumb-2 prologue scanner.
   - **FLIRT Library Signatures Tab**: view library matches (`memset`, `SystemInit`, `Default_HardFault_Handler`).
   - **Entropy Profile Tab**: view the sliding Shannon entropy diagram categorizing zero-padding, executable code, and compressed/encrypted blocks.
   - **Extracted Strings Tab**: browse ASCII and UTF-8 strings found across the binary.

### Phase 8: Release Packaging Verification
1. Inspect packaging manifests in `packaging/`:
   - `packaging/installer.nsi`: Windows NSIS installer with desktop shortcuts and driver integration.
   - `packaging/embedded-ide.desktop`: Linux desktop launcher.
   - `packaging/AppRun`: Linux AppImage runtime script.
   - `.github/workflows/release.yml`: Multi-arch CI pipeline for Windows, Linux, and macOS.

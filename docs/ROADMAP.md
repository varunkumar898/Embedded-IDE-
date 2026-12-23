# Development Roadmap: Embedded IDE

This roadmap outlines the past milestones, current implementation status, and future technical objectives for **Embedded IDE**. Every item listed under Completed phases is grounded in verified repository evidence; items under In Progress or Planned phases represent active and future development goals.

---

## Roadmap Overview

```mermaid
timeline
    title Embedded IDE Evolution
    section Phase 1 (Completed)
        Pure-Rust GUI Shell : eframe / egui 60fps
        Perspectives & Docking : egui_dock layouts
        Obsidian Glass Theme : WCAG AA compliance
        ARM64 Native Execution : Windows 11 ARM64 verified
    section Phase 2 (Completed)
        Multi-Vendor Device DB : STM32, NXP, ESP, RP2040
        13 Framework Templates : HAL, LL, Zephyr, FreeRTOS, Rust
        Build & Diagnostics Engine : CMake, Ninja, Cargo runners
        Memory & Stack Analyzers : ELF sections & .su call graph
    section Phase 3 (Completed)
        Hardware Detection : USB & SWD/JTAG IDCODE query
        Flashing Protocols : probe-rs, AN3155, SLIP, UF2
        Serial Telemetry : Multi-channel UART/RTT/SWO
        Waveform Plotter : Real-time egui_plot streaming
    section Phase 4 (Completed)
        SVD Peripheral Tree : Bitfield register editor
        Live Expressions : Non-halting RAM polling
        Fault Analyzer : Cortex-M CFSR/HFSR decoding
        Disassembly Suite : 5 modes with DWARF line mapping
    section Phase 5 (Current / Future)
        Graphical Pinout Canvas : Interactive chip packages
        STM32CubeMX .ioc Import : Legacy project migration
        Bidirectional Ghidra Bridge : Live symbol synchronization
        HIL Automated Testing : Hardware-in-the-loop harness
```

---

## Phase 1: Core IDE Functionality & Native Shell (Completed)

- [x] **Pure-Rust Desktop Shell**: Instant cold start (<100ms) with zero web view or Electron overhead via `eframe` and `egui`.
- [x] **Multi-Perspective Docking System**: Independent persistent dock layouts for **Develop**, **Debug**, **Config**, **Monitor**, and **Reverse Engineering (RE)**.
- [x] **Obsidian Glass Dark Theme**: Ergonomic, high-contrast matte black styling adhering to WCAG AA contrast standards.
- [x] **Multi-Tab Code Editor**: Line numbers, syntax highlighting (C, C++, Rust), dirty state tracking (`●`), breakpoint gutter clicks, and `Ctrl+S` saving.
- [x] **Recursive Project Explorer**: Interactive disk filesystem tree with contextual icons and file creation/renaming/deletion.
- [x] **Native Windows on ARM64 Support**: Tested and verified native `aarch64-pc-windows-gnullvm` and MSVC compilation.

---

## Phase 2: Embedded Development Workflow (Completed)

- [x] **Multi-Vendor Microcontroller Database**: Searchable database (<5ms query time) covering STMicroelectronics, NXP, Espressif, Raspberry Pi, Nordic, Renesas, TI, Microchip, and WCH.
- [x] **Interactive First-Launch Wizard**: 3-step setup pipeline covering MCU/Board selection, framework selection, and project initialization options.
- [x] **13 Framework Template Packs**:
  - STM32Cube HAL & LL
  - Bare-metal CMSIS
  - Arduino Framework
  - ESP-IDF
  - Zephyr RTOS
  - FreeRTOS Standalone
  - Raspberry Pi Pico SDK
  - NXP MCUXpresso SDK
  - Rust: Embassy, RTIC, and cortex-m-rt
  - MicroPython
- [x] **Build & Diagnostics Engine**: Asynchronous task runner for CMake, Ninja, Cargo, and `idf.py` with line-accurate diagnostic parsing.
- [x] **Build Analyzer**: Real-time Flash and RAM consumption bars with section-level details (`.text`, `.data`, `.bss`).
- [x] **Static Stack Analyzer**: Parser for GCC/Clang `.su` files to identify maximum call-stack depth and recursion hazards.
- [x] **Cyclomatic Complexity Engine**: Function-level McCabe complexity score visualization.

---

## Phase 3: Hardware Integration & Flashing (Completed)

- [x] **Non-Destructive Target Detection**: Interrogates attached USB devices and probe SWD/JTAG IDCODEs without corrupting target MCU flash or state.
- [x] **Multi-Backend Flashing Pipeline**:
  - SWD/JTAG hardware probes via `probe-rs` (ST-LINK V2/V3, CMSIS-DAP v1/v2, SEGGER J-Link).
  - STMicroelectronics AN3155 UART ISP bootloader protocol (0x7F ping, erase, program, verify).
  - Espressif SLIP flash protocol for ESP32, ESP32-S3, and ESP32-C3 over serial.
  - Raspberry Pi RP2040 and RP2350 virtual UF2 block generator for direct flash programming.
- [x] **Option Bytes & RDP Guard**: Dedicated interface for configuring target option bytes with safety confirmation prompts before applying permanent readout protection.
- [x] **Host Driver Helper**: Automated generation of tailored Microsoft WinUSB `.inf` driver packages on Windows; bundled Linux `udev` rules.
- [x] **High-Throughput Telemetry**: Multi-channel UART/CDC monitor, SEGGER RTT viewer, and SWO/ITM decoder backed by lock-free ring buffers.
- [x] **Real-Time Data Plotter**: Dynamic numeric, CSV, and key-value telemetry waveform plotter using `egui_plot`.

---

## Phase 4: Debugging & Binary Inspection (Completed)

- [x] **SVD Peripheral Register Inspector**: Full CMSIS-SVD register tree with bitfield-level breakdown and live value read/write controls.
- [x] **Non-Halting Live Expressions**: Periodic memory polling allowing developers to track global and peripheral variables while firmware executes at full speed.
- [x] **Cortex-M Fault Analyzer**: Decodes ARM Cortex-M fault status registers (CFSR, HFSR, MMFAR, BFAR) into root causes with actionable guidance.
- [x] **RTOS Task Sentry**: Task awareness inspector for FreeRTOS and Rust Embassy, tracking task states, execution percentages, and stack high-water marks.
- [x] **5-Mode Disassembly Suite**:
  - Side-by-Side (Source ↔ Asm)
  - Linked ELF Disassembly
  - Interleaved Source + Assembly
  - Compiler `-S` Output
  - Build Optimization Diff (`-O0` vs `-O3`)
- [x] **DWARF Line-Table Mapping**: Bidirectional address-to-source synchronization via `gimli`.
- [x] **Reverse Engineering Workspace**:
  - Cortex-M vector table parser (extracts initial MSP and reset vectors from raw binary dumps).
  - Sliding Shannon entropy profiler.
  - ARM Thumb/Thumb-2 function prologue scanner.
  - FLIRT wildcard signature matcher.
  - Headless Ghidra bridge (`analyzeHeadless`) with native fallback.

---

## Phase 5: Advanced Developer Tools & Ecosystem Expansion (In Progress / Planned)

### 5.1 Device Configuration Perspective (Active)
- [x] Underpinning pinout signal multiplexing model and GPIO constraints in `core-devconfig`.
- [x] PLL clock tree solver calculating SYSCLK, HCLK, and peripheral prescalers.
- [x] Code generator preserving developer modifications inside `/* USER CODE BEGIN/END */` blocks.
- [ ] **Interactive Graphical Chip Canvas**: Visual chip package layout (QFP, QFN, BGA) with clickable pins and color-coded peripheral assignment.
- [ ] **STM32CubeMX `.ioc` Importer**: Direct parser and importer for legacy `.ioc` project configurations.

### 5.2 Extended Reverse Engineering & Decompilation
- [ ] **Live Bidirectional Ghidra Bridge**: Socket/RPC synchronization with an active Ghidra GUI session for dynamic symbol sharing and renaming.
- [ ] **Ghidra Extension Packaging**: Dedicated plugin bundle for Ghidra to streamline Embedded IDE interoperability.

### 5.3 Automated Hardware-in-the-Loop (HIL) Testing
- [ ] **Automated Test Harness**: CLI and headless execution mode for running automated unit and integration test suites directly on attached hardware targets.
- [ ] **Power & Current Profiling**: Integration with digital power monitors (e.g. Nordic Power Profiler Kit, Otii Arc) for current consumption profiling aligned with firmware execution.

### 5.4 Silicon Target Expansion
- [ ] **Automotive & Industrial Silicon**: Enhanced register models for TI C2000, Infineon AURIX, and Renesas RH850.
- [ ] **Emerging Open RISC-V**: Expanded support for Espressif ESP32-P4/C6 and WCH QingKe microcontrollers.

---

## Electronics-First Product Phases (P0–P8)
- [x] **P0**: Baseline gates, `LICENSE-MIT` / `LICENSE-APACHE`, `scratch/` untracked, monolith splits (`app/`, `pcb_view/`, `simulation_view/`), ADRs `0001`–`0004`.
- [x] **P1**: `core-simulation` netlist sanitiser, `-r` rawfile parser, decimation & measurements, `.dc`/`.noise`/`.tf`/`.four`/`.meas`/`.temp`, Monte Carlo, Tellegen power-balance check, basic ERC.
- [x] **P2**: `core-protocol` UART/I2C/SPI decoders, STM32F1 BRR baud check, I2C pull-up bounds & ngspice RC edge check, CSV/VCD import, PWL stimulus.
- [x] **P3**: `core-pdn` Jacobi PCG copper IR-drop solver & `core-signal` IPC-2141/Hammerstad-Jensen Z0/delay, RLC ringing & T-line reflection ngspice checks.
- [x] **P4**: `core-cosim` Renode capability matrix, generalized `.resc` generation, quantum lockstep, `VirtualDevice` trait, 8-fault diagnosis.
- [x] **P5**: `core-fab` TOML fab profiles (`resources/fabs/generic.toml`), DFM checker, deterministic SHA-256 hardware manifest, board diff.
- [x] **P6**: `core-release` A/B firmware image header + pure-Rust SHA-256, provisioning CSV, TOML production-test runner, CycloneDX 1.5 SBOM.
- [x] **P7**: `core-rules` TOML rule engine (`resources/rules/default.toml`), crystal load caps, LDO thermal dissipation, stress derating, real-vs-simulated RMSE correlation.
- [x] **P8**: `deny.toml` license policy, `docs/third-party-licenses.txt` updates, hostile-input parser regression tests.

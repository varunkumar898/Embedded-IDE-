# Embedded Studio for Windows on ARM

A native desktop embedded development environment written in Rust and built on `egui` / `egui_dock`. It targets **Windows on ARM64** (`aarch64-pc-windows-gnullvm`) and combines firmware editing and building, in-process WinUSB flashing and debugging, SPICE circuit simulation, and PCB design in a single workbench. Toolchains run locally — there is no Docker, WSL, or remote build server dependency.

---

## 🌟 Key Features

### Workspaces
- **Embedded Firmware (IDE)**: device selection, project wizard, editor, build, flash, debug, serial monitor, and analysis views.
- **Circuit Simulation**: schematic capture, ngspice-backed transient / AC / DC analysis, waveform results, and known-answer validation.
- **PCB Design & Layout**: schematic-to-board netlist sync, footprint assignment, placement and routing, DRC, and fabrication output.

### Build and toolchains
- **One multi-vendor MCU selector**: a single searchable list over the full device database (STMicroelectronics, NXP, Espressif, Raspberry Pi, Nordic, Microchip, TI, Renesas, GigaDevice, WCH, Silicon Labs, and Infineon). Selecting a part sets the vendor, family, core, memory sizes, and default framework automatically.
- **Self-contained local toolchain**: resolves binaries from `toolchains/<family>/<version>/bin/<binary>` first, then standard install locations, then `PATH`. Supported family checks cover STM32, ESP32, RP2040, and PIC.
- **Complete Cortex-M project generation**: every Cortex-M selection gets startup assembly, a linker script sized from the chosen part, and an objcopy step, so the project links to an ELF and a raw binary.
- **CMake and Cargo runners**: builds C/C++ projects through CMake and Rust projects through Cargo, with live build logs and diagnostics.
- **Build Analyzer**: memory-region and section usage (`.text`, `.rodata`, `.data`, `.bss`), largest-symbol breakdown, and overflow warnings.
- **Static analysis views**: `.su` stack-usage parsing, call-depth and recursion hazards, and cyclomatic-complexity scoring.
- **Problems view**: real compiler diagnostics with error / warning / info filtering.

### Hardware and flashing
- **Dynamic target detection**: reads `DBGMCU_IDCODE` over SWD, maps the result through the device database, and configures the project target, flash size, and RAM size.
- **Clone and unknown-chip awareness**: checks the flash-size register and chip identity, warns on clone parts, and blocks flashing for unknown targets.
- **Layered flashing backends**: native in-process WinUSB ST-LINK first, then `probe-rs`, `OpenOCD`, `STM32CubeProgrammer` CLI, Nucleo / DAPLink mass storage, and AN3155 UART ISP when a serial port is selected. A failed flash lists every backend that was attempted or skipped and why.
- **Multi-vendor flash, unified debug transport**: ARM Cortex-M parts can be built and flashed through the external backends. Interactive debug runs over one `DebugTransport`: the native ST-LINK/SWD path is the STM32 baseline, and probe-rs (linked in-process, Apache-2.0/MIT) serves chips it has a built-in target for. OpenOCD is only ever driven as a separately installed binary, never linked or bundled.
- **STM32 option bytes**: RDP level selection with explicit confirmation safeguards for irreversible settings.

### Debugging and inspection
- **On-chip debug**: halt, resume, reset, read `R0-R12`, `SP`, `LR`, `PC`, and `xPSR`, inspect memory, set breakpoints, and single-step through the active transport. Source breakpoints resolve through the linked ELF's DWARF line table; addresses are never guessed. The native ST-LINK/SWD transport does not implement hardware breakpoints, so select probe-rs for those.
- **Debug transport status**: hardware evidence is tracked per family, not assumed from target-database coverage.

| Family | Transport | Halt / registers / step | Hardware breakpoints | Board evidence |
|---|---|---|---|---|
| STM32 | native ST-LINK/SWD (`Auto`); probe-rs selectable | Working on the native baseline | probe-rs only; **Hardware-unverified** | Nucleo-F030R8 — probe-rs path awaiting live confirmation |
| NXP (i.MX RT, LPC, MCX) | probe-rs | Hardware-unverified | Hardware-unverified | No board connected |
| Nordic (nRF51/52/53/54/91) | probe-rs | Hardware-unverified | Hardware-unverified | No board connected |
| Microchip (SAM D/E) | probe-rs | Hardware-unverified | Hardware-unverified | No board connected |
| Renesas (RA) | probe-rs | Hardware-unverified | Hardware-unverified | No board connected |
| TI (MSP432 / MSPM0 / CC26xx) | probe-rs | Hardware-unverified | Hardware-unverified | No board connected |
| Espressif (ESP32 / C3 / C6) | none | Blocked | Blocked | No board; probe-rs has no ESP target or ESP USB-JTAG driver, and OpenOCD is not installed |

“Hardware-unverified” means probe-rs has a built-in target and the selection logic resolves it, but the path has not been confirmed on real silicon. “Blocked” means no available transport can serve the part.
- **Peripheral and expression views**: SVD-driven register tree, live expressions, memory browser, SWV / ITM trace, and a Cortex-M fault analyzer (CFSR / HFSR / MMFAR / BFAR).
- **RTOS awareness**: FreeRTOS and Embassy task states, priorities, runtime share, and stack high-water marks.
- **Disassembly and reverse engineering**: DWARF source-to-assembly mapping, linked-ELF disassembly, `-O0` vs `-O3` build diff, vector-table recovery, prologue scanning, Shannon entropy, FLIRT signatures, and an optional Ghidra headless bridge.

### Simulation and PCB
- **SPICE simulation**: schematic documents, hierarchical sheets, netlist generation, ngspice discovery (bundled, standard install locations, or `PATH`), and transient / AC-sweep / DC operating-point results.
- **PCB layout**: board outline, layers, stackup, nets, traces, vias, ratsnest, and alignment / distribution tools.
- **Footprints and libraries**: IPC-7351 footprint synthesis, MCU footprint generation, curated component library, and KiCad `.kicad_mod`, `.kicad_sym`, and `.kicad_pcb` parsing.
- **KiCad process integration**: export `.kicad_pcb` / `.kicad_sch` / project files, run real `kicad-cli pcb drc`, and export RS-274X Gerber and Excellon drill files.
- **Fabrication output**: BOM generation, Gerber parsing, and 3D board visualization.

### Workbench
- **Project Explorer**: recursive disk tree, context menus, inline rename (`F2`), delete confirmation, and drag-and-drop within the tree and from Windows Explorer.
- **Tabbed editor**: dirty indicators, syntax coloring for C/C++/Rust, gutter breakpoints, and diagnostic badges.
- **Serial terminal**: native Win32 COM monitoring, timestamped TX/RX, hex or ASCII display, selectable line endings, and a real-time plotter.
- **Driver helper**: WinUSB INF generation and device-status assessment without a third-party kernel driver.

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
1. **A local ARM toolchain**: either place `arm-none-eabi-gcc` under `toolchains/stm32/<version>/bin/`, install the Arm GNU Toolchain, or add it to `PATH`. The Toolchain view reports which family, version, and origin (Bundled or Local) was found.
2. **ST-LINK Debug Probe**: bind **WinUSB** to **Interface 0 only** using Zadig. Never bind the mass-storage or COM interfaces.
3. **USB-TTL Adapter** (optional): CH340, CP2102, or FTDI for the USART1 serial monitor and AN3155 UART ISP flashing.
4. **KiCad CLI** (optional, PCB workspace): install `kicad-cli` to enable real DRC and Gerber / drill export.
5. **ngspice** (optional, Simulation workspace): bundled under `toolchains/ngspice/`, installed system-wide, or on `PATH`.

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
- **Bare-metal C (`stm32f103c8_baremetal`)**: register-level C firmware citing RM0008 sections, startup assembly (`startup_stm32f103c8.s`), linker script (`linker.ld`, 64 KB Flash, 20 KB RAM), blinking PC13 at 1 Hz, transmitting `"HELLO\r\n"`, and echoing `"PING"` → `"PONG\r\n"`.
- **Rust (`stm32f103c8_rust`)**: `thumbv7m-none-eabi` target with `cortex-m-rt`, `stm32f1xx-hal`, and pinned `Cargo.lock`.

---

## ⌨ Button & Keyboard Shortcut Mapping

| Action | Toolbar Button | Menu Path | Shortcut | Description |
| :--- | :--- | :--- | :--- | :--- |
| **Build** | `🔨 Build` | `Project ▸ Build` | `Ctrl+B` or `F7` | Compiles source files with the local toolchain |
| **Run** | `▶ Run` | `Run ▸ Run` | `Ctrl+F5` | Auto-builds, flashes, resets, and opens Monitor |
| **Flash** | `⚡ Flash` | `Run ▸ Flash Target` | `F5` | Writes firmware via probe or UART bootloader |
| **Debug** | `🐞 Debug` | `Run ▸ Start Debugging` | `F11` | Attaches the selected transport, halts the core, loads real registers, and opens Debug view |
| **Save** | `💾 Save` | `File ▸ Save` | `Ctrl+S` | Saves active editor buffer to disk |
| **New Project** | `✨ New▾` | `File ▸ New Project` | `Ctrl+N` | Opens MCU Project Wizard |
| **Detach** | `⏏ Detach` | `Hardware ▸ Detach` | — | Safely releases USB and COM handles before unplugging |

---

## 🧪 Verification & Acceptance Tests

The workspace contains 18 crates under `ide/crates/`, validated with automated test suites:

```powershell
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

Representative coverage:
- `core-detect`: `DBGMCU_IDCODE` decoders for F0, F1, F3, F4, L4, and G4.
- `core-build`: target triples (`M3` → `thumbv7m-none-eabi`, `M0` → `thumbv6m-none-eabi`, `M4/M7` → `thumbv7em-none-eabihf`) and local-build execution without WSL or Docker.
- `core-project`: schema migration, relative `project_dir` resolution, and template generation.
- `core-debug`: transport selection (native ST-LINK, probe-rs, blocked OpenOCD), register snapshots, real hardware breakpoints through probe-rs, ST-LINK packet framing (`DCRSR` / `DCRDR`), and hardware tests that skip when no probe is attached.
- `core-flash`: layered backend selection and AN3155 / ESP / UF2 protocol handling.
- `core-pcb`: IPC-7351 synthesis, KiCad parsing and export, DRC integration, and Gerber / Excellon output.
- `core-simulation`: ngspice discovery, netlist generation, and known-answer numerical validation.
- `core-serial`: Windows COM port enumeration and telemetry buffer formatting.

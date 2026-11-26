# System Architecture: Embedded IDE

This document provides a comprehensive technical breakdown of **Embedded IDE**, a high-performance, modular, cross-platform IDE for embedded firmware development across ARM Cortex-M, RISC-V, and Xtensa microcontrollers.

---

## 1. High-Level System Architecture

Embedded IDE is engineered entirely in **pure Rust**, eliminating Electron, Chromium, and JVM overhead. The presentation layer uses `eframe` and `egui` for 60fps immediate-mode rendering, while heavy background operations (toolchain execution, hardware probe debugging, serial streaming, and binary analysis) run asynchronously on a multi-threaded `tokio` runtime.

```mermaid
graph TD
    subgraph UI_Layer ["Presentation Layer (egui / eframe Immediate Mode UI)"]
        UI[App Shell / Perspective Manager]
        P_Dev[Develop Perspective]
        P_Dbg[Debug Perspective]
        P_Cfg[Config Perspective]
        P_Mon[Monitor Perspective]
        P_RE[Reverse Engineering Perspective]
    end

    subgraph Core_Workspace_Crates ["Core Workspace Crates (Domain Logic & Engines)"]
        CoreProject[core-project<br/>Project Descriptors & Layout]
        CoreFramework[core-framework<br/>13 Framework Template Packs]
        CoreDevConfig[core-devconfig<br/>Pinout & Clock Tree Solvers]
        CoreBuild[core-build<br/>Build Runners & Diagnostic Parsers]
        CoreToolchain[core-toolchain<br/>Toolchain & Target Detection]
        CoreDeviceDB[core-device-db<br/>Multi-Vendor MCU Database & SVD]
        CoreDetect[core-detect<br/>USB & Probe IDCODE Interrogation]
        CoreTransport[core-transport<br/>USB & Serial Hardware Bridges]
        CoreFlash[core-flash<br/>Probe, UART ISP & SLIP Flashers]
        CoreDebug[core-debug<br/>probe-rs Backend, SVD, Fault & RTOS]
        CoreSerial[core-serial<br/>Ring Buffers & Waveform Plotter]
        CoreDisasm[core-disasm<br/>DWARF Source Mapper & 5 Asm Modes]
        CoreRE[core-re<br/>Entropy, Vectors, FLIRT & Ghidra Bridge]
        CoreLSP[core-lsp<br/>clangd & rust-analyzer Client]
    end

    subgraph Hardware_Target ["Hardware & External Environment"]
        TargetMCU[Target Microcontroller / SoC]
        DebugProbe[Debug Probe: ST-LINK / CMSIS-DAP / J-Link]
        SerialPort[USB-UART / CDC Serial Interface]
        ExtTools[Compilers: GCC / Clang / rustc / Ninja / CMake]
    end

    UI --> P_Dev & P_Dbg & P_Cfg & P_Mon & P_RE
    P_Dev --> CoreProject & CoreFramework & CoreBuild & CoreLSP
    P_Dbg --> CoreDebug & CoreFlash & CoreDisasm
    P_Cfg --> CoreDevConfig & CoreDeviceDB
    P_Mon --> CoreSerial & CoreTransport
    P_RE --> CoreRE & CoreDisasm

    CoreBuild --> CoreToolchain & ExtTools
    CoreFlash --> CoreTransport & DebugProbe & TargetMCU
    CoreDebug --> CoreTransport & DebugProbe & TargetMCU
    CoreDetect --> CoreTransport & DebugProbe
    CoreSerial --> CoreTransport & SerialPort
```

---

## 2. Major Modules and Responsibilities

The codebase is organized as a Cargo workspace with 15 focused crates:

| Crate | Responsibilities | Key Dependencies |
|---|---|---|
| **`app`** (`embedded-ide-app`) | Native graphical shell. Coordinates dock layout (`egui_dock`), perspectives (*Develop*, *Debug*, *Config*, *Monitor*, *RE*), status bar, command dispatching, and theme token rendering. | `eframe`, `egui`, `egui_dock`, `egui_plot`, `tokio` |
| **`core-project`** | Project configuration parser (`*.ide.toml`), workspace tree management, linker script generators, and IDE workspace serialization. | `serde`, `toml`, `camino`, `thiserror` |
| **`core-framework`** | 13 embedded framework template generators (STM32Cube HAL/LL, Bare-metal CMSIS, Arduino, ESP-IDF, Zephyr, FreeRTOS, Pico SDK, MCUXpresso, Rust Embassy/RTIC/cortex-m-rt, MicroPython). | `serde`, `camino`, `thiserror` |
| **`core-toolchain`** | Auto-detection and path resolution for cross-compilers (`arm-none-eabi-gcc`, `riscv-none-elf-gcc`, `xtensa-esp32-elf-gcc`), Clang/LLVM, `rustup` targets, CMake, and Ninja. | `semver`, `which`, `camino` |
| **`core-build`** | Build orchestration, sub-process execution, compiler diagnostics parser (captures gcc, clang, and rustc warnings/errors with line-column accuracy), Build Analyzer (Flash/RAM section consumption), and static `.su` stack analysis. | `tokio`, `regex`, `object`, `gimli` |
| **`core-device-db`** | Multi-vendor microcontroller database (STM32, NXP, ESP32, RP2040/RP2350, Nordic, SAM, Renesas, GD32, WCH). Parses CMSIS-Pack `.pdsc` XML files and SVD peripheral register definitions. | `serde`, `quick-xml`, `flate2` |
| **`core-detect`** | Non-destructive hardware detection pipeline. Interrogates USB descriptors, vendor/product IDs, and probe JTAG/SWD IDCODEs to identify connected targets automatically. | `rusb`, `serialport`, `tokio` |
| **`core-transport`** | Low-level USB and serial port transport abstraction. Provides WinUSB INF generator on Windows and Linux udev rule installer (`99-embedded-ide.udev.rules`). | `rusb`, `serialport`, `tokio` |
| **`core-flash`** | Target flashing algorithms: hardware probes (`probe-rs`), STMicroelectronics AN3155 UART ISP bootloader, Espressif SLIP bootloader, and RP2040 UF2 mass storage generator. | `probe-rs`, `crc`, `tokio` |
| **`core-debug`** | On-chip debugging engine: hardware breakpoints, watchpoints, register inspection, SVD peripheral explorer, non-halting Live Expressions, Cortex-M Fault Analyzer (CFSR/HFSR decoding), and RTOS task sentry (FreeRTOS & Embassy). | `probe-rs`, `tokio`, `thiserror` |
| **`core-serial`** | High-throughput telemetry engine: multi-channel UART/CDC serial monitor, RTT (Real-Time Transfer) viewer, SWO/ITM decoder, lock-free ring buffers, and real-time numeric stream plotter. | `ringbuf`, `tokio`, `regex` |
| **`core-disasm`** | Thumb/Thumb-2 instruction decoder, DWARF line-table mapper, 5 disassembly display modes, instruction cycle estimates, and optimization comparison engine (`-O0` vs `-O3`). | `gimli`, `object`, `capstone` |
| **`core-re`** | Reverse engineering workspace: Cortex-M vector table parser, sliding Shannon entropy profiler, function prologue scanner, FLIRT wildcard byte matcher, and headless Ghidra bridge (`analyzeHeadless`). | `object`, `capstone`, `tokio` |
| **`core-devconfig`** | Chip configuration engine: pinout signal mapping, multiplexer constraint validation, PLL clock tree solver, and code generator preserving `/* USER CODE BEGIN/END */` blocks. | `serde`, `petgraph`, `regex` |
| **`core-lsp`** | Language Server Protocol (LSP) client lifecycle manager. Spawns and bridges `clangd` (C/C++) and `rust-analyzer` (Rust) for semantic navigation, completions, and diagnostics. | `lsp-types`, `tokio`, `serde_json` |

---

## 3. Application Execution Flow

### 3.1 Startup & Lifecycle
1. **Host & GPU Initialization**: `app::main()` boots via `eframe::run_native()`. The rendering pipeline initializes via Glow/OpenGL or WGPU.
2. **Persistence Restoration**: Window state, active perspective, dock split-ratios, and recent project paths are loaded from disk cache.
3. **Background Tokio Runtime**: A dedicated multi-threaded asynchronous runtime is started for hardware and toolchain workers.
4. **Target & Probe Discovery**: `core-detect` initiates background USB and serial enumeration without blocking the UI thread.
5. **Project Loading / First-Launch Wizard**: If no project is open or on first launch, the 3-step setup wizard is displayed; otherwise, the last workspace is opened in the **Develop** perspective.

```mermaid
sequenceDiagram
    autonumber
    actor User
    participant Shell as App Shell (eframe / egui)
    participant CoreProject as core-project / core-detect
    participant Background as Tokio Runtime
    participant Probe as Hardware Debug Probe
    participant Target as Microcontroller Target

    User->>Shell: Launch Embedded IDE
    Shell->>Shell: Load layout cache & initialize perspective dock
    Shell->>Background: Spawn background detector
    Background->>Probe: Enumerate USB devices & probe IDCODEs
    Probe-->>Background: Return probe info & target core ID
    Background-->>Shell: Post DeviceDetected event
    Shell->>User: Display active hardware in status bar & connected devices
```

---

## 4. Hardware Communication Architecture

Embedded IDE avoids heavy kernel-mode drivers and provides zero-install user-space communication whenever possible:

```mermaid
graph LR
    subgraph Host ["Host Workstation"]
        CoreTransport[core-transport]
        CoreDetect[core-detect]
        DriverHelper[Driver Helper View]
    end

    subgraph Protocols ["Protocols & Bridges"]
        SWD_JTAG["SWD / JTAG (probe-rs / CMSIS-DAP / ST-LINK)"]
        UART_ISP["STM32 AN3155 UART Bootloader (0x7F Ping)"]
        SLIP_ESP["ESP32 ROM Bootloader (SLIP Framing)"]
        UF2_Gen["RP2040 UF2 Virtual MSC Blocks"]
        CDC_UART["USB-CDC / VCP Serial (115200..921600 baud)"]
    end

    subgraph Targets ["Embedded Targets"]
        CortexM["ARM Cortex-M (STM32, NXP, RP2040, Nordic)"]
        Xtensa["Espressif ESP32 / ESP32-S3"]
        RISCV["Espressif ESP32-C3 / WCH CH32V / RP2350"]
    end

    CoreTransport --> SWD_JTAG --> CortexM & RISCV
    CoreTransport --> UART_ISP --> CortexM
    CoreTransport --> SLIP_ESP --> Xtensa & RISCV
    CoreTransport --> UF2_Gen --> CortexM & RISCV
    CoreTransport --> CDC_UART --> CortexM & Xtensa & RISCV
    DriverHelper -.->|Generates WinUSB INF| CoreTransport
```

- **WinUSB Integration**: On Windows, ST-LINK, CMSIS-DAP, and FTDI probes communicate using Microsoft WinUSB. The built-in `DriverHelperView` generates custom INF configuration files on-the-fly.
- **Linux Permissions**: Communicates via `libusb` and POSIX `termios`. A bundled `99-embedded-ide.udev.rules` file grants non-root access to ST-LINK (0483), CMSIS-DAP (dcd8, 0d28), J-Link (1366), and Raspberry Pi Pico (2e8a).
- **macOS Compatibility**: Uses native IOKit and POSIX serial devices (`/dev/cu.usbmodem*`).

---

## 5. Firmware Build and Deployment Pipeline

```mermaid
sequenceDiagram
    autonumber
    actor Developer
    participant UI as Editor / Toolbar
    participant BuildEngine as core-build
    participant Toolchain as core-toolchain
    participant Output as Build Analyzer & Problems View
    participant Flasher as core-flash / probe-rs
    participant Target as Microcontroller Target

    Developer->>UI: Click "Build Project" (F7 / Ctrl+B)
    UI->>BuildEngine: Start build task (project config + target profile)
    BuildEngine->>Toolchain: Resolve compiler path (GCC / Clang / Cargo)
    BuildEngine->>BuildEngine: Execute build command (CMake / Ninja / Cargo)
    BuildEngine-->>UI: Stream stdout/stderr to Console View
    BuildEngine->>BuildEngine: Parse warnings and errors via regex
    BuildEngine-->>Output: Populate Problems View with diagnostics
    BuildEngine->>BuildEngine: Parse ELF sections (.text, .data, .bss, Flash/RAM)
    BuildEngine-->>Output: Update Build Analyzer memory bars & .su stack depth

    Developer->>UI: Click "Flash & Run" (Ctrl+F5)
    UI->>Flasher: Send ELF / binary path + target MCU
    Flasher->>Target: Halt target & check memory protection (RDP)
    Flasher->>Target: Erase target sectors, program flash pages, verify CRC
    Flasher->>Target: Reset target and run firmware
    Flasher-->>UI: Report flash completion status
```

---

## 6. Debugging Subsystem Architecture

The **Debug** perspective integrates deep silicon diagnostics through `core-debug`:

1. **Probe Abstraction Layer**: Built on top of `probe-rs` with fallback bridges for GDB/MI and OpenOCD.
2. **SVD Peripheral Register Inspector**: Loads CMSIS-SVD XML files for the active target, providing bitfield-level register reading and writing directly over SWD/JTAG.
3. **Live Expressions**: Continuously polls developer-configured RAM addresses during target execution without halting the core.
4. **Cortex-M Fault Analyzer**: Reads CFSR (Configurable Fault Status Register), HFSR (HardFault Status Register), MMFAR (MemManage Fault Address Register), and BFAR (BusFault Address Register), translating raw bitfields into human-readable diagnostics (e.g. *Precise Data Bus Error at address 0x20000100*).
5. **RTOS Task Sentry**: Inspects thread control blocks (TCBs) for FreeRTOS and Rust Embassy to report task states, priorities, runtime statistics, and stack high-water marks.

---

## 7. Data Flow Between UI and Engine

To ensure responsive 60fps frame rates, all data exchange between the immediate-mode UI and background execution engines is decoupled using asynchronous message passing:

```text
[ eframe / egui UI Thread ]
           |
           | Unbounded MPSC Channel (AppCommand)
           v
[ Tokio Background Engine ]
     |---> Toolchain Execution Worker
     |---> Hardware Probe & Flash Worker
     |---> Serial Telemetry Worker (Lock-free Ring Buffer)
     |---> Reverse Engineering & Ghidra Bridge Worker
           |
           | Crossbeam / Tokio Channel (AppEvent)
           v
[ UI State Receiver ] ---> Triggers ctx.request_repaint()
```

This architecture ensures that large ELF parsing, long flash erase cycles, and heavy Ghidra headless analyses never freeze the user interface.

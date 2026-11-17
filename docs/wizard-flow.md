# First-Launch Welcome & New Embedded Project Wizard Flow

This document specifies the exact flow and architecture of the STM32CubeIDE-class First-Launch & New Embedded Project Wizard in **Embedded IDE**.

---

## 1. Wizard Architectural Flow

The wizard guides the developer through a target-aware, 3-step pipeline before initializing the workspace and launching the **Develop** perspective.

```mermaid
flowchart TD
    Start([First Launch / File ▸ New ▸ Embedded Project]) --> Step1[Step 1: Select Target]
    
    subgraph Step 1 Target Select
        T1[Tab 1: MCU / MPU Selector<br/>Live search, vendor, core, flash/RAM filters, sortable table]
        T2[Tab 2: Board Selector<br/>Nucleo, Discovery, ESP32, Pico, NXP, Nordic, Arduino]
        T3[Tab 3: Connected Devices<br/>Live USB enumeration & probe IDCODE detection]
        T4[Tab 4: Custom / Generic<br/>Custom core, memory map, or SVD import]
        
        T1 --> TargetSelected
        T2 --> TargetSelected
        T3 --> TargetSelected
        T4 --> TargetSelected
    end

    Step1 --> Step 1 Target Select
    TargetSelected[Target MCU & Board Selected] --> Step2[Step 2: Select Runtime Framework]
    
    subgraph Step 2 Framework Select
        F1[Bare-metal CMSIS]
        F2[STM32Cube HAL / LL]
        F3[Arduino Framework]
        F4[ESP-IDF + FreeRTOS]
        F5[Zephyr RTOS]
        F6[FreeRTOS Standalone]
        F7[Raspberry Pi Pico SDK]
        F8[NXP MCUXpresso SDK]
        F9[Rust: Embassy / RTIC / cortex-m-rt]
        F10[MicroPython / CircuitPython]
        
        Validation{Compatibility Check}
        F1 --> Validation
        F2 --> Validation
        F3 --> Validation
        F4 --> Validation
        F5 --> Validation
        F6 --> Validation
        F7 --> Validation
        F8 --> Validation
        F9 --> Validation
        F10 --> Validation
    end

    Step2 --> Step 2 Framework Select
    Validation -->|Compatible| FrameworkSelected[Framework Validated]
    Validation -->|Incompatible| DisableReason[Disabled with reason banner]

    FrameworkSelected --> Step3[Step 3: Project Configuration]
    
    subgraph Step 3 Options
        Opt1[Project Name & Workspace Path]
        Opt2[Language: C, C++, Rust, Mixed]
        Opt3[Build Config: Debug / Release, Float ABI, Optimization]
        Opt4[Debug Probe: ST-LINK, CMSIS-DAP, J-Link, ESP-JTAG]
        Opt5[Serial Port & Baud Rate: 115200]
        Opt6[Template Example: Blink, UART Hello, Empty]
        Opt7[Git Init & .gitignore Generation]
    end

    Step3 --> Step 3 Options
    Step 3 Options --> FinishAction[Click Finish]

    FinishAction --> Gen[Project Code Generation<br/>core-project & core-framework]
    Gen --> OpenEditor[Open Develop Perspective<br/>main.c / main.rs in Editor]
    OpenEditor --> Ready([Workbench Ready for Build & Debug])
```

---

## 2. Step Specifications

### Step 1: Target Selection
- **Tabs across top**:
  1. `MCU/MPU Selector`:
     - **Left Filter Panel**: Search text, Silicon Vendor (ST, NXP, Espressif, Raspberry Pi, Nordic), Core family (Cortex-M0/M3/M4/M7/M33, RISC-V, Xtensa), Package, Flash min/max, RAM min/max.
     - **Right Virtual Table**: Live counter `Found Items: N`. Columns: `Reference`, `Vendor`, `Core`, `Flash`, `RAM`, `Max Clock`, `Default Probe`.
     - **Chip Detail Card**: Live datasheet / Reference Manual URLs, memory map layout, peripheral summary.
  2. `Board Selector`:
     - Pre-configured dev boards: Nucleo-F401RE, Blue Pill, Black Pill, ESP32-DevKitC, ESP32-S3-DevKit, Raspberry Pi Pico / Pico 2, FRDM-MCXN947, nRF52840-DK.
     - Selecting a board automatically binds the exact MCU, onboard probe type (ST-LINK, DAPLink, J-Link), and pinout.
  3. `Connected Devices`:
     - Continuously scans USB via `core-detect` and queries probe IDCODEs non-destructively.
     - Displays live connected hardware cards (e.g. `ST-LINK/V2-1 (Nucleo-F401RE) - STM32F401RE on COM3`).
     - One-click selection pre-fills target MCU, debug probe, and serial port.
  4. `Custom / Generic`:
     - Allows entering custom Flash/RAM boundaries and ARM/RISC-V architecture for proprietary or unlisted silicon.

### Step 2: Framework Selection
- Filtered dynamically based on the target selected in Step 1:
  - If STM32: Highlight **STM32Cube HAL**, **STM32Cube LL**, **Bare-metal CMSIS**, **Rust Embassy**.
  - If ESP32: Highlight **ESP-IDF**, **Arduino (ESP32)**, **Rust (esp-hal)**.
  - If RP2040: Highlight **Pico SDK**, **Arduino (arduino-pico)**, **Rust Embassy**.
- Displays required toolchain, build system (`CMake + Ninja`, `Cargo`, `idf.py`), and generated project structure preview.

### Step 3: Project Configuration
- Project Name and Directory.
- Language selection (`C11`, `C++17`, `Rust no_std`).
- Debug Probe selection (pre-filled if a probe was detected in Step 1).
- Starter template selection: `Blink (GPIO LED toggle)`, `UART Hello World`, `Empty Minimal`.
- Version control (`git init` + embedded `.gitignore`).

### Finish Action
- Invokes `core-project` and `core-framework` project generators.
- Emits clean linker script (`.ld`), startup assembly, system clock initialization, and build configs (`CMakeLists.txt` or `Cargo.toml`).
- Transitions workspace to the **Develop Perspective** with `main.*` loaded in the editor, Project Explorer focused, and Build Analyzer initialized.

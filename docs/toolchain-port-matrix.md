# Embedded IDE Toolchain Port & Licensing Matrix

**Host Architecture**: Windows on ARM64 (`aarch64-pc-windows-msvc`)  
**Target Scope**: STM32, ESP32, RP2040, Microchip PIC  
**Status**: Binding Architectural Evaluation

---

## 1. Toolchain Port Matrix

| Target Family | Toolchain / Components | Native Windows ARM64 | Emulation Support (Win11 ARM64) | License | Redistribution Allowed | Bundling Status |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **STM32** (Cortex-M0/M3/M4/M7/M33) | Arm GNU Toolchain (`arm-none-eabi-gcc`, `gdb`, `size`, `objcopy`), OpenOCD / `probe-rs`, CMake, Ninja | CMake & Ninja: **Yes (Native ARM64)**.<br>Arm GNU Toolchain: **x86_64** official, community LLVM/Clang ARM64 | **Supported** via Windows 11 x64 emulation (Prism). Build throughput is high with native Ninja/CMake orchestrator. | GPLv3 with GCC Runtime Library Exception; BSD / Apache-2.0 (CMake/Ninja) | **YES** (Standard open source terms) | **APPROVED (Bundled / Local Auto-Discovery)** |
| **ESP32** (Xtensa LX6/LX7 & RISC-V) | `xtensa-esp32-elf-gcc`, `riscv32-esp-elf-gcc`, `esptool.py` / `espflash`, `openocd-esp32` | Python/`esptool`/`espflash`: **Yes (Native ARM64)**.<br>GCC Cross-compilers: **x86_64** | **Supported** via Windows 11 x64 emulation. `espflash` and serial bridge run 100% native ARM64. | GPLv3 (GCC), Apache-2.0 (esptool, espflash), GPLv2 (OpenOCD) | **YES** (Standard open source terms) | **APPROVED (Bundled / Local Auto-Discovery)** |
| **RP2040 / RP2350** (Cortex-M0+, Hazard3) | `arm-none-eabi-gcc`, `picotool`, CMake, Ninja | CMake & Ninja: **Yes (Native ARM64)**.<br>`picotool`: Native ARM64 buildable | **Supported** via Windows 11 x64 emulation and native utilities. | BSD-3-Clause (Pico SDK, picotool), GPLv3 (GCC) | **YES** (Standard open source terms) | **APPROVED (Bundled / Local Auto-Discovery)** |
| **Microchip PIC** (PIC10/12/16/18, PIC24, dsPIC, PIC32) | MPLAB XC8, XC16, XC32, MPLAB IPE (`ipe_cmd`) | **NO** (Microchip does not release Windows ARM64 builds) | **Emulated** x86/x64 only | **Proprietary Microchip EULA** (Redistribution strictly prohibited) | **NO** (Third-party redistribution prohibited by Microchip EULA without written agreement) | **BLOCKED (Requires External User Installation)** |

---

## 2. In-Depth Toolchain & Licensing Findings

### 2.1 STM32 (ARM Cortex-M)
- **Compiler & Tools**: `arm-none-eabi-gcc`, `arm-none-eabi-g++`, `arm-none-eabi-as`, `arm-none-eabi-ld`, `arm-none-eabi-objcopy`, `arm-none-eabi-size`.
- **Build System**: CMake (v4.1.2 native Windows ARM64) and Ninja (v1.13.2 native Windows ARM64).
- **Debugger**: `probe-rs` (native Rust crate compiled directly into the IDE) and `arm-none-eabi-gdb` / `openocd`.
- **License**: GNU General Public License v3 with Runtime Library Exception. Permissive redistribution of binaries and source code.
- **Decision**: Bundled in `toolchains/stm32/` and auto-discovered from system installations (e.g., `C:\Program Files (x86)\Arm GNU Toolchain arm-none-eabi`).

### 2.2 Espressif ESP32 (Xtensa & RISC-V)
- **Compiler & Tools**: `xtensa-esp32-elf-gcc`, `riscv32-esp-elf-gcc`.
- **Serial Flasher**: `espflash` / `esptool` via the user-mode Universal Serial Bridge.
- **License**: Free and Open Source (Apache 2.0 for Espressif tooling, GPLv3 for GCC cross-compiler).
- **Decision**: Bundled in `toolchains/esp32/` with user-mode serial flashing via `core-serial-bridge`.

### 2.3 Raspberry Pi RP2040 / RP2350
- **Compiler & Tools**: Same ARM GNU Toolchain as STM32, plus `picotool` for UF2/ROM bootloader flashing.
- **License**: BSD-3-Clause and GPLv3.
- **Decision**: Bundled in `toolchains/rp2040/`.

### 2.4 Microchip PIC (XC8, XC16, XC32) - BLOCKED ITEM
- **Licensing Constraint**: Microchip Technology Inc. distributes MPLAB XC Compilers under a proprietary End User License Agreement (EULA). Section 2 ("Grant of License") and Section 3 ("License Restrictions") explicitly prohibit:
  1. Distributing, sublicensing, leasing, renting, or transferring the software or any portion thereof to any third party.
  2. Packaging the compiler binaries inside third-party application distributions or commercial products without a signed OEM distribution contract from Microchip.
  3. Bypassing or automating the registration/node-locking mechanisms of the Free/Standard/PRO editions.
- **Technical Constraint**: Microchip does not maintain or distribute native Windows ARM64 executables.
- **Architectural Resolution**:
  - The IDE **shall not bundle** Microchip XC compiler binaries.
  - The IDE provides an **External Toolchain Detection & Integration Bridge**: the IDE scans standard Microchip installation directories (`C:\Program Files\Microchip\xc8\`, `C:\Program Files\Microchip\xc16\`, `C:\Program Files\Microchip\xc32\`, `C:\Program Files\Microchip\MPLABX\`) and integrates existing user-installed compilers.
  - Flashing requires the user to install MPLAB IPE or use an external programmer like PICkit/ICD via `ipe_cmd.exe`.
  - In the IDE UI, if a PIC project is selected and no local XC toolchain is detected, the IDE displays a clear status: `Toolchain Missing: Microchip MPLAB XC is not installed. Microchip licensing requires manual download from microchip.com`.

---

## 3. Toolchain Directory Layout

The app's self-contained toolchain root is located at `<AppDir>\toolchains\` or `<AppDataDir>\toolchains\`:

```text
<AppInstallDir>/
├── embedded-ide-app.exe
├── start-ide.ps1
├── toolchains/
│   ├── cmake/
│   │   └── bin/
│   │       └── cmake.exe           (Native ARM64)
│   ├── ninja/
│   │   └── bin/
│   │       └── ninja.exe           (Native ARM64)
│   ├── stm32/
│   │   └── 14.2.rel1/
│   │       └── bin/
│   │           ├── arm-none-eabi-gcc.exe
│   │           ├── arm-none-eabi-g++.exe
│   │           ├── arm-none-eabi-size.exe
│   │           ├── arm-none-eabi-objcopy.exe
│   │           └── arm-none-eabi-gdb.exe
│   ├── esp32/
│   │   └── 13.2.0/
│   │       └── bin/
│   │           ├── xtensa-esp32-elf-gcc.exe
│   │           └── riscv32-esp-elf-gcc.exe
│   └── drivers/
│       ├── ch340/
│       │   ├── CH341SER.EXE        (Official WCH Redistributable Installer)
│       │   └── LICENSE.txt
│       ├── cp210x/
│       │   ├── CP210xVCPInstaller_x64.exe (Official Silicon Labs Installer)
│       │   └── LICENSE.txt
│       └── ftdi/
│           ├── CDM212364_Setup.exe (Official FTDI CDM Installer)
│           └── LICENSE.txt
```

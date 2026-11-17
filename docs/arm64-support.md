# Windows on ARM64 Support & Architecture Report

## 1. Host System Verification

The IDE host environment was probed and verified directly:
- **Host OS**: Windows 11 on ARM64 (`PROCESSOR_ARCHITECTURE=ARM64`)
- **Rust Toolchain**: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`
- **Host Target**: `aarch64-pc-windows-gnullvm`
- **Native Execution**: 100% native aarch64 code generation and execution for `embedded-ide-app.exe` and all workspace crates. Zero emulation overhead.

---

## 2. Toolchain Architecture Matrix

| Toolchain / Binary | Native ARM64 Windows Build? | Fallback Mode | UI Label |
|---|---|---|---|
| **Embedded IDE Shell** (`embedded-ide-app`) | **Yes** (`aarch64-pc-windows-gnullvm` / `msvc`) | Native | `Native ARM64` |
| **Rust Toolchain** (`rustc`, `cargo`) | **Yes** (`aarch64-pc-windows-gnullvm`) | Native | `Native ARM64` |
| **rust-analyzer** | **Yes** (aarch64 release available) | Native | `Native ARM64` |
| **LLVM / Clang / clangd** | **Yes** (LLVM provides official aarch64-pc-windows-msvc) | Native | `Native ARM64` |
| **GNU Arm Toolchain** (`arm-none-eabi-gcc`) | Partial (Official ARM releases are predominantly x86_64; community builds exist) | x64 under Windows on ARM emulation | `Emulated (x64)` |
| **OpenOCD** | Partial (x64 builds run under emulation; native builds via MinGW-w64 aarch64) | x64 emulation fallback | `Emulated (x64)` |
| **CMake & Ninja** | **Yes** (Kitware provides native Windows ARM64 builds) | Native | `Native ARM64` |
| **Ghidra Headless** | **Yes** (Requires OpenJDK 21 for Windows ARM64; Decompiler binary built natively or runs under x64 emulation) | Decompiler x64 emulation | `Native JVM + Emulated Decompiler` |

---

## 3. Driver & USB Strategy (User-Space WinUSB)

A key risk on Windows on ARM64 is unsigned or non-ARM64 kernel drivers (e.g. legacy ST-Link or FTDI drivers crashing or failing to load).

**Implementation Strategy**:
1. **User-Space USB**: All debug probe communication (ST-LINK, CMSIS-DAP, J-Link, ESP-JTAG) is conducted using `nusb` in user-space bound to the standard Microsoft **WinUSB** (`winusb.sys`) driver.
2. **Inbox Driver Support**:
   - `winusb.sys` is inbox on Windows 11 ARM64 and digitally signed by Microsoft.
   - `usbser.sys` (CDC-ACM virtual COM ports) is inbox and natively supported on ARM64.
3. **No Kernel Drivers**: The IDE never requires or installs third-party kernel-mode drivers.
4. **User-Space UART Fallback**: For USB-to-UART bridges (CP210x, CH340, FTDI) without vendor ARM64 drivers, `core-transport` provides direct user-space register and line control over WinUSB bulk endpoints.

# Installation & Setup Guide: Embedded IDE

This guide provides step-by-step instructions for installing prerequisites, building from source, setting up embedded toolchains, configuring hardware drivers, and troubleshooting **Embedded IDE**.

---

## 1. Supported Operating Systems & Host Architectures

Embedded IDE compiles into a 100% native binary with zero web runtime overhead:

| Operating System | Target Architecture | Host Toolchain | Verification Status |
|---|---|---|---|
| **Windows 11 / 10** | **ARM64** (`aarch64`) | `aarch64-pc-windows-gnullvm` or `aarch64-pc-windows-msvc` | **Verified Native** (Tested on Windows 11 ARM64) |
| **Windows 11 / 10** | **x86_64** (AMD64) | `x86_64-pc-windows-msvc` | **Supported** |
| **Linux (Ubuntu/Debian/Arch)** | **x86_64** (AMD64) | `x86_64-unknown-linux-gnu` | **Supported** |
| **Linux (Raspberry Pi OS / SBC)** | **ARM64** (`aarch64`) | `aarch64-unknown-linux-gnu` | **Supported** |
| **macOS (Sonoma / Sequoia / Ventura)** | **Apple Silicon** (`aarch64`) | `aarch64-apple-darwin` | **Supported** |
| **macOS (Intel)** | **x86_64** | `x86_64-apple-darwin` | **Supported** |

---

## 2. Prerequisites & Required Tools

### 2.1 Core Rust Toolchain
- **Rust Compiler**: Version **1.80+** (stable or nightly).
- Install via `rustup`:
  ```bash
  # Windows (PowerShell) or Linux/macOS
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  ```

### 2.2 Embedded Cross-Compilers (Target Specific)
Depending on your target silicon, install the relevant compiler:
- **ARM Cortex-M**: GNU Arm Embedded Toolchain (`arm-none-eabi-gcc`).
- **RISC-V**: GNU RISC-V Embedded Toolchain (`riscv-none-elf-gcc`).
- **Espressif ESP32**: ESP-IDF toolchain (`xtensa-esp32-elf-gcc`).
- **Rust Embedded**:
  ```bash
  rustup target add thumbv7em-none-eabihf  # Cortex-M4F / M7
  rustup target add thumbv6m-none-eabi    # Cortex-M0 / M0+ (RP2040)
  rustup target add riscv32imc-unknown-none-elf # RISC-V
  ```

### 2.3 Build Orchestration & Language Servers (Optional but Recommended)
- **CMake & Ninja**: For CMake-based projects (STM32Cube, Pico SDK, Zephyr).
- **clangd**: For semantic C/C++ code navigation and auto-completion.
- **rust-analyzer**: For embedded Rust development.
- **Ghidra**: For advanced decompilation in the Reverse Engineering perspective (requires OpenJDK 21+).

---

## 3. Platform-Specific Setup & System Dependencies

### 3.1 Windows Setup

#### Build Tools
Ensure the C++ build tools are installed:
- Visual Studio Build Tools with the "Desktop development with C++" workload, **or**
- MinGW-w64 / LLVM toolchain.

#### USB & Probe Drivers: Windows on ARM64 Driver Setup Guide

On Windows (x86_64 and ARM64), low-level USB debug probes (such as ST-LINK V2 and ST-LINK V2-1) require the Microsoft **WinUSB** kernel driver (`winusb.sys`) bound to their USB endpoint interface so that user-space tools (`probe-rs`, `openocd`, or direct WinUSB API) can communicate with the hardware without proprietary kernel filter drivers.

##### A. ST-LINK Composite USB Architecture
The ST-LINK V2-1 onboard Nucleo boards exposes three distinct composite interfaces:
* **Interface 0 (MI_00)**: Debug Interface (SWD / JTAG protocol). **Install WinUSB here.**
* **Interface 1 (MI_01)**: Virtual COM Port (CDC serial). **Do NOT touch this.**
* **Interface 2 (MI_02)**: Mass Storage Device (drag-and-drop programming drive, e.g. `NODE_F401RE`). **Do NOT touch this.**

> [!WARNING]
> **CRITICAL: NEVER replace the driver on Interface 1 or Interface 2!**
> - If you replace the driver on **Interface 1 (CDC)** with WinUSB, Windows will no longer register a COM port (e.g. `COM3`), and the IDE's Serial Monitor and UART ISP flasher will report **"No serial port"**.
> - If you replace the driver on **Interface 2 (Mass Storage)**, the Nucleo flash drive will disappear from Windows File Explorer.

##### B. Step-by-Step Zadig Setup Procedure
1. Download [Zadig](https://zadig.akeo.ie/) (ARM64 Windows runs the x86/x64 or ARM64 executable seamlessly via emulation or native execution).
2. Connect your Nucleo board or ST-LINK dongle.
3. In Zadig, open the **Options** menu and click **List All Devices**.
4. Uncheck **Ignore Hubs or Composite Parents** if checked.
5. In the dropdown, look for:
   - For **ST-LINK V2-1 (Nucleo)**: Select **`ST-LINK / Debug (Interface 0)`** (Device ID contains `&MI_00`).
   - For **ST-LINK V2 (USB Dongle)**: Select **`STM32 STLink`** (Single-interface device, VID 0483, PID 3748).
6. Target driver: ensure the right arrow points to **`WinUSB (v6.1.7600.16385)`**.
7. Click **Replace Driver** (or **Install Driver**). Wait for "The driver was installed successfully".

##### C. Disaster Recovery (Restoring Overwritten COM Port or Drive)
If you accidentally replaced the driver on Interface 1 or 2:
1. Open **Device Manager** (`devmgmt.msc`).
2. Expand **Universal Serial Bus devices**.
3. Right-click the misconfigured device (e.g., `ST-LINK VCP` or `Interface 1`) and choose **Uninstall device**.
4. Check **"Attempt to remove the driver for this device"** and click **Uninstall**.
5. In the Device Manager top menu, click **Action -> Scan for hardware changes** (or unplug and reconnect the USB cable). Windows will immediately restore the default Microsoft `usbser.sys` (Serial COM port) or `usbstor.sys` (Mass Storage) driver.

##### D. 64-bit Windows Driver Signing & Custom INF Limitations
Why Zadig or Microsoft OS Descriptors (WCID) are required over manual `.inf` files on Windows ARM64:
- 64-bit Windows (both AMD64 and ARM64) strictly enforces **Kernel-Mode Driver Signature Enforcement (KMSE)**. Custom generated `.inf` files that lack a cryptographically verified Microsoft WHQL or Authenticode catalog signature (`.cat`) cannot be installed by standard Windows users and will fail with error `0x800b0100` (`TRUST_E_NOSIGNATURE`).
- Custom `.inf` installation requires rebooting Windows with "Disable driver signature enforcement" or enabling Test Signing Mode (`bcdedit /set testsigning on`), which poses security risks and enterprise policy violations.
- **Zadig** solves this by packaging Microsoft's pre-signed `winusb.sys` driver catalog, allowing secure, immediate driver binding without requiring test-signing mode.
- Newer ST-LINK firmware versions (V2J28+ / V3) and CMSIS-DAP v2 probes support **Microsoft OS Descriptors (WCID)**, allowing Windows 11 to automatically bind WinUSB upon first connection with zero manual driver installation.

### 3.2 Linux Setup (Ubuntu / Debian / Arch / Fedora)

#### System Libraries
Install graphics and USB dependencies required by `eframe` and `rusb`:

**Ubuntu / Debian**:
```bash
sudo apt-get update
sudo apt-get install -y \
    build-essential \
    pkg-config \
    libudev-dev \
    libusb-1.0-0-dev \
    libfontconfig1-dev \
    libgl1-mesa-dev \
    libx11-dev \
    libxcursor-dev \
    libxi-dev \
    libxrandr-dev \
    libxinerama-dev
```

**Arch Linux**:
```bash
sudo pacman -S --needed base-devel pkgconf systemd libusb fontconfig mesa libx11 libxcursor libxi libxrandr libxinerama
```

**Fedora**:
```bash
sudo dnf install -y gcc gcc-c++ pkgconfig systemd-devel libusb1-devel fontconfig-devel mesa-libGL-devel libX11-devel libXcursor-devel libXi-devel libXrandr-devel libXinerama-devel
```

#### Hardware Permissions (`udev` Rules)
To access USB debug probes (ST-LINK, CMSIS-DAP, J-Link, Raspberry Pi Pico) without root permissions, install the udev rules:

```bash
# Copy rule file to udev rules directory
sudo cp packaging/99-embedded-ide.udev.rules /etc/udev/rules.d/ 2>/dev/null || sudo tee /etc/udev/rules.d/99-embedded-ide.rules << 'EOF'
# ST-LINK V2 / V3
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="3748", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374b", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374e", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="374f", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="0483", ATTRS{idProduct}=="3752", MODE="666", GROUP="plugdev"

# Raspberry Pi Debug Probe / RP2040 Pico
ATTRS{idVendor}=="2e8a", ATTRS{idProduct}=="000c", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="2e8a", ATTRS{idProduct}=="0003", MODE="666", GROUP="plugdev"

# CMSIS-DAP
ATTRS{idVendor}=="0d28", ATTRS{idProduct}=="0204", MODE="666", GROUP="plugdev"
ATTRS{idVendor}=="dcd8", ATTRS{idProduct}=="00da", MODE="666", GROUP="plugdev"

# SEGGER J-Link
ATTRS{idVendor}=="1366", MODE="666", GROUP="plugdev"
EOF

# Reload rules and add current user to plugdev/dialout
sudo udevadm control --reload-rules
sudo udevadm trigger
sudo usermod -aG plugdev,dialout $USER
```
*(Log out and back in for group changes to take effect).*

### 3.3 macOS Setup (Apple Silicon & Intel)

Install Xcode command-line tools:
```bash
xcode-select --install
```
If using Homebrew for cross-compilers:
```bash
brew install --cask gcc-arm-embedded
brew install cmake ninja
```

---

## 4. Cloning and Building from Source

### 4.1 Clone the Repository
```bash
git clone https://github.com/varunkumar898/Embedded-IDE-.git
cd Embedded-IDE-
```

### 4.2 Validate Workspace Compilation
Verify that all 15 crates compile cleanly:
```bash
cargo check --workspace
```

### 4.3 Run the Automated Test Suite
Run unit and integration tests across all workspace crates:
```bash
cargo test --workspace
```

### 4.4 Run Linter (Clippy)
Ensure the workspace satisfies strict linting rules:
```bash
cargo clippy --workspace -- -D warnings
```

### 4.5 Build Optimized Release Binary
To build the optimized native desktop executable:
```bash
cargo build --release -p embedded-ide-app
```
The compiled binary will be placed at:
- **Windows**: `target/release/embedded-ide-app.exe`
- **Linux / macOS**: `target/release/embedded-ide-app`

---

## 5. Running Embedded IDE

### 5.1 Quick Launch via Cargo
```bash
cargo run --release -p embedded-ide-app
```

### 5.2 Windows Batch Script
On Windows workstations, you can launch directly using the provided script:
```cmd
run-ide.bat
```

### 5.3 Diagnostic Logging
To launch with full debug traces:
```bash
# Windows PowerShell
$env:RUST_LOG="debug"; cargo run -p embedded-ide-app

# Linux / macOS
RUST_LOG=debug cargo run -p embedded-ide-app
```

---

## 6. Common Installation Errors & Troubleshooting

| Symptom / Error | Cause | Solution |
|---|---|---|
| `error: linking with link.exe failed` (Windows) | Missing Visual Studio C++ runtime or mismatched architecture. | Install Visual Studio Build Tools or configure `aarch64-pc-windows-gnullvm` with LLVM. |
| `Could not find udev library` (Linux) | Missing `libudev-dev` package. | Run `sudo apt-get install libudev-dev pkg-config`. |
| `X11 connection refused` or OpenGL error (Linux) | Missing X11/Mesa OpenGL driver or running in headless environment without display. | Verify display environment variable (`echo $DISPLAY`) and install `libgl1-mesa-dev`. |
| `Permission denied` opening `/dev/ttyUSB0` or `/dev/ttyACM0` | Missing user group permissions. | Add user to the `dialout` and `plugdev` groups: `sudo usermod -aG dialout,plugdev $USER` and log out. |
| Probe not detected in `Connected Devices` on Windows | Missing WinUSB driver binding. | Open Embedded IDE's **Driver Helper** view or run **Zadig** to install the WinUSB driver for the probe. |
| `clangd not found` warning | Optional C/C++ LSP server is not installed in system PATH. | Install `clangd` via your system package manager or LLVM installer, or specify its absolute path in IDE Settings. |

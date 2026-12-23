# Windows ARM64 Host — Native Programming & Feasibility Notes

**Host Environment Verified:**
- OS: Windows ARM64
- Cross-Compiler: `arm-none-eabi-gcc` (`14.2 rel1`) — installed & verified
- STM32 Flasher CLI: `STM32_Programmer_CLI.exe` — installed & verified
- Espressif Flasher CLI: `esptool.exe` (`Python314-arm64\Scripts\esptool.exe`) — installed & verified
- `probe-rs` (in-process Rust crate): linked in `core-debug` (no external OpenOCD required for supported ARM targets)
- `openocd` / `probe-rs` CLI: **Not installed on PATH** (external process fallback only; never linked into binary)

## Direct Native Programming Paths (Zero-OpenOCD Priority)

| Family | Debug Path | Flash / Upload Path | Status on Hardware |
| :--- | :--- | :--- | :--- |
| **STM32 (F0/F1/F3/F4/H7)** | Native WinUSB ST-LINK (`core-winusb` + `core-debug`) or `probe-rs` in-process | 1. Native WinUSB ST-LINK (`flash_erase_and_program`)<br>2. `STM32_Programmer_CLI.exe`<br>3. Nucleo Mass Storage (`D:\NOD_*`)<br>4. STM32 AN3155 UART ISP (`core-flash::stm32_uart`) | Implemented; requires board plugged in + WinUSB driver bound for native ST-LINK |
| **ESP32 / S2 / S3 / C3 / C6** | Out of scope for in-process `probe-rs` (requires Espressif OpenOCD fork) | `EsptoolFlashingBackend` (`esptool.exe` over COM/USB-CDC, auto-releasing Serial Monitor port) | Implemented; hardware-unverified (no ESP32 board attached yet) |
| **RP2040 / RP2350** | `probe-rs` in-process (CMSIS-DAP / Picoprobe) | UF2 mass-storage (`core-flash::uf2`) / `probe-rs` | Implemented; hardware-unverified |

## Known Host & Driver Caveats on Windows ARM64
1. **COM Port Locking**: Opening the Serial Monitor on `COMx` previously blocked UART/ESP flashing with `Access Denied`. `trigger_flash()` now releases any active Serial Monitor port before uploading and re-opens it afterward.
2. **WinUSB vs ST Stock Driver**: Native `core-winusb` ST-LINK transport requires WinUSB bound to the ST-LINK USB interface. When ST's stock driver is bound instead, `STM32_Programmer_CLI.exe` or Nucleo Mass Storage handles flashing automatically.
3. **Target Binding**: `CMakeLists.txt` and `<project>.ide.toml` must match the selected MCU family before building (`TargetValidator::validate_project_target`).

# STM32 Windows Transport Acceptance Test Checklist

This checklist documents acceptance tests **A through E** for verifying the native Windows on ARM STM32 transport layer without ST-LINK vendor drivers or STM32CubeProgrammer.

---

## Acceptance Test Matrix

| ID | Target / Setup | Interface | Verification Goal |
|---|---|---|---|
| **Test A** | Nucleo-F401RE / Nucleo-F411RE | Onboard ST-LINK (USB) | Direct WinUSB bulk I/O, voltage read, SWD halt, flash write, live VCP serial |
| **Test B** | Standalone ST-LINK V2 or V3 | USB Probe to SWD header | Detection of VID 0x0483 / PID 0x3748 / 0x374F, chip ID read, target reset |
| **Test C** | Bare STM32F103 (Blue Pill) | USB-TTL Adapter (TX/RX/BOOT0/NRST) | Win32 serial 8E1, AN3155 sync (0x7F), GET ID (0x0410), flash programming |
| **Test D** | Nucleo / ST-LINK / TTL Adapter | USB Hotplug & Detach | `WM_DEVICECHANGE` live detection, `⏏ Detach` clean handle release without lock |
| **Test E** | Remote Build Microservice | HTTP (localhost:8080) | Containerized compilation on Docker ARM64, artifact retrieval, and flash |

---

## Detailed Test Procedures

### Test A: Nucleo Board via Onboard ST-LINK (USB)
1. **Hardware Connection**:
   - Plug Nucleo-F401RE into USB port.
   - Verify LD1 (power) is ON and LD2 (COM) blinks.
2. **Driver Verification**:
   - Open Device Manager or run `enumerate_stlink_devices()`.
   - If WinUSB is not bound:
     - Run `pnputil.exe /add-driver stlink_winusb.inf /install` or open Zadig and select WinUSB.
3. **Execution in Embedded IDE**:
   - Open IDE.
   - The status bar displays: `● Probe: ST-LINK/V2-1 (Nucleo Onboard) (WinUSB)`.
   - Core voltage queries ~3.3V (e.g. 3.28V).
   - Click `🔨 Build` -> `⚡ Flash`.
   - Firmware programs successfully into `0x08000000`.
   - Click `🐞 Debug`: Core halts at reset handler, PC shows `0x0800xxxx`. Single-step and run work smoothly.
   - Switch to `📈 Monitor`: Nucleo Virtual COM Port (e.g. `COM4`) streams serial output at 115200 8N1.

---

### Test B: Standalone ST-LINK V2 / V3 Probe
1. **Hardware Connection**:
   - Connect ST-LINK V2 (PID `0x3748`) or V3 (PID `0x374E`/`0x374F`) via USB.
   - Connect SWDIO, SWCLK, GND, and VDD_TARGET to target STM32 board.
2. **Execution**:
   - IDE enumerates probe under SetupAPI.
   - IDE executes `GET_VERSION` (0xF1 0x80) and reads target voltage.
   - IDE reads DBGMCU_IDCODE at `0xE0042000`, identifying part number from `core-device-db`.
   - Press `Reset`: Hardware NRST line pulses low and resets target.

---

### Test C: Bare STM32 via UART Bootloader (AN3155)
1. **Hardware Connection**:
   - Connect USB-TTL adapter (FT232, CP2102, or CH340) to STM32 UART1 (PA9 TX, PA10 RX).
   - Connect DTR to BOOT0, RTS to NRST (or jumper BOOT0 to 3.3V manually).
2. **Execution**:
   - In IDE Flash dialog, select `STM32 UART Bootloader (AN3155)` on selected COM port.
   - IDE automatically configures port to 115200 baud, 8 data bits, Even parity, 1 stop bit (8E1).
   - Trigger boot sequence (DTR=1, RTS pulse).
   - Sync byte `0x7F` receives ACK `0x79`.
   - `GET ID` (0x02) returns `0x0410` (STM32F103 Medium-Density).
   - Mass erase and 256-byte chunk writes complete with 100% progress.
   - `GO` command (0x21) executes target code.

---

### Test D: Live USB Hotplug & Safe Detach
1. **Live Detach**:
   - While serial monitor is streaming on `COM3`, click `⏏ Detach` in toolbar.
   - Verify `DeviceLockManager` releases the Win32 file handle immediately.
   - Status message: `"Probe and serial handles released cleanly. Safe to unplug device."`.
2. **Physical Disconnect / Reconnect**:
   - Unplug USB cable while IDE is open.
   - Status bar updates to `○ Probe: Disconnected (No ST-LINK detected)` without freezing or crashing.
   - Re-plug USB cable: SetupAPI / WM_DEVICECHANGE detects probe within 1 second and re-enables toolbar controls.

---

### Test E: Remote Build Microservice
1. **Start Container**:
   - Run `docker run -d -p 8080:8080 embedded-ide-arm64-build`.
   - Run `curl http://localhost:8080/health` to confirm `status: ready`.
2. **Build and Flash**:
   - In IDE Preferences, enable `Remote HTTP Container`.
   - Click `🔨 Build`: Sources are hashed and uploaded; container runs `arm-none-eabi-gcc` or `cargo build`.
   - Built ELF is cached locally and flashed directly to target via ST-LINK or UART bootloader.

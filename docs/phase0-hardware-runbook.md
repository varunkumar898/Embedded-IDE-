# Phase 0 Hardware Acceptance Runbook

> **Target Platform:** Windows 11 on ARM64 (Qualcomm Snapdragon X Elite / aarch64)  
> **Target Microcontroller:** STM32F103C8T6 (Blue Pill, ARM Cortex-M3)  
> **Debug Probe:** ST-LINK V2 (USB dongle, VID `0x0483`, PID `0x3748`) or ST-LINK V2-1 / V3  
> **Build Server:** WSL2 Ubuntu-24.04 (`aarch64`) with Mini-Dock runtime at `http://127.0.0.1:8080`  
> **Acceptance Standard:** Phase 0 Acceptance Criteria (Tests 1 through 6)

---

## 1. Hardware Pre-Flight Check

Before launching tests, verify physical device detection and driver binding in Windows.

### 1.1 ST-LINK Probe USB Enumeration
Run in PowerShell to query USB devices matching STMicroelectronics VID (`0483`):
```powershell
Get-PnpDevice | Where-Object { $_.InstanceId -like "*VID_0483*" } | Select-Object Status, Class, FriendlyName, InstanceId
```
**Expected Device Manager Entry:**
* **VID / PID:** `USB\VID_0483&PID_3748` (ST-LINK V2) or `PID_374B` (ST-LINK V2-1)
* **Driver Service:** `WinUSB`
* **Device Class:** `Universal Serial Bus devices` or `USBDevice`

> [!NOTE]
> If the device appears under `Universal Serial Bus controllers` with an exclamation mark or uses the proprietary `STTub30` driver, replace the driver on Interface 0 with `WinUSB` using Zadig 2.8+ or the generated INF:
> ```powershell
> pnputil.exe /add-driver stlink_winusb.inf /install
> ```

### 1.2 COM Port Enumeration
Run in PowerShell to detect the active USB-UART adapter or virtual COM port:
```powershell
Get-PnpDevice -Class Ports | Where-Object { $_.Present -eq $true } | Select-Object Status, FriendlyName, InstanceId
```
Or execute the automated test in `core-transport`:
```powershell
cargo test -p core-transport -- discovery::tests::test_live_scan_serial_ports --nocapture
```
**Expected Output:**
Identifies attached FTDI (`VID_0403&PID_6001`), Silicon Labs CP210x (`VID_10C4&PID_EA60`), CH340 (`VID_1A86&PID_7523`), or STMicroelectronics VCP (`VID_0483&PID_374B`).

---

## 2. Hardware Wiring & Configuration

### 2.1 SWD Debug Header (ST-LINK V2 to Blue Pill)
Connect the 4-wire SWD interface between the ST-LINK V2 header and the 4-pin male header on the short edge of the Blue Pill board:

| ST-LINK V2 Pin | Blue Pill Pin | STM32 Pin Name / Pin # | Function |
|---|---|---|---|
| **SWCLK** | **SWCLK** | PA14 (Pin 37) | SWD Clock |
| **SWDIO** | **SWDIO** | PA13 (Pin 34) | SWD Data Input/Output |
| **GND** | **GND** | GND (Pin 19 or 20) | Common Ground Reference |
| **3.3V** | **3.3V** | 3.3V (Pin 18) | Target Power Supply |

> [!CAUTION]
> Do NOT connect both the ST-LINK 3.3V pin AND a USB cable to the Blue Pill's Micro-USB port simultaneously, to prevent power rail conflicts. Power the board via ST-LINK 3.3V or use only GND/SWCLK/SWDIO if USB-powered.

### 2.2 Boot Mode Jumpers
Verify the two yellow boot jumpers on the Blue Pill:
* **BOOT0:** Set to `0` (Jumper bridge positioned toward the interior of the board / nearest to `0`).
* **BOOT1 (PB2):** Set to `0` (Jumper bridge positioned toward the interior of the board / nearest to `0`).

This ensures the core boots from Main Flash memory (`0x08000000`).

### 2.3 USART1 Serial Loopback / Wiring (Test 5)
For Test 5 serial communication, choose either Direct Loopback or USB-TTL Adapter:
* **Direct Loopback (Echo Test):**
  * Place a jumper wire connecting **PA9 (USART1_TX, Pin 30)** directly to **PA10 (USART1_RX, Pin 31)**.
* **USB-TTL Serial Adapter:**
  * Adapter **TX** -> Blue Pill **PA10 (RX, Pin 31)**
  * Adapter **RX** -> Blue Pill **PA9 (TX, Pin 30)**
  * Adapter **GND** -> Blue Pill **GND**

---

## 3. Test Execution Order & Acceptance Criteria

Execute the acceptance tests strictly in the order `Test 2 -> Test 3 -> Test 5 -> Test 6`.

### Test 2: ST-LINK Probe Enumeration
* **Objective:** Verify WinUSB driver binding and probe identification without vendor DLLs.
* **Command:**
  ```powershell
  cargo test -p core-winusb -- enumeration::tests::test_live_devices --nocapture
  ```
* **Expected Output:**
  ```text
  [core-winusb] Probing SetupAPI for device interface {A5DCBF10-6530-11D2-901F-00C04FB951ED}
  [core-winusb] Found 1 ST-LINK device:
    Model: ST-LINK/V2 (Standalone)
    VID: 0x0483, PID: 0x3748
    Path: \\?\usb#vid_0483&pid_3748#...#{a5dcbf10-6530-11d2-901f-00c04fb951ed}
    WinUSB bound: true
  test enumeration::tests::test_live_devices ... ok
  ```
* **PASS Criteria:** Clean exit code `0`, `LIVE_DEVICES_COUNT >= 1`, `WinUSB bound: true`.

---

### Test 3: DBGMCU_IDCODE SWD Target Identification
* **Objective:** Read the 32-bit `DBGMCU_IDCODE` register via direct SWD commands over WinUSB.
* **Command:**
  ```powershell
  powershell -ExecutionPolicy Bypass -File .\start-ide.ps1
  ```
* **Expected Stdout / Status:**
  ```text
  [PASS] Embedded IDE launched successfully.
         PID: <PID> | HWND: <HWND> | Title: 'Embedded IDE - Workbench (Matte Black)'
         Active Session Log: C:\Users\varun\Desktop\Embedded IDE\logs\session_20261119T......log
  ```
* **Session Log Verification:**
  Open the active session log in `logs/` and locate:
  ```text
  [PROBE] [OPEN] ST-LINK V2 opened on WinUSB interface 0
  [SWD] [ENTER] Target SWD line reset and DP switch completed
  [SWD] [IDCODE_READ] DBGMCU_IDCODE: 0x10006410, DEV_ID: 0x410
  [DEVICE] [MATCH] Matched part number STM32F103C8 (Flash: 64 KB, RAM: 20 KB)
  ```
* **PASS Criteria:** DEV_ID matches `0x410` (STM32F103 medium-density). Clone warnings logged if flash register does not match 64 KB or 128 KB.

---

### Test 5: USART1 Telemetry & Loopback
* **Objective:** Verify native Win32 UART streaming at 115200 8N1 without data corruption.
* **Command:**
  ```powershell
  cargo test -p core-serial -- tests::test_serial_port_config_dtr_rts_default_off --nocapture
  ```
  And in the IDE UI:
  1. Switch to the **Monitor** perspective.
  2. Select active COM port (e.g. `COM3`), baud rate `115200`, data bits `8`, parity `None`, stop bits `1`.
  3. Send string: `PING\n`.
* **Expected Output:**
  ```text
  [TX] PING\n
  [RX] PING\n (or PONG\n depending on firmware echo)
  ```
* **PASS Criteria:** Sent bytes match received bytes with 0 packet drops or framing errors.

---

### Test 6: Run / Debug Smoke Test
* **Objective:** Verify compilation via WSL2 build server, flash programming, target halt, PC read, and resume.
* **Execution Flow:**
  1. In the IDE, load project `blinky_stm32f103`.
  2. Click **Build (Ctrl+B)**: Container compiles ELF using `arm-none-eabi-gcc`.
  3. Click **Flash (Ctrl+F)**: Writes ELF chunks into `0x08000000` via ST-LINK SWD.
  4. Click **Debug (F5)**: Halts core, reads Core registers (PC = `0x0800xxxx`, LR, SP), single-steps one instruction, then resumes.
* **Session Log Verification:**
  ```text
  [BUILD] [REMOTE] Build request dispatched to http://127.0.0.1:8080/build
  [BUILD] [STATUS] Remote compilation completed (ELF size: 14280 bytes)
  [FLASH] [WRITE] Programmed 14280 bytes to 0x08000000 (100% verified)
  [DEBUG] [HALT] Core halted at PC 0x0800018C
  [DEBUG] [STEP] Single step executed, new PC 0x08000190
  [DEBUG] [RESUME] Target resumed into normal execution
  ```
* **PASS Criteria:** Full cycle completes with 0 errors; target LED toggles after resume.

---

## 4. Session Logging & Audit Trail

All physical hardware interactions are recorded in structured format under `logs/`:
* **Path:** `logs/session_YYYYMMDDTHHMMSS.log`
* **Timestamp Format:** Standard ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SS.mmmZ`) calculated using Howard Hinnant's civil calendar algorithm.
* **Required Audit Subsystems:**
  * `[SESSION] [START]`
  * `[SERIAL] [ENUMERATE]`
  * `[PROBE] [SCAN]`
  * `[WINUSB] [OPEN]`
  * `[SWD] [DBGMCU_IDCODE]`
  * `[FLASH] [WRITE]`
  * `[DEBUG] [HALT]` / `[DEBUG] [STEP]` / `[DEBUG] [RESUME]`

---

## 5. Troubleshooting Matrix

| Issue | Root Cause | Corrective Action |
|---|---|---|
| **Test 2 Fails:** ST-LINK not detected (`LIVE_DEVICES_COUNT: 0`) | Missing USB connection or unpowered hub | 1. Re-plug ST-LINK into a direct host USB port.<br>2. Run `Get-PnpDevice \| Where-Object { $_.InstanceId -like "*0483*" }`.<br>3. Verify LED on ST-LINK is illuminated. |
| **Test 2 Fails:** `WinUSB bound: false` | Windows assigned ST-LINK mass storage / proprietary driver | 1. Open Zadig.<br>2. Options -> List All Devices.<br>3. Select `ST-LINK (Interface 0)`.<br>4. Select target driver `WinUSB` and click *Replace Driver*. |
| **Test 3 Fails:** SWD line reset fails / IDCODE read `0x00000000` or `0xFFFFFFFF` | Faulty jumper wires or floating NRST pin | 1. Inspect SWCLK (PA14) and SWDIO (PA13) wires.<br>2. Verify Blue Pill power LED is lit.<br>3. Pull NRST low momentarily while initiating SWD connection ("Connect Under Reset"). |
| **Test 3 Fails:** DEV_ID is not `0x410` | Non-standard MCU or counterfeit Blue Pill (e.g. CS32, CKS, GD32) | 1. Check chip markings under magnification.<br>2. If device ID is `0x412` (Low-Density) or `0x414` (High-Density), verify `core-device-db` descriptor.<br>3. If ID is unknown, check clone warning in status bar. |
| **Test 5 Fails:** Serial terminal receives no characters | TX/RX swapped or baud rate mismatch | 1. Confirm PA9 is TX and PA10 is RX on STM32F103.<br>2. If using direct loopback, verify PA9 is firmly bridged to PA10.<br>3. Verify baud rate is set to 115200 with 8N1 in monitor panel. |
| **Test 6 Fails:** Flash write verification mismatch | Flash write protection enabled or BOOT0 set to `1` | 1. Ensure BOOT0 jumper is at `0`.<br>2. Execute SWD mass erase to clear option byte write-protection bits.<br>3. Power-cycle the target board. |

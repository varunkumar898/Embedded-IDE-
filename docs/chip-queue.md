# Microcontroller Family Support Queue

This queue documents the status, gates, and planned phases for microcontroller families supported or queued in the Embedded IDE.

## Strict Phasing & Ground Rules
- A family driver cannot be moved to `Verified / Supported` until Phase 0 passes on physical hardware with timestamped logs attached.
- Driver interfaces and logic-only tests may be developed in code, but physical execution gates remain strictly closed until the target silicon is attached.

---

## Active & Queued Chip Families

| Family | Reference Part / Board | Core | Architecture Driver Status | Simulation Config Status | Hardware Status | Target Gate |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **STM32F4** | STM32F401RE (Nucleo-64) | Cortex-M4F | **Implemented** (`Stm32F4Family`) | **Implemented** (Deep Clock Tree + Pin AF Matrix DS10086/RM0368) | Detected Only / Hardware Unverified | **Phase 0 / Reference** |
| **ESP32** | ESP32-WROOM-32 (Xtensa Dual-Core) | Xtensa LX6 | **Implemented** (`Esp32Family`) | **Implemented** (Multi-Variant Radio Matrix: Classic, S2, C3, S3, C6) | Hardware Unverified | Phase 2 Gate |
| **STM32F1** | STM32F103C8 (Blue Pill) | Cortex-M3 | **Implemented** (`Stm32F1Family`) | Simulation config: queued | Detected Only / Hardware Unverified | **Phase 0 Gate** (Active) |
| **STM32F0** | STM32F030R8 (Nucleo-64) | Cortex-M0 | **Implemented** (`Stm32F0Family`) | Simulation config: queued | Detected Only / Hardware Unverified (Live SWD Handshake Verified: Core ID `0x0BB11477`, DBGMCU `0x440`, Flash `64 KB`) | Phase 0 Gate |
| **STM32F3** | STM32F303RE (Nucleo-64) | Cortex-M4F | Queued (In Device DB) | Simulation config: queued | Hardware Unverified | Phase 1 Gate |
| **STM32G0** | STM32G071RB | Cortex-M0+ | Queued (In Device DB) | Simulation config: queued | Hardware Unverified | Phase 1 Gate |
| **STM32G4** | STM32G474RE | Cortex-M4F | Queued (In Device DB) | Simulation config: queued | Hardware Unverified | Phase 1 Gate |
| **ESP32-S3** | ESP32-S3-DevKitC-1 | Xtensa LX7 | **Implemented** (In `Esp32Family`) | **Implemented** (BLE 5 Only, USB OTG FS, Dual LX7) | Hardware Unverified | Phase 2 Gate |
| **ESP32-C3** | ESP32-C3-DevKitM-1 | RISC-V | **Implemented** (In `Esp32Family`) | **Implemented** (BLE 5 Only, USB Serial/JTAG, Single RISC-V) | Hardware Unverified | Phase 2 Gate |
| **ESP32-C6** | ESP32-C6-DevKitC-1 | RISC-V | **Implemented** (In `Esp32Family`) | **Implemented** (BLE 5.3 + 802.15.4 Thread/Zigbee, Wi-Fi 6) | Hardware Unverified | Phase 2 Gate |
| **RP2040** | Raspberry Pi Pico | Dual Cortex-M0+ | **Implemented** (`Rp2040Family`) | Simulation config: queued | Hardware Unverified | Phase 3 Gate |
| **RP2350** | Raspberry Pi Pico 2 | Dual Cortex-M33 / Hazard3 | Queued | Simulation config: queued | Hardware Unverified | Phase 3 Gate |
| **NRF52** | nRF52840-DK | Cortex-M4F | Queued | Simulation config: queued | Hardware Unverified | Future Phase |

---

## Gate Advancement Conditions
1. **Phase 0 Gate (Current)**:
   - Prove STM32F103C8 Blue Pill end-to-end:
     - WinUSB ST-LINK connection
     - Read physical DBGMCU_IDCODE (DEV_ID `0x410`)
     - Serial bidirectional communication (USART1)
     - Remote build & flash execution
2. **Phase 1 Gate**:
   - Universal ST-LINK SWD driver verification across STM32 families (F0, F1, F3, F4, G0, G4).
3. **Phase 2 Gate**:
   - ESP32 ROM bootloader protocol (SLIP framing, flash stub injection) over USB-UART bridges (FTDI, CP2102, CH340).
4. **Phase 3 Gate**:
   - RP2040 bootrom / picoboot USB flashing and SWD multi-core halt.

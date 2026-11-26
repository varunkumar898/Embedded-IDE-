---
name: Hardware Compatibility Report
about: Report hardware compatibility test results for microcontrollers, boards, or debug probes
title: '[HW-COMPAT] '
labels: ['hardware', 'compatibility']
assignees: ''
---

## Hardware Under Test
- **MCU / SoC**: [e.g. STM32H743ZI, ESP32-S3-WROOM-1, RP2040, nRF52840, LPC55S69]
- **Target Architecture**: [e.g. Cortex-M7, Cortex-M4, Cortex-M0+, RISC-V RV32IMC, Xtensa LX7]
- **Development Board**: [e.g. ST NUCLEO-H743ZI2, Raspberry Pi Pico, ESP32-S3-DevKitC-1]
- **Debug Probe / Interface**: [e.g. ST-LINK V3 On-Board, J-Link PLUS, Raspberry Pi Debug Probe (CMSIS-DAP), Direct USB Bootloader]
- **Connection Interface**: [e.g. SWD @ 4000 kHz, JTAG @ 1000 kHz, USB-CDC UART @ 115200 baud]

## Host System Environment
- **Operating System**: [e.g. Windows 11 ARM64, Ubuntu 22.04 LTS x86_64, macOS Sonoma (M2)]
- **Host Driver / Transport**: [e.g. WinUSB via DriverHelper, Linux udev rules, hidapi / nusb]
- **Embedded IDE Version**: [e.g. 0.1.0 (commit hash)]

## Verification Checklist
Mark which features were tested and their observed status:

- [ ] **Target Detection / IDCODE Read**: Discovered correctly in Connected Devices tab
- [ ] **Flash Programming**: Erase, flash, and verify passed
- [ ] **Halt & Reset**: Target halts and resets cleanly (Normal / Under Reset)
- [ ] **Breakpoints & Stepping**: Source and assembly single-stepping verified
- [ ] **Peripheral SFR Inspection**: Register tree loads and displays accurate values
- [ ] **Live Expressions / Memory Read**: Non-halting reads function as expected
- [ ] **Serial / RTT Telemetry**: Raw text and waveform plots function correctly
- [ ] **Fault Analyzer**: Decodes HardFault / BusFault registers properly (if applicable)

## Observations & Issues
Describe any quirks, required custom reset sequences, timing issues, or driver quirks encountered during testing.

## Log Output
Please attach log output from the IDE Console view:
```text
<paste debug/probe logs here>
```

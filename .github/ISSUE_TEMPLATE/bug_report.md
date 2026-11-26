---
name: Bug Report
about: Create a report to help us improve Embedded IDE
title: '[BUG] '
labels: ['bug', 'triage']
assignees: ''
---

## Bug Description
A clear and concise description of what the bug is.

## Steps to Reproduce
1. Launch Embedded IDE (`cargo run -p embedded-ide-app` or executable)
2. Go to '...'
3. Click on '....'
4. See error

## Expected Behavior
A clear and concise description of what you expected to happen.

## Actual Behavior / Error Logs
Include terminal output, error logs, or console output (e.g. from the IDE Console view or `RUST_LOG=debug` trace):
```text
<paste logs here>
```

## Screenshots
If applicable, add screenshots to help explain your problem.

## Target Hardware & Environment
- **Host OS**: [e.g. Windows 11 (ARM64 / x86_64), Ubuntu 24.04 (x86_64 / aarch64), macOS Sonoma (Apple Silicon / Intel)]
- **Embedded IDE Version/Commit**: [e.g. 0.1.0, commit hash]
- **Target MCU / Board**: [e.g. STM32F401RE Nucleo, RP2040 Pico, ESP32-S3, NXP RT1060]
- **Debug Probe / Connection**: [e.g. ST-LINK V2/V3, CMSIS-DAP, J-Link, Native USB, UART ISP]
- **Toolchain**: [e.g. arm-none-eabi-gcc 13.3, rustc 1.99.1-nightly, clangd 18]

## Additional Context
Add any other context about the problem here (e.g., whether this happens with empty projects or specific frameworks).

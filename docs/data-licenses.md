# Data Licenses & Device Database Attribution

This document details the licensing, attribution, and distribution policies for all silicon targets, memory maps, SVD register definitions, and flash algorithms used within **Embedded IDE**.

---

## 1. Silicon Definitions & Data Sources

| Vendor / Architecture | Primary Metadata Source | Source License | Distribution Policy in Embedded IDE |
|---|---|---|---|
| **ARM Cortex-M (Generic)** | CMSIS 5 / CMSIS 6 Core Packs (ARM Ltd.) | Apache-2.0 | Bundled directly in `core-device-db` with full attribution. |
| **STMicroelectronics (STM32)** | CMSIS Device Family Packs (Keil / ST) | Apache-2.0 / BSD-3-Clause | Memory maps, SVD filenames, and flash algorithms bundled via CMSIS-Pack metadata. ST's proprietary CubeMX database (`db/mcu/*.xml`) is **not** redistributed; local installations can be queried read-only with user consent. |
| **NXP Semiconductors** | NXP MCUXpresso CMSIS-Packs & probe-rs targets | BSD-3-Clause / Apache-2.0 | Bundled directly in `core-device-db`. Covers i.MX RT, LPC, MCX, and Kinetis series. |
| **Espressif (ESP32)** | `esp-idf`, `esp-pacs`, `espflash` | Apache-2.0 | SLIP bootloader magic codes, memory maps, and ROM register offsets included. |
| **Raspberry Pi (RP2040 / RP2350)** | Raspberry Pi Pico SDK & CMSIS-Packs | BSD-3-Clause | Bundled bootloader magic, QSPI flash layout, and SVD links. |
| **Nordic Semiconductor** | Nordic nRF52/nRF53 MDK / CMSIS-Packs | 5-Clause Nordic License / BSD | SoftDevice memory offsets, flash boundaries, and SVD links bundled. |
| **Microchip / Atmel (SAM)** | Microchip DFP / Atmel CMSIS-Packs | Apache-2.0 | Standard memory maps and core clock configurations included. |
| **Texas Instruments (MSP / Tiva)** | TI CMSIS-Packs | BSD-3-Clause | Flash and SRAM memory regions included. |
| **Renesas (RA Series)** | Renesas RA FSP Packs | Apache-2.0 | RA4M1 (Arduino Uno R4) and RA6M4 definitions included. |
| **GigaDevice & WCH** | GigaDevice GD32 DFP & WCH Open Source SDK | Apache-2.0 / MIT | ARM & QingKe RISC-V definitions included. |

---

## 2. Probe-rs Flash Algorithms & Target Definitions

Flash programming algorithms (ELF binaries executed in target SRAM to program internal NOR/NAND flash) are derived from:
- **`probe-rs` Target Database**: Licensed under MIT OR Apache-2.0.
- Algorithms are compiled from open-source CMSIS-Pack flash algorithms using standard ARM Cortex-M ABI.

---

## 3. Local STM32CubeMX / STM32CubeIDE Database Policy

Per Section 6.2 of the Master Prompt:
- STMicroelectronics proprietary CubeMX internal database (`db/mcu/`) is **NOT** bundled or redistributed in binary releases or source repositories.
- If the user has a licensed copy of STM32CubeIDE or STM32CubeMX installed on their machine, Embedded IDE provides a feature:
  `Import Device Database from Local STM32Cube Installation`
- This feature performs a read-only scan of the user's local directory (`C:\ST\STM32CubeIDE_*` or `/opt/st/...`), adhering to ST's end-user license agreement without redistributing any files.

---

## 4. Reverse Engineering Data & Ghidra

- **Ghidra Bridge**: Embedded IDE connects to Ghidra via its headless CLI (`analyzeHeadless`). Ghidra is an external software package created by the NSA, licensed under the **Apache-2.0** license.
- Embedded IDE does **not** vendor Ghidra binaries; it discovers the user's existing `GHIDRA_INSTALL_DIR` or guides downloading official releases.

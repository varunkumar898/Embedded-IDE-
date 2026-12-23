# STM32F103C8T6 UART Echo Test Guide

## 1. Wiring (USB-to-TTL Adapter -> Blue Pill / STM32F103C8T6)
| USB-TTL Pin | STM32F103C8T6 Pin | Notes |
|---|---|---|
| `TXD` | `PA10` (USART1_RX) | Cross-over TX -> RX |
| `RXD` | `PA9` (USART1_TX) | Cross-over RX -> TX |
| `GND` | `GND` | Common ground required |
| `3V3` (optional) | `3.3V` | Only if board is not powered via USB |

## 2. How to Build & Flash (AN3155 UART Bootloader, 115200 8E1)
1. Build `projects/uart_echo/` using `arm-none-eabi-gcc` + `cmake -G Ninja` to produce `uart_echo.bin`.
2. Set `BOOT0` jumper on the Blue Pill to `1` (HIGH) and `BOOT1` to `0` (LOW).
3. Press the `RESET` button on the board.
4. In Embedded Studio Flasher:
   - Select **UART TTL** (`STM32 AN3155 UART ISP`).
   - Select your USB-TTL COM/TTY port.
   - Leave **BOOT0 / Reset** on **Manual (set BOOT0 & Reset)** (default).
   - Click **Flash**.
5. After flashing completes, move `BOOT0` back to `0` (LOW) and press `RESET`.

## 3. What You Should See in Serial Monitor (115200 8N1)
1. Select your port, `115200`, `8N1`, `No Flow`, and click **CONNECT**.
2. Press `RESET` on the STM32F103C8T6 — you should see:
   - `[RX ...] READY STM32F103C8T6`
3. Send `PING` (with `CRLF` or `LF`):
   - `[TX ...] PING | bytes: [50 49 4E 47 0D 0A]`
   - `[RX ...] PONG`
4. Send any other text (for example `temp=25.4`):
   - `[TX ...] temp=25.4 | bytes: [...]`
   - `[RX ...] temp=25.4`
   - Switching to **Plotter** plots `temp = 25.4` from the received line only, and **Hex** shows `[TX]` and `[RX]` byte lines separately.

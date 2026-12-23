# ADR 0002: Firmware–Circuit Lockstep Co-Simulation Scheme

- **Status:** Accepted (Phase P0)
- **Date:** 2026-12-13

## Context

`ide/crates/core-simulation/src/renode.rs` currently hardcodes an STM32F401 `.resc` script and scrapes `PA5` / `USART2` from console text without coupling to ngspice. Phase P4 (`core-cosim`) requires general, multi-MCU firmware-in-the-loop co-simulation.

## Decision

1. **Quantum Lockstep (`Δt`):** Advance Renode in discrete virtual-time quanta (`Δt = 50 µs` default, dynamically refined around digital edges) over Renode's external control interface (replacing console text scraping).
2. **Pin Electrical Coupling:**
   - Renode -> Circuit: Convert timestamped GPIO/PWM/UART/I2C/SPI events into piecewise-linear (`PWL`) voltage sources with `Voh`/`Vol` and `Rout` sourced from `core-device-db`.
   - Circuit -> Renode: Sample analog node voltages at `[t, t+Δt]` end, apply receiver `VIH`/`VIL` hysteresis (or ADC quantization), and inject pin/ADC states back into Renode.
3. **Shared Time Base:** All waveforms and protocol decoders (`core-protocol`) share the exact virtual-time axis and report the synchronization error bound (`≤ Δt`).

## Consequences

- Explicitly not cycle-exact analog feedback for sub-`Δt` transients; this accuracy limit (`Approximation` badge) is surfaced in the Virtual Board UI.
- MCU capability matrix (`Supported | Partial | No`) is generated from real Renode platform `.repl` files.

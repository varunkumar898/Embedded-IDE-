# ADR 0001: Simulation Backend (`SimBackend`)

- **Status:** Accepted (Phase P0)
- **Date:** 2026-12-13
- **Host Measured:** Windows 11 on ARM64 (`aarch64-pc-windows-gnullvm`)

## Context

`core-simulation` currently executes `ngspice_con.exe -b <netlist>` as a subprocess (`toolchains/ngspice/44/bin/ngspice_con.exe`). For Phase P1 (sweeps, Monte Carlo, binary rawfile) and Phase P4 (`core-cosim` firmware-in-the-loop lockstep), we need to decide between:
1. Subprocess execution (`ngspice_con.exe -b`) per run or per time slice.
2. Dynamic in-process loading of `libngspice` (`ngspice.dll` / `libngspice.so` / `libngspice.dylib`) via `libloading`.

## Measurements & Host Findings

- **Binary & DLL inspection (`toolchains/ngspice/44/`):**
  - `ngspice_con.exe` (7,604,224 bytes) and `libomp140.x86_64.dll` (698,784 bytes) are **x86_64** binaries running under Windows ARM64 Prism emulation.
  - **No `ngspice.dll` (`libngspice`) exists** in `toolchains/ngspice/44/`.
  - Even if an x86_64 `ngspice.dll` were obtained, Windows ARM64 cannot load an x86_64 DLL into our native `aarch64-pc-windows-gnullvm` process.
- **Measured subprocess latency (20-node RC ladder, `.tran 100n 50u`):**
  - 20 sequential `ngspice_con.exe -b` runs took **1,906 ms** (**95.30 ms/run** average).
  - Extrapolated 1,000 sequential slices = **~95.3 seconds**.

## Decision

1. Define a backend-agnostic `SimBackend` trait in `core-simulation`.
2. **Batch & Monte Carlo runs (P1):** Use `ngspice_con.exe -b` subprocess execution in a bounded worker pool with binary rawfile (`-r`) output, cleared environment, per-run temp directory, and Windows job-object / timeout enforcement.
3. **Co-simulation (P4):** Keep `SimBackend` abstracted so `ngspice_con.exe` subprocess slicing (or persistent interactive pipe) works on Windows ARM64 today, while allowing an optional `LibNgspiceBackend` when a matching-architecture shared library (`aarch64` on ARM64 Windows/macOS/Linux, `x86_64` on x64 hosts) is available.

## Consequences

- Zero architecture mismatch crashes on Windows ARM64.
- Clean LGPL/BSD-3 process boundary (per `docs/simulation-engine-licensing.md`).
- Subprocess co-simulation overhead (~95 ms per slice) bounds interactive step rates unless a native ARM64 `libngspice` or persistent interactive mode is used.

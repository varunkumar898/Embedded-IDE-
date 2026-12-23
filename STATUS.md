# Implementation Status

This document tracks the features that exist in the current codebase, the crates that implement them, and their verification status. It describes Embedded Studio's own capabilities; it is not a comparison against any other product.

**Workspace root:** 25 crates under `ide/crates/` (see `Cargo.toml`).
**Primary host target:** Windows on ARM64 (`aarch64-pc-windows-gnullvm`).

---

## 1. Workspace Modes

| Mode | Entry point | What it does |
|---|---|---|
| **Circuit Simulation** | `WorkspaceMode::Simulation` | Schematic capture, ngspice netlist execution, transient / AC / DC results, validation cases. |
| **Embedded Firmware (IDE)** | `WorkspaceMode::Ide` | Device selection, project scaffolding, build, flash, debug, serial, analysis, and reverse engineering. |
| **PCB Design & Layout** | `WorkspaceMode::PcbDesign` | Board outline, placement, routing, DRC, KiCad interoperability, and fabrication output. |

---

## 2. Feature Status

| Area | Status | Implementation | Notes |
|---|---|---|---|
| **Workbench shell** | Done | `app` (`egui` + `egui_dock`) | Dockable/tabbed layout, perspectives, persisted layout, frosted-glass and matte-black themes. |
| **First-launch & project wizard** | Done | `app/views/first_run_wizard.rs`, `new_project_wizard.rs` | Vendor / board / target / framework / language / options flow; generated file tree. |
| **Device database** | Done | `core-device-db` | Multi-vendor MCU and board data, multi-index search, CMSIS-Pack `.pdsc` parsing, SVD metadata. |
| **Multi-vendor MCU selector** | Done | `app` new-project and first-run wizards | One searchable list over every device in `core-device-db`; selecting a part sets vendor, family, core, memory, and the default framework. |
| **Vendor project import** | Done | `core-device-db::cubemx_import` | Read-only detection of locally installed ST tool directories to import project/device data. |
| **Editor & LSP** | Done | `core-lsp`, `app/views/editor.rs` | Multi-tab editing, dirty state, syntax coloring, breakpoints, diagnostics. |
| **Project Explorer** | Done | `app/views/project_explorer.rs` | Recursive disk tree, context menus, rename, delete, drag-and-drop. |
| **Build** | Done | `core-build`, `core-toolchain`, `core-project` | CMake (C/C++) and Cargo (Rust) runners; local bundled toolchain resolution; no Docker/WSL dependency. Generated Cortex-M projects include startup code, a linker script sized from the selected MCU, and an objcopy step. |
| **Build analysis** | Done | `core-build`, `app/views/build_analyzer.rs`, `stack_analyzer.rs` | Memory regions/sections, largest symbols, `.su` stack usage, cyclomatic complexity. |
| **Problems view** | Done | `app/views/problems.rs` | Compiler diagnostics with severity filtering. |
| **USB / probe detection** | Done | `core-transport`, `core-detect`, `core-winusb` | Probe enumeration, serial-port enumeration, `DBGMCU_IDCODE` reads, clone/flash-size checks. |
| **Flashing** | Done | `core-flash`, `core-winusb` | Native WinUSB ST-LINK first; fallbacks: `probe-rs`, `OpenOCD`, `STM32CubeProgrammer` CLI, Nucleo mass storage, AN3155 UART ISP. Failures list every backend that was tried or skipped and the reason. |
| **STM32 option bytes** | Done | `core-flash::option_bytes` | RDP level handling with confirmation for irreversible settings. |
| **Debugging** | Partial | `core-debug`, `app` Debug tab | Unified `DebugTransport`: native ST-LINK/SWD (STM32 baseline, no hardware breakpoints) and probe-rs (linked in-process) where a built-in target exists. Halt/resume/reset, real register snapshots, memory, DWARF-resolved source breakpoints, single-step. Hardware evidence is tracked in the matrix below. |
| **Fault analysis** | Done | `core-debug`, `app` fault views | CFSR / HFSR / MMFAR / BFAR decoding and stack-frame unrolling. |
| **RTOS inspection** | Done | `core-debug` | FreeRTOS and Embassy task state, priority, runtime share, stack high-water marks. |
| **Serial monitor** | Done | `core-serial`, `app/views/serial_view.rs` | Native COM enumeration, timestamped TX/RX, hex/ASCII, line endings, plotting. |
| **Driver helper** | Done | `core-serial`, `app/views/driver_helper_view.rs` | WinUSB INF generation and device-status assessment. |
| **Disassembly** | Done | `core-disasm`, `app/views/disasm_view.rs` | DWARF source-to-assembly mapping, linked-ELF disassembly, `-O0` vs `-O3` diff. |
| **Reverse engineering** | Done | `core-re`, `app/views/re_view.rs` | Vector-table recovery, prologue scanning, entropy, strings, FLIRT signatures, Ghidra headless bridge. |
| **Device configuration** | Partial | `core-devconfig` | Pinout model, PLL clock solver, `USER CODE BEGIN/END` preservation, `.ioc` import. Graphical chip-package canvas is not complete. |
| **Circuit simulation** | Done | `core-simulation`, `app/views/simulation_view.rs` | Schematic documents, netlist generation, ngspice discovery and execution, transient / AC / DC parsing, validation. |
| **PCB layout** | Done | `core-pcb`, `app/views/pcb_view.rs` | Board, layers, stackup, nets, traces, vias, ratsnest, alignment/distribution, 3D model view. |
| **Footprints & libraries** | Done | `core-pcb` | IPC-7351 synthesis, MCU footprint generation, curated library, unified component model. |
| **KiCad interoperability** | Done | `core-pcb`, `app/views/pcb_view/` | `.kicad_mod` / `.kicad_sym` / `.kicad_pcb` parse and serialize; project, schematic, and PCB export; additive KiCad Inspector (CLI status, board summary, project bundle export, `.kicad_mod` import preview) in the PCB workspace. |
| **KiCad DRC & fabrication** | Done | `core-pcb::kicad_cli`, `gerber`, `excellon`, `bom` | Real `kicad-cli pcb drc`, RS-274X Gerber export/parse, Excellon drill export, BOM generation. |
| **Remote build backend** | Retained, not selected | `core-build::RemoteBuildBackend` | The dispatcher always selects the local backend. The remote path is not reachable from the current UI build flow. |

### Debug transport matrix (hardware evidence)

A family is only marked verified after halt, registers, a breakpoint hit, and single-step are confirmed on a real board. Target-database coverage alone is not evidence.

| Family | Transport | Status | Board evidence |
|---|---|---|---|
| STM32 | native ST-LINK/SWD (`Auto`); probe-rs selectable | Working for halt/registers/step on the native baseline. probe-rs path **Hardware-unverified**. | Nucleo-F030R8 — probe-rs confirmation pending |
| NXP (i.MX RT, LPC, MCX) | probe-rs | Hardware-unverified | No board connected |
| Nordic (nRF51/52/53/54/91) | probe-rs | Hardware-unverified | No board connected |
| Microchip (SAM D/E) | probe-rs | Hardware-unverified | No board connected |
| Renesas (RA) | probe-rs | Hardware-unverified | No board connected |
| TI (MSP432 / MSPM0 / CC26xx) | probe-rs | Hardware-unverified | No board connected |
| Espressif (ESP32 / C3 / C6) | none | Blocked | No board; probe-rs has no ESP target or ESP USB-JTAG driver; OpenOCD is not installed |

---

## 3. Build, Flash, and Debug Path (current)

1. **Toolchain health**: `BundledToolchainManager` checks the bundled `toolchains/<family>/<version>/bin/` layout, then standard install locations, then `PATH`.
2. **Build**: `trigger_build` runs `core_build::LocalBuildBackend` (CMake or Cargo) and streams logs into the Console and Problems views. Cortex-M projects generated by the wizard contain `startup_cortex_m.s`, `linker.ld`, and a CMake target that links them.
3. **Flash**: the app tries the native WinUSB ST-LINK path, then `FallbackFlashingBackend` in order:
   `probe-rs` → `OpenOCD` → `STM32CubeProgrammer` CLI → Nucleo mass storage, plus AN3155 UART ISP when a serial port is selected. If every path fails, the error names each backend and whether it was skipped or failed.
4. **Debug**: `DebugSession::start` selects the transport from the chip and the user's preference. STM32 defaults to the native ST-LINK/SWD baseline; probe-rs is used wherever it has a built-in target; OpenOCD is only used when it is separately installed *and* a verified config exists. A family with no real transport is refused with the install hint instead of falling back to a mock. The Debug view then reads registers and memory, resolves source breakpoints from the linked ELF's DWARF line table, and drives single-step.

No Docker, WSL, or Mini-Dock process participates in the current build or flash path.

---

## 4. Quality Gates

Run from the workspace root:

```powershell
cargo test --workspace
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```

Current status from the latest local run (2026-12-13):

- `cargo clippy --workspace --all-targets -- -D warnings`: **pass** (exit 0).
- `cargo fmt --all -- --check`: **pass** (exit 0).
- `cargo test --workspace --no-fail-fast -- --test-threads=1`: **279 passed, 4 failed, 0 ignored across 41 test targets** (24 unit/integration + 17 doc-test targets). Including pre-existing `core-build --test real_cmake_e2e` (2 failures), `core-pcb --test integration_self_check` (1), and `core-transport::session_log::tests::test_civil_calendar_algorithm` (1).
  - **Passing:** `test_local_build_runs_natively_without_wsl_or_docker`, the multi-vendor selector tests, the Cortex-M project-generation tests, the flash attempt-reporting tests, and all `core-build`, `core-debug`, `core-detect`, `core-devconfig`, `core-device-db`, `core-disasm`, `core-flash`, `core-framework`, `core-lsp`, `core-pcb` library, `core-project`, `core-re`, `core-serial`, `core-simulation`, `core-toolchain`, `core-winusb`, and app suites.
  - **Pre-existing failure:** `core-pcb --test integration_self_check` reports 54 catalog entries with an intentionally unassigned default footprint (generic symbols and MCU symbols are meant to be assigned later), so its "no orphans" assertion conflicts with the catalog design. Reproduced with the Part A edits stashed at HEAD.
  - **Pre-existing failure:** `core-transport::session_log::test_civil_calendar_algorithm` asserts the current month is `2026-11-`; it fails from 2026-12 onward. The formatter itself is correct for the fixed test vector.

---

## 5. Known Limitations

- **Debug transport coverage**: STM32 keeps the native ST-LINK/SWD baseline for halt, registers, memory, and single-step (that path does not implement hardware breakpoints). probe-rs is linked in-process and selected for NXP, Nordic, Microchip, Renesas, and TI parts that have built-in targets, but none of those families has been confirmed on real hardware yet. Espressif remains blocked: no board, no probe-rs target, no ESP USB-JTAG probe driver, and OpenOCD is not installed. OpenOCD is never linked; fallback configs stay empty until a board-verified config is recorded.
- **Device configuration GUI**: the pinout/clock model is implemented, but the graphical chip-package canvas is incomplete.
- **Remote build backend**: `RemoteBuildBackend` remains in `core-build` for compatibility but is not selected by `BuildBackendDispatcher`; the local toolchain is authoritative.
- **Docker/Mini-Dock assets**: historical scripts and notices remain in the tree for traceability but are not reachable from the application.
- **Optional external tools**: KiCad CLI, ngspice, `probe-rs`, `OpenOCD`, and `STM32CubeProgrammer` are used when present; the UI reports a missing-tool error with the attempted backend list when they are absent.

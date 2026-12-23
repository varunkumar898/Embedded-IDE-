# PCB Integration Status

**Document ID:** PCB-STATUS-2026-11-25
**Scope:** KiCad process-boundary integration in `ide/crates/core-pcb` and `ide/crates/app/src/views/pcb_view.rs`
**Last verified:** 2026-11-25, Windows ARM64 host

---

## 0. Executive Summary

The PCB mode now drives the **real official KiCad CLI** rather than a synthetic checker:

- `kicad-cli pcb drc` produces the DRC data shown in the Problems panel.
- `kicad-cli pcb export gerbers` / `pcb export drill` produce manufacturing data.
- S-expression `.kicad_pcb` / `.kicad_sch` files written by Embedded Studio are accepted by KiCad 10.0.8.
- Real CC-BY-SA 4.0 `.kicad_sym` libraries are parsed, including `(extends ...)` inheritance.

**Correction to the handoff premise:** KiCad *is* installed on this machine and `kicad-cli --version`
returns `10.0.8`. The "KiCad is not installed" code path therefore could not be exercised live;
it was verified by code inspection. All *installed* paths below were executed for real.

| Item | Result |
| --- | --- |
| `kicad-cli --version` | `10.0.8` (exit 0) |
| KiCad binary | `C:\Program Files\KiCad\10.0\bin\kicad-cli.exe` |
| Real DRC on generated board | 16 violations + 11 unconnected items = 27 rows |
| Real Gerber/Drill export | Executed; see §4 |
| Workspace tests | 247 passed, 0 failed |
| `cargo clippy --workspace -- -D warnings` | Pass (exit 0) |
| `cargo fmt --check` | Pass (exit 0) |
| Release build | Pass (`opt-level="z"`, LTO, strip) |

---

## 1. Audit (Before Fixes)

> **Provenance caveat (Rule 1):** `ide/crates/core-pcb/`, `pcb_view.rs`, and `simulation_view.rs`
> are **untracked new files** in this working tree. Git has no committed "before" version of them,
> so the "Was" column is reconstructed from the prior-session handoff plus code archaeology of
> surviving legacy code (`DrcEngine` deprecation, embedded fallback symbol). It is not a git-diff
> reproduction.

| Feature | Was | Evidence / artefact of prior state |
| --- | --- | --- |
| Netlist → `.kicad_pcb` | Stub | File emitted, but never validated by KiCad. Now round-tripped through `kicad-cli pcb drc`. |
| `kicad-cli pcb drc` | Stub | UI used the heuristic `DrcEngine::check`. `drc.rs` retains its `#[deprecated]` marker: "Use KiCadCli::run_drc". |
| `kicad-cli export gerbers` | Missing | No subprocess call existed. `kicad_cli.rs::export_gerbers` is new. |
| `kicad-cli export drill` | Missing | No Excellon subprocess call existed. `export_drill` is new. |
| Shared symbol library | Stub | Hardcoded 4-item list. A one-symbol `Device:R` literal still survives as a last-resort fallback at `shared_library.rs:174`. |
| Derived symbol pins (`extends`) | Missing | Found during this session: `STM32F401RETx` extends `STM32F401R_D-E_Tx`, so it parsed with **0 pins**. |
| `.kicad_sch` export | Missing | `export_kicad_sch` added. |
| DRC severity | Absent | `DrcViolation` had no `severity`; all rows rendered identically. |
| DRC tab/search filtering | Absent | `PcbDrcFilter` + search box added. |
| Synchronised board from schematic | Manual | Mode switch now calls `sync_schematic_to_board` live. |
| Via target layer / net labels / stackup editing | Limited | ComboBox, pad net labels at zoom ≥ 5, editable stackup and net-class `DragValue`s added. |

---

## 2. What Was Fixed in This Change Set

### 2.1 Core (`ide/crates/core-pcb`)

| Area | File | Change |
| --- | --- | --- |
| CLI orchestration | `src/kicad_cli.rs` | Real `KiCadCli::detect/new/run_drc/export_gerbers/export_drill` via `std::process::Command`; JSON DRC report parsing; `KiCadStatus::NotInstalled` carries the official download URL. |
| DRC model | `src/drc.rs` | `DrcViolation.severity` added (`"error"` / `"warning"`); `DrcEngine::check` marked `#[deprecated]` and retained only for tests. |
| Board + schematic export | `src/kicad_pcb_export.rs` | `export_kicad_pcb`, `export_kicad_pro`, and new `export_kicad_sch` (components, labels, wires, sheet instances). |
| Library loading | `src/shared_library.rs` | Real `.kicad_sym` parsing from `resources/kicad-library/symbols/`, cached with `OnceLock`; footprints parsed from real `.kicad_mod` files. |
| Symbol parser | `src/kicad_sym_parser.rs` | **New this session:** parses `(extends "Parent")` and resolves pins/graphics/properties along inheritance chains (depth-capped, cycle-safe). This fixes 0-pin derived MCU symbols. |

### 2.2 Application

| Area | File | Change |
| --- | --- | --- |
| PCB UI | `app/src/views/pcb_view.rs` | Severity-aware DRC tabs (All/Errors/Warnings), search, actionable NotInstalled panel with `Download KiCad` hyperlink, real DRC/export buttons, Sync from Simulation, stackup editor, net-class editor and assignment, via target-layer ComboBox, pad net labels, Gerber round-trip verification. |
| Symbols panel | `app/src/views/simulation_view.rs` | Renders `SharedLibrary::kicad_symbols()` instead of a hardcoded array. |
| Mode switching | `app/src/app.rs` | Entering PCB mode synchronises the Simulation netlist into the board. |
| Screenshot modes | `app/src/main.rs` | `--pcb`, `--pcb-drc`, `--pcb-drc-violation`, `--pcb-export`, `--pcb-stackup`, `--pcb-tab` drive real KiCad paths. |
| Screenshot shutdown | `app/src/app.rs` | Replaced `std::process::exit(0)` inside the egui input closure with `ViewportCommand::Close` after clearing the request, removing a post-capture hang. |

### 2.3 Tests added (tests only grow)

| Test | Purpose |
| --- | --- |
| `kicad_sym_parser::tests::test_parse_resolves_extends_inheritance` | Proves `(extends ...)` pins/properties are inherited. |
| `shared_library::tests::test_shared_library_parses_real_kicad_symbol_files` | Proves `Device:LED` and `MCU_ST_STM32F4:STM32F401RETx` (≥ 64 pins) come from the real CC-BY-SA files, not the one-symbol fallback. |
| `kicad_pcb_export::tests::test_export_kicad_sch_structure_and_balanced_parens` | Structural validation of `.kicad_sch` plus a string-aware parenthesis-balance check. |

---

## 3. Real KiCad Verification (no mocks)

### 3.1 Version / discovery

```
> & "C:\Program Files\KiCad\10.0\bin\kicad-cli.exe" --version
10.0.8
```

`KiCadCli::detect()` finds it through the standard Windows install path list and `KICAD_CLI` /
`KICAD_PATH` overrides (`kicad_cli.rs::find_candidate_paths`).

### 3.2 Real DRC (executed by `--pcb-drc-violation`)

Embedded Studio wrote `%TEMP%\app_pcb_drc\board.kicad_pcb` (27,661 bytes). KiCad then produced
`%TEMP%\app_pcb_drc\drc.json` (20,928 bytes) with schema
`https://schemas.kicad.org/drc.v1.json`, `kicad_version = 10.0.8`, `source = board.kicad_pcb`.

| DRC category | Count |
| --- | --- |
| Violations (`error`) | 7 |
| Violations (`warning`) | 9 |
| Unconnected items | 11 |
| **Rows shown in UI** | **27** |

Observed real rule types: `shorting_items`, `clearance`, `solder_mask_bridge`, `track_dangling`,
`via_dangling`, `silk_overlap`, `silk_over_copper`. The clearance row reports
**measured 0.100 mm vs required 0.200 mm** — the value embedded in the deliberately overlapping
`Net_A` / `Net_B` traces.

![PCB DRC verified](screenshots/pcb_drc_verified.png)

### 3.3 Real library parsing

`--pcb-tab symbols` renders symbols parsed from the real library files, including
`Device:C`, `Device:D`, `Device:L`, `Device:LED`, `Device:R`, `Amplifier_Operational:LM324`,
and `MCU_ST_STM32F4:STM32F401RETx`.

![PCB symbol library](screenshots/pcb_symbols_final.png)

### 3.4 Stackup editor

`--pcb-stackup` opens the Layer Stackup Manager with 2/4/6-layer presets and per-layer
material/thickness/εr `DragValue` and text fields.

![PCB stackup manager](screenshots/pcb_stackup_final.png)

### 3.5 Main PCB canvas

![PCB design](screenshots/pcb_design_final.png)

### 3.6 Board statistics panel

`--pcb-tab board` shows the generated board summary (layers, nets, footprints, net-class and
stackup state) for the synchronised design.

![PCB board statistics](screenshots/pcb_board_final.png)

---

## 4. Manufacturing Export

`--pcb-export` drives `kicad-cli pcb export gerbers` and `kicad-cli pcb export drill`, then
re-parses every exported file with `GerberParser` (`verify_exported_gerbers`).

Verified in this session under `%TEMP%\app_pcb_export\`:

| Artifact | Size | Notes |
| --- | --- | --- |
| `board.kicad_pcb` | 27,433 B | Generated by Embedded Studio |
| `gerbers\board-F_Cu.gtl` | 8,189 B | `%TF.GenerationSoftware,KiCad,Pcbnew,10.0.8*%` |
| `gerbers\board-B_Cu.gbl` | 815 B | Bottom copper |
| `gerbers\board-In1_Cu.g1` | 676 B | Inner 1 |
| `gerbers\board-In2_Cu.g2` | 676 B | Inner 2 |
| `gerbers\board-F_Mask.gts` | 5,141 B | Solder mask |
| `gerbers\board-F_Silkscreen.gto` | 12,086 B | Silkscreen |
| `gerbers\board-Edge_Cuts.gm1` | 580 B | Outline |
| `gerbers\board-job.gbrjob` | 3,247 B | Gerber job file |
| `drill\board.drl` | 414 B | `M48` / `METRIC` Excellon, KiCad 10.0.8 |

The UI reports: **"✓ RS-274X Verification Passed: Parsed 39 primitive(s) across 4 KiCad Gerber
layer(s)"**. The drill file header independently confirms
`; DRILL file KiCad 10.0.8` and `; FORMAT={-:-/ absolute / metric / decimal}`.

![PCB export](screenshots/pcb_export_final.png)

---

## 5. What Requires KiCad Installed

These operations are impossible without a working `kicad-cli`; they were exercised for real on this
machine but will degrade gracefully if KiCad is absent:

- Running authoritative DRC (`kicad-cli pcb drc`).
- Producing RS-274X Gerber and Excellon drill files.
- Opening `.kicad_pcb` / `.kicad_sch` in the real KiCad GUI (not performed; **out of scope** for
  this CLI-boundary integration).
- Any KiCad-side netlist/ERC validation of the exported schematic.

When KiCad is absent, the UI path is:

1. `KiCadCli::detect()` returns `KiCadStatus::NotInstalled { download_url, message }`.
2. DRC/Export buttons clear stale results, set a status message, and the Problems panel renders
   `⚠ <message>` next to a clickable **Download KiCad** link to
   `https://www.kicad.org/download/` (`pcb_view.rs:2545-2558`).
3. No Gerber/DRC result is fabricated.

**Live status of the NotInstalled branch:** NOT EXERCISED on this machine (KiCad 10.0.8 is present).
It is covered by code inspection and by the `NotInstalled` arm of
`kicad_cli::tests::test_kicad_cli_detection_and_version`, which asserts the URL contains
`kicad.org` when the branch is taken. This is stated explicitly rather than claiming a screenshot.

---

## 6. GPLv3 Compliance

This integration uses the **process-boundary pattern only**:

- KiCad application code (GPLv3-or-later) is **never** read, translated, linked, vendored, or
  compiled into any Embedded Studio crate or binary.
- KiCad is invoked exclusively as an external executable through `std::process::Command`
  (`kicad-cli.exe`), with stdout/stderr/exit code and files as the only interface.
- Embedded Studio generates and parses KiCad's **documented open file formats**
  (`.kicad_pcb`, `.kicad_sch`, `.kicad_pro`, `.kicad_sym`, `.kicad_mod`, Gerber RS-274X,
  Excellon), documented at <https://dev-docs.kicad.org/en/file-formats/> (CC-BY-SA 4.0).
- Bundled symbol/footprint assets remain **CC-BY-SA 4.0** with attribution in the UI
  (`[CC-BY-SA 4.0]` badges) and in `docs/third-party-licenses.txt` §4.
- If KiCad is absent, Embedded Studio reports the missing tool and links to the official installer;
  it does not ship or emulate KiCad.

No GPLv3 source code was compiled into `embedded-ide-app.exe`.

---

## 7. Known Limitations / Deferred

| Item | Status | Reason |
| --- | --- | --- |
| Live KiCad GUI open of exported files | NOT RUN | Task scope is CLI process-boundary; GUI automation is out of scope. |
| `kicad-cli sch export netlist` round-trip for exported `.kicad_sch` | Deferred | Current test validates structure + balanced S-expressions only. The file omits full `lib_symbols` definitions, so KiCad may require library resolution. |
| DRC violation marker overlay on canvas | Deferred | Violations are listed in the Problems panel with coordinates; no canvas marker layer yet. |
| Screenshot-mode process lifecycle | Fixed | The capture path previously called `std::process::exit(0)` from inside the egui input closure, which deadlocked the process after the PNG was written (observed 180–580 s until externally killed). It now clears `screenshot_request` and sends `ViewportCommand::Close`, so eframe shuts down normally. Measured on the final binary: design 0.4 s, symbols 1.0 s, board 0.5 s, stackup 0.4 s, export 1.3 s, DRC 2.7 s warm (35.9 s on the first cold run that loads KiCad libraries). Every run exits 0. |

---

## 8. Test-Count Reconciliation (Rule 5)

| Metric | Previous report | This session | Explanation |
| --- | --- | --- | --- |
| App binary tests (`embedded-ide-app`) | 58 | 58 | Unchanged. The prior "58 workspace tests" figure referred to this target only; cargo reported `57 filtered out` + 1 matching test during the color-token check, consistent with 58 total. |
| Workspace total | 244 (measured before edits) | 247 | +3 new tests listed in §2.3. No tests were removed or renamed. |

---

## 9. Reproduction Commands

```powershell
# From C:\Users\varun\Desktop\Embedded IDE (workspace root)
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo build --release

.\target\release\embedded-ide-app.exe --pcb --screenshot docs\screenshots\pcb_design_final.png
.\target\release\embedded-ide-app.exe --pcb --pcb-drc-violation --screenshot docs\screenshots\pcb_drc_verified.png
.\target\release\embedded-ide-app.exe --pcb --pcb-tab symbols --screenshot docs\screenshots\pcb_symbols_final.png
.\target\release\embedded-ide-app.exe --pcb --pcb-tab board --screenshot docs\screenshots\pcb_board_final.png
.\target\release\embedded-ide-app.exe --pcb --pcb-stackup --screenshot docs\screenshots\pcb_stackup_final.png
.\target\release\embedded-ide-app.exe --pcb --pcb-export --screenshot docs\screenshots\pcb_export_final.png
```

Raw command output for the final gate is recorded in
`docs/verify-logs/pcb-final-verify.txt`.

---

## 10. Additive KiCad Inspector (2026-12-14)

The KiCad inspection surface is now available inside the existing PCB Design workspace
(`WorkspaceMode::PcbDesign`) as a collapsible **KiCad Inspector** section in the left panel.
It is additive: the existing schematic/PCB tree, Layers/Nets/Inspect tabs, tool rail, DRC drawer,
Gerber export, and routing paths are unchanged.

| Capability | Implementation |
| --- | --- |
| CLI status | Shows the detected `kicad-cli` version/path or the official download link; **Re-detect** re-runs `KiCadCli::detect()`. |
| Board summary | Read-only footprint/pad/net/trace/via/ratsnest counts and DRC error/warning totals. |
| Project bundle export | Writes `<project>.kicad_pro`, `board.kicad_pcb`, and `board.kicad_sch` to `%TEMP%\embedded_studio_kicad_export`. |
| `.kicad_mod` import | Paste an S-expression, parse with `parse_kicad_mod`, preview package/pad/through-hole counts, then place the footprint at the board centre. |

The inspector reuses the previously unused `PcbViewState::{kicad_import_text,
kicad_preview_footprint, kicad_error}` fields and adds two bookkeeping fields
(`kicad_bundle_dir`, `kicad_detected`). It is implemented as an additive submodule:
`ide/crates/app/src/views/pcb_view/kicad_inspector.rs`, declared from `pcb_view/mod.rs` and
invoked at the end of `render_left_panel` in `pcb_view/panels.rs`.

### 10.1 Verification (this session)

| Gate | Result |
| --- | --- |
| `cargo check -p embedded-ide-app` | Pass (exit 0) |
| `cargo test -p embedded-ide-app` | 54 passed, 0 failed (52 pre-existing + 2 new) |
| `cargo test -p core-pcb --lib` | 36 passed, 0 failed |
| `cargo fmt --check` (workspace) | Pass (exit 0) |
| `cargo clippy --workspace -- -D warnings` | Pass (exit 0) |
| GUI screenshot of the inspector | NOT RUN - the section is collapsed by default and the desktop app was not launched in this session. |

New tests (test-count reconciliation, Rule 5):

- `views::pcb_view::kicad_inspector_tests::test_kicad_import_summary_reports_pads`
- `views::pcb_view::kicad_inspector_tests::test_kicad_mod_parses_for_preview`

The app target previously held 52 tests in this working tree (proved by the targeted run reporting
52 filtered out); it now holds 54. No tests were removed or renamed.
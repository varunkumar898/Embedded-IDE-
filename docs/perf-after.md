# Performance After Optimization ("After" Measurements)

**Host:** Windows 11 on ARM64 (`aarch64-pc-windows-gnullvm`)  
**Binary:** `.\target\release\embedded-ide-app.exe`  
**Build Command:** `cargo build --release`  

---

## 1. Before vs. After Side-by-Side Summary

| Metric | Before (`docs/perf-baseline.md`) | After (Optimized) | Delta |
| :--- | :--- | :--- | :--- |
| **Release Binary Size** | `12,815,360 B` (`12.22 MB`) | `5,862,912 B` (`5.59 MB`) | `-6,952,448 B` (`-54.25%`) |
| **Cold-Start (`MainWindowHandle`)** | `726.3 ms` (3-run avg) | `693.0 ms` (3-run avg) | `-33.3 ms` (`-4.58%`) |
| **Blocking Init Before First Paint** | `2,020.18 ms` (sync scans) | `< 15 ms` (async background thread) | `~2,005 ms` unblocked |
| **Idle CPU Usage (30s)** | `8.594 s` (`28.65%` of 1 core) | `0.188 s` (`0.63%` of 1 core) | `-8.406 s` (`-97.81%`) |
| **Idle Working Set (30s avg / peak)** | `108.88 MB` / `123.18 MB` | `118.40 MB` / `121.16 MB` | Peak `-2.02 MB` |
| **Idle Private Memory (30s avg / peak)** | `76.61 MB` / `82.81 MB` | `79.29 MB` / `82.07 MB` | Peak `-0.74 MB` |

---

## 2. Release Profile Comparison (`opt-level = "s"` vs. `opt-level = "z"`)

All tested with `lto = true`, `codegen-units = 1`, `strip = true`:

| Configuration | Binary Size | Cold-Start (`MainWindowHandle`) | Notes |
| :--- | :--- | :--- | :--- |
| Baseline (no `[profile.release]`) | `12,815,360 B` (`12.22 MB`) | `726.3 ms` | Unstripped, thin/default codegen |
| `opt-level = "s"` | `6,755,840 B` (`6.44 MB`) | `724 ms` | `-47.28%` size vs baseline |
| `opt-level = "z"` | `6,057,472 B` (`5.78 MB`) | `490 ms` | `-52.73%` size vs baseline |
| `opt-level = "z"` + dep trim | `5,862,912 B` (`5.59 MB`) | `693.0 ms` (3-run avg) | `-54.25%` size vs baseline |

**Decision:** `opt-level = "z"` was selected because it produced a `698,368`-byte smaller binary than `opt-level = "s"` with equal or faster cold-start load time.

---

## 3. Startup Profiling Breakdown (Measured Before Async Deferral)

| Init Step | Measured Time (ms) | Action Taken |
| :--- | :--- | :--- |
| `ToolchainManager::scan_all()` | `1,410.11 ms` | Moved to background thread (`StartupDetectMsg::Toolchains`) |
| `KiCadCli::detect()` | `281.53 ms` | Moved to background thread (`StartupDetectMsg::KiCad`) |
| `NgspiceEngine::detect()` | `137.76 ms` | Moved to background thread (`StartupDetectMsg::Ngspice`) |
| `ToolchainManager::scan_rust_targets()` | `86.67 ms` | Moved to background thread (`StartupDetectMsg::RustTargets`) |
| `detect_local_gcc_version()` | `55.50 ms` | Moved to background thread (`StartupDetectMsg::LocalGcc`) |
| `detect_build_server_status()` | `30.07 ms` | Moved to background thread (`StartupDetectMsg::BuildServer`) |
| `theme::Theme::apply` | `1.68 ms` | Kept synchronous (needed for first paint) |
| `DeviceDiscovery::scan_*` | `1.22 ms` | Moved to background thread (`StartupDetectMsg::Devices`) |
| `LspManager::start` | `1.16 ms` | Kept lightweight |
| `PcbViewState::default` | `0.52 ms` | Kept synchronous |
| `check_app_acceptance` | `0.39 ms` | Kept synchronous (license gate) |
| `GhidraHeadlessBridge::detect_ghidra_path()` | `0.20 ms` | Moved to background thread (`StartupDetectMsg::Ghidra`) |
| `DeviceDatabase::new` | `0.10 ms` | Kept synchronous |
| `ChipFamilyRegistry::default` | `0.01 ms` | Kept synchronous |

---

## 4. Idle Resource Usage (30 Seconds, 5-Second Intervals)

| Time (s) | Cumulative CPU (s) | Working Set | Private Memory Size |
| :--- | :--- | :--- | :--- |
| `t = 0s` | `0.563 s` | `121.16 MB` (`127,041,536 B`) | `82.07 MB` (`86,061,056 B`) |
| `t = 5s` | `0.703 s` | `117.94 MB` (`123,666,432 B`) | `78.82 MB` (`82,644,992 B`) |
| `t = 10s` | `0.703 s` | `117.95 MB` (`123,674,624 B`) | `78.82 MB` (`82,653,184 B`) |
| `t = 15s` | `0.703 s` | `117.95 MB` (`123,682,816 B`) | `78.83 MB` (`82,661,376 B`) |
| `t = 20s` | `0.719 s` | `117.95 MB` (`123,682,816 B`) | `78.83 MB` (`82,661,376 B`) |
| `t = 25s` | `0.734 s` | `117.96 MB` (`123,695,104 B`) | `78.84 MB` (`82,673,664 B`) |
| `t = 30s` | `0.750 s` | `117.92 MB` (`123,650,048 B`) | `78.78 MB` (`82,608,128 B`) |

---

## 5. Per-Mode Memory & Mode-Switching Behavior

| Step | Mode State | Working Set | Private Memory Size |
| :--- | :--- | :--- | :--- |
| 1 | Initial (`Simulation`) | `122.20 MB` (`128,139,264 B`) | `81.64 MB` (`85,606,400 B`) |
| 2 | Switched to `Embedded IDE` | `121.49 MB` (`127,389,696 B`) | `80.93 MB` (`84,856,832 B`) |
| 3 | Switched to `PCB Design` | `119.31 MB` (`125,108,224 B`) | `78.73 MB` (`82,558,976 B`) |
| 4 | Switched back to `Simulation` | `119.31 MB` (`125,108,224 B`) | `78.73 MB` (`82,558,976 B`) |

No memory growth or leak across mode transitions; transient per-mode buffers (`exported_gerber_files`, `bom_doc`, `validation_results`, `disassembly`, `re_decompiled_functions`, `memory_browser_data`) are released via `EmbeddedIdeApp::switch_workspace_mode()`.

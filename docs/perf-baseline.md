# Performance Baseline ("Before" Measurements)

**Host:** Windows 11 on ARM64 (`aarch64-pc-windows-gnullvm`)  
**Binary:** `.\target\release\embedded-ide-app.exe`  
**Build Command:** `cargo build --release`  

---

## 1. Release Binary Size

| Metric | Value |
| :--- | :--- |
| File Path | `.\target\release\embedded-ide-app.exe` |
| Exact Size (Bytes) | `12,815,360` bytes |
| Size (MB) | `12.22 MB` |

---

## 2. Cold-Start Time (Process Start → `MainWindowHandle` Resolvable)

Measured across 3 real launches of `.\target\release\embedded-ide-app.exe`:

| Run | Cold-Start Time (ms) | PID |
| :--- | :--- | :--- |
| Run 1 | `618 ms` | 10124 |
| Run 2 | `860 ms` | 21168 |
| Run 3 | `701 ms` | 10512 |
| **Average** | **`726.3 ms`** | — |

---

## 3. Idle Resource Usage (30 Seconds, 5-Second Intervals)

App open and idle (default Simulation mode, no build/simulation/PCB operation running):

| Time (s) | Cumulative CPU (s) | Working Set | Private Memory Size |
| :--- | :--- | :--- | :--- |
| `t = 0s` | `0.188 s` | `41.74 MB` (`43,765,760 B`) | `58.10 MB` (`60,923,904 B`) |
| `t = 5s` | `1.688 s` | `123.18 MB` (`129,163,264 B`) | `82.81 MB` (`86,831,104 B`) |
| `t = 10s` | `2.922 s` | `119.15 MB` (`124,936,192 B`) | `78.79 MB` (`82,612,224 B`) |
| `t = 15s` | `4.313 s` | `119.25 MB` (`125,046,784 B`) | `78.88 MB` (`82,714,624 B`) |
| `t = 20s` | `5.859 s` | `119.58 MB` (`125,386,752 B`) | `79.20 MB` (`83,050,496 B`) |
| `t = 25s` | `7.328 s` | `119.59 MB` (`125,403,136 B`) | `79.22 MB` (`83,066,880 B`) |
| `t = 30s` | `8.781 s` | `119.64 MB` (`125,452,288 B`) | `79.26 MB` (`83,107,840 B`) |

### Idle 30s Summary
- **CPU Delta (30s):** `8.594 s` (`28.65%` of 1 core continuously consumed while idle)
- **Working Set:** Average `108.88 MB`, Peak `123.18 MB`
- **Private Memory Size:** Average `76.61 MB`, Peak `82.81 MB`

---

## 4. Per-Mode Memory & Mode-Switching Behavior

Measured by launching `embedded-ide-app.exe` and switching sequentially between modes (3-second settle per mode):

| Step | Mode State | Working Set | Private Memory Size |
| :--- | :--- | :--- | :--- |
| 1 | Initial (`Simulation`) | `122.48 MB` (`128,425,984 B`) | `82.12 MB` (`86,110,208 B`) |
| 2 | Switched to `Embedded IDE` | `123.10 MB` (`129,077,248 B`) | `82.70 MB` (`86,716,416 B`) |
| 3 | Switched to `PCB Design` | `120.95 MB` (`126,828,544 B`) | `80.54 MB` (`84,455,424 B`) |
| 4 | Switched back to `Simulation` | `119.09 MB` (`124,878,848 B`) | `78.68 MB` (`82,505,728 B`) |

**Observation:** All three mode states (`SimulationViewState`, `PcbViewState`, and IDE panels/device DB/toolchains) are eagerly allocated inside `EmbeddedIdeApp::new()` at startup and remain permanently resident in memory (~80 MB private / ~120 MB WS) regardless of which mode is active.

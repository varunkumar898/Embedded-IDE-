# Workbench Layout Specification: Professional Dark Workbench (Matte Black)

## 1. Architectural Principles
- **100% Viewport Fill**: The layout strictly occupies `100vw × 100vh`. No window scrollbars; all scrolling is internal to individual dock panels.
- **Minimum Resolution**: Target minimum viewport `1100 × 680`. Standard targets: `1366 × 768`, `1920 × 1080`, and `2560 × 1440`.
- **Docking Engine**: Multi-split flexible dock tree (`egui_dock`) with draggable tab headers, panel splitting (horizontal / vertical), panel maximizing (double-click tab), and persistent layout per perspective.
- **Zero Decorative Waste**: No background circles, no gradients, no glass blur, no floating cards. 1px borders (#26262B) with compact 0–2px radii.
- **Real Data Only**: No fabricated memory usage, probe names, or logs. Empty states appear when devices or build outputs are absent with explicit recovery actions.

---

## 2. Shell Layout Hierarchy

```
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ Top Menu Bar (Height: 24px)                                                            │
│ File  Edit  Source  Refactor  Navigate  Search  Project  Run  Window  Help             │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ Main Toolbar (Height: 36px)                                                            │
│ [New▾] [Save] | [Build🔨▾] [Debug🐞▾] [Run▶▾] | [Flash⚡] | Probe▾ Target▾ | [Terminal] │
│                                             [Perspective: Develop | Debug | Config ...] │
├─────────────────┬──────────────────────────────────────────┬───────────────────────────┤
│ LEFT DOCK ZONE  │ CENTER DOCK ZONE                         │ RIGHT DOCK ZONE           │
│ Width: 240px    │ Flexible (Fills remaining width)         │ Width: 260px (Collapsible)│
│ Min: 160px      │ Min: 400px                               │ Min: 180px                │
│                 │                                          │                           │
│ - Project       │ - Code Editor Tabs (Monaco-style)        │ - Outline                 │
│   Explorer      │ - Disassembly (Mixed Source/Asm)         │ - Variables               │
│ - Call Stack    │ - Memory Browser                         │ - Registers / SFRs        │
│   (Debug)       │ - Pinout & Clock Tree (Device Config)    │ - Live Expressions        │
├─────────────────┴──────────────────────────────────────────┴───────────────────────────┤
│ BOTTOM DOCK ZONE (Height: 210px, Min: 120px, Collapsible/Maximizable)                  │
│ Tabs: Problems | Console | Build Analyzer | Stack Analyzer | Serial Terminal | RE Log │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ Status Bar (Height: 24px)                                                              │
│ 🔌 Probe: None (Connect ST-LINK) • 🎯 Target: None • ⚡ 0 MHz • Debug • Ln 1, Col 1 • UTF-8│
└────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 3. Perspectives & Dock Layout Matrix

| Perspective | Left Dock Zone | Center Dock Zone | Right Dock Zone | Bottom Dock Zone |
|---|---|---|---|---|
| **Develop** (Default) | Project Explorer, Outline | Code Editor (`main.c`, `main.rs`) | Outline / Symbol Tree | Problems, Console, Build Analyzer, Stack Analyzer, Serial Terminal |
| **Debug** | Call Stack, Thread / RTOS Tasks | Editor (PC pointer, breakpoints), Disassembly | Variables, Live Expressions, Core Registers, SFRs (Peripherals) | Console, Fault Analyzer, Memory Browser, SWV / ITM Data Trace |
| **Device Config** | Peripherals & Middleware Tree | MCU Pinout Graphic, Clock Tree Graph | Pin Properties & Configuration | Code Generation Preview, Conflict Checker |
| **Monitor** | Devices & COM Port List, Macro List | Serial Terminal (Hex + Formatted Text), Streaming Plotter | Channel Settings (Baud, Parity, Flow, DTR/RTS) | RTT Logs, SWO Viewer, Packet Trace |
| **Reverse Eng.** | Function / Symbol Tree, Base Vectors | Ghidra Decompiler, Assembly Listing | Discovered Functions, FLIRT Signatures | Shannon Entropy Profile, Strings, Cross-References (xrefs) |

---

## 4. Dock Zone Dimensions & Behavior Rules

| Dock Zone | Default Size | Min Size | Split Policy | Behavior on Low Resolution (< 1100px) |
|---|---|---|---|---|
| **Top Menu Bar** | Height: 24px | 24px | Fixed | Text labels compress to icons |
| **Main Toolbar** | Height: 36px | 36px | Fixed | Right-side perspective switches to dropdown |
| **Left Zone** | Width: 240px | 160px | Vertical splits permitted | Collapses to vertical icon strip |
| **Center Zone** | Flexible | 400px × 250px | Horizontal/Vertical tab splits | Always retains priority viewport |
| **Right Zone** | Width: 260px | 180px | Vertical splits permitted | Auto-collapsed into right-side flyout dock |
| **Bottom Zone** | Height: 210px | 120px | Horizontal tabs strip | Auto-collapses to bottom status tab |
| **Status Bar** | Height: 24px | 24px | Fixed | Muted metadata hides gracefully |

---

## 5. Persistence & State Recovery
1. **Layout Serialization**: Serialized per-perspective into `<app_data>/workbench_layout.json`.
2. **Double Click Maximization**: Double clicking any tab header expands that dock zone to 100% of the workbench space; double clicking again restores split proportions.
3. **Persisted Split Proportions**: Splitter drag locations are stored as fractional ratios (0.0 to 1.0) to maintain visual balance when the window is resized.

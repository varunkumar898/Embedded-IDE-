# KiCad Integration Architecture: Process Boundary & Open Data Specifications

## 1. Executive Summary & Legal Boundary

This document defines the architecture connecting **Embedded Studio** with the official **KiCad EDA suite**.

### 1.1 The GPLv3 vs. CC-BY-SA 4.0 Boundary
- **KiCad Application Software**: The compiled KiCad binaries (`kicad.exe`, `pcbnew.exe`, `kicad-cli.exe`, `eeschema.exe`) and their source code are licensed under the **GNU General Public License v3 (GPLv3) or later**.
  - **Non-Infringement & License Preservation**: Embedded Studio **NEVER** statically links, vendor-copies, forks, or embeds KiCad GPLv3 source code into any Embedded Studio binary or crate.
  - **Process-Boundary Orchestration**: Embedded Studio treats KiCad strictly as an external, independent tool invoked through standard operating system process boundaries (`std::process::Command`), identical to how embedded compilers (`arm-none-eabi-gcc`, `riscv32-esp-elf-gcc`) are invoked. Invocation happens via the official `kicad-cli` command-line executable.
  - **Honest Blocking**: If KiCad is not installed on the host machine, Embedded Studio detects its absence, gracefully reports the missing tool, and directs the user to the official installer at [https://www.kicad.org/download/](https://www.kicad.org/download/). Embedded Studio never silently stubs or fabricates PCB/DRC/Gerber outputs.

- **KiCad Component Libraries**: The official symbol and footprint library assets (`kicad-symbols`, `kicad-footprints`) are published by the KiCad library team under the **Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0)** license.
  - Embedded Studio imports and parses open CC-BY-SA 4.0 library files (`.kicad_sym`, `.kicad_mod`).
  - All redistributed library files and internal converted collections retain CC-BY-SA 4.0 attribution in the user interface and in `docs/third-party-licenses.txt`.

```mermaid
flowchart TD
    subgraph EmbeddedStudio["Embedded Studio (Proprietary / Host App)"]
        UI["UI (egui) - Simulation & PCB Design"]
        McuReg["MCU Pin & Peripheral Registry"]
        SharedLib["Unified CC-BY-SA 4.0 Library Browser"]
        GenPCB["KiCad S-Expression Generator"]
        ParseRep["KiCad DRC & Report Parser"]
    end

    subgraph OSBoundary["OS Process Boundary (stdout / stderr / exit code)"]
        CLIExec["kicad-cli.exe (Process Invocation)"]
    end

    subgraph KiCadSuite["Official Unmodified KiCad Application (GPLv3)"]
        PcbDRC["PCB DRC Engine"]
        GerberExp["Gerber Plotter (RS-274X)"]
        DrillExp["Excellon Drill Exporter"]
    end

    subgraph FileSystem["File System Artifacts (Open Text Formats)"]
        KicadPro[".kicad_pro (JSON)"]
        KicadSch[".kicad_sch (S-Expr)"]
        KicadPcb[".kicad_pcb (S-Expr)"]
        DRCReport["drc_report.json / .txt"]
        GerberFiles["*.gbr / *.drl Output"]
    end

    UI --> SharedLib
    McuReg --> GenPCB
    SharedLib --> GenPCB
    GenPCB -->|Writes| KicadPcb
    GenPCB -->|Writes| KicadPro
    GenPCB -->|Writes| KicadSch
    UI -->|Spawns external process| CLIExec
    CLIExec -->|Executes| KiCadSuite
    KiCadSuite -->|Reads| KicadPcb
    KiCadSuite -->|Writes| DRCReport
    KiCadSuite -->|Writes| GerberFiles
    DRCReport -->|Read & Parse| ParseRep
    ParseRep -->|Visual Violations Overlay| UI
    GerberFiles -->|Round-trip Verification| UI
```

---

## 2. KiCad CLI Specification & Targeted Versions

### 2.1 Targeted Version Surface
Embedded Studio targets the modern unified CLI introduced in **KiCad 7.0/8.0 and current in KiCad 10.0.8+ (native ARM64)**.
- **Host Target**: Windows 11 on ARM64 (`aarch64-pc-windows-gnullvm`)
- **Installed Runtime**: `C:\Program Files\KiCad\10.0\bin\kicad-cli.exe`
- **Verified Version**: `10.0.8` (confirmed via `kicad-cli.exe --version`)
- **Official CLI Documentation**: [https://docs.kicad.org/8.0/en/cli/cli.html](https://docs.kicad.org/8.0/en/cli/cli.html)
- **Official File Format Documentation**: [https://dev-docs.kicad.org/en/file-formats/](https://dev-docs.kicad.org/en/file-formats/)
- **Official Symbol/Footprint Specifications**: [https://gitlab.com/kicad/libraries](https://gitlab.com/kicad/libraries)

### 2.2 Orchestration Commands

| Operation | `kicad-cli` Command Shape | Input | Output Artifact |
| :--- | :--- | :--- | :--- |
| **Version Detection** | `kicad-cli --version` | None | `10.0.8` on stdout |
| **Design Rule Check** | `kicad-cli pcb drc --output <report.json> --format json --units mm --severity-all <board.kicad_pcb>` | `.kicad_pcb` | Machine-readable JSON DRC report with coordinate-accurate violations |
| **Gerber Plotting** | `kicad-cli pcb export gerbers --output <dir>/ <board.kicad_pcb>` | `.kicad_pcb` | Standard RS-274X Gerber files (`*-F_Cu.gbr`, `*-B_Cu.gbr`, `*-Edge_Cuts.gbr`, etc.) |
| **Excellon Drill Export** | `kicad-cli pcb export drill --output <dir>/ --format excellon --excellon-units mm <board.kicad_pcb>` | `.kicad_pcb` | Standard Excellon `.drl` drill files |
| **Schematic Netlist Export**| `kicad-cli sch export netlist --format kicadxml --output <net.xml> <board.kicad_sch>` | `.kicad_sch` | XML or IPC-D-356 netlist |


---

## 3. KiCad Open File Format Specifications

Embedded Studio directly synthesizes and parses KiCad's open, human-readable S-expression formats:

### 3.1 `.kicad_pcb` Structure
```scheme
(kicad_pcb
  (version 20240108)
  (generator "Embedded Studio")
  (generator_version "0.1.0")
  (general
    (thickness 1.6)
    (legacy_teardrops no)
  )
  (paper "A4")
  (layers
    (0 "F.Cu" signal)
    (31 "B.Cu" signal)
    (36 "B.SilkS" user "B.Silkscreen")
    (37 "F.SilkS" user "F.Silkscreen")
    (40 "Edge.Cuts" user)
    (44 "F.CrtYd" user "F.Courtyard")
    (45 "B.CrtYd" user "B.Courtyard")
  )
  (setup
    (pad_to_mask_clearance 0.05)
    (pcbplotparams
      (layerselection 0x00010fc_ffffffff)
      (plot_on_all_layers_selection 0x0000000_00000000)
      (disableapertmacros no)
      (usegerberextensions yes)
      (usegerberattributes yes)
      (usegerberadvancedattributes yes)
      (creategerberjobfile yes)
      (dashed_line_dash_ratio 12.000000)
      (dashed_line_gap_ratio 3.000000)
      (svgprecision 4)
      (plotframeref no)
      (viasonmask no)
      (mode 1)
      (useauxorigin no)
      (hpglpennumber 1)
      (hpglpenspeed 20)
      (hpglpendiameter 15.000000)
      (pdf_front_fp_property_popups yes)
      (pdf_back_fp_property_popups yes)
      (dxfline_width 0.100000)
      (dxfstrip_empty_layers yes)
      (dxfpad_mode 0)
      (dxfpad_fill 0)
    )
  )
  (net 0 "")
  (net 1 "GND")
  (net 2 "VCC")
  ;; Footprints with pads, nets, and silkscreen
  (footprint "Resistor_SMD:R_0603_1608Metric"
    (layer "F.Cu")
    (uuid "00000000-0000-0000-0000-000000000001")
    (at 100 100)
    (descr "Resistor SMD 0603 (1608 Metric)")
    (property "Reference" "R1" (at 100 98) (layer "F.SilkS"))
    (property "Value" "10k" (at 100 102) (layer "F.Fab"))
    (fp_line (start -0.8 -0.4) (end 0.8 -0.4) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
    (fp_line (start -0.8 0.4) (end 0.8 0.4) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
    (pad "1" smd roundrect (at -0.825 0) (size 0.9 0.95) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25) (net 1 "GND"))
    (pad "2" smd roundrect (at 0.825 0) (size 0.9 0.95) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25) (net 2 "VCC"))
  )
  ;; Copper routing segments
  (segment (start 100 100) (end 105 100) (width 0.25) (layer "F.Cu") (net 1))
)
```

---

## 4. CC-BY-SA 4.0 Library Data Integration

### 4.1 Single Shared Library Engine
Embedded Studio provides a unified component and footprint repository accessible to both **Simulation Mode** and **PCB Design Mode**:
1. **Symbol Source (`.kicad_sym`)**: Defines electrical pin definitions, graphical symbol primitives, pin numbers, and names.
2. **Footprint Source (`.kicad_mod`)**: Defines physical pad geometry, drills, courtyards, and silkscreen lines.
3. **Simulation Pairing**: Components with SPICE-relevant models (resistors, capacitors, diodes, op-amps, BJTs, MOSFETs) map their schematic pins to SPICE model terminals, while sharing the identical KiCad footprint used by PCB Design.

### 4.2 Legal Attribution Requirement
Whenever KiCad library parts are presented in the UI:
- The component browser explicitly displays a **CC-BY-SA 4.0** badge.
- Tooltips and metadata panels cite the original author: `KiCad EDA Library Team (CC-BY-SA 4.0)`.
- Full license terms are reproduced in `docs/third-party-licenses.txt`.

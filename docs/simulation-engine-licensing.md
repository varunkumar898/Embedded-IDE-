# Simulation Engine Licensing & Redistribution Audit: ngspice

This document details the licensing, redistribution rights, source origins, and compliance requirements for bundling and executing the **ngspice** circuit simulation engine within **Embedded Studio**.

---

## 1. Executive Summary

- **Engine**: `ngspice` (Release 44 / 44+)
- **Primary License**: Modified BSD (BSD-3-Clause) & Spice3f5 Permissive License
- **Integration Architecture**: Subprocess execution via console CLI batch interface (`ngspice_con.exe -b <netlist>`)
- **Distribution Compatibility**: Fully compatible with commercial and open-source distribution without GPL infection of the host application.

---

## 2. Component Licensing Breakdown

| Subsystem | Origin / Author | License | Redistribution Conditions |
|---|---|---|---|
| **Core SPICE3f5 Numerical Engine** | Regents of the University of California (Berkeley) | Modified BSD (3-Clause) | Retain copyright notice and disclaimer in binary distributions. |
| **ngspice Enhancements & Parser** | The ngspice Team (Paolo Nenzi, Holger Vogt, et al.) | BSD-3-Clause / LGPL-2.0+ (Dual/Permissive) | Attribution in Third-Party Notices. |
| **XSPICE Event-Driven & Code Models** | Georgia Tech Research Institute (GTRI / GTRC) | Permissive BSD-style | Notice retention; no endorsement restriction. |
| **CIDER 1D/2D Device Simulator** | UC Berkeley & University of Florida | BSD-style | Notice retention. |
| **KLU Sparse Linear Solver** | SuiteSparse (Timothy A. Davis) | LGPL-2.1+ | Dynamic linking / separate binary permits proprietary host integration. |
| **OpenMP Multi-Threading Runtime (`libomp140.dll`)** | LLVM Project | Apache-2.0 with LLVM Exceptions | Permissive; permits static/dynamic bundling. |

---

## 3. License Analysis & Isolation Boundary

1. **Subprocess Boundary**:
   Embedded Studio executes `ngspice_con.exe` as an independent OS process communicating strictly across standard input/output streams and temporary netlist data files (`.cir`, `.dat`). Under established copyright law and the FSF GPL/LGPL licensing FAQ, executing an independent CLI utility via `fork`/`exec`/`CreateProcess` does not create a derivative work or trigger viral copyleft obligations on the host IDE codebase.

2. **GPL Optional Components Check**:
   Certain optional experimental tools in the ngspice repository (such as `tclspice` or readline wrappers) may carry GPL terms when explicitly enabled. The bundled Windows release (`Spice64` / `ngspice_con.exe`) is built with standard console I/O and KLU/OpenMP, without GPL-only addons, preserving full commercial and permissive redistribution compliance.

3. **Attribution & Notice Placement**:
   The full copyright notice for UC Berkeley and the ngspice project is included in:
   - `docs/third-party-licenses.txt`
   - In-app **About > Third-Party Notices** dialog.

---

## 4. Verification Check

Running `ngspice_con.exe -v` produces the official copyright banner:
```
******
** ngspice-44 : Circuit level simulation program
** Compiled with KLU Direct Linear Solver
** The U. C. Berkeley CAD Group
** Copyright 1985-1994, Regents of the University of California.
** Copyright 2001-2024, The ngspice team.
** Please get your ngspice manual from https://ngspice.sourceforge.io/docs.html
** Please file your bug-reports at https://ngspice.sourceforge.io/bugrep.html
** Creation Date: Dec 29 2024   15:19:38
******
```
This confirms the bundled binary matches the audited version and licensing profile.

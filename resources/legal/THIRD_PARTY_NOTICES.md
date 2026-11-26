# Embedded IDE - Third-Party Software Notices and Attributions

**Document Version:** 1.0.0  
**Effective Date:** YYYY-MM-DD  

> [!WARNING]
> **LEGAL NOTICE & DISCLAIMER:**  
> This notice is a working technical inventory prepared for compliance tracking. It is **not legally final** and does not constitute formal legal counsel. A qualified intellectual property attorney must review this document prior to commercial release. `[LEGAL REVIEW]`

---

## 1. Overview
Embedded IDE ("Software") incorporates open-source and third-party software components. Each component is subject to its own governing license terms. This document details the component inventory, licensing classification, and attribution notices. `[LEGAL REVIEW]`

---

## 2. Core Rust Crates (Binary Dependencies)

The application workspace dependencies are categorized under the following permissive open-source licenses:

### 2.1 MIT License (288 Packages)
Major components including `tokio`, `tracing`, `syn`, `quote`, `proc-macro2`, `serde`, `winit`, `glutin`, and related ecosystem crates are licensed under the MIT License.
* **Full Text Reference:** Section 6.1 of this document.

### 2.2 Apache License 2.0 (227 Packages)
Major components including `eframe`, `egui`, `epaint`, `emath`, `ecolor`, `image`, `camino`, and related crates are licensed under the Apache License, Version 2.0.
* **Full Text Reference:** Section 6.2 of this document.

### 2.3 BSD Licenses
* **BSD-2-Clause:** `memoffset`, `unicode-ident`.
* **BSD-3-Clause:** `regex`, `regex-syntax`, `regex-automata`, `instant`.

### 2.4 Zlib / Libpng Licenses (15 Packages)
Components including `miniz_oxide`, `bytemuck`, `cursor-icon`, `glow`, and `raw-window-handle` are licensed under the Zlib or Zlib-derivative licenses.

### 2.5 Unicode & Unlicense
* **Unicode-3.0 (19 Packages):** ICU and Unicode normalization packages (`icu_locale_core`, `icu_normalizer`, `zerovec`, etc.).
* **Unlicense (6 Packages):** `aho-corasick`, `memchr`, `same-file`, `walkdir`.

---

## 3. Copyleft Audit and Resolution

### 3.1 `r-efi` Crate License Election
* **Crates:** `r-efi@5.3.0`, `r-efi@6.0.0`
* **Upstream License Field:** `MIT OR Apache-2.0 OR LGPL-2.1-or-later`
* **License Election Notice:** Embedded IDE explicitly elects and receives `r-efi` under the terms of the **MIT License**. The copyleft provisions of LGPL-2.1-or-later do not apply to this distribution. `[LEGAL REVIEW]`

---

## 4. Fonts and Typography

* **epaint_default_fonts:** Bundles Hack and Ubuntu fonts for UI rendering.
  * **SIL Open Font License 1.1 (OFL-1.1):** Hack font.
  * **Ubuntu Font Licence 1.0:** Ubuntu font family.
  * **Attribution Notice:** Embedded IDE preserves font copyright notices. The fonts are embedded solely for visual rendering and are not sold as standalone typefaces.

---

## 5. System Runtimes, Toolchains, and Container Services

The following external components are used or orchestrated by Embedded IDE:

### 5.1 Microsoft Edge WebView2 Runtime
* **Component:** Microsoft Edge WebView2 Evergreen Runtime (x64 / ARM64).
* **Licensing:** Microsoft Software License Terms.
* **Distribution Model:** System prerequisite installed via Windows Update or Microsoft Bootstrapper. Not redistributed directly within the IDE binary. `[LEGAL REVIEW]`

### 5.2 Microsoft Visual C++ 2015-2022 Redistributable (ARM64)
* **Component:** `vcruntime140.dll`, `msvcp140.dll`.
* **Licensing:** Microsoft Visual Studio REDIST terms.
* **Distribution Model:** Host platform prerequisite. `[LEGAL REVIEW]`

### 5.3 Arm GNU Toolchain (`arm-none-eabi-gcc`)
* **Component:** GCC ARM Embedded Toolchain (`13.2.1`).
* **Licensing:** GPL-3.0-or-later with GCC Runtime Library Exception (libgcc, libstdc++); Newlib (permissive BSD/MIT/GPL-parts).
* **Distribution Model:** Downloaded and executed inside the WSL2 Ubuntu build container via package manager (`apt-get install gcc-arm-none-eabi`). Not bundled into the host Windows IDE executable. `[LEGAL REVIEW]`

### 5.4 Mini-Dock Runtime (`alphen-box`)
* **Component:** Mini-Dock container isolation engine (`varunkumar898/Mini-Dock`).
* **Licensing:** Apache-2.0 (declared in upstream `Cargo.toml`).
* **Upstream Status:** The upstream repository root currently lacks a standalone `LICENSE` text file. `[LEGAL REVIEW]`
* **Distribution Model:** Built from source inside the WSL2 environment by the user.

### 5.5 Python Build Server
* **Component:** Python 3.12 (`server.py` microservice).
* **Licensing:** Python Software Foundation License (PSFL 2.0).
* **Distribution Model:** Runtime interpreter within WSL2 / Linux build environment.

### 5.6 Hardware Driver Interfaces (ST-LINK & STM32)
* **Notice:** Embedded IDE does **not** bundle proprietary ST-LINK USB drivers (`STTub30.sys`), ST-LINK Server, or STM32CubeProgrammer binaries. Probe communication is implemented natively in pure Rust via Microsoft WinUSB and standard USB/SWD command protocols.

---

## 6. Standard License Text Outlines

### 6.1 MIT License Outline
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files, to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies, subject to preserving copyright and permission notices.

### 6.2 Apache License 2.0 Outline
Licensed under the Apache License, Version 2.0; you may not use this file except in compliance with the License. You may obtain a copy of the License at `http://www.apache.org/licenses/LICENSE-2.0`. Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND.

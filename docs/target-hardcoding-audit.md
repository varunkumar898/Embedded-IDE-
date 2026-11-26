# Target Hardcoding Audit: Embedded IDE Workspace

**Date:** 2026-11-19  
**Host Architecture:** Windows on ARM64 (`aarch64-pc-windows-gnullvm`)  
**Audit Scope:** Verification and categorization of STM32-specific literals, hardcoded part numbers, architectures, clock frequencies, memory capacities, toolchain names, and UI labels across the workspace.

---

## 1. Summary of Matches

| Search String | Location(s) Found | Primary Category | Should Come From Selected Target? |
| :--- | :--- | :--- | :--- |
| **`"CubeIDE"`** | `ide/crates/app/src/app.rs:2168`, `views/first_run_wizard.rs:200`, `docs/*`, `STATUS.md` | Wizard title & comments | **YES (for UI)** — title must dynamically reflect the active/selected family (e.g. "ESP32 Target & Framework Setup"). |
| **`"STM32"`** | `ide/crates/app/src/app.rs:228,235,236,256,257,361,891,1950,1980,2005,2435,2560`, `first_run_wizard.rs`, `flasher_view.rs:226,229` | Default app state, fallback labels, peripheral config views | **YES** — fallbacks, status bar, and toolbar labels must come from applied target, not `"STM32F401RE"`. |
| **`"STM32F401RE"`** | `app.rs:228,236,257,361,2435,2560`, `views/first_run_wizard.rs:43,70,169,828`, `core-detect`, `core-project`, `core-debug`, `core-device-db` | Default target, fallback target, wizard initial selection | **YES** — wizard and workbench must dynamically bind to the loaded project config. |
| **`"STM32Cube"`** | `app.rs:1980`, `views/first_run_wizard.rs:713`, `core-framework/src/lib.rs:32,33,83,86`, `core-device-db/src/cubemx_import.rs` | Framework names, compatibility checking, config generator | **YES** — framework list must be filtered by family so STM32Cube does not appear for ESP32/RP2040. |
| **`"arm-none-eabi"`** | `app.rs:2409,2547`, `core-build/src/runner.rs:282`, `core-framework/src/lib.rs:60`, `core-toolchain/src/lib.rs:49-75` | Toolchain name in status bar, toolchain discovery, runner | **YES** — toolchain name and flags must come from framework capability table and target core (e.g. `xtensa-esp32-elf-gcc` or `cargo`). |
| **`"main.c" as default`** | `app.rs:250,331,348,1197,1212,2212,2243`, `first_run_wizard.rs:179` | Entry file opened upon finish or startup | **YES** — must open the framework's declared entry file (`main/main.c` for ESP-IDF, `Core/Src/main.c` for STM32Cube, `src/main.rs` for Embassy). |
| **`"Cortex-M4"`** | `app.rs:237,257,1708`, `disasm_view.rs:167`, `first_run_wizard.rs:44,53,71,172,663,829`, `core-build`, `core-device-db` | CPU core in default state, wizard defaults, debug thread view | **YES** — core must be sourced from target's `core` property in `DeviceDefinition` / `McuFamily`. |
| **`"512 KB"`** | `first_run_wizard.rs:47,56,173`, `core-device-db/src/lib.rs:149,163` | Flash size in board descriptions and default custom target | **YES** — must be read from device memory map or marked module-dependent. |
| **`"96 KB"`** | `first_run_wizard.rs:47`, `core-device-db/src/lib.rs:150` | RAM size in board description | **YES** — must be read from device memory map. |
| **`"84 MHz"`** | `app.rs:257,270,1961,2572`, `first_run_wizard.rs:47` | Core clock in default project, status bar calculation | **YES** — must be read from target clock hints (`max_sysclk_hz`). |
| **`"Local toolchain"`** | `app.rs:2408,2409,2548` | Toolbar checkbox and status bar label | **YES** — hover tooltip must show the family-specific compiler binary rather than assuming `arm-none-eabi-gcc`. |

---

## 2. File-by-File Detailed Audit

### `ide/crates/app/src/app.rs`
- **Line 228-241:** Initializing `default_device = db.get("STM32F401RE")`, `family: "STM32F4"`, `part_number: "STM32F401RE"`, `core: "Cortex-M4"`, `flash_bytes: 512 * 1024`, `ram_bytes: 96 * 1024`.
  - *Resolution:* When an active `.ide.toml` exists in the workspace or is created by the wizard, the project config drives `active_project`, `active_device`, and memory properties.
- **Line 255-283:** `default_main_c` template hardcodes STM32F401RE HAL code with `SystemClock_Config` and `84 MHz`.
  - *Resolution:* Scaffolding must use the framework capability generator corresponding to the selected framework and family.
- **Line 361:** `MultiCoreManager::cores_for_device("STM32F401RE")`.
  - *Resolution:* Replace with `&target.part_number`.
- **Line 1950, 1961-1964:** Device configuration perspective hardcodes `"📌 MCU PINOUT & CONFIGURATION (STM32F401RE LQFP64)"` and PLL 84 MHz clock tree.
  - *Resolution:* Display the active project target part number and family-appropriate clock tree hint.
- **Line 2168:** `egui::Window::new("CubeIDE Target & Framework Setup")`.
  - *Resolution:* Change window title to `format!("{} Target & Framework Setup", family_name)`.
- **Line 2212:** `let entry_file = if opts.language == Language::Rust { "main.rs" } else { "main.c" }; self.handle_open_file(entry_file);`.
  - *Resolution:* Retrieve `default_entry_file` from the framework capability entry (e.g. `main/main.c` for ESP-IDF, `src/main.rs` for Rust). Ensure `handle_open_file` closes stale tabs or opens the new file path relative to `project_dir`.
- **Line 2408-2409:** Tooltip says `"If arm-none-eabi-gcc is found on PATH..."`.
  - *Resolution:* Make toolchain hover text dynamic based on the active target's required toolchain.
- **Line 2435:** `target_name = self.active_project.as_ref().map(...).unwrap_or_else(|| "STM32F401RE".into())`.
  - *Resolution:* Preserve fallback only when truly no project is open, but display `"None"` or `"No Target Selected"`.
- **Line 2547:** `let ver = self.local_gcc_version.as_deref().unwrap_or("arm-none-eabi-gcc")`.
  - *Resolution:* Use the toolchain associated with the active framework.
- **Line 2560:** Status bar `unwrap_or_else(|| "STM32F401RE".into())`.
  - *Resolution:* Read directly from `active_project`.
- **Line 2566-2573:** Status bar clock hardcoded: `if mcu_name.contains("f103") { 72 } else if ... { 48 } else { 84 }`.
  - *Resolution:* Look up `default_clock_hz` / `clock_hints` from `DeviceDefinition` or `McuFamily`, formatting as `clock_hz / 1_000_000`.

### `ide/crates/app/src/views/first_run_wizard.rs`
- **Line 169:** `selected_mcu_part: "STM32F401RE".into()`.
  - *Resolution:* Default is acceptable as an initial state, but changing target in Step 1 must update all downstream wizard steps and title.
- **Line 200, 275:** `render_wizard_header` hardcodes `"Target & Framework Setup Wizard"`.
  - *Resolution:* Header must state `format!("{} Target & Framework Setup", active_family_name)`.
- **Line 490-496:** Table header `ui.label(RichText::new("Reference").strong()); ...` lacks explicit foreground color tokens.
  - *Resolution:* Apply `MatteBlackTheme::TEXT_1` (or `ObsidianTokens::TEXT_1`) to table headers and selected row text for high contrast.
- **Line 698-709:** Fixed array of all 11 frameworks rendered unconditionally.
  - *Resolution:* Filter list using the framework capability table against `selected_family`. Incompatible frameworks are completely omitted. If 0 frameworks match, disable Next button and display warning.
- **Line 713:** `let (compatible, reason) = fw.is_compatible_with("STMicroelectronics", &state.selected_mcu_part);`.
  - *Resolution:* Pass the true silicon vendor and family name from the selected MCU definition.
- **Line 759-818:** Step 3 Project Options hardcodes generic options without framework-specific parameters.
  - *Resolution:* Add framework-specific fields (e.g. ESP-IDF Target version / component configuration for ESP32; STM32CubeMX settings for STM32).
- **Line 827-829:** Fallback in `build_template_options` hardcodes `TargetVendor::Stm32`, `family: "STM32F4"`, `core: "Cortex-M4"`.
  - *Resolution:* Derive fallback parameters from custom target inputs or selected family driver.

### `ide/crates/app/src/views/project_explorer.rs`
- **Line 234:** Header text displays `{} ({}) • Flash: {} KB | RAM: {} KB`.
  - *Resolution:* Ensure `cfg.target` reflects the applied target. Note module-dependent external flash for ESP32/RP2040.

### `ide/crates/core-framework/src/lib.rs`
- **Line 60:** Maps multiple frameworks to `"arm-none-eabi-gcc"`.
  - *Resolution:* Provide full `FrameworkCapability` table declaring required toolchain per framework (`xtensa-esp32-elf-gcc` / `riscv32-esp-elf-gcc` for ESP-IDF, `cargo` for Embassy, `arm-none-eabi-gcc` for CMSIS/Cube).
- **Line 80-122:** `is_compatible_with` only checks string contains.
  - *Resolution:* Replace with family-based framework filtering via `FrameworkCapability::supports_family(&self, family_name: &str)`.

### `ide/crates/core-device-db/src/lib.rs`
- **Line 449-461:** ESP32 device definition lists `SPI_FLASH: 4096 * 1024`, `DRAM: 320 * 1024`, `240_000_000 Hz`.
  - *Resolution:* Annotate that ESP32 internal memory is 520 KB SRAM (320 KB contiguous DRAM at `0x3FFB0000`, 200 KB IRAM/RTC), while flash is external QSPI/module-dependent (typically 4 MB to 16 MB). Record datasheet citations (`Espressif ESP32 Series Datasheet v4.3, Section 1.3 / Section 3.1.4`).

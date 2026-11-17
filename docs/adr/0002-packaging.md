# ADR 0002: Cross-Platform Packaging, Distribution, and Offline Bundling

## Status
Accepted

## Context
"<ProjectName> IDE" is a high-performance, cross-platform embedded IDE targeting embedded software engineers on Windows, Linux, and macOS (both x86_64 and ARM64/Apple Silicon). Embedded developers often work in offline, air-gapped, or restricted network environments (e.g., industrial lab benches, defense, secure firmware test facilities). 

The application shell is pure Rust using `eframe` / `egui`, eliminating the ~100MB Chromium/Node runtime overhead of Electron and keeping the core binary footprint under 25MB.

To provide a seamless "one-click install" with minimal driver friction and full offline capability, we must establish packaging standards across all tier-1 operating systems.

## Decisions

### 1. Packaging Architecture by Operating System

| Platform | Target Architecture | Primary Installer | Alternative Distribution | Driver / Transport Integration |
|---|---|---|---|---|
| **Windows** | x86_64 | **NSIS (`.exe`) & MSI** via `cargo-dist` | Standalone portable `.zip` | Bundles WinUSB INF driver generator for ST-LINK/CMSIS-DAP, checks registry for USB-Serial VCP |
| **Linux** | x86_64 & aarch64 | **Standalone AppImage** (`.AppImage`) | `.tar.gz` / `.deb` / `.rpm` | Installs `/etc/udev/rules.d/60-embedded-ide-probes.rules` automatically or prompts user |
| **macOS** | Universal (x86_64 + Apple Silicon aarch64) | **Signed & Notarized `.dmg`** | Homebrew Cask | Uses native macOS IOKit USB/CDC drivers (zero third-party kernel extensions required) |

### 2. CI/CD Pipeline (`cargo-dist` + GitHub Actions)
We adopt `cargo-dist` as the primary multi-platform build and release orchestrator:
- Standardized cross-compilation matrix using GitHub Actions hosted runners (`windows-latest`, `ubuntu-latest`, `macos-latest`).
- Automated generation of SHA-256 checksums, release notes from commit history, and installer artifacts.
- Dual-target Darwin universal binary generation via `lipo` (`x86_64-apple-darwin` + `aarch64-apple-darwin`).

### 3. Offline Bundling Strategy
Embedded firmware developers cannot depend on active internet connections during on-target debugging sessions:
1. **Device Packs (`device-packs/`)**: Bundles standard SVD files (STM32F4/F7/H7, i.MX RT1060/RT1170, LPC55S69, ESP32, RP2040, nRF52840) and memory map definitions directly into the application distribution.
2. **Toolchain Manifests**: Ships pre-computed manifest caches for `arm-none-eabi-gcc`, `riscv-none-elf-gcc`, and Rust targets (`thumbv7em-none-eabihf`, `riscv32imc-unknown-none-elf`), allowing the Toolchain Manager to recognize existing host compilers without calling remote APIs.
3. **Firmware Signature Database**: Ships built-in FLIRT bytecode patterns and ARM vector table templates for instant reverse-engineering without downloading external symbol databases.

### 4. Zero-Friction USB Driver Helper
One of the most persistent complaints with embedded tools on Windows is driver misconfiguration (e.g. ST-LINK or CMSIS-DAP bound to proprietary mass storage drivers rather than WinUSB, blocking `probe-rs`). 
- The NSIS installer integrates a post-install checkbox or CLI flag to invoke `core-transport`'s Driver Assessment engine (`DriverHelperView`).
- On Linux, the package post-install script drops `60-embedded-ide-probes.rules` to grant non-root access to ST-LINK, CMSIS-DAP, J-Link, and USB-Serial interfaces.

## Consequences

### Positive
- Ultra-compact binary distribution: entire IDE is under 30MB packaged (compared to 300MB+ for Eclipse/CubeIDE or VS Code).
- Instant startup (< 200ms cold start) compared to Java- or Electron-based IDEs.
- Painless driver installation through guided WinUSB generation and udev rules.
- Fully functional in air-gapped lab environments with bundled SVDs and device definitions.

### Trade-offs & Mitigations
- Code signing certificates are required on Windows (SmartScreen) and macOS (Apple Notarization) to prevent untrusted application warnings; signed through CI secret keys.

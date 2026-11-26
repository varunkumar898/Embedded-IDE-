# Engineering Quality Standards & Verifiable Delivery Contract

**Document ID:** STD-2026-001  
**Status:** Binding Project-Wide Contract  
**Scope:** Applies to all engineering work, modules, and future contributions in Embedded Studio.  
**Platform Host:** Windows on ARM64 (`aarch64-pc-windows-gnullvm`), cross-platform x86_64 Linux/Windows.  

---

## 1. Purpose & Preamble

In the history of this project, discrepancies have occurred where stale binaries were claimed as rebuilt, 0-byte or stub files were described as real or bundled vendor artifacts, test counts drifted without explanation, and host binaries were conflated with target embedded firmware.

This contract defines binding, non-negotiable rules to ensure complete engineering honesty, transparency, reproducibility, and rigorous software verification. A report that violates any rule herein is considered **incomplete and rejected**.

---

## 2. The Nine Binding Rules

### Rule 1: No Fabricated Evidence, Ever
- Every test count, file hash, screenshot, command output, chip ID, or timing measurement quoted in any report must be real, reproduced in that exact session, and traceable to a command actually executed.
- If an environment requirement is unavailable (e.g., physical microcontroller hardware unattached, ST-LINK probe disconnected, remote container network offline), state so plainly: mark the deliverable **NOT RUN** or **BLOCKED** with the exact diagnostic reason.
- Never invent plausible-looking results, test counts, or register dumps.

### Rule 2: No Placeholder Code Presented as Working
- A function or routine that returns a hardcoded, mocked, or synthetic return value must be clearly marked with the comment:
  ```rust
  // MOCK: not yet implemented
  ```
- Such functions must never be documented, claimed, or summarized as "implemented", "working", or "complete" in task summaries or user reports.
- A 0-byte, truncated, or stub file must never be described as "bundled", "installed", or "real".

### Rule 3: No Silent Scope Narrowing
- If a task or specification lists $N$ deliverables and only $M < N$ are delivered, the engineer must explicitly enumerate the remaining $N - M$ uncompleted deliverables, explaining why they were skipped, deferred, or blocked.
- Silently omitting features while implying full completion is a contract violation.

### Rule 4: Verify Claims Against Reality
- A process exit code of 0 is insufficient proof of correct functionality.
- Claims must be validated by inspecting the actual artifact:
  - Binary compilation must be verified by inspecting target architecture (`llvm-readobj`, `llvm-objdump`, or ELF headers to verify `ARM`, `Thumb`, Cortex-M, or `aarch64`).
  - File generation must be verified by inspecting actual non-zero byte size and format validation (e.g., Gerber RS-274X syntax parsing).
  - Flashing must be verified by memory readback and serial handshake verification.

### Rule 5: No Test-Count Drift Without Explanation
- The workspace test suite count is a critical integrity metric.
- If a crate or workspace test count changes between reports, the report must state:
  1. The previous test count and new test count.
  2. The exact names of tests added, removed, or renamed.
  3. The reason for the change, backed by real `git diff` or source inspection.
- Bare numbers with unexplained variances are untrusted and must be investigated.

### Rule 6: Clean Code Standards & Single Source of Truth
- No dead code, orphaned functions, or commented-out debris left behind.
- No duplicate logic across modules that should share one implementation:
  - MCU registers, pin assignments, clock limits, and alternate functions must reside solely in `core-device-db` and be consumed by IDE wizards, Simulation, and PCB Design alike.
  - UI colors must reside solely in `theme.rs` (`MatteBlackTheme`).
- Consistent naming conventions conforming to standard Rust API guidelines.
- Every public struct, enum, and function must have a descriptive doc comment (`///`).

### Rule 7: Static Analysis as an Absolute Gate
- Every milestone, pull request, or task completion report must run:
  1. `cargo clippy --workspace -- -D warnings`
  2. `cargo fmt --check`
- A report cannot claim completion while compiler warnings, clippy warnings, or formatting violations exist, unless a specific lint is explicitly permitted with an in-code `#[allow(...)]` accompanied by a documented architectural justification.

### Rule 8: Architecture Consistency & Module Boundaries
- Before introducing new state, registries, or data structures, inspect existing crates to determine ownership.
- Extend the canonical owner rather than introducing parallel, competing subsystems.
- Preserve workspace mode isolation (`WorkspaceMode::EmbeddedIde`, `WorkspaceMode::Simulation`, `WorkspaceMode::PcbDesign`).

### Rule 9: Strict Non-Infringement & Open Industry Standards
- Do not reverse-engineer, decompile, or copy proprietary vendor software (Altium Designer, Autodesk Eagle, Cadence Allegro, etc.) or their proprietary binary/XML file structures.
- Use open, published, industry-standard EDA formats and conventions:
  - Standard multi-sheet hierarchical schematic conventions.
  - Standard netlists and SPICE net syntax.
  - Open JSON project manifests (`.studioproj`).
  - Standard IPC-7351 footprint naming and dimensional calculations.
  - Standard RS-274X Gerber and Excellon drill formats.

---

## 3. Enforcement & Verification Checklist

Before issuing any report claiming completion, the engineer must verify:
- [ ] `cargo test --workspace` passes cleanly with raw terminal output recorded.
- [ ] `cargo clippy --workspace -- -D warnings` passes with 0 warnings.
- [ ] `cargo fmt --check` passes with 0 diffs.
- [ ] No unconfirmed mock code presented as production logic.
- [ ] All screenshot artifacts exist on disk, are non-empty, and visually match described UI state.
- [ ] Any deferred feature is documented under an explicit "Deferred / Out-of-Scope" heading.

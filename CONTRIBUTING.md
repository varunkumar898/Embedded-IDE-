# Contributing to Embedded IDE

Thank you for your interest in contributing to **Embedded IDE**! We welcome contributions from developers, embedded systems engineers, technical writers, and hardware enthusiasts of all skill levels.

This guide will walk you through setting up your development environment, navigating the codebase, adhering to coding standards, and submitting pull requests.

---

## Code of Conduct

We are committed to providing a friendly, safe, and welcoming environment for all contributors. Please treat everyone with respect, courtesy, and professionalism in all project interactions.

---

## 1. Setting Up Your Development Environment

### 1.1 Prerequisites
Before building Embedded IDE, make sure you have the following installed:

1. **Rust (1.80 or newer)**:
   Install via [rustup](https://rustup.rs/):
   ```bash
   curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
   ```
2. **Git**:
   Ensure Git is configured on your system:
   ```bash
   git --version
   ```
3. **C/C++ Build Tools**:
   - **Windows**: Visual Studio C++ Build Tools or MinGW-w64 / LLVM.
   - **Linux**: `build-essential`, `pkg-config`, `libudev-dev`, `libusb-1.0-0-dev`, `libfontconfig1-dev`, `libgl1-mesa-dev`.
   - **macOS**: Xcode Command Line Tools (`xcode-select --install`).

### 1.2 Recommended Tooling
- **Editor**: VS Code, RustRover, Neovim, or Helix with `rust-analyzer` enabled.
- **Cargo Addons**:
  ```bash
  cargo install cargo-watch  # Optional: for auto-reloading during development
  ```

---

## 2. Forking, Cloning, and Branching

### 2.1 Fork and Clone
1. Fork the repository on GitHub: [https://github.com/varunkumar898/Embedded-IDE-](https://github.com/varunkumar898/Embedded-IDE-)
2. Clone your fork locally:
   ```bash
   git clone https://github.com/<your-username>/Embedded-IDE-.git
   cd Embedded-IDE-
   ```
3. Add the upstream repository:
   ```bash
   git remote add upstream https://github.com/varunkumar898/Embedded-IDE-.git
   ```

### 2.2 Branch Naming Conventions
Always create a new branch off `main` for your work. Use descriptive prefixes:
- `feat/<feature-name>`: New feature or capability (e.g. `feat/stm32-h7-svd-parser`)
- `fix/<bug-description>`: Bug fix (e.g. `fix/serial-plotter-overflow`)
- `docs/<topic>`: Documentation updates (e.g. `docs/install-guide-arch`)
- `refactor/<subsystem>`: Code refactoring without behavior change (e.g. `refactor/dock-state`)
- `test/<test-scope>`: Adding or improving tests (e.g. `test/an3155-bootloader`)

```bash
git checkout -b feat/my-new-feature main
```

---

## 3. Workspace Layout & Where to Make Changes

Embedded IDE is split into 15 focused workspace crates under `ide/crates/`:

| Crate Path | Purpose |
|---|---|
| `ide/crates/app` | GUI application shell, docking layout, themes, and views. |
| `ide/crates/core-project` | Project descriptor, workspace files, and template management. |
| `ide/crates/core-framework` | 13 embedded framework template generators (HAL, LL, Zephyr, FreeRTOS, Rust). |
| `ide/crates/core-toolchain` | Toolchain auto-detection and executable resolution. |
| `ide/crates/core-build` | Build runner, diagnostics parser, memory analyzer, and `.su` stack parser. |
| `ide/crates/core-device-db` | Multi-vendor chip database and SVD peripheral register definitions. |
| `ide/crates/core-detect` | Non-destructive USB and probe IDCODE interrogation. |
| `ide/crates/core-transport` | USB/serial transports and host driver helper (WinUSB INF). |
| `ide/crates/core-flash` | Flashing algorithms (probe-rs, STM32 AN3155 UART, ESP SLIP, RP2040 UF2). |
| `ide/crates/core-debug` | Hardware debug engine, SVD explorer, Live Expressions, Fault Analyzer, RTOS sentry. |
| `ide/crates/core-serial` | Multi-channel serial terminal, ring buffers, and real-time waveform plotter. |
| `ide/crates/core-disasm` | Thumb/Thumb-2 decoder, DWARF source mapper, and 5 disassembly modes. |
| `ide/crates/core-re` | Reverse engineering workspace: entropy, vector tables, FLIRT, Ghidra bridge. |
| `ide/crates/core-devconfig` | Pinout signal routing, PLL clock tree solver, and code generator. |
| `ide/crates/core-lsp` | Language Server Protocol client for `clangd` and `rust-analyzer`. |

---

## 4. Coding Conventions & Quality Standards

To maintain clean and reliable code across the workspace, all contributions must pass our automated quality gates:

### 4.1 Code Formatting (`rustfmt`)
All Rust code must be formatted using the standard formatter:
```bash
cargo fmt --all
```

### 4.2 Linter Checks (`clippy`)
Clippy warnings are treated as errors in continuous integration:
```bash
cargo clippy --workspace -- -D warnings
```
Ensure your code does not introduce new warnings.

### 4.3 Testing
Verify that all unit and integration tests pass:
```bash
cargo test --workspace
```
If you are introducing new logic or fixing a bug, please include corresponding unit tests in the affected crate.

---

## 5. Commit Message Conventions

We follow the **Conventional Commits** specification:

```text
<type>(<scope>): <short summary>

[optional body explaining motivation and technical details]

[optional footer, e.g., Closes #123]
```

### Common Types
- `feat`: A new user-facing feature or API capability.
- `fix`: A bug fix.
- `docs`: Documentation updates or additions.
- `style`: Formatting, missing semicolons, etc. (no functional code change).
- `refactor`: A code change that neither fixes a bug nor adds a feature.
- `test`: Adding or correcting tests.
- `chore`: Build tasks, dependency updates, CI configuration.

### Example Commits
```text
feat(core-flash): add timeout retry loop for STM32 AN3155 sync ACK
fix(core-serial): prevent ring buffer overflow on 921600 baud serial stream
docs(installation): add udev rules setup for Raspberry Pi Debug Probe
```

---

## 6. Submitting a Pull Request (PR)

1. **Keep PRs Focused**: A pull request should ideally address one specific feature or bug fix. Smaller, well-scoped PRs are reviewed and merged much faster.
2. **Rebase on Upstream**: Before submitting, ensure your branch is rebased on the latest `upstream/main`:
   ```bash
   git fetch upstream
   git rebase upstream/main
   ```
3. **Run Pre-flight Checks**:
   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace -- -D warnings
   cargo test --workspace
   ```
4. **Push and Open PR**:
   Push your branch to your GitHub fork:
   ```bash
   git push origin feat/my-new-feature
   ```
5. Open a Pull Request on GitHub against `varunkumar898/Embedded-IDE-:main`.
6. Fill out the PR template thoroughly, indicating tested hardware and any visual changes.

---

## 7. Reporting Bugs & Proposing Features

### 7.1 Reporting a Bug
- Check the [existing issues](https://github.com/varunkumar898/Embedded-IDE-/issues) first to avoid duplicates.
- Use our [Bug Report Template](https://github.com/varunkumar898/Embedded-IDE-/issues/new?template=bug_report.md).
- Include your operating system architecture, target microcontroller, debug probe, and relevant log traces.

### 7.2 Requesting a Feature
- Check existing feature requests and discussions.
- Use our [Feature Request Template](https://github.com/varunkumar898/Embedded-IDE-/issues/new?template=feature_request.md).
- Clearly explain the use case and how it fits into the IDE architecture.

### 7.3 Reporting Hardware Compatibility
- If you test Embedded IDE on a microcontroller or debug probe not yet listed in our docs, please submit a [Hardware Compatibility Report](https://github.com/varunkumar898/Embedded-IDE-/issues/new?template=hardware_compatibility.md).

---

## 8. Code Review Expectations

- **Constructive & Kind**: Code reviews are a collaborative process to ensure software reliability and architectural consistency.
- **Prompt Iteration**: Maintainers may ask for clarification, test additions, or minor adjustments. Don't hesitate to ask questions if any feedback is unclear.
- **CI Checks**: Pull requests must pass automated CI checks (build, clippy, test) before being merged.

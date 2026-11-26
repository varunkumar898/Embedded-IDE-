## Change Summary
<!-- Provide a clear, concise summary of the changes introduced in this pull request. -->

## Motivation & Problem
<!-- Why is this change necessary? What problem does it solve? -->

## Related Issue
<!-- Link related issues using GitHub keywords, e.g. Closes #123, Fixes #456, or Relates to #789 -->
Closes #

## Subsystems & Crates Modified
<!-- Check all crates touched by this PR -->
- [ ] `ide/crates/app` (Desktop GUI shell, perspective layouts, dock widgets)
- [ ] `ide/crates/core-project` (Project configuration, templates, build descriptors)
- [ ] `ide/crates/core-toolchain` (Toolchain detection, runner, path management)
- [ ] `ide/crates/core-build` (Build orchestrator, diagnostic parser, memory analyzer)
- [ ] `ide/crates/core-device-db` (MCU database, SVD parser, memory maps)
- [ ] `ide/crates/core-transport` (USB enumeration, WinUSB helpers, serial transport)
- [ ] `ide/crates/core-debug` (Probe-rs backend, SVD explorer, fault analyzer, RTOS sentry)
- [ ] `ide/crates/core-serial` (Multi-channel terminal, ring buffers, plotter)
- [ ] `ide/crates/core-disasm` (Thumb/Thumb-2 decoder, DWARF source mapper, build diff)
- [ ] `ide/crates/core-re` (Vector table parser, entropy scanner, Ghidra bridge)
- [ ] `ide/crates/core-flash` (AN3155 bootloader, ESP SLIP protocol, UF2 generator)
- [ ] `ide/crates/core-lsp` (Language server protocol client)
- [ ] `ide/crates/core-detect` (USB hotplug, probe IDCODE interrogation)
- [ ] `ide/crates/core-framework` (13 framework template packs, validation)
- [ ] `ide/crates/core-devconfig` (Pinout solver, PLL clock solver, code generator)
- [ ] `docs/` or repository documentation

## Testing Performed
<!-- Describe the tests you ran to verify your changes. Include hardware platforms and commands. -->
- [ ] Ran `cargo check --workspace` (clean compilation)
- [ ] Ran `cargo test --workspace` (all tests passing)
- [ ] Ran `cargo clippy --workspace -- -D warnings` (zero warnings)
- [ ] Verified on hardware (Specify MCU and probe): 

## Screenshots or UI Diffs (if applicable)
<!-- Attach before/after screenshots or recordings if this PR affects GUI layout or visual elements -->

## Breaking Changes
- [ ] No breaking changes
- [ ] Yes, breaking change (explain below)

## Documentation Updates
- [ ] Updated corresponding documentation in `docs/` or `README.md`
- [ ] Added or updated unit tests for new functionality

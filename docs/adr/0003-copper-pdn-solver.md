# ADR 0003: Copper Current-Density & IR-Drop Solver (`core-pdn`)

- **Status:** Accepted (Phase P0)
- **Date:** 2026-12-13

## Context

Phase P3 (`F3`) requires DC IR-drop, current-density (`A/mm²`), and via-current analysis on real copper layers (`core-pcb`) running natively on Windows ARM64 with no x86-only dependencies.

## Decision

1. **Discretization:** Rasterize each copper layer (traces, pads, filled zones) into a uniform 2D resistive grid (0.05–0.1 mm cell size, refined near narrow necks).
2. **Conductance Model:** Edge conductance $G = \sigma \cdot t \cdot w / d$ using stackup copper thickness $t$ (`core-pcb`), temperature-adjusted resistivity $\rho(T) = \rho_{20}(1 + 0.00393(T - 20))$ with $\rho_{20} = 1.724\times 10^{-8}\,\Omega\cdot\text{m}$ for copper.
3. **Via Coupling:** Link copper layers at via coordinates using cylindrical barrel resistance with an explicit, user-visible plating thickness assumption (default `25 µm`, flagged `ASSUMED`).
4. **Linear Solver:** Pure-Rust Preconditioned Conjugate Gradient (Jacobi / incomplete Cholesky) over sparse CSR conductances.
5. **Verification:** Report mesh size and enforce a mesh-halving convergence check (< 1% change), plus IPC-2152 / IPC-2221 allowable-current comparison.

## Consequences

- 100% pure Rust, portable across ARM64/x64 Windows, Linux, and macOS.
- Zero duplication of stackup or IPC-2221 formulas (reads directly from `core-pcb`).

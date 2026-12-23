# ADR 0004: Data-Driven Rule File Format (`core-rules`)

- **Status:** Accepted (Phase P0)
- **Date:** 2026-12-13

## Context

Phases P1, P5, and P7 (`F7`, `F9`, `F11`) require ERC, component stress/derating, DFM fab profiles, and layout/compliance lints that are transparent, auditable, and explainable in the Problems view.

## Decision

1. **Format:** Store all rules and fab profiles in versioned **TOML** files under `resources/rules/` and `resources/fabs/`.
2. **Mandatory Rule Fields:**
   - `id` (stable identifier, e.g. `ERC-001`, `DERATE-RES-001`)
   - `severity` (`error | warning | info`)
   - `rationale` (why the rule matters physically)
   - `fix_hint` (actionable remediation)
   - `citation` (`source_url` / datasheet section / standard; any unverified value is marked `UNVERIFIED`)
   - `accuracy_badge` (`DatasheetGrade | VendorModel | Macromodel | Behavioral | Approximation`)
3. **Hostile Input Boundary:** Parse all rule/profile TOML files strictly with `serde` (no code execution), validate numeric bounds, and surface parse errors cleanly.

## Consequences

- Every rule violation explains *what*, *why*, *how to fix*, and *where the threshold came from*.
- Fab profiles and derating rules can be updated or extended without recompiling the IDE.

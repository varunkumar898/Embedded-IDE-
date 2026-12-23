# Item 5 evidence — exporter keeps through-hole drills and bottom-side footprints

Date: 2026-12-16
Scenario dir: `docs/verify-logs/step5-exporter-reachability/`
- `before/` — app binary with the old exporter
- `after/` — same scenario after the fix
- `probe.kicad_pcb`, `gerbers/`, `drill/` — KiCad semantics probe (see below)

## Defect

`core_pcb::export_kicad_pcb` hardcoded every pad as
`smd … (layers "F.Cu" "F.Paste" "F.Mask")` and every footprint as
`(layer "F.Cu")`. Consequences:

- A `PadType::ThroughHole` pad lost its hole: written as SMD, with no
  `(drill …)` and no `*.Cu` layers.
- A footprint flipped to the bottom (`PcbFootprint::is_bottom`, pad layer
  `B.Cu`) was written on the top: DRC then sees a B.Cu trace attached to an
  F.Cu pad and reports it unconnected.

This is the same writer used by **Save Board (.kicad_pcb)**, the DRC run, the
KiCad inspector “Export KiCad Project Bundle”, and the audit scenario, so the
defect reaches every exported artifact.

## Reachability (app workflows that produce these boards)

- Through-hole pad: KiCad `.kicad_mod` import preview → **Place on Board**
  (`kicad_inspector.rs`), which preserves `PadType::ThroughHole { drill }`.
  Any imported header/connector footprint exercises it.
- Bottom side: select a footprint and press `F` (`flip_board_side()`), which sets
  `is_bottom = true` and moves SMD pads to `B.Cu`; the canvas already draws it on
  the bottom.
- Both then flow through **Save Board (.kicad_pcb)** / DRC / bundle export.

Reachability fixture added to the `--pcb-audit` scenario:

- `J9`/`J10` — two bottom-flipped SMD probe footprints, net `AUDIT_BOT`, routed
  on B.Cu.
- `J11` — through-hole probe pad (circle 2.0 mm, drill 1.0 mm), net `AUDIT_TH`,
  routed to SMD `J12` on F.Cu.

The audit JSON now also records `pad_type`, `drill_mm`, and
`footprint_is_bottom` per pad.

### KiCad semantics probe (so the fix matches KiCad, not guesswork)

`probe.kicad_pcb` contains an F.Cu footprint, a B.Cu footprint with pads at local
`+5` and `-5`, and a `thru_hole` pad. Real `kicad-cli` output:

- `probe-B_Cu.gbl` flashes at `X55000000` and `X45000000` → KiCad uses a bottom
  footprint's pad `at` **directly** (no extra mirroring). The app already mirrors
  offsets in `flip_board_side`, so they must be written as-is.
- `probe.drl` contains `X80.0Y-20.0` → `thru_hole … (drill 1) (layers "*.Cu"
  "*.Mask")` produces the drill hit.

## Before the fix (real app binary)

App model (from `before/audit_board.json`):

```
J9  pad 1 type=smd layer=B.Cu bottom=True   AUDIT_BOT is_routed=True
J10 pad 1 type=smd layer=B.Cu bottom=True   AUDIT_BOT is_routed=True
J11 pad 1 type=through_hole layer=F.Cu drill=1.0   AUDIT_TH is_routed=True
```

Exported `before/board.kicad_pcb`:

```
(footprint "AUDIT_BOT_PAD"
(layer "F.Cu")
(pad "1" smd roundrect (at -0.0000 0.0000) (size 2.0000 2.0000) (layers "F.Cu" "F.Paste" "F.Mask") (roundrect_rratio 0.25) (net 4 "AUDIT_BOT"))
...
(footprint "AUDIT_TH_PAD"
(layer "F.Cu")
(pad "1" smd circle (at 0.0000 0.0000) (size 2.0000 2.0000) (layers "F.Cu" "F.Paste" "F.Mask") (net 5 "AUDIT_TH"))
```

Real `kicad-cli pcb drc` on that board:

```
Found 13 violations, Found 4 unconnected items
Pad 1 [AUDIT_NET] of J2 on F.Cu  ||  Track [AUDIT_NET] on B.Cu, length 10.0000 mm
Pad 1 [AUDIT_BOT] of J9 on F.Cu  ||  Track [AUDIT_BOT] on B.Cu, length 8.0000 mm
Pad 1 [AUDIT_BOT] of J10 on F.Cu ||  Track [AUDIT_BOT] on B.Cu, length 8.0000 mm
Pad 1 [AUDIT_OPEN] of J3 on F.Cu ||  Pad 1 [AUDIT_OPEN] of J4 on F.Cu
```

The app says `AUDIT_BOT` is routed; KiCad says both bottom pads are unconnected.
Real `kicad-cli pcb export drill` on that board produced only the via hole:

```
X40.0Y-30.0
```

The through-hole pad's 1.0 mm hole at (15,52) is absent.

## Fix (`core-pcb/src/kicad_pcb_export.rs`)

- Footprint layer is `B.Cu` when `fp.is_bottom`, else `F.Cu`; Reference/Value and
  silkscreen/courtyard graphics use `B.SilkS`/`B.Fab`/`B.CrtYd` on the bottom.
  Back-layer text is emitted with `(justify mirror)` — without it KiCad DRC adds
  `nonmirrored_text_on_back_layer` for every bottom reference.
- Pads:
  - `PadType::ThroughHole { drill_diameter }` → `thru_hole … (drill d)
    (layers "*.Cu" "*.Mask")`.
  - `PadType::Smd` on `B.Cu` → `(layers "B.Cu" "B.Paste" "B.Mask")`; otherwise
    `F.Cu/F.Paste/F.Mask`.
  - Roundrect `(roundrect_rratio 0.25)` now follows the drill clause and applies
    to circle/oval-free shapes only as before.
- Pad offsets are written unchanged: `flip_board_side` already stores the
  mirrored offset, and the probe proved KiCad consumes it directly.

## After the fix (real app binary, same scenario)

Exported `after/board.kicad_pcb`:

```
(footprint "AUDIT_BOT_PAD"
(layer "B.Cu")
(property "Reference" "J9" (at 0 -1.5 0) (layer "B.SilkS") (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
(pad "1" smd roundrect (at -0.0000 0.0000) (size 2.0000 2.0000) (roundrect_rratio 0.25) (layers "B.Cu" "B.Paste" "B.Mask") (net 4 "AUDIT_BOT"))
...
(footprint "AUDIT_TH_PAD"
(layer "F.Cu")
(pad "1" thru_hole circle (at 0.0000 0.0000) (size 2.0000 2.0000) (drill 1.0000) (layers "*.Cu" "*.Mask") (net 5 "AUDIT_TH"))
```

Real `kicad-cli pcb drc`:

```
Found 12 violations, Found 2 unconnected items
Track [AUDIT_NET] on B.Cu, length 10.0000 mm  ||  Pad 1 [AUDIT_NET] of J2 on F.Cu
Pad 1 [AUDIT_OPEN] of J3 on F.Cu              ||  Pad 1 [AUDIT_OPEN] of J4 on F.Cu
```

Exactly the two known-answer defects; `AUDIT_BOT` is now connected. Violations
are 1 `track_dangling` (AUDIT_NET stub) + 11 `silk_over_copper` (synthetic
reference text over its own pad on the audit board); the two
`nonmirrored_text_on_back_layer` warnings seen in the first fixed run are gone.

The 11 `silk_over_copper` items were reviewed live and classified by the user as
an **audit-board artifact only**: the probe footprints use oversized 2×2 mm pads
while every footprint's reference text sits at `(0,-1.5)`, so the text band
touches the probe pad edge. No app change is required and no follow-up item is
opened.

Real `kicad-cli pcb export drill`:

```
X40.0Y-30.0
X15.0Y-52.0
```

`X15.0Y-52.0` is the through-hole pad's 1.0 mm hole — it now reaches fabrication
data. `kicad-cli pcb export gerbers` exit 0, 13 files.

## Tests

- `cargo test -p core-pcb kicad_pcb` → 7 passed, including:
  - `test_export_kicad_pcb_bottom_footprint_uses_bottom_layers` — flipped pad
    with offset `+4` exports as `(layer "B.Cu")`, `(at -4.0000 0.0000)`,
    `(layers "B.Cu" "B.Paste" "B.Mask")`, `(justify mirror)`, and no F.Cu pad
    layer set.
  - `test_export_kicad_pcb_through_hole_keeps_drill_and_all_copper_layers` —
    `thru_hole circle … (drill 1.0000) (layers "*.Cu" "*.Mask")`, never
    `smd circle`.
- `cargo test -p embedded-ide-app` → 62 passed, 0 failed (route-plan and audit
  fixtures included).
- `cargo fmt … --check` clean; `cargo clippy -p core-pcb -p embedded-ide-app
  --all-targets` clean; app build `Finished dev profile`.
- Pre-existing, unrelated failure remains in
  `core-pcb/tests/integration_self_check.rs`: `step8_integration_self_check_report`
  fails on 54 catalog-orphan entries (`missing linked footprint`), not on DRC or
  export. Its DRC section only prints; it was already failing before these
  changes.

## Known residual (deferred)

`serialize_kicad_mod` (the `.kicad_mod` writer in `kicad_parser.rs`) still emits
`smd` + F.Cu for every pad. It has no UI call path — only a unit test and a
library re-export — so it is not reachable in the app and is recorded here as a
known latent defect rather than fixed in this item.

## Live check to perform

1. Import a through-hole `.kicad_mod` (KiCad inspector), **Place on Board**, and
   place a normal SMD footprint too.
2. Select one footprint and press `F` to flip it to the bottom.
3. Route from the flipped footprint's pad on B.Cu, and route the TH pad on F.Cu.
4. **Save Board (.kicad_pcb)**, then run:
   `kicad-cli pcb drc --output drc.json --format json --units mm --severity-all board.kicad_pcb`
   and `kicad-cli pcb export drill --output drill board.kicad_pcb`.
5. Expect: the flipped footprint line says `(layer "B.Cu")` with `B.Cu` pad
   layers; the TH pad line says `thru_hole` with `(drill …)` and `*.Cu`; DRC does
   not report the B.Cu-routed net as unconnected; the drill file contains the TH
   hole; no `nonmirrored_text_on_back_layer` warnings.

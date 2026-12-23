# Step 2 — KiCad footprint-rotation convention (item 2)

## Change
KiCad stores footprint orientation as a counter-clockwise angle in its Y-up
coordinate system. Board coordinates in this crate are Y-down, so the physical
transform is a rotation by `-rotation_deg`.

- Added `Point2D::rotate_around_kicad(center, angle_deg)` in
  `ide/crates/core-pcb/src/geometry.rs` (single, documented conversion).
- `PcbFootprint::pad_absolute_position` now uses it.
- PCB canvas courtyard/silkscreen rotation now uses it
  (`ide/crates/app/src/views/pcb_view/canvas.rs`).
- Gerber courtyard rotation now uses it
  (`ide/crates/core-pcb/src/gerber.rs`).
- `Point2D::rotate_around` itself remains standard math (regression test proves it).

Tests added:
- `footprint::rotation_tests::test_pad_rotation_matches_kicad_gerber_known_answer`
  (90° -> (20,6); 270° -> (20,14); 45° anti-symmetric case)
- `footprint::rotation_tests::test_rotate_around_stays_standard_math`
- `gerber::tests::test_rotated_pad_gerber_flash_matches_kicad_board_position`

`cargo test -p core-pcb --lib` -> 44 passed, 0 failed.
`cargo clippy -p core-pcb --lib --tests` -> no warnings.
`cargo fmt -p core-pcb -- --check` and `-p embedded-ide-app` -> clean.

## Known answer
Step 0 audit, J5 at `(20,10)` rotation `90`, pad offset `(4,0)`:

| source | position |
| --- | --- |
| app before fix | (20, 14) |
| real KiCad Gerber flash | X20 Y-6 -> board (20, 6) |
| app after fix | (20, 6) |

## Real app run
```
target\debug\embedded-ide-app.exe --pcb-audit docs\verify-logs\step2-rotation-convention `
  --screenshot docs\verify-logs\step2-rotation-convention\audit_pcb.png
```

All pads now match the KiCad oracle in `audit_board.json`:

| pad | app | KiCad | match |
| --- | --- | --- | --- |
| J7:1 | (30,50) | (30,50) | yes |
| J8:1 | (50,50) | (50,50) | yes |
| J1:1 | (20,20) | (20,20) | yes |
| J2:1 | (60,40) | (60,40) | yes |
| J5:1 | (20,6) | (20,6) | yes |
| J6:1 | (55,10) | (55,10) | yes |
| J3:1 | (20,45) | (20,45) | yes |
| J4:1 | (60,25) | (60,25) | yes |

Ratsnest flags: AUDIT_OK=true, AUDIT_NET=false, AUDIT_ROT=true, AUDIT_OPEN=false.
Canvas crops `j5_before.png` / `j5_after.png` show the J5 pad moving from below
the origin to above it, as KiCad places it.

## Real KiCad DRC (10.0.8)
```
kicad-cli pcb drc --output ...\drc.json --format json --units mm --severity-all ...\board.kicad_pcb
```
Reported: `Found 8 violations`, `Found 2 unconnected items`.

Remaining unconnected:
1. `Pad 1 [AUDIT_NET] of J2 on F.Cu` <-> `Track [AUDIT_NET] on B.Cu`
2. `Pad 1 [AUDIT_OPEN] of J3 on F.Cu` <-> `Pad 1 [AUDIT_OPEN] of J4 on F.Cu`

AUDIT_ROT is no longer unconnected. AUDIT_OK is no longer unconnected. Both match
the app exactly. Only the intentional open net and the item-1 wrong-layer net remain.

## Real Gerber evidence
```
kicad-cli pcb export gerbers --output ...\gerbers ...\board.kicad_pcb
```
`gerbers/board-F_Cu.gtl`:
```
X20000000Y-6000000D03*     <- J5 pad flash at board (20,6)
X20000000Y-6000000D02*     <- AUDIT_ROT track starts on that same flash
X24000000Y-10000000D01*
```
The track now starts on the pad flash, which is why DRC reports it connected.
The app's own Gerber exporter is covered by
`test_rotated_pad_gerber_flash_matches_kicad_board_position` (flash at (20,6)).

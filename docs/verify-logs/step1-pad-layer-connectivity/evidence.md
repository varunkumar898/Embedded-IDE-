# Step 1 — Pad-layer-aware connectivity (item 1)

## Change
`PcbBoard::check_trace_connection` in `ide/crates/core-pcb/src/board.rs` now:
- resolves the copper-layer set of the from/to pads (SMD = its single `pad.layer`,
  through-hole = every copper layer);
- seeds BFS only from traces whose layer can touch the start pad;
- treats a trace arriving at the end node as connected only when the arriving
  layer (plus any via bridging that layer) intersects the end pad's copper layers;
- bridges layers at a via only for layers that via actually spans;
- no longer short-circuits on `start_node == end_node` by position alone.

Regression tests added:
- `test_connectivity_respects_pad_layers_audit_board`
- `test_connectivity_through_hole_pad_connects_on_bottom_copper`

`cargo test -p core-pcb --lib` -> 41 passed, 0 failed.
`cargo clippy -p core-pcb --lib --tests` -> no warnings.
`cargo fmt -p core-pcb -- --check` -> clean.

## Real app run (audit scenario)
```
target\debug\embedded-ide-app.exe --pcb-audit docs\verify-logs\step1-pad-layer-connectivity `
  --screenshot docs\verify-logs\step1-pad-layer-connectivity\audit_pcb.png
```

`audit_board.json` result:

| net | app is_routed | expected |
| --- | --- | --- |
| AUDIT_OK   | true  | true  |
| AUDIT_NET  | false | false (B.Cu trace ends on F.Cu-only SMD pad) |
| AUDIT_ROT  | true  | still true; rotation bug is item 2 |
| AUDIT_OPEN | false | false |

Canvas crop `audit_net_crop.png` shows the yellow AUDIT_NET ratsnest J1->J2 still
present over the red F.Cu + blue B.Cu copper.

## Real KiCad DRC (10.0.8)
```
kicad-cli pcb drc --output ...\drc.json --format json --units mm --severity-all ...\board.kicad_pcb
```
Reported: `Found 9 violations`, `Found 3 unconnected items`.

`unconnected_items`:
1. `Pad 1 [AUDIT_NET] of J2 on F.Cu` <-> `Track [AUDIT_NET] on B.Cu, length 10.0000 mm`
2. `Track [AUDIT_ROT] on F.Cu, length 5.6569 mm` <-> `Pad 1 [AUDIT_ROT] of J5 on F.Cu`
3. `Pad 1 [AUDIT_OPEN] of J3 on F.Cu` <-> `Pad 1 [AUDIT_OPEN] of J4 on F.Cu`

AUDIT_NET now matches KiCad (unconnected). AUDIT_OK is absent from the unconnected
list (correctly routed). AUDIT_OPEN matches (unrouted). AUDIT_ROT still disagrees,
which is the item 2 rotation-sign defect.

`track_dangling` also flags `Track [AUDIT_NET] on B.Cu`, confirming the B.Cu track
has no real landing on the F.Cu pad.

## Real Gerber evidence
```
kicad-cli pcb export gerbers --output ...\gerbers ...\board.kicad_pcb
```
- `gerbers/board-B_Cu.gbl`: `%TO.N,AUDIT_NET*%`, track draws end at `X60000000Y-40000000`.
- `gerbers/board-F_Cu.gtl`: `X60000000Y-40000000D03*` flashes the J2 F.Cu pad.
Same XY, different copper layer -> physically unconnected, exactly what the app now reports.

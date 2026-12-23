# Item 4 evidence — keyboard `V` via uses the snapped cursor, like mouse `PlaceVia`

Date: 2026-12-15
Scenario dir: `docs/verify-logs/step4-keyboard-via/`

## Defect

Pressing `V` during an active route placed the via at `route_start_point` — the
last committed route point — instead of at the cursor. The mouse `PlaceVia` tool
placed the same via at `snapped_mm`. So the keyboard and mouse paths produced
different via positions for the same cursor, and the keyboard via appeared behind
the cursor at the previous segment end.

## Fix

`ide/crates/app/src/views/pcb_view/mod.rs`:

- New `PcbViewState::place_route_via(route_end, via_pos)` — the single keyboard
  via operation:
  - plans the pending previewed segment with the shared `plan_route` (same
    planner as the preview and the commit click),
  - commits those planned segments, so the via is always on connected copper,
  - places the multilayer via at `via_pos`,
  - uses the same layer rule as the mouse `PlaceVia` tool
    (`via_target_layer`, else top/bottom toggle),
  - moves `route_start_point` to the via so the next preview starts there,
  - refuses the whole operation on a clearance collision, leaving the board,
    layer, and route start untouched.
- The global `V` shortcut now only cycles layers when no route is active; the
  routing case moved into the canvas so the via uses this frame's cursor.

`ide/crates/app/src/views/pcb_view/canvas.rs`:

- The routing `V` handler computes `mouse_mm = from_screen(hover)`,
  `snapped_mm = board.snap(mouse_mm)`, `route_end = resolve_route_end(...)` and
  calls `place_route_via(route_end, snapped_mm)`. Because it runs inside
  `render_canvas`, the position is the current frame's cursor, not a stored
  previous-frame value. If the pointer is outside the canvas it reports
  `Move the cursor over the canvas to place a via` and places nothing.

## Unit tests

`cargo test -p embedded-ide-app route_plan` → 8 passed, 0 failed:

- `test_keyboard_via_uses_snapped_cursor_not_route_start` — route start
  `(62,54)`, raw cursor `(71.6,53.9)`, board 0.5 mm grid → snapped
  `(71.5,54.0)`; via lands at `(71.5,54.0)`, is **not** at `(62,54)`, the pending
  segment `(62,54)→(71.5,54)` is committed, route start becomes the via, layer
  flips.
- `test_keyboard_via_refuses_collision_and_leaves_board_untouched` — a foreign
  trace across the pending path makes `V` return an explained error with no
  trace, no via, unchanged route start and unchanged active layer.

Existing 6 preview/commit parity tests still pass.
fmt clean, clippy clean, build `Finished dev profile`.

## App audit run (real binary)

```
.\target\debug\embedded-ide-app.exe --pcb-audit docs\verify-logs\step4-keyboard-via --screenshot ...\audit_pcb.png
```

`keyboard_via` in `audit_board.json` — the scenario starts a route at `(62,54)`,
then invokes the exact `V` operation with an off-grid cursor:

```
route_start_mm        = [62.0, 54.0]
raw_cursor_mm         = [71.6, 53.9]
snapped_cursor_mm     = [71.5, 54.0]
via_pos_mm            = [71.5, 54.0]
via_net               = "Net_Signal"
via_layers            = ["F.Cu", "B.Cu"]
via_on_snapped_cursor = true
via_on_route_start    = false
committed_segments    = [62,54 -> 71.5,54]
route_start_after_mm  = [71.5, 54.0]
active_layer_after    = "B.Cu"
status                = "Via on 'Net_Signal' at (71.5, 54.0) (F.Cu -> B.Cu)"
```

The via is on the snapped cursor, not the raw cursor and not the route start,
and the pending copper was committed before the via was placed.

## Real `kicad-cli` DRC

```
kicad-cli pcb drc --output drc.json --format json --units mm --severity-all board.kicad_pcb
→ Found 8 violations, Found 2 unconnected items
```

Unconnected items — identical known-answer to items 1–3:

```
Pad 1 [AUDIT_NET] of J2 on F.Cu   ||  Track [AUDIT_NET] on B.Cu, length 10.0000 mm
Pad 1 [AUDIT_OPEN] of J3 on F.Cu  ||  Pad 1 [AUDIT_OPEN] of J4 on F.Cu
```

8 violations: 1 `track_dangling` (the AUDIT_NET stub, item-1 known-answer) +
7 `silk_over_copper` (synthetic reference text over its own pad). No
`AUDIT_ROT`, no `AUDIT_OK`.

The exported board is byte-identical to the item-3 scenario board
(SHA-256 `7B870F2E...A272323C` for both), which is expected: the keyboard via
fixture runs on a throwaway clone, so item 4 changes no fabrication geometry and
cannot perturb the DRC known-answer. `Net_Signal` / `71.5000` / `62.0000` do not
appear in `board.kicad_pcb`.

## Real Gerbers

```
kicad-cli pcb export gerbers --output gerbers board.kicad_pcb
→ exit 0, 13 files
```

## What this proves

- `V` places the via at the grid-snapped cursor (`snapped_mm`), matching the
  mouse `PlaceVia` path, and no longer at `route_start_point`.
- The pending previewed segment is committed through the same `plan_route` used
  by the click path, so the via is attached to copper instead of floating.
- `route_start_point` advances to the via and the active layer switches, so the
  next previewed segment starts at the via on the new layer.
- A blocked path refuses the operation atomically.
- The real board and DRC known-answer are unchanged from item 3.

## Live check to perform

1. Open the PCB view, press `X` (Route), angle `45°`.
2. Start a route on empty canvas (e.g. click near `(62,54)` on the audit board).
3. Move the cursor to an off-grid position near `(71.6, 53.9)` — the preview
   segment follows the cursor.
4. Press `V`.
5. Expected: the via ring appears **at the cursor's snapped grid point**
   `(71.5, 54.0)`, not back at the segment start; the status bar reads
   `Via on '...' at (71.5, 54.0) (F.Cu -> B.Cu)`; the active layer flips to
   `B.Cu`; the next preview segment starts from the via.
6. Compare with the mouse path: `Esc`, select the `Via` tool, click the same
   off-grid spot — the via must appear at the same snapped point.
7. Optional collision check: start a route that crosses `AUDIT_NET`'s copper,
   press `V` — no via is placed and the status bar reports the collision.

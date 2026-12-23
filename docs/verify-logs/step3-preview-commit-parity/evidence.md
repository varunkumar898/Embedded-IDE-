# Item 3 evidence — route preview commits exactly what it previews

Date: 2026-12-15
Scenario dir: `docs/verify-logs/step3-preview-commit-parity/`

## Defect

The live route preview was drawn by `snap_route_point`, a single-ray 45°/90°
projection of the cursor onto a ray from the route start. The commit click used a
different algorithm, `PcbBoard::plan_kicad_route` (KiCad-style elbow plan). So the
line drawn while hovering was not the copper that got committed:

- hover a diagonal target → preview ended at the projected point on the ray
  (e.g. `(50,50)` for target `(60,40)`),
- click → two real segments were committed, ending at the actual target
  `(60,40)`.

## Fix

One shared planning path for preview and commit, in
`ide/crates/app/src/views/pcb_view/mod.rs`:

- `resolve_route_end(board, mouse_mm, snapped_mm)` — the single endpoint
  resolver used by both hover and click: a cursor within 2 mm of a pad targets
  that pad's exact center and net, otherwise the grid-snapped cursor. Both paths
  therefore cannot disagree on the endpoint or on pad snapping.
- `plan_route(...)` — the single planner entry point that calls
  `board.plan_kicad_route(...)` with `RouteOptions { angle, flip_posture,
  walkaround }`. Preview and commit both call this exact function.
- `RouteAngleMode::to_route_angle()` — one mapping from the UI angle mode to the
  core router's `RouteAngle`.
- `snap_route_point` deleted (0 remaining references in `ide/crates/app/src`).

`canvas.rs`:

- Hover/preview loop now calls `resolve_route_end` + `plan_route` and draws
  **every** `plan.segments` entry, so a multi-segment elbow is previewed as an
  elbow, and the preview turns the DRC error color when
  `plan.collision.is_some()`.
- Commit click calls the same `resolve_route_end` + `plan_route`, then commits
  the returned `plan.segments` one-for-one, and advances
  `route_start_point` to `plan.segments.last().1`.

`pcb_audit.rs`:

- Uses `plan_route` for its committed traces (no private planner copy).
- Records `audit_net.preview_segments` and a `free_space_preview_commit` fixture
  (a free-space diagonal route on empty canvas, `(65,50)` → `(70,30)`), built by
  planning and then committing that plan on a throwaway board copy, so the
  preview-vs-commit comparison is machine-checkable without mouse injection.

## Unit tests

`cargo test -p embedded-ide-app route_plan` → 6 passed, 0 failed
(`ide/crates/app/src/views/pcb_view/route_plan_tests.rs`):

- `test_route_plan_is_the_shared_preview_and_commit_geometry` — diagonal
  `(20,20)` → `(60,40)` plans two segments with the elbow at `(40,40)`, ends at
  the real target, and explicitly asserts it is **not** the retired single-ray
  point `(50,50)`.
- `test_route_plan_flip_posture_matches_commit_geometry`
- `test_resolve_route_end_targets_pad_center_and_net`
- `test_resolve_route_end_falls_back_to_snapped_cursor`
- `test_route_angle_mode_maps_to_core_router`
- `test_through_hole_pad_is_still_hit_by_resolve_route_end`

`cargo fmt -p embedded-ide-app -- --check` → clean.
`cargo clippy -p embedded-ide-app --bin embedded-ide-app` → no warnings/errors.
`cargo build -p embedded-ide-app` → `Finished dev profile`.

## App audit run (real binary)

```
.\target\debug\embedded-ide-app.exe --pcb-audit docs\verify-logs\step3-preview-commit-parity --screenshot ...\audit_pcb.png
```

### Preview endpoint for `AUDIT_NET`

```
audit_net.preview_endpoint_mm = [60.0, 40.0]      (was [50.0, 50.0] with the single ray)
audit_net.preview_segments    = [20,20 -> 40,40] [40,40 -> 60,40]
```

The preview now ends at the real target and shows the second elbow segment.

### Free-space preview/commit parity fixture

```
free_space.start_mm            = [65.0, 50.0]
free_space.end_mm              = [70.0, 30.0]
free_space.preview_endpoint_mm = [70.0, 30.0]
free_space.preview_segments    = [65,50 -> 70,45] [70,45 -> 70,30]
free_space.committed_segments  = [65,50 -> 70,45] [70,45 -> 70,30]
free_space.preview_matches_commit = true
free_space.collision              = null
```

The committed trace segments exported into `board.kicad_pcb` for that fixture's
stand-in net are absent because the fixture commits on a board clone; the real
board still contains only the four scenario nets:

```
(segment (start 20.0000 20.0000) (end 30.0000 30.0000) ... (net 1))   AUDIT_NET F.Cu
(segment (start 30.0000 30.0000) (end 40.0000 30.0000) ... (net 1))   AUDIT_NET F.Cu
(segment (start 40.0000 30.0000) (end 50.0000 40.0000) ... (net 1))   AUDIT_NET B.Cu
(segment (start 50.0000 40.0000) (end 60.0000 40.0000) ... (net 1))   AUDIT_NET B.Cu
(segment (start 30.0000 50.0000) (end 50.0000 50.0000) ... (net 2))   AUDIT_OK
(segment (start 20.0000 6.0000)  (end 24.0000 10.0000) ... (net 3))   AUDIT_ROT
(segment (start 24.0000 10.0000) (end 55.0000 10.0000) ... (net 3))   AUDIT_ROT
```

`Net_Signal` / `65.0000` / `70.0000` do not appear anywhere in the exported
board, so the parity fixture cannot contaminate the real DRC known-answer.

## Real `kicad-cli` DRC

```
kicad-cli pcb drc --output drc.json --format json --units mm --severity-all board.kicad_pcb
→ Found 8 violations, Found 2 unconnected items
```

Unconnected items (exactly the two expected known-answer defects, unchanged):

```
Pad 1 [AUDIT_NET] of J2 on F.Cu   ||  Track [AUDIT_NET] on B.Cu, length 10.0000 mm
Pad 1 [AUDIT_OPEN] of J3 on F.Cu  ||  Pad 1 [AUDIT_OPEN] of J4 on F.Cu
```

No `AUDIT_ROT` (fixed in item 2), no `AUDIT_OK` (routed). The 8 violations are
the same as before this change: 1 `track_dangling` for the AUDIT_NET B.Cu stub
that is the item-1 known-answer, plus 7 `silk_over_copper` between the synthetic
reference text of the probe footprints and their own pads (an audit-board
artifact, not a router defect).

## Real Gerbers

```
kicad-cli pcb export gerbers --output gerbers board.kicad_pcb
→ exit 0, 13 files plotted
```

`board-F_Cu.gtl` contains the AUDIT_NET trace start as a draw:

```
X20000000Y-20000000D02*
```

(the same coordinate as the F.Cu pad flash confirmed in item 2), so the
committed route geometry is present in the real fabrication output.

## What this proves

- Preview and commit call the same function with the same endpoint resolution
  and the same options, and the preview draws the full planned segment list.
- The old single-ray behavior is gone: the same diagonal target now previews to
  `(60,40)` via an elbow instead of `(50,50)` on a ray.
- The parity fixture in the audit JSON shows byte-identical preview and
  committed segment lists with no collision.
- The real board still yields exactly the two intended unconnected items and the
  unchanged 8 violations, so no routing behavior regressed.

## Live check to perform

1. Launch the app, open the PCB view, press `X` (Route tool).
2. Keep the angle button at `45°`.
3. Click empty canvas around `(60,50)`, then move the cursor to `(70,30)`
   without clicking.
4. Confirm the preview is a **two-segment elbow** ending at the cursor, not a
   single diagonal ray ending short of it.
5. Click to commit. The committed copper must be exactly the two previewed
   segments (elbow at `(70,45)`), and the status bar should show `Net_Signal`.
6. Press `Esc`, then check the same behavior overlaying J3 → J4 (a collision
   should color the preview red and refuse the commit).

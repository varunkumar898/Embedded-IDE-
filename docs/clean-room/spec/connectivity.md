# Stage 2 Connectivity Specification

| Field | Value |
|---|---|
| Status | Normative Stage 2 baseline |
| Date | 2026-12-31 |
| Scope | Headless schematic and PCB copper connectivity (`eda-connectivity` over `eda-model`) |
| Related | ADR-0005 (Unified EDA Design Core), schema version 1 |
| Generated | Derived from code analysis of `eda-connectivity` and `eda-model` crates; implementation-dependent specification matching the `7f90d6b` commit. |

## 1. Scope and Normative Language

This document specifies the implementation-independent connectivity contract for schematics and printed circuit boards. It defines inputs, geometric and topological rules, outputs, ordering guarantees, precision caveats, and limits. It does not prescribe internal algorithms, data structures, or source layout.

Normative keywords:

- **MUST** / **MUST NOT**: required for conformance.
- **SHOULD** / **SHOULD NOT**: required unless a documented reason justifies deviation.
- **MAY**: optional.

The specification applies to a design document containing a schematic model and a board model. Connectivity resolution is read-only with respect to the document. It MUST NOT mutate design data or depend on UI state.

## 2. Units, Identifiers, Determinism, and Compatibility

### 2.1 Units and coordinates

| Type | Representation | Rules |
|---|---|---|
| Length / coordinate | Integer nanometres (`i64` wrapped as `Nm`) | No floating-point storage; arithmetic saturates on overflow. |
| 2D point | `PointNm { x: Nm, y: Nm }` | Y axis points down in both schematic and board conventions. |
| Angle | `AngleMillideg(i32)` in millidegrees, normalised modulo 360,000 | A full turn is 360,000 millidegrees. |
| Distance tests | Scaled integer / `i128` squared or cross-product comparisons | No epsilon-based tolerance for axis-aligned or quarter-turn geometry. |

Conversions from millimetres/mils to nanometres round to the nearest integer nanometre. Coordinate equality is exact integer equality.

### 2.2 Stable identifiers

All design objects use stable, typed, monotonic 64-bit identifiers (`SheetId`, `SheetInstanceId`, `SheetPinId`, `SymbolId`, `PinId`, `WireId`, `JunctionId`, `LabelId`, `PowerPortId`, `NoConnectId`, `BusId`, `NetId`, `FootprintId`, `PadId`, `TrackId`, `ViaId`, `ZoneId`, and related types). Identifiers MUST NOT be derived from names, coordinates, or collection order. A persisted monotonic allocator assigns new identifiers.

### 2.3 Determinism

All ordered collections in the design model and connectivity results MUST be deterministic. Implementations:

- MUST use sorted keyed collections or explicitly sorted output vectors.
- MUST NOT allow hash-map iteration order to affect net names, anonymous net numbering, island identifiers, object lists, conflict lists, opens, or output order.
- MUST derive all tie-breakers from stable numeric identifiers, names, and coordinates as specified below.

### 2.4 Persistence compatibility (schema version 1)

The supported schema version is exactly 1; versions 0 and greater than 1 MUST be rejected explicitly. New fields are additive and MUST default when absent from legacy version 1 JSON:

| Field | Default when absent |
|---|---|
| `SchematicModel.root_instance_id` | `None` |
| `SchematicModel.sheet_instances` | Empty map |
| `BusEntry.scope` | `Local` |
| `SheetPin.direction` | `Passive` |
| `SheetPin.rotation_mdeg` | `0` |
| `SheetInstance.pos` | Zero point |

Serialization is deterministic pretty-printed JSON with sorted maps. Connectivity result records MUST remain serializable/deserializable with the same ordering and field semantics.

## 3. Schematic Connectivity Semantics

### 3.1 Sheet instances and hierarchy

The schematic contains sheet definitions, each holding symbols, wires, junctions, labels, power ports, no-connect flags, and buses. A sheet definition MAY be placed multiple times as distinct sheet instances.

**Explicit hierarchy.** When `sheet_instances` is non-empty, connectivity MUST resolve instances as follows:

1. Select the root instance: `root_instance_id` if it is present in `sheet_instances`; otherwise the lowest-identifier parentless instance whose sheet is `root_sheet_id`; otherwise the lowest-identifier parentless instance.
2. Traverse parent-to-child from the root in pre-order. Children of an instance are ordered by `(name, SheetInstanceId)`.
3. Each reachable instance has an `instance_path` containing the root through itself, inclusive.
4. Instances with a missing parent, missing sheet definition, or unreachable from the root MUST be ignored. Cycles MUST NOT cause recursion or duplication.
5. Sheet pins on a child instance live in the **parent's** coordinate space and serve as the parent-side interface to that child instance.
6. Repeated instances of the same sheet definition have independent instance identities, paths, local scopes, pins, and local nets. A connection in one instance MUST NOT leak into another instance except through explicit global or hierarchical mechanisms.

**Legacy flat fallback.** When no explicit hierarchy is available, or explicit hierarchy resolves to zero instances, every sheet definition becomes an independent top-level instance. Its synthetic instance identifier is derived from the sheet identifier, its path is `[instance]`, it has no parent, and it has no sheet pins. Sheets are ordered root sheet first, then by `(order, SheetId)`.

### 3.2 Wire, junction, and attachment rules (per sheet instance)

Connectivity is computed independently within each sheet instance except where labels, power ports, buses, or hierarchy bridge instances.

| Situation | Connectivity rule |
|---|---|
| Two wires share an endpoint | Connected. |
| An endpoint of one wire lies anywhere on another wire (T-junction, including endpoint) | Connected. |
| Two wires cross at interior-to-interior points with no junction, pin, label, power port, or sheet pin at that point | NOT connected. |
| An explicit `Junction` lies on one or more wires | All wires containing the junction point are connected. |
| A pin, label, power port, sheet pin, or no-connect-associated element is placed on a wire | Attaches to every wire containing that point, including interior points. |
| An object attaches at the same point as another attached object | Objects share the same instance-scoped point node and are connected. |
| A pin/label/power port sits directly on an interior wire crossing | That object connects the wires passing through its point. |
| A no-connect flag by itself | Does not connect copper or nets; it only marks pins for reporting. |

Point-on-segment tests MUST be exact and boundary-inclusive: collinear within the closed segment, including both endpoints. Wiring is per sheet instance; geometry in one instance MUST NOT connect to geometry in another instance.

### 3.3 Pin placement and transforms

A symbol pin's world position is computed from its local offset as follows:

1. If the symbol is mirrored on X, negate the local X offset.
2. If mirrored on Y, negate the local Y offset.
3. Normalise `rotation_mdeg` modulo 360,000.
4. Apply the rotation in the schematic Y-down convention, then add the symbol position.

Exact quarter-turn transforms for schematic pins:

| Normalised angle | `(x, y)` maps to |
|---|---|
| 0 | `(x, y)` |
| 90,000 | `(-y, x)` |
| 180,000 | `(-x, -y)` |
| 270,000 | `(y, -x)` |

For any other angle, apply the standard rotation matrix with angle `θ = angle_mdeg / 1000` degrees, `(x cos θ - y sin θ, x sin θ + y cos θ)`, rounding each component to the nearest integer nanometre and clamping to the `i64` range. Mirroring is applied before rotation. The resulting pin position is attached to wires and junction/point nodes as in Section 3.2.

### 3.4 Labels and power ports: scopes

| Object | Scope | Merge key |
|---|---|---|
| Local label | One sheet instance | `(sheet instance, name)` |
| Global label | Whole design | `(name)` |
| Hierarchical label | Child instance, mapped by name to matching sheet pins of that child instance in the parent | `(sheet instance, name)` plus pin mapping |
| Power port | Whole design | `(global net name)` |

Rules:

- Local labels with the same name in different sheet instances MUST stay separate.
- Global labels with the same name anywhere in the design MUST merge.
- Power ports with the same net name MUST merge globally and are equivalent to a global net of that name. A power port MAY merge with a global label of the same name.
- A hierarchical label is placed on a child sheet instance. It attaches physically at its position and connects to every sheet pin with the same name belonging to that same child instance; the sheet pin connects physically at its position in the parent instance. Hierarchical labels on a root/top-level instance have no parent pin mapping and remain local to that instance.
- A hierarchical label that matches a sheet pin MUST NOT be reported as a naming conflict when its net merges with the parent-side name. An unmatched hierarchical label is treated as a naming occurrence that can conflict with other names if shorted together.
- Sheet pin direction is metadata only and MUST NOT alter connectivity.

### 3.5 Net naming, merging, and conflicts

Physical connectivity and same-name scope nodes are merged into connected components. Each component's net name is chosen with this precedence:

1. **Non-hierarchical explicit name**: the lexicographically smallest name among local labels, global labels, and power ports in the component.
2. **Hierarchical alias**: if no non-hierarchical name exists, the lexicographically smallest hierarchical label name in the component.
3. **Anonymous name**: if no explicit name exists, `N$n`, where `n` starts at 1 and increments in deterministic emitted-component order.

Name merging is transitive: any physical path or shared scope name places all objects into one component, and all explicit names on that component participate in naming and conflict analysis.

A **conflict** exists when a single connected component carries more than one distinct conflict-counting name. Conflict-counting names include local labels, global labels, power ports, and hierarchical labels that are not mapped to a matching sheet pin. Mapped hierarchical aliases are excluded from conflict counting. A conflict report MUST contain:

- Sorted distinct conflicting names.
- A deterministic location chosen from a conflicting occurrence (preferring an occurrence whose name differs from the lexicographically first name, then ordered by name, instance path, and location).
- The sheet identifier, sheet instance identifier, and instance path of that occurrence.
- A human-readable description.

A conflict MUST NOT suppress the net; the component is still emitted using the naming precedence above.

Net emission rules:

- Components with an explicit name MUST be emitted even if they contain no pins.
- Components with no explicit name MUST be emitted only when they contain at least two pins.
- Pins and sheet pins MUST map to their resolved net name.
- Pin references carry sheet identifier, sheet instance identifier, full instance path, symbol identifier, pin identifier, reference designator, and pin name.
- Sheet pin references carry sheet identifier, child sheet instance identifier, parent instance identifier, full instance path, pin identifier, name, and direction.
- Only non-bus sheet pins appear as sheet-pin members of resolved nets.

### 3.6 No-connect markers

A pin is reported in `no_connect_pins` when either:

- Its electrical type is `NoConnect`, or
- A no-connect flag in the same sheet instance has a position exactly equal to the pin's world position.

A no-connect flag does not remove the pin from net resolution; the pin still participates in wiring/naming and may still be part of a net. A no-connect flag also does not connect other objects.

### 3.7 Buses

**Bus name syntax.** Supported syntax is `NAME[a..b]` or `NAME[a:b]`, where `a` and `b` are unsigned base-10 integers (optionally whitespace-trimmed) and `NAME` is any prefix (possibly empty). Parsing rules:

- A first `[` and a later `]` are required; the interior MUST be non-empty.
- Only whitespace may follow `]`.
- Exactly one separator (`..` preferred if present, otherwise `:`) and exactly two integer parts are required.
- Endpoints are normalised to `lo = min(a, b)`, `hi = max(a, b)`.
- The span `hi - lo` MUST NOT exceed 256; spans greater than 256 are rejected. A span of 256 yields 257 members.
- Invalid bus names expand to no members and MUST be ignored for bus connectivity.
- Member names are `NAME` followed immediately by the index, e.g. `DATA[0..3]` yields `DATA0`, `DATA1`, `DATA2`, `DATA3`.

**Per-member semantics.**
- Each bus entry expands into independent per-member nets; members MUST NOT be shorted to each other by the bus itself.
- A bus entry's scope follows `BusEntry.scope` (default `Local`):
  - `Local`: members connect to local labels of the member name in that sheet instance.
  - `Global`: members also connect to global nets of the member name design-wide.
  - `Hierarchical`: members also connect to hierarchical-label scope for that child instance.
- The bus entry's own name and prefix are metadata; member nets are named by the member string unless an explicit non-hierarchical name overrides naming.
- A member-named plain label physically on a bus segment connects to that bus member; a member-named label elsewhere in the same instance still connects through the local member name.
- A bus-range label `NAME[a..b]` or `NAME[a:b]` at a position covered by a bus segment expands into members and links each member to the bus member at that position with the label's own scope. Bus-range labels do not attach physically to wires.
- Bus metadata is reported as resolved bus records containing name, scope, sheet instance identifier, instance path, and expanded member list. Records are deduplicated by `(instance, name, scope, members)` and sorted deterministically.

**Hierarchical bus sheet pins.**
- A sheet pin whose name has valid bus syntax expands into member hierarchical connections for that child instance; the bus pin itself does not create a single scalar sheet-pin node and MUST NOT short its members.
- Each member of the child bus pin connects to a parent bus segment if that segment both contains the member and covers the pin's position.
- A parent label placed exactly at the bus pin position connects to the corresponding child member when the label is that member name or a valid bus-range label whose expansion contains that member.
- The parent physical point at the bus pin position is exposed to parent wires covering that point (and to other objects attached at that same point) without shorting the bus members.
- A hierarchical label inside the child whose name equals a member of a bus sheet pin maps to that child member and is not counted as a naming conflict; a bus-range hierarchical label expands its members into the same mapping.

### 3.8 Schematic output and ordering

`solve_schematic_connectivity` returns resolved nets, resolved buses, pin-to-net mapping, non-bus sheet-pin-to-net mapping, no-connect pin set, and conflicts.

Deterministic ordering requirements:

- Resolved nets are ordered by: anonymous components (no explicit name) before named components, then chosen name, then first pin key, then first sheet-pin key, then first instance path.
- Within a net, pins are ordered by `(sheet_instance_id, symbol_id, pin_id)`, sheet pins by `(sheet_instance_id, sheet_pin_id)`, and bus member names are sorted and deduplicated.
- Pin-to-net and sheet-pin-to-net maps are keyed maps with stable iteration order.
- Anonymous `N$n` numbering follows emitted net order; skipped components do not consume numbers.
- Resolved buses are ordered by `(instance_path, name, scope, bus_id)` and deduplicated as above.
- Conflicts are ordered by `(instance_path, location, names, sheet_id, sheet_instance_id)`.
- No-connect pins are a sorted set by pin key.

## 4. Board Connectivity Semantics

### 4.1 Active copper stackup

The active copper layer set is derived from the board stackup:

1. Collect stackup layers whose kind is copper and whose name maps to a known copper layer.
2. Order top-to-bottom by static copper rank: `TopCopper` (0), `InnerCopper1` (1), `InnerCopper2` (2), `InnerCopper3` (3), `InnerCopper4` (4), `BottomCopper` (5).
3. Remove duplicates. If the resulting set is non-empty, it is the active copper set.
4. Otherwise fall back to `copper_layer_count`:
   - 1: Top only.
   - 0 or 2: Top and Bottom.
   - 3 or 4: Top, Inner1, Inner2, Bottom.
   - 5 or greater: all six canonical copper layers.
5. The default stackup is two-layer FR-4 with Top and Bottom copper.

Only layers in the active set participate in board connectivity.

### 4.2 Objects and layer participation

| Object | Participation rule |
|---|---|
| SMD pad | Participates only on its own `layer` if that layer is an active copper layer; otherwise ignored entirely. |
| Through-hole pad (`ThroughHole`) | Participates on **every** active copper layer regardless of its stored `layer` field. |
| Non-plated through-hole pad (`NpTh`) | Ignored entirely; contributes no copper node, no opens, no shorts, no isolation. |
| Track | Participates only if its layer is an active copper layer; non-copper or inactive tracks are ignored entirely. |
| Via | Participates on active copper layers whose rank lies between the minimum and maximum of `start_layer` and `end_layer` inclusive. Both endpoint layers MUST be copper; non-copper endpoints make the via ignored. A Top-to-Bottom range spans all active copper layers. If no active layer falls in the range, the via is ignored. |
| Zone | Participates only if its layer is an active copper layer. Each polygon in `filled_polygons` with at least 3 vertices becomes a separate copper node on that layer. The zone `outline` is not used for connectivity; `clearance_nm`, `min_thickness_nm`, `thermal_relief`, and `locked` are ignored. Empty or degenerate filled polygons (< 3 vertices) contribute nothing. |

Each filled-zone polygon is a distinct copper object node. Multiple polygons of one zone are NOT implicitly connected to one another; they connect only if they physically touch or overlap.

### 4.3 Board geometry and transforms

**Footprint side and rotation.** Pad world positions use the KiCad Y-down convention: rotating a local vector by a positive `rotation_mdeg` rotates by `-angle` in standard coordinate terms.

For a pad with local offset `(dx, dy)` in a footprint:

1. If the footprint side is `Back`, negate the local X offset; otherwise keep it.
2. Add the footprint position.
3. Rotate around the footprint position by the footprint rotation.
4. The result is the pad's world centre.

Exact quarter-turn transforms for board rotation of a vector `(x, y)` around a centre:

| Normalised angle | `(x, y)` maps to |
|---|---|
| 0 | `(x, y)` |
| 90,000 | `(y, -x)` |
| 180,000 | `(-x, -y)` |
| 270,000 | `(-y, x)` |

For other angles, rotate with angle `-angle_mdeg / 1000` degrees using the standard rotation matrix and round each component to nearest integer nanometre, then add the centre and clamp to `i64`. The inverse transform uses the opposite rotation.

**Pad shapes.**

| Shape | Geometric representation |
|---|---|
| `Rect { width, height }` | Closed axis-aligned rectangle in pad-local space, rotated and mirrored into world space as a 4-corner polygon. |
| `Circle { diameter }` | Zero-length capsule at the pad centre with radius `diameter / 2`. |
| `Oval { width, height }` | Obround capsule: major axis along local X when `width >= height`, otherwise along local Y; radius is `minor / 2`; segment endpoints are offset by `(major - minor) / 2` along the major axis, transformed to world space. |

**Tracks and vias.** A track is a capsule from `start` to `end` with radius `width_nm / 2`. A via is a zero-length capsule at `pos` with radius `diameter_nm / 2`. A zone filled polygon is a closed simple polygon with boundary included.

**Object locations.** Pad centre in world coordinates; track start point; via position; zone filled polygon's first vertex. The location of an island is the stored location of its lowest-index member node.

### 4.4 Collision predicates

All collision predicates are symmetric and **boundary-inclusive**: contact at a distance exactly equal to the sum of radii, exactly on a segment endpoint or interior, or exactly on a polygon edge/vertex counts as touching.

| Pair | Predicate |
|---|---|
| Point vs segment | Collinear within closed segment for membership; exact squared distance to segment <= radius² for radius test. Zero-length segments reduce to point distance. |
| Segment vs segment | Exact `i128` orientation/intersection test including shared endpoints and collinear overlap. Capsule test = exact segment intersection OR any endpoint within the radius-sum of the other segment. |
| Capsule vs capsule | Segment-to-segment minimum distance <= `r1 + r2`, using the exact intersection/endpoint tests above. |
| Circle/point vs segment | Point-to-segment distance <= radius sum. |
| Track/via vs pad | Circle capsule or obround capsule vs pad shape as below. |
| Capsule vs rectangle | Transform capsule endpoints into the pad's doubled-nanometre local frame; true if either endpoint lies inside the closed rectangle, or the capsule segment intersects or lies within the capsule radius of any rectangle edge. |
| Rect pad vs rect pad | Map one rectangle's world polygon into the other pad's doubled local frame and test polygon vs closed axis-aligned rectangle. |
| Pad vs filled polygon | Capsule pads use capsule-vs-polygon; rectangular pads map the polygon into the pad's doubled local frame and test polygon vs rectangle. |
| Capsule vs polygon | True if a capsule endpoint is inside/on the polygon, the capsule centre segment intersects/overlaps the polygon boundary, or any polygon edge lies within the capsule radius of the segment (boundary inclusive). Polygon with < 3 vertices never touches. |
| Polygon vs polygon | True if a vertex of either lies in/on the other or any polygon edges intersect (boundary inclusive). |
| Point vs polygon | Boundary-inclusive exact `i128` point-in-polygon test (boundary points count as inside). |
| Polygon vs axis-aligned rectangle | True if any polygon vertex is inside the closed rectangle, any rectangle corner is inside/on the polygon, or any edge intersects. |

Collision predicates use exact integer cross-products and squared/rational comparisons in `i128` with boundary equality (`<=`). Arbitrary-angle footprint rotation and the conversion to/from doubled local pad frames may involve rounded coordinates; predicates then operate exactly on the resulting integer coordinates.

**Contact location helpers.** Contact locations are rounded to integer nanometres:

- Segment-segment: an endpoint of either segment that lies on both segments if one exists; otherwise the rounded intersection of the supporting lines (or the start point for collinear overlap).
- Capsule-capsule: exact segment intersection point if present; otherwise the closest pair of points on the centre segments and a point stepped by the first capsule's radius toward the second, rounded.
- Capsule-polygon: an endpoint inside the polygon if present; otherwise an edge intersection if present; otherwise the nearest point on the polygon boundary to the capsule centre segment.
- Polygon-polygon: an edge intersection if present; otherwise a vertex of one inside the other; otherwise the first vertex of the first polygon.
- Pads combine the above shape conversions; track/via-to-zone contacts fall back to a zone vertex when a capsule-polygon helper returns no point.

### 4.5 Copper islands

Copper nodes are all participating pads, tracks, vias, and per-polygon zone nodes. Two nodes are adjacent when their active layer sets intersect and their collision predicate is true. Connected components over this adjacency form copper islands.

Each island MUST record:

- A deterministic island identifier assigned in order of each group's smallest node index.
- Sorted set of layers occupied by its member nodes.
- Sorted set of net identifiers present on its members (objects with no net contribute nothing).
- Sorted deduplicated object references.
- Location of the lowest-index member node.

Object references are `Pad { footprint_id, pad_id, ref_des, pad_number }`, `Track(TrackId)`, `Via(ViaId)`, or `Zone(ZoneId)`. A zone reference identifies the zone, not an individual filled polygon; if two polygons of one zone belong to the same island, they contribute one deduplicated zone reference. Separate polygons of one zone may appear as separate islands.

### 4.6 Shorts

An island with two or more distinct non-null net identifiers is a **short**. Short detection MUST:

1. Report each short island once.
2. Include its island identifier, sorted net identifiers, net names resolved from the document (empty string if a net definition is missing), sorted occupied layers, sorted object references, and a contact location.
3. Compute the contact location from the first ordered pair of member nodes (smallest member indices) that have distinct non-null nets, overlapping layers, and a true collision predicate. Use the pair's contact-point helper; if no point is produced, fall back to the first node's stored location. If no such pair is found, fall back to the island location.
4. Emit shorts in island identifier order.

Objects with no net (`None`) do not create shorts, including if they touch objects with nets. Same-net objects touching are not a short.

### 4.7 Opens and ratsnest (Prim MST)

Open detection considers participating pads that have a non-null net identifier.

For each net, pads are grouped by island. If the net has pads on at most one island, no opens are reported. Otherwise the connectivity contract defines a minimum spanning tree over islands:

- Vertices are the islands containing at least one pad of the net, ordered by island identifier.
- Start with the lowest-identifier island in the tree.
- Repeatedly choose the lowest-cost edge from any tree island to any non-tree island, where the cost between two pads is the exact squared Euclidean distance between their pad centres (`i128`), with deterministic tie-break key `(distance², from_footprint_id, from_pad_id, to_footprint_id, to_pad_id)`.
- Add that edge as one open report and mark the destination island in the tree.
- Repeat until all islands of the net are connected. Each open reports net identifier/name, from footprint/pad identifiers and positions, and to footprint/pad identifiers and positions.
- Open reports are finally sorted by `(net_id, from_footprint, from_pad, to_footprint, to_pad)`.

Opens are reported as MST edges (at most islands − 1 per net), not all pairwise ratsnest connections. Positions are world pad centres.

### 4.8 Dangling track endpoints

A track endpoint is **dangling** when it touches no other participating copper node on the track's layer. For each participating track node:

- If `start == end`, evaluate one endpoint; otherwise evaluate `start` and `end` separately in that order.
- An endpoint is connected if any other participating node whose layer set includes the track's layer satisfies the corresponding tip test:
  - Track: exact point-to-segment distance <= `(width_track + width_other) / 2`.
  - Pad: circle contact at the tip with radius `width_track / 2` against the pad shape.
  - Via: distance from tip to via centre <= `(width_track + via_diameter) / 2`.
  - Zone polygon: capsule at the tip (zero-length segment) with radius `width_track / 2` touches the polygon.
- A track is never considered connected to itself for tip testing.
- Dangling reports include track identifier, optional net identifier, layer, and endpoint, and are emitted in node traversal order and endpoint order.

Touching any other copper, regardless of net, counts as connected for dangling purposes. Tracks on inactive or non-copper layers are ignored and never reported.

### 4.9 Isolated copper

An island is reported as **isolated copper** when it contains no pad node. It reports island identifier, sorted net identifiers, sorted layers, island location, and sorted object references. Isolated copper is emitted in island identifier order. Islands containing at least one pad (even a pad with no net or with a different net) are not isolated copper.

## 5. Public API and Data Model Summary

### 5.1 Model inputs (`eda-model`)

| Struct | Key fields used by connectivity |
|---|---|
| `DesignDocument` | `schema_version`, `nets: BTreeMap<NetId, NetDef>`, `schematic`, `board`. |
| `SchematicModel` | `root_sheet_id`, `sheets`, optional `root_instance_id`, `sheet_instances`. |
| `Sheet` | `symbols`, `wires`, `junctions`, `labels`, `power_ports`, `no_connects`, `buses` (all sorted maps). |
| `SymbolInstance` / `SymbolPin` | `pos`, `rotation_mdeg`, `mirrored_x`, `mirrored_y`, pins with `offset`, `number`, `name`, `electrical_type`. |
| `WireSegment` | `id`, `start`, `end`. |
| `Junction` | `id`, `pos`. |
| `SchematicLabel` | `id`, `name`, `scope` (`Local`, `Global`, `Hierarchical`), `pos`, `rotation_mdeg`. |
| `PowerPort` | `id`, `net_name`, `pos`, `rotation_mdeg`. |
| `NoConnectFlag` | `id`, `pos`. |
| `BusEntry` | `id`, `name`, `start`, `end`, `scope` (default `Local`). |
| `SheetInstance` | `id`, `parent_instance_id`, `sheet_id`, `name`, `pos`, `pins: BTreeMap<SheetPinId, SheetPin>`. |
| `SheetPin` | `id`, `name`, `direction`, `pos`, `rotation_mdeg`. |
| `BoardModel` | `stackup`, `footprints`, `tracks`, `vias`, `zones`. |
| `FootprintInstance` / `PadDef` | footprint `pos`, `rotation_mdeg`, `side`; pad `id`, `number`, `name`, `offset`, `shape`, `pad_type`, `layer`, `net_id`. |
| `TrackSegment` | `id`, `net_id`, `layer`, `start`, `end`, `width_nm`. |
| `ViaDef` | `id`, `net_id`, `pos`, `drill_nm`, `diameter_nm`, `start_layer`, `end_layer`. |
| `CopperZone` | `id`, `net_id`, `layer`, `outline`, `filled_polygons`. |
| `Stackup` | `copper_layer_count`, `layers` with `kind` and name; `copper_layers()` resolves active copper. |

### 5.2 Connectivity outputs (`eda-connectivity`)

**Schematic:**

| Type | Fields |
|---|---|
| `PinKey` | `sheet_instance_id`, `symbol_id`, `pin_id`. |
| `PinRef` | `sheet_id`, `sheet_instance_id`, `instance_path`, `symbol_id`, `pin_id`, `ref_des`, `pin_name`. |
| `SheetPinRef` | `sheet_id`, `sheet_instance_id`, `parent_instance_id`, `instance_path`, `pin_id`, `name`, `direction`. |
| `ResolvedSchematicBus` | `name`, `scope`, `sheet_instance_id`, `instance_path`, `members`. |
| `ResolvedSchematicNet` | `name`, `pins`, `sheet_pins`, `is_power`, `bus_members`. |
| `SchematicNetConflict` | `sheet_id`, `sheet_instance_id`, `instance_path`, `names`, `location`, `description`. |
| `SchematicConnectivity` | `nets`, `buses`, `pin_to_net: BTreeMap<PinKey, String>`, `sheet_pin_to_net: BTreeMap<(SheetInstanceId, SheetPinId), String>`, `no_connect_pins: BTreeSet<PinKey>`, `conflicts`. |

**Board:**

| Type | Fields |
|---|---|
| `CopperObjectRef` | `Pad { footprint_id, pad_id, ref_des, pad_number }`, `Track(TrackId)`, `Via(ViaId)`, `Zone(ZoneId)`. |
| `CopperIsland` | `id`, `layers`, `net_ids`, `objects`, `location`. |
| `CopperShort` | `island_id`, `net_ids`, `net_names`, `layers`, `location`, `objects`. |
| `NetOpen` | `net_id`, `net_name`, `from_footprint`, `from_pad`, `from_pos`, `to_footprint`, `to_pad`, `to_pos`. |
| `DanglingTrack` | `track_id`, `net_id`, `layer`, `endpoint`. |
| `IsolatedCopper` | `island_id`, `net_ids`, `layers`, `location`, `objects`. |
| `BoardConnectivity` | `islands`, `shorts`, `opens`, `dangling_tracks`, `isolated_copper`. |

Public entry points: `solve_schematic_connectivity(&DesignDocument) -> SchematicConnectivity`, `solve_board_connectivity(&DesignDocument) -> BoardConnectivity`, `symbol_pin_world_pos`, `expand_bus_name`, and geometry predicates in `geom`. `SchematicConnectivity` provides `net_for_pin` and `pin_ref` lookups.

### 5.3 Location conventions

| Item | Location |
|---|---|
| Pad | World-space pad centre (after side mirror and footprint rotation). |
| Track | `start` endpoint (while dangling reports either endpoint). |
| Via | Centre `pos`. |
| Zone node | First vertex of that filled polygon. |
| Island / isolated copper | Stored location of the lowest-index member node. |
| Short | Contact point of the first touching differing-net pair, falling back to island location. |
| Open | World centres of the two referenced pads. |
| Conflict | Position of a deterministically selected conflicting label/power-port occurrence. |

## 6. Exactness and Numerical Caveats

- **Exact integer predicates.** All collision decisions, segment intersections, point-on-segment tests, point-in-polygon tests, layer checks, and connectivity unions use exact integer arithmetic and inclusive boundary comparisons. Squared/cross-product terms use `i128` with saturating multiplication on squared/cross terms.
- **Arbitrary-angle rotation.** Quarter-turn rotations (0, 90, 180, 270 degrees) are exact integer transforms. Any other rotation angle uses floating-point trigonometry and rounds the rotated offset to the nearest integer nanometre. Subsequent predicates are exact only for the rounded integer result; sub-nanometre rotational error is possible.
- **Contact locations.** Contact-location helpers for non-endpoint intersections and nearest-point calculations use floating-point computation rounded to integer nanometres. Predicate truth does not depend on these rounded contact points.
- **Odd-nanometre halving.** Integer division truncates toward zero for odd values in several places:
  - Track half-width `width_nm / 2`, via radius `diameter_nm / 2`, circle pad radius `diameter / 2`, oval minor radius and major-segment lengths, and track-track/track-via radius sums `(a + b) / 2`.
  - Rectangular pads use a doubled-nanometre local frame so odd rectangle widths/heights are compared exactly inside that frame, but conversions of doubled coordinates back to world nanometres divide by two (`/ 2`) and truncate odd remainders. The same truncation applies to rotated oval capsule endpoints and rectangle world corners.
  - General model rectangle construction from centre and size also halves dimensions with integer truncation.
- **Overflow handling.** Standard nanometre arithmetic saturates; rotation results clamp to the `i64` coordinate range. Extremely large coordinates outside the intended EDA range may lose precision in floating-point rotations or saturate; designs are expected to stay within representable integer nanometre geometry.

## 7. Limits and Out-of-Scope

Connectivity resolution is a deterministic geometric/topological net extractor. The following are explicitly out of scope for this contract:

- UI rendering, selection, editing, and interaction behaviour.
- DRC, ERC, clearance, minimum-width, annular-ring, hole-to-hole, copper-to-edge, or silkscreen rules.
- Net-class width/clearance enforcement or net-class-driven routing constraints.
- Keepout zone enforcement and board outline clipping.
- Teardrops, copper pours/fill generation, thermal-relief calculation, or polygon refill.
- Electromagnetic, analog, timing, signal-integrity, or power-integrity simulation.
- Third-party code, libraries, or licence-encumbered implementations.
- KiCad project, schematic, PCB, Gerber, or Excellon import/export, which remains owned by separate bridge/exporter components.
- Full KiCad bus alias syntax, bus groups, or schematic ERC completeness beyond the bus/collision rules defined here.
- Ratsnest geometric path display beyond the deterministic open-pair MST reports defined here.

## 8. Verification Categories

Conformance is verified by headless tests using integer nanometre fixtures and deterministic fixtures. Test categories MUST cover:

| Category | Required behaviour verified |
|---|---|
| Known-good boards | Through-hole, via, SMD, track, and filled-zone routing yields zero shorts, opens, dangling tracks, and isolated copper. |
| Known-bad boards | Cross-net shorts, open pads across inactive layers, dangling track ends, and floating copper are each detected with the expected references, layers, net names, and locations. |
| Schematic hierarchy | Explicit parent/child instances, root selection, child ordering, sheet pin mapping in parent coordinates, hierarchical/global/local/power-port scoping, and deterministic instance paths. |
| Legacy flat schemas | Documents without explicit instances fall back to one top-level instance per sheet with root-first order. |
| Repeated sheet instances | Multiple placements of one sheet definition keep local labels, buses, pins, and hierarchical mappings isolated per instance while global/power connections bridge by design. |
| Junctions and crossings | Shared endpoints, T-junctions, explicit junctions, interior crossings without junction, and object-on-interior attachment behave exactly as specified. |
| Pin transforms and mirrors | Quarter-turn transforms are exact; mirroring applies before rotation; arbitrary angles round deterministically; pin attachment uses transformed world positions. |
| Labels, naming, conflicts | Naming precedence, merged/chained names, anonymous `N$n` numbering, conflict reporting with location/path, and non-conflict status of mapped hierarchical aliases. |
| No-connect flags | Explicit no-connect flags at pin positions and `NoConnect` pin types populate the no-connect set without removing pins from net resolution. |
| Buses | Both `..` and `:` syntax, ascending/descending bounds, invalid syntax rejection, span limit at 256, per-member independence, bus scopes, bus-range labels, and hierarchical bus pin tapping at pin position or parent label position. |
| Serialization/versioning | Schema version 1 round-trip, rejection of unsupported versions, additive defaults for hierarchy fields and `BusEntry.scope`, and deterministic ordering across reloads. |
| Stackup/layer filtering | Custom stackup copper layers, `copper_layers()` fallback for each count, SMD layer filtering, through-hole spanning active copper, via rank ranges, non-plated holes ignored, inactive tracks/zones ignored. |
| Footprint geometry | Front/back mirroring, exact and arbitrary-angle rotations, rectangle/oval/circle shapes, obround capsule orientation, and pad world-centre locations. |
| Exact boundary collisions | Contact at exactly equal radii, exact segment endpoints, collinear overlaps, polygon vertices/edges, and rectangle boundaries counts as touching; just outside boundary does not. |
| Zones | Each filled polygon is a separate node; multiple polygons of one zone do not implicitly connect; zone contact with pads/tracks/vias/polygons and isolation reporting. |
| Determinism | Repeated runs produce identical net names, bus lists, conflicts, island ordering, object ordering, shorts, opens, dangling endpoints, and isolated copper; tie-breakers resolve equal distances deterministically. |

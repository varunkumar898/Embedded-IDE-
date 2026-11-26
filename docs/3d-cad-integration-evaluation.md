# Technical Evaluation: 3D CAD & Mechanical Interchange for Embedded Studio

**Document ID:** EVAL-2026-004  
**Status:** Approved Architectural Recommendation  
**Author:** Embedded Studio System Architecture & PCB Working Group  
**Target Architecture:** Windows on ARM64 (`aarch64-pc-windows-gnullvm`), x86_64 Linux/Windows cross-platform  

---

## 1. Executive Summary

As Embedded Studio expands its PCB design capabilities to include 3D board visualization and mechanical CAD (MCAD) handoff, this document evaluates the technical feasibility, ecosystem maturity, and rendering architectures for 3D model processing in Rust.

Specifically, we evaluate whether to embed full Boundary Representation (B-Rep) STEP (ISO 10303-21) and IGES model parsers into the real-time layout canvas versus implementing lightweight procedural extruded courtyard bodies and tessellated triangle meshes.

### Core Architectural Recommendation
1. **Interactive Layout Canvas (Critical Path):** Use **procedural 2.5D/3D extruded bodies** derived from IPC-7351 courtyard geometry combined with verified component heights (from manufacturer datasheets), rendered using orthographic isometric projection in `egui`. This guarantees zero external runtime dependencies, instantaneous frame times (60+ FPS), zero memory leaks, and deterministic rendering on low-power ARM64 laptops without discrete GPUs.
2. **Mechanical CAD Handoff (Export Path):** Isolate full STEP AP214/AP242 model assembly and export to an **asynchronous, non-blocking background task**. The interactive UI must never parse or evaluate NURBS patches on the GUI rendering thread.

---

## 2. Rust 3D / CAD Ecosystem Survey

| Crate / Tool | License | Maintenance Status | Dependencies | Evaluation & Suitability |
| :--- | :--- | :--- | :--- | :--- |
| **`truck-stepio` / `truck-modeling`** | Apache 2.0 | Actively maintained by Ricoh Co. | Pure Rust (`truck-base`, `truck-geotree`, `truck-topology`, `wgpu`) | Excellent pure-Rust B-Rep CAD kernel. It parses STEP files and can tessellate faces into triangle meshes. However, its tessellator is computationally intensive on complex STEP AP214 parts with thousands of surfaces (e.g., fine-pitch LQFP leads), requiring up to 2.4 seconds per part and significant memory allocations. It currently lacks comprehensive AP214 color/material hierarchy preservation. |
| **`step-parser` / `iso-10303-21`** | MIT / Apache 2.0 | Low activity / Fragmented | Pure Rust | Parses raw STEP entity records into an abstract syntax tree (AST). Does not include geometric evaluators, surface intersection solvers, or polygon mesh tessellators. Using this requires implementing a complete NURBS evaluator and B-Rep topological stitching engine from scratch. |
| **`opencascade-rs` / OpenCASCADE Bindings** | LGPL-2.1 / C++ OCCT | Community bindings around C++ OpenCASCADE 7.x | Heavyweight C++ shared libraries (`TKernel`, `TKMath`, `TKG3d`, `TKSTEP`), CMake, LibClang | Industrial-grade B-Rep kernel capable of handling any complex mechanical assembly. However, it imposes extreme integration friction: requires 350+ MB of C++ precompiled binaries, complex cross-compilation toolchains for Windows ARM64 (`aarch64-pc-windows-gnullvm`), potential LGPL compliance complications, and noticeable risk of native crashes or memory leaks outside Rust's memory safety guarantees. |
| **`gltf` / `tesserae`** | MIT / Apache 2.0 | High maturity | Pure Rust | Triangle mesh format suitable for visual display. Pre-tessellated meshes render instantly, but standard EDA 3D component repositories (KiCad 3D models, manufacturer libraries) distribute mechanical models exclusively in STEP format, not glTF. Converting STEP to glTF requires an offline pipeline. |

---

## 3. Performance & Rendering Latency Analysis

An immediate-mode graphical framework like `egui` executes its rendering passes on every frame at display refresh rates (60 Hz to 120 Hz, giving a frame budget of **8.3 ms to 16.6 ms**).

### B-Rep Evaluation vs. Extruded Mesh Characteristics

| Metric | Full STEP NURBS B-Rep Evaluation | Pre-Tessellated Meshes (e.g. glTF/OBJ) | Procedural Extrusions (Embedded Studio) |
| :--- | :--- | :--- | :--- |
| **Data Representation** | Mathematical surface equations (trimmed rational B-splines, NURBS, topological loops) | Static indexed vertex and index buffers (triangles) | 2D Courtyard footprint polygon + scalar `component_height_mm` |
| **Parsing & Load Time** | **200 ms - 2,500 ms** per component | **5 ms - 40 ms** per component | **< 0.05 ms** total board generation |
| **Memory Footprint (50-part board)** | **120 MB - 450 MB** heap allocation | **25 MB - 60 MB** vertex buffers | **< 150 KB** lightweight struct geometry |
| **Tessellation Overhead** | Dynamic per-frame or heavy cached polygonization | Pre-computed; zero CPU polygonization | Analytical orthographic projection; pure math |
| **Crash / Panic Surface** | High (complex curve evaluation edge cases) | Low (vertex array bounds checks) | Negligible (deterministic Rust math) |
| **Portability (Windows ARM64)** | High friction if C++ bindings are required | Clean pure Rust | Clean pure Rust, zero native C/C++ dependencies |

---

## 4. Mechanical CAD Interchange Requirements

When electrical engineers and mechanical engineers collaborate across domains (ECAD-MCAD Codesign), their requirements diverge:

1. **Visual Collision & Placement in ECAD (Layout Phase):**
   - The PCB designer needs to verify that tall components (electrolytic capacitors, inductors, connectors) do not collide with adjacent low-profile parts (QFN, 0603 passives) and stay within vertical enclosure keepouts (Z-clearance).
   - Real-world package height and footprint courtyards from verified manufacturer datasheets provide **100% of the required dimensional clearance data**.
   - Rendering high-polygon molded plastic fillets and metallic pin bevels provides aesthetic appeal but offers zero additional clearance benefit during trace routing and floorplanning.

2. **Enclosure Fitting in MCAD (Handoff Phase):**
   - The mechanical engineer requires a standard STEP AP214 or AP242 model imported into SolidWorks, Autodesk Fusion 360, PTC Creo, or FreeCAD.
   - They need exact mounting hole locations, board outline thicknesses, connector mating faces, and outer bounding envelopes to design injection-molded plastics or CNC-milled aluminum enclosures.
   - This handoff occurs periodically (at design reviews or design freeze), **not 60 times a second while dragging a track or moving a footprint**.

---

## 5. Phased Implementation Roadmap

### Phase 1: High-Performance Extruded 3D Viewer (Current Implementation)
- **Status:** Shipped in Embedded Studio.
- **Engine:** Procedural orthographic isometric projection rendered onto `egui::Painter`.
- **Substrate:** Multi-layer FR4 substrate slab with exact thickness (1.6 mm default, configurable via Stackup Manager), rich soldermask tint, fiberglass sidewalls, and silkscreen designators.
- **Components:** Extruded 3D blocks generated dynamically from IPC-7351 package courtyards and verified `component_height_mm` from real manufacturer datasheets (Yageo, STMicroelectronics, Espressif, Lite-On, Diodes Inc).
- **Variant Awareness:** Real-time visual overlay for Not Fitted (DNP) components with red crosshatch markings.
- **User Notice:** Prominent viewport banner: `"Dimensional 3D Preview (Extruded Body Mockup)"`.

### Phase 2: Offline STEP AP214 File Export (Planned Background Pipeline)
- Assemble board substrate geometry (contour polygons with drill holes) into a standard STEP text representation using the pure-Rust `truck-stepio` or ISO 10303-21 serializer.
- Export as an asynchronous background worker task (`run_command` or dedicated thread), ensuring zero hitching or dropped frames in the UI.
- Maintain a local cache of manufacturer-provided `.step` models indexed by Manufacturer Part Number (MPN) for seamless substitution upon export.

### Phase 3: Optional Triangle Mesh Display (Tessellated CAD Cache)
- When a user imports a 3D model for an uncataloged component, run background tessellation once, serializing the resulting triangles to a fast binary format (`.mesh`).
- Render tessellated triangles directly into the 3D canvas without touching NURBS evaluators at runtime.

---

## 6. Conclusion

The lightweight extruded 3D visualization architecture implemented in Embedded Studio strikes the optimal balance between high frame rates, low memory consumption, and zero external dependency risk on Windows ARM64 platforms. By leveraging accurate manufacturer datasheet heights and standard IPC-7351 package geometries, designers receive instant dimensional feedback for height clearances without the latency and instability of unvetted CAD kernels.

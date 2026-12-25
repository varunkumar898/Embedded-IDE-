//! `core-pcb`: Printed Circuit Board (PCB) design, IPC-7351 footprint synthesis,
//! KiCad footprint parsing, DRC verification, and RS-274X Gerber & Excellon drill generation.

#![allow(clippy::map_entry, clippy::type_complexity, clippy::collapsible_match)]

pub mod alignment;
pub mod board;
pub mod bom;
pub mod curated_library;
pub mod drc;
pub mod eda_bridge;
pub mod excellon;
pub mod footprint;
pub mod geometry;
pub mod gerber;
pub mod ipc7351;
pub mod kicad_cli;
pub mod kicad_parser;
pub mod kicad_pcb_export;
pub mod kicad_sym_parser;
pub mod layer;
pub mod mcu_footprint;
pub mod model_3d;
pub mod netlist_sync;
pub mod shared_library;
pub mod sourcing_api;
pub mod unified_component;

pub use alignment::{AlignMode, DistributeMode, PcbAlignmentEngine};
pub use board::{BoardOutline, NetClass, PcbBoard, PcbTrace, PcbVia, RatsnestConnection};
pub use bom::{BomDocument, BomLineItem};
pub use curated_library::{ComponentCategory, CuratedComponent, CuratedLibrary};
pub use drc::{DrcEngine, DrcViolation};
pub use excellon::ExcellonExporter;
pub use footprint::{PadShape, PadType, PcbFootprint, PcbPad};
pub use geometry::{Point2D, Rect2D, Segment2D};
pub use gerber::{ApertureDef, GerberExporter, GerberParser, ParsedGerberPrimitive};
pub use ipc7351::{
    calculate_two_terminal_smd, generate_capacitor_0603, generate_resistor_0603, generate_soic8,
    generate_sot23, standard_resistor_0603_dims, ChipDimensions, DensityLevel, IpcCalculatedPad,
};
pub use kicad_cli::{KiCadCli, KiCadDrcReport, KiCadStatus};
pub use kicad_parser::{
    layer_from_kicad_name, parse_kicad_mod, parse_kicad_pcb, serialize_kicad_mod, SExpr,
};
pub use kicad_pcb_export::{
    export_kicad_pcb, export_kicad_project, export_kicad_sch, layer_to_kicad_name,
};
pub use kicad_sym_parser::{parse_kicad_sym, serialize_kicad_sym, KiCadSymbol, KiCadSymbolPin};
pub use layer::{LayerVisibility, PcbLayer, StackupDefinition, StackupItemKind, StackupLayerItem};

pub use mcu_footprint::{generate_esp32_qfn48, generate_lqfp64, generate_mcu_footprint};
pub use netlist_sync::{
    sync_multi_sheet_to_board, sync_schematic_to_board, sync_schematic_to_board_checked,
    verify_schematic_board_sync, SyncVerificationReport,
};
pub use shared_library::{LibrarySource, SharedLibrary, SharedLibraryItem};

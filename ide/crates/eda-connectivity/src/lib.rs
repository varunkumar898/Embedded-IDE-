//! `eda-connectivity`: Headless schematic and PCB copper connectivity engine.

pub mod board;
pub mod geom;
pub mod schematic;

pub use board::{
    solve_board_connectivity, BoardConnectivity, CopperIsland, CopperObjectRef, CopperShort,
    DanglingTrack, IsolatedCopper, NetOpen,
};
pub use schematic::{
    expand_bus_name, solve_schematic_connectivity, symbol_pin_world_pos, PinKey, PinRef,
    ResolvedSchematicBus, ResolvedSchematicNet, SchematicConnectivity, SchematicNetConflict,
    SheetPinRef,
};

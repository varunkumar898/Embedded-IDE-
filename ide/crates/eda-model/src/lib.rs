//! `eda-model`: Unified EDA design database with exact integer nanometre units,
//! stable typed object IDs, layer stackup, and versioned serialization.

pub mod document;
pub mod ids;
pub mod layers;
pub mod storage;
pub mod units;

pub use document::{
    BoardModel, BoardOutlineModel, BoardSide, BusEntry, CopperZone, DesignDocument, DesignMetadata,
    DesignRulesConfig, FootprintInstance, Junction, KeepoutZone, LabelScope, NetClassDef, NetDef,
    NoConnectFlag, PadDef, PadShapeNm, PadTypeNm, PinElectricalType, PowerPort, SchematicLabel,
    SchematicModel, Sheet, SheetInstance, SheetPin, SheetPinDirection, SymbolInstance, SymbolPin,
    TrackSegment, ViaDef, WireSegment, CURRENT_SCHEMA_VERSION,
};
pub use ids::{
    BusId, FootprintId, IdAllocator, JunctionId, KeepoutId, LabelId, NetClassId, NetId,
    NoConnectId, PadId, PinId, PowerPortId, RuleId, SheetId, SheetInstanceId, SheetPinId, SymbolId,
    TrackId, ViaId, WireId, ZoneId,
};
pub use layers::{Layer, Stackup, StackupLayer, StackupLayerKind};
pub use storage::StorageError;
pub use units::{
    AngleMillideg, Nm, PointNm, RectNm, NM_PER_INCH, NM_PER_MIL, NM_PER_MM, NM_PER_UM,
};

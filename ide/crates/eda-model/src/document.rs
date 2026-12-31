//! Unified EDA design database: single source of truth for schematic, PCB,
//! nets, layers, and design rules.

use crate::ids::*;
use crate::layers::{Layer, Stackup};
use crate::units::{AngleMillideg, Nm, PointNm};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DesignMetadata {
    pub title: String,
    pub revision: String,
    pub author: String,
    pub target_mcu: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetClassDef {
    pub id: NetClassId,
    pub name: String,
    pub track_width_nm: Nm,
    pub clearance_nm: Nm,
    pub via_drill_nm: Nm,
    pub via_diameter_nm: Nm,
    pub diff_pair_width_nm: Nm,
    pub diff_pair_gap_nm: Nm,
}

impl NetClassDef {
    pub fn signal(id: NetClassId) -> Self {
        Self {
            id,
            name: "Signal".into(),
            track_width_nm: Nm::from_mm(0.25),
            clearance_nm: Nm::from_mm(0.20),
            via_drill_nm: Nm::from_mm(0.30),
            via_diameter_nm: Nm::from_mm(0.60),
            diff_pair_width_nm: Nm::from_mm(0.20),
            diff_pair_gap_nm: Nm::from_mm(0.20),
        }
    }

    pub fn power(id: NetClassId) -> Self {
        Self {
            id,
            name: "Power".into(),
            track_width_nm: Nm::from_mm(0.50),
            clearance_nm: Nm::from_mm(0.30),
            via_drill_nm: Nm::from_mm(0.40),
            via_diameter_nm: Nm::from_mm(0.80),
            diff_pair_width_nm: Nm::from_mm(0.50),
            diff_pair_gap_nm: Nm::from_mm(0.30),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetDef {
    pub id: NetId,
    pub name: String,
    pub net_class_id: NetClassId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PinElectricalType {
    Input,
    Output,
    Bidirectional,
    TriState,
    #[default]
    Passive,
    PowerIn,
    PowerOut,
    OpenCollector,
    OpenEmitter,
    NoConnect,
    Free,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolPin {
    pub id: PinId,
    pub number: String,
    pub name: String,
    pub offset: PointNm,
    pub electrical_type: PinElectricalType,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolInstance {
    pub id: SymbolId,
    pub ref_des: String,
    pub value: String,
    pub lib_id: String,
    pub footprint_name: Option<String>,
    pub footprint_id: Option<FootprintId>,
    pub pos: PointNm,
    pub rotation_mdeg: AngleMillideg,
    pub mirrored_x: bool,
    pub mirrored_y: bool,
    pub ref_offset: PointNm,
    pub val_offset: PointNm,
    pub pins: Vec<SymbolPin>,
    pub properties: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireSegment {
    pub id: WireId,
    pub start: PointNm,
    pub end: PointNm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Junction {
    pub id: JunctionId,
    pub pos: PointNm,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum LabelScope {
    #[default]
    Local,
    Global,
    Hierarchical,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicLabel {
    pub id: LabelId,
    pub name: String,
    pub scope: LabelScope,
    pub pos: PointNm,
    pub rotation_mdeg: AngleMillideg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerPort {
    pub id: PowerPortId,
    pub net_name: String,
    pub pos: PointNm,
    pub rotation_mdeg: AngleMillideg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoConnectFlag {
    pub id: NoConnectId,
    pub pos: PointNm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusEntry {
    pub id: BusId,
    pub name: String,
    pub start: PointNm,
    pub end: PointNm,
    /// Bus scope follows schematic label scoping: local to a sheet instance,
    /// global across the design, or exposed through hierarchical sheet pins.
    #[serde(default)]
    pub scope: LabelScope,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum SheetPinDirection {
    Input,
    Output,
    Bidirectional,
    TriState,
    #[default]
    Passive,
}

/// A hierarchical port on a sheet symbol in the parent sheet's coordinate space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetPin {
    pub id: SheetPinId,
    pub name: String,
    #[serde(default)]
    pub direction: SheetPinDirection,
    pub pos: PointNm,
    #[serde(default)]
    pub rotation_mdeg: AngleMillideg,
}

/// A placed occurrence of a `Sheet`. Multiple instances of the same sheet
/// definition have independent local net scopes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetInstance {
    pub id: SheetInstanceId,
    pub parent_instance_id: Option<SheetInstanceId>,
    pub sheet_id: SheetId,
    pub name: String,
    #[serde(default)]
    pub pos: PointNm,
    pub width_nm: Nm,
    pub height_nm: Nm,
    #[serde(default)]
    pub pins: BTreeMap<SheetPinId, SheetPin>,
}

impl SheetInstance {
    pub fn new(
        id: SheetInstanceId,
        parent_instance_id: Option<SheetInstanceId>,
        sheet_id: SheetId,
        name: impl Into<String>,
    ) -> Self {
        let name = name.into();
        Self {
            id,
            parent_instance_id,
            sheet_id,
            name,
            pos: PointNm::ZERO,
            width_nm: Nm::from_mm(40.0),
            height_nm: Nm::from_mm(30.0),
            pins: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: SheetId,
    pub name: String,
    pub title: String,
    pub order: u32,
    pub width_nm: Nm,
    pub height_nm: Nm,
    pub symbols: BTreeMap<SymbolId, SymbolInstance>,
    pub wires: BTreeMap<WireId, WireSegment>,
    pub junctions: BTreeMap<JunctionId, Junction>,
    pub labels: BTreeMap<LabelId, SchematicLabel>,
    pub power_ports: BTreeMap<PowerPortId, PowerPort>,
    pub no_connects: BTreeMap<NoConnectId, NoConnectFlag>,
    pub buses: BTreeMap<BusId, BusEntry>,
}

impl Sheet {
    pub fn new(id: SheetId, name: impl Into<String>, order: u32) -> Self {
        let name_str = name.into();
        Self {
            id,
            title: name_str.clone(),
            name: name_str,
            order,
            width_nm: Nm::from_mm(297.0), // A4 landscape
            height_nm: Nm::from_mm(210.0),
            symbols: BTreeMap::new(),
            wires: BTreeMap::new(),
            junctions: BTreeMap::new(),
            labels: BTreeMap::new(),
            power_ports: BTreeMap::new(),
            no_connects: BTreeMap::new(),
            buses: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchematicModel {
    pub root_sheet_id: SheetId,
    pub sheets: BTreeMap<SheetId, Sheet>,
    #[serde(default)]
    pub root_instance_id: Option<SheetInstanceId>,
    #[serde(default)]
    pub sheet_instances: BTreeMap<SheetInstanceId, SheetInstance>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardSide {
    Front,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadShapeNm {
    Rect { width: Nm, height: Nm },
    Circle { diameter: Nm },
    Oval { width: Nm, height: Nm },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PadTypeNm {
    Smd,
    ThroughHole { drill_nm: Nm },
    NpTh { drill_nm: Nm },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadDef {
    pub id: PadId,
    pub number: String,
    pub name: String,
    pub offset: PointNm,
    pub shape: PadShapeNm,
    pub pad_type: PadTypeNm,
    pub layer: Layer,
    pub net_id: Option<NetId>,
    pub pin_role: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FootprintInstance {
    pub id: FootprintId,
    pub symbol_id: Option<SymbolId>,
    pub ref_des: String,
    pub value: String,
    pub package_name: String,
    pub pos: PointNm,
    pub rotation_mdeg: AngleMillideg,
    pub side: BoardSide,
    pub locked: bool,
    pub pads: Vec<PadDef>,
    pub courtyard: Vec<PointNm>,
    pub silkscreen: Vec<(PointNm, PointNm)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackSegment {
    pub id: TrackId,
    pub net_id: Option<NetId>,
    pub layer: Layer,
    pub start: PointNm,
    pub end: PointNm,
    pub width_nm: Nm,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViaDef {
    pub id: ViaId,
    pub net_id: Option<NetId>,
    pub pos: PointNm,
    pub drill_nm: Nm,
    pub diameter_nm: Nm,
    pub start_layer: Layer,
    pub end_layer: Layer,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopperZone {
    pub id: ZoneId,
    pub net_id: Option<NetId>,
    pub layer: Layer,
    pub outline: Vec<PointNm>,
    pub clearance_nm: Nm,
    pub min_thickness_nm: Nm,
    pub thermal_relief: bool,
    pub filled_polygons: Vec<Vec<PointNm>>,
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepoutZone {
    pub id: KeepoutId,
    pub layers: Vec<Layer>,
    pub outline: Vec<PointNm>,
    pub no_tracks: bool,
    pub no_vias: bool,
    pub no_zones: bool,
    pub no_components: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardOutlineModel {
    pub width_nm: Nm,
    pub height_nm: Nm,
    pub corner_radius_nm: Nm,
    /// Optional explicit polygon outline; when empty, `width_nm x height_nm` rectangle is used.
    pub polygon: Vec<PointNm>,
}

impl Default for BoardOutlineModel {
    fn default() -> Self {
        Self {
            width_nm: Nm::from_mm(100.0),
            height_nm: Nm::from_mm(80.0),
            corner_radius_nm: Nm::from_mm(2.0),
            polygon: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardModel {
    pub outline: BoardOutlineModel,
    pub stackup: Stackup,
    pub grid_step_nm: Nm,
    pub snap_to_grid: bool,
    pub footprints: BTreeMap<FootprintId, FootprintInstance>,
    pub tracks: BTreeMap<TrackId, TrackSegment>,
    pub vias: BTreeMap<ViaId, ViaDef>,
    pub zones: BTreeMap<ZoneId, CopperZone>,
    pub keepouts: BTreeMap<KeepoutId, KeepoutZone>,
}

impl Default for BoardModel {
    fn default() -> Self {
        Self {
            outline: BoardOutlineModel::default(),
            stackup: Stackup::default(),
            grid_step_nm: Nm::from_mm(0.5),
            snap_to_grid: true,
            footprints: BTreeMap::new(),
            tracks: BTreeMap::new(),
            vias: BTreeMap::new(),
            zones: BTreeMap::new(),
            keepouts: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignRulesConfig {
    pub min_track_width_nm: Nm,
    pub min_clearance_nm: Nm,
    pub min_via_drill_nm: Nm,
    pub min_annular_ring_nm: Nm,
    pub min_hole_to_hole_nm: Nm,
    pub copper_to_edge_nm: Nm,
    pub silkscreen_clearance_nm: Nm,
}

impl Default for DesignRulesConfig {
    fn default() -> Self {
        Self {
            min_track_width_nm: Nm::from_mm(0.15),
            min_clearance_nm: Nm::from_mm(0.15),
            min_via_drill_nm: Nm::from_mm(0.20),
            min_annular_ring_nm: Nm::from_mm(0.125),
            min_hole_to_hole_nm: Nm::from_mm(0.25),
            copper_to_edge_nm: Nm::from_mm(0.30),
            silkscreen_clearance_nm: Nm::from_mm(0.15),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignDocument {
    pub schema_version: u32,
    pub id_alloc: IdAllocator,
    pub metadata: DesignMetadata,
    pub net_classes: BTreeMap<NetClassId, NetClassDef>,
    pub nets: BTreeMap<NetId, NetDef>,
    pub schematic: SchematicModel,
    pub board: BoardModel,
    pub rules: DesignRulesConfig,
}

impl Default for DesignDocument {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

impl DesignDocument {
    pub fn new(title: impl Into<String>) -> Self {
        let mut id_alloc = IdAllocator::default();
        let signal_id = NetClassId(id_alloc.next_raw());
        let power_id = NetClassId(id_alloc.next_raw());
        let root_sheet_id = SheetId(id_alloc.next_raw());

        let mut net_classes = BTreeMap::new();
        net_classes.insert(signal_id, NetClassDef::signal(signal_id));
        net_classes.insert(power_id, NetClassDef::power(power_id));

        let mut sheets = BTreeMap::new();
        sheets.insert(root_sheet_id, Sheet::new(root_sheet_id, "Root", 0));

        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            id_alloc,
            metadata: DesignMetadata {
                title: title.into(),
                ..Default::default()
            },
            net_classes,
            nets: BTreeMap::new(),
            schematic: SchematicModel {
                root_sheet_id,
                sheets,
                root_instance_id: None,
                sheet_instances: BTreeMap::new(),
            },
            board: BoardModel::default(),
            rules: DesignRulesConfig::default(),
        }
    }

    pub fn default_signal_class_id(&self) -> NetClassId {
        self.net_classes
            .values()
            .find(|c| c.name == "Signal")
            .map(|c| c.id)
            .or_else(|| self.net_classes.keys().next().copied())
            .unwrap_or(NetClassId(1))
    }

    pub fn ensure_net(&mut self, name: &str) -> NetId {
        if let Some((&id, _)) = self.nets.iter().find(|(_, n)| n.name == name) {
            return id;
        }
        let id = NetId(self.id_alloc.next_raw());
        let net_class_id = if is_power_net_name(name) {
            self.net_classes
                .values()
                .find(|c| c.name == "Power")
                .map(|c| c.id)
                .unwrap_or_else(|| self.default_signal_class_id())
        } else {
            self.default_signal_class_id()
        };
        self.nets.insert(
            id,
            NetDef {
                id,
                name: name.to_string(),
                net_class_id,
            },
        );
        id
    }

    pub fn net_name(&self, id: Option<NetId>) -> &str {
        id.and_then(|nid| self.nets.get(&nid))
            .map(|n| n.name.as_str())
            .unwrap_or("")
    }

    pub fn alloc_symbol_id(&mut self) -> SymbolId {
        SymbolId(self.id_alloc.next_raw())
    }

    pub fn alloc_pin_id(&mut self) -> PinId {
        PinId(self.id_alloc.next_raw())
    }

    pub fn alloc_wire_id(&mut self) -> WireId {
        WireId(self.id_alloc.next_raw())
    }

    pub fn alloc_label_id(&mut self) -> LabelId {
        LabelId(self.id_alloc.next_raw())
    }

    pub fn alloc_power_port_id(&mut self) -> PowerPortId {
        PowerPortId(self.id_alloc.next_raw())
    }

    pub fn alloc_footprint_id(&mut self) -> FootprintId {
        FootprintId(self.id_alloc.next_raw())
    }

    pub fn alloc_pad_id(&mut self) -> PadId {
        PadId(self.id_alloc.next_raw())
    }

    pub fn alloc_track_id(&mut self) -> TrackId {
        TrackId(self.id_alloc.next_raw())
    }

    pub fn alloc_via_id(&mut self) -> ViaId {
        ViaId(self.id_alloc.next_raw())
    }

    pub fn alloc_zone_id(&mut self) -> ZoneId {
        ZoneId(self.id_alloc.next_raw())
    }

    pub fn alloc_sheet_id(&mut self) -> SheetId {
        SheetId(self.id_alloc.next_raw())
    }

    pub fn alloc_sheet_instance_id(&mut self) -> SheetInstanceId {
        SheetInstanceId(self.id_alloc.next_raw())
    }

    pub fn alloc_sheet_pin_id(&mut self) -> SheetPinId {
        SheetPinId(self.id_alloc.next_raw())
    }

    pub fn alloc_junction_id(&mut self) -> JunctionId {
        JunctionId(self.id_alloc.next_raw())
    }

    pub fn alloc_no_connect_id(&mut self) -> NoConnectId {
        NoConnectId(self.id_alloc.next_raw())
    }

    pub fn alloc_bus_id(&mut self) -> BusId {
        BusId(self.id_alloc.next_raw())
    }

    /// Create and register the explicit root sheet instance for hierarchical solving.
    pub fn instantiate_root_sheet(&mut self) -> SheetInstanceId {
        if let Some(id) = self.schematic.root_instance_id {
            if self.schematic.sheet_instances.contains_key(&id) {
                return id;
            }
        }
        let id = self.alloc_sheet_instance_id();
        let root_sheet_id = self.schematic.root_sheet_id;
        let name = self
            .schematic
            .sheets
            .get(&root_sheet_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "Root".into());
        self.schematic
            .sheet_instances
            .insert(id, SheetInstance::new(id, None, root_sheet_id, name));
        self.schematic.root_instance_id = Some(id);
        id
    }

    /// Place a child sheet instance under an existing parent instance.
    pub fn instantiate_child_sheet(
        &mut self,
        parent_instance_id: SheetInstanceId,
        sheet_id: SheetId,
        name: impl Into<String>,
        pos: PointNm,
    ) -> SheetInstanceId {
        let id = self.alloc_sheet_instance_id();
        let mut instance = SheetInstance::new(id, Some(parent_instance_id), sheet_id, name);
        instance.pos = pos;
        self.schematic.sheet_instances.insert(id, instance);
        id
    }
}

fn is_power_net_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper == "GND"
        || upper == "VSS"
        || upper == "VCC"
        || upper == "VDD"
        || upper.starts_with("3V3")
        || upper.starts_with("+3V3")
        || upper.starts_with("+5V")
        || upper.starts_with("VBUS")
}

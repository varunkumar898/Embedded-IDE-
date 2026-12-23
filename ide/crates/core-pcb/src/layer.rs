//! PCB layer stackup and definitions.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PcbLayer {
    TopCopper,    // L1 (F.Cu)
    InnerCopper1, // L2 (In1.Cu / GND Plane)
    InnerCopper2, // L3 (In2.Cu / Power Plane)
    InnerCopper3, // L4 (In3.Cu / Signal Plane)
    InnerCopper4, // L5 (In4.Cu / Signal Plane)
    BottomCopper, // L4 or L6 (B.Cu)
    TopSilkscreen,
    BottomSilkscreen,
    TopSoldermask,
    BottomSoldermask,
    TopPaste,
    BottomPaste,
    TopCourtyard,
    BottomCourtyard,
    TopFab,
    BottomFab,
    EdgeCuts,
}

impl PcbLayer {
    pub fn name(&self) -> &'static str {
        match self {
            Self::TopCopper => "F.Cu (Top Copper - L1)",
            Self::InnerCopper1 => "In1.Cu (Inner Copper 1 - L2)",
            Self::InnerCopper2 => "In2.Cu (Inner Copper 2 - L3)",
            Self::InnerCopper3 => "In3.Cu (Inner Copper 3 - L4)",
            Self::InnerCopper4 => "In4.Cu (Inner Copper 4 - L5)",
            Self::BottomCopper => "B.Cu (Bottom Copper)",
            Self::TopSilkscreen => "F.SilkS (Top Silkscreen)",
            Self::BottomSilkscreen => "B.SilkS (Bottom Silkscreen)",
            Self::TopSoldermask => "F.Mask (Top Soldermask)",
            Self::BottomSoldermask => "B.Mask (Bottom Soldermask)",
            Self::TopPaste => "F.Paste (Top Solder Paste)",
            Self::BottomPaste => "B.Paste (Bottom Solder Paste)",
            Self::TopCourtyard => "F.CrtYd (Top Courtyard)",
            Self::BottomCourtyard => "B.CrtYd (Bottom Courtyard)",
            Self::TopFab => "F.Fab (Top Fabrication)",
            Self::BottomFab => "B.Fab (Bottom Fabrication)",
            Self::EdgeCuts => "Edge.Cuts (Board Outline)",
        }
    }

    pub fn short_name(&self) -> &'static str {
        match self {
            Self::TopCopper => "F.Cu",
            Self::InnerCopper1 => "In1.Cu",
            Self::InnerCopper2 => "In2.Cu",
            Self::InnerCopper3 => "In3.Cu",
            Self::InnerCopper4 => "In4.Cu",
            Self::BottomCopper => "B.Cu",
            Self::TopSilkscreen => "F.SilkS",
            Self::BottomSilkscreen => "B.SilkS",
            Self::TopSoldermask => "F.Mask",
            Self::BottomSoldermask => "B.Mask",
            Self::TopPaste => "F.Paste",
            Self::BottomPaste => "B.Paste",
            Self::TopCourtyard => "F.CrtYd",
            Self::BottomCourtyard => "B.CrtYd",
            Self::TopFab => "F.Fab",
            Self::BottomFab => "B.Fab",
            Self::EdgeCuts => "Edge.Cuts",
        }
    }

    pub fn gerber_extension(&self) -> &'static str {
        match self {
            Self::TopCopper => "gtl",
            Self::InnerCopper1 => "g2",
            Self::InnerCopper2 => "g3",
            Self::InnerCopper3 => "g4",
            Self::InnerCopper4 => "g5",
            Self::BottomCopper => "gbl",
            Self::TopSilkscreen => "gto",
            Self::BottomSilkscreen => "gbo",
            Self::TopSoldermask => "gts",
            Self::BottomSoldermask => "gbs",
            Self::TopPaste => "gtp",
            Self::BottomPaste => "gbp",
            Self::TopCourtyard => "gm1",
            Self::BottomCourtyard => "gm2",
            Self::TopFab => "fab",
            Self::BottomFab => "bfab",
            Self::EdgeCuts => "gko",
        }
    }

    /// KiCad `FlipLayer`: maps Front <-> Back layers while leaving inner/edge layers unchanged.
    pub fn flip_side(&self) -> Self {
        match self {
            Self::TopCopper => Self::BottomCopper,
            Self::BottomCopper => Self::TopCopper,
            Self::TopSilkscreen => Self::BottomSilkscreen,
            Self::BottomSilkscreen => Self::TopSilkscreen,
            Self::TopSoldermask => Self::BottomSoldermask,
            Self::BottomSoldermask => Self::TopSoldermask,
            Self::TopPaste => Self::BottomPaste,
            Self::BottomPaste => Self::TopPaste,
            Self::TopCourtyard => Self::BottomCourtyard,
            Self::BottomCourtyard => Self::TopCourtyard,
            Self::TopFab => Self::BottomFab,
            Self::BottomFab => Self::TopFab,
            other => *other,
        }
    }

    pub fn is_copper(&self) -> bool {
        matches!(
            self,
            Self::TopCopper
                | Self::InnerCopper1
                | Self::InnerCopper2
                | Self::InnerCopper3
                | Self::InnerCopper4
                | Self::BottomCopper
        )
    }

    pub const ALL: [PcbLayer; 17] = [
        PcbLayer::TopCopper,
        PcbLayer::InnerCopper1,
        PcbLayer::InnerCopper2,
        PcbLayer::InnerCopper3,
        PcbLayer::InnerCopper4,
        PcbLayer::BottomCopper,
        PcbLayer::TopSilkscreen,
        PcbLayer::BottomSilkscreen,
        PcbLayer::TopSoldermask,
        PcbLayer::BottomSoldermask,
        PcbLayer::TopPaste,
        PcbLayer::BottomPaste,
        PcbLayer::TopCourtyard,
        PcbLayer::BottomCourtyard,
        PcbLayer::TopFab,
        PcbLayer::BottomFab,
        PcbLayer::EdgeCuts,
    ];
}

fn default_false() -> bool {
    false
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerVisibility {
    pub top_copper: bool,
    pub inner_copper_1: bool,
    pub inner_copper_2: bool,
    pub inner_copper_3: bool,
    pub inner_copper_4: bool,
    pub bottom_copper: bool,
    pub top_silkscreen: bool,
    pub bottom_silkscreen: bool,
    pub top_soldermask: bool,
    pub bottom_soldermask: bool,
    #[serde(default = "default_false")]
    pub top_paste: bool,
    #[serde(default = "default_false")]
    pub bottom_paste: bool,
    #[serde(default = "default_false")]
    pub top_courtyard: bool,
    #[serde(default = "default_false")]
    pub bottom_courtyard: bool,
    #[serde(default = "default_false")]
    pub top_fab: bool,
    #[serde(default = "default_false")]
    pub bottom_fab: bool,
    pub edge_cuts: bool,
}

impl Default for LayerVisibility {
    fn default() -> Self {
        Self {
            top_copper: true,
            inner_copper_1: true,
            inner_copper_2: true,
            inner_copper_3: false,
            inner_copper_4: false,
            bottom_copper: true,
            top_silkscreen: true,
            bottom_silkscreen: false,
            top_soldermask: false,
            bottom_soldermask: false,
            top_paste: false,
            bottom_paste: false,
            top_courtyard: true,
            bottom_courtyard: false,
            top_fab: false,
            bottom_fab: false,
            edge_cuts: true,
        }
    }
}

impl LayerVisibility {
    pub fn is_visible(&self, layer: PcbLayer) -> bool {
        match layer {
            PcbLayer::TopCopper => self.top_copper,
            PcbLayer::InnerCopper1 => self.inner_copper_1,
            PcbLayer::InnerCopper2 => self.inner_copper_2,
            PcbLayer::InnerCopper3 => self.inner_copper_3,
            PcbLayer::InnerCopper4 => self.inner_copper_4,
            PcbLayer::BottomCopper => self.bottom_copper,
            PcbLayer::TopSilkscreen => self.top_silkscreen,
            PcbLayer::BottomSilkscreen => self.bottom_silkscreen,
            PcbLayer::TopSoldermask => self.top_soldermask,
            PcbLayer::BottomSoldermask => self.bottom_soldermask,
            PcbLayer::TopPaste => self.top_paste,
            PcbLayer::BottomPaste => self.bottom_paste,
            PcbLayer::TopCourtyard => self.top_courtyard,
            PcbLayer::BottomCourtyard => self.bottom_courtyard,
            PcbLayer::TopFab => self.top_fab,
            PcbLayer::BottomFab => self.bottom_fab,
            PcbLayer::EdgeCuts => self.edge_cuts,
        }
    }

    pub fn set_visible(&mut self, layer: PcbLayer, visible: bool) {
        match layer {
            PcbLayer::TopCopper => self.top_copper = visible,
            PcbLayer::InnerCopper1 => self.inner_copper_1 = visible,
            PcbLayer::InnerCopper2 => self.inner_copper_2 = visible,
            PcbLayer::InnerCopper3 => self.inner_copper_3 = visible,
            PcbLayer::InnerCopper4 => self.inner_copper_4 = visible,
            PcbLayer::BottomCopper => self.bottom_copper = visible,
            PcbLayer::TopSilkscreen => self.top_silkscreen = visible,
            PcbLayer::BottomSilkscreen => self.bottom_silkscreen = visible,
            PcbLayer::TopSoldermask => self.top_soldermask = visible,
            PcbLayer::BottomSoldermask => self.bottom_soldermask = visible,
            PcbLayer::TopPaste => self.top_paste = visible,
            PcbLayer::BottomPaste => self.bottom_paste = visible,
            PcbLayer::TopCourtyard => self.top_courtyard = visible,
            PcbLayer::BottomCourtyard => self.bottom_courtyard = visible,
            PcbLayer::TopFab => self.top_fab = visible,
            PcbLayer::BottomFab => self.bottom_fab = visible,
            PcbLayer::EdgeCuts => self.edge_cuts = visible,
        }
    }
}

/// Physical material classification for a stackup layer
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StackupItemKind {
    Silkscreen,
    Soldermask,
    CopperSignal,
    CopperPlane,
    DielectricPrepreg,
    DielectricCore,
}

/// A physical layer entry in the stackup cross-section
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackupLayerItem {
    pub name: String,
    pub kind: StackupItemKind,
    pub pcb_layer: Option<PcbLayer>,
    pub thickness_mm: f64,
    pub dielectric_constant: Option<f64>,
    pub material: String,
}

/// Configurable multi-layer PCB stackup definition (2, 4, 6 layers)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StackupDefinition {
    pub name: String,
    pub copper_layers: usize,
    pub total_thickness_mm: f64,
    pub layers: Vec<StackupLayerItem>,
}

impl Default for StackupDefinition {
    fn default() -> Self {
        Self::standard_4layer_fr4()
    }
}

impl StackupDefinition {
    /// Industry-standard 4-layer FR4 stackup (1.6 mm nominal thickness)
    /// L1: Signal, L2: GND Plane, L3: Power Plane, L4: Signal
    pub fn standard_4layer_fr4() -> Self {
        Self {
            name: "Standard 4-Layer FR4 (1.6mm)".into(),
            copper_layers: 4,
            total_thickness_mm: 1.60,
            layers: vec![
                StackupLayerItem {
                    name: "Top Silkscreen".into(),
                    kind: StackupItemKind::Silkscreen,
                    pcb_layer: Some(PcbLayer::TopSilkscreen),
                    thickness_mm: 0.010,
                    dielectric_constant: None,
                    material: "Liquid Photoimageable White Ink".into(),
                },
                StackupLayerItem {
                    name: "Top Soldermask".into(),
                    kind: StackupItemKind::Soldermask,
                    pcb_layer: Some(PcbLayer::TopSoldermask),
                    thickness_mm: 0.020,
                    dielectric_constant: Some(3.3),
                    material: "Liquid Photoimageable Green Mask".into(),
                },
                StackupLayerItem {
                    name: "F.Cu (Top Copper - L1)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::TopCopper),
                    thickness_mm: 0.035, // 1 oz copper
                    dielectric_constant: None,
                    material: "Copper (1 oz / 35µm)".into(),
                },
                StackupLayerItem {
                    name: "FR-4 Prepreg (2116)".into(),
                    kind: StackupItemKind::DielectricPrepreg,
                    pcb_layer: None,
                    thickness_mm: 0.200,
                    dielectric_constant: Some(4.4),
                    material: "FR-4 Prepreg Glass-Epoxy".into(),
                },
                StackupLayerItem {
                    name: "In1.Cu (GND Plane - L2)".into(),
                    kind: StackupItemKind::CopperPlane,
                    pcb_layer: Some(PcbLayer::InnerCopper1),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz / 35µm)".into(),
                },
                StackupLayerItem {
                    name: "FR-4 Core".into(),
                    kind: StackupItemKind::DielectricCore,
                    pcb_layer: None,
                    thickness_mm: 1.060,
                    dielectric_constant: Some(4.5),
                    material: "FR-4 Core Substrate".into(),
                },
                StackupLayerItem {
                    name: "In2.Cu (PWR Plane - L3)".into(),
                    kind: StackupItemKind::CopperPlane,
                    pcb_layer: Some(PcbLayer::InnerCopper2),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz / 35µm)".into(),
                },
                StackupLayerItem {
                    name: "FR-4 Prepreg (2116)".into(),
                    kind: StackupItemKind::DielectricPrepreg,
                    pcb_layer: None,
                    thickness_mm: 0.200,
                    dielectric_constant: Some(4.4),
                    material: "FR-4 Prepreg Glass-Epoxy".into(),
                },
                StackupLayerItem {
                    name: "B.Cu (Bottom Copper - L4)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::BottomCopper),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz / 35µm)".into(),
                },
                StackupLayerItem {
                    name: "Bottom Soldermask".into(),
                    kind: StackupItemKind::Soldermask,
                    pcb_layer: Some(PcbLayer::BottomSoldermask),
                    thickness_mm: 0.020,
                    dielectric_constant: Some(3.3),
                    material: "Liquid Photoimageable Green Mask".into(),
                },
                StackupLayerItem {
                    name: "Bottom Silkscreen".into(),
                    kind: StackupItemKind::Silkscreen,
                    pcb_layer: Some(PcbLayer::BottomSilkscreen),
                    thickness_mm: 0.010,
                    dielectric_constant: None,
                    material: "Liquid Photoimageable White Ink".into(),
                },
            ],
        }
    }

    /// Standard 2-layer FR4 stackup (1.6 mm nominal thickness)
    pub fn standard_2layer_fr4() -> Self {
        Self {
            name: "Standard 2-Layer FR4 (1.6mm)".into(),
            copper_layers: 2,
            total_thickness_mm: 1.60,
            layers: vec![
                StackupLayerItem {
                    name: "Top Silkscreen".into(),
                    kind: StackupItemKind::Silkscreen,
                    pcb_layer: Some(PcbLayer::TopSilkscreen),
                    thickness_mm: 0.010,
                    dielectric_constant: None,
                    material: "White Ink".into(),
                },
                StackupLayerItem {
                    name: "Top Soldermask".into(),
                    kind: StackupItemKind::Soldermask,
                    pcb_layer: Some(PcbLayer::TopSoldermask),
                    thickness_mm: 0.020,
                    dielectric_constant: Some(3.3),
                    material: "Green Mask".into(),
                },
                StackupLayerItem {
                    name: "F.Cu (Top Copper - L1)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::TopCopper),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "FR-4 Core".into(),
                    kind: StackupItemKind::DielectricCore,
                    pcb_layer: None,
                    thickness_mm: 1.530,
                    dielectric_constant: Some(4.5),
                    material: "FR-4 Core Substrate".into(),
                },
                StackupLayerItem {
                    name: "B.Cu (Bottom Copper - L2)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::BottomCopper),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Bottom Soldermask".into(),
                    kind: StackupItemKind::Soldermask,
                    pcb_layer: Some(PcbLayer::BottomSoldermask),
                    thickness_mm: 0.020,
                    dielectric_constant: Some(3.3),
                    material: "Green Mask".into(),
                },
                StackupLayerItem {
                    name: "Bottom Silkscreen".into(),
                    kind: StackupItemKind::Silkscreen,
                    pcb_layer: Some(PcbLayer::BottomSilkscreen),
                    thickness_mm: 0.010,
                    dielectric_constant: None,
                    material: "White Ink".into(),
                },
            ],
        }
    }

    /// Standard 6-layer FR4 stackup (1.6 mm nominal thickness)
    pub fn standard_6layer_fr4() -> Self {
        Self {
            name: "High-Density 6-Layer FR4 (1.6mm)".into(),
            copper_layers: 6,
            total_thickness_mm: 1.60,
            layers: vec![
                StackupLayerItem {
                    name: "F.Cu (Top Signal - L1)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::TopCopper),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Prepreg".into(),
                    kind: StackupItemKind::DielectricPrepreg,
                    pcb_layer: None,
                    thickness_mm: 0.150,
                    dielectric_constant: Some(4.4),
                    material: "FR-4 Prepreg".into(),
                },
                StackupLayerItem {
                    name: "In1.Cu (GND Plane - L2)".into(),
                    kind: StackupItemKind::CopperPlane,
                    pcb_layer: Some(PcbLayer::InnerCopper1),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Core 1".into(),
                    kind: StackupItemKind::DielectricCore,
                    pcb_layer: None,
                    thickness_mm: 0.350,
                    dielectric_constant: Some(4.5),
                    material: "FR-4 Core".into(),
                },
                StackupLayerItem {
                    name: "In2.Cu (Signal Plane - L3)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::InnerCopper2),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Center Prepreg".into(),
                    kind: StackupItemKind::DielectricPrepreg,
                    pcb_layer: None,
                    thickness_mm: 0.200,
                    dielectric_constant: Some(4.4),
                    material: "FR-4 Prepreg".into(),
                },
                StackupLayerItem {
                    name: "In3.Cu (Power Plane - L4)".into(),
                    kind: StackupItemKind::CopperPlane,
                    pcb_layer: Some(PcbLayer::InnerCopper3),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Core 2".into(),
                    kind: StackupItemKind::DielectricCore,
                    pcb_layer: None,
                    thickness_mm: 0.350,
                    dielectric_constant: Some(4.5),
                    material: "FR-4 Core".into(),
                },
                StackupLayerItem {
                    name: "In4.Cu (Signal Plane - L5)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::InnerCopper4),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
                StackupLayerItem {
                    name: "Prepreg".into(),
                    kind: StackupItemKind::DielectricPrepreg,
                    pcb_layer: None,
                    thickness_mm: 0.150,
                    dielectric_constant: Some(4.4),
                    material: "FR-4 Prepreg".into(),
                },
                StackupLayerItem {
                    name: "B.Cu (Bottom Signal - L6)".into(),
                    kind: StackupItemKind::CopperSignal,
                    pcb_layer: Some(PcbLayer::BottomCopper),
                    thickness_mm: 0.035,
                    dielectric_constant: None,
                    material: "Copper (1 oz)".into(),
                },
            ],
        }
    }
}

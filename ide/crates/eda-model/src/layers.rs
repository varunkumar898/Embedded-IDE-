//! Canonical PCB layer definitions and stackup model.

use crate::units::Nm;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Layer {
    TopCopper,
    InnerCopper1,
    InnerCopper2,
    InnerCopper3,
    InnerCopper4,
    BottomCopper,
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
    UserDrawings,
}

impl Layer {
    pub const COPPER_LAYERS: [Self; 6] = [
        Self::TopCopper,
        Self::InnerCopper1,
        Self::InnerCopper2,
        Self::InnerCopper3,
        Self::InnerCopper4,
        Self::BottomCopper,
    ];

    pub fn kicad_name(self) -> &'static str {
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
            Self::UserDrawings => "Dwgs.User",
        }
    }

    pub fn from_kicad_name(name: &str) -> Option<Self> {
        match name {
            "F.Cu" => Some(Self::TopCopper),
            "In1.Cu" => Some(Self::InnerCopper1),
            "In2.Cu" => Some(Self::InnerCopper2),
            "In3.Cu" => Some(Self::InnerCopper3),
            "In4.Cu" => Some(Self::InnerCopper4),
            "B.Cu" => Some(Self::BottomCopper),
            "F.SilkS" | "F.Silkscreen" => Some(Self::TopSilkscreen),
            "B.SilkS" | "B.Silkscreen" => Some(Self::BottomSilkscreen),
            "F.Mask" => Some(Self::TopSoldermask),
            "B.Mask" => Some(Self::BottomSoldermask),
            "F.Paste" => Some(Self::TopPaste),
            "B.Paste" => Some(Self::BottomPaste),
            "F.CrtYd" | "F.Courtyard" => Some(Self::TopCourtyard),
            "B.CrtYd" | "B.Courtyard" => Some(Self::BottomCourtyard),
            "F.Fab" => Some(Self::TopFab),
            "B.Fab" => Some(Self::BottomFab),
            "Edge.Cuts" => Some(Self::EdgeCuts),
            "Dwgs.User" => Some(Self::UserDrawings),
            _ => None,
        }
    }

    /// Position in the copper stack, or `None` for non-copper layers.
    pub fn copper_rank(self) -> Option<u8> {
        match self {
            Self::TopCopper => Some(0),
            Self::InnerCopper1 => Some(1),
            Self::InnerCopper2 => Some(2),
            Self::InnerCopper3 => Some(3),
            Self::InnerCopper4 => Some(4),
            Self::BottomCopper => Some(5),
            _ => None,
        }
    }

    pub fn is_copper(self) -> bool {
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

    pub fn flip_side(self) -> Self {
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
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackupLayerKind {
    Copper,
    Dielectric,
    Soldermask,
    Silkscreen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackupLayer {
    pub name: String,
    pub kind: StackupLayerKind,
    pub thickness_nm: Nm,
    pub material: String,
    /// Relative permittivity * 1000 (e.g., 4500 for FR-4 4.5).
    pub epsilon_r_milli: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stackup {
    pub copper_layer_count: u8,
    pub board_thickness_nm: Nm,
    pub layers: Vec<StackupLayer>,
}

impl Default for Stackup {
    fn default() -> Self {
        Self::two_layer_fr4()
    }
}

impl Stackup {
    /// Copper layers that physically exist in this stackup, ordered top-to-bottom.
    pub fn copper_layers(&self) -> Vec<Layer> {
        let mut layers: Vec<Layer> = self
            .layers
            .iter()
            .filter(|l| l.kind == StackupLayerKind::Copper)
            .filter_map(|l| Layer::from_kicad_name(&l.name))
            .filter(|l| l.is_copper())
            .collect();
        layers.sort_by_key(|l| l.copper_rank().unwrap_or(u8::MAX));
        layers.dedup();
        if !layers.is_empty() {
            return layers;
        }
        match self.copper_layer_count {
            1 => vec![Layer::TopCopper],
            0 | 2 => vec![Layer::TopCopper, Layer::BottomCopper],
            3 | 4 => vec![
                Layer::TopCopper,
                Layer::InnerCopper1,
                Layer::InnerCopper2,
                Layer::BottomCopper,
            ],
            _ => Layer::COPPER_LAYERS.to_vec(),
        }
    }

    pub fn two_layer_fr4() -> Self {
        Self {
            copper_layer_count: 2,
            board_thickness_nm: Nm::from_mm(1.6),
            layers: vec![
                StackupLayer {
                    name: "F.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(35),
                    material: "Copper (1 oz)".into(),
                    epsilon_r_milli: None,
                },
                StackupLayer {
                    name: "Core".into(),
                    kind: StackupLayerKind::Dielectric,
                    thickness_nm: Nm::from_mm(1.53),
                    material: "FR-4".into(),
                    epsilon_r_milli: Some(4500),
                },
                StackupLayer {
                    name: "B.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(35),
                    material: "Copper (1 oz)".into(),
                    epsilon_r_milli: None,
                },
            ],
        }
    }

    pub fn four_layer_fr4() -> Self {
        Self {
            copper_layer_count: 4,
            board_thickness_nm: Nm::from_mm(1.6),
            layers: vec![
                StackupLayer {
                    name: "F.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(35),
                    material: "Copper (1 oz)".into(),
                    epsilon_r_milli: None,
                },
                StackupLayer {
                    name: "Prepreg 1".into(),
                    kind: StackupLayerKind::Dielectric,
                    thickness_nm: Nm::from_um(200),
                    material: "FR-4 Prepreg".into(),
                    epsilon_r_milli: Some(4300),
                },
                StackupLayer {
                    name: "In1.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(18),
                    material: "Copper (0.5 oz)".into(),
                    epsilon_r_milli: None,
                },
                StackupLayer {
                    name: "Core".into(),
                    kind: StackupLayerKind::Dielectric,
                    thickness_nm: Nm::from_um(1060),
                    material: "FR-4 Core".into(),
                    epsilon_r_milli: Some(4500),
                },
                StackupLayer {
                    name: "In2.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(18),
                    material: "Copper (0.5 oz)".into(),
                    epsilon_r_milli: None,
                },
                StackupLayer {
                    name: "Prepreg 2".into(),
                    kind: StackupLayerKind::Dielectric,
                    thickness_nm: Nm::from_um(200),
                    material: "FR-4 Prepreg".into(),
                    epsilon_r_milli: Some(4300),
                },
                StackupLayer {
                    name: "B.Cu".into(),
                    kind: StackupLayerKind::Copper,
                    thickness_nm: Nm::from_um(35),
                    material: "Copper (1 oz)".into(),
                    epsilon_r_milli: None,
                },
            ],
        }
    }
}

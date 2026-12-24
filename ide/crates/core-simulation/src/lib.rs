//! `core-simulation`: Professional-grade SPICE circuit simulation engine for Embedded Studio.
//!
//! Provides schematic netlist generation, ngspice toolchain discovery, batch simulation
//! orchestration, tabular/waveform parsing, and textbook known-answer numerical validation.

#![allow(clippy::doc_lazy_continuation)]

pub mod components;
pub mod electrical_rules;
pub mod engine;
pub mod erc;
pub mod layout;
pub mod montecarlo;
pub mod plugin;
pub mod rawfile;
pub mod renode;
pub mod sanitiser;
pub mod schematic;
pub mod units;
pub mod validation;

pub use components::{
    BjtPolarity, ComponentKind, ComponentProps, DiodeModel, McuConfig, McuConfigTab, MotorParams,
    VoltageSourceWaveform,
};
pub use electrical_rules::{
    rule_title, run_electrical_rules, run_electrical_rules_default, run_project_electrical_rules,
    run_project_electrical_rules_default, ElectricalFinding, ElectricalRulesReport, FindingTarget,
    ERC_RULE_IDS,
};
pub use engine::{
    AcSweepResult, DcOperatingPointResult, NgspiceEngine, NgspiceStatus, SimulationOutput,
    TransientResult, WaveformTrace,
};
pub use layout::{
    BoundingBox, LabelAlignment, McuSymbolLayout, PinLabelLayout, PlacedLabel, SymbolLayoutEngine,
};
pub use schematic::{
    AnalysisCommand, HierarchicalPort, MultiSheetSchematic, NetLabel, PinAddress, PortDirection,
    SchematicComponent, SchematicDocument, SchematicPin, SchematicSheet, SchematicWire,
    DEFAULT_SHEET_ID,
};
pub use units::{format_spice_unit, parse_spice_unit};
pub use validation::{CircuitValidator, ValidationCaseResult};

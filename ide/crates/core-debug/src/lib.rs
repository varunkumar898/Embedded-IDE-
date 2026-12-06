//! `core-debug`: Debug session lifecycle, probe backends, breakpoints, Fault Analyzer, SVD peripheral views, multi-core, and RTOS awareness.

pub mod debug_config;
pub mod fault_analyzer;
pub mod multicore;
pub mod probe_rs_transport;
pub mod rtos;
pub mod stlink;
#[cfg(target_os = "windows")]
pub mod stlink_transport;
pub mod svd_view;
pub mod transport;

pub use debug_config::{DebugConfiguration, DebugInterface, ResetType};
pub use fault_analyzer::{FaultAnalyzer, FaultDiagnosis, StackedFrame};
pub use multicore::{CoreDescriptor, MultiCoreManager};
pub use probe_rs_transport::ProbeRsTransport;
pub use rtos::{RtosInspector, RtosKind, RtosTask, TaskState};
pub use stlink::{ProbeTransport, StLinkProtocol, StLinkVersion};
pub use svd_view::{LiveExpression, SvdField, SvdPeripheral, SvdRegister, SvdTreeGenerator};
pub use transport::{
    DebugAttachRequest, DebugSession, DebugTransport, DebugTransportPlan, DebugTransportPreference,
    RegisterSnapshot, TransportEnvironment, TransportKind,
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DebugError {
    #[error("Probe connection failed: {0}")]
    Connection(String),
    #[error("Target is not halted")]
    NotHalted,
    #[error("Target memory read failed at 0x{0:08X}")]
    MemoryRead(u32),
    #[error("Target memory write failed at 0x{0:08X}")]
    MemoryWrite(u32),
    #[error("Register read error: {0}")]
    Register(String),
    #[error("No debug probe available: {0}")]
    NoProbe(String),
    #[error("Chip '{chip}' is not supported by any available debug transport")]
    UnsupportedChip { chip: String },
    #[error("{transport} is unavailable: {install_hint}")]
    TransportUnavailable {
        transport: String,
        install_hint: String,
    },
    #[error("Transport does not support {0}")]
    Unsupported(String),
    #[error("Target error: {0}")]
    Target(String),
    #[error("Debug protocol error: {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetExecutionState {
    Disconnected,
    Connected,
    Running,
    Halted { pc: u32, reason: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoreRegister {
    pub name: String,
    pub value: u32,
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Breakpoint {
    pub id: u32,
    pub address: u32,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub enabled: bool,
    pub hit_count: u64,
}

//! Workbench Docking System (egui_dock integration)
//!
//! Provides multi-perspective dock states:
//! - Develop: Project Explorer, Monaco Editor, Outline, Problems, Console, Build Analyzer, Stack Analyzer, Serial
//! - Debug: Call Stack, Breakpoints, Editor, Disassembly, Variables, Live Expressions, Registers, SFRs, Fault Analyzer
//! - Device Config: Pinout, Clock Tree, Peripherals, Code Gen
//! - Monitor: Multi-port Serial, Plotter, Hex Viewer, Driver Helper
//! - Reverse Engineering: Ghidra Decompiler, Vector Table, Discovered Functions, FLIRT, Entropy, Strings

use egui::WidgetText;
use egui_dock::{DockState, NodeIndex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkbenchTab {
    // Develop
    ProjectExplorer,
    Editor,
    Outline,
    Problems,
    Console,
    BuildAnalyzer,
    StackAnalyzer,
    SerialTerminal,

    // Debug
    DebugCallStack,
    Variables,
    Breakpoints,
    LiveExpressions,
    Registers,
    SfrPeripherals,
    Disassembly,
    MemoryBrowser,
    SwvTrace,
    FaultAnalyzer,
    RtosTasks,

    // Device Config
    PinoutConfig,
    ClockTree,
    PeripheralsConfig,
    CodeGeneration,

    // Reverse Engineering
    ReDecompiler,
    ReVectorTable,
    ReFunctions,
    ReFlirtSignatures,
    ReEntropy,
    ReStrings,

    // Monitor
    MonitorPlotter,
    MonitorHex,
    DriverHelper,
}

impl WorkbenchTab {
    pub fn title(&self) -> WidgetText {
        match self {
            Self::ProjectExplorer => "📁 Project Explorer".into(),
            Self::Editor => "📝 Editor".into(),
            Self::Outline => "📑 Outline".into(),
            Self::Problems => "⚠️ Problems".into(),
            Self::Console => "💻 Console".into(),
            Self::BuildAnalyzer => "📊 Build Analyzer".into(),
            Self::StackAnalyzer => "📈 Stack Analyzer".into(),
            Self::SerialTerminal => "📟 Serial Terminal".into(),

            Self::DebugCallStack => "🧵 Debug (Threads)".into(),
            Self::Variables => "🔍 Variables".into(),
            Self::Breakpoints => "🔴 Breakpoints".into(),
            Self::LiveExpressions => "⚡ Live Expressions".into(),
            Self::Registers => "📋 Registers".into(),
            Self::SfrPeripherals => "⚙ SFRs (Peripherals)".into(),
            Self::Disassembly => "🔬 Disassembly".into(),
            Self::MemoryBrowser => "🧠 Memory Browser".into(),
            Self::SwvTrace => "📡 SWV Trace".into(),
            Self::FaultAnalyzer => "🚨 Fault Analyzer".into(),
            Self::RtosTasks => "⏱ RTOS Tasks".into(),

            Self::PinoutConfig => "📌 Pinout & Config".into(),
            Self::ClockTree => "⏱ Clock Tree".into(),
            Self::PeripheralsConfig => "🔌 Peripherals".into(),
            Self::CodeGeneration => "✨ Generated Code".into(),

            Self::ReDecompiler => "🧪 Ghidra Decompiler".into(),
            Self::ReVectorTable => "⚡ Vector Table & Base".into(),
            Self::ReFunctions => "🔬 Discovered Functions".into(),
            Self::ReFlirtSignatures => "🏷 FLIRT Signatures".into(),
            Self::ReEntropy => "📊 Shannon Entropy".into(),
            Self::ReStrings => "🔤 Strings".into(),

            Self::MonitorPlotter => "📈 Telemetry Plotter".into(),
            Self::MonitorHex => "🔢 Hex Stream".into(),
            Self::DriverHelper => "🔌 Driver Helper".into(),
        }
    }
}

pub struct WorkbenchDockStates;

impl WorkbenchDockStates {
    /// Develop Perspective Layout
    pub fn develop() -> DockState<WorkbenchTab> {
        let mut state = DockState::new(vec![WorkbenchTab::Editor]);

        let [center, _bottom] = state.main_surface_mut().split_below(
            NodeIndex::root(),
            0.70,
            vec![
                WorkbenchTab::Problems,
                WorkbenchTab::Console,
                WorkbenchTab::BuildAnalyzer,
                WorkbenchTab::StackAnalyzer,
                WorkbenchTab::SerialTerminal,
            ],
        );

        let [_left, center] =
            state
                .main_surface_mut()
                .split_left(center, 0.20, vec![WorkbenchTab::ProjectExplorer]);

        let [_center, _right] =
            state
                .main_surface_mut()
                .split_right(center, 0.78, vec![WorkbenchTab::Outline]);

        state
    }

    /// Debug Perspective Layout
    pub fn debug() -> DockState<WorkbenchTab> {
        let mut state = DockState::new(vec![WorkbenchTab::Editor, WorkbenchTab::Disassembly]);

        let [center, _bottom] = state.main_surface_mut().split_below(
            NodeIndex::root(),
            0.68,
            vec![
                WorkbenchTab::Console,
                WorkbenchTab::MemoryBrowser,
                WorkbenchTab::SwvTrace,
                WorkbenchTab::RtosTasks,
            ],
        );

        let [_left, center] = state.main_surface_mut().split_left(
            center,
            0.22,
            vec![
                WorkbenchTab::MemoryBrowser,
                WorkbenchTab::DebugCallStack,
                WorkbenchTab::Breakpoints,
            ],
        );

        let [_center, _right] = state.main_surface_mut().split_right(
            center,
            0.72,
            vec![
                WorkbenchTab::Variables,
                WorkbenchTab::LiveExpressions,
                WorkbenchTab::Registers,
                WorkbenchTab::SfrPeripherals,
                WorkbenchTab::FaultAnalyzer,
            ],
        );

        state
    }

    /// Device Config Perspective Layout
    pub fn device_config() -> DockState<WorkbenchTab> {
        let mut state = DockState::new(vec![WorkbenchTab::PinoutConfig, WorkbenchTab::ClockTree]);

        let [center, _bottom] = state.main_surface_mut().split_below(
            NodeIndex::root(),
            0.75,
            vec![WorkbenchTab::CodeGeneration],
        );

        let [_left, _center] = state.main_surface_mut().split_left(
            center,
            0.25,
            vec![WorkbenchTab::PeripheralsConfig],
        );

        state
    }

    /// Monitor Perspective Layout
    pub fn monitor() -> DockState<WorkbenchTab> {
        let mut state = DockState::new(vec![
            WorkbenchTab::SerialTerminal,
            WorkbenchTab::MonitorPlotter,
            WorkbenchTab::MonitorHex,
        ]);

        let [_left, _center] = state.main_surface_mut().split_left(
            NodeIndex::root(),
            0.22,
            vec![WorkbenchTab::DriverHelper],
        );

        state
    }

    /// Reverse Engineering Perspective Layout
    pub fn reverse_engineering() -> DockState<WorkbenchTab> {
        let mut state = DockState::new(vec![WorkbenchTab::ReDecompiler, WorkbenchTab::Disassembly]);

        let [center, _bottom] = state.main_surface_mut().split_below(
            NodeIndex::root(),
            0.70,
            vec![
                WorkbenchTab::ReEntropy,
                WorkbenchTab::MemoryBrowser,
                WorkbenchTab::ReStrings,
            ],
        );

        let [_left, center] = state.main_surface_mut().split_left(
            center,
            0.22,
            vec![WorkbenchTab::ReFunctions, WorkbenchTab::ReVectorTable],
        );

        let [_center, _right] = state.main_surface_mut().split_right(
            center,
            0.75,
            vec![WorkbenchTab::ReFlirtSignatures],
        );

        state
    }
}

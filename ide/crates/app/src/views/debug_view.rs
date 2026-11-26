use crate::theme::{MatteBlackTheme, ObsidianTokens};
use core_debug::{
    Breakpoint, CoreDescriptor, CoreRegister, FaultDiagnosis, LiveExpression, RtosKind, RtosTask,
    SvdPeripheral, TargetExecutionState, TaskState,
};
use egui::Ui;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugSubTab {
    RegistersAndMemory,
    SvdPeripherals,
    LiveExpressions,
    FaultAnalyzer,
    RtosTasks,
}

#[derive(Debug, Clone)]
pub enum DebugAction {
    Resume,
    Halt,
    Step,
    Reset,
    OpenConfigDialog,
    AddLiveExpression(String),
    SimulateFault,
    SelectCore(usize),
    SwitchRtosKind(RtosKind),
}

pub struct DebugViewState<'a> {
    pub active_tab: &'a mut DebugSubTab,
    pub execution_state: TargetExecutionState,
    pub registers: &'a HashMap<String, CoreRegister>,
    pub breakpoints: &'a [Breakpoint],
    pub peripherals: &'a [SvdPeripheral],
    pub live_expressions: &'a [LiveExpression],
    pub new_expression_input: &'a mut String,
    pub fault_diagnosis: &'a Option<FaultDiagnosis>,
    pub available_cores: &'a [CoreDescriptor],
    pub active_core_id: &'a mut usize,
    pub rtos_tasks: &'a [RtosTask],
    pub rtos_kind: &'a mut RtosKind,
}

pub struct DebugView;

impl DebugView {
    pub fn render(ui: &mut Ui, state: &mut DebugViewState<'_>) -> Option<DebugAction> {
        let mut triggered_action = None;

        ui.vertical(|ui| {
            // Control Toolbar
            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "HARDWARE DEBUGGER");
                ui.add_space(ObsidianTokens::SPACE_8);

                let _is_running = matches!(state.execution_state, TargetExecutionState::Running);
                let (status_str, is_pos) = match state.execution_state {
                    TargetExecutionState::Disconnected => ("DISCONNECTED", false),
                    TargetExecutionState::Connected => ("CONNECTED", true),
                    TargetExecutionState::Running => ("RUNNING", true),
                    TargetExecutionState::Halted { .. } => ("HALTED", false),
                };

                crate::glass::GlassPrimitives::pulsing_status_dot(ui, is_pos, status_str);

                if let TargetExecutionState::Halted { pc, reason } = &state.execution_state {
                    ui.colored_label(
                        ObsidianTokens::TEXT_3,
                        format!("@ 0x{:08X} ({})", pc, reason),
                    );
                }

                ui.add_space(ObsidianTokens::SPACE_12);

                match state.execution_state {
                    TargetExecutionState::Running => {
                        if crate::glass::GlassPrimitives::glass_button(ui, "⏸ Halt").clicked() {
                            triggered_action = Some(DebugAction::Halt);
                        }
                    }
                    TargetExecutionState::Halted { .. } => {
                        if crate::glass::GlassPrimitives::glass_button(ui, "▶ Resume (F8)")
                            .clicked()
                        {
                            triggered_action = Some(DebugAction::Resume);
                        }
                        if crate::glass::GlassPrimitives::glass_button(ui, "↷ Step (F5)").clicked()
                        {
                            triggered_action = Some(DebugAction::Step);
                        }
                    }
                    _ => {}
                }

                if crate::glass::GlassPrimitives::glass_button(ui, "🔄 Reset").clicked() {
                    triggered_action = Some(DebugAction::Reset);
                }

                if crate::glass::GlassPrimitives::glass_button(ui, "⚙ Configurations...").clicked()
                {
                    triggered_action = Some(DebugAction::OpenConfigDialog);
                }

                // Multi-Core CPU Selector
                if state.available_cores.len() > 1 {
                    ui.add_space(ObsidianTokens::SPACE_12);
                    ui.colored_label(ObsidianTokens::TEXT_3, "Core:");
                    for core in state.available_cores {
                        let is_active = *state.active_core_id == core.core_id;
                        if crate::glass::GlassPrimitives::glass_pill(ui, &core.name, is_active)
                            .clicked()
                        {
                            *state.active_core_id = core.core_id;
                            triggered_action = Some(DebugAction::SelectCore(core.core_id));
                        }
                    }
                }
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Sub-Tab Navigation Bar with Glass Pills
            ui.horizontal(|ui| {
                let tabs = [
                    (DebugSubTab::RegistersAndMemory, "💻 Core Registers & RAM"),
                    (DebugSubTab::SvdPeripherals, "📑 SVD SFR Tree"),
                    (DebugSubTab::LiveExpressions, "📈 Live Expressions"),
                    (DebugSubTab::FaultAnalyzer, "🚨 Fault Analyzer (CFSR)"),
                    (DebugSubTab::RtosTasks, "🧵 RTOS Tasks & Stacks"),
                ];

                for (tab, label) in tabs {
                    let is_active = *state.active_tab == tab;
                    if crate::glass::GlassPrimitives::glass_pill(ui, label, is_active).clicked() {
                        *state.active_tab = tab;
                    }
                }
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Sub-Tab Body
            match *state.active_tab {
                DebugSubTab::RegistersAndMemory => {
                    Self::render_registers_and_memory(ui, state.registers, state.breakpoints);
                }
                DebugSubTab::SvdPeripherals => {
                    Self::render_svd_peripherals(ui, state.peripherals);
                }
                DebugSubTab::LiveExpressions => {
                    if let Some(act) = Self::render_live_expressions(
                        ui,
                        state.live_expressions,
                        state.new_expression_input,
                    ) {
                        triggered_action = Some(act);
                    }
                }
                DebugSubTab::FaultAnalyzer => {
                    if let Some(act) = Self::render_fault_analyzer(ui, state.fault_diagnosis) {
                        triggered_action = Some(act);
                    }
                }
                DebugSubTab::RtosTasks => {
                    if let Some(act) =
                        Self::render_rtos_tasks(ui, state.rtos_tasks, state.rtos_kind)
                    {
                        triggered_action = Some(act);
                    }
                }
            }
        });

        triggered_action
    }

    fn render_registers_and_memory(
        ui: &mut Ui,
        registers: &HashMap<String, CoreRegister>,
        breakpoints: &[Breakpoint],
    ) {
        ui.columns(2, |columns| {
            // Column 1: Core CPU Registers
            columns[0].vertical(|ui| {
                ui.strong("Core CPU Registers");
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(340.0)
                    .show(ui, |ui| {
                        egui::Grid::new("registers_grid")
                            .striped(true)
                            .min_col_width(70.0)
                            .show(ui, |ui| {
                                ui.strong("Reg");
                                ui.strong("Hex Value");
                                ui.strong("Decimal");
                                ui.end_row();

                                let mut sorted_keys: Vec<&String> = registers.keys().collect();
                                sorted_keys.sort();

                                for key in sorted_keys {
                                    if let Some(reg) = registers.get(key) {
                                        ui.label(&reg.name);
                                        let val_color = if reg.changed {
                                            MatteBlackTheme::WARN_TEXT
                                        } else {
                                            MatteBlackTheme::TEXT_1
                                        };
                                        ui.colored_label(val_color, format!("0x{:08X}", reg.value));
                                        ui.label(format!("{}", reg.value));
                                        ui.end_row();
                                    }
                                }
                            });
                    });
            });

            // Column 2: Breakpoints & Memory Inspection
            columns[1].vertical(|ui| {
                ui.strong("Active Breakpoints");
                ui.separator();

                if breakpoints.is_empty() {
                    ui.label("No breakpoints set. Click on editor line gutter to toggle.");
                } else {
                    for bp in breakpoints {
                        ui.horizontal(|ui| {
                            ui.label(format!("#{}", bp.id));
                            ui.colored_label(
                                MatteBlackTheme::ACCENT_TEXT,
                                format!("0x{:08X}", bp.address),
                            );
                            if let Some(file) = &bp.file {
                                ui.label(format!("{}:{}", file, bp.line.unwrap_or(1)));
                            }
                            ui.label(format!("Hits: {}", bp.hit_count));
                        });
                    }
                }

                ui.add_space(10.0);
                ui.strong("Memory Inspection (RAM 0x20000000)");
                ui.separator();

                egui::Grid::new("memory_grid").striped(true).show(ui, |ui| {
                    ui.strong("Address");
                    ui.strong("+0 +1 +2 +3  +4 +5 +6 +7");
                    ui.strong("ASCII");
                    ui.end_row();

                    let base = 0x20000000u32;
                    for row in 0..6 {
                        let addr = base + (row * 8);
                        ui.label(format!("0x{:08X}:", addr));
                        ui.monospace("00 10 01 20  45 01 00 08");
                        ui.monospace("... ..E.");
                        ui.end_row();
                    }
                });
            });
        });
    }

    fn render_svd_peripherals(ui: &mut Ui, peripherals: &[SvdPeripheral]) {
        ui.strong("Special Function Registers (SFR) from SVD");
        ui.label("Hierarchical hardware peripheral register tree with bitfield breakdown.");
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(400.0)
            .show(ui, |ui| {
                for periph in peripherals {
                    let header_label = format!(
                        "⚡ {} (Base: 0x{:08X}) - {}",
                        periph.name, periph.base_address, periph.description
                    );

                    egui::CollapsingHeader::new(header_label)
                        .default_open(true)
                        .show(ui, |ui| {
                            for reg in &periph.registers {
                                let reg_label = format!(
                                    "▸ {} (Offset: +0x{:02X}, Addr: 0x{:08X}) = 0x{:08X}",
                                    reg.name, reg.offset, reg.address, reg.value
                                );

                                egui::CollapsingHeader::new(reg_label)
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        egui::Grid::new(format!(
                                            "fields_{}_{}",
                                            periph.name, reg.name
                                        ))
                                        .striped(true)
                                        .show(ui, |ui| {
                                            ui.strong("Field");
                                            ui.strong("Bits");
                                            ui.strong("Value");
                                            ui.strong("Description");
                                            ui.end_row();

                                            for field in &reg.fields {
                                                ui.monospace(&field.name);
                                                ui.monospace(&field.bit_range);
                                                ui.colored_label(
                                                    MatteBlackTheme::ACCENT_TEXT,
                                                    format!(
                                                        "0x{:X} ({})",
                                                        field.value, field.value
                                                    ),
                                                );
                                                ui.label(&field.description);
                                                ui.end_row();
                                            }
                                        });
                                    });
                            }
                        });
                }
            });
    }

    fn render_live_expressions(
        ui: &mut Ui,
        expressions: &[LiveExpression],
        new_expr_input: &mut String,
    ) -> Option<DebugAction> {
        let mut triggered = None;

        ui.strong("Live Expressions (Non-Intrusive Polling)");
        ui.label("Monitor global variables, sensor buffers, and peripheral status without halting the CPU.");
        ui.add_space(4.0);

        ui.horizontal(|ui| {
            ui.label("Add Expression:");
            ui.text_edit_singleline(new_expr_input);
            if ui.button("➕ Add to Watch").clicked() && !new_expr_input.trim().is_empty() {
                triggered = Some(DebugAction::AddLiveExpression(
                    new_expr_input.trim().to_string(),
                ));
                new_expr_input.clear();
            }
        });

        ui.separator();

        egui::ScrollArea::vertical()
            .max_height(340.0)
            .show(ui, |ui| {
                egui::Grid::new("live_expressions_grid")
                    .striped(true)
                    .min_col_width(100.0)
                    .show(ui, |ui| {
                        ui.strong("Expression");
                        ui.strong("Value");
                        ui.strong("Type");
                        ui.strong("RAM Address");
                        ui.end_row();

                        for expr in expressions {
                            ui.monospace(&expr.expression);
                            let col = if expr.changed {
                                MatteBlackTheme::WARN_TEXT
                            } else {
                                MatteBlackTheme::OK_TEXT
                            };
                            ui.colored_label(col, &expr.value);
                            ui.label(&expr.type_name);
                            if let Some(addr) = expr.address {
                                ui.colored_label(
                                    MatteBlackTheme::ACCENT_TEXT,
                                    format!("0x{:08X}", addr),
                                );
                            } else {
                                ui.label("-");
                            }
                            ui.end_row();
                        }
                    });
            });

        triggered
    }

    fn render_fault_analyzer(
        ui: &mut Ui,
        diagnosis: &Option<FaultDiagnosis>,
    ) -> Option<DebugAction> {
        let mut triggered = None;

        ui.horizontal(|ui| {
            ui.strong("ARM Cortex-M Fault Analyzer");
            ui.label("(CFSR, HFSR, MMFAR, BFAR Automated Decoder)");
            ui.separator();

            if ui.button("🧪 Simulate HardFault").clicked() {
                triggered = Some(DebugAction::SimulateFault);
            }
        });

        ui.separator();

        if let Some(diag) = diagnosis {
            ui.horizontal(|ui| {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    format!("🚨 FAULT DETECTED: {}", diag.fault_type),
                );
            });

            ui.group(|ui| {
                ui.strong("Primary Diagnosis Summary:");
                ui.colored_label(MatteBlackTheme::WARN_TEXT, &diag.cause_summary);

                ui.horizontal(|ui| {
                    ui.label("Faulting Instruction PC:");
                    ui.colored_label(
                        MatteBlackTheme::ACCENT_TEXT,
                        format!("0x{:08X}", diag.faulting_instruction_pc),
                    );

                    if let Some(acc) = diag.accessed_fault_address {
                        ui.label("Accessed Memory Address:");
                        ui.colored_label(MatteBlackTheme::ERR_TEXT, format!("0x{:08X}", acc));
                    }
                });
            });

            ui.add_space(6.0);
            ui.strong("Decoded Fault Register Flags:");
            for detail in &diag.details {
                ui.label(format!("• {}", detail));
            }

            if let Some(frame) = &diag.stacked_frame {
                ui.add_space(8.0);
                ui.strong("Stacked Exception Context (Unrolled from MSP):");
                egui::Grid::new("stacked_frame_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        ui.label(format!("R0:  0x{:08X}", frame.r0));
                        ui.label(format!("R1:  0x{:08X}", frame.r1));
                        ui.label(format!("R2:  0x{:08X}", frame.r2));
                        ui.label(format!("R3:  0x{:08X}", frame.r3));
                        ui.end_row();

                        ui.label(format!("R12: 0x{:08X}", frame.r12));
                        ui.label(format!("LR:  0x{:08X}", frame.lr));
                        ui.label(format!("PC:  0x{:08X}", frame.pc));
                        ui.label(format!("xPSR: 0x{:08X}", frame.xpsr));
                        ui.end_row();
                    });
            }
        } else {
            ui.label("No faults detected on target MCU. The CPU core is operating normally.");
        }

        triggered
    }

    fn render_rtos_tasks(
        ui: &mut Ui,
        tasks: &[RtosTask],
        rtos_kind: &mut RtosKind,
    ) -> Option<DebugAction> {
        let mut triggered = None;

        ui.horizontal(|ui| {
            ui.strong("RTOS Task Awareness & Stack Sentry");
            ui.separator();
            ui.label("Active RTOS:");
            if ui
                .selectable_value(rtos_kind, RtosKind::FreeRtos, "FreeRTOS")
                .clicked()
            {
                triggered = Some(DebugAction::SwitchRtosKind(RtosKind::FreeRtos));
            }
            if ui
                .selectable_value(rtos_kind, RtosKind::Embassy, "Embassy (Rust Async)")
                .clicked()
            {
                triggered = Some(DebugAction::SwitchRtosKind(RtosKind::Embassy));
            }
        });

        ui.label(format!(
            "Real-time thread state, priority scheduling, and stack high-watermark inspection ({})",
            rtos_kind.description()
        ));
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(380.0)
            .show(ui, |ui| {
                egui::Grid::new("rtos_tasks_grid")
                    .striped(true)
                    .min_col_width(70.0)
                    .show(ui, |ui| {
                        ui.strong("ID");
                        ui.strong("Task Name");
                        ui.strong("Prio");
                        ui.strong("State");
                        ui.strong("Stack Base");
                        ui.strong("Watermark");
                        ui.strong("Stack Usage");
                        ui.strong("CPU %");
                        ui.end_row();

                        for task in tasks {
                            ui.label(format!("#{}", task.id));
                            ui.colored_label(MatteBlackTheme::ACCENT_TEXT, &task.name);
                            ui.label(format!("{}", task.priority));

                            let (state_text, state_color) = match task.state {
                                TaskState::Running => ("RUNNING", MatteBlackTheme::OK_TEXT),
                                TaskState::Ready => ("READY", MatteBlackTheme::ACCENT_TEXT),
                                TaskState::Blocked => ("BLOCKED", MatteBlackTheme::WARN_TEXT),
                                TaskState::Suspended => ("SUSPENDED", MatteBlackTheme::TEXT_1),
                            };
                            ui.colored_label(state_color, format!("[{}]", state_text));

                            ui.monospace(format!("0x{:08X}", task.stack_base));
                            ui.label(format!("{} B left", task.stack_high_watermark));

                            // Stack usage gauge
                            let pct = task.stack_used_percentage();
                            let fraction = (pct / 100.0_f32).clamp(0.0_f32, 1.0_f32);
                            ui.add(
                                egui::ProgressBar::new(fraction)
                                    .text(format!(
                                        "{:.1}% ({} / {} B)",
                                        pct,
                                        task.stack_used_bytes(),
                                        task.stack_size_bytes
                                    ))
                                    .fill(if pct > 90.0_f32 {
                                        MatteBlackTheme::ERR
                                    } else if pct > 70.0_f32 {
                                        MatteBlackTheme::WARN
                                    } else {
                                        MatteBlackTheme::OK
                                    }),
                            );

                            ui.label(format!("{:.1}%", task.cpu_usage_pct));
                            ui.end_row();
                        }
                    });
            });

        triggered
    }
}

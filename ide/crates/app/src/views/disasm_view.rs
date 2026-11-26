use crate::glass::GlassPrimitives;
use crate::theme::{MatteBlackTheme, ObsidianTokens};
use core_disasm::{
    BuildDiffSummary, DiffKind, DisassembledInstruction, DisassemblyEngine, DisassemblyMode,
    DwarfLineTable, IsaMode,
};
use egui::Ui;

#[derive(Debug, Clone)]
pub enum DisasmAction {
    StepInstruction,
    JumpToAddress(u64),
    ToggleBreakpoint(u64),
    SelectSourceLine(u32),
}

pub struct DisassemblyViewState<'a> {
    pub mode: &'a mut DisassemblyMode,
    pub current_pc: u64,
    pub instructions: &'a [DisassembledInstruction],
    pub source_code: &'a str,
    pub selected_source_line: &'a mut Option<u32>,
    pub dwarf_table: &'a DwarfLineTable,
    pub diff_summary: &'a BuildDiffSummary,
    pub compiler_output_text: &'a str,
    pub active_breakpoints: &'a [u64],
}

pub struct DisassemblyView;

impl DisassemblyView {
    pub fn render(ui: &mut Ui, state: &mut DisassemblyViewState<'_>) -> Option<DisasmAction> {
        let mut triggered_action = None;

        ui.vertical(|ui| {
            // Top Toolbar: Mode Selection & Step Controls
            ui.horizontal(|ui| {
                ui.colored_label(ObsidianTokens::TEXT_1, "ASSEMBLY & DWARF ANALYSIS");
                ui.add_space(ObsidianTokens::SPACE_12);

                let modes = [
                    (DisassemblyMode::SideBySide, "⚖ Side-by-Side"),
                    (DisassemblyMode::LinkedElf, "⚙ Linked ELF"),
                    (DisassemblyMode::Interleaved, "🔀 Interleaved"),
                    (DisassemblyMode::CompilerOutput, "📄 ASM Output (-S)"),
                    (DisassemblyMode::BuildDiff, "🔍 Optimization Diff"),
                ];

                for (m, label) in modes {
                    let is_selected = *state.mode == m;
                    if GlassPrimitives::glass_pill(ui, label, is_selected).clicked() {
                        *state.mode = m;
                    }
                }

                ui.add_space(ObsidianTokens::SPACE_8);

                // Interactive stepping
                if GlassPrimitives::glass_button(ui, "↷ Step (F5)").clicked() {
                    triggered_action = Some(DisasmAction::StepInstruction);
                }

                let pc_text = format!("PC: 0x{:08X}", state.current_pc);
                GlassPrimitives::glass_pill(ui, &pc_text, true);
            });

            ui.add_space(ObsidianTokens::SPACE_8);

            // Render selected mode
            match *state.mode {
                DisassemblyMode::SideBySide => {
                    if let Some(act) = Self::render_side_by_side(ui, state) {
                        triggered_action = Some(act);
                    }
                }
                DisassemblyMode::LinkedElf => {
                    if let Some(act) = Self::render_linked_elf(ui, state) {
                        triggered_action = Some(act);
                    }
                }
                DisassemblyMode::Interleaved => {
                    Self::render_interleaved(ui, state);
                }
                DisassemblyMode::CompilerOutput => {
                    Self::render_compiler_output(ui, state.compiler_output_text);
                }
                DisassemblyMode::BuildDiff => {
                    Self::render_build_diff(ui, state.diff_summary);
                }
            }
        });

        triggered_action
    }

    fn render_side_by_side(
        ui: &mut Ui,
        state: &mut DisassemblyViewState<'_>,
    ) -> Option<DisasmAction> {
        let mut triggered = None;

        ui.columns(2, |columns| {
            // Column 1: Source Code Listing (src/main.c)
            columns[0].vertical(|ui| {
                ui.strong("Source Code: src/main.c (Click a line to map assembly)");
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(480.0)
                    .show(ui, |ui| {
                        egui::Grid::new("source_side_grid")
                            .striped(true)
                            .min_col_width(40.0)
                            .show(ui, |ui| {
                                for (idx, line_text) in state.source_code.lines().enumerate() {
                                    let line_no = idx as u32 + 1;
                                    let is_selected = *state.selected_source_line == Some(line_no);

                                    // Line Number Gutter
                                    let gutter_color = if is_selected {
                                        MatteBlackTheme::WARN_TEXT
                                    } else {
                                        MatteBlackTheme::TEXT_1
                                    };

                                    if ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new(format!("{:>3}", line_no))
                                                    .color(gutter_color)
                                                    .monospace(),
                                            )
                                            .sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        *state.selected_source_line = Some(line_no);
                                        triggered = Some(DisasmAction::SelectSourceLine(line_no));
                                    }

                                    // Line Content
                                    let content_color = if is_selected {
                                        MatteBlackTheme::WARN_TEXT
                                    } else {
                                        MatteBlackTheme::TEXT_1
                                    };

                                    let line_btn = ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(line_text)
                                                .color(content_color)
                                                .monospace(),
                                        )
                                        .sense(egui::Sense::click()),
                                    );

                                    if line_btn.clicked() {
                                        *state.selected_source_line = Some(line_no);
                                        triggered = Some(DisasmAction::SelectSourceLine(line_no));
                                    }

                                    ui.end_row();
                                }
                            });
                    });
            });

            // Column 2: Mapped Disassembly Listing
            columns[1].vertical(|ui| {
                ui.strong("Disassembly: ARM Cortex-M4 (Thumb-2)");
                ui.separator();

                // Determine mapped addresses for selected line
                let mapped_addrs = if let Some(line) = *state.selected_source_line {
                    state.dwarf_table.source_to_addresses("src/main.c", line)
                } else {
                    Vec::new()
                };

                egui::ScrollArea::vertical()
                    .max_height(480.0)
                    .show(ui, |ui| {
                        egui::Grid::new("mapped_asm_grid")
                            .striped(true)
                            .min_col_width(50.0)
                            .show(ui, |ui| {
                                ui.strong("PC");
                                ui.strong("Address");
                                ui.strong("Bytes");
                                ui.strong("Opcode");
                                ui.strong("Operands");
                                ui.strong("Cycles");
                                ui.end_row();

                                for inst in state.instructions {
                                    let is_pc = inst.address == state.current_pc;
                                    let is_mapped = mapped_addrs.contains(&inst.address);
                                    let has_bp = state.active_breakpoints.contains(&inst.address);

                                    let pc_indicator = if is_pc {
                                        "▶"
                                    } else if has_bp {
                                        "●"
                                    } else {
                                        " "
                                    };
                                    let pc_color = if is_pc {
                                        MatteBlackTheme::WARN_TEXT
                                    } else if has_bp {
                                        MatteBlackTheme::BREAKPOINT
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    };

                                    ui.colored_label(pc_color, pc_indicator);

                                    // Address button (click toggles breakpoint)
                                    let addr_color = if is_mapped {
                                        MatteBlackTheme::WARN_TEXT
                                    } else {
                                        MatteBlackTheme::ACCENT_TEXT
                                    };

                                    if ui
                                        .add(
                                            egui::Label::new(
                                                egui::RichText::new(format!(
                                                    "0x{:08X}",
                                                    inst.address
                                                ))
                                                .color(addr_color)
                                                .monospace(),
                                            )
                                            .sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        triggered =
                                            Some(DisasmAction::ToggleBreakpoint(inst.address));
                                    }

                                    // Machine Code Bytes
                                    let hex = inst
                                        .bytes
                                        .iter()
                                        .map(|b| format!("{:02X}", b))
                                        .collect::<Vec<_>>()
                                        .join(" ");
                                    ui.monospace(hex);

                                    // Mnemonic
                                    let text_color = if is_mapped {
                                        MatteBlackTheme::WARN_TEXT
                                    } else {
                                        MatteBlackTheme::TEXT_0
                                    };
                                    ui.colored_label(text_color, &inst.mnemonic);

                                    // Operands (clickable branch target)
                                    if let Some(target) = inst.branch_target {
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    egui::RichText::new(&inst.operands)
                                                        .color(MatteBlackTheme::SYNTAX_INSTR)
                                                        .underline(),
                                                )
                                                .sense(egui::Sense::click()),
                                            )
                                            .clicked()
                                        {
                                            triggered = Some(DisasmAction::JumpToAddress(target));
                                        }
                                    } else {
                                        ui.colored_label(text_color, &inst.operands);
                                    }

                                    // Cycles
                                    if let Some(cyc) = inst.cycle_estimate {
                                        ui.label(format!("{} cyc", cyc));
                                    } else {
                                        ui.label("-");
                                    }

                                    ui.end_row();
                                }
                            });
                    });
            });
        });

        triggered
    }

    fn render_linked_elf(
        ui: &mut Ui,
        state: &mut DisassemblyViewState<'_>,
    ) -> Option<DisasmAction> {
        let mut triggered = None;

        ui.strong("Linked Target ELF Disassembly (Direct Hardware Execution Layout)");
        ui.label("Addresses, instruction opcodes, decoded Thumb-2 mnemonics, and cycle estimates.");
        ui.add_space(4.0);

        egui::ScrollArea::both().max_height(480.0).show(ui, |ui| {
            egui::Grid::new("linked_elf_grid")
                .striped(true)
                .min_col_width(60.0)
                .show(ui, |ui| {
                    ui.strong("PC");
                    ui.strong("Address");
                    ui.strong("ISA");
                    ui.strong("Hex Bytes");
                    ui.strong("Mnemonic");
                    ui.strong("Operands");
                    ui.strong("Cycle Hint");
                    ui.end_row();

                    for inst in state.instructions {
                        let is_pc = inst.address == state.current_pc;
                        let (ind, ind_col) = if is_pc {
                            ("▶", MatteBlackTheme::WARN_TEXT)
                        } else {
                            (" ", egui::Color32::TRANSPARENT)
                        };

                        ui.colored_label(ind_col, ind);

                        if ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new(format!("0x{:08X}", inst.address))
                                        .color(MatteBlackTheme::ACCENT_TEXT)
                                        .monospace(),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .clicked()
                        {
                            triggered = Some(DisasmAction::ToggleBreakpoint(inst.address));
                        }

                        let isa_str = match inst.isa_mode {
                            IsaMode::Thumb => "Thumb",
                            IsaMode::Thumb2 => "Thumb-2",
                            IsaMode::Arm => "ARM",
                            IsaMode::RiscV32 => "RV32C",
                            IsaMode::Xtensa => "Xtensa",
                        };
                        ui.label(isa_str);

                        let hex_str = inst
                            .bytes
                            .iter()
                            .map(|b| format!("{:02X}", b))
                            .collect::<Vec<_>>()
                            .join(" ");
                        ui.monospace(hex_str);

                        ui.colored_label(MatteBlackTheme::TEXT_0, &inst.mnemonic);

                        if let Some(target) = inst.branch_target {
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(&inst.operands)
                                            .color(MatteBlackTheme::SYNTAX_INSTR)
                                            .underline(),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .clicked()
                            {
                                triggered = Some(DisasmAction::JumpToAddress(target));
                            }
                        } else {
                            ui.colored_label(MatteBlackTheme::TEXT_1, &inst.operands);
                        }

                        if let Some(cyc) = inst.cycle_estimate {
                            ui.colored_label(MatteBlackTheme::SYNTAX_REG, format!("{} cyc", cyc));
                        } else {
                            ui.label("-");
                        }

                        ui.end_row();
                    }
                });
        });

        triggered
    }

    fn render_interleaved(ui: &mut Ui, state: &DisassemblyViewState<'_>) {
        ui.strong("Mixed Interleaved View: Source Lines & Assembly Instructions");
        ui.label("Each high-level C/Rust statement is immediately followed by its compiled machine opcodes.");
        ui.add_space(4.0);

        let interleaved = DisassemblyEngine::generate_interleaved_lines(
            state.source_code,
            state.instructions,
            state.dwarf_table,
        );

        egui::ScrollArea::vertical()
            .max_height(480.0)
            .show(ui, |ui| {
                for line in interleaved {
                    // Source statement row
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            MatteBlackTheme::ACCENT_TEXT,
                            format!("{:>3} |", line.source_line_number),
                        );
                        ui.colored_label(
                            MatteBlackTheme::TEXT_0,
                            egui::RichText::new(&line.source_text).strong().monospace(),
                        );
                    });

                    // Assembly instructions emitted for this source line
                    if !line.instructions.is_empty() {
                        for inst in &line.instructions {
                            ui.horizontal(|ui| {
                                ui.label("       ");
                                ui.colored_label(
                                    MatteBlackTheme::ACCENT_TEXT,
                                    format!("0x{:08X}:", inst.address),
                                );
                                let hex = inst
                                    .bytes
                                    .iter()
                                    .map(|b| format!("{:02X}", b))
                                    .collect::<Vec<_>>()
                                    .join(" ");
                                ui.monospace(format!("{:<8}", hex));
                                ui.colored_label(MatteBlackTheme::SYNTAX_NUM, &inst.mnemonic);
                                ui.label(&inst.operands);
                                if let Some(cyc) = inst.cycle_estimate {
                                    ui.colored_label(
                                        MatteBlackTheme::SYNTAX_REG,
                                        format!("[{} cyc]", cyc),
                                    );
                                }
                            });
                        }
                    }
                    ui.add_space(2.0);
                }
            });
    }

    fn render_compiler_output(ui: &mut Ui, asm_text: &str) {
        ui.strong("Compiler Direct Assembly Output (-S / cargo-asm)");
        ui.label("Direct assembler source containing symbol directives (.global, .type), section tags, and GNU comments.");
        ui.add_space(4.0);

        egui::ScrollArea::both().max_height(480.0).show(ui, |ui| {
            ui.monospace(asm_text);
        });
    }

    fn render_build_diff(ui: &mut Ui, summary: &BuildDiffSummary) {
        ui.strong("Build Diff Comparison: Debug (-O0) vs Release (-O3)");
        ui.label("Examine how compiler optimizations eliminate stack spilling, hoist invariants, and reduce instruction cycles.");
        ui.add_space(6.0);

        // Metrics Banner
        ui.columns(4, |cols| {
            cols[0].group(|ui| {
                ui.label("Code Size Reduction:");
                ui.colored_label(
                    MatteBlackTheme::OK_TEXT,
                    format!(
                        "-{:.1}% ({} → {} B)",
                        summary.size_reduction_percent,
                        summary.debug_total_bytes,
                        summary.release_total_bytes
                    ),
                );
            });
            cols[1].group(|ui| {
                ui.label("Instruction Count:");
                ui.colored_label(
                    MatteBlackTheme::ACCENT_TEXT,
                    format!(
                        "{} → {} instrs",
                        summary.debug_instruction_count, summary.release_instruction_count
                    ),
                );
            });
            cols[2].group(|ui| {
                ui.label("Loop Execution Cost:");
                ui.colored_label(
                    MatteBlackTheme::WARN_TEXT,
                    format!(
                        "{} → {} cycles",
                        summary.debug_total_cycles, summary.release_total_cycles
                    ),
                );
            });
            cols[3].group(|ui| {
                ui.label("Leaf Function Inlining:");
                ui.colored_label(MatteBlackTheme::OK_TEXT, "Stack Frame Eliminated");
            });
        });

        ui.add_space(8.0);

        // Side-by-side Diff Table
        egui::ScrollArea::vertical()
            .max_height(400.0)
            .show(ui, |ui| {
                egui::Grid::new("build_diff_grid")
                    .striped(true)
                    .min_col_width(80.0)
                    .show(ui, |ui| {
                        ui.strong("Diff");
                        ui.strong("Debug (-O0)");
                        ui.strong("Release (-O3)");
                        ui.strong("Optimization Rationale");
                        ui.end_row();

                        for entry in &summary.entries {
                            let (badge_text, badge_color) = match entry.kind {
                                DiffKind::Removed => ("REMOVED", MatteBlackTheme::ERR_TEXT),
                                DiffKind::Added => ("ADDED", MatteBlackTheme::OK_TEXT),
                                DiffKind::Modified => ("MODIFIED", MatteBlackTheme::WARN_TEXT),
                                DiffKind::Unchanged => ("SAME", MatteBlackTheme::TEXT_1),
                            };

                            ui.colored_label(badge_color, format!("[{}]", badge_text));

                            // Debug instruction
                            if let Some(dbg) = &entry.debug_inst {
                                ui.monospace(format!("{} {}", dbg.mnemonic, dbg.operands));
                            } else {
                                ui.label("-");
                            }

                            // Release instruction
                            if let Some(rel) = &entry.release_inst {
                                ui.colored_label(
                                    MatteBlackTheme::OK_TEXT,
                                    format!("{} {}", rel.mnemonic, rel.operands),
                                );
                            } else {
                                ui.colored_label(MatteBlackTheme::ERR_TEXT, "(Eliminated)");
                            }

                            ui.label(&entry.explanation);
                            ui.end_row();
                        }
                    });
            });
    }
}

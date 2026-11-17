use core_re::{
    CortexMVectorTable, DecompiledFunction, DiscoveredFunction, EntropyProfile, ExtractedString,
    MatchedSymbol,
};
use egui::{Color32, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReSubTab {
    VectorTable,
    Decompiler,
    Functions,
    FlirtSignatures,
    EntropyMap,
    Strings,
}

pub struct ReViewState<'a> {
    pub active_tab: &'a mut ReSubTab,
    pub vectors: Option<&'a CortexMVectorTable>,
    pub entropy_profile: &'a EntropyProfile,
    pub strings: &'a [ExtractedString],
    pub functions: &'a [DiscoveredFunction],
    pub decompiled_functions: &'a [DecompiledFunction],
    pub selected_function_idx: &'a mut usize,
    pub flirt_matches: &'a [MatchedSymbol],
    pub analysis_engine: &'a str,
}

pub struct ReverseEngineeringView;

impl ReverseEngineeringView {
    pub fn render(ui: &mut Ui, state: &mut ReViewState<'_>) {
        ui.vertical(|ui| {
            // Top Workspace Header
            ui.horizontal(|ui| {
                ui.heading("🔍 Ghidra-Style Reverse-Engineering Workspace");
                ui.separator();
                ui.colored_label(
                    Color32::from_rgb(100, 200, 255),
                    format!("Engine: {}", state.analysis_engine),
                );
                ui.separator();
                let ent = state.entropy_profile.overall_entropy;
                ui.label(format!("Global Entropy: {:.2} / 8.00 bits", ent));
                if ent > 7.0 {
                    ui.colored_label(Color32::from_rgb(255, 80, 80), "[Encrypted / Packed]");
                } else {
                    ui.colored_label(Color32::from_rgb(80, 220, 100), "[Standard Code & Data]");
                }
            });

            ui.add_space(4.0);

            // Sub-Tab Navigation Bar
            ui.horizontal(|ui| {
                let tabs = [
                    (ReSubTab::Decompiler, "🧪 Ghidra Decompiler"),
                    (ReSubTab::VectorTable, "⚡ Vector Table & Base"),
                    (ReSubTab::Functions, "🔬 Discovered Functions"),
                    (ReSubTab::FlirtSignatures, "🏷 FLIRT Library Signatures"),
                    (ReSubTab::EntropyMap, "📊 Entropy Heatmap"),
                    (ReSubTab::Strings, "🔤 String Inspector"),
                ];

                for (tab, label) in tabs {
                    let is_active = *state.active_tab == tab;
                    if ui.selectable_label(is_active, label).clicked() {
                        *state.active_tab = tab;
                    }
                }
            });

            ui.separator();

            // Render Active Sub-Tab
            match *state.active_tab {
                ReSubTab::Decompiler => {
                    Self::render_decompiler(
                        ui,
                        state.decompiled_functions,
                        state.selected_function_idx,
                    );
                }
                ReSubTab::VectorTable => {
                    Self::render_vector_table(ui, state.vectors);
                }
                ReSubTab::Functions => {
                    Self::render_discovered_functions(ui, state.functions);
                }
                ReSubTab::FlirtSignatures => {
                    Self::render_flirt_signatures(ui, state.flirt_matches);
                }
                ReSubTab::EntropyMap => {
                    Self::render_entropy_heatmap(ui, state.entropy_profile);
                }
                ReSubTab::Strings => {
                    Self::render_string_inspector(ui, state.strings);
                }
            }
        });
    }

    fn render_decompiler(
        ui: &mut Ui,
        functions: &[DecompiledFunction],
        selected_idx: &mut usize,
    ) {
        ui.columns(2, |cols| {
            // Left Column: Function Symbol Tree
            cols[0].vertical(|ui| {
                ui.strong("Decompiled Functions & Symbols");
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(480.0)
                    .show(ui, |ui| {
                        for (i, func) in functions.iter().enumerate() {
                            let is_selected = *selected_idx == i;
                            let label = format!("0x{:08X} - {}", func.entry_address, func.name);

                            if ui.selectable_label(is_selected, label).clicked() {
                                *selected_idx = i;
                            }
                        }
                    });
            });

            // Right Column: Decompiled C Source Code + Xrefs
            cols[1].vertical(|ui| {
                ui.strong("Decompiled C Representation (SVD Types Applied)");
                ui.separator();

                if let Some(func) = functions.get(*selected_idx) {
                    ui.horizontal(|ui| {
                        ui.colored_label(Color32::from_rgb(100, 200, 255), &func.prototype);
                        ui.label(format!("@ Entry: 0x{:08X}", func.entry_address));
                    });

                    // Xrefs banner
                    ui.horizontal(|ui| {
                        ui.label("Callers (Xrefs To):");
                        if func.xrefs_to.is_empty() {
                            ui.label("None");
                        } else {
                            for xr in &func.xrefs_to {
                                ui.colored_label(
                                    Color32::from_rgb(150, 200, 255),
                                    format!("0x{:08X}", xr),
                                );
                            }
                        }
                        ui.separator();
                        ui.label("Callees (Xrefs From):");
                        if func.xrefs_from.is_empty() {
                            ui.label("None");
                        } else {
                            for xr in &func.xrefs_from {
                                ui.colored_label(
                                    Color32::from_rgb(100, 220, 150),
                                    format!("0x{:08X}", xr),
                                );
                            }
                        }
                    });

                    ui.separator();

                    egui::ScrollArea::both()
                        .max_height(400.0)
                        .show(ui, |ui| {
                            ui.colored_label(
                                Color32::from_rgb(220, 220, 240),
                                egui::RichText::new(&func.c_source).monospace(),
                            );
                        });
                } else {
                    ui.label("No function selected.");
                }
            });
        });
    }

    fn render_vector_table(ui: &mut Ui, vectors: Option<&CortexMVectorTable>) {
        if let Some(vt) = vectors {
            ui.horizontal(|ui| {
                ui.strong("Vector Table Header");
                ui.separator();
                ui.label("Detected Flash Base:");
                ui.colored_label(
                    Color32::from_rgb(100, 200, 255),
                    format!("0x{:08X}", vt.detected_base_address),
                );
            });
            ui.add_space(4.0);

            ui.columns(2, |cols| {
                // Column 1: Core Cortex-M Exceptions (Slots 0..15)
                cols[0].vertical(|ui| {
                    ui.strong("Core Exception Vectors");
                    ui.separator();

                    egui::Grid::new("core_vectors_grid").striped(true).show(ui, |ui| {
                        ui.strong("Slot");
                        ui.strong("Exception Name");
                        ui.strong("Handler Address");
                        ui.end_row();

                        let rows = [
                            ("0", "Initial SP", vt.initial_sp, Color32::from_rgb(200, 200, 220)),
                            ("1", "Reset_Handler", vt.reset_handler, Color32::from_rgb(80, 220, 120)),
                            ("2", "NMI_Handler", vt.nmi_handler, Color32::from_rgb(200, 200, 220)),
                            ("3", "HardFault_Handler", vt.hard_fault_handler, Color32::from_rgb(255, 80, 80)),
                            ("4", "MemManage_Handler", vt.mem_manage_handler, Color32::from_rgb(200, 200, 220)),
                            ("5", "BusFault_Handler", vt.bus_fault_handler, Color32::from_rgb(200, 200, 220)),
                            ("6", "UsageFault_Handler", vt.usage_fault_handler, Color32::from_rgb(200, 200, 220)),
                            ("11", "SVC_Handler", vt.svcall_handler, Color32::from_rgb(200, 200, 220)),
                            ("14", "PendSV_Handler", vt.pendsv_handler, Color32::from_rgb(200, 200, 220)),
                            ("15", "SysTick_Handler", vt.systick_handler, Color32::from_rgb(100, 200, 255)),
                        ];

                        for (slot, name, addr, col) in rows {
                            ui.label(slot);
                            ui.label(name);
                            ui.colored_label(col, format!("0x{:08X}", addr));
                            ui.end_row();
                        }
                    });
                });

                // Column 2: External Peripheral Interrupts (IRQ 0..N)
                cols[1].vertical(|ui| {
                    ui.strong("Peripheral Interrupt Vectors (IRQs)");
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .max_height(380.0)
                        .show(ui, |ui| {
                            egui::Grid::new("irqs_grid").striped(true).show(ui, |ui| {
                                ui.strong("IRQ#");
                                ui.strong("Handler Symbol");
                                ui.strong("Address");
                                ui.end_row();

                                for irq in &vt.external_irqs {
                                    ui.label(format!("{}", irq.index));
                                    ui.colored_label(Color32::from_rgb(120, 180, 255), &irq.name);
                                    ui.monospace(format!("0x{:08X}", irq.address));
                                    ui.end_row();
                                }
                            });
                        });
                });
            });
        } else {
            ui.label("No vector table loaded. Open a firmware binary to inspect hardware entry points.");
        }
    }

    fn render_discovered_functions(ui: &mut Ui, funcs: &[DiscoveredFunction]) {
        ui.strong("Heuristic Function Boundary Scanner (Cortex-M & RISC-V Prologues)");
        ui.label("Automatically discovers function entry points by scanning opcode prologues (push {..., lr}, addi sp).");
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(440.0)
            .show(ui, |ui| {
                egui::Grid::new("discovered_funcs_grid")
                    .striped(true)
                    .min_col_width(100.0)
                    .show(ui, |ui| {
                        ui.strong("Symbol Name");
                        ui.strong("Entry Address");
                        ui.strong("Size");
                        ui.strong("Prologue Pattern");
                        ui.strong("Epilogue Found");
                        ui.end_row();

                        for f in funcs {
                            ui.colored_label(Color32::from_rgb(100, 200, 255), &f.name);
                            ui.monospace(format!("0x{:08X}", f.address));
                            ui.label(format!("{} bytes", f.size_bytes));
                            ui.monospace(&f.prologue_type);

                            let (status, col) = if f.has_valid_epilogue {
                                ("YES (pop/bx lr)", Color32::from_rgb(80, 220, 100))
                            } else {
                                ("NO (truncated)", Color32::from_rgb(255, 180, 50))
                            };
                            ui.colored_label(col, status);
                            ui.end_row();
                        }
                    });
            });
    }

    fn render_flirt_signatures(ui: &mut Ui, matches: &[MatchedSymbol]) {
        ui.strong("FLIRT Library Signature Matcher");
        ui.label("Identifies standard runtime and C runtime library routines (newlib, FreeRTOS, CMSIS) using wildcard byte patterns.");
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(440.0)
            .show(ui, |ui| {
                egui::Grid::new("flirt_matches_grid")
                    .striped(true)
                    .min_col_width(120.0)
                    .show(ui, |ui| {
                        ui.strong("Matched Function");
                        ui.strong("Address");
                        ui.strong("Library Origin");
                        ui.strong("Confidence");
                        ui.end_row();

                        for m in matches {
                            ui.colored_label(Color32::from_rgb(80, 220, 120), &m.name);
                            ui.monospace(format!("0x{:08X}", m.address));
                            ui.label(&m.library);
                            ui.colored_label(Color32::from_rgb(100, 200, 255), format!("{}%", m.confidence));
                            ui.end_row();
                        }
                    });
            });
    }

    fn render_entropy_heatmap(ui: &mut Ui, profile: &EntropyProfile) {
        ui.strong("Firmware Sliding Entropy Heatmap");
        ui.label(format!(
            "Block size: {} bytes. Identifies executable code, plaintext tables, and compressed/encrypted blocks.",
            profile.block_size
        ));
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(440.0)
            .show(ui, |ui| {
                egui::Grid::new("entropy_blocks_grid")
                    .striped(true)
                    .min_col_width(100.0)
                    .show(ui, |ui| {
                        ui.strong("Block Offset");
                        ui.strong("Shannon Entropy");
                        ui.strong("Visual Gauge");
                        ui.strong("Classification");
                        ui.end_row();

                        for block in &profile.blocks {
                            ui.monospace(format!("0x{:06X}", block.offset));
                            ui.label(format!("{:.2} / 8.00", block.entropy));

                            let fraction = (block.entropy as f32 / 8.0_f32).clamp(0.0_f32, 1.0_f32);
                            let gauge_color = if block.entropy > 7.0 {
                                Color32::from_rgb(255, 70, 70) // Red
                            } else if block.entropy > 5.0 {
                                Color32::from_rgb(80, 200, 120) // Green
                            } else {
                                Color32::from_rgb(100, 180, 255) // Blue
                            };

                            ui.add(
                                egui::ProgressBar::new(fraction)
                                    .fill(gauge_color)
                                    .desired_width(160.0),
                            );

                            ui.colored_label(gauge_color, &block.classification);
                            ui.end_row();
                        }
                    });
            });
    }

    fn render_string_inspector(ui: &mut Ui, strings: &[ExtractedString]) {
        ui.strong("Printable String Extraction");
        ui.label("ASCII & UTF-8 strings extracted from firmware payload.");
        ui.add_space(4.0);

        egui::ScrollArea::vertical()
            .max_height(440.0)
            .show(ui, |ui| {
                egui::Grid::new("strings_inspector_grid")
                    .striped(true)
                    .min_col_width(100.0)
                    .show(ui, |ui| {
                        ui.strong("Offset");
                        ui.strong("Encoding");
                        ui.strong("Extracted String");
                        ui.end_row();

                        for s in strings {
                            ui.monospace(format!("0x{:06X}", s.offset));
                            ui.label("ASCII");
                            ui.colored_label(Color32::from_rgb(220, 220, 240), &s.value);
                            ui.end_row();
                        }
                    });
            });
    }
}
